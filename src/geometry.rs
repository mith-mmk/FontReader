//! Selection, caret, and IME range-bounds rectangle geometry for text layouts.

use crate::error::FontError;
use crate::{PositionedGlyph, TextDirection};
use std::ops::Range;

/// Axis-aligned rectangle in layout space for caret, selection, or IME bounds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub line_index: usize,
}

impl TextRect {
    pub fn new(x: f32, y: f32, width: f32, height: f32, line_index: usize) -> Self {
        Self {
            x,
            y,
            width,
            height,
            line_index,
        }
    }

    pub fn min_x(&self) -> f32 {
        self.x
    }

    pub fn max_x(&self) -> f32 {
        self.x + self.width
    }

    pub fn min_y(&self) -> f32 {
        self.y
    }

    pub fn max_y(&self) -> f32 {
        self.y + self.height
    }

    pub fn center_x(&self) -> f32 {
        self.x + self.width * 0.5
    }

    pub fn center_y(&self) -> f32 {
        self.y + self.height * 0.5
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.width && py >= self.y && py <= self.y + self.height
    }

    pub fn is_empty(&self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }

    pub fn union(&self, other: &Self) -> Self {
        let min_x = self.x.min(other.x);
        let min_y = self.y.min(other.y);
        let max_x = self.max_x().max(other.max_x());
        let max_y = self.max_y().max(other.max_y());
        Self {
            x: min_x,
            y: min_y,
            width: (max_x - min_x).max(0.0),
            height: (max_y - min_y).max(0.0),
            line_index: self.line_index.min(other.line_index),
        }
    }
}

pub(crate) fn horizontal_line_band(
    origin_y: f32,
    line_height: f32,
    glyphs: &[PositionedGlyph],
) -> (f32, f32) {
    let mut ascent = 0.0f32;
    let mut descent = 0.0f32;
    for glyph in glyphs {
        let Some(fm) = glyph.glyph.font else {
            continue;
        };
        if fm.ascent.is_finite() && fm.ascent > ascent {
            ascent = fm.ascent;
        }
        if fm.descent.is_finite() && fm.descent > descent {
            descent = fm.descent;
        }
    }
    if ascent <= 0.0 && descent <= 0.0 {
        ascent = line_height * 0.8;
        descent = line_height * 0.2;
    }
    // Keep the band center strictly within +/- 0.45 * line_height of origin_y
    // so hit_test(rect.center_x(), rect.center_y()) always resolves to this line.
    let offset = ((ascent - descent) * 0.5).clamp(-line_height * 0.45, line_height * 0.45);
    let top = origin_y - offset - line_height * 0.5;
    (top, line_height)
}

pub(crate) fn vertical_column_band(origin_x: f32, line_height: f32) -> (f32, f32) {
    (origin_x - line_height * 0.5, line_height)
}

pub(crate) fn validate_byte_range(text: &str, byte_range: &Range<usize>) -> Result<(), FontError> {
    if byte_range.start > byte_range.end || byte_range.end > text.len() {
        return Err(FontError::invalid_input("byte range out of bounds"));
    }
    if !text.is_char_boundary(byte_range.start) || !text.is_char_boundary(byte_range.end) {
        return Err(FontError::invalid_input(
            "byte range must lie on UTF-8 boundaries",
        ));
    }
    Ok(())
}

pub(crate) fn range_bounds_from_rects(rects: &[TextRect]) -> Option<TextRect> {
    let mut iter = rects.iter();
    let first = *iter.next()?;
    Some(iter.fold(first, |acc, rect| acc.union(rect)))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn rect_from_caret_pair(
    direction: TextDirection,
    origin_x: f32,
    origin_y: f32,
    line_height: f32,
    line_index: usize,
    glyphs: &[PositionedGlyph],
    p0: (f32, f32),
    p1: (f32, f32),
) -> TextRect {
    if direction == TextDirection::TopToBottom {
        let (x, width) = vertical_column_band(origin_x, line_height);
        let y = p0.1.min(p1.1);
        let height = (p1.1 - p0.1).abs();
        TextRect::new(x, y, width, height, line_index)
    } else {
        let (y, height) = horizontal_line_band(origin_y, line_height, glyphs);
        let x = p0.0.min(p1.0);
        let width = (p1.0 - p0.0).abs();
        TextRect::new(x, y, width, height, line_index)
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn caret_rect_from_point(
    direction: TextDirection,
    origin_x: f32,
    origin_y: f32,
    line_height: f32,
    line_index: usize,
    glyphs: &[PositionedGlyph],
    x: f32,
    y: f32,
) -> TextRect {
    if direction == TextDirection::TopToBottom {
        let (col_x, width) = vertical_column_band(origin_x, line_height);
        TextRect::new(col_x, y, width, 0.0, line_index)
    } else {
        let (band_y, height) = horizontal_line_band(origin_y, line_height, glyphs);
        TextRect::new(x, band_y, 0.0, height, line_index)
    }
}
