//! Dispatcher konversi, perakitan dokumen final, dan batch paralel.

mod csv_doc;
mod docx;
mod epub_doc;
mod html;
mod image;
mod json_doc;
mod ocr;
mod ooxml;
mod pdf;
mod pptx;
mod spreadsheet;
mod subtitle;
mod text_doc;
mod xml_doc;

use std::borrow::Cow;
use std::collections::HashSet;
use std::fs;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Component, Path, PathBuf};

use encoding_rs::{Encoding, WINDOWS_1252};
use rayon::prelude::*;
use sha2::{Digest, Sha256};

use crate::error::{MarkdoitError, Result};
use crate::frontmatter::Frontmatter;
use crate::markdown;
use crate::model::{
    Asset, ConvertOptions, ConvertReport, ConvertedDocument, OutputPolicy, SourceFormat,
};
use crate::toc;

/// Batas keamanan arsip ZIP (bukan batas isi dokumen): melindungi dari zip bomb.
const MAX_ARCHIVE_ENTRY_BYTES: u64 = 256 * 1024 * 1024;
const MAX_ARCHIVE_TOTAL_BYTES: u64 = 1024 * 1024 * 1024;

/// Asal teks final pada sebuah dokumen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum ExtractionMethod {
    /// Seluruhnya dari lapisan teks dokumen.
    #[default]
    Text,
    /// Seluruhnya dari OCR.
    Ocr,
    /// Sebagian lapisan teks, sebagian OCR.
    Mixed,
}

impl ExtractionMethod {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Ocr => "ocr",
            Self::Mixed => "text+ocr",
        }
    }
}

/// Hasil mentah satu extractor sebelum dibungkus frontmatter/TOC.
pub(super) struct RawDocument {
    pub title: Option<String>,
    pub body: String,
    /// Jumlah halaman (hanya diisi extractor PDF).
    pub page_count: Option<usize>,
    /// Jumlah halaman yang isinya berasal dari OCR.
    pub ocr_pages: usize,
    /// Jumlah halaman yang kosong setelah ekstraksi (audit truncation).
    pub empty_pages: usize,
    pub ocr_engine: Option<String>,
    pub extraction: ExtractionMethod,
    /// Aset (gambar) yang direferensikan body.
    pub assets: Vec<Asset>,
}

impl RawDocument {
    pub(super) fn new(title: Option<String>, body: String) -> Self {
        Self {
            title,
            body,
            page_count: None,
            ocr_pages: 0,
            empty_pages: 0,
            ocr_engine: None,
            extraction: ExtractionMethod::Text,
            assets: Vec::new(),
        }
    }
}

/// Dekode byte teks: BOM (UTF-8/UTF-16) bila ada, UTF-8 bila valid,
/// selain itu Windows-1252. Dipakai semua extractor berbasis teks.
pub(super) fn decode_text(bytes: &[u8]) -> Cow<'_, str> {
    if let Some((encoding, bom_len)) = Encoding::for_bom(bytes) {
        return encoding.decode(&bytes[bom_len..]).0;
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => Cow::Borrowed(text),
        Err(_) => WINDOWS_1252.decode(bytes).0,
    }
}

