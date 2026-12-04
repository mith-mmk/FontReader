//! Unicode 17.0.0 `IndicSyllabicCategory` and `IndicPositionalCategory` lookups.

#[path = "indic_data.rs"]
mod indic_data;

pub use indic_data::{IndicPositionalCategory, IndicSyllabicCategory};

/// Returns the Unicode 17.0.0 `Indic_Syllabic_Category` property for `ch`.
pub fn indic_syllabic_category(ch: char) -> IndicSyllabicCategory {
    let cp = ch as u32;
    match indic_data::INDIC_SYLLABIC_RANGES.binary_search_by(|&(start, end, _)| {
        if cp < start {
            std::cmp::Ordering::Greater
        } else if cp > end {
            std::cmp::Ordering::Less
        } else {
            std::cmp::Ordering::Equal
        }
    }) {
        Ok(idx) => indic_data::INDIC_SYLLABIC_RANGES[idx].2,
        Err(_) => IndicSyllabicCategory::Other,
    }
}

/// Returns the Unicode 17.0.0 `Indic_Positional_Category` property for `ch`.
pub fn indic_positional_category(ch: char) -> IndicPositionalCategory {
    let cp = ch as u32;
    match indic_data::INDIC_POSITIONAL_RANGES.binary_search_by(|&(start, end, _)| {
        if cp < start {
            std::cmp::Ordering::Greater
        } else if cp > end {
            std::cmp::Ordering::Less
        } else {
            std::cmp::Ordering::Equal
        }
    }) {
        Ok(idx) => indic_data::INDIC_POSITIONAL_RANGES[idx].2,
        Err(_) => IndicPositionalCategory::Na,
    }
}
