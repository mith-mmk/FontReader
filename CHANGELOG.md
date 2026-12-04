# Changelog

## Unreleased

## 0.1.0 - 2026-12-04

First `0.1.0` stable release of `fontcore`, consolidating all `0.1.0-rc.1` and `0.1.0-rc.2` changes:

- **Structured error contract (`FontError`)**, `#[non_exhaustive]` public enums, and removal of deprecated `0.0.x` aliases.
- **O(1) `FontFile`/`FontFace` sharing** and bounded `FontFaceCache` (`CmapCache`, `GlyphCache`, `ShapeCache`).
- **Selection, caret & IME geometry (`TextRect`)** across horizontal, wrapped, BiDi, vertical, and ruby/annotated layouts.
- **Unicode 17.0.0 UAX #24 script segmentation**, `locl` coverage, **Southeast Asian** (`thai`, `lao `, `khmr`, `mym2`/`mymr`, `java`, `bali`, `tglg`/`hano`/`buhd`/`tagb`), and **South Asian Indic 10-script** (`dev2`/`deva`, `bng2`/`beng`, `gur2`/`guru`, `gjr2`/`gujr`, `ory2`/`orya`, `tml2`/`taml`, `tel2`/`telu`, `knd2`/`knda`, `mlm2`/`mlym`, `sinh`) shaping.
- **Cross-library verification**: Verified against `paintcore` and `unified/` (18/18 visual & 50k real-font gate PASS).

## 0.1.0-rc.2 - 2026-12-04

### South Asian (Indic) Shaping

- **Indic OpenType script & language-system mappings (`src/unicode/script.rs`)**: Added `dev2`/`deva`, `bng2`/`beng`, `gur2`/`guru`, `gjr2`/`gujr`, `ory2`/`orya`, `tml2`/`taml`, `tel2`/`telu`, `knd2`/`knda`, `mlm2`/`mlym`, and `sinh` script/language-system mappings (`HIN `, `MAR `, `NEP `, `SAN `, `BEN `, `ASM `, `PAN `, `GUJ `, `ORI `, `TAM `, `TEL `, `KAN `, `MAL `, `SNH `).
- **South Asian syllabic shaping (`src/fontreader/indic.rs`)**: Added `Font::try_indic_run` supporting multi-part dependent vowel decomposition (Bengali, Oriya, Tamil, Telugu, Kannada, Malayalam, Sinhala), Indic syllable segmentation, `akhn`/`rphf`/`rkrf`/`half`/`pref`/`blwf`/`pstf`/`vatu`/`cjct` Stage 1 shaping, `Left` matra / `pref` / Reph reordering before `Bindu`/`Visarga`, and Stage 2 presentation features (`pres`/`abvs`/`blws`/`psts`/`haln`/`rlig`/`rclt`/`calt`/`clig`/`liga`).
- **Synthetic regression tests**: Added `tests/indic_shaping.rs` covering all 10 South Asian scripts.

### Unicode 17.0.0 Indic Data & Southeast Asian Shaping

- **Unicode 17.0.0 Indic UCD foundation**: Added `tools/generate_indic_data.py` (pinned to Unicode 17.0.0 `IndicSyllabicCategory.txt` and `IndicPositionalCategory.txt`, verified in CI), `IndicSyllabicCategory`, `IndicPositionalCategory`, `indic_syllabic_category`, and `indic_positional_category` (`src/unicode/indic.rs`, `src/unicode/indic_data.rs`).
- **Southeast Asian script shaping (`src/fontreader/sea.rs`)**: Added `Font::try_sea_run` and OpenType script/language-system mappings (`lao `, `mym2`/`mymr`, `thai`, `khmr`, `java`, `bali`, `tglg`, `hano`, `buhd`, `tagb`) supporting Thai/Lao Sara Am (`U+0E33`/`U+0EB3`) decomposition and tone mark reordering, Khmer two-part vowel decomposition and Coeng Ro (`pref`) reordering with `ccmp`/`pref`/`blwf`/`abvf`/`pstf`/`cfar` + Stage 2 features, Myanmar syllable segmentation with Kinzi (`rphf`), `U+1031` (`Left`), and `U+103C` (`pref`) reordering, Javanese/Balinese syllable shaping (Balinese two-part vowel decomposition, Pangkon/Adeg-adeg conjuncts, `Left` matra/`pref` reordering), and Philippine abugida GSUB shaping.
- **Synthetic regression tests**: Added `tests/southeast_asian_shaping.rs` covering Thai/Lao Sara Am + tone reordering, Khmer two-part vowel + Coeng Ro/Kha shaping, Myanmar Kinzi + `U+1031`/`U+103C` reordering, Javanese/Balinese Pasangan/Gantungan + `Left` vowel reordering, and Tagalog `abvs` shaping.

