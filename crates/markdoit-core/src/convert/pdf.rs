//! Ekstraksi teks PDF (pdf-extract) + OCR fallback + heuristik heading.
//!
//! Teks tidak pernah diringkas atau ditulis ulang. Lapisan teks asli dipakai
//! apa adanya; OCR hanya dipakai untuk halaman yang tidak punya teks (mode
//! `auto`) atau seluruh halaman bila diminta (`force`).

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::OnceLock;

use regex::Regex;

use crate::error::{MarkdoitError, Result};
use crate::model::{ConvertOptions, OcrMode};

use super::ocr::{self, OcrOutput};
use super::{ExtractionMethod, RawDocument};

pub(super) fn convert(
    bytes: &[u8],
    path_label: &str,
    opts: &ConvertOptions,
) -> Result<RawDocument> {
    if opts.cancelled() {
        return Err(MarkdoitError::Cancelled);
    }
    let mut ocr_result: Option<OcrOutput> = None;

    // 1. Coba lapisan teks (termasuk PDF terenkripsi dengan password kosong).
    //    pdf-extract bisa panic pada PDF rusak; itu diperlakukan sama seperti
    //    kegagalan ekstraksi agar jalur OCR Windows tetap bisa menyelamatkan file.
    let extracted = catch_unwind(AssertUnwindSafe(|| extract_pdf_pages(bytes)))
        .unwrap_or_else(|_| Err("ekstraktor teks PDF gagal internal (panic)".to_string()));
    let mut pages = match extracted {
        Ok(pages) if !pages.is_empty() => pages,
        other => {
            let error = match other {
                Err(error) => error,
                Ok(_) => "tidak ada halaman yang terbaca dari lapisan teks".to_string(),
            };
            if opts.ocr == OcrMode::Off {
                return Err(MarkdoitError::parse("PDF", path_label, error));
            }
            // Dokumen rusak/terenkripsi/tanpa halaman: biarkan Windows
            // PdfDocument mencoba membuka dan merender semua halaman.
            let ocr = ocr::ocr_pages(bytes, None, opts.cancel.as_deref()).map_err(|ocr_error| {
                MarkdoitError::parse(
                    "PDF",
                    path_label,
                    format!("{error}; OCR juga gagal: {ocr_error}"),
                )
            })?;
            let empty_pages = vec![String::new(); ocr.page_count];
            ocr_result = Some(ocr);
            empty_pages
        }
    };

    // 2. OCR halaman yang belum punya teks.
    let pending = pending_ocr_pages(&pages, opts.ocr);
    if ocr_result.is_none() && !pending.is_empty() {
        match ocr::ocr_pages(bytes, Some(&pending), opts.cancel.as_deref()) {
            Ok(result) => ocr_result = Some(result),
            Err(error) => {
                if pages.iter().all(|page| page.trim().is_empty()) {
                    return Err(MarkdoitError::parse(
                        "PDF",
                        path_label,
                        format!("tidak ada teks pada PDF dan OCR gagal: {error}"),
                    ));
                }
                // Sebagian halaman punya teks: tetap konversi sisanya.
            }
        }
    }

    // 3. Gabungkan hasil OCR ke halaman yang tepat.
    let (ocr_pages, ocr_engine, extraction) = merge_ocr(&mut pages, ocr_result.as_ref(), opts.ocr);
    let page_count = pages.len();

    let mut body = String::new();
    let mut last_heading: Option<String> = None;
    for page in &pages {
        if opts.cancelled() {
            return Err(MarkdoitError::Cancelled);
        }
        let page_md = page_to_markdown(page, &mut last_heading);
        if page_md.trim().is_empty() {
            continue;
        }
        if !body.is_empty() {
            body.push('\n');
        }
        body.push_str(page_md.trim_end());
        body.push_str("\n\n");
    }

    let mut document = RawDocument::new(None, body);
    document.page_count = Some(page_count);
    document.ocr_pages = ocr_pages;
    document.ocr_engine = ocr_engine;
    document.extraction = extraction;
    Ok(document)
}

/// Ekstraksi teks per halaman; fallback password kosong untuk PDF terenkripsi.
fn extract_pdf_pages(bytes: &[u8]) -> std::result::Result<Vec<String>, String> {
    match pdf_extract::extract_text_from_mem_by_pages(bytes) {
        Ok(pages) => Ok(pages),
        Err(first_error) => {
            match pdf_extract::extract_text_from_mem_by_pages_encrypted(bytes, "") {
                Ok(pages) => Ok(pages),
                Err(_) => Err(first_error.to_string()),
            }
        }
    }
}

fn pending_ocr_pages(pages: &[String], mode: OcrMode) -> Vec<usize> {
    match mode {
        OcrMode::Off => Vec::new(),
        OcrMode::Auto => pages
            .iter()
            .enumerate()
            .filter(|(_, text)| text.trim().is_empty())
            .map(|(index, _)| index)
            .collect(),
        OcrMode::Force => (0..pages.len()).collect(),
    }
}

