#[cfg(feature = "layout")]
mod composition;
#[cfg(feature = "layout")]
mod hangul;
#[cfg(feature = "layout")]
mod indic;
#[cfg(feature = "layout")]
mod kana;
#[cfg(feature = "layout")]
mod latin;
#[cfg(all(test, feature = "layout"))]
mod mkmk_tests;
#[cfg(feature = "layout")]
mod sea;
#[cfg(feature = "layout")]
mod tibetan;

use base64::{engine::general_purpose, Engine as _};
use bin_rs::reader::{BinaryReader, BytesReader};
use std::collections::HashMap;
#[cfg(debug_assertions)]
use std::fs::File;
use std::io::{Error, ErrorKind, SeekFrom};
use std::path::PathBuf;

#[cfg(feature = "svg-fonts")]
use crate::commands::SvgGlyphLayer;
use crate::commands::{
    Command as DrawCommand, FontMetrics as DrawFontMetrics, Glyph, GlyphBounds, GlyphFlow,
    GlyphLayer, GlyphMetrics as DrawGlyphMetrics, GlyphPaint, GlyphRun, PathGlyphLayer,
    PositionedGlyph, RasterGlyphLayer,
};
use crate::fontheader;
use crate::limits::DecodeLimits;
use crate::opentype::color::sbix;
use crate::opentype::color::svg;
use crate::opentype::color::{colr, cpal};
#[cfg(feature = "layout")]
use crate::opentype::extentions::gdef;
#[cfg(feature = "layout")]
use crate::opentype::extentions::gpos;
#[cfg(feature = "layout")]
use crate::opentype::extentions::gsub;
use crate::opentype::outline::glyf::ParsedGlyph;
use crate::opentype::platforms::PlatformID;
use crate::opentype::requires::cmap::CmapEncodings;
use crate::opentype::requires::hhea::Hhea;
use crate::opentype::requires::hmtx::LongHorMetric;
use crate::opentype::requires::name::NameID;
use crate::opentype::requires::vhea::Vhea;
use crate::opentype::requires::vmtx::VerticalMetric;
use crate::opentype::requires::*;
use crate::opentype::{outline::*, OTFHeader};
use crate::util::sniff_encoded_image_dimensions;

#[cfg(debug_assertions)]
use std::io::{BufWriter, Write};

#[cfg(feature = "svg-fonts")]
pub(crate) fn svg_document_to_glyph_layers(
    document: &svg::SvgGlyphDocument,
    scale_x: f32,
    scale_y: f32,
) -> Vec<GlyphLayer> {
    let path_layers = crate::svgparse::svg_to_path_layers(&document.payload, scale_x, scale_y);
    let keep_svg_fallback = crate::svgparse::svg_requires_svg_fallback(&document.payload);
    if !path_layers.is_empty() {
        let mut layers: Vec<GlyphLayer> = path_layers.into_iter().map(GlyphLayer::Path).collect();
        if keep_svg_fallback {
            layers.push(GlyphLayer::Svg(SvgGlyphLayer {
                document: document.payload.clone(),
                view_box_min_x: document.view_box_min_x * scale_x,
                view_box_min_y: document.view_box_min_y * scale_y,
                view_box_width: document.view_box_width * scale_x,
                view_box_height: document.view_box_height * scale_y,
                width: (document.view_box_width * scale_x).abs().max(1.0),
                height: (document.view_box_height * scale_y).abs().max(1.0),
                offset_x: 0.0,
                offset_y: 0.0,
            }));
        }
        return layers;
    }

    vec![GlyphLayer::Svg(SvgGlyphLayer {
        document: document.payload.clone(),
        view_box_min_x: document.view_box_min_x * scale_x,
        view_box_min_y: document.view_box_min_y * scale_y,
        view_box_width: document.view_box_width * scale_x,
        view_box_height: document.view_box_height * scale_y,
        width: (document.view_box_width * scale_x).abs().max(1.0),
        height: (document.view_box_height * scale_y).abs().max(1.0),
        offset_x: 0.0,
        offset_y: 0.0,
    })]
}

#[derive(Debug, Clone)]
pub enum PathCommand {
    MoveTo { x: f64, y: f64 },
    LineTo { x: f64, y: f64 },
    QuadTo { cx: f64, cy: f64, x: f64, y: f64 },
    ClosePath,
}

#[derive(Debug, Clone)]
pub enum BitmapGlyphFormat {
    Png,
    Jpeg,
}

#[derive(Debug, Clone)]
pub struct BitmapGlyphCommands {
    pub offset_x: f64,
    pub offset_y: f64,
    pub width: f64,
    pub height: f64,
    pub format: BitmapGlyphFormat,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct GlyphCommands {
    pub ch: char,
    pub glyph_id: usize,
    pub origin_x: f64,
    pub origin_y: f64,
    pub advance_width: f64,
    pub commands: Vec<PathCommand>,
    pub bitmap: Option<BitmapGlyphCommands>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlyphFormat {
    OpenTypeGlyph,
    CFF,
    CFF2,
    SVG,
    Bitmap,
    Unknown,
}

// Explicit per-call routes keep mixed upright text away from legacy vrt2.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TextRunMode {
    Standard,
    SidewaysLtr,
    MixedUpright,
}

#[derive(Debug, Clone)]

pub enum FontLayout {
    Horizontal(HorizontalLayout),
    Vertical(VerticalLayout),
    Unknown,
}

#[derive(Debug, Clone)]
pub struct GriphData {
    glyph_id: usize,
    pub(crate) open_type_glyf: Option<OpenTypeGlyph>,
}

#[derive(Debug, Clone)]
pub struct OpenTypeGlyph {
    layout: FontLayout,
    glyph: FontData,
    variation_coords: Vec<f32>,
}

#[derive(Debug, Clone)]
pub enum FontData {
    Glyph(glyf::Glyph),
    ParsedGlyph(glyf::ParsedGlyph),
    CFF(Vec<u8>),
    CFF2(Vec<u8>),
    SVG(String),
    Bitmap(String, Vec<u8>),
}

#[derive(Debug, Clone)]
pub struct Font {
    pub font_type: fontheader::FontHeaders,
    pub(crate) outline_format: GlyphFormat,
    pub(crate) cmap: Option<CmapEncodings>, // must
    pub(crate) head: Option<head::Head>,    // must
    pub(crate) hhea: Option<hhea::Hhea>,    // must
    pub(crate) hmtx: Option<hmtx::Hmtx>,    // must
    pub(crate) maxp: Option<maxp::Maxp>,    // must
    pub(crate) name: Option<name::Name>,    // must
    pub(crate) name_table: Option<name::NameTable>,
    pub(crate) os2: Option<os2::OS2>,    // must
    pub(crate) post: Option<post::Post>, // must
    pub(crate) fvar: Option<fvar::Fvar>,
    pub(crate) avar: Option<avar::Avar>,
    pub(crate) gvar: Option<gvar::Gvar>,
    pub(crate) loca: Option<loca::Loca>, // openType font, CFF/CFF2 none
    pub(crate) glyf: Option<glyf::Glyf>, // openType font, CFF/CFF2 none
    #[cfg(feature = "cff")]
    pub(crate) cff: Option<cff::Cff>, // CFF font, openType none
    pub(crate) hvar: Option<hvar::Hvar>,
    pub(crate) mvar: Option<mvar::Mvar>,
    pub(crate) colr: Option<colr::Colr>,
    pub(crate) cpal: Option<cpal::Cpal>,
    #[cfg(feature = "layout")]
    pub(crate) gdef: Option<gdef::Gdef>,
    #[cfg(feature = "layout")]
    pub(crate) gpos: Option<gpos::Gpos>,
    #[cfg(feature = "layout")]
    pub(crate) gsub: Option<gsub::Gsub>,
    pub(crate) svg: Option<svg::Svg>,
    pub(crate) sbix: Option<sbix::Sbix>,
    pub(crate) vhea: Option<vhea::Vhea>,
    pub(crate) vvar: Option<vvar::Vvar>,
    pub(crate) vmtx: Option<vmtx::Vmtx>,
    vorg: Option<vorg::Vorg>,
    pub(crate) more_fonts: Vec<Font>,
    current_font: usize,
}

#[derive(Debug, Clone, Copy)]
enum ResolvedTextUnit {
    // Invisible isolate boundary: no advance, no cross-boundary shaping/GPOS.
    Boundary,
    Glyph(ResolvedGlyph),
    Newline,
    Tab,
}

#[derive(Debug, Clone)]
pub(crate) enum ParsedTextUnit {
    Glyph {
        text: String,
        ch: char,
        variation_selector: char,
    },
    Newline,
    Tab,
}

/// Internal mapped result; caret distances are measured positively from each
/// glyph's logical pen, before whole-run rotation/translation.
#[derive(Debug, Clone)]
pub(crate) struct MappedGlyphOutput {
    pub(crate) run: GlyphRun,
    pub(crate) ranges: Vec<std::ops::Range<usize>>,
    pub(crate) ligature_carets: Vec<Option<Vec<f32>>>,
}
impl MappedGlyphOutput {
    fn into_tuple(self) -> (GlyphRun, Vec<std::ops::Range<usize>>) {
        (self.run, self.ranges)
    }
}

#[derive(Debug, Clone, Copy)]
struct ResolvedGlyph {
    // Original UTF-8 envelope, independent of run-local shaping ownership.
    byte_start: usize,
    byte_end: usize,
    // Public source character remains from the original text.
    ch: char,
    // Internal scalar used for shaping classification, never source reporting.
    #[cfg(feature = "layout")]
    shaping_ch: char,
    // Original scalar interval within this run, independent of glyph count.
    // Decomposition copies ownership; composition owns the complete grapheme.
    #[cfg(feature = "layout")]
    source_start: usize,
    #[cfg(feature = "layout")]
    source_end: usize,
    // Nominal sources and proven class-preserving single substitutions retain
    // their original grapheme; this never represents ligature components.
    #[cfg(feature = "layout")]
    simple_mkmk_cluster: Option<usize>,
    #[cfg(feature = "layout")]
    kana_residual_mark: bool,
    // Selected abvm Base anchor, certified after bounded Tibetan ownership checks.
    #[cfg(feature = "layout")]
    tibetan_upper_anchor: Option<gpos::MarkAttachmentAdjustment>,
    glyph_id: usize,
    prefer_color: bool,
    ligature_components: u16,
    // Original bounded Tibetan grapheme, independent of post-GSUB source IDs.
    tibetan_cluster: Option<usize>,
}

#[derive(Debug, Clone, Copy, Default)]
struct GlyphPositionAdjustment {
    authored_pair: bool,
    placement_x: f32,
    placement_y: f32,
    advance_x: f32,
    advance_y: f32,
}

#[derive(Debug, Clone, Copy)]
struct GlyphAttachmentPlacement {
    glyph_index: usize,
    adjustment: GlyphPositionAdjustment,
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct TextUnitSupport {
    pub(crate) has_glyph: bool,
    pub(crate) has_outline: bool,
    pub(crate) has_color: bool,
}

impl TextUnitSupport {
    pub(crate) fn is_supported(self) -> bool {
        self.has_glyph && (self.has_outline || self.has_color)
    }
}

impl Font {
    fn empty() -> Self {
        Self {
            font_type: fontheader::FontHeaders::Unknown,
            outline_format: GlyphFormat::Unknown,
            cmap: None,
            head: None,
            hhea: None,
            hmtx: None,
            maxp: None,
            name: None,
            name_table: None,
            os2: None,
            post: None,
            fvar: None,
            avar: None,
            gvar: None,
            loca: None,
            glyf: None,
            #[cfg(feature = "cff")]
            cff: None,
            hvar: None,
            mvar: None,
            colr: None,
            cpal: None,
            #[cfg(feature = "layout")]
            gdef: None,
            #[cfg(feature = "layout")]
            gpos: None,
            #[cfg(feature = "layout")]
            gsub: None,
            sbix: None,
            svg: None,
            vhea: None,
            vvar: None,
            vmtx: None,
            vorg: None,
            more_fonts: Vec::new(),
            current_font: 0,
        }
    }

    pub fn get_name_list(&self, locale: &String) -> HashMap<u16, String> {
        let Some(name_table) = self.current_name_table() else {
            return HashMap::new();
        };
        let platform_id = PlatformID::Windows;
        let name = name_table.get_name_list(locale, platform_id);
        if name.is_empty() {
            let platform_id = PlatformID::Macintosh;
            name_table.get_name_list(locale, platform_id)
        } else {
            name
        }
    }

    pub fn get_font_from_file(filename: &PathBuf) -> Result<Self, Error> {
        Self::get_font_from_file_with_limits(filename, &DecodeLimits::default())
    }

    pub fn get_font_from_file_with_limits(
        filename: &PathBuf,
        limits: &DecodeLimits,
    ) -> Result<Self, Error> {
        font_load_from_file_with_limits(filename, limits)
    }

    pub fn get_font_from_buffer(fontdata: &[u8]) -> Result<Self, Error> {
        Self::get_font_from_buffer_with_limits(fontdata, &DecodeLimits::default())
    }

    pub fn get_font_from_buffer_with_limits(
        fontdata: &[u8],
        limits: &DecodeLimits,
    ) -> Result<Self, Error> {
        limits.validate_input(fontdata.len())?;
        let mut reader = BytesReader::new(fontdata);
        let font_type = fontheader::get_font_type(&mut reader)?;
        match &font_type {
            fontheader::FontHeaders::OTF(header) => {
                validate_sfnt_table_records(fontdata, header, limits)?;
            }
            fontheader::FontHeaders::TTC(header) => {
                for face in header.font_collection.iter() {
                    validate_sfnt_table_records(fontdata, face, limits)?;
                }
            }
            _ => {}
        }
        if let fontheader::FontHeaders::WOFF(header) = &font_type {
            validate_woff_buffer(fontdata, header, limits)?;
        }
        if let fontheader::FontHeaders::WOFF2(header) = font_type {
            let declared_length = header.length as usize;
            if declared_length > fontdata.len() {
                return Err(Error::new(
                    ErrorKind::UnexpectedEof,
                    format!(
                        "WOFF2 buffer is shorter than declared length: {} < {}",
                        fontdata.len(),
                        declared_length
                    ),
                ));
            }
            if header.total_sfnt_size as usize > limits.max_total_decompressed_bytes {
                return Err(crate::limits::resource_limit(
                    "WOFF2 decoded font",
                    header.total_sfnt_size as usize,
                    limits.max_total_decompressed_bytes,
                ));
            }
            let mut input = &fontdata[..declared_length];
            let ttf = woff2::decode::convert_woff2_to_ttf(&mut input).map_err(|err| {
                Error::new(
                    ErrorKind::InvalidData,
                    format!("Failed to decode WOFF2 font: {err}"),
                )
            })?;
            limits.validate_input(ttf.len())?;
            return Self::get_font_from_buffer_with_limits(&ttf, limits);
        }

        reader.seek(SeekFrom::Start(0))?;
        font_load(&mut reader, limits)
    }

    pub(crate) fn get_h_metrix_with_coords(&self, id: usize, coordinates: &[f32]) -> LongHorMetric {
        if self.current_font == 0 {
            let mut metric = self
                .hmtx
                .as_ref()
                .map(|hmtx| hmtx.get_metrix(id))
                .unwrap_or(LongHorMetric {
                    advance_width: 0,
                    left_side_bearing: 0,
                });
            if let Some(hvar) = self.hvar.as_ref() {
                if let Some(delta) = hvar.advance_offset(id, coordinates) {
                    metric.advance_width = apply_u16_delta(metric.advance_width, delta);
                }
                if let Some(delta) = hvar.left_side_bearing_offset(id, coordinates) {
                    metric.left_side_bearing = apply_i16_delta(metric.left_side_bearing, delta);
                }
            }
            metric
        } else {
            let font = &self.more_fonts[self.current_font - 1];
            let mut metric = font
                .hmtx
                .as_ref()
                .map(|hmtx| hmtx.get_metrix(id))
                .unwrap_or(LongHorMetric {
                    advance_width: 0,
                    left_side_bearing: 0,
                });
            if let Some(hvar) = font.hvar.as_ref() {
                if let Some(delta) = hvar.advance_offset(id, coordinates) {
                    metric.advance_width = apply_u16_delta(metric.advance_width, delta);
                }
                if let Some(delta) = hvar.left_side_bearing_offset(id, coordinates) {
                    metric.left_side_bearing = apply_i16_delta(metric.left_side_bearing, delta);
                }
            }
            metric
        }
    }

    pub(crate) fn get_v_metrix_with_coords(
        &self,
        id: usize,
        coordinates: &[f32],
    ) -> VerticalMetric {
        if self.current_font == 0 {
            let mut metric = self
                .vmtx
                .as_ref()
                .map(|vmtx| vmtx.get_metrix(id))
                .unwrap_or(VerticalMetric {
                    advance_height: 0,
                    top_side_bearing: 0,
                });
            if let Some(vvar) = self.vvar.as_ref() {
                if let Some(delta) = vvar.advance_offset(id, coordinates) {
                    metric.advance_height = apply_u16_delta(metric.advance_height, delta);
                }
                if let Some(delta) = vvar.top_side_bearing_offset(id, coordinates) {
                    metric.top_side_bearing = apply_i16_delta(metric.top_side_bearing, delta);
                }
            }
            metric
        } else {
            let font = &self.more_fonts[self.current_font - 1];
            let mut metric = font
                .vmtx
                .as_ref()
                .map(|vmtx| vmtx.get_metrix(id))
                .unwrap_or(VerticalMetric {
                    advance_height: 0,
                    top_side_bearing: 0,
                });
            if let Some(vvar) = font.vvar.as_ref() {
                if let Some(delta) = vvar.advance_offset(id, coordinates) {
                    metric.advance_height = apply_u16_delta(metric.advance_height, delta);
                }
                if let Some(delta) = vvar.top_side_bearing_offset(id, coordinates) {
                    metric.top_side_bearing = apply_i16_delta(metric.top_side_bearing, delta);
                }
            }
            metric
        }
    }

    pub fn get_vertical_layout(&self, id: usize) -> Option<VerticalLayout> {
        self.get_vertical_layout_with_coords(id, &[])
    }

    pub fn get_vertical_layout_with_coords(
        &self,
        id: usize,
        coordinates: &[f32],
    ) -> Option<VerticalLayout> {
        let vhea = self.current_vhea();
        if let (Some(vhea), Some(_)) = (vhea, self.current_vmtx()) {
            let mut v_metrix = self.get_v_metrix_with_coords(id, coordinates);
            if let Some(variation) = self.current_gvar_variation(id, coordinates) {
                if let Some(metric) = variation.vertical_metric {
                    v_metrix = metric;
                }
            }
            Some(VerticalLayout {
                tsb: v_metrix.top_side_bearing as isize,
                advance_height: v_metrix.advance_height as isize,
                accender: self.metric_value_i16(tag4("vasc"), vhea.get_accender(), coordinates)
                    as isize,
                descender: self.metric_value_i16(tag4("vdsc"), vhea.get_descender(), coordinates)
                    as isize,
                line_gap: self.metric_value_i16(tag4("vlgp"), vhea.get_line_gap(), coordinates)
                    as isize,
                vhea: vhea.clone(),
            })
        } else {
            None
        }
    }

    pub fn get_horizontal_layout(&self, id: usize) -> HorizontalLayout {
        self.get_horizontal_layout_with_coords(id, &[])
    }

    pub fn get_horizontal_layout_with_coords(
        &self,
        id: usize,
        coordinates: &[f32],
    ) -> HorizontalLayout {
        let mut h_metrix = self.get_h_metrix_with_coords(id, coordinates);
        if let Some(variation) = self.current_gvar_variation(id, coordinates) {
            if let Some(metric) = variation.horizontal_metric {
                h_metrix = metric;
            }
        }
        let hhea = self.current_hhea().cloned().unwrap_or(Hhea {
            major_version: 0,
            minor_version: 0,
            ascender: 0,
            descender: 0,
            line_gap: 0,
            advance_width_max: 0,
            min_left_side_bearing: 0,
            min_right_side_bearing: 0,
            x_max_extent: 0,
            caret_slope_rise: 0,
            caret_slope_run: 0,
            caret_offset: 0,
            reserved1: 0,
            reserved2: 0,
            reserved3: 0,
            reserved4: 0,
            metric_data_format: 0,
            number_of_hmetrics: 0,
        });
        let lsb = h_metrix.left_side_bearing as isize;
        let advance_width = h_metrix.advance_width as isize;

        let accender =
            self.metric_value_i16(tag4("hasc"), hhea.get_accender(), coordinates) as isize;
        let descender =
            self.metric_value_i16(tag4("hdsc"), hhea.get_descender(), coordinates) as isize;
        let line_gap =
            self.metric_value_i16(tag4("hlgp"), hhea.get_line_gap(), coordinates) as isize;

        HorizontalLayout {
            lsb,
            advance_width,
            accender,
            descender,
            line_gap,
            hhea,
        }
    }

    pub fn get_glyph_from_id(&self, glyph_id: usize) -> GriphData {
        self.get_glyph_from_id_axis(glyph_id, false)
    }

    pub fn get_layout(&self, glyph_id: usize, is_vert: bool) -> FontLayout {
        self.get_layout_with_coords(glyph_id, is_vert, &[])
    }

    pub fn get_layout_with_coords(
        &self,
        glyph_id: usize,
        is_vert: bool,
        coordinates: &[f32],
    ) -> FontLayout {
        if is_vert {
            if let Some(result) = self.get_vertical_layout_with_coords(glyph_id, coordinates) {
                FontLayout::Vertical(result)
            } else {
                FontLayout::Horizontal(
                    self.get_horizontal_layout_with_coords(glyph_id, coordinates),
                )
            }
        } else {
            FontLayout::Horizontal(self.get_horizontal_layout_with_coords(glyph_id, coordinates))
        }
    }

    pub fn get_layout_with_options(
        &self,
        glyph_id: usize,
        is_vert: bool,
        options: &crate::commands::FontOptions<'_>,
    ) -> FontLayout {
        let coordinates = self.normalized_variation_coords(options);
        self.get_layout_with_coords(glyph_id, is_vert, &coordinates)
    }

    pub fn get_glyph_with_uvs_axis(&self, ch: char, vs: char, is_vert: bool) -> GriphData {
        let glyph_id = self.resolve_glyph_id_with_uvs(ch, vs, is_vert).unwrap_or(0);
        self.get_glyph_from_id_axis(glyph_id, is_vert)
    }

    pub fn get_glyph_with_uvs(&self, ch: char, vs: char) -> GriphData {
        self.get_glyph_with_uvs_axis(ch, vs, false)
    }

    pub fn get_glyph(&self, ch: char) -> GriphData {
        self.get_glyph_with_uvs(ch, '\u{0}')
    }

    pub fn get_svg_from_id(
        &self,
        glyph_id: usize,
        fontsize: f64,
        fontunit: &str,
    ) -> Result<String, Error> {
        let layout = self.get_layout(glyph_id, false);
        #[cfg(feature = "cff")]
        if let Some(cff) = self.cff.as_ref() {
            let string = cff.to_svg(glyph_id, fontsize, fontunit, &layout, 0.0, 0.0)?;
            return Ok(string);
        }

        if self.current_outline_format() == GlyphFormat::CFF2 {
            return Err(Error::new(
                ErrorKind::Unsupported,
                "CFF2 outlines are not supported yet",
            ));
        }

        // utf-32
        let pos = glyph_id as u32;
        if let Some(glyf) = self.current_glyf() {
            let glyph = glyf.get_glyph(pos as usize).ok_or_else(|| {
                Error::other("glyph is none,also you need --features cff".to_string())
            })?;
            if let Some(sbix) = self.current_sbix() {
                let result = sbix.get_svg(pos, fontsize, fontunit, &layout, 0.0, 0.0);
                if let Some(svg) = result {
                    let mut string = "".to_string();
                    #[cfg(debug_assertions)]
                    {
                        string += &format!("<!-- glyf id: {} -->", pos);
                    }
                    string += &svg;
                    return Ok(string);
                }
            } else if let Some(svg) = self.current_svg_table() {
                let result = svg.get_svg(
                    pos,
                    fontsize,
                    fontunit,
                    &layout,
                    self.current_head()?.units_per_em,
                );
                if let Some(svg) = result {
                    let mut string = "".to_string();
                    #[cfg(debug_assertions)]
                    {
                        string += &format!("<!-- glyf id: {} -->", pos);
                        if let FontLayout::Horizontal(layout) = &layout {
                            string += &format!(
                                "<!-- layout {} {} {} {} {} -->\n",
                                layout.lsb,
                                layout.advance_width,
                                layout.accender,
                                layout.descender,
                                layout.line_gap
                            );
                        }
                    }
                    string += &svg;
                    return Ok(string);
                }
            }

            let cpal = self.current_cpal();
            let colr = self.current_colr();

            if let Some(colr) = colr.as_ref() {
                let layers = colr.get_layer_record(pos as u16);
                if layers.is_empty() {
                    return Ok(glyf.to_svg(glyph_id, fontsize, fontunit, &layout, 0.0, 0.0));
                }
                let mut string = glyph.get_svg_heder(fontsize, fontunit, &layout);
                #[cfg(debug_assertions)]
                {
                    string += &format!("\n<!-- glyf id: {} -->", pos);
                }

                for layer in layers {
                    let glyf_id = layer.glyph_id as u32;
                    let Some(cpal) = cpal.as_ref() else {
                        return Ok(glyf.to_svg(glyph_id, fontsize, fontunit, &layout, 0.0, 0.0));
                    };
                    let Some(pallet) = cpal.get_palette_color(0, layer.palette_index) else {
                        if layer.palette_index == 0xffff {
                            string += "<g fill=\"currentColor\">\n";
                            string += &glyf.get_svg_path(glyf_id as usize, &layout, 0.0, 0.0);
                            string += "</g>\n";
                        }
                        continue;
                    };
                    #[cfg(debug_assertions)]
                    {
                        string += &format!("<!-- pallet index {} -->\n", layer.palette_index);
                        string += &format!(
                            "<!-- Red {} Green {} Blue {} Alpha {} -->\n",
                            pallet.red, pallet.green, pallet.blue, pallet.alpha
                        );
                    }
                    string += &format!(
                        "<g fill=\"rgba({}, {}, {}, {})\">\n",
                        pallet.red, pallet.green, pallet.blue, pallet.alpha
                    );
                    string += &glyf.get_svg_path(glyf_id as usize, &layout, 0.0, 0.0);
                    string += "</g>\n";
                }
                string += "</svg>";
                Ok(string)
            } else {
                #[cfg(debug_assertions)]
                {
                    let string = glyf.to_svg(glyph_id, fontsize, fontunit, &layout, 0.0, 0.0);
                    Ok(format!("<!-- glyf id: {} -->{}", pos, string))
                }
                #[cfg(not(debug_assertions))]
                Ok(glyf.to_svg(glyph_id, fontsize, fontunit, &layout, 0.0, 0.0))
            }
        } else {
            Err(Error::other("glyf is none".to_string()))
        }
    }