## 0.1.0-rc.1 - 2026-12-01

### Unicode UAX #24 Script Segmentation & Locale Expansion (0.1.0-M4)

- **Unicode 17.0.0 `Script` / `Script_Extensions` & UAX #24**: Added `tools/generate_scripts.py` (pinned to Unicode 17.0.0 `Scripts.txt`, `ScriptExtensions.txt`, and `PropertyValueAliases.txt`, verified in CI), `UnicodeScript`, `unicode_script`, `script_extensions`, and `segment_script_runs` (`src/unicode/script.rs`) with `Common`, `Inherited`, `Script_Extensions`, and paired-punctuation resolution.
- **Mixed-script GSUB/GPOS shaping & `locl` coverage**: Wired UAX #24 script-run segmentation into `Font::flush_shaped_glyphs` and unified OpenType script / language-system mapping across `Gsub` and `Gpos`, adding Greek (`grek`/`ELL `), Cyrillic (`cyrl`/`BGR `, `SRB `, `RUS `, `UKR `), Chinese variants (`ZHS `, `ZHT `, `ZHH `) + Bopomofo (`bopo`), Tibetan (`tibt`/`TIB `, `DZN `), Ainu Kana (`U+31F0–31FF` + `U+309A` under `kana`), Armenian (`armn`), Georgian (`geor`), Ethiopic (`ethi`), Hebrew (`hebr`), and Syriac (`syrc`).
- **Synthetic regression tests**: Added `tests/uax24_scripts_and_locales.rs` covering mixed-script segmentation and synthetic GSUB `locl` / script-selection regressions.

### Selection, Caret & IME Geometry (0.1.0-M3)

- **`TextRect` & layout rectangle APIs**: Added `TextRect` (`src/geometry.rs`) and `caret_rect(impl Into<TextPosition>)`, `selection_rects(Range<usize>)`, and `range_bounds(Range<usize>)` across `HardLineLayout`, `WrappedLineLayout`, `BidiParagraphLayout`, `VerticalWrappedLayout`, and `AnnotatedLineLayout`.
- **Multi-line, BiDi, vertical, and IME support**: Supports cross-line horizontal wrapping, visual-order disjoint rectangle splitting across mixed LTR/RTL BiDi runs, right-to-left vertical multi-column selection, and single-grapheme/range bounding rectangles for IME `bounds_for_range`.
- **`From<usize> for TextPosition`**: Added `From<usize>` (defaulting to `CaretAffinity::Downstream`) so `caret_rect` accepts both raw byte offsets and `TextPosition`.

### Performance & Caching (0.1.0-M2)

- **O(1) `FontFile` / `FontFace` sharing**: `FontFile` now holds `Arc<fontreader::Font>` and `OnceLock`-backed face slots, and `FontFace` wraps an `Arc<FontFaceInner>` so `FontFile::face(index)` and `FontFace::clone()` are O(1) without deep-copying parsed font tables. `Font::clone_single_face` shares table data when selecting individual TTC faces.
- **Bounded per-face caches (`FontFaceCache`)**: Added thread-safe, capacity-bounded caches (`CmapCache` 8,192 entries, `GlyphCache` 4,096 entries, `ShapeCache` 2,048 entries) keyed by font size, stretch/scale, direction, feature settings, and normalized variation coordinates.
- **Long-text regression coverage**: Added `tests/cache_and_performance.rs` verifying cache parity against uncached `FontRef::Parsed` output, variation-coordinate cache isolation, and 50,000-character Japanese paragraph layout (kinsoku wrapping, vertical layout, ruby, and emphasis marks).

### Breaking Changes (0.1.0-M1)

