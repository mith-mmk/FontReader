#![cfg(feature = "layout")]

use fontcore::{
    load_font_from_buffer, AnnotatedLineLayout, BidiBaseDirection, BidiParagraphLayout,
    CaretAffinity, EmphasisMark, FontEngine, FontError, FontOptions, HardLineLayout,
    RubyAnnotation, RubyLayoutOptions, TextDirection, TextPosition, VerticalWrappedLayout,
    WrapMode, WrappedLineLayout,
};
use unicode_segmentation::UnicodeSegmentation;

#[test]
fn hard_line_layout_rects_and_hit_test_invariants() {
    let face = load_font_from_buffer(include_bytes!("fixtures/vertical-metrics.ttf"))
        .expect("load vertical-metrics.ttf");
    let engine = FontEngine::new(&face)
        .with_font_size(20.0)
        .with_line_height(24.0);
    let text = "abc\ndef\r\nghi";
    let layout = HardLineLayout::shape(&engine, text).expect("hard line layout");

    assert_eq!(layout.selection_rects(1..1).unwrap().len(), 0);
    assert_eq!(layout.range_bounds(1..1).unwrap(), None);
    assert!(matches!(
        layout.selection_rects(0..text.len() + 1),
        Err(FontError::InvalidInput(_))
    ));

    // Single-line and multi-line selection
    let rects = layout.selection_rects(1..11).expect("multi-line selection");
    assert_eq!(rects.len(), 3);
    assert_eq!(rects[0].line_index, 0);
    assert_eq!(rects[1].line_index, 1);
    assert_eq!(rects[2].line_index, 2);
    assert!((rects[0].max_y() - rects[1].min_y()).abs() < 1e-4);
    assert!((rects[1].max_y() - rects[2].min_y()).abs() < 1e-4);

    for rect in &rects {
        assert!(!rect.is_empty());
        let hit = layout
            .hit_test(rect.center_x(), rect.center_y())
            .expect("hit test selection center");
        assert_eq!(hit.line_index(), rect.line_index);
    }

    // Caret rect <-> hit_test round-trip at every EGC boundary
    for (idx, g) in text.grapheme_indices(true) {
        if g == "\n" || g == "\r\n" {
            continue;
        }
        let rect = layout.caret_rect(idx).expect("caret rect");
        assert_eq!(rect.width, 0.0);
        assert!((rect.height - layout.line_height()).abs() < 1e-4);
        let hit = layout
            .hit_test(rect.center_x(), rect.center_y())
            .expect("hit test caret center");
        assert_eq!(hit.line_index(), rect.line_index);
        assert_eq!(hit.text_position().byte_offset(), idx);

        let bounds = layout
            .range_bounds(idx..idx + g.len())
            .expect("range bounds")
            .expect("non-empty grapheme bounds");
        assert_eq!(bounds.line_index, rect.line_index);
        assert!(bounds.width > 0.0);
    }
}

