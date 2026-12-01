//! File and collection entry points for the public API.

use crate::error::FontError;
use crate::fontface::FontFace;
use crate::fontreader;
use crate::limits::DecodeLimits;
use std::io::ErrorKind;
#[cfg(not(target_arch = "wasm32"))]
use std::io::{Error, Read, Write};
#[cfg(not(target_arch = "wasm32"))]
use std::net::TcpStream;
use std::path::Path;
use std::sync::{Arc, OnceLock};

/// Source used by [`open_font`] and [`load_font`].
#[non_exhaustive]
pub enum FontSource<'a> {
    /// Load from a filesystem path.
    File(&'a Path),
    /// Load from an in-memory byte slice.
    Buffer(&'a [u8]),
}

/// Owns a font file or collection and lets callers choose faces from it.
///
/// Cloning a `FontFile` or selecting a face via [`FontFile::face`] shares parsed
/// tables and per-face caches via [`Arc`].
#[derive(Debug, Clone)]
pub struct FontFile {
    font: Arc<fontreader::Font>,
    faces: Arc<Vec<OnceLock<FontFace>>>,
}

impl FontFile {
    fn from_loaded_font(font: fontreader::Font) -> Self {
        let count = font.get_font_count().max(1);
        let faces = (0..count).map(|_| OnceLock::new()).collect();
        Self {
            font: Arc::new(font),
            faces: Arc::new(faces),
        }
    }

    /// Opens a font file from disk.
    pub fn from_file(path: impl AsRef<Path>) -> Result<Self, FontError> {
        Self::from_file_with_limits(path, DecodeLimits::default())
    }

    /// Opens a font file from disk with explicit resource limits.
    pub fn from_file_with_limits(
        path: impl AsRef<Path>,
        limits: DecodeLimits,
    ) -> Result<Self, FontError> {
        let font = fontreader::Font::get_font_from_file_with_limits(
            &path.as_ref().to_path_buf(),
            &limits,
        )?;
        Ok(Self::from_loaded_font(font))
    }

    /// Opens a font from bytes already loaded in memory.
    pub fn from_buffer(buffer: &[u8]) -> Result<Self, FontError> {
        Self::from_buffer_with_limits(buffer, DecodeLimits::default())
    }

    /// Opens a font from bytes with explicit resource limits.
    pub fn from_buffer_with_limits(buffer: &[u8], limits: DecodeLimits) -> Result<Self, FontError> {
        let font = fontreader::Font::get_font_from_buffer_with_limits(buffer, &limits)?;
        Ok(Self::from_loaded_font(font))
    }

    /// Opens a font from a generic [`FontSource`].
    pub fn from_source(source: FontSource<'_>) -> Result<Self, FontError> {
        match source {
            FontSource::File(path) => Self::from_file(path),
            FontSource::Buffer(buffer) => Self::from_buffer(buffer),
        }
    }

    /// Opens a font from a source with explicit resource limits.
    pub fn from_source_with_limits(
        source: FontSource<'_>,
        limits: DecodeLimits,
    ) -> Result<Self, FontError> {
        match source {
            FontSource::File(path) => {
                #[cfg(target_arch = "wasm32")]
                {
                    let _ = path;
                    Err(FontError::unsupported(
                        "file font loading is not supported on wasm32",
                    ))
                }
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let bytes = std::fs::read(path)?;
                    Self::from_buffer_with_limits(&bytes, limits)
                }
            }
            FontSource::Buffer(buffer) => Self::from_buffer_with_limits(buffer, limits),
        }
    }

    /// Opens a font over plain `http://`.
    ///
    /// This is not available on `wasm32`.
    pub fn from_net(url: &str) -> Result<Self, FontError> {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = url;
            return Err(FontError::unsupported(
                "network font loading is not supported on wasm32",
            ));
        }

        #[cfg(not(target_arch = "wasm32"))]
        {
            let bytes = fetch_http_font(url)?;
            Self::from_buffer(&bytes)
        }
    }

    /// Returns the number of faces in the file or collection.
    pub fn face_count(&self) -> usize {
        self.font.get_font_count()
    }

    /// Returns one face by index.
    pub fn face(&self, index: usize) -> Result<FontFace, FontError> {
        let slot = self
            .faces
            .get(index)
            .ok_or_else(|| FontError::invalid_input("font number is out of range"))?;
        Ok(slot
            .get_or_init(|| {
                let single = self
                    .font
                    .clone_single_face(index)
                    .expect("face index already bounds-checked");
                FontFace::from_font_with_meta(single, index, self.faces.len())
            })
            .clone())
    }

    /// Returns the currently selected face.
    pub fn current_face(&self) -> Result<FontFace, FontError> {
        self.face(self.font.get_font_number())
    }

    /// Returns all faces in the file or collection.
    pub fn faces(&self) -> Result<Vec<FontFace>, FontError> {
        let mut faces = Vec::with_capacity(self.face_count());
        for index in 0..self.face_count() {
            faces.push(self.face(index)?);
        }
        Ok(faces)
    }

    /// Dumps a small human-readable summary of the loaded file.
    pub fn dump(&self) -> String {
        format!(
            "FontFile\nface_count: {}\ncurrent_face: {}\nformat: {}",
            self.face_count(),
            self.font.get_font_number(),
            self.font.font_type
        )
    }

    #[cfg(feature = "raw")]
    /// Returns the low-level parsed font when `raw` is enabled.
    pub fn raw_font(&self) -> &crate::fontreader::Font {
        &self.font
    }
}