- **Structured error type `FontError`**: Public loading, shaping, measurement, and layout APIs now return `Result<T, FontError>` instead of `Result<T, std::io::Error>`. `FontError` implements `Display`, `std::error::Error`, `From<std::io::Error>`, `From<FontError> for std::io::Error`, and `FontError::kind(&self) -> std::io::ErrorKind`, and exposes structured variants including `FontError::ResourceLimit { resource, actual, limit }`, `InvalidFont`, `InvalidInput`, `Unsupported`, `NotFound`, `UnexpectedEof`, and `Io`.
- **Removed deprecated aliases**: Removed `fontcore::commads`, `fontcore::LoadedFont`, and `fontload` / `fontload_buffer` / `fontload_file` / `fontload_net` (use `commands`, `FontFace`, and `load_font*` / `FontFile::from_*` instead).
- **Extensible enums marked `#[non_exhaustive]`**: Added `#[non_exhaustive]` to `FontError`, `FontSource`, `GlyphLayer`, `GlyphPaint`, `GlyphGradientSpread`, `GlyphGradientUnits`, `PathPaintMode`, `RasterGlyphSource`, `GlyphFlow`, `TextDirection`, `FontStyle`, `FontVariant`, `FontRef`, `ShapingPolicy`, `WrapMode`, `TextAlignment`, `LineBreakKind`, `BidiBaseDirection`, `CaretAffinity`, `CaretQuality`, `CaretSource`, and `RubyAlignment`.

## 0.0.23 - 2026-11-28

### Japanese Typesetting & Vertical Layout

- Add Japanese kinsoku line-breaking modes `WrapMode::JapaneseKinsoku` and `WrapMode::JapaneseKinsokuHanging` (start/end prohibitions, inseparable pairs, hanging punctuation) to `WrappedLineLayout`.
- Add `FontFamily::shape_vertical_mixed_ltr_mapped` and multi-column `VerticalWrappedLayout` with inline tate-chu-yoko support.
- Add `AnnotatedLineLayout` (`src/ruby.rs`) for horizontal and vertical ruby (furigana) and emphasis marks (bouten) attached to parent spans.

### BiDi & Paragraph Layout

- Add `TextAlignment` and `ParagraphOptions` (alignment, first-line/hanging indent, tab stops) to `WrappedLineLayout` (`shape_with_paragraph`, `shape_family_with_paragraph`).
- Add `FontFamily::shape_bidi_run_mapped` and `BidiParagraphLayout` family/wrapped/options-aware APIs (`shape_family`, `shape_wrapped`, `shape_family_wrapped`, `*_with_options`).

### OpenType Color Fonts, Features & CFF2

- Implement CPAL v1 palette type/label/entry-label parsing and COLR v1 `BaseGlyphList` / `LayerList` / `ClipList` / Paint resolution (`PaintColrLayers`, `PaintSolid`, `PaintLinearGradient`, `PaintRadialGradient`, transforms, `PaintColrGlyph` with cycle/depth guard).
- Implement GSUB / GPOS v1.1 `FeatureVariations` (`ConditionSet` Format 1, `FeatureTableSubstitution`, alternate `Feature`) applied against normalized variation axis coordinates.
- Add public `FontFeatureSetting`, `FontOptions::with_feature` / `with_features` / `clear_features`, and `FontEngine::with_feature` / `with_features` / `clear_features` / `with_small_caps`.
- Add CFF2 variable-axis outline coordinate sensitivity and truncated-container regression coverage.

### Safety, Bounded Loading & Fuzzing

- Unify SFNT and WOFF table loading behind `TableProvider` (`SfntTableProvider`, `WoffTableProvider`), `bounded_table_reader`, and `load_font_tables`, enforcing cumulative `DecodeLimits::max_total_decompressed_bytes` across SFNT tables and replacing `todo!()` on `FontHeaders::WOFF2` fallback with `ErrorKind::Unsupported`.
- Harden `cmap::try_get_subtable` across subtable formats 0/2/4/6/8/10/12/13/14 and `Glyph::try_parse` / `get_glyf` against out-of-bounds, non-monotonic `loca` offsets, and overflow/truncated inputs.
- Add `tests/fuzz_and_limits.rs` covering `DecodeLimits`, invalid/non-finite options, cross-table read isolation, deterministic random/magic-prefixed buffers, and truncated/mutated fixture fuzzing.

## 0.0.22 - 2026-11-22

### Layout & Multi-Line Wrapping

- Add `WrappedLineLayout` (`WrappedLine`, `WrapOptions`, `WrapMode`) for width-constrained greedy line wrapping across single-face, `FontFamily`, and `CompositeFont` sources, with caret and hit-testing support. See [wrapped line layout](doc/wrapped-line-layout.md).
- Extend `HardLineLayout` with `shape_family` and `shape_composite_ltr` so explicit LF/CRLF multi-line layouts support family fallback and composite fonts.
- Add `CompositeFont::with_line_height` and `CompositeFont::options`.

### Variable Fonts, GDEF & Shaping

