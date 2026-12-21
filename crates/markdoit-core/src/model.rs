use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// Format sumber yang didukung. Ekstensi `.htm` diperlakukan sama dengan `.html`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SourceFormat {
    Pdf,
    Epub,
    Docx,
    Pptx,
    Xlsx,
    Xls,
    Ods,
    Csv,
    Html,
    Txt,
    Md,
    Json,
    Jsonl,
    Xml,
    Srt,
    Vtt,
    Image,
}

impl SourceFormat {
    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.trim_start_matches('.').to_ascii_lowercase().as_str() {
            "pdf" => Some(Self::Pdf),
            "epub" => Some(Self::Epub),
            "docx" => Some(Self::Docx),
            "pptx" => Some(Self::Pptx),
            "xlsx" => Some(Self::Xlsx),
            "xls" => Some(Self::Xls),
            "ods" => Some(Self::Ods),
            "csv" => Some(Self::Csv),
            "html" | "htm" => Some(Self::Html),
            "txt" => Some(Self::Txt),
            "md" | "markdown" => Some(Self::Md),
            "json" => Some(Self::Json),
            "jsonl" | "ndjson" => Some(Self::Jsonl),
            "xml" => Some(Self::Xml),
            "srt" => Some(Self::Srt),
            "vtt" => Some(Self::Vtt),
            "png" | "jpg" | "jpeg" | "bmp" | "tif" | "tiff" => Some(Self::Image),
            _ => None,
        }
    }

    pub fn from_path(path: &Path) -> Option<Self> {
        path.extension()
            .and_then(|e| e.to_str())
            .and_then(Self::from_extension)
    }

    /// Label yang ditulis ke YAML frontmatter dan laporan.
    pub fn label(self) -> &'static str {
        match self {
            Self::Pdf => "PDF",
            Self::Epub => "EPUB",
            Self::Docx => "DOCX",
            Self::Pptx => "PPTX",
            Self::Xlsx => "XLSX",
            Self::Xls => "XLS",
            Self::Ods => "ODS",
            Self::Csv => "CSV",
            Self::Html => "HTML",
            Self::Txt => "TXT",
            Self::Md => "MD",
            Self::Json => "JSON",
            Self::Jsonl => "JSONL",
            Self::Xml => "XML",
            Self::Srt => "SRT",
            Self::Vtt => "VTT",
            Self::Image => "IMAGE",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Epub => "epub",
            Self::Docx => "docx",
            Self::Pptx => "pptx",
            Self::Xlsx => "xlsx",
            Self::Xls => "xls",
            Self::Ods => "ods",
            Self::Csv => "csv",
            Self::Html => "html",
            Self::Txt => "txt",
            Self::Md => "md",
            Self::Json => "json",
            Self::Jsonl => "jsonl",
            Self::Xml => "xml",
            Self::Srt => "srt",
            Self::Vtt => "vtt",
            Self::Image => "png",
        }
    }
}

/// Mode OCR untuk halaman PDF yang tidak memiliki lapisan teks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OcrMode {
    /// OCR hanya halaman yang teksnya kosong (default).
    #[default]
    Auto,
    /// Jangan pernah memakai OCR.
    Off,
    /// OCR semua halaman, menimpa lapisan teks bila OCR menghasilkan teks.
    Force,
}

impl OcrMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Off => "off",
            Self::Force => "force",
        }
    }
}

/// Opsi yang memengaruhi pembungkusan output (bukan isi teks hasil ekstraksi).
#[derive(Debug, Clone)]
pub struct ConvertOptions {
    /// Sertakan blok "Peta Baca" (TOC) di bawah frontmatter.
    pub toc: bool,
    /// Sertakan YAML frontmatter.
    pub frontmatter: bool,
    /// Override judul dokumen. Default: metadata dokumen atau nama file.
    pub title: Option<String>,
    /// Timestamp eksplisit (format `YYYY-MM-DD HH:MM:SS`). Default: SOURCE_DATE_EPOCH atau waktu lokal.
    pub timestamp: Option<String>,
    /// Strategi OCR untuk PDF hasil scan.
    pub ocr: OcrMode,
    /// Token pembatalan bersama (dipakai GUI untuk tombol Batalkan).
    pub cancel: Option<Arc<AtomicBool>>,
}

impl ConvertOptions {
    /// True bila pembatalan diminta oleh pemanggil.
    pub fn cancelled(&self) -> bool {
        self.cancel
            .as_ref()
            .is_some_and(|token| token.load(Ordering::Relaxed))
    }
}

impl Default for ConvertOptions {
    fn default() -> Self {
        Self {
            toc: true,
            frontmatter: true,
            title: None,
            timestamp: None,
            ocr: OcrMode::Auto,
            cancel: None,
        }
    }
}

/// Kebijakan penulisan file output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutputPolicy {
    #[default]
    Overwrite,
    FailIfExists,
    /// Tambahkan sufiks `-1`, `-2`, ... bila nama sudah dipakai.
    UniqueSuffix,
}

/// File pendukung (mis. gambar) yang ditulis di samping file Markdown.
#[derive(Debug, Clone)]
pub struct Asset {
    /// Path relatif terhadap file `.md`, selalu memakai pemisah `/`.
    pub relative_path: String,
    pub bytes: Vec<u8>,
}

/// Dokumen hasil konversi, lengkap dengan statistik dan Markdown final.
#[derive(Debug, Clone)]
pub struct ConvertedDocument {
    pub title: String,
    pub source_file: String,
    pub source_format: SourceFormat,
    pub converted_at: String,
    /// Isi Markdown murni hasil ekstraksi, tanpa frontmatter/Peta Baca.
    pub body: String,
    /// Markdown final (frontmatter + Peta Baca + body) sesuai opsi.
    pub markdown: String,
    /// Aset gambar yang direferensikan Markdown.
    pub assets: Vec<Asset>,
    pub heading_count: usize,
    pub word_count: usize,
    /// Jumlah halaman PDF yang isinya berasal dari OCR (0 untuk format lain).
    pub ocr_pages: usize,
    /// Jumlah halaman PDF bila diketahui.
    pub page_count: Option<usize>,
    /// Jumlah halaman PDF yang kosong setelah ekstraksi/OCR (audit truncation).
    pub empty_pages: usize,
}

/// Laporan satu file untuk CLI, GUI, dan batch.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConvertReport {
    pub input_path: String,
    pub output_path: Option<String>,
    pub source_format: String,
    pub title: String,
    pub headings: usize,
    pub words: usize,
    pub ocr_pages: usize,
    /// Jumlah halaman yang kosong setelah ekstraksi (indikasi truncation).
    /// `serde(default)` agar laporan JSON versi lama (tanpa field ini) tetap
    /// bisa di-deserialize.
    #[serde(default)]
    pub empty_pages: usize,
    pub ok: bool,
    pub error: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_deserializes_without_empty_pages() {
        // Laporan JSON versi lama belum memuat `empty_pages`.
        let json = r#"{
            "input_path": "lama.pdf",
            "output_path": "lama.md",
            "source_format": "PDF",
            "title": "Lama",
            "headings": 2,
            "words": 10,
            "ocr_pages": 0,
            "ok": true,
            "error": null
        }"#;
        let report: ConvertReport = serde_json::from_str(json).unwrap();
        assert_eq!(report.empty_pages, 0);
        assert_eq!(report.title, "Lama");
    }
}
