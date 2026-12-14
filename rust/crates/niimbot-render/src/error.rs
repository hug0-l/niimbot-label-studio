//! Error type shared by document parsing and rendering.

use thiserror::Error;

/// Everything that can go wrong while parsing or rendering a label document.
#[derive(Debug, Error)]
pub enum RenderError {
    /// The document itself is unusable (bad size, zero dpi, absurd raster size, ...).
    #[error("invalid document: {0}")]
    InvalidDocument(String),

    /// A single element could not be drawn. `index` is its position in `elements`.
    #[error("element #{index} ({kind}): {message}")]
    Element {
        index: usize,
        kind: &'static str,
        message: String,
    },

    /// No text font was found at all.
    #[error("no usable font found; set `font_path` on the text element or NIIMBOT_RENDER_FONT. Searched: {searched}")]
    NoFont { searched: String },

    /// A font file existed but could not be read or parsed.
    #[error("font error: {0}")]
    Font(String),

    /// An image file existed but could not be decoded.
    #[error("image error: {0}")]
    Image(String),

    /// JSON syntax/structure error (includes line and column).
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    /// Filesystem error while reading inputs or writing outputs.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// PNG encoding failed.
    #[error("PNG encode error: {0}")]
    Png(String),
}

impl RenderError {
    /// Build an element-scoped error.
    pub(crate) fn element(index: usize, kind: &'static str, message: impl Into<String>) -> Self {
        Self::Element {
            index,
            kind,
            message: message.into(),
        }
    }
}