- Integrate validated GDEF `CaretVariationStore` / `VariationIndex` adjustments into variable-font mapped ligature carets.
- Generalize GDEF `LookupFlag` filtering (`IgnoreBaseGlyphs`, `IgnoreLigatures`, `IgnoreMarks`, `MarkAttachmentType`, `UseMarkFilteringSet`) across GSUB `Single`, `Multiple`, and `Ligature` lookups, and apply `VariationIndex` deltas to GPOS `ValueRecord` adjustments.
- Support variable composite glyph matched-point attachment (`ARGS_ARE_XY_VALUES == 0`) and `USE_MY_METRICS` phantom point inheritance in `gvar` outline evaluation.
- Add GPOS Type 3 `CursivePosFormat1` (`curs`) attachment and suppress standalone default-ignorable control glyphs (`ZWJ`, `ZWNJ`, `CGJ`, `WJ`, `BOM`) when not consumed by GSUB.

## 0.0.21 - 2026-11-18

### OpenType SVG

- Apply the local-reference budget to the selected glyph and its inherited and transitive dependencies, while retaining passive validation of the whole document. Dense unrelated glyphs no longer consume the selected glyph's budget.
- Expose typed SVG viewport transforms for family fallback, composite and source-mapped text, and for sideways and mixed vertical LTR layout. Raw SVG remains a whole-glyph alternative to approximation paths. The older outline-only APIs retain their restrictions.

## 0.0.20 - 2026-11-18

### OpenType SVG

- Extract bounded self-contained glyph documents with exact glyph selection, transitive local references, inherited presentation context, and em-based root viewport normalization. Unsupported or unsafe SVG input is rejected. See [SVG extraction and fixtures](doc/svg-extraction/README.md).
- Drop incomplete path conversion atomically, including unresolved clips. Nested SVG viewports and symbols use raw SVG only, preserving viewport and instantiation semantics.
- Add `FontEngine::shape_with_svg_context` and `SvgGlyphRun::svg_layer_transform` for raw SVG renderers. The typed transform does not change legacy glyph metadata or itself render raw SVG.

### GDEF ligature carets

- Correct the drawable metric origin of static, simple, monochrome TrueType outlines by applying `LSB - xMin` once to the path layer. Raw outline coordinates, advances, GPOS placement and Format 1 GDEF carets remain unchanged. Composite, rendered COLR and variable outline paths are deliberately excluded pending separate origin audits. This changes positioned ink bounds for affected valid fonts, not their text advances.

- Prefer validated static GDEF Format 1 and Format 3 (without adjustments) ligature carets in mapped single-run, hard-line, BiDi and mixed-vertical geometry. Preserve authored candidates through family/composite shaping.
- Add `CaretSource` and `source()` getters. Existing exhaustive `CaretQuality` stays unchanged: internal positions retain its conservative `Approximate` value, including font-authored positions. Use the new source getter to distinguish them.
- Correct signed Format 3 coordinates and bound ligature-caret parsing; preserve Coverage index order independently of physical table order. The private Format 3 parser now stores a signed coordinate instead of the incorrectly named unsigned point field.
- Resolve GDEF Format 2 real contour points for unhinted static monochrome TrueType glyphs using a bounded decoder for simple outlines and integer-translation composites. Apply metric-origin correction to X, preserve actual off-curve point indices, and exclude implicit/phantom points. General transformed composites, variable and COLR point resolution remain unsupported.
- Unsupported point-resolution, Device/VariationIndex, variable-face and ambiguous glyph ownership cases retain explicit equal-advance approximation. This does not add wrapping, selection rectangles, cross-run joining or vertical paragraph BiDi. See [HarfBuzz comparison and verification scope](doc/gdef-carets/README.md).

### Compatibility

- Keep Rust 1.91 and the existing feature defaults. Cargo requirements for fontcore 0.0.19 do not select 0.0.20; update the requirement explicitly.

## 0.0.19 - 2026-11-16

### Added

- Add immutable `ShapedText`/`GlyphSource` and mapped face, family and composite shaping without changing existing `GlyphRun`/`PositionedGlyph` fields. Original UTF-8 ranges are conservative contiguous grapheme ownership envelopes, not exact scalar causality; zero-glyph source text remains available.
- Add bounded EGC caret/hit testing, explicit LF/CRLF hard-line layout, horizontal BiDi visual-run layout, and mapped upright/sideways vertical group transforms. Controls retain source positions, isolates preserve joining barriers, and mirroring changes shaping scalars without rewriting source text.
- Add reproducible fixtures, 729 short mixed-input invariant cases, and real-font IPA/ISO-8859/European diagnostic corpora. Diagnostic comparisons are not a claim of full HarfBuzz/browser parity.