/// Opens a [`FontFile`] from disk.
pub fn open_font_from_file(path: impl AsRef<Path>) -> Result<FontFile, FontError> {
    FontFile::from_file(path)
}

/// Opens a font file from disk with explicit resource limits.
pub fn open_font_from_file_with_limits(
    path: impl AsRef<Path>,
    limits: DecodeLimits,
) -> Result<FontFile, FontError> {
    FontFile::from_file_with_limits(path, limits)
}

/// Opens a [`FontFile`] from memory.
pub fn open_font_from_buffer(buffer: &[u8]) -> Result<FontFile, FontError> {
    FontFile::from_buffer(buffer)
}

/// Opens a font from memory with explicit resource limits.
pub fn open_font_from_buffer_with_limits(
    buffer: &[u8],
    limits: DecodeLimits,
) -> Result<FontFile, FontError> {
    FontFile::from_buffer_with_limits(buffer, limits)
}

/// Opens a [`FontFile`] from plain `http://`.
pub fn open_font_from_net(url: &str) -> Result<FontFile, FontError> {
    FontFile::from_net(url)
}

/// Opens a [`FontFile`] from a generic [`FontSource`].
pub fn open_font(source: FontSource<'_>) -> Result<FontFile, FontError> {
    FontFile::from_source(source)
}

/// Loads the current face from a file.
pub fn load_font_from_file(path: impl AsRef<Path>) -> Result<FontFace, FontError> {
    FontFile::from_file(path)?.current_face()
}

/// Loads the current face from a file with explicit resource limits.
pub fn load_font_from_file_with_limits(
    path: impl AsRef<Path>,
    limits: DecodeLimits,
) -> Result<FontFace, FontError> {
    FontFile::from_file_with_limits(path, limits)?.current_face()
}

/// Loads the current face from an in-memory buffer.
pub fn load_font_from_buffer(buffer: &[u8]) -> Result<FontFace, FontError> {
    FontFile::from_buffer(buffer)?.current_face()
}

/// Loads the current face from memory with explicit resource limits.
pub fn load_font_from_buffer_with_limits(
    buffer: &[u8],
    limits: DecodeLimits,
) -> Result<FontFace, FontError> {
    FontFile::from_buffer_with_limits(buffer, limits)?.current_face()
}

