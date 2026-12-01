#![cfg(feature = "layout")]

use std::time::Instant;

#[cfg(feature = "raw")]
use fontcore::FontRef;
use fontcore::{
    load_font_from_buffer, AnnotatedLineLayout, EmphasisMark, FontEngine, FontFile, FontOptions,
    RubyAnnotation, RubyLayoutOptions, TextDirection, VerticalWrappedLayout, WrapMode,
    WrappedLineLayout,
};

fn assert_wrapped_eq(lhs: &WrappedLineLayout, rhs: &WrappedLineLayout) {
    assert_eq!(lhs.lines().len(), rhs.lines().len());
    for (a, b) in lhs.lines().iter().zip(rhs.lines().iter()) {
        assert_eq!(a.content_range(), b.content_range());
        assert_eq!(a.origin_x(), b.origin_x());
        assert_eq!(a.origin_y(), b.origin_y());
        assert_eq!(a.inline_advance(), b.inline_advance());
        let ga = &a.shaped().glyph_run().glyphs;
        let gb = &b.shaped().glyph_run().glyphs;
        assert_eq!(ga.len(), gb.len());
        for (x, y) in ga.iter().zip(gb.iter()) {
            assert_eq!(x.glyph.layers.len(), y.glyph.layers.len());
            assert_eq!(x.x, y.x);
            assert_eq!(x.y, y.y);
            assert_eq!(x.glyph.metrics.advance_x, y.glyph.metrics.advance_x);
            assert_eq!(x.glyph.metrics.advance_y, y.glyph.metrics.advance_y);
        }
    }
}

fn assert_vertical_eq(lhs: &VerticalWrappedLayout, rhs: &VerticalWrappedLayout) {
    assert_eq!(lhs.lines().len(), rhs.lines().len());
    for (a, b) in lhs.lines().iter().zip(rhs.lines().iter()) {
        assert_eq!(a.content_range(), b.content_range());
        assert_eq!(a.origin_x(), b.origin_x());
        assert_eq!(a.origin_y(), b.origin_y());
        assert_eq!(a.inline_advance(), b.inline_advance());
        let ga = &a.layout().glyph_run().glyphs;
        let gb = &b.layout().glyph_run().glyphs;
        assert_eq!(ga.len(), gb.len());
        for (x, y) in ga.iter().zip(gb.iter()) {
            assert_eq!(x.glyph.layers.len(), y.glyph.layers.len());
            assert_eq!(x.x, y.x);
            assert_eq!(x.y, y.y);
            assert_eq!(x.glyph.metrics.advance_x, y.glyph.metrics.advance_x);
            assert_eq!(x.glyph.metrics.advance_y, y.glyph.metrics.advance_y);
        }
    }
}

#[test]
fn cache_parity_across_layouts_and_variations() {
    let face = load_font_from_buffer(include_bytes!("fixtures/vertical-metrics.ttf"))
        .expect("load vertical-metrics.ttf");
    let text = "吾輩は猫である。名前はまだ無い。「どこで生れたかとんと見当がつかぬ。」\n何でも薄暗いじめじめした所でニャーニャー泣いていた事だけは記憶している。";

    let h_engine = FontEngine::new(&face).with_font_size(24.0);
    let h_cold = WrappedLineLayout::shape(&h_engine, text, 220.0, WrapMode::JapaneseKinsokuHanging)
        .expect("cold wrapped layout");
    let h_warm = WrappedLineLayout::shape(&h_engine, text, 220.0, WrapMode::JapaneseKinsokuHanging)
        .expect("warm wrapped layout");
    assert_wrapped_eq(&h_cold, &h_warm);

    let v_options = FontOptions::new(&face)
        .with_font_size(24.0)
        .with_text_direction(TextDirection::TopToBottom);
    let v_engine = FontEngine::new(&face).with_options(v_options);
    let v_cold = VerticalWrappedLayout::shape_vertical_mixed_ltr(
        &v_engine,
        text,
        220.0,
        WrapMode::JapaneseKinsokuHanging,
        &[],
    )
    .expect("cold vertical layout");
    let v_warm = VerticalWrappedLayout::shape_vertical_mixed_ltr(
        &v_engine,
        text,
        220.0,
        WrapMode::JapaneseKinsokuHanging,
        &[],
    )
    .expect("warm vertical layout");
    assert_vertical_eq(&v_cold, &v_warm);

    #[cfg(feature = "raw")]
    {
        let raw_h_options =
            FontOptions::from_font_ref(FontRef::Parsed(face.raw_font())).with_font_size(24.0);
        let cached_run = h_engine.shape(text).expect("cached shape");
        let uncached_run = face
            .raw_font()
            .text2glyph_run(text, &raw_h_options)
            .expect("uncached shape");
        assert_eq!(cached_run.glyphs.len(), uncached_run.glyphs.len());
        for (a, b) in cached_run.glyphs.iter().zip(uncached_run.glyphs.iter()) {
            assert_eq!(a.glyph.layers.len(), b.glyph.layers.len());
            assert_eq!(a.x, b.x);
            assert_eq!(a.y, b.y);
            assert_eq!(a.glyph.metrics.advance_x, b.glyph.metrics.advance_x);
            assert_eq!(a.glyph.metrics.advance_y, b.glyph.metrics.advance_y);
        }
    }

    // Verify variation coordinates are part of the cache key and do not collide.
    let var_file = FontFile::from_buffer(include_bytes!("fixtures/horizontal-variations.ttc"))
        .expect("load horizontal-variations.ttc");
    let var_face = var_file.face(0).expect("face 0");
    let run_light_1 = FontEngine::new(&var_face)
        .with_font_size(32.0)
        .with_variation("wght", 100.0)
        .shape("A")
        .expect("light 1");
    let run_heavy_1 = FontEngine::new(&var_face)
        .with_font_size(32.0)
        .with_variation("wght", 900.0)
        .shape("A")
        .expect("heavy 1");
    let run_light_2 = FontEngine::new(&var_face)
        .with_font_size(32.0)
        .with_variation("wght", 100.0)
        .shape("A")
        .expect("light 2");
    assert_eq!(
        run_light_1.glyphs[0].glyph.metrics.advance_x,
        run_light_2.glyphs[0].glyph.metrics.advance_x
    );
    assert_ne!(
        run_light_1.glyphs[0].glyph.metrics.advance_x,
        run_heavy_1.glyphs[0].glyph.metrics.advance_x
    );
}