/// Terapkan hasil OCR. Mengembalikan (jumlah halaman ber-OCR, engine, metode).
fn merge_ocr(
    pages: &mut [String],
    ocr: Option<&OcrOutput>,
    mode: OcrMode,
) -> (usize, Option<String>, ExtractionMethod) {
    let Some(ocr) = ocr else {
        return (0, None, ExtractionMethod::Text);
    };

    let mut used = 0usize;
    let mut kept_text = 0usize;

    for (index, text) in &ocr.texts {
        if *index >= pages.len() || text.trim().is_empty() {
            continue;
        }
        let should_use = match mode {
            OcrMode::Force => true,
            _ => pages[*index].trim().is_empty(),
        };
        if should_use {
            pages[*index] = text.clone();
            used += 1;
        } else if !pages[*index].trim().is_empty() {
            kept_text += 1;
        }
    }

    // Halaman yang memang sudah punya teks dan tidak diganti OCR tetap dihitung.
    if used == 0 {
        return (0, Some(ocr.engine.clone()), ExtractionMethod::Text);
    }
    let extraction = if kept_text == 0 {
        ExtractionMethod::Ocr
    } else {
        ExtractionMethod::Mixed
    };
    (used, Some(ocr.engine.clone()), extraction)
}

fn page_to_markdown(page: &str, last_heading: &mut Option<String>) -> String {
    let mut out = String::new();
    let mut paragraph = String::new();

    for raw_line in page.lines() {
        let line = raw_line.trim_end();
        let trimmed = line.trim();

        if trimmed.is_empty() {
            flush_paragraph(&mut paragraph, &mut out);
            continue;
        }

        if let Some((heading, rest)) = split_numbered_caps_heading(trimmed) {
            flush_paragraph(&mut paragraph, &mut out);
            emit_heading(2, heading, last_heading, &mut out);
            if !rest.is_empty() {
                append_wrapped(&mut paragraph, rest);
            }
            continue;
        }

        if let Some(level) = detect_heading(trimmed) {
            flush_paragraph(&mut paragraph, &mut out);
            emit_heading(level, trimmed, last_heading, &mut out);
            continue;
        }

        if looks_like_list_item(trimmed) {
            flush_paragraph(&mut paragraph, &mut out);
            out.push_str(trimmed);
            out.push_str("\n\n");
            continue;
        }

        append_wrapped(&mut paragraph, trimmed);
    }

    flush_paragraph(&mut paragraph, &mut out);
    out
}

fn append_wrapped(paragraph: &mut String, line: &str) {
    if paragraph.is_empty() {
        paragraph.push_str(line);
        return;
    }
    // Sambung kata yang terpotong hyphen di akhir baris: "pem-\nbangunan".
    if paragraph.ends_with('-')
        && line
            .chars()
            .next()
            .is_some_and(|c| c.is_lowercase() || c.is_ascii_digit())
    {
        paragraph.pop();
        paragraph.push_str(line);
    } else {
        paragraph.push(' ');
        paragraph.push_str(line);
    }
}

fn flush_paragraph(paragraph: &mut String, out: &mut String) {
    let text = paragraph.trim();
    if !text.is_empty() {
        out.push_str(text);
        out.push_str("\n\n");
    }
    paragraph.clear();
}

fn emit_heading(level: u8, text: &str, last_heading: &mut Option<String>, out: &mut String) {
    let text = text.trim();
    if text.is_empty() || last_heading.as_deref() == Some(text) {
        return;
    }
    out.push_str(&"#".repeat(level as usize));
    out.push(' ');
    out.push_str(text);
    out.push_str("\n\n");
    *last_heading = Some(text.to_string());
}

/// Pisahkan heading bergaya OCR: `01 — AKAR SEJARAH Jejak Geopolitik ...`
/// menjadi (`01 — AKAR SEJARAH`, `Jejak Geopolitik ...`) tanpa membuang teks.
fn split_numbered_caps_heading(line: &str) -> Option<(&str, &str)> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"^\d{1,2}\s*[—–-]\s*[A-Z0-9][A-Z0-9&.'’/()\-]*(?:\s+[A-Z0-9&.'’/()\-]+)*")
            .expect("pola heading OCR valid")
    });
    let matched = re.find(line)?;
    let mut end = matched.end();

    // Regex bisa menelan huruf kapital pertama dari kata Title Case berikutnya
    // ("... SEJARAH Jejak" -> "... SEJARAH J"); kembalikan huruf itu ke isi.
    if line[end..].starts_with(|c: char| c.is_lowercase()) {
        end = line[..end].rfind(char::is_whitespace)?;
    }

    let heading = line[..end].trim_end();
    let rest = line[end..].trim_start();
    if heading.split_whitespace().count() < 3 {
        return None;
    }
    Some((heading, rest))
}

fn looks_like_list_item(line: &str) -> bool {
    let first = line.chars().next().unwrap_or(' ');
    if matches!(first, '•' | '‣' | '▪' | '◦' | '·' | '–' | '—') {
        return true;
    }
    static ORDERED: OnceLock<Regex> = OnceLock::new();
    ORDERED
        .get_or_init(|| Regex::new(r"^\d{1,3}[.)]\s+\S").expect("pola list valid"))
        .is_match(line)
}