    pub fn get_svg_with_uvs_axis(
        &self,
        ch: char,
        vs: char,
        fontsize: f64,
        fontunit: &str,
        is_vert: bool,
    ) -> Result<String, Error> {
        // svg ?
        // sbix ?
        // cff ?

        #[cfg(feature = "cff")]
        if let Some(cff) = self.cff.as_ref() {
            let glyf_data = self.get_glyph_with_uvs_axis(ch, vs, is_vert);
            let glyph_id = glyf_data.glyph_id;
            let layout = self.get_layout(glyph_id, is_vert);
            let string = cff.to_svg(glyph_id, fontsize, fontunit, &layout, 0.0, 0.0);
            return string;
        }

        if self.current_outline_format() == GlyphFormat::CFF2 {
            return Err(Error::new(
                ErrorKind::Unsupported,
                "CFF2 outlines are not supported yet",
            ));
        }

        // utf-32
        let glyf_data = self.get_glyph_with_uvs_axis(ch, vs, is_vert);
        let glyph_id = glyf_data.glyph_id;

        let open_type_glyph = glyf_data
            .open_type_glyf
            .as_ref()
            .ok_or_else(|| Error::other("glyph is none"))?;
        let layout = &open_type_glyph.layout;
        match &open_type_glyph.glyph {
            FontData::Glyph(glyph) => {
                if let Some(sbix) = self.current_sbix() {
                    let result =
                        sbix.get_svg(glyph_id as u32, fontsize, fontunit, layout, 0.0, 0.0);
                    if let Some(svg) = result {
                        let mut string = "".to_string();
                        #[cfg(debug_assertions)]
                        {
                            string += &format!("<!-- {} glyf id: {} -->", ch, glyph_id);
                        }
                        string += &svg;
                        return Ok(string);
                    }
                } else if let Some(svg) = self.current_svg_table() {
                    let result = svg.get_svg(
                        glyph_id as u32,
                        fontsize,
                        fontunit,
                        layout,
                        self.current_head()?.units_per_em,
                    );
                    if let Some(svg) = result {
                        let mut string = "".to_string();
                        #[cfg(debug_assertions)]
                        {
                            string += &format!("<!-- {} glyf id: {} -->", ch, glyph_id);
                            if let FontLayout::Horizontal(layout) = layout {
                                string += &format!(
                                    "<!-- layout {} {} {} {} {} -->\n",
                                    layout.lsb,
                                    layout.advance_width,
                                    layout.accender,
                                    layout.descender,
                                    layout.line_gap
                                );
                            } else if let FontLayout::Vertical(layout) = layout {
                                string += &format!(
                                    "<!-- layout vert {} {} {} {} {} -->\n",
                                    layout.tsb,
                                    layout.advance_height,
                                    layout.accender,
                                    layout.descender,
                                    layout.line_gap
                                );
                            }
                        }
                        string += &svg;
                        return Ok(string);
                    }
                }
                let Some(glyf) = self.current_glyf() else {
                    return Err(Error::other("glyf is none"));
                };

                let cpal = self.current_cpal();
                let colr = self.current_colr();

                if let Some(colr) = colr.as_ref() {
                    let layers = colr.get_layer_record(glyph_id as u16);
                    if layers.is_empty() {
                        return Ok(glyf.to_svg(glyph_id, fontsize, fontunit, layout, 0.0, 0.0));
                    }
                    let mut string = glyph.get_svg_heder(fontsize, fontunit, layout);
                    #[cfg(debug_assertions)]
                    {
                        string += &format!("\n<!-- {} glyf id: {} -->", ch, glyph_id);
                    }

                    for layer in layers {
                        let glyf_id = layer.glyph_id as u32;
                        let Some(cpal) = cpal.as_ref() else {
                            return Ok(glyf.to_svg(glyph_id, fontsize, fontunit, layout, 0.0, 0.0));
                        };
                        let Some(pallet) = cpal.get_palette_color(0, layer.palette_index) else {
                            if layer.palette_index == 0xffff {
                                string += "<g fill=\"currentColor\">\n";
                                string += &glyf.get_svg_path(glyf_id as usize, layout, 0.0, 0.0);
                                string += "</g>\n";
                            }
                            continue;
                        };
                        #[cfg(debug_assertions)]
                        {
                            string += &format!("<!-- pallet index {} -->\n", layer.palette_index);
                            string += &format!(
                                "<!-- Red {} Green {} Blue {} Alpha {} -->\n",
                                pallet.red, pallet.green, pallet.blue, pallet.alpha
                            );
                        }
                        string += &format!(
                            "<g fill=\"rgba({}, {}, {}, {})\">\n",
                            pallet.red, pallet.green, pallet.blue, pallet.alpha
                        );
                        string += &glyf.get_svg_path(glyf_id as usize, layout, 0.0, 0.0);
                        string += "</g>\n";
                    }
                    string += "</svg>";
                    Ok(string)
                } else {
                    #[cfg(debug_assertions)]
                    {
                        let string = glyf.to_svg(glyph_id, fontsize, fontunit, layout, 0.0, 0.0);
                        Ok(format!("<!-- {} glyf id: {} -->{}", ch, glyph_id, string))
                    }
                    #[cfg(not(debug_assertions))]
                    Ok(glyf.to_svg(glyph_id, fontsize, fontunit, &layout, 0.0, 0.0))
                }
            }
            FontData::ParsedGlyph(parsed) => {
                let mut string =
                    glyf::Glyph::get_svg_header_from_parsed(parsed, fontsize, fontunit, layout);
                string += &glyf::Glyph::get_svg_path_parsed(parsed, layout, 0.0, 0.0);
                string += "\n</svg>";
                Ok(string)
            }
            _ => Err(Error::other("glyf is none".to_string())),
        }
    }

    pub fn get_svg_with_uvs(
        &self,
        ch: char,
        vs: char,
        fontsize: f64,
        fontunit: &str,
    ) -> Result<String, Error> {
        self.get_svg_with_uvs_axis(ch, vs, fontsize, fontunit, false)
    }

    pub fn get_svg(&self, ch: char, fontsize: f64, fontunit: &str) -> Result<String, Error> {
        self.get_svg_with_uvs(ch, '\u{0}', fontsize, fontunit)
    }

    fn current_hhea(&self) -> Result<&Hhea, Error> {
        if self.current_font == 0 {
            self.hhea
                .as_ref()
                .ok_or_else(|| Error::other("hhea is none"))
        } else {
            self.more_fonts[self.current_font - 1]
                .hhea
                .as_ref()
                .ok_or_else(|| Error::other("hhea is none"))
        }
    }

    fn current_head(&self) -> Result<&head::Head, Error> {
        if self.current_font == 0 {
            self.head
                .as_ref()
                .ok_or_else(|| Error::other("head is none"))
        } else {
            self.more_fonts[self.current_font - 1]
                .head
                .as_ref()
                .ok_or_else(|| Error::other("head is none"))
        }
    }

    fn current_vhea(&self) -> Option<&Vhea> {
        if self.current_font == 0 {
            self.vhea.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].vhea.as_ref()
        }
    }

    fn current_vmtx(&self) -> Option<&vmtx::Vmtx> {
        if self.current_font == 0 {
            self.vmtx.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].vmtx.as_ref()
        }
    }

