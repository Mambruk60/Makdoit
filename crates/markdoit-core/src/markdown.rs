//! Utilitas Markdown bersama untuk semua extractor.

use std::borrow::Cow;
use std::sync::OnceLock;

use encoding_rs::WINDOWS_1252;

/// Seragamkan CRLF/CR menjadi LF tanpa menyentuh karakter lain.
pub fn normalize_newlines(input: &str) -> String {
    input.replace("\r\n", "\n").replace('\r', "\n")
}

/// Buang baris kosong di awal/akhir serta pastikan tepat satu newline di akhir.
pub fn trim_blank_edges(input: &str) -> String {
    let mut out = input.trim_matches('\n').to_string();
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

/// Normalisasi teks hasil ekstraksi: perbaiki mojibake yang jelas, ganti
/// ligatur tipografi, lalu buang karakter zero-width yang tidak bermakna.
/// Urutannya mojibake -> ligatur -> zero-width.
pub fn normalize_text(input: &str) -> String {
    let repaired = repair_mojibake(input);
    let mut out = String::with_capacity(repaired.len());
    for ch in repaired.chars() {
        match ch {
            '\u{FB00}' => out.push_str("ff"),
            '\u{FB01}' => out.push_str("fi"),
            '\u{FB02}' => out.push_str("fl"),
            '\u{FB03}' => out.push_str("ffi"),
            '\u{FB04}' => out.push_str("ffl"),
            '\u{FB05}' | '\u{FB06}' => out.push_str("st"),
            // Zero-width yang tidak membawa makna. ZWNJ/ZWJ (U+200C/U+200D)
            // sengaja dipertahankan karena bermakna di beberapa aksara.
            '\u{200B}' | '\u{2060}' | '\u{FEFF}' | '\u{00AD}' => {}
            _ => out.push(ch),
        }
    }
    out
}

/// Perbaiki mojibake khas "UTF-8 yang terbaca sebagai Windows-1252"
/// (`Ã©`, `â€œ`, ...) hanya bila hasilnya jelas: teks memuat penanda khas,
/// re-encode ke Windows-1252 lalu decode UTF-8 berhasil, dan jumlah U+FFFD
/// tidak bertambah. Selain itu teks dibiarkan apa adanya.
fn repair_mojibake(input: &str) -> Cow<'_, str> {
    if !(input.contains('Ã') || input.contains('Â') || input.contains("â€")) {
        return Cow::Borrowed(input);
    }
    let Some(bytes) = encode_windows_1252(input) else {
        return Cow::Borrowed(input);
    };
    let Ok(decoded) = std::str::from_utf8(&bytes) else {
        return Cow::Borrowed(input);
    };
    if decoded.matches('\u{FFFD}').count() > input.matches('\u{FFFD}').count() {
        return Cow::Borrowed(input);
    }
    Cow::Owned(decoded.to_string())
}

/// Tabel balik Windows-1252 (karakter -> byte), dibangun sekali per proses
/// lalu diurutkan berdasarkan karakter agar pencarian memakai binary search.
fn windows_1252_reverse() -> &'static [(char, u8)] {
    static TABLE: OnceLock<Vec<(char, u8)>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table: Vec<(char, u8)> = Vec::with_capacity(256);
        for byte in 0u8..=255 {
            let single = [byte];
            let decoded = WINDOWS_1252.decode(&single).0;
            let mut chars = decoded.chars();
            if let (Some(ch), None) = (chars.next(), chars.next()) {
                if ch != '\u{FFFD}' {
                    table.push((ch, byte));
                }
            }
        }
        table.sort_unstable_by_key(|(ch, _)| *ch);
        table
    })
}

/// Encode ke Windows-1252; `None` bila ada karakter yang tidak terwakili.
fn encode_windows_1252(input: &str) -> Option<Vec<u8>> {
    let table = windows_1252_reverse();
    input
        .chars()
        .map(|ch| {
            table
                .binary_search_by_key(&ch, |(known, _)| *known)
                .ok()
                .map(|index| table[index].1)
        })
        .collect()
}

/// Escape isi sel tabel: pipa dan newline tidak boleh merusak struktur tabel.
pub fn escape_table_cell(cell: &str) -> String {
    let normalized = normalize_newlines(cell);
    let mut out = String::with_capacity(normalized.len());
    for ch in normalized.chars() {
        match ch {
            '|' => out.push_str("\\|"),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("<br>"),
            _ => out.push(ch),
        }
    }
    out.trim().to_string()
}

