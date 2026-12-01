//! Public API contract tests for `FontError`, `#[non_exhaustive]`, and conversion traits.

use fontcore::{DecodeLimits, FontError, FontFeatureSetting, FontFile, FontSource, WrapMode};
use std::io::ErrorKind;

const TTF_FIXTURE: &[u8] = include_bytes!("fixtures/vertical-metrics.ttf");

#[test]
fn font_error_exposes_structured_variants_and_io_conversions() {
    // ResourceLimit from DecodeLimits
    let small_input = DecodeLimits {
        max_input_bytes: 16,
        ..DecodeLimits::default()
    };
    let err = FontFile::from_buffer_with_limits(TTF_FIXTURE, small_input).unwrap_err();
    assert!(
        matches!(
            err,
            FontError::ResourceLimit {
                ref resource,
                actual,
                limit: 16,
            } if resource == "font input" && actual == TTF_FIXTURE.len()
        ),
        "unexpected error: {err:?}"
    );
    assert_eq!(err.kind(), ErrorKind::InvalidData);

    // FontError -> std::io::Error & std::error::Error
    let io_err: std::io::Error = err.clone().into();
    assert_eq!(io_err.kind(), ErrorKind::InvalidData);
    assert_eq!(io_err.to_string(), err.to_string());
    let _: &dyn std::error::Error = &err;

    // InvalidInput
    let tag_err = FontFeatureSetting::new("bad", 1).unwrap_err();
    assert!(matches!(tag_err, FontError::InvalidInput(_)));
    assert_eq!(tag_err.kind(), ErrorKind::InvalidInput);

    // InvalidInput from non-finite font size
    let file = FontFile::from_source(FontSource::Buffer(TTF_FIXTURE)).unwrap();
    let face = file.face(0).unwrap();
    let size_err = face
        .engine()
        .with_font_size(f32::NAN)
        .shape("A")
        .unwrap_err();
    assert!(matches!(size_err, FontError::InvalidInput(_)));

    // InvalidInput from out-of-range face index
    let idx_err = file.face(999).unwrap_err();
    assert!(matches!(idx_err, FontError::InvalidInput(_)));
}

#[test]
fn non_exhaustive_enums_match_cleanly_with_wildcard() {
    let mode = WrapMode::JapaneseKinsoku;
    let code = match mode {
        WrapMode::JapaneseKinsoku => 1,
        WrapMode::JapaneseKinsokuHanging => 2,
        _ => 0,
    };
    assert_eq!(code, 1);
}