    fn current_name_table(&self) -> Option<&name::NameTable> {
        if self.current_font == 0 {
            self.name_table.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].name_table.as_ref()
        }
    }

    fn current_cmap(&self) -> Result<&CmapEncodings, Error> {
        if self.current_font == 0 {
            self.cmap
                .as_ref()
                .ok_or_else(|| Error::other("cmap is none"))
        } else {
            self.more_fonts[self.current_font - 1]
                .cmap
                .as_ref()
                .ok_or_else(|| Error::other("cmap is none"))
        }
    }

    fn current_fvar(&self) -> Option<&fvar::Fvar> {
        if self.current_font == 0 {
            self.fvar.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].fvar.as_ref()
        }
    }

    fn current_avar(&self) -> Option<&avar::Avar> {
        if self.current_font == 0 {
            self.avar.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].avar.as_ref()
        }
    }

    fn current_mvar(&self) -> Option<&mvar::Mvar> {
        if self.current_font == 0 {
            self.mvar.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].mvar.as_ref()
        }
    }

    fn current_gvar(&self) -> Option<&gvar::Gvar> {
        if self.current_font == 0 {
            self.gvar.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].gvar.as_ref()
        }
    }

    fn current_glyf(&self) -> Option<&glyf::Glyf> {
        if self.current_font == 0 {
            self.glyf.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].glyf.as_ref()
        }
    }

    fn current_outline_format(&self) -> GlyphFormat {
        if self.current_font == 0 {
            self.outline_format
        } else {
            self.more_fonts[self.current_font - 1].outline_format
        }
    }

    fn current_colr(&self) -> Option<&colr::Colr> {
        if self.current_font == 0 {
            self.colr.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].colr.as_ref()
        }
    }

    fn current_cpal(&self) -> Option<&cpal::Cpal> {
        if self.current_font == 0 {
            self.cpal.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].cpal.as_ref()
        }
    }

    fn current_sbix(&self) -> Option<&sbix::Sbix> {
        if self.current_font == 0 {
            self.sbix.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].sbix.as_ref()
        }
    }

    fn current_svg_table(&self) -> Option<&svg::Svg> {
        if self.current_font == 0 {
            self.svg.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].svg.as_ref()
        }
    }

    #[cfg(feature = "layout")]
    fn current_gpos(&self) -> Option<&gpos::Gpos> {
        if self.current_font == 0 {
            self.gpos.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].gpos.as_ref()
        }
    }

    #[cfg(feature = "layout")]
    fn current_gsub(&self) -> Option<&gsub::Gsub> {
        if self.current_font == 0 {
            self.gsub.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].gsub.as_ref()
        }
    }

    #[cfg(feature = "layout")]
    fn current_gdef(&self) -> Option<&gdef::Gdef> {
        if self.current_font == 0 {
            self.gdef.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].gdef.as_ref()
        }
    }

    #[cfg(feature = "cff")]
    fn current_cff(&self) -> Option<&cff::Cff> {
        if self.current_font == 0 {
            self.cff.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].cff.as_ref()
        }
    }

    fn normalized_variation_coords(&self, options: &crate::commands::FontOptions<'_>) -> Vec<f32> {
        let Some(fvar) = self.current_fvar() else {
            return Vec::new();
        };

        let mut coordinates = fvar
            .axes
            .iter()
            .map(|axis| {
                let value = options
                    .variations
                    .iter()
                    .find(|setting| u32::from_be_bytes(setting.tag) == axis.tag)
                    .map(|setting| setting.value)
                    .unwrap_or(axis.default_value);
                axis.normalized_value(value)
            })
            .collect::<Vec<_>>();

        if let Some(avar) = self.current_avar() {
            for index in 0..coordinates.len() {
                avar.map_coordinate(&mut coordinates, index);
            }
        }

        coordinates
    }

    fn metric_value_i16(&self, tag: u32, base: i16, coordinates: &[f32]) -> i16 {
        if coordinates.is_empty() {
            return base;
        }

        if let Some(mvar) = self.current_mvar() {
            if let Some(delta) = mvar.metric_offset(tag, coordinates) {
                return apply_i16_delta(base, delta);
            }
        }

        base
    }

    fn get_glyph_from_id_with_options(
        &self,
        glyph_id: usize,
        is_vert: bool,
        options: &crate::commands::FontOptions<'_>,
    ) -> GriphData {
        let coordinates = self.normalized_variation_coords(options);
        let mut layout = self.get_layout_with_coords(glyph_id, is_vert, &coordinates);

        #[cfg(feature = "cff")]
        if let Some(cff) = self.current_cff() {
            let string = cff.to_code_with_coords(glyph_id, &layout, &coordinates);
            let open_type_glyf = Some(OpenTypeGlyph {
                layout,
                glyph: FontData::CFF(string.as_bytes().to_vec()),
                variation_coords: coordinates.clone(),
            });

            return GriphData {
                glyph_id,
                open_type_glyf,
            };
        }

        let open_type_glyph = match self.current_outline_format() {
            GlyphFormat::OpenTypeGlyph => {
                let Some(glyf) = self.current_glyf() else {
                    return GriphData {
                        glyph_id,
                        open_type_glyf: None,
                    };
                };
                let Some(glyph) = glyf.get_glyph(glyph_id) else {
                    return GriphData {
                        glyph_id,
                        open_type_glyf: None,
                    };
                };
                let glyph =
                    if let Some(variation) = self.current_gvar_variation(glyph_id, &coordinates) {
                        Self::apply_varied_metrics_to_layout(
                            &mut layout,
                            variation.horizontal_metric.as_ref(),
                            variation.vertical_metric.as_ref(),
                        );
                        FontData::ParsedGlyph(variation.parsed)
                    } else if self.current_gvar().is_some() {
                        if let Some(parsed) =
                            self.current_gvar_component_varied_parsed(glyph_id, &coordinates)
                        {
                            FontData::ParsedGlyph(parsed)
                        } else {
                            FontData::Glyph(glyph.clone())
                        }
                    } else {
                        FontData::Glyph(glyph.clone())
                    };
                OpenTypeGlyph {
                    layout,
                    glyph,
                    variation_coords: coordinates.clone(),
                }
            }
            GlyphFormat::CFF2 => OpenTypeGlyph {
                layout,
                glyph: FontData::CFF2(Vec::new()),
                variation_coords: coordinates.clone(),
            },
            _ => OpenTypeGlyph {
                layout,
                glyph: FontData::CFF2(Vec::new()),
                variation_coords: coordinates.clone(),
            },
        };

        GriphData {
            glyph_id,
            open_type_glyf: Some(open_type_glyph),
        }
    }

    fn current_gvar_variation(
        &self,
        glyph_id: usize,
        coordinates: &[f32],
    ) -> Option<gvar::GlyphVariationResult> {
        self.current_gvar_variation_with_depth(glyph_id, coordinates, 0)
    }

    fn current_gvar_variation_with_depth(
        &self,
        glyph_id: usize,
        coordinates: &[f32],
        depth: usize,
    ) -> Option<gvar::GlyphVariationResult> {
        if depth > 16 {
            return None;
        }
        let gvar = self.current_gvar()?;
        let glyph = self.current_glyf()?.get_glyph(glyph_id)?;
        let raw_parsed = glyph.parse();
        let component_varied = self.current_gvar_component_varied_parsed(glyph_id, coordinates)?;

        // HVAR and gvar encode alternative adjustments to default hmtx,
        // just as VVAR and gvar do for vertical metrics.
        let (hmtx, hvar) = if self.current_font == 0 {
            (self.hmtx.as_ref(), self.hvar.as_ref())
        } else {
            let font = &self.more_fonts[self.current_font - 1];
            (font.hmtx.as_ref(), font.hvar.as_ref())
        };
        let horizontal_metric = Some(hmtx.map(|hmtx| hmtx.get_metrix(glyph_id)).unwrap_or(
            LongHorMetric {
                advance_width: 0,
                left_side_bearing: 0,
            },
        ));
        // Phantom points start at default vmtx metrics. VVAR and gvar encode
        // alternative adjustments to those defaults, not cumulative deltas.
        let vertical_metric = self.current_vhea().map(|_| {
            self.current_vmtx()
                .map(|vmtx| vmtx.get_metrix(glyph_id))
                .unwrap_or(VerticalMetric {
                    advance_height: 0,
                    top_side_bearing: 0,
                })
        });

        let mut variation = if raw_parsed.number_of_contours < 0 {
            let (count, metrics_component) = glyph.composite_variation_info()?;
            let deltas = gvar.composite_deltas(glyph_id, coordinates, count)?;
            let inherited = metrics_component.and_then(|comp_id| {
                self.current_gvar_variation_with_depth(comp_id, coordinates, depth + 1)
            });
            let mut result = gvar::Gvar::composite_metrics(
                &raw_parsed,
                component_varied,
                &deltas,
                if metrics_component.is_some() {
                    None
                } else {
                    horizontal_metric
                },
                if metrics_component.is_some() {
                    None
                } else {
                    vertical_metric.clone()
                },
            )?;
            if let Some(inherited) = inherited {
                if let Some(h) = inherited.horizontal_metric {
                    result.horizontal_metric = Some(h);
                }
                if let Some(v) = inherited.vertical_metric {
                    result.vertical_metric = Some(v);
                }
            }
            result
        } else {
            gvar.apply_to_parsed_glyph_with_metrics(
                glyph_id,
                coordinates,
                &component_varied,
                horizontal_metric,
                vertical_metric.clone(),
            )?
        };
        if let (Some(base), Some(metric), Some(hvar)) = (
            horizontal_metric,
            variation.horizontal_metric.as_mut(),
            hvar,
        ) {
            // Present HVAR entries override gvar, including mapped zero.
            // Missing optional LSB mappings retain the gvar-derived bearing.
            if let Some(delta) = hvar.advance_offset(glyph_id, coordinates) {
                metric.advance_width = apply_u16_delta(base.advance_width, delta);
            }
            if let Some(delta) = hvar.left_side_bearing_offset(glyph_id, coordinates) {
                metric.left_side_bearing = apply_i16_delta(base.left_side_bearing, delta);
            }
        }
        let vvar = if self.current_font == 0 {
            self.vvar.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].vvar.as_ref()
        };
        if let (Some(base), Some(metric), Some(vvar)) =
            (vertical_metric, variation.vertical_metric.as_mut(), vvar)
        {
            // Prefer each available VVAR entry, retaining gvar-derived TSB
            // when its optional mapping is absent. A mapped zero is present.
            if let Some(delta) = vvar.advance_offset(glyph_id, coordinates) {
                metric.advance_height = apply_u16_delta(base.advance_height, delta);
            }
            if let Some(delta) = vvar.top_side_bearing_offset(glyph_id, coordinates) {
                metric.top_side_bearing = apply_i16_delta(base.top_side_bearing, delta);
            }
        }
        Some(variation)
    }

    fn current_gvar_component_varied_parsed(
        &self,
        glyph_id: usize,
        coordinates: &[f32],
    ) -> Option<ParsedGlyph> {
        let gvar = self.current_gvar()?;
        let glyf = self.current_glyf()?;
        let glyph = glyf.get_glyph(glyph_id)?;
        let raw_parsed = glyph.parse();
        if raw_parsed.number_of_contours < 0 {
            glyf.parse_glyph_with_variation(
                glyph_id,
                &|component_glyph_id, parsed| {
                    gvar.apply_to_parsed_glyph(component_glyph_id, coordinates, parsed)
                },
                &|component_glyph_id, count| {
                    gvar.composite_deltas(component_glyph_id, coordinates, count)
                },
            )
        } else {
            Some(raw_parsed)
        }
    }

    fn apply_varied_metrics_to_layout(
        layout: &mut FontLayout,
        horizontal_metric: Option<&LongHorMetric>,
        vertical_metric: Option<&VerticalMetric>,
    ) {
        match layout {
            FontLayout::Horizontal(current) => {
                if let Some(metric) = horizontal_metric {
                    current.lsb = metric.left_side_bearing as isize;
                    current.advance_width = metric.advance_width as isize;
                }
            }
            FontLayout::Vertical(current) => {
                if let Some(metric) = vertical_metric {
                    current.tsb = metric.top_side_bearing as isize;
                    current.advance_height = metric.advance_height as isize;
                }
            }
            FontLayout::Unknown => {}
        }
    }

    fn get_glyph_from_id_axis(&self, glyph_id: usize, is_vert: bool) -> GriphData {
        self.get_glyph_from_id_with_options(
            glyph_id,
            is_vert,
            &crate::commands::FontOptions::from_parsed(self),
        )
    }

    fn resolve_glyph_id_with_uvs(&self, ch: char, vs: char, is_vert: bool) -> Result<usize, Error> {
        let cmap = self.current_cmap()?;
        let glyph_id = cmap
            .get_exact_uvs_glyph(ch as u32, vs as u32)
            .unwrap_or_else(|| cmap.get_glyph_position(ch as u32)) as usize;

        #[cfg(feature = "layout")]
        {
            if is_vert {
                if let Some(gsub) = self.current_gsub() {
                    return Ok(gsub
                        .lookup_vertical(glyph_id as u16)
                        .unwrap_or(glyph_id as u16) as usize);
                }
            }
        }

        #[cfg(not(feature = "layout"))]
        let _ = is_vert;

        Ok(glyph_id)
    }

    fn resolve_glyph_id_with_uvs_cached(
        &self,
        ch: char,
        vs: char,
        is_vert: bool,
        cache: Option<&crate::cache::FontFaceCache>,
    ) -> Result<usize, Error> {
        if let Some(cache) = cache {
            let key = crate::cache::CmapCacheKey { ch, vs, is_vert };
            if let Some(glyph_id) = cache.get_cmap(key) {
                return Ok(glyph_id);
            }
            let glyph_id = self.resolve_glyph_id_with_uvs(ch, vs, is_vert)?;
            cache.insert_cmap(key, glyph_id);
            return Ok(glyph_id);
        }
        self.resolve_glyph_id_with_uvs(ch, vs, is_vert)
    }

    pub(crate) fn is_bidi_format_control(ch: char) -> bool {
        matches!(ch, '\u{061c}' | '\u{200e}' | '\u{200f}' |
            '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    }

    fn is_variation_selector(ch: char) -> bool {
        (0xfe00..=0xfe0f).contains(&(ch as u32)) || (0xE0100..=0xE01EF).contains(&(ch as u32))
    }

    fn is_emoji_modifier(ch: char) -> bool {
        (0x1F3FB..=0x1F3FF).contains(&(ch as u32))
    }

    fn is_zero_width_joiner(ch: char) -> bool {
        ch == '\u{200D}'
    }

    fn is_keycap_mark(ch: char) -> bool {
        ch == '\u{20E3}'
    }

    fn is_regional_indicator(ch: char) -> bool {
        (0x1F1E6..=0x1F1FF).contains(&(ch as u32))
    }

    fn is_tag_character(ch: char) -> bool {
        (0xE0020..=0xE007E).contains(&(ch as u32)) || ch == '\u{E007F}'
    }

    fn is_default_emoji_scalar(ch: char) -> bool {
        matches!(ch as u32, 0x1F000..=0x1FAFF | 0x2600..=0x27BF)
    }

    fn text_prefers_color_glyph(text: &str) -> bool {
        let mut saw_emoji_scalar = false;
        for ch in text.chars() {
            if Self::is_variation_selector(ch)
                || Self::is_emoji_modifier(ch)
                || Self::is_zero_width_joiner(ch)
                || Self::is_keycap_mark(ch)
                || Self::is_regional_indicator(ch)
                || Self::is_tag_character(ch)
            {
                return true;
            }
            if Self::is_default_emoji_scalar(ch) {
                saw_emoji_scalar = true;
            }
        }
        saw_emoji_scalar
    }

    fn cluster_glyph_scalars(text: &str) -> Vec<(char, char)> {
        let chars: Vec<char> = text.chars().collect();
        let mut glyphs = Vec::new();
        let mut index = 0usize;

        while index < chars.len() {
            let ch = chars[index];
            if Self::is_variation_selector(ch) {
                index += 1;
                continue;
            }

            let mut variation_selector = '\0';
            if index + 1 < chars.len() && Self::is_variation_selector(chars[index + 1]) {
                variation_selector = chars[index + 1];
                index += 1;
            }

            glyphs.push((ch, variation_selector));
            index += 1;
        }

        glyphs
    }

    fn parse_text_units(text: &str) -> Vec<ParsedTextUnit> {
        Self::parse_text_units_mapped(text)
            .into_iter()
            .map(|(unit, _)| unit)
            .collect()
    }

    fn parse_text_units_mapped(text: &str) -> Vec<(ParsedTextUnit, std::ops::Range<usize>)> {
        let mut offset = 0;
        crate::unicode::graphemes::extended_graphemes(text)
            .filter_map(|grapheme| {
                let range = offset..offset + grapheme.len();
                offset = range.end;
                let unit = match grapheme {
                    "\r" => return None,
                    "\n" | "\r\n" => ParsedTextUnit::Newline,
                    "\t" => ParsedTextUnit::Tab,
                    _ => {
                        let text = grapheme.trim_start_matches(Self::is_variation_selector);
                        let mut chars = text.chars();
                        let ch = chars.next()?;
                        let variation_selector = chars
                            .next()
                            .filter(|ch| Self::is_variation_selector(*ch))
                            .unwrap_or('\0');
                        ParsedTextUnit::Glyph {
                            text: text.to_owned(),
                            ch,
                            variation_selector,
                        }
                    }
                };
                Some((unit, range))
            })
            .collect()
    }

    pub(crate) fn parse_text_units_for_fallback(text: &str) -> Vec<ParsedTextUnit> {
        Self::parse_text_units(text)
    }

    #[cfg(feature = "layout")]
    #[allow(clippy::too_many_arguments)]
    fn apply_gsub_sequence_stages(
        &self,
        glyphs: &mut Vec<crate::opentype::extentions::gsub::GsubGlyph>,
        source_forms: &[Option<[u8; 4]>],
        locale: Option<&str>,
        is_right_to_left: bool,
        font_variant: crate::commands::FontVariant,
        orientation: Option<TextRunMode>,
        custom_features: &[crate::commands::FontFeatureSetting],
        variation_coords: &[f32],
    ) {
        let Some(gsub) = self.current_gsub() else {
            return;
        };
        let mut base_stage1 = vec![*b"ccmp"];
        base_stage1.extend_from_slice(font_variant.gsub_feature_tags());
        let mut tags = crate::commands::resolve_feature_tags(&base_stage1, custom_features, false);
        if is_right_to_left {
            // Joining retains the established composition/variant boundary.
            gsub.apply_feature_glyphs_with_options(
                glyphs,
                locale,
                &tags,
                None,
                self.current_gdef(),
                variation_coords,
            );
            gsub.apply_joining_glyphs(glyphs, locale, source_forms);
            tags.clear();
        }
        // Contextual features are not specific to RTL scripts. Select them
        // together so font-authored LookupList order can place cleanup after
        // contextual substitutions (including cmap format 14 placeholders).
        let stage2 = crate::commands::resolve_feature_tags(
            &[*b"rlig", *b"rclt", *b"calt", *b"clig", *b"liga"],
            custom_features,
            true,
        );
        tags.extend_from_slice(&stage2);
        let orientation_tag = orientation
            .map(|mode| match mode {
                TextRunMode::SidewaysLtr => *b"vrtr",
                TextRunMode::MixedUpright => gsub.selected_vertical_tag(true),
                TextRunMode::Standard => gsub.selected_vertical_tag(false),
            })
            .filter(|tag| !crate::commands::is_feature_disabled(*tag, custom_features));
        gsub.apply_feature_glyphs_with_options(
            glyphs,
            locale,
            &tags,
            orientation_tag,
            self.current_gdef(),
            variation_coords,
        );
    }

    // Keep the legacy-probe switch explicit rather than encoding it in source metadata.
    #[allow(clippy::too_many_arguments)]
    fn flush_shaped_glyphs(
        &self,
        output: &mut Vec<ResolvedTextUnit>,
        glyphs: &mut Vec<ResolvedGlyph>,
        locale: Option<&str>,
        is_right_to_left: bool,
        font_variant: crate::commands::FontVariant,
        orientation: Option<TextRunMode>,
        allow_old_hangul: bool,
        custom_features: &[crate::commands::FontFeatureSetting],
        variation_coords: &[f32],
    ) {
        #[cfg(not(feature = "layout"))]
        let _ = (
            locale,
            is_right_to_left,
            font_variant,
            orientation,
            allow_old_hangul,
            custom_features,
            variation_coords,
        );

        if glyphs.is_empty() {
            return;
        }

        #[cfg(feature = "layout")]
        if self.current_gsub().is_some() {
            let run_text: String = glyphs.iter().map(|glyph| glyph.ch).collect();
            let script_runs = crate::unicode::segment_script_runs(&run_text);
            // Group consecutive UAX #24 runs that share the same OpenType script tag
            // (e.g. Hiragana + Katakana -> `kana`).
            let mut grouped_ranges: Vec<(std::ops::Range<usize>, crate::unicode::UnicodeScript)> =
                Vec::new();
            let mut char_to_glyph_idx = Vec::with_capacity(glyphs.len() + 1);
            let mut byte_acc = 0usize;
            for glyph in glyphs.iter() {
                char_to_glyph_idx.push(byte_acc);
                byte_acc += glyph.ch.len_utf8();
            }
            char_to_glyph_idx.push(byte_acc);

            for run in script_runs {
                let start_idx = char_to_glyph_idx
                    .binary_search(&run.byte_range.start)
                    .unwrap_or(0);
                let end_idx = char_to_glyph_idx
                    .binary_search(&run.byte_range.end)
                    .unwrap_or(glyphs.len());
                if start_idx >= end_idx {
                    continue;
                }
                if let Some((prev_range, prev_script)) = grouped_ranges.last_mut() {
                    if prev_script.primary_opentype_tag() == run.script.primary_opentype_tag()
                        && prev_range.end == start_idx
                    {
                        prev_range.end = end_idx;
                        continue;
                    }
                }
                grouped_ranges.push((start_idx..end_idx, run.script));
            }

            let gsub_scripts = &self.current_gsub().unwrap().scripts.scripts;
            let distinct_matching_scripts = grouped_ranges
                .iter()
                .filter_map(|(_, script)| script.primary_opentype_tag())
                .map(u32::from_be_bytes)
                .filter(|tag| {
                    *tag != u32::from_be_bytes(*b"DFLT")
                        && gsub_scripts.iter().any(|s| s.script_tag == *tag)
                })
                .collect::<std::collections::HashSet<u32>>()
                .len();

            if grouped_ranges.len() > 1 && distinct_matching_scripts > 1 {
                let all_glyphs = std::mem::take(glyphs);
                for (range, run_script) in grouped_ranges {
                    let mut sub_glyphs = all_glyphs[range].to_vec();
                    let sub_locale_buf: Option<[u8; 4]> = run_script.primary_opentype_tag();
                    let sub_locale_str = sub_locale_buf
                        .as_ref()
                        .and_then(|tag| std::str::from_utf8(tag).ok());
                    let effective_locale = match (locale, sub_locale_str) {
                        (Some(loc), Some(tag)) => {
                            let loc_scripts = crate::unicode::script::locale_to_script_tags(loc);
                            let tag_u32 = u32::from_be_bytes(sub_locale_buf.unwrap());
                            if loc_scripts.is_empty() || loc_scripts.contains(&tag_u32) {
                                Some(loc)
                            } else {
                                Some(tag)
                            }
                        }
                        (Some(loc), None) => Some(loc),
                        (None, Some(tag)) => Some(tag),
                        (None, None) => None,
                    };
                    self.flush_single_script_run(
                        output,
                        &mut sub_glyphs,
                        effective_locale,
                        is_right_to_left,
                        font_variant,
                        orientation,
                        allow_old_hangul,
                        custom_features,
                        variation_coords,
                    );
                }
                return;
            }

            let single_tag_buf = grouped_ranges
                .first()
                .and_then(|(_, script)| script.primary_opentype_tag());
            let single_tag_str = single_tag_buf
                .as_ref()
                .and_then(|tag| std::str::from_utf8(tag).ok());
            let effective_locale = locale.or(single_tag_str);
            self.flush_single_script_run(
                output,
                glyphs,
                effective_locale,
                is_right_to_left,
                font_variant,
                orientation,
                allow_old_hangul,
                custom_features,
                variation_coords,
            );
            return;
        }

        output.extend(glyphs.drain(..).map(ResolvedTextUnit::Glyph));
    }

    #[cfg(feature = "layout")]
    #[allow(clippy::too_many_arguments)]
    fn flush_single_script_run(
        &self,
        output: &mut Vec<ResolvedTextUnit>,
        glyphs: &mut Vec<ResolvedGlyph>,
        locale: Option<&str>,
        is_right_to_left: bool,
        font_variant: crate::commands::FontVariant,
        orientation: Option<TextRunMode>,
        allow_old_hangul: bool,
        custom_features: &[crate::commands::FontFeatureSetting],
        variation_coords: &[f32],
    ) {
        if glyphs.is_empty() {
            return;
        }
        if self.current_gsub().is_some() {
            if allow_old_hangul
                && !is_right_to_left
                && matches!(orientation, None | Some(TextRunMode::Standard))
                && matches!(font_variant, crate::commands::FontVariant::Normal)
            {
                let orientation_tag =
                    orientation.map(|_| self.current_gsub().unwrap().selected_vertical_tag(false));
                if let Some(candidate) = self.try_old_hangul_run(glyphs, locale, orientation_tag) {
                    output.extend(candidate.into_iter().map(ResolvedTextUnit::Glyph));
                    glyphs.clear();
                    return;
                }
            }
            let mut ccmp_glyphs = glyphs
                .iter()
                .enumerate()
                .map(
                    |(source_index, glyph)| crate::opentype::extentions::gsub::GsubGlyph {
                        byte_start: glyph.byte_start,
                        byte_end: glyph.byte_end,
                        glyph_id: glyph.glyph_id,
                        source_index,
                        substituted: false,
                        mkmk_source_ambiguous: false,
                        ligature_components: glyph.ligature_components,
                    },
                )
                .collect::<Vec<_>>();
            // The bounded candidate owns a separate normalized buffer. Failure
            // leaves both original scalars and the legacy GSUB input untouched.
            if let Some(candidate) =
                self.try_tibetan_stack_run(glyphs, locale, font_variant, orientation)
            {
                output.extend(candidate.into_iter().map(ResolvedTextUnit::Glyph));
                glyphs.clear();
                return;
            }
            if let Some(candidate) = self.try_sea_run(
                glyphs,
                locale,
                font_variant,
                orientation,
                custom_features,
                variation_coords,
            ) {
                output.extend(candidate.into_iter().map(ResolvedTextUnit::Glyph));
                glyphs.clear();
                return;
            }
            if let Some(candidate) = self.try_indic_run(
                glyphs,
                locale,
                font_variant,
                orientation,
                custom_features,
                variation_coords,
            ) {
                output.extend(candidate.into_iter().map(ResolvedTextUnit::Glyph));
                glyphs.clear();
                return;
            }
            if let Some(locale) = locale {
                for glyph in &mut ccmp_glyphs {
                    self.current_gsub()
                        .unwrap()
                        .apply_locale_glyph(glyph, locale);
                }
            }

            let source_forms = if is_right_to_left {
                crate::unicode::joining::forms(
                    &glyphs.iter().map(|glyph| glyph.ch).collect::<Vec<_>>(),
                )
            } else {
                Vec::new()
            };
            self.apply_gsub_sequence_stages(
                &mut ccmp_glyphs,
                &source_forms,
                locale,
                is_right_to_left,
                font_variant,
                orientation,
                custom_features,
                variation_coords,
            );
            if glyphs.iter().any(Self::is_bounded_composition)
                && ccmp_glyphs.iter().any(|glyph| {
                    !self.composition_glyph_is_renderable(glyph.glyph_id)
                        && (glyph.substituted
                            || self.composition_glyph_is_renderable(
                                glyphs[glyph.source_index].glyph_id,
                            ))
                })
            {
                if let Some(mut restored) = self.restore_renderable_composition_sources(glyphs) {
                    // Untouched pre-existing missing neighbors are not failures
                    // of normalization. Substituted failures remain conservative:
                    // a composition can be context rather than a consumed input.
                    // Composition must not turn renderable original scalars into
                    // a missing output through GSUB, including run context.
                    // Only restorable compositions are removed, so this retry
                    // cannot restore anything further or loop.
                    self.flush_shaped_glyphs(
                        output,
                        &mut restored,
                        locale,
                        is_right_to_left,
                        font_variant,
                        orientation,
                        allow_old_hangul,
                        custom_features,
                        variation_coords,
                    );
                    glyphs.clear();
                    return;
                }
            }
            // A nominal residual mark remains eligible only with one surviving
            // base output from its own original two-scalar grapheme. Identity
            // substitutions also count as authored substitution decisions.
            let mut source_output_counts = vec![0usize; glyphs.len()];
            for item in &ccmp_glyphs {
                source_output_counts[item.source_index] += 1;
            }
            let residual_marks = ccmp_glyphs
                .iter()
                .enumerate()
                .map(|(index, item)| {
                    glyphs[item.source_index].kana_residual_mark
                        && !item.substituted
                        && item.ligature_components == 1
                        && index.checked_sub(1).is_some_and(|previous| {
                            let base = &ccmp_glyphs[previous];
                            base.source_index + 1 == item.source_index
                                && base.ligature_components == 1
                                && source_output_counts[base.source_index] == 1
                        })
                })
                .collect::<Vec<_>>();
            let expanded_glyphs = ccmp_glyphs
                .into_iter()
                .zip(residual_marks)
                .map(|(item, kana_residual_mark)| ResolvedGlyph {
                    byte_start: item.byte_start,
                    byte_end: item.byte_end,
                    simple_mkmk_cluster: (!item.mkmk_source_ambiguous
                        && source_output_counts[item.source_index] == 1
                        && item.ligature_components == 1)
                        .then_some(glyphs[item.source_index].simple_mkmk_cluster)
                        .flatten(),
                    tibetan_upper_anchor: None,
                    kana_residual_mark,
                    ch: glyphs[item.source_index].ch,
                    shaping_ch: glyphs[item.source_index].shaping_ch,
                    source_start: glyphs[item.source_index].source_start,
                    source_end: glyphs[item.source_index].source_end,
                    glyph_id: item.glyph_id,
                    prefer_color: glyphs[item.source_index].prefer_color,
                    ligature_components: item.ligature_components,
                    tibetan_cluster: None,
                })
                .collect::<Vec<_>>();
            output.extend(expanded_glyphs.into_iter().map(ResolvedTextUnit::Glyph));
            glyphs.clear();
            return;
        }

        output.extend(glyphs.iter().copied().map(ResolvedTextUnit::Glyph));
        glyphs.clear();
    }

    fn shape_text_units(
        &self,
        text: &str,
        is_vert: bool,
        is_right_to_left: bool,
        locale: Option<&str>,
        font_variant: crate::commands::FontVariant,
    ) -> Result<Vec<ResolvedTextUnit>, Error> {
        self.shape_text_units_mode(
            text,
            is_vert,
            is_right_to_left,
            locale,
            font_variant,
            TextRunMode::Standard,
        )
    }

    fn shape_text_units_mode(
        &self,
        text: &str,
        is_vert: bool,
        is_right_to_left: bool,
        locale: Option<&str>,
        font_variant: crate::commands::FontVariant,
        mode: TextRunMode,
    ) -> Result<Vec<ResolvedTextUnit>, Error> {
        self.shape_text_units_mode_with_bounded_scripts(
            text,
            is_vert,
            is_right_to_left,
            locale,
            font_variant,
            mode,
            true,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn shape_text_units_mode_with_bounded_scripts(
        &self,
        text: &str,
        is_vert: bool,
        is_right_to_left: bool,
        locale: Option<&str>,
        font_variant: crate::commands::FontVariant,
        mode: TextRunMode,
        _allow_bounded_script_shaping: bool,
    ) -> Result<Vec<ResolvedTextUnit>, Error> {
        self.shape_text_units_with_bidi_policy(
            text,
            is_vert,
            is_right_to_left,
            locale,
            font_variant,
            mode,
            _allow_bounded_script_shaping,
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn shape_text_units_with_bidi_policy(
        &self,
        text: &str,
        is_vert: bool,
        is_right_to_left: bool,
        locale: Option<&str>,
        font_variant: crate::commands::FontVariant,
        mode: TextRunMode,
        _allow_bounded_script_shaping: bool,
        bidi_run: bool,
    ) -> Result<Vec<ResolvedTextUnit>, Error> {
        self.shape_text_units_with_options(
            text,
            is_vert,
            is_right_to_left,
            locale,
            font_variant,
            mode,
            _allow_bounded_script_shaping,
            bidi_run,
            &[],
            &[],
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn shape_text_units_with_options(
        &self,
        text: &str,
        is_vert: bool,
        is_right_to_left: bool,
        locale: Option<&str>,
        font_variant: crate::commands::FontVariant,
        mode: TextRunMode,
        _allow_bounded_script_shaping: bool,
        bidi_run: bool,
        custom_features: &[crate::commands::FontFeatureSetting],
        variation_coords: &[f32],
    ) -> Result<Vec<ResolvedTextUnit>, Error> {
        self.shape_text_units_with_options_cached(
            text,
            is_vert,
            is_right_to_left,
            locale,
            font_variant,
            mode,
            _allow_bounded_script_shaping,
            bidi_run,
            custom_features,
            variation_coords,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn shape_text_units_with_options_cached(
        &self,
        text: &str,
        is_vert: bool,
        is_right_to_left: bool,
        locale: Option<&str>,
        font_variant: crate::commands::FontVariant,
        mode: TextRunMode,
        _allow_bounded_script_shaping: bool,
        bidi_run: bool,
        custom_features: &[crate::commands::FontFeatureSetting],
        variation_coords: &[f32],
        cache: Option<&crate::cache::FontFaceCache>,
    ) -> Result<Vec<ResolvedTextUnit>, Error> {
        #[cfg(not(feature = "layout"))]
        let _ = (
            is_vert,
            locale,
            is_right_to_left,
            font_variant,
            custom_features,
            variation_coords,
        );

        let orientation = if mode != TextRunMode::Standard || is_vert {
            Some(mode)
        } else {
            None
        };
        let mut output = Vec::new();
        let mut pending_glyphs = Vec::new();

        for (_cluster_index, (unit, byte_range)) in
            Self::parse_text_units_mapped(text).into_iter().enumerate()
        {
            match unit {
                ParsedTextUnit::Newline => {
                    self.flush_shaped_glyphs(
                        &mut output,
                        &mut pending_glyphs,
                        locale,
                        is_right_to_left,
                        font_variant,
                        orientation,
                        _allow_bounded_script_shaping,
                        custom_features,
                        variation_coords,
                    );
                    output.push(ResolvedTextUnit::Newline);
                }
                ParsedTextUnit::Tab => {
                    self.flush_shaped_glyphs(
                        &mut output,
                        &mut pending_glyphs,
                        locale,
                        is_right_to_left,
                        font_variant,
                        orientation,
                        _allow_bounded_script_shaping,
                        custom_features,
                        variation_coords,
                    );
                    output.push(ResolvedTextUnit::Tab);
                }
                ParsedTextUnit::Glyph { text, .. } => {
                    let prefer_color = Self::text_prefers_color_glyph(&text);
                    #[cfg(feature = "layout")]
                    if let Some(mut glyph) = self
                        .composed_modern_hangul_glyph(
                            &text,
                            pending_glyphs.last().map_or(0, |g| g.source_end),
                        )
                        .or_else(|| {
                            self.composed_kana_glyph(
                                &text,
                                pending_glyphs.last().map_or(0, |g| g.source_end),
                            )
                        })
                    {
                        // Before nominal cmap: a composed-only face can render
                        // NFD even when none of its original scalars are mapped.
                        glyph.byte_start = byte_range.start;
                        glyph.byte_end = byte_range.end;
                        pending_glyphs.push(glyph);
                        continue;
                    }
                    #[cfg(feature = "layout")]
                    if !is_right_to_left && !is_vert && mode == TextRunMode::Standard {
                        if let Some(mut glyphs) = self.composed_latin_glyphs(
                            &text,
                            pending_glyphs.last().map_or(0, |g| g.source_end),
                        ) {
                            for glyph in &mut glyphs {
                                glyph.byte_start = byte_range.start;
                                glyph.byte_end = byte_range.end;
                            }
                            pending_glyphs.extend(glyphs);
                            continue;
                        }
                    }
                    let tibetan_cluster = None;
                    #[cfg(feature = "layout")]
                    let tibetan_cluster = (_allow_bounded_script_shaping
                        && Self::is_tibetan_normalization_cluster(&text))
                    .then_some(_cluster_index)
                    .or(tibetan_cluster);
                    let scalars = Self::cluster_glyph_scalars(&text);
                    #[cfg(feature = "layout")]
                    let simple_mkmk_cluster = (scalars.len() == text.chars().count()
                        && scalars.iter().all(|(ch, selector)| {
                            *selector == '\0' && !matches!(*ch, '\u{200c}' | '\u{200d}')
                        }))
                    .then_some(_cluster_index);
                    for (ch, variation_selector) in scalars {
                        // Paragraph analysis has already consumed these controls.
                        // Keep their original bytes in the source text, not a
                        // missing glyph or advance in the shaped stream. Joiners
                        // and variation selectors are deliberately not controls.
                        if bidi_run && Self::is_bidi_format_control(ch) {
                            if matches!(ch, '\u{2066}'..='\u{2069}') {
                                // Isolate initiators and PDI have Joining_Type U.
                                // Even an empty isolate must interrupt joining
                                // (UAX #9 section 3.5), GSUB and positioning.
                                self.flush_shaped_glyphs(
                                    &mut output,
                                    &mut pending_glyphs,
                                    locale,
                                    is_right_to_left,
                                    font_variant,
                                    orientation,
                                    _allow_bounded_script_shaping,
                                    custom_features,
                                    variation_coords,
                                );
                                output.push(ResolvedTextUnit::Boundary);
                            }
                            continue;
                        }
                        let shaping_ch = if bidi_run && is_right_to_left {
                            match unicode_bidi_mirroring::get_mirrored(ch) {
                                Some(mirrored) => mirrored,
                                None if unicode_bidi_mirroring::is_mirroring(ch) => {
                                    return Err(Error::new(ErrorKind::Unsupported,
                                        "BiDi mirror requires a font-authored alternate not supported by this API"));
                                }
                                None => ch,
                            }
                        } else {
                            ch
                        };
                        // Text shaping selects orientation features in the sequence pass.
                        // Raw glyph APIs retain the direct single-glyph alternate path.
                        let glyph_id = self.resolve_glyph_id_with_uvs_cached(
                            shaping_ch,
                            variation_selector,
                            false,
                            cache,
                        )?;
                        #[cfg(feature = "layout")]
                        let source_start = pending_glyphs.last().map_or(0, |g| g.source_end);
                        pending_glyphs.push(ResolvedGlyph {
                            byte_start: byte_range.start,
                            byte_end: byte_range.end,
                            ch,
                            #[cfg(feature = "layout")]
                            shaping_ch,
                            #[cfg(feature = "layout")]
                            kana_residual_mark: kana::residual_mark(&text) == Some(ch),
                            #[cfg(feature = "layout")]
                            source_start,
                            #[cfg(feature = "layout")]
                            source_end: source_start + 1,
                            #[cfg(feature = "layout")]
                            simple_mkmk_cluster,
                            #[cfg(feature = "layout")]
                            tibetan_upper_anchor: None,
                            glyph_id,
                            prefer_color,
                            ligature_components: 1,
                            tibetan_cluster,
                        });
                    }
                }
            }
        }

        self.flush_shaped_glyphs(
            &mut output,
            &mut pending_glyphs,
            locale,
            is_right_to_left,
            font_variant,
            orientation,
            _allow_bounded_script_shaping,
            custom_features,
            variation_coords,
        );
        Ok(output)
    }

    /// Whether every attached selector has an exact cmap14 mapping. This is
    /// a family preference, not proof of renderability (including glyph zero).
    pub(crate) fn has_exact_variations(&self, unit: &ParsedTextUnit) -> bool {
        let ParsedTextUnit::Glyph { text, .. } = unit else {
            return true;
        };
        let Ok(cmap) = self.current_cmap() else {
            return false;
        };
        Self::cluster_glyph_scalars(text)
            .into_iter()
            .all(|(ch, vs)| vs == '\0' || cmap.get_exact_uvs_glyph(ch as u32, vs as u32).is_some())
    }

    pub(crate) fn supports_text_unit(
        &self,
        unit: &ParsedTextUnit,
        text_direction: crate::commands::TextDirection,
        locale: Option<&str>,
        font_variant: crate::commands::FontVariant,
    ) -> bool {
        self.text_unit_support(unit, text_direction, locale, font_variant)
            .is_supported()
    }

    pub(crate) fn text_unit_support(
        &self,
        unit: &ParsedTextUnit,
        text_direction: crate::commands::TextDirection,
        locale: Option<&str>,
        font_variant: crate::commands::FontVariant,
    ) -> TextUnitSupport {
        #[cfg(not(feature = "layout"))]
        let _ = (locale, font_variant);

        match unit {
            ParsedTextUnit::Newline | ParsedTextUnit::Tab => TextUnitSupport {
                has_glyph: true,
                has_outline: true,
                has_color: false,
            },
            ParsedTextUnit::Glyph { text, .. } => {
                let is_vert = text_direction.is_vertical();
                let is_right_to_left = text_direction.is_right_to_left();
                let Ok(shaped_units) =
                    self.shape_text_units(text, is_vert, is_right_to_left, locale, font_variant)
                else {
                    return TextUnitSupport::default();
                };

                #[cfg(feature = "layout")]
                if Self::is_old_hangul_text(text)
                    || Self::is_toned_old_hangul_text(text)
                    || (Self::is_tibetan_normalization_cluster(text)
                        && self
                            .current_gsub()
                            .is_some_and(|gsub| gsub.has_tibetan_stack_features(locale)))
                {
                    // Family probing uses one grapheme, but later same-face
                    // grouping may add an unsupported neighbor and select the
                    // legacy path. Both outputs must have complete coverage.
                    let Ok(legacy) = self.shape_text_units_mode_with_bounded_scripts(
                        text,
                        is_vert,
                        is_right_to_left,
                        locale,
                        font_variant,
                        TextRunMode::Standard,
                        false,
                    ) else {
                        return TextUnitSupport::default();
                    };
                    if legacy.is_empty()
                        || legacy.iter().chain(&shaped_units).any(|unit| match unit {
                            ResolvedTextUnit::Glyph(glyph) => {
                                !self.resolved_glyph_support(glyph.glyph_id).is_supported()
                            }
                            _ => false,
                        })
                    {
                        return TextUnitSupport::default();
                    }
                }

                if !shaped_units
                    .iter()
                    .any(|unit| matches!(unit, ResolvedTextUnit::Glyph(_)))
                {
                    return TextUnitSupport::default();
                }

                let mut support = TextUnitSupport::default();
                for unit in shaped_units {
                    let ResolvedTextUnit::Glyph(glyph) = unit else {
                        continue;
                    };
                    let current = self.resolved_glyph_support(glyph.glyph_id);
                    if !current.is_supported() {
                        return TextUnitSupport::default();
                    }
                    support.has_glyph = true;
                    support.has_outline |= current.has_outline;
                    support.has_color |= current.has_color;
                }

                support
            }
        }
    }

    fn resolved_glyph_support(&self, glyph_id: usize) -> TextUnitSupport {
        if glyph_id == 0 {
            return TextUnitSupport::default();
        }
        let mut support = TextUnitSupport {
            has_glyph: true,
            ..TextUnitSupport::default()
        };
        #[cfg(feature = "cff")]
        if let Some(cff) = self.current_cff() {
            // CFF outlines are decoded before color layers during rendering.
            // Color metadata cannot make an out-of-range CharString safe.
            if glyph_id >= cff.char_string.data.data.len() {
                return TextUnitSupport::default();
            }
            support.has_outline = true;
        }
        support.has_outline |= self
            .current_glyf()
            .and_then(|glyf| glyf.get_glyph(glyph_id))
            .is_some();
        support.has_color = self
            .current_colr()
            .is_some_and(|colr| colr.has_glyph(glyph_id as u16))
            || self
                .current_sbix()
                .and_then(|sbix| sbix.get_raster_glyph(glyph_id as u32, 16.0, "px"))
                .is_some()
            || self
                .current_svg_table()
                .is_some_and(|svg| svg.has_glyph(glyph_id as u32));
        support
    }

    fn push_svg_html_unit(
        &self,
        svgs: &mut Vec<String>,
        unit: ParsedTextUnit,
        fontsize: f64,
        fontunit: &str,
        is_vert: bool,
    ) -> Result<(), Error> {
        match unit {
            ParsedTextUnit::Newline => {
                svgs.push("<br>".to_string());
            }
            ParsedTextUnit::Tab => {
                svgs.push(
                    "<span style=\"width: 4em; display: inline-block;\"></span>\n".to_string(),
                );
            }
            ParsedTextUnit::Glyph {
                text,
                ch,
                variation_selector,
            } => {
                // A two-scalar grapheme need not be a base + variation selector
                // (e.g. Prepend or SpacingMark). Never omit its second glyph.
                let svg = if text.chars().count() > 2
                    || text.contains('\u{200D}')
                    || Self::cluster_glyph_scalars(&text).len() > 1
                {
                    self.text2svg(&text, fontsize, fontunit)?
                } else {
                    self.get_svg_with_uvs_axis(ch, variation_selector, fontsize, fontunit, is_vert)?
                };
                svgs.push(svg);
            }
        }
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn debug_shape_glyph_ids(
        &self,
        text: &str,
        locale: Option<&str>,
    ) -> Result<Vec<usize>, Error> {
        let mut glyph_ids = Vec::new();
        for unit in self.shape_text_units(
            text,
            false,
            false,
            locale,
            crate::commands::FontVariant::Normal,
        )? {
            if let ResolvedTextUnit::Glyph(glyph) = unit {
                glyph_ids.push(glyph.glyph_id);
            }
        }
        Ok(glyph_ids)
    }

    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn debug_shape_glyph_ids_with_direction(
        &self,
        text: &str,
        locale: Option<&str>,
        is_right_to_left: bool,
    ) -> Result<Vec<usize>, Error> {
        let mut glyph_ids = Vec::new();
        for unit in self.shape_text_units(
            text,
            false,
            is_right_to_left,
            locale,
            crate::commands::FontVariant::Normal,
        )? {
            if let ResolvedTextUnit::Glyph(glyph) = unit {
                glyph_ids.push(glyph.glyph_id);
            }
        }
        Ok(glyph_ids)
    }

    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn debug_shape_glyph_ids_with_variant(
        &self,
        text: &str,
        locale: Option<&str>,
        font_variant: crate::commands::FontVariant,
    ) -> Result<Vec<usize>, Error> {
        let mut glyph_ids = Vec::new();
        for unit in self.shape_text_units(text, false, false, locale, font_variant)? {
            if let ResolvedTextUnit::Glyph(glyph) = unit {
                glyph_ids.push(glyph.glyph_id);
            }
        }
        Ok(glyph_ids)
    }

    fn default_line_height(&self) -> Result<f64, Error> {
        self.default_line_height_with_options(&crate::commands::FontOptions::from_parsed(self))
    }

    pub(crate) fn em_size_with_options(
        &self,
        options: &crate::commands::FontOptions<'_>,
    ) -> Result<f32, Error> {
        // Match text2glyph_run_impl: font_size is a line height, not always an em.
        let scale =
            options.font_size / (self.default_line_height_with_options(options)? as f32).max(1.0);
        let em = self.current_head()?.units_per_em as f32 * scale;
        if !em.is_finite() || em <= 0.0 {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "scaled em must be positive and finite",
            ));
        }
        Ok(em)
    }

    pub(crate) fn glyph_scale_with_options(
        &self,
        options: &crate::commands::FontOptions<'_>,
    ) -> Result<(f32, f32), Error> {
        if !options.font_size.is_finite() || options.font_size <= 0.0 {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "font_size must be a positive finite value",
            ));
        }
        if !options.font_stretch.0.is_finite() || options.font_stretch.0 < 0.0 {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "font_stretch must be a finite non-negative value",
            ));
        }

        let default_line_height = self.default_line_height_with_options(options)? as f32;
        let scale_y = options.font_size / default_line_height.max(1.0);
        let scale_x = scale_y * options.font_stretch.0.max(0.0);
        Ok((scale_x, scale_y))
    }

    fn default_line_height_with_options(
        &self,
        options: &crate::commands::FontOptions<'_>,
    ) -> Result<f64, Error> {
        let hhea = self.current_hhea()?;
        let coordinates = self.normalized_variation_coords(options);
        let ascender = self.metric_value_i16(tag4("hasc"), hhea.get_accender(), &coordinates);
        let descender = self.metric_value_i16(tag4("hdsc"), hhea.get_descender(), &coordinates);
        let line_gap = self.metric_value_i16(tag4("hlgp"), hhea.get_line_gap(), &coordinates);
        Ok((ascender - descender + line_gap) as f64)
    }

    #[allow(dead_code)]
    fn glyph_unit_at(units: &[ResolvedTextUnit], index: usize) -> Option<ResolvedGlyph> {
        match units.get(index) {
            Some(ResolvedTextUnit::Glyph(glyph)) => Some(*glyph),
            _ => None,
        }
    }

    fn resolved_glyph_can_use_outline(
        &self,
        open_type_glyph: &OpenTypeGlyph,
        glyph_id: usize,
    ) -> bool {
        if self
            .current_colr()
            .map(|colr| colr.has_glyph(glyph_id as u16))
            .unwrap_or(false)
        {
            return true;
        }

        #[cfg(feature = "cff")]
        if self.current_cff().is_some() {
            return true;
        }

        if self.current_outline_format() == GlyphFormat::CFF2 {
            return false;
        }

        matches!(
            open_type_glyph.glyph,
            FontData::Glyph(_) | FontData::ParsedGlyph(_)
        )
    }

    #[cfg(feature = "svg-fonts")]
    fn build_svg_layers(
        &self,
        glyph_id: usize,
        layout: &FontLayout,
        scale_x: f32,
        scale_y: f32,
    ) -> Option<Vec<GlyphLayer>> {
        let document = self.current_svg_table()?.get_glyph_document_with_units(
            glyph_id as u32,
            layout,
            self.current_head().ok()?.units_per_em,
        )?;
        Some(svg_document_to_glyph_layers(&document, scale_x, scale_y))
    }

    fn position_adjustments(
        &self,
        units: &[ResolvedTextUnit],
        locale: Option<&str>,
        is_vertical: bool,
        scale_x: f32,
        scale_y: f32,
        variation_coords: &[f32],
    ) -> Vec<GlyphPositionAdjustment> {
        self.position_adjustments_with_options(
            units,
            locale,
            is_vertical,
            scale_x,
            scale_y,
            variation_coords,
            &[],
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn position_adjustments_with_options(
        &self,
        units: &[ResolvedTextUnit],
        locale: Option<&str>,
        is_vertical: bool,
        scale_x: f32,
        scale_y: f32,
        variation_coords: &[f32],
        custom_features: &[crate::commands::FontFeatureSetting],
    ) -> Vec<GlyphPositionAdjustment> {
        let mut adjustments = vec![GlyphPositionAdjustment::default(); units.len()];
        #[cfg(not(feature = "layout"))]
        let _ = (
            locale,
            is_vertical,
            scale_x,
            scale_y,
            variation_coords,
            custom_features,
            &mut adjustments,
        );
        #[cfg(feature = "layout")]
        if let Some(gpos) = self.current_gpos() {
            let glyphs: Vec<_> = (0..units.len())
                .map(|index| Self::glyph_unit_at(units, index).map(|unit| unit.glyph_id as u16))
                .collect();
            let (pairs, pair_coverage) = gpos.pair_adjustments_with_options(
                &glyphs,
                is_vertical,
                locale,
                self.current_gdef(),
                variation_coords,
                custom_features,
            );
            let cursives = if !is_vertical {
                gpos.cursive_adjustments_with_options(
                    &glyphs,
                    locale,
                    self.current_gdef(),
                    variation_coords,
                    custom_features,
                )
            } else {
                vec![gpos::SingleAdjustment::default(); glyphs.len()]
            };
            for (index, pair) in pairs.into_iter().enumerate() {
                let Some(glyph) = glyphs[index] else { continue };
                let single = gpos
                    .lookup_single_adjustment_with_options(
                        glyph,
                        is_vertical,
                        locale,
                        self.current_gdef(),
                        variation_coords,
                        custom_features,
                    )
                    .unwrap_or_default();
                let cursive = cursives[index];
                adjustments[index] = GlyphPositionAdjustment {
                    authored_pair: pair_coverage[index],
                    placement_x: (pair.x_placement + single.x_placement + cursive.x_placement)
                        as f32
                        * scale_x,
                    placement_y: (pair.y_placement + single.y_placement + cursive.y_placement)
                        as f32
                        * scale_y,
                    advance_x: (pair.x_advance + single.x_advance + cursive.x_advance) as f32
                        * scale_x,
                    advance_y: (pair.y_advance + single.y_advance + cursive.y_advance) as f32
                        * scale_y,
                };
            }
        }
        adjustments
    }

    #[cfg(feature = "layout")]
    fn mark_attachment_for_index(
        &self,
        units: &[ResolvedTextUnit],
        unit_glyph_indices: &[Option<usize>],
        index: usize,
        locale: Option<&str>,
        scale_x: f32,
        scale_y: f32,
    ) -> Option<GlyphAttachmentPlacement> {
        let gpos = self.current_gpos()?;
        let current = Self::glyph_unit_at(units, index)?;
        if let Some((previous_mark_unit_index, adjustment)) = gpos.lookup_mark_to_mark_attachment(
            index,
            |at| Self::glyph_unit_at(units, at).map(|glyph| glyph.glyph_id as u16),
            || self.simple_mkmk_span(units, unit_glyph_indices, index),
            locale,
            self.current_gdef(),
        ) {
            let glyph_index = unit_glyph_indices
                .get(previous_mark_unit_index)
                .and_then(|glyph_index| *glyph_index)?;
            return Some(GlyphAttachmentPlacement {
                glyph_index,
                adjustment: GlyphPositionAdjustment {
                    authored_pair: false,
                    placement_x: adjustment.x_placement as f32 * scale_x,
                    // GPOS anchors are Y-up; glyph run coordinates are Y-down.
                    placement_y: -(adjustment.y_placement as f32) * scale_y,
                    advance_x: 0.0,
                    advance_y: 0.0,
                },
            });
        }

        let base_index = self.find_previous_spacing_glyph_index(units, index)?;
        let base = Self::glyph_unit_at(units, base_index)?;
        let glyph_index = unit_glyph_indices
            .get(base_index)
            .and_then(|glyph_index| *glyph_index)?;
        let ligature_component_index = base.ligature_components.saturating_sub(1) as usize;
        let adjustment = if let Some(anchor) = current.tibetan_upper_anchor {
            // The certified output is a GDEF Base, not a Ligature. Never infer
            // a MarkLigPos component from the number of consumed consonants.
            if base_index + 1 != index
                || base.tibetan_cluster != current.tibetan_cluster
                || base.source_end != current.source_start
            {
                return None;
            }
            gpos.lookup_mark_to_base_adjustment(
                base.glyph_id as u16,
                current.glyph_id as u16,
                locale,
                self.current_gdef(),
            )
            .or(Some(anchor))
        } else if base.ligature_components > 1 {
            gpos.lookup_mark_to_ligature_adjustment(
                base.glyph_id as u16,
                current.glyph_id as u16,
                ligature_component_index,
                locale,
                self.current_gdef(),
            )
            .or_else(|| {
                gpos.lookup_mark_to_base_adjustment(
                    base.glyph_id as u16,
                    current.glyph_id as u16,
                    locale,
                    self.current_gdef(),
                )
            })
        } else {
            gpos.lookup_mark_to_base_adjustment(
                base.glyph_id as u16,
                current.glyph_id as u16,
                locale,
                self.current_gdef(),
            )
        }
        .or_else(|| {
            // Deliberately limited to an adjacent consonant and simple vowel.
            // Tibetan stacks and decomposable vowels need a full shaping plan.
            let simple_pair = base_index + 1 == index
                && base.ligature_components == 1
                && current.ligature_components == 1
                && matches!(base.shaping_ch, '\u{0f40}'..='\u{0f47}' | '\u{0f49}'..='\u{0f6c}')
                && matches!(
                    current.shaping_ch,
                    '\u{0f71}' | '\u{0f72}' | '\u{0f74}' | '\u{0f7a}'..='\u{0f7d}' | '\u{0f80}'
                );
            if !simple_pair {
                return None;
            }
            gpos.lookup_tibetan_vowel_adjustment(
                base.glyph_id as u16,
                current.glyph_id as u16,
                locale,
                self.current_gdef(),
            )
        })?;

        Some(GlyphAttachmentPlacement {
            glyph_index,
            adjustment: GlyphPositionAdjustment {
                authored_pair: false,
                placement_x: adjustment.x_placement as f32 * scale_x,
                // GPOS anchors are Y-up; glyph run and outline coordinates are Y-down.
                placement_y: -(adjustment.y_placement as f32) * scale_y,
                advance_x: 0.0,
                advance_y: 0.0,
            },
        })
    }

    #[cfg(not(feature = "layout"))]
    fn mark_attachment_for_index(
        &self,
        units: &[ResolvedTextUnit],
        unit_glyph_indices: &[Option<usize>],
        index: usize,
        locale: Option<&str>,
        scale_x: f32,
        scale_y: f32,
    ) -> Option<GlyphAttachmentPlacement> {
        let _ = (units, unit_glyph_indices, index, locale, scale_x, scale_y);
        None
    }

    #[cfg(feature = "layout")]
    fn simple_mkmk_span(
        &self,
        units: &[ResolvedTextUnit],
        emitted: &[Option<usize>],
        index: usize,
    ) -> bool {
        let Some(gdef) = self.current_gdef() else {
            return false;
        };
        let Some(current) = Self::glyph_unit_at(units, index) else {
            return false;
        };
        let Some(cluster) = current.simple_mkmk_cluster else {
            return false;
        };
        let mut cursor = index;
        let mut next_start = current.source_end;
        loop {
            let Some(glyph) = Self::glyph_unit_at(units, cursor) else {
                return false;
            };
            if glyph.simple_mkmk_cluster != Some(cluster)
                || glyph.ligature_components != 1
                || glyph.source_start.checked_add(1) != Some(glyph.source_end)
                || glyph.source_end != next_start
                || (cursor != index && emitted.get(cursor).and_then(|item| *item).is_none())
            {
                return false;
            }
            match gdef.glyph_class(glyph.glyph_id as u16) {
                Some(gdef::GlyphClass::Base) => return cursor < index,
                Some(gdef::GlyphClass::Mark) => {}
                _ => return false,
            }
            next_start = glyph.source_start;
            let Some(previous) = cursor.checked_sub(1) else {
                return false;
            };
            cursor = previous;
        }
    }

    #[cfg(feature = "layout")]
    fn find_previous_spacing_glyph_index(
        &self,
        units: &[ResolvedTextUnit],
        index: usize,
    ) -> Option<usize> {
        let mut cursor = index.checked_sub(1)?;
        loop {
            match Self::glyph_unit_at(units, cursor) {
                Some(glyph) if !self.gdef_is_mark_for_attachment(glyph.glyph_id as u16) => {
                    return Some(cursor);
                }
                Some(_) => {
                    cursor = cursor.checked_sub(1)?;
                }
                None => return None,
            }
        }
    }

    #[cfg(not(feature = "layout"))]
    fn find_previous_spacing_glyph_index(
        &self,
        units: &[ResolvedTextUnit],
        index: usize,
    ) -> Option<usize> {
        let _ = (units, index);
        None
    }

    #[cfg(feature = "layout")]
    fn gdef_is_mark_for_attachment(&self, glyph_id: u16) -> bool {
        self.current_gdef()
            .map(|gdef| gdef.is_mark_glyph(glyph_id))
            .unwrap_or(false)
    }

    #[cfg(not(feature = "layout"))]
    fn gdef_is_mark_for_attachment(&self, glyph_id: u16) -> bool {
        let _ = glyph_id;
        false
    }

    #[cfg(feature = "layout")]
    fn gdef_has_legacy_mark_evidence(&self, glyph_id: u16) -> bool {
        self.current_gdef()
            .map(|gdef| {
                gdef.is_mark_glyph(glyph_id)
                    && (gdef.mark_attachment_class(glyph_id).is_some()
                        || gdef.has_attach_points(glyph_id))
            })
            .unwrap_or(false)
    }

    #[cfg(not(feature = "layout"))]
    fn gdef_has_legacy_mark_evidence(&self, glyph_id: u16) -> bool {
        let _ = glyph_id;
        false
    }

    pub fn text2glyph_run(
        &self,
        text: &str,
        options: &crate::commands::FontOptions<'_>,
    ) -> Result<GlyphRun, Error> {
        self.text2glyph_run_impl(text, options, TextRunMode::Standard)
    }

    pub(crate) fn text2glyph_run_sideways_ltr(
        &self,
        text: &str,
        options: &crate::commands::FontOptions<'_>,
    ) -> Result<GlyphRun, Error> {
        let options = options
            .clone()
            .with_text_direction(crate::commands::TextDirection::LeftToRight);
        self.text2glyph_run_impl(text, &options, TextRunMode::SidewaysLtr)
    }

    pub(crate) fn text2glyph_run_mixed_upright(
        &self,
        text: &str,
        options: &crate::commands::FontOptions<'_>,
    ) -> Result<GlyphRun, Error> {
        let options = options
            .clone()
            .with_text_direction(crate::commands::TextDirection::TopToBottom);
        self.text2glyph_run_impl(text, &options, TextRunMode::MixedUpright)
    }

    #[allow(dead_code)] // Retained tuple adapter for internal compatibility/tests.
    pub(crate) fn text2glyph_run_sideways_ltr_mapped(
        &self,
        text: &str,
        options: &crate::commands::FontOptions<'_>,
    ) -> Result<(GlyphRun, Vec<std::ops::Range<usize>>), Error> {
        let options = options
            .clone()
            .with_text_direction(crate::commands::TextDirection::LeftToRight);
        self.text2glyph_run_impl_mapped(text, &options, TextRunMode::SidewaysLtr)
    }

    #[allow(dead_code)] // Retained tuple adapter for internal compatibility/tests.
    pub(crate) fn text2glyph_run_mixed_upright_mapped(
        &self,
        text: &str,
        options: &crate::commands::FontOptions<'_>,
    ) -> Result<(GlyphRun, Vec<std::ops::Range<usize>>), Error> {
        let options = options
            .clone()
            .with_text_direction(crate::commands::TextDirection::TopToBottom);
        self.text2glyph_run_impl_mapped(text, &options, TextRunMode::MixedUpright)
    }

    fn text2glyph_run_impl(
        &self,
        text: &str,
        options: &crate::commands::FontOptions<'_>,
        mode: TextRunMode,
    ) -> Result<GlyphRun, Error> {
        Ok(self.text2glyph_run_impl_mapped(text, options, mode)?.0)
    }

    /// Shapes with conservative original UTF-8 grapheme envelopes per output glyph.
    #[allow(dead_code)] // Retained tuple adapter for internal compatibility/tests.
    pub(crate) fn text2glyph_run_mapped(
        &self,
        text: &str,
        options: &crate::commands::FontOptions<'_>,
    ) -> Result<(GlyphRun, Vec<std::ops::Range<usize>>), Error> {
        self.text2glyph_run_impl_mapped(text, options, TextRunMode::Standard)
    }

    pub(crate) fn text2glyph_run_with_carets(
        &self,
        text: &str,
        options: &crate::commands::FontOptions<'_>,
    ) -> Result<MappedGlyphOutput, Error> {
        self.text2glyph_run_layout_with_carets(text, options, TextRunMode::Standard, false)
    }

    pub(crate) fn text2glyph_run_sideways_ltr_with_carets(
        &self,
        text: &str,
        options: &crate::commands::FontOptions<'_>,
    ) -> Result<MappedGlyphOutput, Error> {
        let options = options
            .clone()
            .with_text_direction(crate::TextDirection::LeftToRight);
        self.text2glyph_run_layout_with_carets(text, &options, TextRunMode::SidewaysLtr, false)
    }

    pub(crate) fn text2glyph_run_mixed_upright_with_carets(
        &self,
        text: &str,
        options: &crate::commands::FontOptions<'_>,
    ) -> Result<MappedGlyphOutput, Error> {
        let options = options
            .clone()
            .with_text_direction(crate::TextDirection::TopToBottom);
        self.text2glyph_run_layout_with_carets(text, &options, TextRunMode::MixedUpright, false)
    }

    fn text2glyph_run_impl_mapped(
        &self,
        text: &str,
        options: &crate::commands::FontOptions<'_>,
        mode: TextRunMode,
    ) -> Result<(GlyphRun, Vec<std::ops::Range<usize>>), Error> {
        self.text2glyph_run_layout_mapped(text, options, mode, false)
    }

    /// Shapes an upstream-resolved horizontal BiDi level run in logical order.
    /// Mirroring changes only the shaping scalar, never the source byte envelope.
    #[allow(dead_code)] // Retained tuple adapter for internal compatibility/tests.
    pub(crate) fn text2glyph_run_bidi_mapped(
        &self,
        text: &str,
        options: &crate::commands::FontOptions<'_>,
    ) -> Result<(GlyphRun, Vec<std::ops::Range<usize>>), Error> {
        Ok(self
            .text2glyph_run_bidi_with_carets(text, options)?
            .into_tuple())
    }

    pub(crate) fn text2glyph_run_bidi_with_carets(
        &self,
        text: &str,
        options: &crate::commands::FontOptions<'_>,
    ) -> Result<MappedGlyphOutput, Error> {
        if options.text_direction.is_vertical()
            || text.chars().any(|ch| {
                matches!(
                    ch,
                    '\u{202d}'
                        | '\u{202e}'
                        | '\t'
                        | '\r'
                        | '\n'
                        | '\u{000b}'
                        | '\u{000c}'
                        | '\u{0085}'
                        | '\u{2028}'
                        | '\u{2029}'
                )
            })
        {
            return Err(Error::new(
                ErrorKind::Unsupported,
                "BiDi run shaping requires one horizontal line without overrides or tabs",
            ));
        }
        self.text2glyph_run_layout_with_carets(text, options, TextRunMode::Standard, true)
    }

    fn text2glyph_run_layout_mapped(
        &self,
        text: &str,
        options: &crate::commands::FontOptions<'_>,
        mode: TextRunMode,
        bidi_run: bool,
    ) -> Result<(GlyphRun, Vec<std::ops::Range<usize>>), Error> {
        Ok(self
            .text2glyph_run_layout_with_carets(text, options, mode, bidi_run)?
            .into_tuple())
    }

    fn text2glyph_run_layout_with_carets(
        &self,
        text: &str,
        options: &crate::commands::FontOptions<'_>,
        mode: TextRunMode,
        bidi_run: bool,
    ) -> Result<MappedGlyphOutput, Error> {
        let _ = self.current_head()?;

        let (scale_x, scale_y) = self.glyph_scale_with_options(options)?;
        let line_height = options.line_height.unwrap_or(options.font_size);
        let is_vertical = options.text_direction.is_vertical();
        let is_right_to_left = options.text_direction.is_right_to_left();
        if !line_height.is_finite() || line_height <= 0.0 {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "line_height must be a positive finite value",
            ));
        }

        let mut glyphs: Vec<PositionedGlyph> = Vec::new();
        let mut source_ranges = Vec::new();
        let mut ligature_carets = Vec::new();
        let mut layer_origins = Vec::new();
        let mut cursor_x = 0.0f32;
        let mut cursor_y = 0.0f32;
        let tab_advance = line_height;
        let variation_coords = self.normalized_variation_coords(options);
        let cache = match options.font {
            Some(crate::commands::FontRef::Loaded(face)) => Some(face.cache()),
            _ => None,
        };
        let variation_coords_bits: Vec<u32> =
            variation_coords.iter().copied().map(f32::to_bits).collect();
        let shape_key = if cache.is_some() && !text.is_empty() && text.len() <= 256 {
            Some(crate::cache::ShapeCacheKey {
                text: text.to_string(),
                mode: match mode {
                    TextRunMode::Standard => 0,
                    TextRunMode::SidewaysLtr => 1,
                    TextRunMode::MixedUpright => 2,
                },
                bidi_run,
                text_direction: match options.text_direction {
                    crate::TextDirection::LeftToRight => 0,
                    crate::TextDirection::RightToLeft => 1,
                    crate::TextDirection::TopToBottom => 2,
                },
                locale: options.locale.map(str::to_string),
                font_variant: match options.font_variant {
                    crate::FontVariant::Normal => 0,
                    crate::FontVariant::SmallCaps => 1,
                    crate::FontVariant::Jis78 => 2,
                    crate::FontVariant::Jis90 => 3,
                    crate::FontVariant::TraditionalForms => 4,
                    crate::FontVariant::NlcKanjiForms => 5,
                },
                font_size_bits: options.font_size.to_bits(),
                line_height_bits: options.line_height.map(f32::to_bits),
                stretch_bits: options.font_stretch.0.to_bits(),
                features: options.features.iter().map(|f| (f.tag, f.value)).collect(),
                variation_coords: variation_coords_bits.clone(),
            })
        } else {
            None
        };
        if let (Some(cache), Some(ref key)) = (cache, &shape_key) {
            if let Some(cached) = cache.get_shape(key) {
                return Ok(cached);
            }
        }
        #[allow(unused_mut)]
        let shaped_units = self.shape_text_units_with_options_cached(
            text,
            is_vertical && mode == TextRunMode::Standard,
            is_right_to_left,
            options.locale,
            options.font_variant,
            mode,
            true,
            bidi_run,
            &options.features,
            &variation_coords,
            cache,
        )?;
        let adjustments = self.position_adjustments_with_options(
            &shaped_units,
            options.locale,
            is_vertical,
            scale_x,
            scale_y,
            &variation_coords,
            &options.features,
        );
        let mut unit_glyph_indices = vec![None; shaped_units.len()];

        for (index, unit) in shaped_units.iter().enumerate() {
            match *unit {
                ResolvedTextUnit::Boundary => {}
                ResolvedTextUnit::Newline => {
                    if is_vertical {
                        cursor_x -= line_height;
                        cursor_y = 0.0;
                    } else {
                        cursor_x = 0.0;
                        cursor_y += line_height;
                    }
                }
                ResolvedTextUnit::Tab => {
                    if is_vertical {
                        cursor_y += tab_advance * 4.0;
                    } else if is_right_to_left {
                        cursor_x -= tab_advance * 4.0;
                    } else {
                        cursor_x += tab_advance * 4.0;
                    }
                }
                ResolvedTextUnit::Glyph(resolved) => {
                    let glyph_cache_key = crate::cache::GlyphCacheKey {
                        glyph_id: resolved.glyph_id,
                        is_vertical,
                        prefer_color: resolved.prefer_color,
                        font_size_bits: options.font_size.to_bits(),
                        stretch_bits: options.font_stretch.0.to_bits(),
                        scale_x_bits: scale_x.to_bits(),
                        scale_y_bits: scale_y.to_bits(),
                        variation_coords: variation_coords_bits.clone(),
                    };
                    #[cfg(feature = "layout")]
                    let mut cached_glyph_data = None;
                    let cached_build = if let Some(cached) =
                        cache.and_then(|c| c.get_glyph(&glyph_cache_key))
                    {
                        cached
                    } else {
                        let glyph_data = self.get_glyph_from_id_with_options(
                            resolved.glyph_id,
                            is_vertical,
                            options,
                        );
                        let open_type_glyph = glyph_data
                            .open_type_glyf
                            .as_ref()
                            .ok_or_else(|| Error::other("glyph is none"))?;
                        let glyph_id = glyph_data.glyph_id;
                        let can_use_outline =
                            self.resolved_glyph_can_use_outline(open_type_glyph, glyph_id);
                        #[cfg(feature = "svg-fonts")]
                        let can_use_svg = self
                            .current_svg_table()
                            .map(|svg| svg.has_glyph(glyph_id as u32))
                            .unwrap_or(false);
                        #[cfg(not(feature = "svg-fonts"))]
                        let can_use_svg = false;

                        let mut rendered_colr = false;
                        let layers = if let Some(sbix) = self.current_sbix() {
                            if let Some(bitmap) =
                                sbix.get_raster_glyph(glyph_id as u32, options.font_size, "px")
                            {
                                if resolved.prefer_color || !can_use_outline {
                                    let mut raster =
                                        RasterGlyphLayer::from_encoded(bitmap.glyph_data);
                                    raster.offset_x =
                                        bitmap.offset_x * options.font_stretch.0.max(0.0);
                                    raster.offset_y = bitmap.offset_y;
                                    raster.width = bitmap.width;
                                    raster.height = bitmap.height;
                                    vec![GlyphLayer::Raster(raster)]
                                } else {
                                    self.build_outline_layers(
                                        glyph_id,
                                        open_type_glyph,
                                        scale_x,
                                        scale_y,
                                        &mut rendered_colr,
                                    )?
                                }
                            } else {
                                #[cfg(feature = "svg-fonts")]
                                {
                                    if can_use_svg && (resolved.prefer_color || !can_use_outline) {
                                        self.build_svg_layers(
                                            glyph_id,
                                            &open_type_glyph.layout,
                                            scale_x,
                                            scale_y,
                                        )
                                        .ok_or_else(
                                            || {
                                                Error::new(
                                                    ErrorKind::Unsupported,
                                                    format!(
                                                    "failed to extract SVG glyph layer for {:?}",
                                                    resolved.ch
                                                ),
                                                )
                                            },
                                        )?
                                    } else {
                                        self.build_outline_layers(
                                            glyph_id,
                                            open_type_glyph,
                                            scale_x,
                                            scale_y,
                                            &mut rendered_colr,
                                        )?
                                    }
                                }
                                #[cfg(not(feature = "svg-fonts"))]
                                {
                                    self.build_outline_layers(
                                        glyph_id,
                                        open_type_glyph,
                                        scale_x,
                                        scale_y,
                                        &mut rendered_colr,
                                    )?
                                }
                            }
                        } else {
                            #[cfg(feature = "svg-fonts")]
                            {
                                if can_use_svg && (resolved.prefer_color || !can_use_outline) {
                                    self.build_svg_layers(
                                        glyph_id,
                                        &open_type_glyph.layout,
                                        scale_x,
                                        scale_y,
                                    )
                                    .ok_or_else(|| {
                                        Error::new(
                                            ErrorKind::Unsupported,
                                            format!(
                                                "failed to extract SVG glyph layer for {:?}",
                                                resolved.ch
                                            ),
                                        )
                                    })?
                                } else {
                                    self.build_outline_layers(
                                        glyph_id,
                                        open_type_glyph,
                                        scale_x,
                                        scale_y,
                                        &mut rendered_colr,
                                    )?
                                }
                            }
                            #[cfg(not(feature = "svg-fonts"))]
                            {
                                self.build_outline_layers(
                                    glyph_id,
                                    open_type_glyph,
                                    scale_x,
                                    scale_y,
                                    &mut rendered_colr,
                                )?
                            }
                        };

                        let mut metrics =
                            glyph_metrics_from_layout(&open_type_glyph.layout, scale_x, scale_y);
                        let mut font_metrics =
                            font_metrics_from_layout(&open_type_glyph.layout, scale_y);
                        if is_vertical {
                            font_metrics.flow = GlyphFlow::Vertical;
                            if let FontLayout::Horizontal(layout) = &open_type_glyph.layout {
                                let height = layout.accender - layout.descender;
                                let height = if height > 0 {
                                    height as f32
                                } else {
                                    self.current_head()?.units_per_em.max(1) as f32
                                };
                                metrics.advance_x = 0.0;
                                metrics.advance_y = if layout.advance_width == 0 {
                                    0.0
                                } else {
                                    height * scale_y
                                };
                            }
                        }
                        let static_colr_outline = rendered_colr
                            && self.current_outline_format() == GlyphFormat::OpenTypeGlyph
                            && self.current_fvar().is_none()
                            && self
                                .current_colr()
                                .map(|colr| colr.is_version_zero())
                                .unwrap_or(false)
                            && matches!(open_type_glyph.layout, FontLayout::Vertical(_));
                        let vertical_outline = is_vertical
                            && layers
                                .iter()
                                .all(|layer| matches!(layer, GlyphLayer::Path(_)))
                            && match self.current_colr() {
                                Some(colr) => {
                                    static_colr_outline || !colr.has_glyph(glyph_id as u16)
                                }
                                None => true,
                            };
                        #[cfg(feature = "svg-fonts")]
                        let vertical_outline = vertical_outline
                            && !(can_use_svg && (resolved.prefer_color || !can_use_outline));
                        let vertical_origin_offset = if vertical_outline {
                            self.monochrome_vertical_origin_offset(
                                glyph_id,
                                open_type_glyph,
                                scale_x,
                                scale_y,
                            )
                        } else {
                            None
                        };
                        let build = crate::cache::CachedGlyphBuild {
                            layers,
                            metrics,
                            font_metrics,
                            rendered_colr,
                            can_use_outline,
                            can_use_svg,
                            static_colr_outline,
                            vertical_origin_offset,
                        };
                        if let Some(cache) = cache {
                            cache.insert_glyph(glyph_cache_key, build.clone());
                        }
                        #[cfg(feature = "layout")]
                        {
                            cached_glyph_data = Some(glyph_data);
                        }
                        build
                    };

                    let glyph_id = resolved.glyph_id;
                    let mut layers = cached_build.layers;
                    let mut metrics = cached_build.metrics;
                    let font_metrics = cached_build.font_metrics;
                    let _rendered_colr = cached_build.rendered_colr;
                    #[cfg_attr(not(feature = "layout"), allow(unused_variables))]
                    let can_use_outline = cached_build.can_use_outline;
                    #[cfg(feature = "svg-fonts")]
                    let can_use_svg = cached_build.can_use_svg;
                    #[cfg(not(feature = "svg-fonts"))]
                    let _ = cached_build.can_use_svg;
                    let static_colr_outline = cached_build.static_colr_outline;
                    let mut adjustment = adjustments[index];
                    // GPOS placement is Cartesian (Y-up); this run is Y-down.
                    // Advances are directional: positive YAdvance increases the
                    // TTB advance height, so it must not be negated here.
                    adjustment.placement_y = -adjustment.placement_y;
                    let mark_attachment = self.mark_attachment_for_index(
                        &shaped_units,
                        &unit_glyph_indices,
                        index,
                        options.locale,
                        scale_x,
                        scale_y,
                    );
                    let uses_gpos_mark_attachment = mark_attachment.is_some();
                    let gdef_attach_glyph_index = if !uses_gpos_mark_attachment
                        && self.gdef_has_legacy_mark_evidence(glyph_id as u16)
                    {
                        self.find_previous_spacing_glyph_index(&shaped_units, index)
                            .and_then(|unit_index| unit_glyph_indices.get(unit_index))
                            .and_then(|glyph_index| *glyph_index)
                    } else {
                        None
                    };
                    // Keep the historical nominal-zeroing policy separate from
                    // attachment. GDEF classes/AttachList do not supply an anchor.
                    let zero_gdef_nominal_advance = gdef_attach_glyph_index
                        .and_then(|index| glyphs.get(index))
                        .is_some();
                    #[cfg(feature = "layout")]
                    let gdef_attach_glyph_index =
                        gdef_attach_glyph_index.filter(|_| self.current_gpos().is_none());
                    let attach_glyph_index = mark_attachment
                        .map(|attachment| attachment.glyph_index)
                        .or(gdef_attach_glyph_index);
                    let attachment_base = attach_glyph_index.and_then(|index| glyphs.get(index));
                    let uses_mark_attachment = attachment_base.is_some();
                    // Attached marks start with zero advance, then GPOS may
                    // explicitly add one. Do not erase SinglePos values afterward.
                    let zero_nominal_advance = uses_mark_attachment || zero_gdef_nominal_advance;
                    #[cfg(feature = "layout")]
                    let zero_nominal_advance = zero_nominal_advance
                        || (!adjustment.authored_pair
                            && self.zero_residual_kana_advance(
                                &resolved,
                                options.locale,
                                is_vertical,
                            ));
                    if zero_nominal_advance {
                        metrics.advance_x = 0.0;
                        metrics.advance_y = 0.0;
                    }
                    metrics.advance_x += adjustment.advance_x;
                    metrics.advance_y += adjustment.advance_y;
                    let origin_x = if let Some(base_glyph) = attachment_base {
                        let base_x = base_glyph.x;
                        let placement_x = mark_attachment
                            .map(|mark| mark.adjustment.placement_x)
                            .unwrap_or(0.0)
                            + adjustment.placement_x;
                        base_x + placement_x
                    } else if is_right_to_left && !is_vertical {
                        cursor_x - metrics.advance_x + adjustment.placement_x
                    } else {
                        cursor_x + adjustment.placement_x
                    };
                    let origin_y = if let Some(base_glyph) = attachment_base {
                        let base_y = base_glyph.y;
                        let placement_y = mark_attachment
                            .map(|mark| mark.adjustment.placement_y)
                            .unwrap_or(0.0)
                            + adjustment.placement_y;
                        base_y + placement_y
                    } else {
                        cursor_y + adjustment.placement_y
                    };
                    let vertical_outline = is_vertical
                        && layers
                            .iter()
                            .all(|layer| matches!(layer, GlyphLayer::Path(_)))
                        && match self.current_colr() {
                            Some(colr) => static_colr_outline || !colr.has_glyph(glyph_id as u16),
                            None => true,
                        };
                    #[cfg(feature = "svg-fonts")]
                    let vertical_outline = vertical_outline
                        && !(can_use_svg && (resolved.prefer_color || !can_use_outline));
                    let layer_origin_result = if vertical_outline {
                        // Mark anchors use horizontal font coordinates. Attached
                        // marks must share the base's vertical-origin translation.
                        attach_glyph_index
                            .and_then(|index| layer_origins.get(index).copied())
                            .or(cached_build.vertical_origin_offset)
                    } else {
                        None
                    };
                    let layer_origin = layer_origin_result.unwrap_or((0.0, 0.0));
                    if vertical_outline {
                        translate_glyph_layers(&mut layers, layer_origin.0, layer_origin.1);
                    }
                    // Suppress visible fallback/control glyphs for standalone
                    // default-ignorable join/format controls after shaping while
                    // keeping zero-advance source ownership intact.
                    if matches!(
                        resolved.ch,
                        '\u{200C}' | '\u{200D}' | '\u{034F}' | '\u{2060}' | '\u{FEFF}'
                    ) && resolved.byte_end.saturating_sub(resolved.byte_start)
                        == resolved.ch.len_utf8()
                    {
                        layers.clear();
                        metrics.advance_x = 0.0;
                        metrics.advance_y = 0.0;
                    }
                    metrics.bounds = glyph_layers_bounds(&layers);
                    layer_origins.push(layer_origin);
                    let glyph = Glyph {
                        font: Some(font_metrics),
                        metrics,
                        layers,
                    };
                    #[cfg(feature = "layout")]
                    let authored_carets = if !uses_mark_attachment
                        && !zero_nominal_advance
                        && glyph
                            .layers
                            .iter()
                            .all(|layer| matches!(layer, GlyphLayer::Path(_)))
                        && (!is_vertical || layer_origin_result.is_some())
                    {
                        self.current_gdef().and_then(|gdef| {
                            let values = gdef.ligature_carets(glyph_id as u16)?;
                            if !Self::caret_point_work_is_bounded(values) {
                                return None;
                            }
                            let glyph_data = cached_glyph_data.get_or_insert_with(|| {
                                self.get_glyph_from_id_with_options(
                                    resolved.glyph_id,
                                    is_vertical,
                                    options,
                                )
                            });
                            let open_type_glyph = glyph_data.open_type_glyf.as_ref()?;
                            let variation_coords =
                                self.validated_caret_variation_coords(options, open_type_glyph)?;
                            let mut distances = Vec::with_capacity(values.len());
                            let mut previous_coordinate = None;
                            for value in values {
                                let coordinate = self.authored_caret_design_coordinate(
                                    gdef,
                                    value,
                                    glyph_id,
                                    open_type_glyph,
                                    is_vertical,
                                    variation_coords,
                                )?;
                                if previous_coordinate
                                    .is_some_and(|previous| coordinate <= previous)
                                {
                                    return None;
                                }
                                previous_coordinate = Some(coordinate);
                                let distance = if is_vertical {
                                    adjustment.placement_y + layer_origin.1 - coordinate * scale_y
                                } else if is_right_to_left {
                                    metrics.advance_x
                                        - adjustment.placement_x
                                        - coordinate * scale_x
                                } else {
                                    adjustment.placement_x + coordinate * scale_x
                                };
                                if !distance.is_finite() {
                                    return None;
                                }
                                distances.push(distance);
                            }
                            if is_vertical || is_right_to_left {
                                distances.reverse();
                            }
                            Some(distances)
                        })
                    } else {
                        None
                    };
                    #[cfg(not(feature = "layout"))]
                    let authored_carets = None;
                    ligature_carets.push(authored_carets);
                    glyphs.push(PositionedGlyph::new(glyph, origin_x, origin_y));
                    source_ranges.push(resolved.byte_start..resolved.byte_end);
                    unit_glyph_indices[index] = Some(glyphs.len() - 1);
                    if is_right_to_left && !is_vertical {
                        cursor_x -= metrics.advance_x;
                    } else {
                        cursor_x += metrics.advance_x;
                    }
                    cursor_y += metrics.advance_y;
                }
            }
        }

        let output = MappedGlyphOutput {
            run: GlyphRun::new(glyphs),
            ranges: source_ranges,
            ligature_carets,
        };
        if let (Some(cache), Some(key)) = (cache, shape_key) {
            cache.insert_shape(key, output.clone());
        }
        Ok(output)
    }

    fn monochrome_vertical_origin_offset(
        &self,
        glyph_id: usize,
        glyph: &OpenTypeGlyph,
        scale_x: f32,
        scale_y: f32,
    ) -> Option<(f32, f32)> {
        let (y_min, y_max) = match &glyph.glyph {
            FontData::Glyph(raw) => {
                // Read only the glyf header; empty glyphs have no bounding box.
                let y = |offset| {
                    raw.glyphs
                        .get(offset..offset + 2)
                        .map(|bytes| i16::from_be_bytes([bytes[0], bytes[1]]) as f32)
                        .unwrap_or(0.0)
                };
                (y(4), y(8))
            }
            FontData::ParsedGlyph(parsed) => (parsed.y_min as f32, parsed.y_max as f32),
            #[cfg(feature = "cff")]
            FontData::CFF(_) | FontData::CFF2(_) => {
                let commands = self
                    .current_cff()?
                    .to_path_commands_with_coords(glyph_id, 1.0, &glyph.variation_coords)
                    .ok()?;
                cff_y_bounds(&commands)
            }
            _ => return None,
        };
        let horizontal = self.get_horizontal_layout_with_coords(glyph_id, &glyph.variation_coords);
        // VORG applies to CFF/CFF2, never TrueType. Its values describe the
        // default instance; CFF2 origin variation requires an explicit VVAR map.
        let outline_format = self.current_outline_format();
        let vorg = if matches!(outline_format, GlyphFormat::CFF | GlyphFormat::CFF2) {
            if self.current_font == 0 {
                self.vorg.as_ref()
            } else {
                self.more_fonts[self.current_font - 1].vorg.as_ref()
            }
        } else {
            None
        };
        let origin_y = match (vorg, &glyph.layout) {
            (Some(vorg), _) => {
                let delta = if outline_format == GlyphFormat::CFF2 {
                    let vvar = if self.current_font == 0 {
                        self.vvar.as_ref()
                    } else {
                        self.more_fonts[self.current_font - 1].vvar.as_ref()
                    };
                    vvar.and_then(|vvar| {
                        vvar.vertical_origin_offset(glyph_id, &glyph.variation_coords)
                    })
                    .unwrap_or(0.0)
                } else {
                    0.0
                };
                // Do not also add TSB variation to the VORG-derived origin.
                vorg.origin(glyph_id as u16) as f32 + delta
            }
            (_, FontLayout::Vertical(layout)) => y_max + layout.tsb as f32,
            _ => {
                let height = horizontal.accender - horizontal.descender;
                let height = if height > 0 {
                    height as f32
                } else {
                    self.current_head().ok()?.units_per_em.max(1) as f32
                };
                // With no vertical metrics, center the outline in its cell.
                (height + y_min + y_max) * 0.5
            }
        };
        Some((
            -(horizontal.advance_width as f32) * 0.5 * scale_x,
            origin_y * scale_y,
        ))
    }

    /// At most sixteen full simple-glyph point decodes per output glyph.
    /// Ordinary authored ligatures have few internal stops. Oversized point
    /// lists remain drawable, but use the downstream approximate caret policy.
    #[cfg(feature = "layout")]
    fn caret_point_work_is_bounded(values: &[gdef::CaretValue]) -> bool {
        const MAX_POINT_CARETS: usize = 16;
        values
            .iter()
            .filter(|value| matches!(value, gdef::CaretValue::Format2(_)))
            .take(MAX_POINT_CARETS + 1)
            .count()
            <= MAX_POINT_CARETS
    }

    /// Validates fvar axis bounds and normalized coordinates before resolving
    /// variable GDEF ligature carets. Returns `Some(&[])` for static faces.
    #[cfg(feature = "layout")]
    fn validated_caret_variation_coords<'a>(
        &self,
        options: &crate::commands::FontOptions<'_>,
        glyph: &'a OpenTypeGlyph,
    ) -> Option<&'a [f32]> {
        let Some(fvar) = self.current_fvar() else {
            return Some(&[]);
        };
        if fvar.axes.is_empty() || glyph.variation_coords.len() != fvar.axes.len() {
            return None;
        }
        for axis in &fvar.axes {
            if !axis.min_value.is_finite()
                || !axis.default_value.is_finite()
                || !axis.max_value.is_finite()
                || axis.min_value > axis.default_value
                || axis.default_value > axis.max_value
            {
                return None;
            }
            if let Some(setting) = options
                .variations
                .iter()
                .find(|setting| u32::from_be_bytes(setting.tag) == axis.tag)
            {
                if !setting.value.is_finite() {
                    return None;
                }
            }
        }
        if glyph
            .variation_coords
            .iter()
            .any(|coord| !coord.is_finite() || !(-1.0..=1.0).contains(coord))
        {
            return None;
        }
        Some(&glyph.variation_coords)
    }

    #[cfg(feature = "layout")]
    fn authored_caret_design_coordinate(
        &self,
        gdef: &gdef::Gdef,
        value: &gdef::CaretValue,
        glyph_id: usize,
        glyph: &OpenTypeGlyph,
        is_vertical: bool,
        variation_coords: &[f32],
    ) -> Option<f32> {
        let gdef::CaretValue::Format2(point) = value else {
            return gdef.caret_coordinate(value, variation_coords).ok();
        };
        // A point index is not a design coordinate. Resolve only real points in
        // a static monochrome glyf within the simple/translated-composite subset;
        // never guess unsupported transforms or phantom points.
        if self.current_fvar().is_some()
            || self.current_gvar().is_some()
            || self.current_colr().is_some()
        {
            return None;
        }
        let hvar = if self.current_font == 0 {
            self.hvar.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].hvar.as_ref()
        };
        if hvar.is_some() {
            return None;
        }
        let hmtx = if self.current_font == 0 {
            self.hmtx.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].hmtx.as_ref()
        }?;
        let horizontal_metric = hmtx.h_metrics.get(glyph_id)?;
        if self.current_outline_format() != GlyphFormat::OpenTypeGlyph {
            return None;
        }
        let FontData::Glyph(raw) = &glyph.glyph else {
            return None;
        };
        let data = raw.glyphs.get(..raw.length as usize)?;
        // Match the existing path builder's i16 baseline arithmetic, but never
        // authorize a caret when either its casts or intermediate sum/subtract
        // would truncate/overflow. The decoder also checks all rendered points,
        // not just the selected one, including contour midpoint arithmetic.
        let baseline = match &glyph.layout {
            FontLayout::Horizontal(layout) => i16::try_from(layout.accender)
                .ok()?
                .checked_add(i16::try_from(layout.line_gap).ok()?)?,
            FontLayout::Vertical(layout) => i16::try_from(layout.accender)
                .ok()?
                .checked_sub(i16::try_from(layout.descender).ok()?)?,
            FontLayout::Unknown => 0,
        };
        let header = data.get(..10)?;
        let composite = i16::from_be_bytes([header[0], header[1]]) < 0;
        let (x, y) = if composite {
            // Composite drawing still uses raw assembled coordinates. Only a
            // zero root phantom-X offset is certified here; child bearings are
            // deliberately NOT applied to component points independently.
            let x_min = i16::from_be_bytes([header[2], header[3]]);
            if horizontal_metric.left_side_bearing != x_min {
                return None;
            }
            let glyf = self.current_glyf()?;
            crate::opentype::outline::caret_points::translated_composite_point_for_render(
                data,
                point.caret_value_point,
                i32::from(baseline),
                |id| {
                    let child = glyf.get_glyph(usize::from(id))?;
                    child.glyphs.get(..child.length as usize)
                },
            )
            .ok()?
        } else {
            crate::opentype::outline::caret_points::simple_glyph_point_for_render(
                data,
                point.caret_value_point,
                i32::from(baseline),
            )
            .ok()?
        };
        Some(if is_vertical {
            y as f32
        } else {
            x as f32
                + if composite {
                    0.0
                } else {
                    self.static_simple_metric_origin_x(glyph_id, raw)
                }
        })
    }

    /// Convert a static simple glyf outline from stored design coordinates to
    /// the hmtx metric origin. Raw outline APIs deliberately keep their original
    /// coordinate convention. Composite USE_MY_METRICS, COLR layer origins and
    /// variable phantom/HVAR origins require separate audits and are not shifted.
    fn static_simple_metric_origin_x(&self, glyph_id: usize, raw: &glyf::Glyph) -> f32 {
        if self.current_fvar().is_some() || self.current_gvar().is_some() {
            return 0.0;
        }
        let hvar = if self.current_font == 0 {
            self.hvar.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].hvar.as_ref()
        };
        if hvar.is_some() {
            return 0.0;
        }
        let Some(header) = raw.glyphs.get(..10) else {
            return 0.0;
        };
        let contours = i16::from_be_bytes([header[0], header[1]]);
        if contours <= 0 {
            return 0.0;
        }
        let x_min = i16::from_be_bytes([header[2], header[3]]);
        let hmtx = if self.current_font == 0 {
            self.hmtx.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].hmtx.as_ref()
        };
        let Some(hmtx) = hmtx else {
            return 0.0;
        };
        (hmtx.get_metrix(glyph_id).left_side_bearing as f32) - x_min as f32
    }

    fn build_outline_layers(
        &self,
        glyph_id: usize,
        open_type_glyph: &OpenTypeGlyph,
        scale_x: f32,
        scale_y: f32,
        rendered_colr: &mut bool,
    ) -> Result<Vec<GlyphLayer>, Error> {
        let color_layers =
            self.build_colr_layers(glyph_id, &open_type_glyph.layout, scale_x, scale_y);
        if !color_layers.is_empty() {
            *rendered_colr = true;
            return Ok(color_layers);
        }

        #[cfg(feature = "cff")]
        if let Some(cff) = self.current_cff() {
            let commands =
                cff.to_path_commands_with_coords(glyph_id, 1.0, &open_type_glyph.variation_coords)?;
            let commands = transform_cff_commands(&commands, scale_x, scale_y);
            return Ok(vec![GlyphLayer::Path(PathGlyphLayer::new(
                commands,
                GlyphPaint::CurrentColor,
            ))]);
        }

        if self.current_outline_format() == GlyphFormat::CFF2 {
            return Err(Error::new(
                ErrorKind::Unsupported,
                "CFF2 outlines are not supported yet",
            ));
        }

        match &open_type_glyph.glyph {
            FontData::Glyph(raw) => {
                let glyf = self
                    .current_glyf()
                    .ok_or_else(|| Error::other("glyf is none"))?;
                let commands = glyf.to_path_commands(glyph_id, &open_type_glyph.layout, 0.0, 0.0);
                let commands =
                    transform_glyf_commands(&commands, &open_type_glyph.layout, scale_x, scale_y);
                let mut layer = PathGlyphLayer::new(commands, GlyphPaint::CurrentColor);
                layer.offset_x = self.static_simple_metric_origin_x(glyph_id, raw) * scale_x;
                Ok(vec![GlyphLayer::Path(layer)])
            }
            FontData::ParsedGlyph(parsed) => {
                let commands =
                    glyf::Glyph::to_path_commands_parsed(parsed, &open_type_glyph.layout, 0.0, 0.0);
                let commands =
                    transform_glyf_commands(&commands, &open_type_glyph.layout, scale_x, scale_y);
                Ok(vec![GlyphLayer::Path(PathGlyphLayer::new(
                    commands,
                    GlyphPaint::CurrentColor,
                ))])
            }
            FontData::Bitmap(_, _) => Err(Error::new(
                ErrorKind::Unsupported,
                "bitmap glyphs are only supported through sbix raster layers",
            )),
            FontData::SVG(_) => Err(Error::new(
                ErrorKind::Unsupported,
                "SVG glyph layers are not supported yet",
            )),
            _ => Err(Error::new(
                ErrorKind::Unsupported,
                "glyph outlines are not available for this font",
            )),
        }
    }

    fn build_colr_layers(
        &self,
        glyph_id: usize,
        layout: &FontLayout,
        scale_x: f32,
        scale_y: f32,
    ) -> Vec<GlyphLayer> {
        let (Some(colr), Some(cpal), Some(glyf)) = (
            self.current_colr(),
            self.current_cpal(),
            self.current_glyf(),
        ) else {
            return Vec::new();
        };

        if let Some(v1_layers) =
            colr.resolve_v1_layers(glyph_id as u16, cpal, glyf, layout, scale_x, scale_y)
        {
            if !v1_layers.is_empty() {
                return v1_layers;
            }
        }

        let mut layers = Vec::new();
        for layer in colr.get_layer_record(glyph_id as u16) {
            if glyf.get_glyph(layer.glyph_id as usize).is_none() {
                continue;
            }
            let commands = glyf.to_path_commands(layer.glyph_id as usize, layout, 0.0, 0.0);
            let commands = transform_glyf_commands(&commands, layout, scale_x, scale_y);
            let paint = if layer.palette_index == 0xffff {
                GlyphPaint::CurrentColor
            } else {
                let Some(color) = cpal.get_palette_color(0, layer.palette_index) else {
                    continue;
                };
                let argb = ((color.alpha as u32) << 24)
                    | ((color.red as u32) << 16)
                    | ((color.green as u32) << 8)
                    | color.blue as u32;
                GlyphPaint::Solid(argb)
            };
            layers.push(GlyphLayer::Path(PathGlyphLayer::new(commands, paint)));
        }

        layers
    }

    fn legacy_colr_commands(
        &self,
        glyph_id: usize,
        layout: &FontLayout,
        origin_x: f64,
        origin_y: f64,
    ) -> Vec<PathCommand> {
        let (Some(colr), Some(glyf)) = (self.current_colr(), self.current_glyf()) else {
            return Vec::new();
        };

        let mut commands = Vec::new();
        for layer in colr.get_layer_record(glyph_id as u16) {
            if glyf.get_glyph(layer.glyph_id as usize).is_none() {
                continue;
            }
            commands.extend(glyf.to_path_commands(
                layer.glyph_id as usize,
                layout,
                origin_x,
                origin_y,
            ));
        }
        commands
    }

    pub(crate) fn text2commands(&self, text: &str) -> Result<Vec<GlyphCommands>, Error> {
        let mut result = Vec::new();
        let mut cursor_x = 0.0;
        let mut line_index = 0usize;
        let line_height = self
            .default_line_height_with_options(&crate::commands::FontOptions::from_parsed(self))?;
        let tab_advance = line_height;
        let shaped_units = self.shape_text_units(
            text,
            false,
            false,
            None,
            crate::commands::FontVariant::Normal,
        )?;

        let adjustments = self.position_adjustments(&shaped_units, None, false, 1.0, 1.0, &[]);

        for (index, unit) in shaped_units.iter().enumerate() {
            match *unit {
                ResolvedTextUnit::Boundary => {}
                ResolvedTextUnit::Newline => {
                    cursor_x = 0.0;
                    line_index += 1;
                }
                ResolvedTextUnit::Tab => {
                    cursor_x += tab_advance * 4.0;
                }
                ResolvedTextUnit::Glyph(resolved) => {
                    let glyph_data = self.get_glyph_from_id_with_options(
                        resolved.glyph_id,
                        false,
                        &crate::commands::FontOptions::from_parsed(self),
                    );
                    let open_type_glyph = glyph_data
                        .open_type_glyf
                        .as_ref()
                        .ok_or_else(|| Error::other("glyph is none"))?;
                    let adjustment = adjustments[index];
                    let origin_y =
                        -(line_index as f64 * line_height) + adjustment.placement_y as f64;
                    let advance_width = match &open_type_glyph.layout {
                        FontLayout::Horizontal(layout) => layout.advance_width as f64,
                        FontLayout::Vertical(layout) => layout.advance_height as f64,
                        FontLayout::Unknown => 0.0,
                    };
                    #[cfg(feature = "layout")]
                    let advance_width = if !adjustment.authored_pair
                        && self.zero_residual_kana_advance(&resolved, None, false)
                    {
                        0.0
                    } else {
                        advance_width
                    };
                    let advance_width = advance_width + adjustment.advance_x as f64;
                    let origin_x = cursor_x + adjustment.placement_x as f64;
                    let can_use_outline =
                        self.resolved_glyph_can_use_outline(open_type_glyph, glyph_data.glyph_id);

                    if let Some(sbix) = self.current_sbix() {
                        if let Some(bitmap) = sbix.get_raster_glyph(
                            glyph_data.glyph_id as u32,
                            line_height as f32,
                            "px",
                        ) {
                            if resolved.prefer_color || !can_use_outline {
                                let format = if bitmap.graphic_type == u32::from_be_bytes(*b"png ")
                                {
                                    BitmapGlyphFormat::Png
                                } else if bitmap.graphic_type == u32::from_be_bytes(*b"jpg ") {
                                    BitmapGlyphFormat::Jpeg
                                } else {
                                    return Err(Error::new(
                                        std::io::ErrorKind::Unsupported,
                                        "unsupported sbix image format",
                                    ));
                                };
                                let sniffed_dimensions =
                                    sniff_encoded_image_dimensions(&bitmap.glyph_data);
                                result.push(GlyphCommands {
                                    ch: resolved.ch,
                                    glyph_id: glyph_data.glyph_id,
                                    origin_x,
                                    origin_y,
                                    advance_width,
                                    commands: Vec::new(),
                                    bitmap: Some(BitmapGlyphCommands {
                                        offset_x: bitmap.offset_x as f64,
                                        offset_y: bitmap.offset_y as f64,
                                        width: bitmap
                                            .width
                                            .map(|width| width as f64)
                                            .or_else(|| {
                                                sniffed_dimensions.map(|(_, width, _)| width as f64)
                                            })
                                            .unwrap_or(line_height),
                                        height: bitmap
                                            .height
                                            .map(|height| height as f64)
                                            .or_else(|| {
                                                sniffed_dimensions
                                                    .map(|(_, _, height)| height as f64)
                                            })
                                            .unwrap_or(line_height),
                                        format,
                                        data: bitmap.glyph_data,
                                    }),
                                });
                                cursor_x += advance_width;
                                continue;
                            }
                        }
                    }

                    match &open_type_glyph.glyph {
                        FontData::Glyph(_) => {
                            let mut commands = self.legacy_colr_commands(
                                glyph_data.glyph_id,
                                &open_type_glyph.layout,
                                origin_x,
                                origin_y,
                            );
                            if commands.is_empty() {
                                let glyf = self
                                    .current_glyf()
                                    .ok_or_else(|| Error::other("glyf is none"))?;
                                commands = glyf.to_path_commands(
                                    glyph_data.glyph_id,
                                    &open_type_glyph.layout,
                                    origin_x,
                                    origin_y,
                                );
                            }
                            result.push(GlyphCommands {
                                ch: resolved.ch,
                                glyph_id: glyph_data.glyph_id,
                                origin_x,
                                origin_y,
                                advance_width,
                                commands,
                                bitmap: None,
                            });
                            cursor_x += advance_width;
                        }
                        FontData::ParsedGlyph(parsed) => {
                            let commands = glyf::Glyph::to_path_commands_parsed(
                                parsed,
                                &open_type_glyph.layout,
                                origin_x,
                                origin_y,
                            );
                            result.push(GlyphCommands {
                                ch: resolved.ch,
                                glyph_id: glyph_data.glyph_id,
                                origin_x,
                                origin_y,
                                advance_width,
                                commands,
                                bitmap: None,
                            });
                            cursor_x += advance_width;
                        }
                        FontData::CFF(_) | FontData::CFF2(_) => {
                            return Err(Error::new(
                                ErrorKind::Unsupported,
                                "legacy text2commands does not support CFF/CFF2 outlines",
                            ));
                        }
                        _ => {
                            return Err(Error::other(
                                "text2commands supports glyf outlines and sbix bitmap glyphs only",
                            ));
                        }
                    }
                }
            }
        }

        Ok(result)
    }

    #[cfg(test)]
    pub(crate) fn text2command(&self, text: &str) -> Result<Vec<GlyphCommands>, Error> {
        self.text2commands(text)
    }

    pub fn measure(&self, text: &str) -> Result<f64, Error> {
        self.measure_with_options(text, &crate::commands::FontOptions::from_parsed(self))
    }

    pub fn measure_with_options(
        &self,
        text: &str,
        options: &crate::commands::FontOptions<'_>,
    ) -> Result<f64, Error> {
        let run = self.text2glyph_run(text, options)?;
        let inline_advance: f32 = if options.text_direction.is_vertical() {
            run.glyphs
                .iter()
                .map(|glyph| glyph.glyph.metrics.advance_y)
                .sum()
        } else {
            run.glyphs
                .iter()
                .map(|glyph| glyph.glyph.metrics.advance_x)
                .sum()
        };
        Ok(inline_advance.abs() as f64)
    }

    pub(crate) fn text2svg(
        &self,
        text: &str,
        fontsize: f64,
        fontunit: &str,
    ) -> Result<String, Error> {
        let glyphs = self.text2commands(text)?;
        let line_height = self.default_line_height()?;
        let mut svg_elements = Vec::new();
        let mut min_x = 0.0;
        let mut min_y = 0.0;
        let mut max_x = 0.0;
        let mut max_y = 0.0;
        let mut has_point = false;

        for glyph in glyphs.iter() {
            let d = path_commands_to_svg_path(&glyph.commands);
            if !d.is_empty() {
                let (glyph_min_x, glyph_min_y, glyph_max_x, glyph_max_y) =
                    path_command_bounds(&glyph.commands);
                if !has_point {
                    min_x = glyph_min_x;
                    min_y = glyph_min_y;
                    max_x = glyph_max_x;
                    max_y = glyph_max_y;
                    has_point = true;
                } else {
                    min_x = min_x.min(glyph_min_x);
                    min_y = min_y.min(glyph_min_y);
                    max_x = max_x.max(glyph_max_x);
                    max_y = max_y.max(glyph_max_y);
                }
                svg_elements.push(format!("<path d=\"{}\" fill=\"currentColor\"/>", d));
            }

            if let Some(bitmap) = glyph.bitmap.as_ref() {
                let glyph_min_x = glyph.origin_x + bitmap.offset_x;
                let glyph_min_y = glyph.origin_y + bitmap.offset_y;
                let glyph_max_x = glyph_min_x + bitmap.width;
                let glyph_max_y = glyph_min_y + bitmap.height;
                if !has_point {
                    min_x = glyph_min_x;
                    min_y = glyph_min_y;
                    max_x = glyph_max_x;
                    max_y = glyph_max_y;
                    has_point = true;
                } else {
                    min_x = min_x.min(glyph_min_x);
                    min_y = min_y.min(glyph_min_y);
                    max_x = max_x.max(glyph_max_x);
                    max_y = max_y.max(glyph_max_y);
                }
                svg_elements.push(bitmap_glyph_to_svg_image(glyph, bitmap));
            }
        }

        if !has_point {
            let size = format!("0{}", fontunit);
            return Ok(format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 0 0\"></svg>",
                size, size
            ));
        }

        const SVG_EXPORT_PADDING: f64 = 4.0;
        min_x -= SVG_EXPORT_PADDING;
        min_y -= SVG_EXPORT_PADDING;
        let view_width = (max_x - min_x + SVG_EXPORT_PADDING).max(1.0);
        let view_height = (max_y - min_y + SVG_EXPORT_PADDING).max(1.0);
        let scale = fontsize / line_height.max(1.0);
        let width = (view_width * scale).ceil();
        let height = (view_height * scale).ceil();

        let mut svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}{}\" height=\"{}{}\" viewBox=\"{} {} {} {}\" overflow=\"visible\">",
            width, fontunit, height, fontunit, min_x, min_y, view_width, view_height
        );
        for element in svg_elements {
            svg += &element;
        }
        svg += "</svg>";
        Ok(svg)
    }

    pub fn get_name(&self, name_id: NameID, locale: &String) -> Result<String, Error> {
        let name_table = self
            .current_name_table()
            .ok_or_else(|| Error::other("name table is none"))?;
        let platform_id = PlatformID::Windows;
        name_table.get_name(name_id, locale, platform_id)
    }

    pub(crate) fn face_name_by_id(&self, name_id: u16) -> Option<String> {
        let locale = "en-US".to_string();
        let name_table = if self.current_font == 0 {
            self.name_table.as_ref()?
        } else {
            self.more_fonts[self.current_font - 1].name_table.as_ref()?
        };

        let names = name_table.get_name_list(&locale, PlatformID::Windows);
        names
            .get(&name_id)
            .cloned()
            .or_else(|| name_table.default_namelist.get(&name_id).cloned())
            .filter(|name| !name.trim().is_empty())
    }

    pub(crate) fn face_variation_axes(&self) -> Vec<fvar::VariationAxisRecord> {
        self.current_fvar()
            .map(|fvar| fvar.axes.clone())
            .unwrap_or_default()
    }

    pub(crate) fn face_family_name(&self) -> String {
        let locale = "en-US".to_string();
        self.get_name(NameID::TypographicFamilyName, &locale)
            .ok()
            .filter(|name| !name.trim().is_empty())
            .or_else(|| {
                self.get_name(NameID::FontFamilyName, &locale)
                    .ok()
                    .filter(|name| !name.trim().is_empty())
            })
            .unwrap_or_else(|| "Unknown Family".to_string())
    }

    pub(crate) fn face_full_name(&self) -> Option<String> {
        let locale = "en-US".to_string();
        self.get_name(NameID::FullFontName, &locale)
            .ok()
            .filter(|name| !name.trim().is_empty())
            .or_else(|| {
                self.get_name(NameID::PostScriptName, &locale)
                    .ok()
                    .filter(|name| !name.trim().is_empty())
            })
    }

    pub(crate) fn face_weight_class(&self) -> u16 {
        let os2 = if self.current_font == 0 {
            self.os2.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].os2.as_ref()
        };
        os2.map(|os2| os2.weight_class()).unwrap_or(400)
    }

    pub(crate) fn face_width_class(&self) -> u16 {
        let os2 = if self.current_font == 0 {
            self.os2.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].os2.as_ref()
        };
        os2.map(|os2| os2.width_class()).unwrap_or(5)
    }

    pub(crate) fn face_is_italic(&self) -> bool {
        let head_mac_style = if self.current_font == 0 {
            self.head.as_ref().map(|head| head.mac_style)
        } else {
            self.more_fonts[self.current_font - 1]
                .head
                .as_ref()
                .map(|head| head.mac_style)
        }
        .unwrap_or(0);
        if head_mac_style & 0x0002 == 0x0002 {
            return true;
        }

        let post_italic_angle = if self.current_font == 0 {
            self.post.as_ref().map(|post| post.italic_angle)
        } else {
            self.more_fonts[self.current_font - 1]
                .post
                .as_ref()
                .map(|post| post.italic_angle)
        }
        .unwrap_or(0);
        if post_italic_angle != 0 {
            return true;
        }

        let os2_selection = if self.current_font == 0 {
            self.os2.as_ref().map(|os2| os2.selection_flags())
        } else {
            self.more_fonts[self.current_font - 1]
                .os2
                .as_ref()
                .map(|os2| os2.selection_flags())
        }
        .unwrap_or(0);
        os2_selection & 0x0001 == 0x0001
    }

    #[cfg(debug_assertions)]
    pub fn get_name_raw(&self) -> String {
        let name = if self.current_font == 0 {
            self.name.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].name.as_ref()
        };
        Self::debug_optional_table_string(name, "name", |name| name.to_string())
    }

    #[cfg(debug_assertions)]
    pub fn get_maxp_raw(&self) -> String {
        let maxp = if self.current_font == 0 {
            self.maxp.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].maxp.as_ref()
        };
        Self::debug_optional_table_string(maxp, "maxp", |maxp| maxp.to_string())
    }

    #[cfg(debug_assertions)]
    pub fn get_header_raw(&self) -> String {
        let head = if self.current_font == 0 {
            self.head.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].head.as_ref()
        };
        Self::debug_optional_table_string(head, "head", |head| head.to_string())
    }

    #[cfg(debug_assertions)]
    pub fn get_os2_raw(&self) -> String {
        let os2 = if self.current_font == 0 {
            self.os2.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].os2.as_ref()
        };
        Self::debug_optional_table_string(os2, "os2", |os2| os2.to_string())
    }

    #[cfg(debug_assertions)]
    pub fn get_hhea_raw(&self) -> String {
        let hhea = if self.current_font == 0 {
            self.hhea.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].hhea.as_ref()
        };
        Self::debug_optional_table_string(hhea, "hhea", |hhea| hhea.to_string())
    }

    #[cfg(debug_assertions)]
    pub fn get_cmap_raw(&self) -> String {
        let cmap = if self.current_font == 0 {
            self.cmap.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].cmap.as_ref()
        };
        let Some(cmap) = cmap else {
            return "cmap is none".to_string();
        };
        let encodings = &cmap.cmap_encodings;
        let mut string = String::new();
        for encoding in encodings.iter() {
            string += &format!("Encording Record\n{}\n", encoding.encoding_record);
            string += &format!(
                "Subtable\n{}\n",
                encoding.cmap_subtable.get_part_of_string(10)
            );
        }
        string
    }

    #[cfg(debug_assertions)]
    pub fn get_sbix_raw(&self) -> String {
        let sbix = if self.current_font == 0 {
            if let Some(sbix) = &self.sbix {
                sbix
            } else {
                return "sbix is none".to_string();
            }
        } else {
            let sbix = self.more_fonts[self.current_font - 1].sbix.as_ref();
            if let Some(sbix) = sbix {
                sbix
            } else {
                return "sbix is none".to_string();
            }
        };
        sbix.to_string()
    }

    #[cfg(debug_assertions)]
    pub fn get_svg_raw(&self) -> String {
        let svg = if self.current_font == 0 {
            if let Some(svg) = &self.svg {
                svg
            } else {
                return "svg is none".to_string();
            }
        } else {
            let svg = self.more_fonts[self.current_font - 1].svg.as_ref();
            if let Some(svg) = svg {
                svg
            } else {
                return "svg is none".to_string();
            }
        };
        svg.to_string()
    }

    #[cfg(debug_assertions)]
    pub fn get_post_raw(&self) -> String {
        let post = if self.current_font == 0 {
            self.post.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].post.as_ref()
        };
        Self::debug_optional_table_string(post, "post", |post| post.to_string())
    }

    #[cfg(debug_assertions)]
    fn debug_optional_table_string<T, F>(table: Option<&T>, name: &str, to_string: F) -> String
    where
        F: FnOnce(&T) -> String,
    {
        if let Some(table) = table {
            to_string(table)
        } else {
            format!("{} is none", name)
        }
    }

    #[cfg(debug_assertions)]
    pub fn get_cpal_raw(&self) -> String {
        let cpal = if self.current_font == 0 {
            self.cpal.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].cpal.as_ref()
        };
        Self::debug_optional_table_string(cpal, "cpal", |cpal| cpal.to_string())
    }

    #[cfg(debug_assertions)]
    pub fn get_colr_raw(&self) -> String {
        let colr = if self.current_font == 0 {
            self.colr.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].colr.as_ref()
        };
        Self::debug_optional_table_string(colr, "colr", |colr| colr.to_string())
    }
    #[cfg(debug_assertions)]
    #[cfg(feature = "layout")]
    pub fn get_vhea_raw(&self) -> String {
        let vhea = if self.current_font == 0 {
            self.vhea.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].vhea.as_ref()
        };
        Self::debug_optional_table_string(vhea, "vhea", |vhea| vhea.to_string())
    }

    #[cfg(debug_assertions)]
    #[cfg(feature = "layout")]
    pub fn get_gdef_raw(&self) -> String {
        let gdef = if self.current_font == 0 {
            self.gdef.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].gdef.as_ref()
        };
        Self::debug_optional_table_string(gdef, "gdef", |gdef| gdef.to_string())
    }

    #[cfg(debug_assertions)]
    #[cfg(feature = "layout")]
    pub fn get_gsub_raw(&self) -> String {
        let gsub = if self.current_font == 0 {
            self.gsub.as_ref()
        } else {
            self.more_fonts[self.current_font - 1].gsub.as_ref()
        };
        Self::debug_optional_table_string(gsub, "gsub", |gsub| gsub.to_string())
    }

    pub fn get_html_vert(
        &self,
        string: &str,
        fontsize: f64,
        fontunit: &str,
    ) -> Result<String, Error> {
        let mut html = String::new();
        html += "<html>\n";
        html += "<head>\n";
        html += "<meta charset=\"UTF-8\">\n";
        html += "<title>fontreader</title>\n";
        html += "<style>body {writing-mode: vertical-rl; }</style>\n";
        html += "</head>\n";
        html += "<body>\n";
        let mut svgs = Vec::new();
        for unit in Self::parse_text_units(string) {
            self.push_svg_html_unit(&mut svgs, unit, fontsize, fontunit, true)?;
        }

        for svg in svgs {
            html += &svg;
        }
        html += "</body>\n";
        html += "</html>\n";
        Ok(html)
    }

    pub fn get_html(&self, string: &str, fontsize: f64, fontunit: &str) -> Result<String, Error> {
        let mut html = String::new();
        html += "<html>\n";
        html += "<head>\n";
        html += "<meta charset=\"UTF-8\">\n";
        html += "<title>fontreader</title>\n";
        html += "</head>\n";
        html += "<body>\n";
        let mut svgs = Vec::new();
        for unit in Self::parse_text_units(string) {
            self.push_svg_html_unit(&mut svgs, unit, fontsize, fontunit, false)?;
        }
        for svg in svgs {
            html += &svg;
        }
        html += "</body>\n";
        html += "</html>\n";
        Ok(html)
    }

    pub fn get_info(&self) -> Result<String, Error> {
        let mut string = String::new();
        let name = self
            .name
            .as_ref()
            .ok_or_else(|| Error::other("name table is none"))?;
        let font_famiry = name.get_family_name();
        let subfamily_name = name.get_subfamily_name();
        string += &format!("Font famiry: {} {}\n", font_famiry, subfamily_name);
        for more_font in self.more_fonts.iter() {
            let Some(name) = more_font.name.as_ref() else {
                continue;
            };
            let font_famiry = name.get_family_name();
            let subfamily_name = name.get_subfamily_name();
            string += &format!("Font famiry: {} {}\n", font_famiry, subfamily_name);
        }
        Ok(string)
    }

    pub fn get_font_count(&self) -> usize {
        self.more_fonts.len() + 1
    }

    pub fn get_font_number(&self) -> usize {
        self.current_font
    }

    pub fn set_font(&mut self, number: usize) -> Result<(), String> {
        if number <= self.more_fonts.len() {
            self.current_font = number;
            Ok(())
        } else {
            Err("font number is out of range".to_owned())
        }
    }

    pub(crate) fn clone_single_face(&self, number: usize) -> Result<Self, String> {
        let selected = if number == 0 {
            self
        } else {
            self.more_fonts
                .get(number - 1)
                .ok_or_else(|| "font number is out of range".to_owned())?
        };
        let mut cloned = selected.clone();
        cloned.more_fonts.clear();
        cloned.current_font = 0;
        Ok(cloned)
    }
}