### Limits and compatibility

- GDEF font-authored ligature carets are **not implemented**. Internal ligature stops use explicitly labelled equal-advance approximation. Caret points do not imply caret heights, ink hit-testing or selection rectangles.
- Upper line/BiDi/mixed-vertical layouts are single-face. They do not add family fallback, automatic wrapping, directional overrides, cross-run contextual joining or combined vertical paragraph BiDi. With `layout`, run splits that lose joining context (such as Arabic separated by LRM) return `Unsupported` instead of incorrect isolated forms. Existing mapped family/composite shaping remains separately available.
- Pin `unicode-bidi` 0.3.18 and `unicode-bidi-mirroring` 0.4.0 (Unicode 16.0); existing grapheme/joining data are 17.0 and orientation data are 18.0. These are deliberately different versions, not uniform Unicode 18 conformance. Existing script/mark limits remain.
- Preserve Rust 1.91 minimum and existing public signatures. Continue the pre-1.0 0.0.x cadence; Cargo's `fontcore = "0.0.18"` does not select 0.0.19. Update the dependency requirement explicitly. New dependencies use MIT/Apache-2.0 terms; the crate remains `MIT AND Unicode-3.0`.
- Details: [source mapping](doc/mapped-shaping.md), [hard lines](doc/hard-line-layout.md), [BiDi and mixed vertical scope](doc/bidi-and-mixed-vertical.md).

### Shaping fixes and bounded extensions

- Compose the longest renderable canonical prefix for bounded ASCII-Latin NFD clusters, retaining rollback and residual-mark limits; this is not general normalization or full IPA support. See [scope](doc/bounded-latin-composition.md).
- Add transactional Old Hangul tone placement for exactly one U+302E/U+302F on supported old L V [T] graphemes. Variable tone metrics and unsupported contexts stay excluded. See [scope](doc/bounded-hangul-tones.md).

- Extend bounded Old Hangul to Standard top-to-bottom runs only when the chosen vertical GSUB feature belongs to the selected hang Script/LangSys. Preserve authored vertical metrics/GPOS and transactional fallback; see [scope](doc/bounded-vertical-hangul.md).

### Fixed

- Add a bounded horizontal LTR Old Hangul Jamo candidate with explicit script selection and source-category masks. Unsupported contexts fall back transactionally; this is not complete Korean shaping. See [scope and verification](doc/bounded-old-hangul.md).

- Reject multi-input ligatures in scalar localized and Arabic joining substitutions, including ExtensionSubstitution. Preserve valid one-input substitutions and ownership flags; this does not add Indic shaping. See [scope and regression evidence](doc/scalar-localized-substitution.md).

## 0.0.18 - 2026-11-15

### Added

- Explicit single-line horizontal LTR composite fonts with ordered Unicode-range rules, whole-EGC face selection, and rule-local fallback.
- Per-rule positive finite size multipliers and finite signed baseline shifts, with defaults of `1.0` and `0.0`. Size multiplies the requested nominal size before normal face shaping, preserving line-metric normalization. Positive baseline shifts move glyphs upward in output units without scaling the shift or changing advances.
- Adjacent clusters share shaping context only for the same borrowed face object and exactly equal adjustments, including across rule boundaries. Invalid or overflowing effective sizes are rejected; runs using non-default adjustments also reject nonfinite transformed geometry. Existing face/family APIs are unchanged; vertical, multiline and RTL composition remain future work.

### Fixed

- Reject malformed GSUB/GPOS extension headers before following their offsets, preventing recursive extension parsing. Check extension offset arithmetic and preserve valid 32-bit extension targets (see [validation scope](doc/extension-parser-validation.md)); existing public APIs and dependency requirements are unchanged.
- Filter the current input of ordinary GPOS mark attachment lookups using GDEF, including ExtensionPos. Preserve attachment-target search; the final unanchored-origin policy is described below. This is bounded HarfBuzz-compatible filtering, not general mark-layout parity. See [scope and tests](doc/mark-input-filtering.md).

- Keep SVG path clips and gradients in the same translated coordinate system as their positioned glyph, including composite baseline shifts and preceding-span advances. Plain paths retain their existing export format.
- Bound residual kana mark advance suppression to untouched exact-pair EGCs in GPOS faces without GDEF glyph classes. Preserve effective SinglePos/PairPos ownership, nominal positions, raw text exports and no-layout controls. This removes an extra cell, not mark attachment or ink overlap; see [scope](doc/kana-residual-marks.md).

