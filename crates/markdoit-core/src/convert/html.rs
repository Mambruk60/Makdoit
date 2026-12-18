//! HTML/HTM -> Markdown (htmd + scraper), dengan deteksi encoding lokal.

use std::borrow::Cow;
use std::sync::OnceLock;

use encoding_rs::{Encoding, UTF_8, WINDOWS_1252};
use regex::Regex;
use scraper::{Html, Selector};

use crate::error::{MarkdoitError, Result};

use super::RawDocument;

pub(super) fn convert(bytes: &[u8], path_label: &str) -> Result<RawDocument> {
    let html = decode_html(bytes);
    let (title, body_html) = parse_html_document(&html);
    let markdown = to_markdown(&body_html)
        .map_err(|err| MarkdoitError::parse("HTML", path_label, err.to_string()))?;
    let markdown = ensure_title_heading(markdown, title.as_deref());
    Ok(RawDocument::new(title, markdown))
}

/// Konversi HTML -> Markdown dengan gaya seragam (bullet `-`, heading ATX).
pub(super) fn to_markdown(html: &str) -> std::io::Result<String> {
    let mut options = htmd::options::Options::default();
    options.bullet_list_marker = htmd::options::BulletListMarker::Dash;
    options.ul_bullet_spacing = 1;
    htmd::HtmlToMarkdown::builder()
        .options(options)
        .build()
        .convert(html)
}

/// Ambil judul dokumen dan isi `<body>` sebagai HTML bersih.
pub(super) fn parse_html_document(html: &str) -> (Option<String>, String) {
    let document = Html::parse_document(html);
    let title = document_title(&document);
    let body_html = body_inner_html(&document, html);
    (title, body_html)
}

fn decode_html(bytes: &[u8]) -> Cow<'_, str> {
    if let Some((encoding, bom_len)) = Encoding::for_bom(bytes) {
        return encoding.decode(&bytes[bom_len..]).0;
    }
    if let Some(encoding) = sniff_meta_charset(bytes) {
        return encoding.decode(bytes).0;
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => Cow::Borrowed(text),
        Err(_) => WINDOWS_1252.decode(bytes).0,
    }
}

fn sniff_meta_charset(bytes: &[u8]) -> Option<&'static Encoding> {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(2048)]).to_ascii_lowercase();
    let index = head.find("charset=")?;
    let rest = &head[index + "charset=".len()..];
    let label: String = rest
        .trim_start_matches(['"', '\''])
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    if label.is_empty() {
        return None;
    }
    let encoding = Encoding::for_label(label.as_bytes())?;
    if encoding == UTF_8 {
        Some(UTF_8)
    } else {
        Some(encoding)
    }
}

fn document_title(document: &Html) -> Option<String> {
    for selector in ["title", "h1"] {
        let Ok(selector) = Selector::parse(selector) else {
            continue;
        };
        if let Some(element) = document.select(&selector).next() {
            let text = element.text().collect::<String>().trim().to_string();
            if !text.is_empty() {
                return Some(text);
            }
        }
    }
    None
}

fn body_inner_html(document: &Html, fallback: &str) -> String {
    let Ok(selector) = Selector::parse("body") else {
        return fallback.to_string();
    };
    document
        .select(&selector)
        .next()
        .map(|body| strip_script_style(&body.inner_html()))
        .unwrap_or_else(|| strip_script_style(fallback))
}

fn strip_script_style(html: &str) -> String {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"(?is)<(?:script|style)\b[^>]*>.*?</(?:script|style)\s*>")
            .expect("pola script/style valid")
    });
    re.replace_all(html, "").into_owned()
}

/// Tambahkan `# Judul` hanya bila hasil konversi belum punya heading sama sekali.
pub(super) fn ensure_title_heading(markdown: String, title: Option<&str>) -> String {
    let has_heading = markdown
        .lines()
        .any(|line| line.trim_start().starts_with('#'));
    match (has_heading, title) {
        (false, Some(title)) if !title.trim().is_empty() => {
            format!("# {}\n\n{}", title.trim(), markdown.trim_start())
        }
        _ => markdown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_semantic_html_and_keeps_text() {
        let html = b"<html><head><title>Laporan</title></head><body><h2>Bagian</h2><p>Halo <b>dunia</b>.</p><ul><li>satu</li><li>dua</li></ul></body></html>";
        let doc = convert(html, "contoh.html").unwrap();
        assert_eq!(doc.title.as_deref(), Some("Laporan"));
        assert!(doc.body.contains("## Bagian"));
        assert!(doc.body.contains("Halo **dunia**."));
        assert!(doc.body.contains("- satu"));
    }

    #[test]
    fn decodes_windows_1252() {
        let bytes = b"<p>Harga \x80 10</p>";
        let text = decode_html(bytes);
        assert!(text.contains('€'));
    }
}
