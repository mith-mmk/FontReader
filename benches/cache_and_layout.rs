use std::hint::black_box;
use std::time::{Duration, Instant};

use fontcore::{
    load_font_from_buffer, FontEngine, FontFile, FontOptions, FontRef, TextDirection,
    VerticalWrappedLayout, WrapMode, WrappedLineLayout,
};

fn bench<F: FnMut()>(name: &str, iters: u32, mut f: F) -> Duration {
    // Warmup
    f();
    let start = Instant::now();
    for _ in 0..iters {
        f();
    }
    let elapsed = start.elapsed();
    let per_iter = elapsed / iters;
    println!(
        "{:<48} {:>8} iters | total={:>9.3?} | per_iter={:>9.3?}",
        name, iters, elapsed, per_iter
    );
    elapsed
}

fn main() {
    println!("=== fontcore 0.1-M2 benchmark ===");

    // 1. Arc O(1) face selection & cloning
    let ttc_bytes = include_bytes!("../tests/fixtures/horizontal-variations.ttc");
    let ttc_file = FontFile::from_buffer(ttc_bytes).expect("load horizontal-variations.ttc");
    let face0 = ttc_file.face(0).expect("face 0");

    bench("parse FontFile::from_buffer (ttc)", 200, || {
        black_box(FontFile::from_buffer(black_box(ttc_bytes)).unwrap());
    });
    bench("FontFile::face(0) (OnceLock Arc)", 50_000, || {
        black_box(ttc_file.face(0).unwrap());
    });
    bench("FontFace::clone() (Arc)", 200_000, || {
        black_box(face0.clone());
    });

    // 2. Per-face cache speedup: uncached FontRef::Parsed vs cached FontEngine(&face)
    let font_bytes = match std::env::var("FONTCORE_BENCH_FONT") {
        Ok(path) => std::fs::read(&path).expect("read FONTCORE_BENCH_FONT"),
        Err(_) => include_bytes!("../tests/fixtures/vertical-metrics.ttf").to_vec(),
    };
    let face = load_font_from_buffer(&font_bytes).expect("load benchmark font");
    let engine = FontEngine::new(&face).with_font_size(20.0);
    let raw_options =
        FontOptions::from_font_ref(FontRef::Parsed(face.raw_font())).with_font_size(20.0);
    let line = "吾輩は猫である。名前はまだ無い。「どこで生れたかとんと見当がつかぬ。」何でも薄暗いじめじめした所でニャーニャー泣いていた事だけは記憶している。";

    let uncached_line = bench("shape line: uncached (FontRef::Parsed)", 500, || {
        black_box(
            face.raw_font()
                .text2glyph_run(black_box(line), &raw_options)
                .unwrap(),
        );
    });
    let cached_line_warm = bench("shape line: cached warm (ShapeCache hit)", 500, || {
        black_box(engine.shape(black_box(line)).unwrap());
    });
    println!(
        "  -> ShapeCache speedup: {:.2}x",
        uncached_line.as_secs_f64() / cached_line_warm.as_secs_f64().max(1e-9)
    );

    // 3. GlyphCache + CmapCache speedup (distinct strings each call so ShapeCache misses)
    let varied_lines: Vec<String> = (0..100).map(|i| format!("{}番目: {}", i, line)).collect();
    let uncached_varied = bench("shape 100 varied lines: uncached", 5, || {
        for s in &varied_lines {
            black_box(
                face.raw_font()
                    .text2glyph_run(black_box(s.as_str()), &raw_options)
                    .unwrap(),
            );
        }
    });
    // Pre-warm glyph/cmap cache once, then measure ShapeCache-miss / GlyphCache-hit
    let varied_lines_round2: Vec<String> =
        (100..200).map(|i| format!("{}番目: {}", i, line)).collect();
    for s in &varied_lines {
        let _ = engine.shape(s).unwrap();
    }
    let cached_varied = bench("shape 100 varied lines: GlyphCache hit", 5, || {
        for s in &varied_lines_round2 {
            black_box(engine.shape(black_box(s.as_str())).unwrap());
        }
    });
    println!(
        "  -> GlyphCache/CmapCache speedup: {:.2}x",
        uncached_varied.as_secs_f64() / cached_varied.as_secs_f64().max(1e-9)
    );

    // 4. 50,000-char Japanese paragraph layout (cold vs warm re-wrap)
    let sample = "吾輩は猫である。名前はまだ無い。「どこで生れたかとんと見当がつかぬ。」\n";
    let mut text_50k = String::with_capacity(sample.len() * 1400);
    while text_50k.chars().count() < 50_000 {
        text_50k.push_str(sample);
    }

    bench("50k chars WrappedLineLayout (cold face)", 3, || {
        let fresh_face = load_font_from_buffer(&font_bytes).unwrap();
        let fresh_engine = FontEngine::new(&fresh_face).with_font_size(20.0);
        black_box(
            WrappedLineLayout::shape(
                &fresh_engine,
                black_box(&text_50k),
                480.0,
                WrapMode::JapaneseKinsokuHanging,
            )
            .unwrap(),
        );
    });
    bench("50k chars WrappedLineLayout (warm re-wrap)", 5, || {
        black_box(
            WrappedLineLayout::shape(
                &engine,
                black_box(&text_50k),
                420.0,
                WrapMode::JapaneseKinsokuHanging,
            )
            .unwrap(),
        );
    });

    let v_engine = FontEngine::new(&face).with_options(
        FontOptions::new(&face)
            .with_font_size(20.0)
            .with_text_direction(TextDirection::TopToBottom),
    );
    bench("50k chars VerticalWrappedLayout (warm)", 5, || {
        black_box(
            VerticalWrappedLayout::shape_vertical_mixed_ltr(
                &v_engine,
                black_box(&text_50k),
                480.0,
                WrapMode::JapaneseKinsokuHanging,
                &[],
            )
            .unwrap(),
        );
    });
}
