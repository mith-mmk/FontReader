[![crates.io](https://img.shields.io/crates/v/fontcore)](https://crates.io/crates/fontcore) ![license](https://img.shields.io/crates/l/fontcore)

# Rust向け fontcore

fontcore は、フォントを読み込み、face を選び、文字列を shaping し、SVG を出力するための Rust ライブラリです。

English: [README.md](README.md)

単一フェイス・単一行の明示的な混在縦書き LTR には、`shape_vertical_mixed_ltr` と
対応する計測・SVG API を使用できます。
[使用例](doc/api-recipes.ja.md#混在縦書き-ltr-のシェーピング計測svg)と
[対応範囲](doc/feature-status.ja.md#明示的な混在縦書き-ltr-アウトライン)を参照してください。

**0.1.0** では、構造化エラー型 `FontError`、`FontFile`/`FontFace` の O(1) 共有と境界付きキャッシュ、選択範囲・キャレット・IME 候補窓向け矩形 API（`TextRect`）、日本語禁則・縦書き多段・ルビ／傍点レイアウト（`VerticalWrappedLayout`, `AnnotatedLineLayout`）、COLR v1 / CFF2 / OpenType SVG、UAX #24 スクリプト分割、南アジア系 Indic 10 スクリプトおよび東南アジア系スクリプト整形に対応しています。詳細は [CHANGELOG.md](CHANGELOG.md) および [doc/feature-status.ja.md](doc/feature-status.ja.md) を参照してください。

## 最初に使うAPI

通常は次の 3 つから始めれば十分です。

- `FontFile`
  - フォントファイル、TTC、メモリ上の bytes を開く入口
  - face を選ぶ
- `FontFace`
  - 1 face を表す
  - `family()`, `full_name()`, `weight()`, `is_italic()` などの metadata を持つ
- `FontEngine`
  - shaping、measure、SVG 出力を担当
  - 方向、locale、variant、variable-font axis の指定もここが主な入口

旧来の低レイヤ parser API は `features = ["raw"]` で引き続き利用できます。

フォントに依存しない Unicode 18.0.0 の縦書きプロパティには
`vertical_orientation(char)` と `VerticalOrientation` を使えます。機能フラグは不要で、
自動的な混在縦書きのレイアウトは行いません。
[使用例](doc/api-recipes.ja.md#unicode-の縦書きプロパティを調べる)と
[Unicode データ・ライセンス](data/unicode/README.md)を参照してください。

シェーピングとファミリーフォールバックの境界には、`unicode-segmentation = "=1.13.3"`
による **Unicode 17.0.0** の拡張書記素クラスタを使用します。Unicode 18.0.0 の
スカラー単位の縦書きプロパティとは別です。この分割処理自体は混在縦書きや完全なシェーピング・
BiDi を追加するものではありません。[境界の動作](doc/feature-status.ja.md#拡張書記素クラスタの境界)を参照してください。

## 対応フォーマット

- TrueType
- OpenType / CFF
- TTC
- WOFF
- WOFF2

default feature には `layout` と `cff` が含まれます。

## feature

- `layout`
  - GSUB / GPOS を使った shaping
  - 縦書き、RTL、locale、variant 指定
  - [範囲を限定したチベット文字の置換 run](doc/feature-status.ja.md#範囲を限定したチベット文字の置換-run)。フォントの成分 coverage を確認する限定的な canonical 正規化に対応します。積み重ね＋上母音1個には、正確な Base+Mark 所有関係とフォントの `abvm` Base anchor が必要です。AA＋上母音、別文字体系・空白を含む run、一般的な mark skipping は対象外です。
  - [範囲を限定した仮名の canonical 合成](doc/feature-status.ja.md#範囲を限定した仮名の-canonical-合成)。濁点・半濁点の58組で元の文字と縦書き処理を維持します。canonical な合成先がないアイヌ語 named sequence は変更しません。
  - [範囲を限定した現代ハングル合成](doc/feature-status.ja.md#範囲を限定した現代ハングル合成)。合成先を持つ face で現代 LV/LVT/LV+T 書記素を合成します。古ハングル、声調、韓国語全般の shaping は対象外です。
- `cff`
  - OpenType / CFF outline
- `raw`
  - 旧来の低レイヤ parser API
- `svg-fonts`
  - OpenType `SVG ` テーブルを glyph layer に変換する暫定サポート
  - 現状は `EmojiOneColor.otf` と `NotoColorEmoji-Regular.ttf` を主対象に回帰テスト済み
  - 単純 shape は path 化し、path 化できない payload は `GlyphLayer::Svg` として保持
  - path への完全展開や CSS / text 解釈は未対応

## 導入

最小サポート Rust バージョン（MSRV）は、WML2 に合わせて **1.91** です。

```toml
[dependencies]
fontcore = "0.1.0"
```

低レイヤ parser API も必要な場合:

```toml
[dependencies]
fontcore = { version = "0.1.0", features = ["raw"] }
```

SVG emoji font の暫定サポートも使う場合:

```toml
[dependencies]
fontcore = { version = "0.1.0", features = ["svg-fonts"] }
```

## 最小サンプル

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

## よく使う処理

- metadata 表示
  - `face.family()`
  - `face.full_name()`
  - `face.weight()`
  - `face.is_italic()`
- shaping
  - `engine.shape(text)`
- 幅の計測
  - `engine.measure(text)`
- SVG 出力
  - `engine.render_svg(text)`
- 縦書き
  - `engine.with_vertical_flow()`
- RTL shaping
  - `engine.with_right_to_left()`
- GSUB variant 指定
  - `engine.with_font_variant(...)`
- variable-font axis 指定
  - `face.variation_axes()`
  - `engine.with_variation("wght", 700.0)`

用途別の実行例は [doc/api-recipes.ja.md](doc/api-recipes.ja.md) にまとめています。

## SVG color font について

`sbix` は raster layer、`COLR/CPAL` は path layer、`SVG ` テーブルは `svg-fonts` 有効時のみ path layer 化を優先し、必要な場合だけ `Svg` layer を保持します。

現状の `svg-fonts` は、単純な `path` / `rect` / `circle` / `ellipse` / `line` / `polyline` / `polygon` を `PathGlyphLayer` に変換し、`defs` / `use`、`fill` / `fill-rule` / `stroke` / `stroke-width`、`clipPath` / `clip-path`、単純な `mask`、`translate` / `scale` / `rotate` / `skewX` / `skewY` / `matrix`、`linearGradient` / `radialGradient` / `stop`、`gradientUnits` / `gradientTransform` の最小保持まで入っています。path 化できない payload だけでなく、`pattern` / 複雑な `mask` / `filter` など未対応構文を含む payload も `GlyphLayer::Svg` fallback を併置します。

`paintcore` 側の renderer は 0.0.13 系の公開型に追随し、`clip_commands` と gradient paint も `fontcore -> paintcore` 変換で保持される前提です。

詳細仕様と `paintcore` への受け渡し境界は [doc/SVFONTSPEC.md](doc/SVFONTSPEC.md) にまとめています。

## examples

`raw` なしで使える高レベル example:

- `api_overview`
- `fontmetadata`
- `fontcore`

`--features raw` が必要な低レイヤ inspection example:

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

共通 CLI 引数:

- `-f`, `--font`: フォントファイル
- `-d`, `--dir`: フォントディレクトリ
- `-i`, `--index`: コレクション中の face index
- `-o`, `--output`: 出力ファイル
- `-s`, `--string`: 文字列を直接指定
- `-t`, `--text-file`: テキストファイル
- `--vertical`: 縦書き
- `--variant`: `jp78`, `jp90`, `trad`, `nlck` などの variant 指定

高レベル example:

```bash
cargo run --example api_overview -- -f path/to/font.ttf -s "Hello"
```

`raw` example:

```bash
cargo run --example fontheader --features raw -- -f path/to/font.otf
```

## `cargo doc`

公開API には rustdoc を付けています。

```bash
cargo doc --no-deps
```

そのまま開く場合:

```bash
cargo doc --no-deps --open
```

まず見るとよい型:

- `FontFile`
- `FontFace`
- `FontEngine`
- `FontFamily`
- `FontVariant`
- `ShapingPolicy`

## WebAssembly

`wasm32-unknown-unknown` でも利用できます。

- `load_font_from_buffer()` または `load_font(FontSource::Buffer(...))` を使ってください
- `load_font_from_file()` と `load_font_from_net()` は `wasm32` では `ErrorKind::Unsupported`

## ドキュメント一覧

- 追加ドキュメントの入口: [doc/README.ja.md](doc/README.ja.md)
- 公開APIレシピ: [doc/api-recipes.ja.md](doc/api-recipes.ja.md)
- 実装状況と制限事項: [doc/feature-status.ja.md](doc/feature-status.ja.md)
- CFF2 調査メモ: [doc/cff2-investigation.ja.md](doc/cff2-investigation.ja.md)