/// Loads the current face from plain `http://`.
pub fn load_font_from_net(url: &str) -> Result<FontFace, FontError> {
    FontFile::from_net(url)?.current_face()
}

/// Loads the current face from a generic [`FontSource`].
pub fn load_font(source: FontSource<'_>) -> Result<FontFace, FontError> {
    FontFile::from_source(source)?.current_face()
}

/// Collects a font file incrementally before decoding it.
pub struct ChunkedFontBuffer {
    total_size: usize,
    data: Vec<u8>,
    filled: Vec<bool>,
    filled_len: usize,
}

impl ChunkedFontBuffer {
    /// Creates an empty buffer for a known final font size.
    pub fn new(total_size: usize) -> Result<Self, FontError> {
        Self::new_with_limits(total_size, DecodeLimits::default())
    }

    /// Creates an empty buffer while enforcing an allocation limit.
    pub fn new_with_limits(total_size: usize, limits: DecodeLimits) -> Result<Self, FontError> {
        if total_size == 0 {
            return Err(FontError::invalid_input(
                "chunked font buffer size must be greater than zero",
            ));
        }
        if total_size > limits.max_input_bytes {
            return Err(FontError::ResourceLimit {
                resource: "chunked font buffer".to_string(),
                actual: total_size,
                limit: limits.max_input_bytes,
            });
        }

        Ok(Self {
            total_size,
            data: vec![0; total_size],
            filled: vec![false; total_size],
            filled_len: 0,
        })
    }

    /// Returns the target total size in bytes.
    pub fn total_size(&self) -> usize {
        self.total_size
    }

    /// Returns how many bytes are already filled.
    pub fn filled_len(&self) -> usize {
        self.filled_len
    }

    /// Returns `true` when every byte has been supplied.
    pub fn is_complete(&self) -> bool {
        self.filled_len == self.total_size
    }

    /// Appends one chunk at the given byte offset.
    pub fn append(&mut self, offset: usize, bytes: &[u8]) -> Result<(), FontError> {
        if bytes.is_empty() {
            return Ok(());
        }

        let end = offset
            .checked_add(bytes.len())
            .ok_or_else(|| FontError::invalid_input("chunk offset overflow"))?;
        if end > self.total_size {
            return Err(FontError::invalid_input(
                "chunk is out of range for the target font buffer",
            ));
        }

        for (index, byte) in bytes.iter().copied().enumerate() {
            let position = offset + index;
            if self.filled[position] {
                if self.data[position] != byte {
                    return Err(FontError::invalid_font(
                        "conflicting chunk data for the same byte range",
                    ));
                }
                continue;
            }

            self.data[position] = byte;
            self.filled[position] = true;
            self.filled_len += 1;
        }

        Ok(())
    }

    /// Returns missing byte ranges as half-open intervals.
    pub fn missing_ranges(&self) -> Vec<(usize, usize)> {
        let mut ranges = Vec::new();
        let mut start = None;

        for (index, filled) in self.filled.iter().copied().enumerate() {
            match (start, filled) {
                (None, false) => start = Some(index),
                (Some(range_start), true) => {
                    ranges.push((range_start, index));
                    start = None;
                }
                _ => {}
            }
        }

        if let Some(range_start) = start {
            ranges.push((range_start, self.total_size));
        }

        ranges
    }

    /// Clones the complete font bytes.
    pub fn to_vec(&self) -> Result<Vec<u8>, FontError> {
        if !self.is_complete() {
            return Err(FontError::Io {
                kind: ErrorKind::WouldBlock,
                message: "font buffer is incomplete; append all chunks before decoding".to_string(),
            });
        }

        Ok(self.data.clone())
    }

    /// Decodes the collected bytes as a [`FontFile`].
    pub fn load_font_file(&self) -> Result<FontFile, FontError> {
        let bytes = self.to_vec()?;
        open_font_from_buffer(&bytes)
    }

