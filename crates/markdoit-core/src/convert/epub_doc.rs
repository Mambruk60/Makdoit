//! EPUB -> Markdown per bab mengikuti urutan spine (epub + scraper + htmd).

use std::io::Cursor;

use epub::doc::EpubDoc;

use crate::error::{MarkdoitError, Result};

use super::html;
use super::RawDocument;

pub(super) fn convert(bytes: &[u8], path_label: &str) -> Result<RawDocument> {
    let mut doc = EpubDoc::from_reader(Cursor::new(bytes))
        .map_err(|err| MarkdoitError::parse("EPUB", path_label, err.to_string()))?;

    let title = doc.get_title().filter(|t| !t.trim().is_empty());
    let spine: Vec<(String, bool)> = doc
        .spine
        .iter()
        .map(|item| (item.idref.clone(), item.linear))
        .collect();

    let mut body = String::new();
    for (id, linear) in spine {
        if !linear {
            continue;
        }
        let mime = doc.get_resource_mime(&id).unwrap_or_default();
        if !(mime.contains("html") || mime.contains("xml")) {
            continue;
        }
        let Some((content, _mime)) = doc.get_resource_str(&id) else {
            continue;
        };

        let (chapter_title, body_html) = html::parse_html_document(&content);
        let markdown = html::to_markdown(&body_html)
            .map_err(|err| MarkdoitError::parse("EPUB", path_label, err.to_string()))?;
        let markdown = html::ensure_title_heading(markdown, chapter_title.as_deref());
        let markdown = markdown.trim();
        if markdown.is_empty() {
            continue;
        }
        body.push_str(markdown);
        body.push_str("\n\n");
    }

    Ok(RawDocument::new(title, body))
}
