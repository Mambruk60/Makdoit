//! Pembuat Peta Baca (TOC) dan statistik heading yang kompatibel dengan
//! GitHub Flavored Markdown dan Obsidian (`#slug-heading`, duplikat `-1`, `-2`).

use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    pub level: u8,
    pub text: String,
    pub slug: String,
}

/// Pindai Markdown baris demi baris; heading di dalam fenced code block diabaikan.
///
/// Mendukung kembali `#` sampai `######` (ATX heading). Heading dengan gaya
/// Setext (`===` / `---`) sengaja tidak dipakai karena `---` juga dipakai sebagai
/// pemisah blok dan dapat menimbulkan ambiguitas.
pub fn extract_headings(markdown: &str) -> Vec<Heading> {
    let mut headings = Vec::new();
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut fence: Option<(u8, usize)> = None;

    for raw_line in markdown.lines() {
        let line = raw_line.trim_end();
        let trimmed = line.trim_start();

        if let Some((marker, len)) = fence {
            let count = trimmed.bytes().take_while(|b| *b == marker).count();
            if count >= len && trimmed[count..].trim().is_empty() {
                fence = None;
            }
            continue;
        }

        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            let marker = trimmed.as_bytes()[0];
            let len = trimmed.bytes().take_while(|b| *b == marker).count();
            fence = Some((marker, len));
            continue;
        }

        if let Some((level, text)) = parse_atx_heading(line) {
            let base = slugify(&text);
            let slug = unique_slug(&base, &mut seen);
            headings.push(Heading { level, text, slug });
        }
    }

    headings
}

fn parse_atx_heading(line: &str) -> Option<(u8, String)> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return None;
    }
    let rest = &line[indent..];
    let hashes = rest.bytes().take_while(|b| *b == b'#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let after = &rest[hashes..];
    if !after.is_empty() && !after.starts_with(' ') && !after.starts_with('\t') {
        return None;
    }
    let mut text = after.trim().to_string();
    // Buang closing sequence: "## Judul ##" -> "Judul".
    let end = text.trim_end();
    let before_hashes = end.trim_end_matches('#');
    if before_hashes.len() < end.len()
        && (before_hashes.is_empty() || before_hashes.ends_with(char::is_whitespace))
    {
        text = before_hashes.trim_end().to_string();
    }
    if text.is_empty() {
        return None;
    }
    Some((hashes as u8, text))
}

/// Slug ala GitHub/Obsidian: huruf kecil, spasi menjadi `-`, tanda baca dibuang,
/// huruf non-ASCII tetap dipertahankan, `_` dan `-` dipertahankan.
pub fn slugify(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
        } else if ch == '-' || ch == '_' {
            out.push(ch);
        } else if ch.is_whitespace() {
            out.push('-');
        }
        // Tanda baca lain dibuang.
    }
    out
}

fn unique_slug(base: &str, seen: &mut HashMap<String, usize>) -> String {
    let counter = seen.entry(base.to_string()).or_insert(0);
    let slug = if *counter == 0 {
        base.to_string()
    } else {
        format!("{base}-{counter}")
    };
    *counter += 1;
    slug
}

/// Bangun daftar bertingkat `- [Judul](#slug)` untuk heading level 1-4.
pub fn build_toc(headings: &[Heading]) -> String {
    let mut out = String::new();
    let mut stack: Vec<u8> = Vec::new();

    for heading in headings.iter().filter(|h| (1..=4).contains(&h.level)) {
        while stack.last().is_some_and(|last| *last >= heading.level) {
            stack.pop();
        }
        let depth = stack.len();
        let label = escape_link_text(&heading.text);
        out.push_str(&"  ".repeat(depth));
        out.push_str(&format!("- [{label}](#{})\n", heading.slug));
        stack.push(heading.level);
    }

    out
}

fn escape_link_text(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('[', "\\[")
        .replace(']', "\\]")
}

/// Jumlah kata berbasis pemisah whitespace pada isi dokumen.
pub fn count_words(markdown: &str) -> usize {
    markdown.split_whitespace().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_matches_github_examples() {
        assert_eq!(slugify("Bab I: Pendahuluan"), "bab-i-pendahuluan");
        assert_eq!(slugify("1.1 Latar Belakang"), "11-latar-belakang");
        assert_eq!(slugify("Hello, World!"), "hello-world");
        assert_eq!(slugify("Ruang Rapat (Utama)"), "ruang-rapat-utama");
        assert_eq!(slugify("snake_case & kebab-case"), "snake_case--kebab-case");
    }

    #[test]
    fn duplicate_headings_get_suffixes() {
        let md = "# A\n## B\n# A\n# A\n";
        let h = extract_headings(md);
        let slugs: Vec<_> = h.iter().map(|x| x.slug.as_str()).collect();
        assert_eq!(slugs, vec!["a", "b", "a-1", "a-2"]);
    }

    #[test]
    fn ignores_headings_inside_code_fences() {
        let md = "# Real\n```\n# not a heading\n```\n## Also real\n";
        let h = extract_headings(md);
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].text, "Real");
        assert_eq!(h[1].text, "Also real");
    }

    #[test]
    fn toc_is_nested_and_normalized() {
        let md = "# Satu\n### Tiga\n## Dua\n#### Empat\n";
        let toc = build_toc(&extract_headings(md));
        assert_eq!(
            toc,
            "- [Satu](#satu)\n  - [Tiga](#tiga)\n  - [Dua](#dua)\n    - [Empat](#empat)\n"
        );
    }

    #[test]
    fn closing_hashes_are_stripped() {
        let h = extract_headings("## Judul ##\n");
        assert_eq!(h[0].text, "Judul");
    }
}