    /// Decodes the collected bytes and returns the current face.
    pub fn load_font_face(&self) -> Result<FontFace, FontError> {
        self.load_font_file()?.current_face()
    }

    #[cfg(feature = "raw")]
    pub fn load_font(&self) -> Result<FontFace, FontError> {
        self.load_font_face()
    }

    /// Consumes the buffer and decodes it as a [`FontFile`].
    pub fn into_font_file(self) -> Result<FontFile, FontError> {
        if !self.is_complete() {
            return Err(FontError::Io {
                kind: ErrorKind::WouldBlock,
                message: "font buffer is incomplete; append all chunks before decoding".to_string(),
            });
        }

        open_font_from_buffer(&self.data)
    }

    /// Consumes the buffer and returns the current face.
    pub fn into_font_face(self) -> Result<FontFace, FontError> {
        self.into_font_file()?.current_face()
    }

    #[cfg(feature = "raw")]
    pub fn into_loaded_font(self) -> Result<FontFace, FontError> {
        self.into_font_face()
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn fetch_http_font(url: &str) -> Result<Vec<u8>, Error> {
    let url = url.strip_prefix("http://").ok_or_else(|| {
        Error::new(
            ErrorKind::InvalidInput,
            "only http:// URLs are supported for font loading",
        )
    })?;

    let (authority, path) = match url.split_once('/') {
        Some((authority, path)) => (authority, format!("/{}", path)),
        None => (url, "/".to_string()),
    };

    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if !host.is_empty() && !port.is_empty() => {
            let port = port
                .parse::<u16>()
                .map_err(|_| Error::new(ErrorKind::InvalidInput, "invalid port in http URL"))?;
            (host.to_string(), port)
        }
        _ => (authority.to_string(), 80),
    };

    let mut stream = TcpStream::connect((host.as_str(), port))?;
    let host_header = if port == 80 {
        host.clone()
    } else {
        format!("{}:{}", host, port)
    };
    let request = format!(
        "GET {} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nAccept: */*\r\n\r\n",
        path, host_header
    );
    stream.write_all(request.as_bytes())?;

    let mut response = Vec::new();
    stream.read_to_end(&mut response)?;

    let header_end = response
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or_else(|| Error::new(ErrorKind::InvalidData, "invalid http response"))?
        + 4;

    let header = std::str::from_utf8(&response[..header_end])
        .map_err(|_| Error::new(ErrorKind::InvalidData, "invalid http header"))?;
    if !(header.starts_with("HTTP/1.1 200") || header.starts_with("HTTP/1.0 200")) {
        return Err(Error::new(
            ErrorKind::InvalidData,
            format!(
                "unexpected http status: {}",
                header.lines().next().unwrap_or("")
            ),
        ));
    }

    Ok(response[header_end..].to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn fontfile_face_and_clone_share_arc_tables_and_inner() {
        let bytes = include_bytes!("../tests/fixtures/horizontal-variations.ttc");
        let file = FontFile::from_buffer(bytes).expect("load fixture ttc");
        let face0 = file.face(0).expect("face 0");
        let face0_again = file.face(0).expect("face 0 cached");
        let file_clone = file.clone();
        let face0_from_clone = file_clone.face(0).expect("face 0 from cloned file");
        let face0_cloned = face0.clone();

        assert!(Arc::ptr_eq(&file.font, &file_clone.font));
        assert!(Arc::ptr_eq(&file.faces, &file_clone.faces));
        assert!(Arc::ptr_eq(&face0.inner, &face0_again.inner));
        assert!(Arc::ptr_eq(&face0.inner, &face0_from_clone.inner));
        assert!(Arc::ptr_eq(&face0.inner, &face0_cloned.inner));

        if file.face_count() > 1 {
            let face1 = file.face(1).expect("face 1");
            assert!(!Arc::ptr_eq(&face0.inner, &face1.inner));
        }
    }
}