fn validate_woff_buffer(
    data: &[u8],
    header: &crate::woff::container::WOFFHeader,
    limits: &DecodeLimits,
) -> Result<(), Error> {
    if header.num_tables > 4096 {
        return Err(Error::new(
            ErrorKind::InvalidData,
            "WOFF table count exceeds supported limit",
        ));
    }
    let declared_length = header.length as usize;
    if declared_length > data.len() || declared_length < 44 {
        return Err(Error::new(
            ErrorKind::UnexpectedEof,
            "WOFF declared length is outside the input buffer",
        ));
    }
    let directory_length = 44usize
        .checked_add(
            (header.num_tables as usize)
                .checked_mul(20)
                .ok_or_else(|| Error::new(ErrorKind::InvalidData, "WOFF directory overflow"))?,
        )
        .ok_or_else(|| Error::new(ErrorKind::InvalidData, "WOFF directory overflow"))?;
    if directory_length > declared_length {
        return Err(Error::new(
            ErrorKind::UnexpectedEof,
            "WOFF table directory exceeds declared length",
        ));
    }

    let mut ranges = Vec::with_capacity(header.num_tables as usize + 2);
    for index in 0..header.num_tables as usize {
        let record = 44 + index * 20;
        let offset = read_u32_be(data, record + 4)? as usize;
        let compressed_length = read_u32_be(data, record + 8)? as usize;
        let original_length = read_u32_be(data, record + 12)? as usize;
        if compressed_length > limits.max_table_bytes || original_length > limits.max_table_bytes {
            return Err(crate::limits::resource_limit(
                "WOFF table",
                compressed_length.max(original_length),
                limits.max_table_bytes,
            ));
        }
        let end = offset
            .checked_add(compressed_length)
            .ok_or_else(|| Error::new(ErrorKind::InvalidData, "WOFF table range overflow"))?;
        if offset < directory_length || end > declared_length {
            return Err(Error::new(
                ErrorKind::UnexpectedEof,
                "WOFF table range exceeds declared length",
            ));
        }
        ranges.push((offset, end));
    }

    ranges.sort_unstable_by_key(|&(start, end)| (start, end));
    for window in ranges.windows(2) {
        if let [(start, end), (other_start, other_end)] = window {
            if start < other_end && other_start < end {
                return Err(Error::new(
                    ErrorKind::InvalidData,
                    "WOFF table ranges overlap",
                ));
            }
        }
    }

    for (offset, length, name) in [
        (
            header.meta_offset as usize,
            header.meta_length as usize,
            "metadata",
        ),
        (
            header.priv_offset as usize,
            header.priv_length as usize,
            "private data",
        ),
    ] {
        if length == 0 {
            continue;
        }
        let limit = if name == "metadata" {
            limits.max_metadata_bytes
        } else {
            limits.max_table_bytes
        };
        if length > limit {
            return Err(crate::limits::resource_limit(
                &format!("WOFF {name}"),
                length,
                limit,
            ));
        }
        let end = offset
            .checked_add(length)
            .ok_or_else(|| Error::new(ErrorKind::InvalidData, "WOFF auxiliary range overflow"))?;
        if end > declared_length {
            return Err(Error::new(
                ErrorKind::UnexpectedEof,
                format!("WOFF {name} exceeds declared length"),
            ));
        }
        if ranges
            .iter()
            .any(|&(start, table_end)| start < end && offset < table_end)
        {
            return Err(Error::new(
                ErrorKind::InvalidData,
                format!("WOFF {name} overlaps a table"),
            ));
        }
    }
    Ok(())
}

