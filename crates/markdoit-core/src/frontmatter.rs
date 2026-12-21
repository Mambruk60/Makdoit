//! YAML frontmatter deterministik (urutan field tetap).

pub struct Frontmatter<'a> {
    pub title: &'a str,
    pub source_file: &'a str,
    pub source_format: &'a str,
    pub converted_at: &'a str,
    pub total_headings: usize,
    pub word_count: usize,
    // Provenance tambahan (opsional, dirender setelah field wajib).
    pub source_sha256: Option<&'a str>,
    pub extractor_version: Option<&'a str>,
    pub extraction: Option<&'a str>,
    pub page_count: Option<usize>,
    pub ocr_pages: Option<usize>,
    pub ocr_engine: Option<&'a str>,
    pub empty_pages: Option<usize>,
}

impl Frontmatter<'_> {
    pub fn render(&self) -> String {
        let mut out = format!(
            "---\n\
             title: \"{}\"\n\
             source_file: \"{}\"\n\
             source_format: \"{}\"\n\
             converted_at: \"{}\"\n\
             total_headings: {}\n\
             word_count: {}\n",
            yaml_string(self.title),
            yaml_string(self.source_file),
            yaml_string(self.source_format),
            yaml_string(self.converted_at),
            self.total_headings,
            self.word_count,
        );

        if let Some(value) = self.source_sha256 {
            out.push_str(&format!("source_sha256: \"{}\"\n", yaml_string(value)));
        }
        if let Some(value) = self.extractor_version {
            out.push_str(&format!("extractor_version: \"{}\"\n", yaml_string(value)));
        }
        if let Some(value) = self.extraction {
            out.push_str(&format!("extraction: \"{}\"\n", yaml_string(value)));
        }
        if let Some(value) = self.page_count {
            out.push_str(&format!("page_count: {value}\n"));
        }
        if let Some(value) = self.ocr_pages {
            out.push_str(&format!("ocr_pages: {value}\n"));
        }
        if let Some(value) = self.ocr_engine {
            out.push_str(&format!("ocr_engine: \"{}\"\n", yaml_string(value)));
        }
        if let Some(value) = self.empty_pages {
            out.push_str(&format!("empty_pages: {value}\n"));
        }

        out.push_str("---\n");
        out
    }
}

/// Quote string YAML dengan aman (backslash dan kutip ganda di-escape).
fn yaml_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_stable_key_order_and_escapes() {
        let fm = Frontmatter {
            title: "Judul \"kutip\"",
            source_file: "a.pdf",
            source_format: "PDF",
            converted_at: "2026-12-13 09:51:00",
            total_headings: 2,
            word_count: 10,
            source_sha256: Some("abc123"),
            extractor_version: Some("0.1.0"),
            extraction: Some("text+ocr"),
            page_count: Some(10),
            ocr_pages: Some(3),
            ocr_engine: Some("windows-media-ocr/en-US"),
            empty_pages: None,
        };
        let text = fm.render();
        assert!(text.starts_with("---\ntitle: \"Judul \\\"kutip\\\"\"\n"));
        assert!(text.contains(
            "total_headings: 2\nword_count: 10\nsource_sha256: \"abc123\"\n\
             extractor_version: \"0.1.0\"\nextraction: \"text+ocr\"\npage_count: 10\n\
             ocr_pages: 3\nocr_engine: \"windows-media-ocr/en-US\"\n---\n"
        ));
    }

    #[test]
    fn omits_optional_fields() {
        let fm = Frontmatter {
            title: "T",
            source_file: "a.csv",
            source_format: "CSV",
            converted_at: "2026-12-13 09:51:00",
            total_headings: 0,
            word_count: 1,
            source_sha256: None,
            extractor_version: None,
            extraction: None,
            page_count: None,
            ocr_pages: None,
            ocr_engine: None,
            empty_pages: None,
        };
        assert_eq!(fm.render().matches('\n').count(), 8);
    }

    #[test]
    fn renders_empty_pages_only_when_positive() {
        let mut fm = Frontmatter {
            title: "T",
            source_file: "a.pdf",
            source_format: "PDF",
            converted_at: "2026-12-13 09:51:00",
            total_headings: 0,
            word_count: 1,
            source_sha256: None,
            extractor_version: None,
            extraction: Some("text"),
            page_count: Some(2),
            ocr_pages: None,
            ocr_engine: Some("mock/xx"),
            empty_pages: None,
        };
        assert!(!fm.render().contains("empty_pages"));

        fm.empty_pages = Some(2);
        let text = fm.render();
        assert!(
            text.contains("ocr_engine: \"mock/xx\"\nempty_pages: 2\n"),
            "frontmatter: {text}"
        );
    }
}