#[test]
fn wrapped_line_layout_soft_wrap_affinity_and_ime_bounds() {
    let face = load_font_from_buffer(include_bytes!("fixtures/vertical-metrics.ttf"))
        .expect("load vertical-metrics.ttf");
    let engine = FontEngine::new(&face)
        .with_font_size(20.0)
        .with_line_height(26.0);
    let text = "吾輩は猫である。名前はまだ無い。「どこで生れたかとんと見当がつかぬ。」";
    let wrapped = WrappedLineLayout::shape(&engine, text, 140.0, WrapMode::JapaneseKinsokuHanging)
        .expect("wrapped layout");
    assert!(wrapped.lines().len() >= 3);

    // Soft-wrap boundary affinity distinguishes end of line 0 vs start of line 1
    let boundary = wrapped.lines()[0].content_range().end;
    let up_rect = wrapped
        .caret_rect(TextPosition::new(boundary, CaretAffinity::Upstream))
        .expect("upstream caret rect");
    let down_rect = wrapped
        .caret_rect(TextPosition::new(boundary, CaretAffinity::Downstream))
        .expect("downstream caret rect");
    assert_eq!(up_rect.line_index, 0);
    assert_eq!(down_rect.line_index, 1);

    let up_hit = wrapped
        .hit_test(up_rect.center_x(), up_rect.center_y())
        .expect("hit upstream");
    let down_hit = wrapped
        .hit_test(down_rect.center_x(), down_rect.center_y())
        .expect("hit downstream");
    assert_eq!(up_hit.line_index(), 0);
    assert_eq!(down_hit.line_index(), 1);

    // Cross-line selection
    let rects = wrapped
        .selection_rects(0..text.len())
        .expect("full wrapped selection");
    assert_eq!(rects.len(), wrapped.lines().len());
    for rect in &rects {
        let hit = wrapped
            .hit_test(rect.center_x(), rect.center_y())
            .expect("hit test wrapped rect center");
        assert_eq!(hit.line_index(), rect.line_index);
    }

    // AnnotatedLineLayout delegates identically
    let first_line = wrapped.lines()[0].content_range();
    let ruby_end = text[first_line.clone()]
        .char_indices()
        .nth(2)
        .map(|(i, c)| first_line.start + i + c.len_utf8())
        .unwrap();
    let ruby_engine = FontEngine::new(&face).with_font_size(10.0);
    let annotated = AnnotatedLineLayout::layout(
        &wrapped,
        &ruby_engine,
        &[RubyAnnotation {
            base_range: first_line.start..ruby_end,
            reading: "わが".to_string(),
        }],
        &[EmphasisMark {
            range: ruby_end..first_line.end,
            mark: '・',
        }],
        RubyLayoutOptions::default(),
    )
    .expect("annotated horizontal");
    assert_eq!(annotated.selection_rects(0..text.len()).unwrap(), rects);
    assert_eq!(annotated.caret_rect(boundary).unwrap(), down_rect);
    assert_eq!(
        annotated.range_bounds(first_line.start..ruby_end).unwrap(),
        wrapped.range_bounds(first_line.start..ruby_end).unwrap()
    );
}

#[test]
fn bidi_paragraph_layout_splits_disjoint_visual_selection_rects() {
    let face = load_font_from_buffer(include_bytes!("fixtures/bidi-layout.ttf"))
        .expect("load bidi-layout.ttf");
    let engine = FontEngine::new(&face)
        .with_font_size(20.0)
        .with_line_height(24.0);
    let text = "abc \u{05D0}\u{05D1}\u{05D2}";
    let layout = BidiParagraphLayout::shape(&engine, text, BidiBaseDirection::LeftToRight)
        .expect("bidi layout");

    // Selecting "bc " (LTR) + "\u{05D0}\u{05D1}" (first two RTL chars, which are on the right end visually)
    // skips "\u{05D2}" (which sits visually between "bc " and "\u{05D0}\u{05D1}").
    let start = 1; // 'b'
    let end = "abc \u{05D0}\u{05D1}".len();
    let rects = layout
        .selection_rects(start..end)
        .expect("disjoint bidi selection");
    assert_eq!(rects.len(), 2, "expected 2 disjoint visual rects");
    assert!(
        rects[0].max_x() < rects[1].min_x(),
        "visual rects must be ordered left-to-right with a gap for the unselected RTL char: {:?}",
        rects
    );
    for rect in &rects {
        let hit = layout
            .hit_test(rect.center_x(), rect.center_y())
            .expect("hit bidi rect");
        assert_eq!(hit.line_index(), rect.line_index);
    }

    // Full line merges contiguous visual runs into one rectangle
    let full = layout
        .selection_rects(0..text.len())
        .expect("full bidi line selection");
    assert_eq!(full.len(), 1);

    // Caret rect round-trip at every EGC boundary
    for (idx, g) in text.grapheme_indices(true) {
        let rect = layout.caret_rect(idx).expect("bidi caret rect");
        let hit = layout
            .hit_test(rect.center_x(), rect.center_y())
            .expect("hit bidi caret");
        assert_eq!(hit.line_index(), rect.line_index);
        assert!((hit.x() - rect.x).abs() < 1e-3);

        let bounds = layout
            .range_bounds(idx..idx + g.len())
            .expect("bidi range bounds")
            .expect("non-empty bidi grapheme bounds");
        assert!(bounds.width > 0.0);
    }
}