/// Konversi satu file dari disk.
pub fn convert_path(path: &Path, opts: &ConvertOptions) -> Result<ConvertedDocument> {
    if !path.is_file() {
        return Err(MarkdoitError::NotFound(path.to_path_buf()));
    }
    let format = SourceFormat::from_path(path).ok_or_else(|| {
        MarkdoitError::UnsupportedFormat(
            path.extension()
                .and_then(|e| e.to_str())
                .unwrap_or("<tanpa ekstensi>")
                .to_string(),
        )
    })?;
    let bytes = fs::read(path).map_err(|source| MarkdoitError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    convert_bytes(&bytes, path, format, opts)
}

/// Konversi dari memori (dipakai GUI/CLI/test tanpa menyentuh disk input).
pub fn convert_bytes(
    bytes: &[u8],
    path: &Path,
    format: SourceFormat,
    opts: &ConvertOptions,
) -> Result<ConvertedDocument> {
    let source_file = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("dokumen")
        .to_string();
    let fallback_title = path
        .file_stem()
        .and_then(|n| n.to_str())
        .unwrap_or("Dokumen")
        .to_string();

    check_archive_limits(bytes, format, &source_file)?;

    let raw = match format {
        SourceFormat::Pdf => pdf::convert(bytes, &source_file, opts)?,
        SourceFormat::Epub => epub_doc::convert(bytes, &source_file)?,
        SourceFormat::Docx => docx::convert(bytes, &source_file)?,
        SourceFormat::Pptx => pptx::convert(bytes, &source_file)?,
        SourceFormat::Xlsx | SourceFormat::Xls | SourceFormat::Ods => {
            spreadsheet::convert(bytes, &source_file, format)?
        }
        SourceFormat::Csv => csv_doc::convert(bytes, &source_file)?,
        SourceFormat::Html => html::convert(bytes, &source_file)?,
        SourceFormat::Txt | SourceFormat::Md => text_doc::convert(bytes)?,
        SourceFormat::Json | SourceFormat::Jsonl => json_doc::convert(bytes, &source_file, format)?,
        SourceFormat::Xml => xml_doc::convert(bytes)?,
        SourceFormat::Srt | SourceFormat::Vtt => subtitle::convert(bytes, format)?,
        SourceFormat::Image => image::convert(bytes, &source_file)?,
    };

    let title = opts
        .title
        .clone()
        .or_else(|| raw.title.clone())
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .unwrap_or(fallback_title);

    let source_sha256 = sha256_hex(bytes);
    let converted_at = conversion_timestamp(opts.timestamp.as_deref());
    assemble(
        raw,
        title,
        source_file,
        format,
        converted_at,
        &source_sha256,
        opts,
    )
}

#[allow(clippy::too_many_arguments)]
fn assemble(
    mut raw: RawDocument,
    title: String,
    source_file: String,
    format: SourceFormat,
    converted_at: String,
    source_sha256: &str,
    opts: &ConvertOptions,
) -> Result<ConvertedDocument> {
    raw.body = markdown::trim_blank_edges(&markdown::normalize_newlines(
        &markdown::normalize_text(&raw.body),
    ));
    if raw.body.trim().is_empty() {
        return Err(MarkdoitError::EmptyDocument { path: source_file });
    }

    let body = raw.body;
    let assets = raw.assets;
    let headings = toc::extract_headings(&body);
    let heading_count = headings.len();
    let word_count = toc::count_words(&body);
    let page_count = raw.page_count;
    let ocr_pages = raw.ocr_pages;
    let empty_pages = raw.empty_pages;
    let ocr_engine = raw.ocr_engine.as_deref();

    let mut out = String::new();
    if opts.frontmatter {
        out.push_str(
            &Frontmatter {
                title: &title,
                source_file: &source_file,
                source_format: format.label(),
                converted_at: &converted_at,
                total_headings: heading_count,
                word_count,
                source_sha256: Some(source_sha256),
                extractor_version: Some(env!("CARGO_PKG_VERSION")),
                extraction: page_count.map(|_| raw.extraction.as_str()),
                page_count,
                ocr_pages: (ocr_pages > 0).then_some(ocr_pages),
                ocr_engine,
                empty_pages: (empty_pages > 0).then_some(empty_pages),
            }
            .render(),
        );
        out.push('\n');
    }

    if opts.toc {
        out.push_str("# Peta Baca\n\n");
        let toc_block = toc::build_toc(&headings);
        if toc_block.is_empty() {
            out.push_str("_Tidak ada heading level 1-4 yang terdeteksi._\n\n");
        } else {
            out.push_str(&toc_block);
            out.push('\n');
        }
        out.push_str("---\n\n");
    }

    out.push_str(&body);

    Ok(ConvertedDocument {
        title,
        source_file,
        source_format: format,
        converted_at,
        body,
        markdown: out,
        assets,
        heading_count,
        word_count,
        ocr_pages,
        page_count,
        empty_pages,
    })
}

/// Timestamp konversi. Bisa dikunci lewat opsi eksplisit atau `SOURCE_DATE_EPOCH`
/// agar output dapat direproduksi byte-per-byte.
fn conversion_timestamp(explicit: Option<&str>) -> String {
    if let Some(value) = explicit {
        return value.to_string();
    }
    if let Ok(raw) = std::env::var("SOURCE_DATE_EPOCH") {
        if let Ok(seconds) = raw.trim().parse::<i64>() {
            if let Some(dt) = chrono::DateTime::from_timestamp(seconds, 0) {
                return dt.format("%Y-%m-%d %H:%M:%S").to_string();
            }
        }
    }
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn check_archive_limits(bytes: &[u8], format: SourceFormat, path_label: &str) -> Result<()> {
    if !matches!(
        format,
        SourceFormat::Docx
            | SourceFormat::Pptx
            | SourceFormat::Epub
            | SourceFormat::Xlsx
            | SourceFormat::Ods
    ) {
        return Ok(());
    }
    check_archive_limits_with(
        bytes,
        format,
        path_label,
        MAX_ARCHIVE_ENTRY_BYTES,
        MAX_ARCHIVE_TOTAL_BYTES,
    )
}

fn check_archive_limits_with(
    bytes: &[u8],
    format: SourceFormat,
    path_label: &str,
    max_entry: u64,
    max_total: u64,
) -> Result<()> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|err| {
        MarkdoitError::parse(
            format.label(),
            path_label,
            format!("arsip ZIP tidak valid: {err}"),
        )
    })?;
    let mut total = 0u64;
    for index in 0..archive.len() {
        let entry = archive.by_index_raw(index).map_err(|err| {
            MarkdoitError::parse(
                format.label(),
                path_label,
                format!("entry ZIP rusak: {err}"),
            )
        })?;
        let size = entry.size();
        if size > max_entry {
            let name = entry
                .name()
                .map(|name| name.into_owned())
                .unwrap_or_else(|_| "<tanpa nama>".to_string());
            return Err(MarkdoitError::parse(
                format.label(),
                path_label,
                format!(
                    "entry '{name}' berukuran {size} byte, melebihi batas keamanan {max_entry} byte"
                ),
            ));
        }
        total = total.saturating_add(size);
        if total > max_total {
            return Err(MarkdoitError::parse(
                format.label(),
                path_label,
                format!("total isi arsip melebihi batas keamanan {max_total} byte"),
            ));
        }
    }
    Ok(())
}