/// Render tabel Markdown presisi dari baris-baris sel mentah.
pub fn render_table(rows: &[Vec<String>]) -> String {
    if rows.is_empty() {
        return String::new();
    }
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0).max(1);
    let mut out = String::new();

    let render_row = |row: &Vec<String>, out: &mut String| {
        out.push('|');
        for idx in 0..cols {
            let cell = row.get(idx).map(String::as_str).unwrap_or("");
            out.push(' ');
            out.push_str(&escape_table_cell(cell));
            out.push_str(" |");
        }
        out.push('\n');
    };

    render_row(&rows[0], &mut out);
    out.push('|');
    for _ in 0..cols {
        out.push_str(" --- |");
    }
    out.push('\n');
    for row in &rows[1..] {
        render_row(row, &mut out);
    }
    out
}

/// Escape karakter inline yang bisa mengubah struktur Markdown saat teks
/// ditempel apa adanya (mis. `*`, `_`, backtick, kurung siku).
pub fn escape_inline(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\\' | '*' | '_' | '`' | '[' | ']' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

/// Judul level Markdown.
pub fn heading(level: u8, text: &str) -> String {
    format!("{} {}", "#".repeat(level.clamp(1, 6) as usize), text.trim())
}

/// Bungkus teks dalam fenced code block. Panjang pagar mengikuti deretan
/// backtick terpanjang di dalam konten agar isi tidak memecah blok.
/// Konten kosong menghasilkan string kosong, sehingga pemanggil melaporkannya
/// sebagai dokumen tanpa konten.
pub fn fenced_block(content: &str, language: &str) -> String {
    if content.trim().is_empty() {
        return String::new();
    }
    let mut longest = 0usize;
    let mut run = 0usize;
    for ch in content.chars() {
        if ch == '`' {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    let fence = "`".repeat((longest + 1).max(3));
    let body = content.trim_end_matches('\n');
    format!("{fence}{language}\n{body}\n{fence}\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_pads_ragged_rows_and_escapes_pipes() {
        let rows = vec![
            vec!["Nama".into(), "Nilai".into()],
            vec!["a|b".into()],
            vec!["baris\nbaru".into(), "2".into(), "ekstra".into()],
        ];
        let table = render_table(&rows);
        assert!(table.contains("| a\\|b |  |"));
        assert!(table.contains("| baris<br>baru | 2 | ekstra |"));
    }

    #[test]
    fn inline_escape_keeps_text_visible() {
        assert_eq!(escape_inline("a*b_c"), "a\\*b\\_c");
    }

    #[test]
    fn fence_outgrows_backticks_inside_content() {
        let block = fenced_block("kode ``` di dalam", "json");
        assert!(block.starts_with("````json\n"));
        assert!(block.ends_with("\n````\n"));
        assert_eq!(fenced_block("biasa", "xml"), "```xml\nbiasa\n```\n");
        assert_eq!(fenced_block("  \n", "xml"), "");
    }

    #[test]
    fn normalize_text_expands_ligatures_and_drops_zero_width() {
        assert_eq!(
            normalize_text("ﬀﬃﬄﬁﬂﬅﬆ"),
            "ffffifflfiflstst" // ff + ffi + ffl + fi + fl + st + st
        );
        // U+200B, U+2060, U+FEFF, U+00AD dibuang.
        assert_eq!(
            normalize_text("a\u{200B}b\u{2060}c\u{FEFF}d\u{00AD}e"),
            "abcde"
        );
        // ZWNJ/ZWJ bermakna di beberapa aksara: harus dipertahankan.
        assert_eq!(normalize_text("a\u{200C}b\u{200D}c"), "a\u{200C}b\u{200D}c");
    }

    #[test]
    fn normalize_text_repairs_real_mojibake() {
        // E2 80 9C/E2 80 9D di windows-1252 terbaca sebagai â€œ/â€.
        assert_eq!(normalize_text("â€œhaloâ€\u{9d}"), "“halo”");
        assert_eq!(normalize_text("Â£"), "£");
        assert_eq!(normalize_text("Ã©"), "é");
    }

    #[test]
    fn normalize_text_leaves_genuine_text_alone() {
        // "Ã" sah sebagai huruf Portugis; re-decode bukan UTF-8 valid.
        assert_eq!(
            normalize_text("Ã adalah huruf Portugis."),
            "Ã adalah huruf Portugis."
        );
        assert_eq!(normalize_text("Teks biasa."), "Teks biasa.");
        assert_eq!(normalize_text(""), "");
    }
}
