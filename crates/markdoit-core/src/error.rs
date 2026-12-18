use std::path::PathBuf;

use thiserror::Error;

/// Kesalahan konversi yang selalu menyebut file dan tahap yang gagal.
#[derive(Debug, Error)]
pub enum MarkdoitError {
    #[error("Format dokumen tidak didukung: {0}. Format yang didukung: PDF, EPUB, DOCX, PPTX, XLSX, XLS, ODS, CSV, HTML, TXT, MD, JSON, JSONL, XML, SRT, VTT, IMAGE.")]
    UnsupportedFormat(String),

    #[error("File tidak ditemukan: {0}")]
    NotFound(PathBuf),

    #[error("Gagal membaca {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("Gagal menulis {path}: {source}")]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("File output sudah ada: {0} (gunakan --force untuk menimpa)")]
    OutputExists(PathBuf),

    #[error("Gagal mengurai {format} {path}: {message}")]
    Parse {
        format: &'static str,
        path: String,
        message: String,
    },

    #[error("Dokumen {path} tidak memuat konten teks yang dapat diekstrak.")]
    EmptyDocument { path: String },

    #[error("OCR halaman PDF gagal: {0}")]
    Ocr(String),

    #[error("Konversi dibatalkan.")]
    Cancelled,

    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, MarkdoitError>;

impl MarkdoitError {
    pub fn parse(
        format: &'static str,
        path: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self::Parse {
            format,
            path: path.into(),
            message: message.into(),
        }
    }
}