fn validate_sfnt_table_records(
    data: &[u8],
    header: &OTFHeader,
    limits: &DecodeLimits,
) -> Result<(), Error> {
    let mut ranges = Vec::with_capacity(header.table_records.len());
    for record in header.table_records.iter() {
        let length = record.length as usize;
        if length > limits.max_table_bytes {
            return Err(crate::limits::resource_limit(
                "OpenType table",
                length,
                limits.max_table_bytes,
            ));
        }
        let start = record.offset as usize;
        let end = start
            .checked_add(length)
            .ok_or_else(|| Error::new(ErrorKind::InvalidData, "OpenType table range overflow"))?;
        if end > data.len() {
            return Err(Error::new(
                ErrorKind::UnexpectedEof,
                "OpenType table exceeds input buffer",
            ));
        }
        ranges.push((start, end));
    }

    for (index, &(start, end)) in ranges.iter().enumerate() {
        if ranges
            .iter()
            .skip(index + 1)
            .any(|&(other_start, other_end)| start < other_end && other_start < end)
        {
            return Err(Error::new(
                ErrorKind::InvalidData,
                "OpenType table ranges overlap",
            ));
        }
    }
    Ok(())
}

fn read_u32_be(data: &[u8], offset: usize) -> Result<u32, Error> {
    let bytes = data
        .get(
            offset
                ..offset
                    .checked_add(4)
                    .ok_or_else(|| Error::new(ErrorKind::InvalidData, "integer offset overflow"))?,
        )
        .ok_or_else(|| Error::new(ErrorKind::UnexpectedEof, "truncated integer"))?;
    Ok(u32::from_be_bytes(bytes.try_into().map_err(|_| {
        Error::new(ErrorKind::InvalidData, "invalid integer width")
    })?))
}

