//! Markdoit core: deterministic document-to-Markdown conversion.
//!
//! Integritas data: modul ini tidak memakai model bahasa generatif apa pun.
//! Seluruh teks sumber diekstrak apa adanya, lalu diberi struktur Markdown.
//! Semua format melewati normalisasi teks (ligatur, zero-width, mojibake
//! konservatif) sebelum ditulis; selebihnya teks diteruskan apa adanya.

pub mod convert;
pub mod error;
pub mod frontmatter;
pub mod markdown;
pub mod model;
pub mod toc;

pub use convert::{convert_batch, convert_bytes, convert_path, plan_output_paths, write_converted};
pub use error::{MarkdoitError, Result};
pub use model::{
    Asset, ConvertOptions, ConvertReport, ConvertedDocument, OcrMode, OutputPolicy, SourceFormat,
};