#[test]
fn vertical_wrapped_layout_multi_column_rects_and_annotated_parity() {
    let face = load_font_from_buffer(include_bytes!("fixtures/vertical-metrics.ttf"))
        .expect("load vertical-metrics.ttf");
    let v_engine = FontEngine::new(&face).with_options(
        FontOptions::new(&face)
            .with_font_size(20.0)
            .with_line_height(24.0)
            .with_text_direction(TextDirection::TopToBottom),
    );
    let text = "吾輩は猫である。名前はまだ無い。「どこで生れたかとんと見当がつかぬ。」";
    let v_wrapped = VerticalWrappedLayout::shape_vertical_mixed_ltr(
        &v_engine,
        text,
        140.0,
        WrapMode::JapaneseKinsokuHanging,
        &[],
    )
    .expect("vertical wrapped layout");
    assert!(v_wrapped.lines().len() >= 3);

    let rects = v_wrapped
        .selection_rects(0..text.len())
        .expect("vertical cross-column selection");
    assert_eq!(rects.len(), v_wrapped.lines().len());
    // Columns advance right-to-left and tile seamlessly on X
    assert!((rects[1].max_x() - rects[0].min_x()).abs() < 1e-4);

    for rect in &rects {
        assert!(!rect.is_empty());
        assert!((rect.width - v_wrapped.line_height()).abs() < 1e-4);
        let hit = v_wrapped
            .hit_test(rect.center_x(), rect.center_y())
            .expect("hit test vertical rect");
        assert_eq!(hit.line_index(), rect.line_index);
    }

    let first_boundary = v_wrapped.lines()[0].content_range().end;
    let caret_up = v_wrapped
        .caret_rect(TextPosition::new(first_boundary, CaretAffinity::Upstream))
        .expect("vertical upstream caret rect");
    let caret_down = v_wrapped
        .caret_rect(TextPosition::new(first_boundary, CaretAffinity::Downstream))
        .expect("vertical downstream caret rect");
    assert_eq!(caret_up.line_index, 0);
    assert_eq!(caret_down.line_index, 1);
    assert_eq!(caret_up.height, 0.0);
    assert!((caret_up.width - v_wrapped.line_height()).abs() < 1e-4);

    let first_char_end = text.char_indices().nth(1).map(|(i, _)| i).unwrap();
    let ime_bounds = v_wrapped
        .range_bounds(0..first_char_end)
        .expect("vertical ime bounds")
        .expect("some bounds");
    assert!(ime_bounds.height > 0.0);

    let ruby_engine = FontEngine::new(&face).with_font_size(10.0);
    let first_line = v_wrapped.lines()[0].content_range();
    let ruby_end = text[first_line.clone()]
        .char_indices()
        .nth(2)
        .map(|(i, c)| first_line.start + i + c.len_utf8())
        .unwrap();
    let v_annotated = AnnotatedLineLayout::layout_vertical_wrapped(
        &v_wrapped,
        &ruby_engine,
        &[RubyAnnotation {
            base_range: first_line.start..ruby_end,
            reading: "わが".to_string(),
        }],
        &[],
        RubyLayoutOptions::default(),
    )
    .expect("annotated vertical");
    assert_eq!(v_annotated.selection_rects(0..text.len()).unwrap(), rects);
    assert_eq!(
        v_annotated.range_bounds(0..first_char_end).unwrap(),
        Some(ime_bounds)
    );
}