#[derive(Debug, Clone)]
pub struct HorizontalLayout {
    pub lsb: isize,
    pub advance_width: isize,
    pub accender: isize,
    pub descender: isize,
    pub line_gap: isize,
    #[allow(dead_code)]
    pub(crate) hhea: Hhea,
}

#[derive(Debug, Clone)]
pub struct VerticalLayout {
    pub tsb: isize,
    pub advance_height: isize,
    pub accender: isize,
    pub descender: isize,
    pub line_gap: isize,
    #[allow(dead_code)]
    pub(crate) vhea: Vhea,
}

fn font_load_from_file_with_limits(
    filename: &PathBuf,
    limits: &DecodeLimits,
) -> Result<Font, Error> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (filename, limits);
        return Err(Error::new(
            ErrorKind::Unsupported,
            "file font loading is not supported on wasm32",
        ));
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        let fontdata = std::fs::read(filename)?;
        Font::get_font_from_buffer_with_limits(&fontdata, limits)
    }
}

fn path_commands_to_svg_path(commands: &[PathCommand]) -> String {
    let mut d = String::new();
    for command in commands {
        match command {
            PathCommand::MoveTo { x, y } => d += &format!("M{} {} ", x, y),
            PathCommand::LineTo { x, y } => d += &format!("L{} {} ", x, y),
            PathCommand::QuadTo { cx, cy, x, y } => d += &format!("Q{} {} {} {} ", cx, cy, x, y),
            PathCommand::ClosePath => d += "Z ",
        }
    }
    d.trim_end().to_string()
}