- Keep the nominal base when a variation sequence is unsupported, including raw UVS glyph/SVG rendering wrappers. Prefer exact cmap14 support only after whole-cluster renderability checks; preserve explicit glyph-zero contextual repair, first-selector handling and marked/RTL continuity. Reject missing per-glyph coverage and out-of-range CFF/CFF2 CharStrings during family probing. Add original MIT fixtures; existing public signatures are unchanged. Font-authored unregistered sequences can differ from browser policy.

- Preserve valid bounded kana/modern Hangul composition beside untouched pre-existing missing glyphs. Keep conservative full-run rollback for unusable substituted outputs, including context-only dependencies, ligatures, expansions and identity substitutions. No public provenance API or general normalization change.
- Apply font-authored GPOS `vert` SinglePos adjustments in vertical runs, including unclassified kana marks. Preserve horizontal/sideways behavior, lookup deduplication, GDEF filtering and static-value limits; this does not add vertical PairPos or generic mark fallback, or change public APIs.

- With `layout`, compose 58 exact Unicode 17 canonical kana pairs before cmap when renderable, preserving source spans and existing vertical GSUB; share bounded invalid-GSUB rollback with modern Hangul. Ainu named sequences and raw/no-layout APIs remain unchanged. Add reproducible MIT fixtures, mapping/exclusion proofs and CFF/CFF2 boundary regressions. Existing public APIs and dependency requirements are unchanged.

- Compose complete modern Hangul LV/LVT/LV+T graphemes before cmap when the face has a renderable syllable. Share family probing/rendering, retain original source characters and distinguish source counts from GSUB components. Restore usable original jamo if downstream GSUB invalidates a new composition, without losing composed-only neighbors. Old Hangul, marked/repeated/compatibility jamo, raw APIs and no-layout behavior remain outside the change.
- Add reproducible original MIT Hangul fixtures, exhaustive 11,172-syllable algorithm checks, direct/family/orientation regressions and CFF/CFF2 missing-target guards. Existing public APIs and dependency requirements are unchanged.

- Add font-aware, transactional Unicode 17 canonical Tibetan decomposition and bounded ordering for fully collapsed consonant/subjoined forms and UU / AA+U / U+AA. Preserve original source/grapheme ownership independently of normalized glyph components and retain originals when coverage or stack validation fails.
- Pin official normalization data with offline hash/generator checks and independent Rust tests. Add MIT fixtures for canonical equivalence, selectors, rollback, missing components, original-grapheme family selection and orientation. II/vocalic R/L/reversed II, compatibility forms and mixed/punctuation runs remain outside this normalization plan. Bounded upper-stack handling is described below. Existing public APIs and dependency requirements are unchanged.

- Add a transactional, whole-run Tibetan `tibt` GSUB plan for ordered nondecomposable single-glyph stacks and simple-vowel alternates. Preserve whole-run presentation context, explicit language selection, and legacy output for mixed/unsupported/incomplete runs. Use exact no-excluded-glyph GDEF proofs, with the bounded upper-stack filtered-context exception described below; general mark skipping remains unsupported; canonical preprocessing is bounded as described above.
- Keep family fallback safe when an isolated Tibetan support probe and a later grouped run choose different shaping paths, by requiring coverage in both. Add reproducible MIT fixtures for stages, ownership, filtering, rollback, context, required features, orientation and missing-glyph fallback. This substitution path does not add GPOS or change existing public APIs or dependency requirements.

- Position adjacent, unligated Tibetan consonant/simple-vowel pairs using `tibt` `abvm`/`blwm` MarkToBase anchors only after existing mark attachment fails. Preserve locale selection and GDEF filtering; this anchor fallback itself does not cover ligated stacks or normalization.

- Select RTL Arabic-style joining forms from pinned Unicode Joining_Type values, rather than font feature availability or immediate glyph neighbors. Transparent marks, tatweel and join controls keep their source-character semantics through ccmp expansion/contraction. Add synthetic public-API regressions; this does not add AAT, full bidi, Syriac joining groups, or general mark-skipping GSUB.

