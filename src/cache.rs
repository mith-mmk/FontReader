//! Thread-safe, capacity-bounded per-face caches for cmap, glyph outlines, and line shaping.

use crate::commands::{FontMetrics, GlyphLayer, GlyphMetrics};
use crate::fontreader::MappedGlyphOutput;
use std::collections::HashMap;
use std::sync::Mutex;

const MAX_CMAP_CACHE_ENTRIES: usize = 8192;
const MAX_GLYPH_CACHE_ENTRIES: usize = 4096;
const MAX_SHAPE_CACHE_ENTRIES: usize = 2048;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct CmapCacheKey {
    pub(crate) ch: char,
    pub(crate) vs: char,
    pub(crate) is_vert: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct GlyphCacheKey {
    pub(crate) glyph_id: usize,
    pub(crate) is_vertical: bool,
    pub(crate) prefer_color: bool,
    pub(crate) font_size_bits: u32,
    pub(crate) stretch_bits: u32,
    pub(crate) scale_x_bits: u32,
    pub(crate) scale_y_bits: u32,
    pub(crate) variation_coords: Vec<u32>,
}

#[derive(Debug, Clone)]
pub(crate) struct CachedGlyphBuild {
    pub(crate) layers: Vec<GlyphLayer>,
    pub(crate) metrics: GlyphMetrics,
    pub(crate) font_metrics: FontMetrics,
    pub(crate) rendered_colr: bool,
    pub(crate) can_use_outline: bool,
    pub(crate) can_use_svg: bool,
    pub(crate) static_colr_outline: bool,
    pub(crate) vertical_origin_offset: Option<(f32, f32)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct ShapeCacheKey {
    pub(crate) text: String,
    pub(crate) mode: u8,
    pub(crate) bidi_run: bool,
    pub(crate) text_direction: u8,
    pub(crate) locale: Option<String>,
    pub(crate) font_variant: u8,
    pub(crate) font_size_bits: u32,
    pub(crate) line_height_bits: Option<u32>,
    pub(crate) stretch_bits: u32,
    pub(crate) features: Vec<([u8; 4], u32)>,
    pub(crate) variation_coords: Vec<u32>,
}

#[derive(Debug, Default)]
pub(crate) struct FontFaceCache {
    cmap: Mutex<HashMap<CmapCacheKey, usize>>,
    glyphs: Mutex<HashMap<GlyphCacheKey, CachedGlyphBuild>>,
    shapes: Mutex<HashMap<ShapeCacheKey, MappedGlyphOutput>>,
}

impl FontFaceCache {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn get_cmap(&self, key: CmapCacheKey) -> Option<usize> {
        self.cmap
            .lock()
            .ok()
            .and_then(|guard| guard.get(&key).copied())
    }

    pub(crate) fn insert_cmap(&self, key: CmapCacheKey, glyph_id: usize) {
        if let Ok(mut guard) = self.cmap.lock() {
            if guard.len() >= MAX_CMAP_CACHE_ENTRIES && !guard.contains_key(&key) {
                guard.clear();
            }
            guard.insert(key, glyph_id);
        }
    }

    pub(crate) fn get_glyph(&self, key: &GlyphCacheKey) -> Option<CachedGlyphBuild> {
        self.glyphs
            .lock()
            .ok()
            .and_then(|guard| guard.get(key).cloned())
    }

    pub(crate) fn insert_glyph(&self, key: GlyphCacheKey, value: CachedGlyphBuild) {
        if let Ok(mut guard) = self.glyphs.lock() {
            if guard.len() >= MAX_GLYPH_CACHE_ENTRIES && !guard.contains_key(&key) {
                guard.clear();
            }
            guard.insert(key, value);
        }
    }

    pub(crate) fn get_shape(&self, key: &ShapeCacheKey) -> Option<MappedGlyphOutput> {
        self.shapes
            .lock()
            .ok()
            .and_then(|guard| guard.get(key).cloned())
    }

    pub(crate) fn insert_shape(&self, key: ShapeCacheKey, value: MappedGlyphOutput) {
        if let Ok(mut guard) = self.shapes.lock() {
            if guard.len() >= MAX_SHAPE_CACHE_ENTRIES && !guard.contains_key(&key) {
                guard.clear();
            }
            guard.insert(key, value);
        }
    }
}