fn path_command_bounds(commands: &[PathCommand]) -> (f64, f64, f64, f64) {
    let mut min_x = 0.0;
    let mut min_y = 0.0;
    let mut max_x = 0.0;
    let mut max_y = 0.0;
    let mut has_point = false;

    let mut add_point = |x: f64, y: f64| {
        if !has_point {
            min_x = x;
            min_y = y;
            max_x = x;
            max_y = y;
            has_point = true;
        } else {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    };

    for command in commands {
        match command {
            PathCommand::MoveTo { x, y } | PathCommand::LineTo { x, y } => add_point(*x, *y),
            PathCommand::QuadTo { cx, cy, x, y } => {
                add_point(*cx, *cy);
                add_point(*x, *y);
            }
            PathCommand::ClosePath => {}
        }
    }

    (min_x, min_y, max_x, max_y)
}

fn bitmap_glyph_to_svg_image(glyph: &GlyphCommands, bitmap: &BitmapGlyphCommands) -> String {
    let mime = match bitmap.format {
        BitmapGlyphFormat::Png => "image/png",
        BitmapGlyphFormat::Jpeg => "image/jpeg",
    };
    let encoded = general_purpose::STANDARD.encode(&bitmap.data);
    format!(
        "<image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" href=\"data:{};base64,{}\"/>",
        glyph.origin_x + bitmap.offset_x,
        glyph.origin_y + bitmap.offset_y,
        bitmap.width,
        bitmap.height,
        mime,
        encoded
    )
}

fn glyph_baseline_shift(layout: &FontLayout) -> f32 {
    match layout {
        FontLayout::Horizontal(layout) => (layout.accender + layout.line_gap) as f32,
        FontLayout::Vertical(layout) => (layout.accender - layout.descender) as f32,
        FontLayout::Unknown => 0.0,
    }
}

fn transform_glyf_commands(
    commands: &[PathCommand],
    layout: &FontLayout,
    scale_x: f32,
    scale_y: f32,
) -> Vec<DrawCommand> {
    let baseline_shift = glyph_baseline_shift(layout) as f64;
    commands
        .iter()
        .map(|command| match command {
            PathCommand::MoveTo { x, y } => {
                DrawCommand::MoveTo(*x as f32 * scale_x, (*y - baseline_shift) as f32 * scale_y)
            }
            PathCommand::LineTo { x, y } => {
                DrawCommand::Line(*x as f32 * scale_x, (*y - baseline_shift) as f32 * scale_y)
            }
            PathCommand::QuadTo { cx, cy, x, y } => DrawCommand::Bezier(
                (
                    *cx as f32 * scale_x,
                    (*cy - baseline_shift) as f32 * scale_y,
                ),
                (*x as f32 * scale_x, (*y - baseline_shift) as f32 * scale_y),
            ),
            PathCommand::ClosePath => DrawCommand::Close,
        })
        .collect()
}

fn transform_cff_commands(
    commands: &[DrawCommand],
    scale_x: f32,
    scale_y: f32,
) -> Vec<DrawCommand> {
    commands
        .iter()
        .map(|command| match command {
            DrawCommand::MoveTo(x, y) => DrawCommand::MoveTo(*x * scale_x, *y * scale_y),
            DrawCommand::Line(x, y) => DrawCommand::Line(*x * scale_x, *y * scale_y),
            DrawCommand::Bezier((cx, cy), (x, y)) => {
                DrawCommand::Bezier((*cx * scale_x, *cy * scale_y), (*x * scale_x, *y * scale_y))
            }
            DrawCommand::CubicBezier((xa, ya), (xb, yb), (xc, yc)) => DrawCommand::CubicBezier(
                (*xa * scale_x, *ya * scale_y),
                (*xb * scale_x, *yb * scale_y),
                (*xc * scale_x, *yc * scale_y),
            ),
            DrawCommand::Close => DrawCommand::Close,
        })
        .collect()
}

fn font_metrics_from_layout(layout: &FontLayout, scale_y: f32) -> DrawFontMetrics {
    match layout {
        FontLayout::Horizontal(layout) => DrawFontMetrics {
            ascent: layout.accender as f32 * scale_y,
            descent: (-layout.descender) as f32 * scale_y,
            line_gap: layout.line_gap as f32 * scale_y,
            flow: GlyphFlow::Horizontal,
        },
        FontLayout::Vertical(layout) => DrawFontMetrics {
            ascent: layout.accender as f32 * scale_y,
            descent: (-layout.descender) as f32 * scale_y,
            line_gap: layout.line_gap as f32 * scale_y,
            flow: GlyphFlow::Vertical,
        },
        FontLayout::Unknown => DrawFontMetrics {
            ascent: 0.0,
            descent: 0.0,
            line_gap: 0.0,
            flow: GlyphFlow::Horizontal,
        },
    }
}

fn glyph_metrics_from_layout(layout: &FontLayout, scale_x: f32, scale_y: f32) -> DrawGlyphMetrics {
    match layout {
        FontLayout::Horizontal(layout) => DrawGlyphMetrics {
            advance_x: layout.advance_width as f32 * scale_x,
            advance_y: 0.0,
            bearing_x: layout.lsb as f32 * scale_x,
            bearing_y: layout.accender as f32 * scale_y,
            bounds: None,
        },
        FontLayout::Vertical(layout) => DrawGlyphMetrics {
            advance_x: 0.0,
            advance_y: layout.advance_height as f32 * scale_y,
            bearing_x: 0.0,
            bearing_y: layout.accender as f32 * scale_y,
            bounds: None,
        },
        FontLayout::Unknown => DrawGlyphMetrics::default(),
    }
}

fn translate_glyph_layers(layers: &mut [GlyphLayer], x: f32, y: f32) {
    for layer in layers {
        let (offset_x, offset_y) = match layer {
            GlyphLayer::Path(path) => (&mut path.offset_x, &mut path.offset_y),
            GlyphLayer::Raster(raster) => (&mut raster.offset_x, &mut raster.offset_y),
            #[cfg(feature = "svg-fonts")]
            GlyphLayer::Svg(svg) => (&mut svg.offset_x, &mut svg.offset_y),
        };
        *offset_x += x;
        *offset_y += y;
    }
}

fn glyph_layers_bounds(layers: &[GlyphLayer]) -> Option<GlyphBounds> {
    let mut bounds = None;

    for layer in layers {
        match layer {
            GlyphLayer::Path(path) => {
                for command in path.commands.iter() {
                    match command {
                        DrawCommand::MoveTo(x, y) | DrawCommand::Line(x, y) => {
                            extend_bounds(&mut bounds, *x + path.offset_x, *y + path.offset_y);
                        }
                        DrawCommand::Bezier((cx, cy), (x, y)) => {
                            extend_bounds(&mut bounds, *cx + path.offset_x, *cy + path.offset_y);
                            extend_bounds(&mut bounds, *x + path.offset_x, *y + path.offset_y);
                        }
                        DrawCommand::CubicBezier((xa, ya), (xb, yb), (xc, yc)) => {
                            extend_bounds(&mut bounds, *xa + path.offset_x, *ya + path.offset_y);
                            extend_bounds(&mut bounds, *xb + path.offset_x, *yb + path.offset_y);
                            extend_bounds(&mut bounds, *xc + path.offset_x, *yc + path.offset_y);
                        }
                        DrawCommand::Close => {}
                    }
                }
            }
            GlyphLayer::Raster(raster) => {
                if let (Some(width), Some(height)) = (raster.width, raster.height) {
                    extend_bounds(&mut bounds, raster.offset_x, raster.offset_y);
                    extend_bounds(
                        &mut bounds,
                        raster.offset_x + width as f32,
                        raster.offset_y + height as f32,
                    );
                }
            }
            #[cfg(feature = "svg-fonts")]
            GlyphLayer::Svg(svg) => {
                extend_bounds(
                    &mut bounds,
                    svg.offset_x + svg.view_box_min_x,
                    svg.offset_y + svg.view_box_min_y,
                );
                extend_bounds(
                    &mut bounds,
                    svg.offset_x + svg.view_box_min_x + svg.view_box_width,
                    svg.offset_y + svg.view_box_min_y + svg.view_box_height,
                );
            }
        }
    }

    bounds
}

fn extend_bounds(bounds: &mut Option<GlyphBounds>, x: f32, y: f32) {
    if let Some(bounds) = bounds.as_mut() {
        bounds.min_x = bounds.min_x.min(x);
        bounds.min_y = bounds.min_y.min(y);
        bounds.max_x = bounds.max_x.max(x);
        bounds.max_y = bounds.max_y.max(y);
    } else {
        *bounds = Some(GlyphBounds {
            min_x: x,
            min_y: y,
            max_x: x,
            max_y: y,
        });
    }
}

#[cfg(debug_assertions)]
#[allow(dead_code)]
fn font_debug(_font: &Font) {
    // create or open file
    let filename = "test/font.txt";
    let file = match File::create(filename) {
        Ok(it) => it,
        Err(_) => match File::open("test/font.txt") {
            Ok(it) => it,
            Err(_) => return,
        },
    };
    let mut writer = BufWriter::new(file);

    let Some(cmap) = _font.cmap.as_ref() else {
        return;
    };
    let Some(head) = _font.head.as_ref() else {
        return;
    };
    let Some(hhea) = _font.hhea.as_ref() else {
        return;
    };
    let Some(maxp) = _font.maxp.as_ref() else {
        return;
    };
    let Some(hmtx) = _font.hmtx.as_ref() else {
        return;
    };
    let Some(loca) = _font.loca.as_ref() else {
        let _ = writeln!(&mut writer, "loca is none. it is not glyf font.");
        return;
    };
    let Some(glyf) = _font.glyf.as_ref() else {
        return;
    };

    let encoding_records = &cmap.get_encoding_engine();
    let _ = writeln!(&mut writer, "{}", cmap.cmap);
    for (i, encoding) in encoding_records.iter().enumerate() {
        let _ = writeln!(&mut writer, "{} {}", i, encoding);
    }
    let _ = writeln!(&mut writer, "{}", head);
    let _ = writeln!(&mut writer, "{}", hhea);
    let _ = writeln!(&mut writer, "{}", maxp);
    let _ = writeln!(&mut writer, "{}", hmtx);
    if let Some(os2) = _font.os2.as_ref() {
        let _ = writeln!(&mut writer, "{}", os2);
    }
    if let Some(post) = _font.post.as_ref() {
        let _ = writeln!(&mut writer, "{}", post);
    }
    if let Some(name) = _font.name.as_ref() {
        let _ = writeln!(&mut writer, "{}", name);
    }
    let _ = writeln!(&mut writer, "{}", loca);
    if let Some(cpal) = _font.cpal.as_ref() {
        let _ = writeln!(&mut writer, "{}", cpal);
    }
    if let Some(colr) = _font.colr.as_ref() {
        let _ = writeln!(&mut writer, "{}", colr);
    }

    let _ = writeln!(&mut writer, "long cmap -> griph");
    let cmap_encodings = cmap.clone();
    for i in 0x0020..0x0ff {
        let pos = cmap_encodings.get_glyph_position(i);
        let Some(glyph) = glyf.get_glyph(pos as usize) else {
            continue;
        };
        let layout = _font.get_layout(pos as usize, false);
        let svg = glyph.to_svg(32.0, "pt", &layout, 0.0, 0.0);
        let Some(ch) = char::from_u32(i) else {
            continue;
        };
        let _ = writeln!(&mut writer, "{}:{:04} ", ch, pos);
        let _ = writeln!(&mut writer, "{}", glyph);
        let _ = writeln!(&mut writer, "{}:{:?}", i, layout);
        let _ = writeln!(&mut writer, "{}", svg);
    }
    let _ = writeln!(&mut writer);
    for i in 0x4e00..0x4eff {
        if (i as u32).is_multiple_of(16) {
            let _ = writeln!(&mut writer);
        }
        let pos = cmap_encodings.get_glyph_position(i as u32);
        let Some(glyph) = glyf.get_glyph(pos as usize) else {
            continue;
        };
        let layout = _font.get_layout(pos as usize, false);
        let svg = glyph.to_svg(100.0, "px", &layout, 0.0, 0.0);
        let Some(ch) = char::from_u32(i as u32) else {
            continue;
        };
        let _ = write!(&mut writer, "{}:{:04} ", ch, pos);
        let _ = writeln!(&mut writer, "{}", svg);
    }
    let _ = writeln!(&mut writer);
    let i = 0x2a6b2;
    let pos = cmap_encodings.get_glyph_position(i as u32);
    if let Some(ch) = char::from_u32(i as u32) {
        let _ = writeln!(&mut writer, "{}:{:04} ", ch, pos);
    }
}

fn apply_i16_delta(base: i16, delta: f32) -> i16 {
    let value = base as f32 + delta.round();
    value.clamp(i16::MIN as f32, i16::MAX as f32) as i16
}

fn apply_u16_delta(base: u16, delta: f32) -> u16 {
    let value = base as f32 + delta.round();
    value.clamp(0.0, u16::MAX as f32) as u16
}

fn tag4(tag: &str) -> u32 {
    let mut bytes = [0u8; 4];
    bytes.copy_from_slice(tag.as_bytes());
    u32::from_be_bytes(bytes)
}

fn font_load<R: BinaryReader>(file: &mut R, limits: &DecodeLimits) -> Result<Font, Error> {
    match fontheader::get_font_type(file)? {
        fontheader::FontHeaders::OTF(header) => {
            let font = from_opentype(file, &header, limits);
            #[cfg(debug_assertions)]
            {
                // font_debug(font.as_ref().unwrap());
            }
            font
        }
        fontheader::FontHeaders::TTC(header) => {
            let font_collection = &header.font_collection;
            let Some(table) = font_collection.first() else {
                return Err(Error::new(
                    ErrorKind::InvalidData,
                    "TTC collection does not contain a face",
                ));
            };
            let mut font = from_opentype(file, table, limits);
            #[cfg(debug_assertions)]
            {
                // font_debug(font.as_ref().unwrap());
            }

            let mut fonts = Vec::new();
            for table in font_collection.iter().skip(1) {
                if let Ok(font) = from_opentype(file, table, limits) {
                    fonts.push(font);
                }
            }
            if let Ok(font) = font.as_mut() {
                font.more_fonts = fonts;
                #[cfg(debug_assertions)]
                {
                    //    font_debug(font.as_ref().unwrap());
                }
            }
            font
        }
        fontheader::FontHeaders::WOFF(header) => {
            let mut font = Font::empty();
            font.font_type = fontheader::FontHeaders::WOFF(header.clone());
            let woff = crate::woff::Woff::from_with_limits(file, header, limits)?;
            let mut provider = WoffTableProvider::new(woff.tables);
            load_font_tables(&mut font, &mut provider, limits, true)?;
            #[cfg(debug_assertions)]
            {
                // font_debug(&font);
            }
            Ok(font)
        }
        fontheader::FontHeaders::WOFF2(_) => Err(Error::new(
            ErrorKind::Unsupported,
            "WOFF2 container is not supported",
        )),
        fontheader::FontHeaders::Unknown => Err(Error::other("Unknown font type".to_string())),
    }
}

fn validate_variation_axis_counts(font: &Font) -> Result<(), Error> {
    if let (Some(fvar), Some(avar)) = (font.fvar.as_ref(), font.avar.as_ref()) {
        if fvar.axes.len() != avar.axis_count() {
            return Err(Error::new(
                ErrorKind::InvalidData,
                "fvar and avar axis counts do not match",
            ));
        }
    }
    Ok(())
}

// Isolate table offsets from other tables and trailing container bytes.
// Check both the limit and physical range before read_bytes_as_vec allocates,
// even when called independently of the public SFNT directory validation.
fn bounded_table_reader<R: BinaryReader>(
    file: &mut R,
    offset: u32,
    length: u32,
    limits: &DecodeLimits,
) -> Result<BytesReader, Error> {
    if length as usize > limits.max_table_bytes {
        return Err(crate::limits::resource_limit(
            "OpenType table",
            length as usize,
            limits.max_table_bytes,
        ));
    }
    let end = u64::from(offset)
        .checked_add(u64::from(length))
        .ok_or_else(|| Error::new(ErrorKind::InvalidData, "OpenType table range overflow"))?;
    if end > file.seek(SeekFrom::End(0))? {
        return Err(Error::new(
            ErrorKind::UnexpectedEof,
            "OpenType table exceeds input buffer",
        ));
    }
    file.seek(SeekFrom::Start(u64::from(offset)))?;
    Ok(BytesReader::from(file.read_bytes_as_vec(length as usize)?))
}

trait TableProvider {
    fn next_table(
        &mut self,
        limits: &DecodeLimits,
    ) -> Result<Option<([u8; 4], BytesReader, u32)>, Error>;
}

struct SfntTableProvider<'a, R: BinaryReader> {
    file: &'a mut R,
    records: std::slice::Iter<'a, crate::fontheader::TableRecord>,
    total_bytes_loaded: usize,
}

impl<'a, R: BinaryReader> SfntTableProvider<'a, R> {
    fn new(file: &'a mut R, records: &'a [crate::fontheader::TableRecord]) -> Self {
        Self {
            file,
            records: records.iter(),
            total_bytes_loaded: 0,
        }
    }
}

impl<R: BinaryReader> TableProvider for SfntTableProvider<'_, R> {
    fn next_table(
        &mut self,
        limits: &DecodeLimits,
    ) -> Result<Option<([u8; 4], BytesReader, u32)>, Error> {
        let Some(record) = self.records.next() else {
            return Ok(None);
        };
        let table_len = record.length as usize;
        if table_len > limits.max_table_bytes {
            return Err(crate::limits::resource_limit(
                "OpenType table",
                table_len,
                limits.max_table_bytes,
            ));
        }
        let next_total = self
            .total_bytes_loaded
            .checked_add(table_len)
            .ok_or_else(|| {
                Error::new(
                    ErrorKind::InvalidData,
                    "OpenType tables total size overflow",
                )
            })?;
        if next_total > limits.max_total_decompressed_bytes {
            return Err(crate::limits::resource_limit(
                "OpenType tables total",
                next_total,
                limits.max_total_decompressed_bytes,
            ));
        }
        self.total_bytes_loaded = next_total;
        let reader = bounded_table_reader(self.file, record.offset, record.length, limits)?;
        Ok(Some((
            record.table_tag.to_be_bytes(),
            reader,
            record.length,
        )))
    }
}

struct WoffTableProvider {
    tables: std::vec::IntoIter<crate::woff::container::WOFFTable>,
    total_bytes_loaded: usize,
}

impl WoffTableProvider {
    fn new(tables: Vec<crate::woff::container::WOFFTable>) -> Self {
        Self {
            tables: tables.into_iter(),
            total_bytes_loaded: 0,
        }
    }
}

impl TableProvider for WoffTableProvider {
    fn next_table(
        &mut self,
        limits: &DecodeLimits,
    ) -> Result<Option<([u8; 4], BytesReader, u32)>, Error> {
        let Some(table) = self.tables.next() else {
            return Ok(None);
        };
        let table_len = table.data.len();
        if table_len > limits.max_table_bytes {
            return Err(crate::limits::resource_limit(
                "OpenType table",
                table_len,
                limits.max_table_bytes,
            ));
        }
        let next_total = self
            .total_bytes_loaded
            .checked_add(table_len)
            .ok_or_else(|| {
                Error::new(
                    ErrorKind::InvalidData,
                    "OpenType tables total size overflow",
                )
            })?;
        if next_total > limits.max_total_decompressed_bytes {
            return Err(crate::limits::resource_limit(
                "OpenType tables total",
                next_total,
                limits.max_total_decompressed_bytes,
            ));
        }
        self.total_bytes_loaded = next_total;
        let len_u32 = u32::try_from(table_len)
            .map_err(|_| Error::new(ErrorKind::InvalidData, "OpenType table exceeds 4 GiB"))?;
        let tag = table.tag.to_be_bytes();
        Ok(Some((tag, BytesReader::from(table.data), len_u32)))
    }
}

fn load_font_tables<P: TableProvider>(
    font: &mut Font,
    provider: &mut P,
    limits: &DecodeLimits,
    load_vertical_metrics: bool,
) -> Result<(), Error> {
    let mut hmtx_table: Option<(BytesReader, u32)> = None;
    let mut loca_table: Option<(BytesReader, u32)> = None;
    let mut glyf_table: Option<(BytesReader, u32)> = None;
    let mut sbix_table: Option<(BytesReader, u32)> = None;
    let mut vmtx_table: Option<(BytesReader, u32)> = None;

    while let Some((tag, mut reader, table_len)) = provider.next_table(limits)? {
        match &tag {
            b"cmap" => {
                let cmap_encodings = CmapEncodings::new(&mut reader, 0, table_len)?;
                font.cmap = Some(cmap_encodings);
            }
            b"head" => {
                let head = head::Head::new(&mut reader, 0, table_len)?;
                font.head = Some(head);
            }
            b"OS/2" => {
                let os2 = os2::OS2::new(&mut reader, 0, table_len)?;
                font.os2 = Some(os2);
            }
            b"fvar" => {
                let fvar = fvar::Fvar::new(&mut reader, 0, table_len)?;
                font.fvar = Some(fvar);
            }
            b"gvar" => {
                let gvar = gvar::Gvar::new(&mut reader, 0, table_len)?;
                font.gvar = Some(gvar);
            }
            b"avar" => {
                let avar = avar::Avar::new(&mut reader, 0, table_len)?;
                font.avar = Some(avar);
            }
            b"hhea" => {
                let hhea = hhea::Hhea::new(&mut reader, 0, table_len)?;
                font.hhea = Some(hhea);
            }
            b"maxp" => {
                let maxp = maxp::Maxp::new(&mut reader, 0, table_len)?;
                font.maxp = Some(maxp);
            }
            b"hmtx" => {
                hmtx_table = Some((reader, table_len));
            }
            b"name" => {
                let name = name::Name::new(&mut reader, 0, table_len)?;
                let name_table = name::NameTable::new(&name);
                font.name = Some(name);
                font.name_table = Some(name_table);
            }
            b"post" => {
                let post = post::Post::new(&mut reader, 0, table_len)?;
                font.post = Some(post);
            }
            b"loca" => {
                loca_table = Some((reader, table_len));
            }
            b"glyf" => {
                glyf_table = Some((reader, table_len));
            }
            b"COLR" => {
                let colr = colr::Colr::new(&mut reader, 0, table_len)?;
                font.colr = Some(colr);
            }
            b"HVAR" => {
                let hvar = hvar::Hvar::new(&mut reader, 0, table_len)?;
                font.hvar = Some(hvar);
            }
            b"MVAR" => {
                let mvar = mvar::Mvar::new(&mut reader, 0, table_len)?;
                font.mvar = Some(mvar);
            }
            b"CPAL" => {
                let cpal = cpal::Cpal::new(&mut reader, 0, table_len)?;
                font.cpal = Some(cpal);
            }
            b"sbix" => {
                sbix_table = Some((reader, table_len));
            }
            b"SVG " => {
                let svg = svg::Svg::new_with_limits(&mut reader, 0, table_len, limits)?;
                font.svg = Some(svg);
            }
            #[cfg(feature = "cff")]
            b"CFF " => {
                let cff = cff::Cff::new(&mut reader, 0, table_len)
                    .map_err(|err| Error::new(std::io::ErrorKind::InvalidData, err.to_string()))?;
                font.cff = Some(cff);
                font.outline_format = GlyphFormat::CFF;
            }
            #[cfg(feature = "cff")]
            b"CFF2" => {
                let cff = cff::Cff::new(&mut reader, 0, table_len)
                    .map_err(|err| Error::new(std::io::ErrorKind::InvalidData, err.to_string()))?;
                font.cff = Some(cff);
                font.outline_format = GlyphFormat::CFF2;
            }
            #[cfg(feature = "layout")]
            b"GPOS" => {
                let gpos = gpos::Gpos::new(&mut reader, 0, table_len)?;
                font.gpos = Some(gpos);
            }
            #[cfg(feature = "layout")]
            b"GSUB" => {
                let gsub = gsub::Gsub::new(&mut reader, 0, table_len)?;
                font.gsub = Some(gsub);
            }
            #[cfg(feature = "layout")]
            b"GDEF" => {
                let gdef = gdef::Gdef::new(&mut reader, 0, table_len as usize)?;
                font.gdef = Some(gdef);
            }
            b"vhea" if load_vertical_metrics => {
                let vhea = vhea::Vhea::new(&mut reader, 0, table_len)?;
                font.vhea = Some(vhea);
            }
            b"vmtx" if load_vertical_metrics => {
                vmtx_table = Some((reader, table_len));
            }
            b"VORG" => {
                font.vorg = vorg::Vorg::new(&mut reader, 0, table_len).ok();
            }
            b"VVAR" => {
                let vvar = vvar::Vvar::new(&mut reader, 0, table_len)?;
                font.vvar = Some(vvar);
            }
            _ => {}
        }
    }

    let num_glyphs = font
        .maxp
        .as_ref()
        .ok_or_else(|| Error::other("No maxp table"))?
        .num_glyphs;
    let number_of_hmetrics = font
        .hhea
        .as_ref()
        .ok_or_else(|| Error::other("No hhea table"))?
        .number_of_hmetrics;
    let (mut hmtx_reader, hmtx_len) = hmtx_table.ok_or_else(|| Error::other("No hmtx table"))?;
    let hmtx = hmtx::Hmtx::new(
        &mut hmtx_reader,
        0,
        hmtx_len,
        number_of_hmetrics,
        num_glyphs,
    )?;
    font.hmtx = Some(hmtx);

    if let Some((mut vmtx_reader, vmtx_len)) = vmtx_table {
        let number_of_vmetrics = font
            .vhea
            .as_ref()
            .ok_or_else(|| Error::other("No vhea table"))?
            .number_of_vmetrics;
        let vmtx = vmtx::Vmtx::new(
            &mut vmtx_reader,
            0,
            vmtx_len,
            number_of_vmetrics,
            num_glyphs,
        )?;
        font.vmtx = Some(vmtx);
    }

    if let Some((mut loca_reader, loca_len)) = loca_table {
        let index_to_loc_format = font
            .head
            .as_ref()
            .ok_or_else(|| Error::other("No head table"))?
            .index_to_loc_format as usize;
        let loca = loca::Loca::new_by_size(&mut loca_reader, 0, loca_len, index_to_loc_format)?;
        font.loca = Some(loca);
        let (mut glyf_reader, glyf_len) =
            glyf_table.ok_or_else(|| Error::other("No glyf table"))?;
        let loca = font
            .loca
            .as_ref()
            .ok_or_else(|| Error::other("No loca table"))?;
        let glyf = glyf::Glyf::new(&mut glyf_reader, 0, glyf_len, loca)?;
        font.glyf = Some(glyf);
        font.outline_format = GlyphFormat::OpenTypeGlyph;
    }

    if let Some((mut sbix_reader, sbix_len)) = sbix_table {
        let sbix = sbix::Sbix::new(&mut sbix_reader, 0, sbix_len, num_glyphs as u32)?;
        font.sbix = Some(sbix);
    }

    validate_variation_axis_counts(font)?;
    Ok(())
}

fn from_opentype<R: BinaryReader>(
    file: &mut R,
    header: &OTFHeader,
    limits: &DecodeLimits,
) -> Result<Font, Error> {
    let mut font = Font::empty();
    font.font_type = fontheader::FontHeaders::OTF(header.clone());

    let mut provider = SfntTableProvider::new(file, &header.table_records);
    load_font_tables(&mut font, &mut provider, limits, cfg!(feature = "layout"))?;

    if font.cmap.is_none() {
        return Err(Error::other("No cmap table".to_string()));
    }
    if font.head.is_none() {
        return Err(Error::other("No head table".to_string()));
    }
    if font.hhea.is_none() {
        return Err(Error::other("No hhea table".to_string()));
    }
    if font.hmtx.is_none() {
        return Err(Error::other("No hmtx table".to_string()));
    }
    if font.maxp.is_none() {
        return Err(Error::other("No maxp table".to_string()));
    }
    if font.name.is_none() {
        return Err(Error::other("No name table".to_string()));
    }

    Ok(font)
}

/// Exact CFF outline Y extrema in font coordinates. CFF commands are Y-down.
/// Keep this separate from the public conservative ink bounds.
#[cfg(feature = "cff")]
fn cff_y_bounds(commands: &[DrawCommand]) -> (f32, f32) {
    let mut bounds: Option<(f64, f64)> = None;
    let mut include = |y: f64| {
        bounds = Some(match bounds {
            Some((lo, hi)) => (lo.min(y), hi.max(y)),
            None => (y, y),
        });
    };
    let mut current = 0.0_f64;
    let mut start = 0.0_f64;
    for command in commands {
        match command {
            DrawCommand::MoveTo(_, y) => {
                current = -(*y as f64);
                start = current;
                include(current);
            }
            DrawCommand::Line(_, y) => {
                current = -(*y as f64);
                include(current);
            }
            DrawCommand::CubicBezier((_, a), (_, b), (_, end)) => {
                let (p0, p1, p2, p3) = (current, -(*a as f64), -(*b as f64), -(*end as f64));
                // Derivative / 3 = a*t*t + b*t + c.
                let a = -p0 + 3.0 * p1 - 3.0 * p2 + p3;
                let b = 2.0 * (p0 - 2.0 * p1 + p2);
                let c = p1 - p0;
                let mut roots = [f64::NAN; 2];
                if a == 0.0 {
                    if b != 0.0 {
                        roots[0] = -c / b;
                    }
                } else {
                    let discriminant = b * b - 4.0 * a * c;
                    if discriminant >= 0.0 {
                        let root = discriminant.sqrt();
                        roots = [(-b + root) / (2.0 * a), (-b - root) / (2.0 * a)];
                    }
                }
                for t in roots {
                    if t > 0.0 && t < 1.0 {
                        let u = 1.0 - t;
                        include(
                            u * u * u * p0
                                + 3.0 * u * u * t * p1
                                + 3.0 * u * t * t * p2
                                + t * t * t * p3,
                        );
                    }
                }
                include(p3);
                current = p3;
            }
            DrawCommand::Close => {
                current = start;
            }
            // Static CFF emits only cubic curves.
            DrawCommand::Bezier(_, _) => {}
        }
    }
    bounds
        .map(|(lo, hi)| (lo as f32, hi as f32))
        .unwrap_or((0.0, 0.0))
}

#[cfg(all(test, feature = "layout"))]
mod pair_coordinate_tests {
    use super::*;

    #[test]
    fn pair_records_and_helper_preserve_font_placement_coordinates() {
        let mut font =
            Font::get_font_from_buffer(include_bytes!("../tests/fixtures/pair-coordinates.ttc"))
                .unwrap();
        for face in 0..2 {
            font.set_font(face).unwrap();
            for vertical in [false, true] {
                for (text, first, second) in [
                    ("AB", (20, 100, -40, 120), (-30, -200, 60, -80)),
                    ("BA", (-20, -100, 40, -120), (30, 200, -60, 80)),
                    ("AA", (10, 0, 20, 0), (-10, 0, -20, 0)),
                ] {
                    let units = font
                        .shape_text_units(
                            text,
                            vertical,
                            false,
                            None,
                            crate::commands::FontVariant::Normal,
                        )
                        .unwrap();
                    let left = Font::glyph_unit_at(&units, 0).unwrap().glyph_id as u16;
                    let right = Font::glyph_unit_at(&units, 1).unwrap().glyph_id as u16;
                    let pair = font
                        .current_gpos()
                        .unwrap()
                        .lookup_pair_adjustment(left, right, vertical, None)
                        .unwrap();
                    for (index, (raw, expected)) in [(pair.first, first), (pair.second, second)]
                        .into_iter()
                        .enumerate()
                    {
                        assert_eq!(
                            (
                                raw.x_placement,
                                raw.y_placement,
                                raw.x_advance,
                                raw.y_advance
                            ),
                            expected
                        );
                        let scaled =
                            font.position_adjustments(&units, None, vertical, 0.5, 0.25, &[])
                                [index];
                        assert_eq!(scaled.placement_x, expected.0 as f32 * 0.5);
                        assert_eq!(scaled.placement_y, expected.1 as f32 * 0.25);
                        assert_eq!(scaled.advance_x, expected.2 as f32 * 0.5);
                        assert_eq!(scaled.advance_y, expected.3 as f32 * 0.25);
                    }
                }
            }
            // The legacy command path has its own origin/outline transforms.
            // Do not change its contract while fixing high-level run positions.
            let raw = font.text2commands("AB").unwrap();
            assert_eq!(
                (raw[0].origin_x, raw[0].origin_y, raw[0].advance_width),
                (20.0, 100.0, 560.0)
            );
            assert_eq!(
                (raw[1].origin_x, raw[1].origin_y, raw[1].advance_width),
                (530.0, -200.0, 1060.0)
            );
        }
    }
}

#[cfg(all(test, feature = "cff"))]
mod cff_origin_bounds_tests {
    use super::*;
    #[test]
    fn cubic_extrema_cover_two_roots_monotonic_lines_and_empty_paths() {
        let two_roots = [
            DrawCommand::MoveTo(0.0, 0.0),
            DrawCommand::CubicBezier((0.0, -100.0), (0.0, 100.0), (0.0, 0.0)),
        ];
        let (lo, hi) = cff_y_bounds(&two_roots);
        assert!((lo + 28.867514).abs() < 0.0001);
        assert!((hi - 28.867514).abs() < 0.0001);
        assert_eq!(cff_y_bounds(&[]), (0.0, 0.0));
        // Negative derivative discriminant: monotonic despite a nonzero quadratic term.
        assert_eq!(
            cff_y_bounds(&[
                DrawCommand::MoveTo(0.0, 0.0),
                DrawCommand::CubicBezier((0.0, -100.0), (0.0, -200.0), (0.0, -400.0))
            ]),
            (0.0, 400.0)
        );
        assert_eq!(
            cff_y_bounds(&[
                DrawCommand::MoveTo(0.0, -50.0),
                DrawCommand::CubicBezier((0.0, -50.0), (0.0, -50.0), (0.0, -50.0)),
                DrawCommand::Close,
                DrawCommand::MoveTo(0.0, 20.0),
                DrawCommand::Line(0.0, 10.0),
                DrawCommand::Close
            ]),
            (-20.0, 50.0)
        );

        assert_eq!(
            cff_y_bounds(&[
                DrawCommand::MoveTo(0.0, 50.0),
                DrawCommand::Line(0.0, -100.0),
                DrawCommand::Close
            ]),
            (-50.0, 100.0)
        );
        assert_eq!(
            cff_y_bounds(&[
                DrawCommand::MoveTo(0.0, 0.0),
                DrawCommand::CubicBezier((0.0, -100.0), (0.0, -200.0), (0.0, -300.0))
            ]),
            (0.0, 300.0)
        );
    }
}

#[cfg(test)]
mod text_control_tests {
    use super::{Font, ParsedTextUnit};

    fn unit_texts(text: &str) -> Vec<String> {
        Font::parse_text_units(text)
            .into_iter()
            .map(|unit| match unit {
                ParsedTextUnit::Glyph { text, .. } => text,
                ParsedTextUnit::Newline => "\n".to_owned(),
                ParsedTextUnit::Tab => "\t".to_owned(),
            })
            .collect()
    }

    #[test]
    fn extended_graphemes_keep_hangul_spacing_marks_prepend_and_indic_together() {
        for text in [
            "\u{1100}\u{1161}\u{11a8}", // Hangul L V T
            "\u{ac00}\u{11a8}",         // Hangul LV T
            "\u{0915}\u{093e}",         // SpacingMark
            "\u{0600}A",                // Prepend
            "\u{0915}\u{094d}\u{0924}", // Indic conjunct (GB9c)
            "A\u{0897}",                // Extend absent from the handwritten ranges
            "\u{1f469}\u{1f3fd}\u{200d}\u{1f4bb}",
        ] {
            assert_eq!(unit_texts(text), [text], "{text:?}");
        }
    }

