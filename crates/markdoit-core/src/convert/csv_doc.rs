//! CSV -> tabel Markdown dengan deteksi delimiter dan encoding otomatis.

use crate::error::{MarkdoitError, Result};
use crate::markdown;

use super::{decode_text, RawDocument};

pub(super) fn convert(bytes: &[u8], path_label: &str) -> Result<RawDocument> {
    let text = decode_text(bytes);
    let delimiter = detect_delimiter(&text);
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(false)
        .flexible(true)
        .from_reader(text.as_bytes());

    let mut rows: Vec<Vec<String>> = Vec::new();
    for record in reader.records() {
        let record =
            record.map_err(|err| MarkdoitError::parse("CSV", path_label, err.to_string()))?;
        rows.push(record.iter().map(ToString::to_string).collect());
    }

    Ok(RawDocument::new(None, markdown::render_table(&rows)))
}

/// Pilih delimiter dengan skor konsistensi jumlah kolom pada 20 record pertama.
pub(super) fn detect_delimiter(text: &str) -> u8 {
    const CANDIDATES: [u8; 4] = *b",;\t|";
    let mut best = (b',', 0usize);

    for candidate in CANDIDATES {
        let mut reader = csv::ReaderBuilder::new()
            .delimiter(candidate)
            .has_headers(false)
            .flexible(true)
            .from_reader(text.as_bytes());
        let mut counts = Vec::new();
        for record in reader.records().take(20) {
            match record {
                Ok(record) => counts.push(record.len()),
                Err(_) => break,
            }
        }
        if counts.is_empty() {
            continue;
        }
        let first = counts[0];
        if first <= 1 {
            continue;
        }
        let consistent = counts.iter().filter(|count| **count == first).count();
        let score = consistent * 100 + first;
        if score > best.1 {
            best = (candidate, score);
        }
    }

    best.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_semicolon_and_renders_table() {
        let text = "nama;nilai\nA;1\nB;2\n";
        assert_eq!(detect_delimiter(text), b';');
        let doc = convert(text.as_bytes(), "data.csv").unwrap();
        assert!(doc.body.contains("| nama | nilai |"));
        assert!(doc.body.contains("| A | 1 |"));
    }
}
