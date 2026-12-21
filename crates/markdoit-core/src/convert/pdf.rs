//! Ekstraksi teks PDF (pdf-extract) + OCR fallback + heuristik heading.
//!
//! Teks tidak pernah diringkas atau ditulis ulang. Lapisan teks asli dipakai
//! apa adanya; OCR hanya dipakai untuk halaman yang tidak punya teks (mode
//! `auto`) atau seluruh halaman bila diminta (`force`).

use std::collections::{HashMap, HashSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::OnceLock;

use regex::Regex;

use crate::error::{MarkdoitError, Result};
use crate::markdown;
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
    // 4. Buang header/footer dan nomor halaman yang berulang di tepi halaman.
    strip_repeated_margins(&mut pages);
    let page_count = pages.len();
    // Audit truncation: halaman yang tetap kosong setelah ekstraksi + OCR.
    let empty_pages = count_empty_pages(&pages);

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
    document.empty_pages = empty_pages;
    document.ocr_engine = ocr_engine;
    document.extraction = extraction;
    Ok(document)
}

/// Hitung halaman kosong setelah normalisasi teks, sehingga halaman yang hanya
/// berisi zero-width ikut terhitung kosong. Isi halaman yang dikeluarkan tidak
/// diubah.
fn count_empty_pages(pages: &[String]) -> usize {
    pages
        .iter()
        .filter(|page| markdown::normalize_text(page).trim().is_empty())
        .count()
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

/// Zona tepi halaman tempat header/footer bisa muncul.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum MarginZone {
    Top,
    Bottom,
}

/// Buang header/footer dan nomor halaman yang berulang di zona tepi.
///
/// Kandidat hanya 2 baris non-kosong pertama dan 2 terakhir tiap halaman;
/// baris tengah tidak pernah tersentuh. Sebuah baris dibuang bila signature-nya
/// muncul di cukup banyak halaman berbeda pada zona yang sama. Satu kemunculan
/// per signature per zona selalu dipertahankan (yang pertama, yaitu halaman
/// paling awal), agar heading asli yang juga dipakai sebagai running header
/// tidak ikut terhapus. Halaman tidak pernah dikosongkan: bila semua barisnya
/// terbuang, halaman asli dipertahankan.
///
/// Mengembalikan jumlah baris yang dibuang.
fn strip_repeated_margins(pages: &mut [String]) -> usize {
    if pages.len() < 3 {
        return 0;
    }
    let threshold = margin_threshold(pages.len());

    // Signature tiap baris non-kosong, bersama indeks baris aslinya.
    let signatures: Vec<Vec<(usize, String)>> = pages
        .iter()
        .map(|page| {
            page.lines()
                .enumerate()
                .filter(|(_, line)| !line.trim().is_empty())
                .map(|(index, line)| (index, margin_signature(line)))
                .collect()
        })
        .collect();

    // Halaman berbeda tempat signature muncul, dipisah per zona.
    let mut seen: HashMap<MarginZone, HashMap<String, HashSet<usize>>> = HashMap::new();
    for (page_index, lines) in signatures.iter().enumerate() {
        for (_, zone, signature) in margin_candidates(lines) {
            seen.entry(zone)
                .or_default()
                .entry(signature.to_string())
                .or_default()
                .insert(page_index);
        }
    }

    let mut removed = 0;
    // Satu kemunculan per signature per zona dipertahankan: kemunculan
    // pertama pada halaman paling awal bisa jadi heading asli, bukan margin.
    let mut preserved: HashSet<(MarginZone, String)> = HashSet::new();
    for (page_index, page) in pages.iter_mut().enumerate() {
        let mut drop: HashSet<usize> = HashSet::new();
        for (line_index, zone, signature) in margin_candidates(&signatures[page_index]) {
            let repeated = seen
                .get(&zone)
                .and_then(|by_signature| by_signature.get(signature))
                .is_some_and(|pages_seen| pages_seen.len() >= threshold);
            if !repeated {
                continue;
            }
            if preserved.insert((zone, signature.to_string())) {
                continue;
            }
            drop.insert(line_index);
        }
        if drop.is_empty() {
            continue;
        }
        let kept: Vec<&str> = page
            .lines()
            .enumerate()
            .filter(|(index, _)| !drop.contains(index))
            .map(|(_, line)| line)
            .collect();
        if kept.iter().all(|line| line.trim().is_empty()) {
            continue;
        }
        *page = kept.join("\n");
        removed += drop.len();
    }
    removed
}

/// Baris kandidat zona tepi: (indeks baris, zona, signature).
///
/// Baris yang jatuh di kedua zona sekaligus (halaman sangat pendek) dianggap
/// isi tengah yang ambigu, jadi tidak pernah dibuang.
fn margin_candidates(lines: &[(usize, String)]) -> Vec<(usize, MarginZone, &str)> {
    let top_end = lines.len().min(2);
    let bottom_start = lines.len().saturating_sub(2);
    let mut candidates = Vec::new();
    for (position, (line_index, signature)) in lines.iter().enumerate() {
        let in_top = position < top_end;
        let in_bottom = position >= bottom_start;
        let zone = match (in_top, in_bottom) {
            (true, false) => MarginZone::Top,
            (false, true) => MarginZone::Bottom,
            _ => continue,
        };
        candidates.push((*line_index, zone, signature.as_str()));
    }
    candidates
}

/// Ambang kemunculan: minimal 3 halaman atau 30% dari jumlah halaman.
fn margin_threshold(page_count: usize) -> usize {
    (page_count * 3).div_ceil(10).max(3)
}