    #[test]
    fn extended_graphemes_do_not_join_arbitrary_letters_or_controls_after_zwj() {
        for (text, expected) in [
            ("A\u{200d}B", vec!["A\u{200d}", "B"]),
            (
                "A\u{0301}\u{200d}B\u{0301}",
                vec!["A\u{0301}\u{200d}", "B\u{0301}"],
            ),
            (
                "\u{1f1ef}\u{0301}\u{1f1f5}",
                vec!["\u{1f1ef}\u{0301}", "\u{1f1f5}"],
            ),
            (
                "\u{1f1ef}\u{1f1f5}\u{1f1fa}",
                vec!["\u{1f1ef}\u{1f1f5}", "\u{1f1fa}"],
            ),
        ] {
            assert_eq!(unit_texts(text), expected, "{text:?}");
        }
        for ch in [
            '\u{0000}', '\u{000b}', '\u{000c}', '\u{0085}', '\u{2028}', '\u{2029}',
        ] {
            let text = format!("A\u{200d}{ch}\u{0301}B");
            assert_eq!(
                unit_texts(&text),
                [
                    "A\u{200d}".to_owned(),
                    ch.to_string(),
                    "\u{0301}".to_owned(),
                    "B".to_owned()
                ]
            );
            assert!(Font::parse_text_units(&text)
                .iter()
                .all(|unit| matches!(unit, ParsedTextUnit::Glyph { .. })));
        }
    }

    #[test]
    fn adapter_keeps_orphan_marks_but_ignores_leading_variation_selectors() {
        for (text, expected) in [
            ("", vec![]),
            ("\u{fe0f}\u{e0100}", vec![]),
            ("\u{fe0f}\u{e0100}\u{0301}A", vec!["\u{0301}", "A"]),
            ("\u{fe0f}\u{093e}A", vec!["\u{093e}", "A"]),
            ("\u{0301}\u{fe0f}A", vec!["\u{0301}\u{fe0f}", "A"]),
            (
                "A\u{fe00}\u{fe01}\u{0301}",
                vec!["A\u{fe00}\u{fe01}\u{0301}"],
            ),
            (
                "\r\n\u{fe0f}\u{0301}\t\rA",
                vec!["\n", "\u{0301}", "\t", "A"],
            ),
            ("AB\u{6f22}\u{3001}", vec!["A", "B", "\u{6f22}", "\u{3001}"]),
        ] {
            assert_eq!(unit_texts(text), expected, "{text:?}");
        }
        let units = Font::parse_text_units("\u{fe0f}\u{0301}\u{e0100}");
        assert!(matches!(
            &units[0],
            ParsedTextUnit::Glyph {
                ch: '\u{0301}',
                variation_selector: '\u{e0100}',
                ..
            }
        ));
    }

    #[test]
    fn html_adapter_keeps_every_scalar_in_new_two_character_graphemes() {
        let file = crate::FontFile::from_buffer(include_bytes!(
            "../tests/fixtures/unicode-grapheme-fallback.ttc"
        ))
        .unwrap();
        let face = file.face(1).unwrap();
        let font = face.font();
        for text in ["\u{0600}\u{0627}", "\u{0915}\u{093e}", "A\u{0301}"] {
            let expected = font.text2svg(text, 100.0, "px").unwrap();
            assert_eq!(expected.matches("<path ").count(), 2, "{text:?}");
            assert!(font
                .get_html(text, 100.0, "px")
                .unwrap()
                .contains(&expected));
            // Retain the raw HTML adapter's existing multi-scalar SVG path.
            assert!(font
                .get_html_vert(text, 100.0, "px")
                .unwrap()
                .contains(&expected));
        }
    }

    #[test]
    fn zwj_preserves_lf_tab_and_ignored_cr_boundaries() {
        for (control, emitted) in [("\n", "\n"), ("\t", "\t"), ("\r", ""), ("\r\n", "\n")] {
            let text = format!("A\u{200d}{control}B");
            let mut expected = vec!["A\u{200d}".to_owned()];
            if !emitted.is_empty() {
                expected.push(emitted.to_owned());
            }
            expected.push("B".to_owned());
            assert_eq!(unit_texts(&text), expected, "{text:?}");
        }
    }

    #[test]
    fn zwj_controls_are_handled_once_with_leading_trailing_and_repeated_joiners() {
        for prefix in ["", "A", "A\u{0301}\u{fe0f}"] {
            for count in 1..=6 {
                let joined = format!("{prefix}{}", "\u{200d}".repeat(count));
                for control in ["\n", "\t", "\r", "\r\n"] {
                    let text = format!("{joined}{control}B\u{200d}{control}");
                    let units = Font::parse_text_units(&text);
                    let glyph_text: String = units
                        .iter()
                        .filter_map(|unit| match unit {
                            ParsedTextUnit::Glyph { text, .. } => Some(text.as_str()),
                            _ => None,
                        })
                        .collect();
                    assert_eq!(glyph_text, format!("{joined}B\u{200d}"), "{text:?}");
                    let newlines = units
                        .iter()
                        .filter(|u| matches!(u, ParsedTextUnit::Newline))
                        .count();
                    let tabs = units
                        .iter()
                        .filter(|u| matches!(u, ParsedTextUnit::Tab))
                        .count();
                    assert_eq!(
                        newlines,
                        if control.contains('\n') { 2 } else { 0 },
                        "{text:?}"
                    );
                    assert_eq!(tabs, if control == "\t" { 2 } else { 0 }, "{text:?}");
                }
                assert_eq!(unit_texts(&joined).concat(), joined);
            }
        }
        assert_eq!(
            unit_texts("A\u{200d}\n\nB\u{200d}\t\tA\u{200d}\r\nB"),
            [
                "A\u{200d}",
                "\n",
                "\n",
                "B\u{200d}",
                "\t",
                "\t",
                "A\u{200d}",
                "\n",
                "B"
            ]
        );
    }

    #[test]
    fn emoji_zwj_marks_and_variation_scalar_handling_are_unchanged() {
        for text in [
            "\u{1f469}\u{1f3fd}\u{200d}\u{1f4bb}",
            "\u{1f469}\u{200d}\u{2764}\u{fe0f}\u{200d}\u{1f469}",
            "\u{1f1ef}\u{1f1f5}",
            "1\u{fe0f}\u{20e3}",
            "\u{1f3f4}\u{e0067}\u{e0062}\u{e007f}",
        ] {
            assert_eq!(unit_texts(text), [text], "{text:?}");
        }
        let units = Font::parse_text_units("A\u{fe00}\u{200d}B\u{e0100}");
        assert!(matches!(
            &units[0],
            ParsedTextUnit::Glyph {
                ch: 'A',
                variation_selector: '\u{fe00}',
                ..
            }
        ));
        assert_eq!(
            Font::cluster_glyph_scalars("A\u{fe00}\u{200d}B\u{e0100}"),
            [('A', '\u{fe00}'), ('\u{200d}', '\0'), ('B', '\u{e0100}')]
        );
        // This fix does not broaden the existing CR/LF/TAB control policy.
        for ch in ['\u{000b}', '\u{000c}', '\u{0085}', '\u{2028}', '\u{2029}'] {
            let text = format!("A\u{200d}{ch}");
            assert_eq!(unit_texts(&text), ["A\u{200d}".to_owned(), ch.to_string()]);
        }
    }
}

#[cfg(test)]
mod table_reader_bounds_tests {
    use super::*;

    #[test]
    fn validates_physical_range_and_limit_before_allocating() {
        let mut source = BytesReader::from(vec![0, 1, 2, 3]);
        let limits = DecodeLimits::default();
        assert_eq!(
            bounded_table_reader(&mut source, 0, u32::MAX, &limits)
                .err()
                .unwrap()
                .kind(),
            ErrorKind::InvalidData
        );
        let unlimited_table = DecodeLimits {
            max_table_bytes: usize::MAX,
            ..limits
        };
        for (offset, length) in [(0, u32::MAX), (u32::MAX, 2), (3, 2)] {
            assert_eq!(
                bounded_table_reader(&mut source, offset, length, &unlimited_table)
                    .err()
                    .unwrap()
                    .kind(),
                ErrorKind::UnexpectedEof
            );
        }
        let mut bounded = bounded_table_reader(&mut source, 2, 2, &limits).unwrap();
        assert_eq!(bounded.read_u16_be().unwrap(), 0x0203);
        assert!(bounded.read_u8().is_err());
        assert!(bounded_table_reader(&mut source, 4, 0, &limits).is_ok());
    }
}

#[cfg(test)]
mod unanchored_legacy_tests {
    use crate::FontFile;
    const FONT: &[u8] = include_bytes!("../tests/fixtures/unanchored-mark.ttc");
    #[test]
    fn legacy_commands_do_not_inherit_new_gdef_origin_policy() {
        let file = FontFile::from_buffer(FONT).unwrap();
        for mode in 0..6 {
            for advance in 0..2 {
                let baseline = file.face(mode * 6 + advance * 3).unwrap();
                let expected = baseline.font().text2commands("A\u{301}B").unwrap();
                for evidence in 1..3 {
                    let face = file.face(mode * 6 + advance * 3 + evidence).unwrap();
                    let actual = face.font().text2commands("A\u{301}B").unwrap();
                    assert_eq!(format!("{:?}", actual), format!("{:?}", expected));
                }
            }
        }
    }
}

#[cfg(test)]
mod mapped_tests;

#[cfg(all(test, feature = "layout"))]
mod authored_caret_plumbing_tests {
    use crate::{FontFile, FontOptions, FontStretch, TextDirection};
    const FONT: &[u8] = include_bytes!("../tests/fixtures/gdef-carets.ttc");
    fn close(actual: f32, expected: f32) {
        assert!((actual - expected).abs() < 0.001, "{actual} != {expected}");
    }
    #[test]
    fn authored_coordinates_follow_scaled_pen_and_direction() {
        let file = FontFile::from_buffer(FONT).unwrap();
        let face = file.face(0).unwrap();
        for (direction, expected) in [
            (TextDirection::LeftToRight, [220.0, 730.0]),
            (TextDirection::RightToLeft, [680.0, 370.0]),
            (TextDirection::TopToBottom, [530.0, 20.0]),
        ] {
            let options = FontOptions::new(&face)
                .with_font_size(1000.0)
                .with_text_direction(direction);
            let out = face
                .font()
                .text2glyph_run_with_carets("fifl", &options)
                .unwrap();
            assert_eq!(out.ranges, vec![0..2, 2..4]);
            assert_eq!(out.ligature_carets.len(), 2);
            for (actual, expected) in out.ligature_carets.iter().zip(expected) {
                close(actual.as_ref().unwrap()[0], expected);
            }
            let legacy = face.font().text2glyph_run("fifl", &options).unwrap();
            assert_eq!(format!("{:?}", out.run), format!("{legacy:?}"));
        }
        let options = FontOptions::new(&face)
            .with_font_size(20.0)
            .with_font_stretch(FontStretch(2.0));
        let out = face
            .font()
            .text2glyph_run_with_carets("fi", &options)
            .unwrap();
        close(out.ligature_carets[0].as_ref().unwrap()[0], 8.8);
    }
    #[test]
    fn gpos_placement_is_included_once_in_pen_relative_caret_distances() {
        let file = FontFile::from_buffer(FONT).unwrap();
        assert_eq!(file.face_count(), 10);
        let face = file.face(6).unwrap();
        for (direction, expected, origins) in [
            (
                TextDirection::LeftToRight,
                [270.0, 700.0],
                [(50.0, -70.0), (870.0, 20.0)],
            ),
            (
                TextDirection::RightToLeft,
                [630.0, 400.0],
                [(-850.0, -70.0), (-2030.0, 20.0)],
            ),
            (
                TextDirection::TopToBottom,
                [460.0, 40.0],
                [(50.0, -70.0), (-30.0, 1020.0)],
            ),
        ] {
            let options = FontOptions::new(&face)
                .with_font_size(1000.0)
                .with_text_direction(direction);
            let out = face
                .font()
                .text2glyph_run_with_carets("fifl", &options)
                .unwrap();
            assert_eq!(out.ranges, vec![0..2, 2..4]);
            for ((glyph, caret), (expected, origin)) in out
                .run
                .glyphs
                .iter()
                .zip(&out.ligature_carets)
                .zip(expected.into_iter().zip(origins))
            {
                close(caret.as_ref().unwrap()[0], expected);
                close(glyph.x, origin.0);
                close(glyph.y, origin.1);
            }
            let mapped = face
                .engine()
                .with_options(options.clone())
                .shape_mapped("fifl")
                .unwrap();
            assert_eq!(mapped.glyph_ligature_carets(), out.ligature_carets);
            let legacy = face.font().text2glyph_run("fifl", &options).unwrap();
            assert_eq!(format!("{:?}", out.run), format!("{legacy:?}"));
        }
    }

    #[test]
    fn malformed_multi_caret_order_is_not_normalized_into_authorship() {
        let file = FontFile::from_buffer(FONT).unwrap();
        for index in [7, 8, 9] {
            let face = file.face(index).unwrap();
            for (direction, expected) in [
                (TextDirection::LeftToRight, vec![200.0, 500.0]),
                (TextDirection::RightToLeft, vec![700.0, 1000.0]),
                (TextDirection::TopToBottom, vec![250.0, 550.0]),
            ] {
                let options = FontOptions::new(&face)
                    .with_font_size(1000.0)
                    .with_text_direction(direction);
                let out = face
                    .font()
                    .text2glyph_run_with_carets("ffi", &options)
                    .unwrap();
                assert_eq!(out.run.glyphs.len(), 1, "face {index}");
                assert_eq!(
                    out.ligature_carets[0],
                    if index == 7 { Some(expected) } else { None },
                    "face {index} {direction:?}"
                );
            }
        }
    }

    #[test]
    fn signed_format_three_is_preserved_for_downstream_validation() {
        let file = FontFile::from_buffer(FONT).unwrap();
        let face = file.face(2).unwrap();
        let options = FontOptions::new(&face).with_font_size(1000.0);
        let out = face
            .font()
            .text2glyph_run_with_carets("fifl", &options)
            .unwrap();
        assert_eq!(
            out.ligature_carets,
            vec![Some(vec![-90.0]), Some(vec![-160.0])]
        );
    }
    #[test]
    fn format_two_real_points_use_metric_origin_and_direction() {
        let file = FontFile::from_buffer(FONT).unwrap();
        let face = file.face(1).unwrap();
        for (direction, expected) in [
            (TextDirection::LeftToRight, [280.0, 830.0]),
            (TextDirection::RightToLeft, [620.0, 270.0]),
            (TextDirection::TopToBottom, [750.0, 250.0]),
        ] {
            let options = FontOptions::new(&face)
                .with_font_size(1000.0)
                .with_text_direction(direction);
            let out = face
                .font()
                .text2glyph_run_with_carets("fifl", &options)
                .unwrap();
            for (actual, expected) in out.ligature_carets.iter().zip(expected) {
                close(actual.as_ref().unwrap()[0], expected);
            }
        }
    }

    #[test]
    fn format_two_errors_and_excluded_outlines_fall_back_without_coordinates() {
        use super::{gdef, FontData};
        let file = FontFile::from_buffer(FONT).unwrap();
        let face = file.face(1).unwrap();
        let font = face.font();
        let options = FontOptions::new(&face);
        let glyph = font
            .get_glyph_from_id_with_options(6, false, &options)
            .open_type_glyf
            .unwrap();
        let gdef = font.current_gdef().unwrap();
        let point = |index| {
            gdef::CaretValue::Format2(gdef::CaretValueFormat2 {
                caret_value_point: index,
            })
        };
        for index in [4, u16::MAX] {
            // Four real points; phantom points excluded.
            assert!(font
                .authored_caret_design_coordinate(gdef, &point(index), 6, &glyph, false, &[])
                .is_none());
        }
        // Metadata extraction must not bless points whose existing renderer
        // baseline arithmetic would overflow, even if the chosen point is small.
        let mut unsafe_baseline = glyph.clone();
        if let super::FontLayout::Horizontal(layout) = &mut unsafe_baseline.layout {
            layout.accender = i16::MAX as isize;
            layout.line_gap = 1;
        }
        assert!(font
            .authored_caret_design_coordinate(gdef, &point(1), 6, &unsafe_baseline, false, &[])
            .is_none());
        let mut truncated_baseline = glyph.clone();
        if let super::FontLayout::Horizontal(layout) = &mut truncated_baseline.layout {
            layout.accender = i16::MAX as isize + 1;
        }
        assert!(font
            .authored_caret_design_coordinate(gdef, &point(1), 6, &truncated_baseline, false, &[])
            .is_none());
        let mut truncated = glyph.clone();
        if let FontData::Glyph(raw) = &mut truncated.glyph {
            raw.glyphs.truncate(10);
        }
        assert!(font
            .authored_caret_design_coordinate(gdef, &point(1), 6, &truncated, false, &[])
            .is_none());
        let mut composite = glyph.clone();
        if let FontData::Glyph(raw) = &mut composite.glyph {
            raw.glyphs[0] = 0xff;
            raw.glyphs[1] = 0xff;
        }
        assert!(font
            .authored_caret_design_coordinate(gdef, &point(1), 6, &composite, false, &[])
            .is_none());
        let variable = file.face(4).unwrap();
        let var_gdef = variable.font().current_gdef().unwrap();
        assert!(variable
            .font()
            .authored_caret_design_coordinate(var_gdef, &point(1), 6, &glyph, false, &[0.0])
            .is_none());
        let color =
            FontFile::from_buffer(include_bytes!("../tests/fixtures/colr-vertical-origin.ttc"))
                .unwrap()
                .face(0)
                .unwrap();
        assert!(color
            .font()
            .authored_caret_design_coordinate(gdef, &point(1), 6, &glyph, false, &[])
            .is_none());
    }

    #[test]
    fn format_two_work_limit_rejects_the_entire_candidate_list() {
        use super::{gdef, Font};
        let point = gdef::CaretValue::Format2(gdef::CaretValueFormat2 {
            caret_value_point: 1,
        });
        assert!(Font::caret_point_work_is_bounded(&vec![point.clone(); 16]));
        assert!(!Font::caret_point_work_is_bounded(&vec![point.clone(); 17]));
        assert!(Font::caret_point_work_is_bounded(&vec![
            gdef::CaretValue::Format1(gdef::CaretValueFormat1 { coordinate: 1 }); 32
        ]));
        let file = FontFile::from_buffer(FONT).unwrap();
        let base = file.face(0).unwrap();
        let mut font = base.font().clone();
        let values = &mut font
            .gdef
            .as_mut()
            .unwrap()
            .lig_caret_list
            .as_mut()
            .unwrap()
            .lig_glyph[0]
            .caret_value;
        // A valid prefix must not survive an oversized point tail.
        *values = vec![gdef::CaretValue::Format1(gdef::CaretValueFormat1 {
            coordinate: 220,
        })];
        values.extend(vec![point; 17]);
        let options = FontOptions::new(&base).with_font_size(1000.0);
        let output = font.text2glyph_run_with_carets("fi", &options).unwrap();
        assert_eq!(output.ligature_carets, vec![None]);
        assert_eq!(output.run.glyphs.len(), 1);
    }

    #[test]
    fn bounded_translated_composites_keep_component_order_and_raw_child_origins() {
        let file = FontFile::from_buffer(include_bytes!(
            "../tests/fixtures/gdef-composite-carets.ttc"
        ))
        .unwrap();
        for index in 0..8 {
            let face = file.face(index).unwrap();
            for (direction, expected) in [
                (TextDirection::LeftToRight, [470.0, 490.0]),
                (TextDirection::RightToLeft, [430.0, 410.0]),
                (TextDirection::TopToBottom, [725.0, 725.0]),
            ] {
                let options = FontOptions::new(&face)
                    .with_font_size(1000.0)
                    .with_text_direction(direction);
                let out = face
                    .font()
                    .text2glyph_run_with_carets("fi", &options)
                    .unwrap();
                assert_eq!(out.run.glyphs.len(), 1);
                if index < 2 {
                    close(out.ligature_carets[0].as_ref().unwrap()[0], expected[index]);
                } else {
                    assert_eq!(out.ligature_carets, vec![None], "face {index}");
                }
            }
        }
    }

    #[test]
    fn unresolved_devices_and_malformed_variable_faces_do_not_claim_authorship() {
        let file = FontFile::from_buffer(FONT).unwrap();
        for index in [3, 5] {
            let face = file.face(index).unwrap();
            let options = FontOptions::new(&face).with_font_size(20.0);
            let out = face
                .font()
                .text2glyph_run_with_carets("fifl", &options)
                .unwrap();
            assert_eq!(out.ligature_carets, vec![None, None], "face {index}");
        }
    }

    #[test]
    fn variable_variation_index_carets_apply_axis_deltas_and_reject_nonfinite_settings() {
        let file = FontFile::from_buffer(FONT).unwrap();
        let face = file.face(4).unwrap(); // wght 400..900, +25 at 650 (0.25), +100 at 900 (1.0)
        for (wght, expected_fi, expected_fl) in [
            (400.0, 220.0, 730.0),
            (650.0, 245.0, 755.0),
            (900.0, 320.0, 830.0),
        ] {
            let options = FontOptions::new(&face)
                .with_font_size(1000.0)
                .with_variation("wght", wght);
            let out = face
                .font()
                .text2glyph_run_with_carets("fifl", &options)
                .unwrap();
            close(out.ligature_carets[0].as_ref().unwrap()[0], expected_fi);
            close(out.ligature_carets[1].as_ref().unwrap()[0], expected_fl);
        }
        // Non-finite variation setting fails closed to None rather than claiming authorship.
        let bad = FontOptions::new(&face)
            .with_font_size(1000.0)
            .with_variation("wght", f32::NAN);
        let out = face
            .font()
            .text2glyph_run_with_carets("fifl", &bad)
            .unwrap();
        assert_eq!(out.ligature_carets, vec![None, None]);
    }
}

#[cfg(test)]
mod static_simple_drawing_origin_tests {
    use super::*;
    #[cfg(feature = "layout")]
    use crate::FontOptions;
    use crate::{FontFace, FontFile};
    const FONT: &[u8] = include_bytes!("../tests/fixtures/gdef-carets.ttc");
    fn close(a: f32, b: f32) {
        assert!((a - b).abs() < 0.001, "{a} != {b}");
    }
    #[test]
    fn static_simple_draws_from_hmtx_origin_without_changing_raw_outline() {
        let file = FontFile::from_buffer(FONT).unwrap();
        let base = file.face(0).unwrap();
        let glyph_id = 5; // B: raw xMin=20, xMax=400.
        let raw = base.font().current_glyf().unwrap().to_path_commands(
            glyph_id,
            &FontLayout::Horizontal(base.font().get_horizontal_layout(glyph_id)),
            0.0,
            0.0,
        );
        for lsb in [-40, 0, 20] {
            let mut font = base.font().clone();
            font.hmtx.as_mut().unwrap().h_metrics[glyph_id].left_side_bearing = lsb;
            let raw_after = font.current_glyf().unwrap().to_path_commands(
                glyph_id,
                &FontLayout::Horizontal(font.get_horizontal_layout(glyph_id)),
                0.0,
                0.0,
            );
            assert_eq!(format!("{raw:?}"), format!("{raw_after:?}"));
            let face = FontFace::from_font(font);
            let engine = face.engine().with_font_size(1000.0);
            let run = engine.shape("B").unwrap();
            let glyph = &run.glyphs[0];
            let bounds = glyph.glyph.metrics.bounds.unwrap();
            close(bounds.min_x, lsb as f32);
            close(bounds.max_x, lsb as f32 + 380.0);
            close(glyph.x, 0.0);
            close(glyph.glyph.metrics.advance_x, 600.0);
            close(glyph.glyph.metrics.bearing_x, lsb as f32);
            let vertical = engine.clone().with_vertical_flow().shape("B").unwrap();
            let bounds = vertical.glyphs[0].glyph.metrics.bounds.unwrap();
            close(bounds.min_x, lsb as f32 - 300.0);
            close(bounds.max_x, lsb as f32 + 80.0);
            close(vertical.glyphs[0].x, 0.0);
            close(vertical.glyphs[0].glyph.metrics.advance_y, 1000.0);
            let sideways = engine.shape_sideways_ltr("B").unwrap();
            let bounds = sideways.glyphs[0].glyph.metrics.bounds.unwrap();
            close(bounds.min_y, lsb as f32);
            close(bounds.max_y, lsb as f32 + 380.0);
        }
    }
    #[cfg(feature = "layout")]
    #[test]
    fn format_one_caret_is_not_translated_with_ink() {
        let file = FontFile::from_buffer(FONT).unwrap();
        let base = file.face(0).unwrap();
        for lsb in [-40, 0, 20] {
            let mut font = base.font().clone();
            font.hmtx.as_mut().unwrap().h_metrics[6].left_side_bearing = lsb;
            let face = FontFace::from_font(font);
            let options = FontOptions::new(&face).with_font_size(1000.0);
            let out = face
                .font()
                .text2glyph_run_with_carets("fi", &options)
                .unwrap();
            close(
                out.run.glyphs[0].glyph.metrics.bounds.unwrap().min_x,
                lsb as f32,
            );
            assert_eq!(out.ligature_carets, vec![Some(vec![220.0])]);
        }
    }
    #[cfg(feature = "layout")]
    #[test]
    fn scaled_stretched_gpos_placement_keeps_format_one_caret_independent_of_ink() {
        let file = FontFile::from_buffer(FONT).unwrap();
        let base = file.face(6).unwrap(); // fi has SinglePos (+50,+70).
        for lsb in [0, -40] {
            let mut font = base.font().clone();
            let hmtx = if font.current_font == 0 {
                font.hmtx.as_mut()
            } else {
                font.more_fonts[font.current_font - 1].hmtx.as_mut()
            }
            .unwrap();
            hmtx.h_metrics[6].left_side_bearing = lsb;
            let face = FontFace::from_font(font);
            let options = FontOptions::new(&face)
                .with_font_size(20.0)
                .with_font_stretch(crate::FontStretch(1.5));
            let out = face
                .font()
                .text2glyph_run_with_carets("fi", &options)
                .unwrap();
            let glyph = &out.run.glyphs[0];
            let bounds = glyph.glyph.metrics.bounds.unwrap();
            close(glyph.x, 1.5);
            close(glyph.y, -1.4);
            close(bounds.min_x + glyph.x, lsb as f32 * 0.03 + 1.5);
            close(bounds.max_x + glyph.x, (lsb as f32 + 280.0) * 0.03 + 1.5);
            close(bounds.min_y + glyph.y, -11.4);
            close(bounds.max_y + glyph.y, -1.4);
            close(glyph.glyph.metrics.advance_x, 27.0);
            close(out.ligature_carets[0].as_ref().unwrap()[0], 8.1);
        }
    }

    #[test]
    fn composite_colr_and_variable_paths_are_not_shifted_by_simple_policy() {
        let file =
            FontFile::from_buffer(include_bytes!("../tests/fixtures/composite-gvar.ttc")).unwrap();
        let face = file.face(0).unwrap();
        let mut font = face.font().clone();
        font.fvar = None;
        font.gvar = None;
        font.hvar = None; // static composite control
        let gid = font.resolve_glyph_id_with_uvs('B', '\0', false).unwrap();
        font.hmtx.as_mut().unwrap().h_metrics[gid].left_side_bearing = -123;
        let raw = font.current_glyf().unwrap().get_glyph(gid).unwrap();
        assert!(i16::from_be_bytes([raw.glyphs[0], raw.glyphs[1]]) < 0);
        assert_eq!(font.static_simple_metric_origin_x(gid, raw), 0.0);
        let face = FontFace::from_font(font);
        let run = face.engine().shape("B").unwrap();
        for layer in &run.glyphs[0].glyph.layers {
            if let GlyphLayer::Path(path) = layer {
                assert_eq!(path.offset_x, 0.0);
            }
        }
        let variable = FontFile::from_buffer(FONT).unwrap().face(4).unwrap();
        let run = variable.engine().shape("B").unwrap();
        for layer in &run.glyphs[0].glyph.layers {
            if let GlyphLayer::Path(path) = layer {
                assert_eq!(path.offset_x, 0.0);
            }
        }
        let colr =
            FontFile::from_buffer(include_bytes!("../tests/fixtures/colr-vertical-origin.ttc"))
                .unwrap()
                .face(0)
                .unwrap();
        let run = colr.engine().shape("\u{3001}").unwrap();
        assert!(run.glyphs[0].glyph.layers.len() > 1);
        for layer in &run.glyphs[0].glyph.layers {
            if let GlyphLayer::Path(path) = layer {
                assert_eq!(path.offset_x, 0.0);
            }
        }
    }
}