/// Konversi batch paralel (rayon). Callback dipanggil setiap satu file selesai.
///
/// Urutan laporan mengikuti urutan input; nama output unik dihitung lebih dulu
/// agar hasil deterministik meski konversi berjalan paralel.
pub fn convert_batch<F>(
    inputs: &[PathBuf],
    output_dir: Option<&Path>,
    opts: &ConvertOptions,
    policy: OutputPolicy,
    on_done: F,
) -> Vec<ConvertReport>
where
    F: Fn(&ConvertReport) + Send + Sync,
{
    let planned = plan_output_paths(inputs, output_dir, policy);

    inputs
        .par_iter()
        .zip(planned.par_iter())
        .map(|(input, output)| {
            let report = convert_one_to_file(input, output, opts, policy);
            on_done(&report);
            report
        })
        .collect()
}

/// Hitung nama output unik untuk sekumpulan input tanpa menulis file.
///
/// Dipakai `convert_batch` dan mode `--dry-run` CLI. Urutan hasil sama dengan
/// urutan input; benturan nama diberi sufiks `-2`, `-3`, dst. kecuali kebijakan
/// `FailIfExists`.
pub fn plan_output_paths(
    inputs: &[PathBuf],
    output_dir: Option<&Path>,
    policy: OutputPolicy,
) -> Vec<PathBuf> {
    // Path input dianggap sudah dipakai: konversi .md ke .md di folder yang sama
    // tidak boleh menimpa file sumbernya sendiri.
    let mut used: HashSet<String> = inputs.iter().map(|input| path_key(input)).collect();
    inputs
        .iter()
        .map(|input| {
            let dir = output_dir
                .map(Path::to_path_buf)
                .or_else(|| input.parent().map(Path::to_path_buf))
                .unwrap_or_else(|| PathBuf::from("."));
            let stem = input
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("dokumen");
            let mut candidate = dir.join(format!("{stem}.md"));
            if policy != OutputPolicy::FailIfExists {
                let mut index = 2;
                while used.contains(&path_key(&candidate)) {
                    candidate = dir.join(format!("{stem}-{index}.md"));
                    index += 1;
                }
                used.insert(path_key(&candidate));
            }
            candidate
        })
        .collect()
}

fn path_key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

fn convert_one_to_file(
    input: &Path,
    planned_output: &Path,
    opts: &ConvertOptions,
    policy: OutputPolicy,
) -> ConvertReport {
    let format = SourceFormat::from_path(input);
    if opts.cancelled() {
        return error_report(input, format, MarkdoitError::Cancelled);
    }
    let conversion = catch_unwind(AssertUnwindSafe(|| convert_path(input, opts)));
    match conversion {
        Ok(Ok(doc)) => match write_converted(&doc, planned_output, policy) {
            Ok(output) => ConvertReport {
                input_path: input.display().to_string(),
                output_path: Some(output.display().to_string()),
                source_format: doc.source_format.label().to_string(),
                title: doc.title,
                headings: doc.heading_count,
                words: doc.word_count,
                ocr_pages: doc.ocr_pages,
                empty_pages: doc.empty_pages,
                ok: true,
                error: None,
            },
            Err(err) => error_report(input, format, err),
        },
        Ok(Err(err)) => error_report(input, format, err),
        Err(payload) => error_report(
            input,
            format,
            MarkdoitError::Other(format!(
                "panic saat memproses file: {}",
                panic_message(payload.as_ref())
            )),
        ),
    }
}

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_string()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "panic tanpa pesan".to_string()
    }
}