/// Signature baris margin: trim, lowercase, deret digit -> `#`, spasi rapat.
/// Nomor halaman murni (angka desimal atau angka romawi) memakai satu kelas
/// yang sama, `__nomor__`, sehingga `12`, `iv`, dan `xiv` dianggap setara.
fn margin_signature(line: &str) -> String {
    let normalized = line.trim().to_lowercase();
    let collapsed = normalized.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return String::new();
    }
    if is_page_number(&collapsed) {
        return "__nomor__".to_string();
    }
    let mut signature = String::with_capacity(collapsed.len());
    let mut in_digits = false;
    for c in collapsed.chars() {
        if c.is_ascii_digit() {
            if !in_digits {
                signature.push('#');
                in_digits = true;
            }
        } else {
            in_digits = false;
            signature.push(c);
        }
    }
    signature
}

/// Baris yang seluruhnya angka desimal atau angka romawi.
fn is_page_number(line: &str) -> bool {
    if !line.is_empty() && line.chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    static ROMAN: OnceLock<Regex> = OnceLock::new();
    let roman = ROMAN.get_or_init(|| {
        Regex::new(r"^m{0,4}(cm|cd|d?c{0,3})(xc|xl|l?x{0,3})(ix|iv|v?i{0,3})$")
            .expect("pola angka romawi valid")
    });
    line.chars()
        .any(|c| matches!(c, 'i' | 'v' | 'x' | 'l' | 'c' | 'd' | 'm'))
        && roman.is_match(line)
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

    #[test]
    fn strips_repeated_headers_and_page_numbers() {
        let mut pages: Vec<String> = (1..=5)
            .map(|n| format!("LAPORAN TAHUNAN\nIsi halaman {n}.\n{n}"))
            .collect();
        let removed = strip_repeated_margins(&mut pages);
        assert_eq!(removed, 8, "header dan footer halaman 2-5");
        // Kemunculan pertama (halaman 1) per signature per zona dipertahankan.
        assert_eq!(pages[0], "LAPORAN TAHUNAN\nIsi halaman 1.\n1");
        for (index, page) in pages.iter().enumerate().skip(1) {
            assert_eq!(page, &format!("Isi halaman {}.", index + 1));
        }
    }

    #[test]
    fn keeps_first_page_occurrence_of_running_heading() {
        // Heading asli halaman pertama juga dipakai sebagai running header di
        // halaman berikutnya: kemunculan pertama tidak boleh ikut terhapus.
        let mut pages = vec![
            "BAB SATU\nIsi pembuka.\nCatatan alpha".to_string(),
            "BAB SATU\nIsi kedua.\nCatatan beta".to_string(),
            "BAB SATU\nIsi ketiga.\nCatatan gamma".to_string(),
        ];
        strip_repeated_margins(&mut pages);
        assert_eq!(pages[0], "BAB SATU\nIsi pembuka.\nCatatan alpha");
        assert_eq!(pages[1], "Isi kedua.\nCatatan beta");
        assert_eq!(pages[2], "Isi ketiga.\nCatatan gamma");
    }

    #[test]
    fn roman_and_mixed_page_number_signatures() {
        // Nomor halaman murni desimal dan romawi dianggap satu kelas.
        assert_eq!(margin_signature("12"), "__nomor__");
        assert_eq!(margin_signature("xiv"), "__nomor__");
        // Baris campuran: deret digit dinormalisasi, label dan angka romawi tetap.
        assert_eq!(margin_signature("Halaman iv dari 20"), "halaman iv dari #");
        assert_eq!(
            margin_signature("Halaman iv dari 21"),
            margin_signature("Halaman iv dari 20")
        );
    }

    #[test]
    fn keeps_repeated_middle_lines() {
        // Baris tengah yang berulang (mis. judul bab) tidak pernah dibuang.
        let mut pages: Vec<String> = (1..=5)
            .map(|n| format!("Pembuka {n}\nJUDUL TENGAH BERULANG\nPenutup {n}"))
            .collect();
        strip_repeated_margins(&mut pages);
        for page in &pages {
            assert!(page.contains("JUDUL TENGAH BERULANG"), "halaman: {page}");
        }
    }

    #[test]
    fn zero_width_only_page_counts_as_empty() {
        let pages = vec![
            "Teks asli".to_string(),
            "\u{200B}\u{FEFF}".to_string(),
            String::new(),
        ];
        assert_eq!(count_empty_pages(&pages), 2);
        assert_eq!(count_empty_pages(&pages[..1]), 0);
    }

    #[test]
    fn keeps_unique_edge_lines() {
        let mut pages = vec![
            "Judul Sekali Saja\nIsi A.\n1".to_string(),
            "Header Umum\nIsi B.\n2".to_string(),
            "Header Umum\nIsi C.\n3".to_string(),
        ];
        strip_repeated_margins(&mut pages);
        assert!(pages[0].contains("Judul Sekali Saja"));
        assert!(pages[1].contains("Header Umum"));
        assert!(pages[0].contains("Isi A."));
    }

    #[test]
    fn never_empties_page_with_only_repeated_lines() {
        let mut pages = vec!["LAPORAN\n12\nSEKRETARIAT\n13".to_string(); 3];
        let original = pages.clone();
        strip_repeated_margins(&mut pages);
        assert_eq!(pages, original, "halaman kosong dikembalikan ke aslinya");
        assert!(pages.iter().all(|page| !page.trim().is_empty()));
    }
}