- Apply LTR contextual GSUB and sequence-aware vertical/mixed/sideways substitutions in font-authored LookupList order, preserving source and ligature component metadata through size changes. Keep one orientation feature per route and unchanged layout-disabled behavior.
- Correct context/chaining format 1 record parsing, matched no-op rules, reverse Extension traversal, and bounded nested execution. GDEF-proven mark-free runs retain flagged ligatures; general skip-over-mark GSUB remains unsupported.
- Add small reproducible MIT fixtures for contextual features, IVS cleanup order, nested expansion, required ligatures, orientation selection, and mark anchors. Raw scalar APIs and dependency requirements are unchanged. See the EN/JA feature status for shaping and filtering limits.

### Parser and mark-layout fixes

- Bound SFNT GSUB/GPOS readers to declared table lengths, rejecting offsets that escape a layout table rather than reading adjacent font data.
- Use actual GPOS anchors for mark attachment origins. With GPOS present, unanchored marks retain cursor/authored placement instead of a synthetic GDEF origin; preserve the legacy no-GPOS fallback.
- Select bounded MarkToMark predecessors separately for each lookup with its own GDEF filtering. Preserve original single-source mark ownership through SingleSubst, and keep expansion/contraction and uncertain provenance outside the bounded path. See [scope and tests](doc/mkmk-predecessor-search.md).
- Add internal, opt-in filtered GSUB contexts for the bounded Tibetan plan, preserving physical glyph slots, source ownership and transactional rollback. This is not general skip-over-mark GSUB support.
- Support a bounded Tibetan stack plus one of six upper vowels only with exact Base+Mark ownership and a font-authored `abvm` Base anchor. Preserve ordinary mark priority, locale, filtering and geometry; reject unsupported normalization, uncertain ownership, missing anchors and mixed-script/unsupported runs transactionally; admitted old and new Tibetan neighbors may share the same transaction. See [verification](doc/testing.md#bounded-tibetan-upper-stack-proof-0018).

### Compatibility and verification

- Continue the existing pre-1.0 version cadence at 0.0.18. Composite-font types and methods are additive; existing public signatures, features, dependency requirements, `MIT AND Unicode-3.0` licensing and Rust 1.91 minimum are retained. This is not an API-stability guarantee. Corrected shaping, fallback, metrics and SVG geometry can change output; malformed layout tables can now be rejected earlier.
- Cargo's `fontcore = "0.0.17"` requirement does not select 0.0.18. Update the requirement explicitly to use 0.0.18.
- Keep normal tests self-contained with original MIT synthetic fixtures. Unicode normalization, joining and grapheme data remain pinned to 17.0.0, separately from 18.0.0 scalar orientation/enclosing-mark data. Offline generator/hash checks, feature-matrix tests and the Rust 1.91 CI job cover these boundaries; see [testing](doc/testing.md) and [Unicode provenance](data/unicode/README.md).
- Composite fonts remain explicit, single-line horizontal LTR only. Bounded script fixes do not establish full Tibetan/Arabic/Korean shaping, BiDi, AAT or broad HarfBuzz/browser parity. See the [feature status](doc/feature-status.md) for exact exclusions.

## 0.0.17 - 2026-11-14

### Added

- Explicit LTR tate-chu-yoko cell APIs: `shape_tate_chu_yoko_ltr`, `measure_tate_chu_yoko_ltr`, `measure_layout_tate_chu_yoko_ltr`, and `render_svg_tate_chu_yoko_ltr`. They fit a single horizontal run into one upright, scaled-em cell without enlarging it or changing the engine's shaping policy.
- Run all-feature library, integration, and documentation tests in CI on stable Rust and the Rust 1.91 minimum, including feature-gated CFF2, SVG-font, and raw API regressions.

### Fixed

- Apply GPOS PairPos formats 1/2 and Extension lookups with per-lookup GDEF filtering and neighbor selection. Preserve first-match zero records and class-0 matches, accumulate both ValueRecords across distinct lookups without intermediate i16 saturation, and advance the scan cursor according to ValueFormat2 presence. Existing SinglePos and attached-mark advance adjustments are retained.
- Apply horizontal HVAR and gvar metric deltas once, using HVAR advance/LSB entries when available, retaining gvar bearings for a missing optional LSB map, and respecting authoritative mapped-zero values. Cover implicit and explicit advance mappings, including nonidentity maps.
- Apply composite-glyph gvar tuples to component indices and phantom points rather than flattened outline points. Preserve sparse component semantics, selected-face metrics, child-only variations, per-field HVAR/VVAR precedence, and fractional nested XY offsets until the final integer outline conversion. Do not treat `ROUND_XY_TO_GRID` as design-unit rounding in the unhinted path.

### Compatibility

- Preserve existing public signatures, public structs/enums, feature flags, dependencies, licensing, and the Rust 1.91 minimum; the four tate-chu-yoko methods are additive. Corrected positioning, outlines, advances, and bearings can change rendered output, measurement, and SVG bounds.
- This is a version boundary before multi-font composition APIs. Composite glyphs within one face are not composite fonts or multi-face fallback.
- Update dependency requirements explicitly: Cargo's `fontcore = "0.0.16"` requirement does not select 0.0.17.

### Verification and limits

- Add self-contained MIT synthetic fixtures and integration regressions for tate-chu-yoko, PairPos filtering/cursor/ValueRecord semantics, HVAR/gvar metric selection, and composite gvar. The committed composite-gvar oracle was generated independently with fontTools 4.68.0. Normal tests need neither fontTools nor installed fonts; verification instructions and fixture checksums are in `doc/testing.md` and `tests/fixtures/manifest.toml`.
- Tate-chu-yoko is explicit, single-face, single-line, and LTR only. It supports current-color, clip-free filled paths and fits advance width without clipping overhanging ink. Automatic digit grouping, BiDi, multi-font fallback, and multiline composition are not implemented.
- Point-attached composites retain the legacy unvaried-outline fallback; correct point matching is not implemented. `USE_MY_METRICS` inherited phantom positions/hinting are absent: its own phantom deltas are ignored while supported XY outlines vary, with `hmtx`/HVAR and `vmtx`/VVAR metric fallback. Simple-glyph rounding and the public integer outline representation are unchanged; arbitrary rotated/sheared composites are not validated.
- GPOS mark attachment keeps its existing separate filtering behavior. Device/VariationIndex adjustments and broad real-font/HarfBuzz parity remain unimplemented or unverified, respectively. See `doc/feature-status.md` for the detailed support boundaries.

## 0.0.16 - 2026-11-11

### Compatibility

- Update the published `bin-rs` dependency to 0.1.0. Callers passing `bin-rs` readers to low-level APIs must also use `bin-rs` 0.1.0; reader types from `bin-rs` 0.0.11, used by fontcore 0.0.15, are not interchangeable.
- Preserve the high-level APIs, legacy raw API names, default and optional features, and Rust 1.91 minimum. This release changes dependency metadata only; font parsing and shaping code is unchanged.

## 0.0.15 - 2026-11-10

### Compatibility and fixes

- Update the published `bin-rs` dependency to 0.0.11. Callers passing `bin-rs` readers to low-level APIs must also use `bin-rs` 0.0.11; reader types from `bin-rs` 0.0.9, used by published fontcore 0.0.14, are not interchangeable.
- Preserve name-table UTF-16 byte-length handling with the updated reader API, including rejection of odd byte lengths.
- Read the fixed-size OS/2 PANOSE and vendor-ID fields with the updated reader API’s exact-read method.
- Add a UTF-16 name-table regression test. The Rust 1.91 minimum and public feature set are unchanged.

## 0.0.14 - 2026-11-10

### Compatibility and licensing

- Require Rust 1.91 or later, aligned with WML2. CI verifies the minimum version on native and WebAssembly targets.
- Include pinned Unicode data under Unicode-3.0. The package license expression is now `MIT AND Unicode-3.0`; the Rust implementation remains MIT licensed.
- Preserve existing raw API enum names. Header and glyph string formatting now uses `Display` and the standard `ToString` implementation.

### Added

- GPOS SinglePos adjustments and explicit sideways-LTR and mixed vertical-LTR shaping, measurement, and SVG APIs.
- A public vertical-orientation query using pinned Unicode 18.0.0 data.
- Extended grapheme boundaries using pinned Unicode 17.0.0 data and unicode-segmentation 1.13.3, with complete upstream boundary test data.

### Fixed

- Vertical flow without font metrics, vertical origins for TrueType, CFF, CFF2, and static COLR v0, and application of vertical variation metrics.
- Legacy vertical GSUB feature selection, SingleSubst format 1 glyph deltas, lookup ordering, and chaining.
- GPOS mark and pair Y-coordinate handling, plus ZWJ/control and grapheme-aware layout behavior.
- Name-table language-tag offsets and UTF-16 decoding, including rejection of odd byte lengths.

### Verification

- Make normal tests self-contained with committed synthetic font fixtures; keep external font-corpus tests opt-in.
- Add regression coverage for the changes above and preserve the documented limitations in `doc/feature-status.md` and `doc/implementation-status.md`.