#[test]
fn japanese_50k_char_paragraph_layout_and_annotations() {
    let face = load_font_from_buffer(include_bytes!("fixtures/vertical-metrics.ttf"))
        .expect("load vertical-metrics.ttf");
    let sample = "吾輩は猫である。名前はまだ無い。「どこで生れたかとんと見当がつかぬ。」\n";
    let mut text = String::with_capacity(sample.len() * 1400);
    while text.chars().count() < 50_000 {
        text.push_str(sample);
    }
    assert!(text.chars().count() >= 50_000);

    let h_engine = FontEngine::new(&face).with_font_size(20.0);
    let t0 = Instant::now();
    let wrapped_cold =
        WrappedLineLayout::shape(&h_engine, &text, 480.0, WrapMode::JapaneseKinsokuHanging)
            .expect("50k horizontal wrapped cold");
    let cold_elapsed = t0.elapsed();

    let t1 = Instant::now();
    let wrapped_warm =
        WrappedLineLayout::shape(&h_engine, &text, 480.0, WrapMode::JapaneseKinsokuHanging)
            .expect("50k horizontal wrapped warm");
    let warm_elapsed = t1.elapsed();
    assert_wrapped_eq(&wrapped_cold, &wrapped_warm);
    assert!(wrapped_cold.lines().len() > 100);

    let first_line_range = wrapped_cold.lines()[0].content_range();
    let ruby_end = text[first_line_range.clone()]
        .char_indices()
        .nth(2)
        .map(|(idx, ch)| first_line_range.start + idx + ch.len_utf8())
        .unwrap_or(first_line_range.end);
    let emphasis_end = text[ruby_end..first_line_range.end]
        .char_indices()
        .nth(2)
        .map(|(idx, ch)| ruby_end + idx + ch.len_utf8())
        .unwrap_or(first_line_range.end);
    let rubies = [RubyAnnotation {
        base_range: first_line_range.start..ruby_end,
        reading: "わがはい".to_string(),
    }];
    let emphases = [EmphasisMark {
        range: ruby_end..emphasis_end,
        mark: '・',
    }];
    let ruby_engine = FontEngine::new(&face).with_font_size(10.0);
    let annotated = AnnotatedLineLayout::layout(
        &wrapped_cold,
        &ruby_engine,
        &rubies,
        &emphases,
        RubyLayoutOptions::default(),
    )
    .expect("50k annotated horizontal layout");
    assert_eq!(annotated.rubies().len(), 1);
    assert_eq!(annotated.emphases().len(), 1);

    let v_engine = FontEngine::new(&face).with_options(
        FontOptions::new(&face)
            .with_font_size(20.0)
            .with_text_direction(TextDirection::TopToBottom),
    );
    let v_wrapped = VerticalWrappedLayout::shape_vertical_mixed_ltr(
        &v_engine,
        &text,
        480.0,
        WrapMode::JapaneseKinsokuHanging,
        &[],
    )
    .expect("50k vertical wrapped");
    assert!(v_wrapped.lines().len() > 100);
    let v_first_line = v_wrapped.lines()[0].content_range();
    let v_ruby_end = text[v_first_line.clone()]
        .char_indices()
        .nth(2)
        .map(|(idx, ch)| v_first_line.start + idx + ch.len_utf8())
        .unwrap_or(v_first_line.end);
    let v_emphasis_end = text[v_ruby_end..v_first_line.end]
        .char_indices()
        .nth(2)
        .map(|(idx, ch)| v_ruby_end + idx + ch.len_utf8())
        .unwrap_or(v_first_line.end);
    let v_annotated = AnnotatedLineLayout::layout_vertical_wrapped(
        &v_wrapped,
        &ruby_engine,
        &[RubyAnnotation {
            base_range: v_first_line.start..v_ruby_end,
            reading: "わがはい".to_string(),
        }],
        &[EmphasisMark {
            range: v_ruby_end..v_emphasis_end,
            mark: '・',
        }],
        RubyLayoutOptions::default(),
    )
    .expect("50k annotated vertical layout");
    assert_eq!(v_annotated.rubies().len(), 1);
    assert_eq!(v_annotated.emphases().len(), 1);

    eprintln!(
        "50k char horizontal wrapped: cold={:?}, warm={:?}",
        cold_elapsed, warm_elapsed
    );
}