/// Tulis Markdown + aset pendukung ke disk.
///
/// Semua path aset divalidasi relatif dan tidak boleh keluar dari folder output.
pub fn write_converted(
    doc: &ConvertedDocument,
    planned_output: &Path,
    policy: OutputPolicy,
) -> Result<PathBuf> {
    let output = resolve_output_path(planned_output, policy)?;
    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|source| MarkdoitError::Write {
                path: parent.to_path_buf(),
                source,
            })?;
        }
    }
    fs::write(&output, doc.markdown.as_bytes()).map_err(|source| MarkdoitError::Write {
        path: output.clone(),
        source,
    })?;
    write_assets(&output, &doc.assets)?;
    Ok(output)
}

fn resolve_output_path(planned: &Path, policy: OutputPolicy) -> Result<PathBuf> {
    match policy {
        OutputPolicy::Overwrite => Ok(planned.to_path_buf()),
        OutputPolicy::FailIfExists => {
            if planned.exists() {
                Err(MarkdoitError::OutputExists(planned.to_path_buf()))
            } else {
                Ok(planned.to_path_buf())
            }
        }
        OutputPolicy::UniqueSuffix => {
            if !planned.exists() {
                return Ok(planned.to_path_buf());
            }
            let stem = planned
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("dokumen");
            let parent = planned.parent().unwrap_or_else(|| Path::new("."));
            let mut index = 1;
            loop {
                let candidate = parent.join(format!("{stem}-{index}.md"));
                if !candidate.exists() {
                    return Ok(candidate);
                }
                index += 1;
            }
        }
    }
}

fn write_assets(markdown_path: &Path, assets: &[Asset]) -> Result<()> {
    if assets.is_empty() {
        return Ok(());
    }
    let base = markdown_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));

    for asset in assets {
        let relative = Path::new(&asset.relative_path);
        let unsafe_path = relative.is_absolute()
            || relative.components().any(|component| {
                matches!(
                    component,
                    Component::ParentDir | Component::RootDir | Component::Prefix(_)
                )
            });
        if unsafe_path {
            return Err(MarkdoitError::Other(format!(
                "Path aset tidak aman: {}",
                asset.relative_path
            )));
        }
        let target = base.join(relative);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|source| MarkdoitError::Write {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        fs::write(&target, &asset.bytes).map_err(|source| MarkdoitError::Write {
            path: target,
            source,
        })?;
    }
    Ok(())
}

fn error_report(input: &Path, format: Option<SourceFormat>, err: MarkdoitError) -> ConvertReport {
    ConvertReport {
        input_path: input.display().to_string(),
        output_path: None,
        source_format: format.map(|f| f.label().to_string()).unwrap_or_default(),
        title: String::new(),
        headings: 0,
        words: 0,
        ocr_pages: 0,
        empty_pages: 0,
        ok: false,
        error: Some(err.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn sha256_matches_known_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn archive_limits_reject_oversized_entries() {
        let mut buffer = std::io::Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buffer);
            zip.start_file("big.txt", zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(&[0u8; 1024]).unwrap();
            zip.finish().unwrap();
        }
        let bytes = buffer.into_inner();
        let error = check_archive_limits_with(&bytes, SourceFormat::Docx, "x.docx", 100, 10_000)
            .unwrap_err();
        assert!(error.to_string().contains("melebihi batas keamanan"));

        let error = check_archive_limits_with(&bytes, SourceFormat::Docx, "x.docx", 10_000, 100)
            .unwrap_err();
        assert!(error.to_string().contains("total isi arsip"));
    }

    #[test]
    fn archive_limits_accept_normal_archive() {
        let mut buffer = std::io::Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buffer);
            zip.start_file("a.txt", zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"halo").unwrap();
            zip.finish().unwrap();
        }
        let bytes = buffer.into_inner();
        check_archive_limits_with(&bytes, SourceFormat::Docx, "x.docx", 1024, 4096).unwrap();
    }

    #[test]
    fn decode_text_handles_bom_and_windows_1252() {
        assert!(decode_text(b"\xEF\xBB\xBFa,b\n1,2\n").starts_with("a,b"));
        assert_eq!(decode_text(b"kopi \x8010"), "kopi €10");
        assert_eq!(decode_text("halo".as_bytes()), "halo");
    }
}
