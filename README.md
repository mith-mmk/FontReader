[![crates.io](https://img.shields.io/crates/v/fontcore)](https://crates.io/crates/fontcore) ![license](https://img.shields.io/crates/l/fontcore)

# fontcore for Rust

fontcore is a Rust library for loading fonts, selecting a face, shaping text, and exporting SVG.

Japanese: [README.ja.md](README.ja.md)

For opt-in single-face, single-line mixed vertical LTR outlines, use
`shape_vertical_mixed_ltr` and its measurement/SVG companions. See the
[recipe](doc/api-recipes.md#mixed-vertical-ltr-shaping-measurement-and-svg) and
[restricted scope](doc/feature-status.md#opt-in-mixed-vertical-ltr-outlines).

Version **0.1.0** provides a structured `FontError` API, O(1) `FontFile`/`FontFace` sharing with bounded shaping/glyph caches, caret/selection/IME geometry (`TextRect`), Japanese kinsoku & vertical ruby/bouten layout (`VerticalWrappedLayout`, `AnnotatedLineLayout`), COLR v1 / CFF2 / OpenType SVG support, UAX #24 mixed-script segmentation, and South/Southeast Asian syllabic shaping alongside Latin, CJK, Arabic, Hebrew, Syriac, Ethiopic, and Tibetan. See [CHANGELOG.md](CHANGELOG.md) and [doc/feature-status.md](doc/feature-status.md) for details.

## What To Use First

Most users only need these three types.

- `FontFile`
  - Opens a font file, TTC, or in-memory buffer
  - Lets you choose a face
- `FontFace`
  - Represents one face
  - Exposes metadata such as `family()`, `full_name()`, `weight()`, `is_italic()`
- `FontEngine`
  - Shapes text, measures text, and renders SVG
  - Main entry point for direction, locale, variant, and variable-font axes

The old low-level parser surface still exists behind `features = ["raw"]`.

For font-independent Unicode 18.0.0 vertical-orientation properties, use
`vertical_orientation(char)` and `VerticalOrientation`. This scalar query needs
no feature flags and does not choose automatic mixed vertical layout. See the
[recipe](doc/api-recipes.md#query-unicode-vertical-orientation) and
[Unicode data and license](data/unicode/README.md).

Shaping and family fallback share Unicode **17.0.0** extended grapheme boundaries
(`unicode-segmentation = "=1.13.3"`). This is distinct from the Unicode 18.0.0
scalar orientation query. Segmentation alone does not add mixed vertical layout,
complete font shaping, or BiDi. See [text boundary behavior](doc/feature-status.md#extended-grapheme-boundaries).

## Supported Formats

- TrueType
- OpenType / CFF
- TTC
- WOFF
- WOFF2

Default features include `layout` and `cff`.

## Features

- `layout`
  - GSUB / GPOS shaping
  - Vertical flow, RTL, locale, and variant selection
  - [bounded Tibetan stack substitution runs](doc/feature-status.md#bounded-tibetan-substitution-runs). Font-aware canonical Tibetan normalization is bounded to fully collapsed consonant/lower-vowel forms. A stack plus one upper vowel additionally requires exact Base+Mark ownership and an authored `abvm` Base anchor. AA+upper, mixed/spaced runs and general mark skipping remain outside this plan.
  - [bounded canonical kana composition](doc/feature-status.md#bounded-canonical-kana-composition) for 58 exact voiced/semi-voiced kana pairs, preserving sources and vertical shaping. Noncanonical Ainu named sequences remain unchanged.
  - [bounded modern Hangul composition](doc/feature-status.md#bounded-modern-hangul-composition) for complete modern LV/LVT/LV+T graphemes when the face has the composed glyph. Old Hangul, tones and general Korean shaping remain outside this stage.
- `cff`
  - OpenType / CFF outlines
- `raw`
  - Legacy low-level parser API
- `svg-fonts`
  - OpenType-SVG fonts are limited implementation
  - Provisional support for converting OpenType `SVG ` glyphs into glyph layers
  - Currently regression-tested mainly against `EmojiOneColor.otf` and `NotoColorEmoji-Regular.ttf`
  - Simple shapes are pathified, while payloads that cannot be pathified are kept as `GlyphLayer::Svg`
  - Full path conversion and CSS / text interpretation are not implemented yet

## Install

The minimum supported Rust version (MSRV) is **1.91**, aligned with WML2.

```toml
[dependencies]
fontcore = "0.1.0"
```

If you need the low-level parser API:

```toml
[dependencies]
fontcore = { version = "0.1.0", features = ["raw"] }
```

If you also want provisional SVG emoji font support:

```toml
[dependencies]
fontcore = { version = "0.1.0", features = ["svg-fonts"] }
```

## Quick Start

```rust
use fontcore::{FontFile, ShapingPolicy};

let face = FontFile::from_file("fonts/YourFont.ttf")?.current_face()?;
let engine = face
    .engine()
    .with_shaping_policy(ShapingPolicy::LeftToRight)
    .with_font_size(32.0)
    .with_svg_unit("px");

println!("{}", face.family());
println!("{}", engine.measure("Hello")?);
println!("{}", engine.render_svg("Hello")?);
println!("{}", engine.shape("Hello")?.glyphs.len());
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Common Tasks

- Show metadata
  - `face.family()`
  - `face.full_name()`
  - `face.weight()`
  - `face.is_italic()`
- Shape text
  - `engine.shape(text)`
- Measure text
  - `engine.measure(text)`
- Render SVG
  - `engine.render_svg(text)`
- Vertical flow
  - `engine.with_vertical_flow()`
- RTL shaping
  - `engine.with_right_to_left()`
- GSUB variant selection
  - `engine.with_font_variant(...)`
- Variable-font axes
  - `face.variation_axes()`
  - `engine.with_variation("wght", 700.0)`

More runnable examples live in [doc/api-recipes.md](doc/api-recipes.md).

## About SVG Color Fonts

Renderers that need the placement of raw `GlyphLayer::Svg` data can use
`FontEngine::shape_with_svg_context`, `FontFamily::shape_with_svg_context`, or
`CompositeFont::shape_ltr_with_svg_context`. The matrix is per layer, in final
run coordinates, and includes the face's actual scale and placement.
`ShapedText::svg_layer_transform` exposes the same contract for source-mapped
runs. In hard-line and BiDi layouts, add each line or run origin before adding
the caller's placement. The typed mixed-vertical result already contains group
placement and rotation; do not apply the group transform a second time.

For raw SVG in sideways or mixed vertical LTR, use the engine's
`shape_sideways_ltr_with_svg_context`,
`shape_vertical_mixed_ltr_with_svg_context`, or
`shape_vertical_mixed_ltr_mapped_with_svg_context`. The old outline APIs keep
their previous restrictions. Raw SVG is a whole-glyph alternative to any
approximation paths, not an extra layer. Other colored paths and bitmap glyphs
are not newly enabled in these restricted flows.

`sbix` is exposed as raster layers, `COLR/CPAL` as path layers, and the OpenType `SVG ` table is pathified first under `svg-fonts`, falling back to `Svg` layers only when needed.

The current `svg-fonts` implementation converts simple `path`, `rect`, `circle`, `ellipse`, `line`, `polyline`, and `polygon` elements into `PathGlyphLayer` values. It includes minimal `defs` / `use`, `fill` / `fill-rule` / `stroke` / `stroke-width`, `clipPath` / `clip-path`, simple `mask`, `translate` / `scale` / `rotate` / `skewX` / `skewY` / `matrix`, `linearGradient` / `radialGradient` / `stop`, and preserved `gradientUnits` / `gradientTransform` support, and keeps a `GlyphLayer::Svg` fallback not only for payloads that cannot be pathified, but also for payloads that still contain unsupported constructs such as `pattern`, complex `mask`, or `filter`.

On the 0.0.13 line, the `paintcore` renderer tracks the public `fontcore` layer model closely enough to preserve `clip_commands` and gradient paint values across the `fontcore -> paintcore` conversion.

See [doc/SVFONTSPEC.md](doc/SVFONTSPEC.md) for the exact current scope, limitations, and the `paintcore` handoff contract.

## Examples

High-level examples that work without `raw`:

- `api_overview`
- `fontmetadata`
- `fontcore`

Low-level inspection examples that require `--features raw`:

- `fontcmaps`
- `fontcolor`
- `fontgkana`
- `fontgsub`
- `fontheader`
- `fontload`
- `fontname`
- `fontsbix`
- `fontsvg`
- `fonttest`
- `fonttype`
- `tategaki`

Shared CLI flags:

- `-f`, `--font`: font path
- `-d`, `--dir`: font directory
- `-i`, `--index`: face index inside a collection
- `-o`, `--output`: output file path
- `-s`, `--string`: inline text
- `-t`, `--text-file`: text file path
- `--vertical`: top-to-bottom flow
- `--variant`: variant shortcut such as `jp78`, `jp90`, `trad`, `nlck`

Run a high-level example:

```bash
cargo run --example api_overview -- -f path/to/font.ttf -s "Hello"
```

Run a raw example:

```bash
cargo run --example fontheader --features raw -- -f path/to/font.otf
```

## `cargo doc`

The crate has rustdoc on the public API surface.

```bash
cargo doc --no-deps
```

If you want to open it immediately:

```bash
cargo doc --no-deps --open
```

The crate-level docs and type docs are the best entry point for:

- `FontFile`
- `FontFace`
- `FontEngine`
- `FontFamily`
- `FontVariant`
- `ShapingPolicy`

## WebAssembly

The crate supports `wasm32-unknown-unknown`.

- Prefer `load_font_from_buffer()` or `load_font(FontSource::Buffer(...))`
- `load_font_from_file()` and `load_font_from_net()` return `ErrorKind::Unsupported` on `wasm32`

## Documentation Map

- Self-contained and external-corpus tests: [doc/testing.md](doc/testing.md)
- Overview of the extra docs: [doc/README.md](doc/README.md)
- Public API recipes: [doc/api-recipes.md](doc/api-recipes.md)
- Current implementation status and limitations: [doc/feature-status.md](doc/feature-status.md)
- CFF2 investigation notes: [doc/cff2-investigation.md](doc/cff2-investigation.md)
- Original UTF-8 ownership and bounded single-line editing: [doc/mapped-shaping.md](doc/mapped-shaping.md)
- Explicit LF/CRLF line layout: [doc/hard-line-layout.md](doc/hard-line-layout.md)
- Bounded horizontal BiDi and mapped mixed vertical geometry: [doc/bidi-and-mixed-vertical.md](doc/bidi-and-mixed-vertical.md)
