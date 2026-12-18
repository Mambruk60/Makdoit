//! Utilitas Markdown bersama untuk semua extractor.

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
}