fn detect_heading(line: &str) -> Option<u8> {
    let char_count = line.chars().count();
    if !(2..=120).contains(&char_count) {
        return None;
    }

    if chapter_regex().is_match(line) {
        return Some(1);
    }
    if section3_regex().is_match(line) {
        return Some(3);
    }
    if section2_regex().is_match(line) {
        return Some(2);
    }

    let letters: Vec<char> = line.chars().filter(|c| c.is_alphabetic()).collect();
    let all_caps = !letters.is_empty() && letters.iter().all(|c| c.is_uppercase());
    let words = line.split_whitespace().count();
    if all_caps
        && words <= 12
        && !line.ends_with('.')
        && !line.ends_with(',')
        && !line.ends_with(';')
    {
        return Some(2);
    }

    None
}

fn chapter_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)^(bab|bagian|chapter|part|section|pasal|sub\s*bab)\s+([ivxlcdm]+|\d+)\b")
            .expect("pola bab valid")
    })
}

fn section2_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\d{1,2}\.\d{1,2}\.?\s+\S").expect("pola 1.1 valid"))
}

fn section3_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\d{1,2}\.\d{1,2}\.\d{1,2}\.?\s+\S").expect("pola 1.1.1 valid"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mock_ocr(texts: Vec<(usize, &str)>) -> OcrOutput {
        OcrOutput {
            page_count: 2,
            engine: "mock-ocr/xx".to_string(),
            texts: texts
                .into_iter()
                .map(|(index, text)| (index, text.to_string()))
                .collect(),
        }
    }

    #[test]
    fn headings_detected_without_changing_text() {
        assert_eq!(detect_heading("BAB I PENDAHULUAN"), Some(1));
        assert_eq!(detect_heading("1.1 Latar Belakang"), Some(2));
        assert_eq!(detect_heading("1.1.2 Ruang Lingkup"), Some(3));
        assert_eq!(detect_heading("DAFTAR ISI"), Some(2));
        assert_eq!(detect_heading("Kalimat biasa yang panjang."), None);
    }

    #[test]
    fn wraps_lines_and_joins_hyphenation() {
        let mut p = String::new();
        append_wrapped(&mut p, "pem-");
        append_wrapped(&mut p, "bangunan");
        assert_eq!(p, "pembangunan");
    }

    #[test]
    fn splits_numbered_caps_prefix_without_losing_text() {
        let line = "01 — AKAR SEJARAH Jejak Geopolitik 1961- 1969";
        let (heading, rest) = split_numbered_caps_heading(line).unwrap();
        assert_eq!(heading, "01 — AKAR SEJARAH");
        assert_eq!(rest, "Jejak Geopolitik 1961- 1969");
        assert_eq!(format!("{heading} {rest}"), line);
    }

    #[test]
    fn numbered_title_case_line_is_not_a_heading() {
        assert!(split_numbered_caps_heading("1. Pendahuluan").is_none());
        assert!(split_numbered_caps_heading("1961 Deklarasi Papua Barat").is_none());
    }

    #[test]
    fn auto_ocr_only_fills_empty_pages() {
        let mut pages = vec!["Teks asli".to_string(), String::new()];
        let ocr = mock_ocr(vec![(0, "OCR nol"), (1, "OCR satu")]);
        let (used, engine, extraction) = merge_ocr(&mut pages, Some(&ocr), OcrMode::Auto);
        assert_eq!(pages, vec!["Teks asli", "OCR satu"]);
        assert_eq!(used, 1);
        assert_eq!(engine.as_deref(), Some("mock-ocr/xx"));
        assert_eq!(extraction, ExtractionMethod::Mixed);
    }

    #[test]
    fn force_ocr_replaces_text_layer() {
        let mut pages = vec!["Teks asli".to_string(), "Lain".to_string()];
        let ocr = mock_ocr(vec![(0, "OCR nol"), (1, "OCR satu")]);
        let (used, _, extraction) = merge_ocr(&mut pages, Some(&ocr), OcrMode::Force);
        assert_eq!(pages, vec!["OCR nol", "OCR satu"]);
        assert_eq!(used, 2);
        assert_eq!(extraction, ExtractionMethod::Ocr);
    }

    #[test]
    fn no_ocr_keeps_text_extraction() {
        let mut pages = vec!["Teks".to_string()];
        let (used, engine, extraction) = merge_ocr(&mut pages, None, OcrMode::Auto);
        assert_eq!(used, 0);
        assert!(engine.is_none());
        assert_eq!(extraction, ExtractionMethod::Text);
    }

    #[test]
    fn pending_pages_depend_on_mode() {
        let pages = vec!["Ada teks".to_string(), " ".to_string()];
        assert_eq!(pending_ocr_pages(&pages, OcrMode::Auto), vec![1]);
        assert_eq!(pending_ocr_pages(&pages, OcrMode::Force), vec![0, 1]);
        assert!(pending_ocr_pages(&pages, OcrMode::Off).is_empty());
    }
}
