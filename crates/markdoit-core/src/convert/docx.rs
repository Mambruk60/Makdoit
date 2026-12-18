//! DOCX -> Markdown deterministik.
//!
//! Membaca `word/document.xml` secara langsung dengan `quick-xml` + `zip` agar
//! hierarki style, list, tabel, hyperlink, dan footnote dapat dipetakan persis
//! tanpa kehilangan teks. Tidak ada penulisan ulang isi.

use std::collections::HashMap;
use std::io::Cursor;
use std::path::Path;

use quick_xml::events::{BytesEnd, BytesStart, Event};
use quick_xml::Reader;
use zip::ZipArchive;

use crate::error::{MarkdoitError, Result};
use crate::markdown;
use crate::model::Asset;

use super::{ooxml, RawDocument};

pub(super) fn convert(bytes: &[u8], path_label: &str) -> Result<RawDocument> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .map_err(|err| MarkdoitError::parse("DOCX", path_label, err.to_string()))?;

    let document_xml =
        ooxml::read_zip_entry(&mut archive, "word/document.xml").ok_or_else(|| {
            MarkdoitError::parse(
                "DOCX",
                path_label,
                "word/document.xml tidak ditemukan di arsip",
            )
        })?;
    let styles_xml = ooxml::read_zip_entry(&mut archive, "word/styles.xml").unwrap_or_default();
    let numbering_xml =
        ooxml::read_zip_entry(&mut archive, "word/numbering.xml").unwrap_or_default();
    let rels_xml =
        ooxml::read_zip_entry(&mut archive, "word/_rels/document.xml.rels").unwrap_or_default();
    let footnotes_xml =
        ooxml::read_zip_entry(&mut archive, "word/footnotes.xml").unwrap_or_default();
    let core_xml = ooxml::read_zip_entry(&mut archive, "docProps/core.xml").unwrap_or_default();

    let styles = parse_styles(&styles_xml);
    let numbering = parse_numbering(&numbering_xml);
    let relationships = ooxml::parse_relationships(&rels_xml);
    let footnotes = parse_footnotes(&footnotes_xml);
    let title = ooxml::extract_dc_title(&core_xml);

    // Hanya media yang dirujuk relationships yang dimuat.
    let media_targets: std::collections::HashSet<String> = relationships
        .values()
        .filter(|target| target.starts_with("media/"))
        .cloned()
        .collect();
    let mut media: HashMap<String, Vec<u8>> = HashMap::new();
    for target in media_targets {
        if let Some(bytes) = ooxml::read_zip_bytes(&mut archive, &format!("word/{target}")) {
            media.insert(target, bytes);
        }
    }

    let source_stem = Path::new(path_label)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("dokumen")
        .to_string();

    let mut parser = DocxParser::new(
        &styles,
        &numbering,
        &relationships,
        &footnotes,
        &media,
        &source_stem,
    );
    parser.parse(&document_xml, path_label)?;
    let (body, assets) = parser.finish();

    let mut document = RawDocument::new(title, body);
    document.assets = assets;
    Ok(document)
}

#[derive(Debug, Default, Clone)]
struct StyleInfo {
    heading: Option<u8>,
    quote: bool,
}

type Styles = HashMap<String, StyleInfo>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListKind {
    Bullet,
    Ordered,
}

#[derive(Debug, Default)]
struct Numbering {
    /// numId -> format per level (index = ilvl).
    formats: HashMap<String, Vec<ListKind>>,
}

impl Numbering {
    fn kind(&self, num_id: &str, level: &str) -> ListKind {
        let level: usize = level.parse().unwrap_or(0);
        self.formats
            .get(num_id)
            .and_then(|levels| levels.get(level))
            .copied()
            .unwrap_or(ListKind::Bullet)
    }
}

#[derive(Debug, Default)]
struct Paragraph {
    style: Option<String>,
    num_id: Option<String>,
    ilvl: Option<String>,
    text: String,
}

#[derive(Debug, Default)]
struct Run {
    bold: bool,
    italic: bool,
    strike: bool,
    text: String,
}

#[derive(Debug)]
struct Link {
    target: Option<String>,
    text: String,
}

#[derive(Debug, Default)]
struct TableState {
    rows: Vec<Vec<String>>,
    row: Vec<String>,
    cell: Option<String>,
}

struct DocxParser<'a> {
    styles: &'a Styles,
    numbering: &'a Numbering,
    relationships: &'a HashMap<String, String>,
    footnotes: &'a HashMap<String, String>,
    media: &'a HashMap<String, Vec<u8>>,
    source_stem: &'a str,

    out: String,
    paragraphs: Vec<Paragraph>,
    run: Option<Run>,
    link: Option<Link>,
    tables: Vec<TableState>,

    in_paragraph_props: bool,
    in_numbering_props: bool,
    in_run_props: bool,
    in_cell_props: bool,
    cell_span: usize,
    in_text: bool,

    in_drawing: bool,
    drawing_embed: Option<String>,
    drawing_alt: Option<String>,
    assets: Vec<Asset>,
    image_names: HashMap<String, String>,

    counters: HashMap<(String, String), usize>,
    used_footnotes: Vec<String>,
    last_block_was_list: bool,
}

impl<'a> DocxParser<'a> {
    #[allow(clippy::too_many_arguments)]
    fn new(
        styles: &'a Styles,
        numbering: &'a Numbering,
        relationships: &'a HashMap<String, String>,
        footnotes: &'a HashMap<String, String>,
        media: &'a HashMap<String, Vec<u8>>,
        source_stem: &'a str,
    ) -> Self {
        Self {
            styles,
            numbering,
            relationships,
            footnotes,
            media,
            source_stem,
            out: String::new(),
            paragraphs: Vec::new(),
            run: None,
            link: None,
            tables: Vec::new(),
            in_paragraph_props: false,
            in_numbering_props: false,
            in_run_props: false,
            in_cell_props: false,
            cell_span: 1,
            in_text: false,
            in_drawing: false,
            drawing_embed: None,
            drawing_alt: None,
            assets: Vec::new(),
            image_names: HashMap::new(),
            counters: HashMap::new(),
            used_footnotes: Vec::new(),
            last_block_was_list: false,
        }
    }

    fn parse(&mut self, xml: &str, path_label: &str) -> Result<()> {
        let mut reader = Reader::from_str(xml);
        loop {
            match reader.read_event() {
                Ok(Event::Start(event)) => self.start(&event),
                Ok(Event::Empty(event)) => self.empty(&event),
                Ok(Event::End(event)) => self.end(end_local_name(&event)),
                Ok(Event::Text(text)) => {
                    if self.in_text {
                        let raw = text.into_inner();
                        let decoded = quick_xml::escape::unescape(&raw)
                            .map(|value| value.into_owned())
                            .unwrap_or_else(|_| raw.into_owned());
                        self.text(&decoded);
                    }
                }
                Ok(Event::Eof) => break,
                Ok(_) => {}
                Err(err) => {
                    return Err(MarkdoitError::parse("DOCX", path_label, err.to_string()));
                }
            }
        }
        Ok(())
    }

    fn start(&mut self, event: &BytesStart<'_>) {
        match local_name(event) {
            b"p" => self.paragraphs.push(Paragraph::default()),
            b"pPr" => self.in_paragraph_props = true,
            b"numPr" => self.in_numbering_props = true,
            b"pStyle" if self.in_paragraph_props => {
                if let Some(paragraph) = self.paragraphs.last_mut() {
                    paragraph.style = attribute(event, b"val");
                }
            }
            b"numId" if self.in_numbering_props => {
                if let Some(paragraph) = self.paragraphs.last_mut() {
                    paragraph.num_id = attribute(event, b"val");
                }
            }
            b"ilvl" if self.in_numbering_props => {
                if let Some(paragraph) = self.paragraphs.last_mut() {
                    paragraph.ilvl = attribute(event, b"val");
                }
            }
            b"r" => self.run = Some(Run::default()),
            b"rPr" => self.in_run_props = true,
            b"b" if self.in_run_props => {
                if let Some(run) = self.run.as_mut() {
                    run.bold = on_off(event);
                }
            }
            b"i" if self.in_run_props => {
                if let Some(run) = self.run.as_mut() {
                    run.italic = on_off(event);
                }
            }
            b"strike" if self.in_run_props => {
                if let Some(run) = self.run.as_mut() {
                    run.strike = on_off(event);
                }
            }
            b"t" => self.in_text = true,
            b"hyperlink" => {
                let target = attribute(event, b"id")
                    .or_else(|| attribute(event, b"anchor").map(|anchor| format!("#{anchor}")));
                self.link = Some(Link {
                    target,
                    text: String::new(),
                });
            }
            b"tbl" => self.tables.push(TableState::default()),
            b"tr" => {
                if let Some(table) = self.tables.last_mut() {
                    table.row = Vec::new();
                }
            }
            b"tc" => {
                if let Some(table) = self.tables.last_mut() {
                    table.cell = Some(String::new());
                }
                self.cell_span = 1;
            }
            b"tcPr" => self.in_cell_props = true,
            b"gridSpan" if self.in_cell_props => {
                self.cell_span = attribute(event, b"val")
                    .and_then(|value| value.parse::<usize>().ok())
                    .unwrap_or(1)
                    .max(1);
            }
            b"footnoteReference" => self.footnote_reference(event),
            b"drawing" => {
                self.in_drawing = true;
                self.drawing_embed = None;
                self.drawing_alt = None;
            }
            _ => {}
        }
    }

    fn empty(&mut self, event: &BytesStart<'_>) {
        match local_name(event) {
            b"pStyle" if self.in_paragraph_props => {
                if let Some(paragraph) = self.paragraphs.last_mut() {
                    paragraph.style = attribute(event, b"val");
                }
            }
            b"numId" if self.in_numbering_props => {
                if let Some(paragraph) = self.paragraphs.last_mut() {
                    paragraph.num_id = attribute(event, b"val");
                }
            }
            b"ilvl" if self.in_numbering_props => {
                if let Some(paragraph) = self.paragraphs.last_mut() {
                    paragraph.ilvl = attribute(event, b"val");
                }
            }
            b"tab" => self.text(" "),
            b"br" | b"cr" => {
                let in_cell = self.tables.last().is_some_and(|table| table.cell.is_some());
                self.text(if in_cell { "<br>" } else { "  \n" });
            }
            b"footnoteReference" => self.footnote_reference(event),
            b"docPr" if self.in_drawing => {
                self.drawing_alt = attribute(event, b"descr").or_else(|| attribute(event, b"name"));
            }
            b"blip" if self.in_drawing => {
                self.drawing_embed = attribute(event, b"embed");
            }
            b"gridSpan" if self.in_cell_props => {
                self.cell_span = attribute(event, b"val")
                    .and_then(|value| value.parse::<usize>().ok())
                    .unwrap_or(1)
                    .max(1);
            }
            b"b" if self.in_run_props => {
                if let Some(run) = self.run.as_mut() {
                    run.bold = on_off(event);
                }
            }
            b"i" if self.in_run_props => {
                if let Some(run) = self.run.as_mut() {
                    run.italic = on_off(event);
                }
            }
            b"strike" if self.in_run_props => {
                if let Some(run) = self.run.as_mut() {
                    run.strike = on_off(event);
                }
            }
            _ => {}
        }
    }

    fn end(&mut self, name: &[u8]) {
        match name {
            b"p" => {
                if let Some(paragraph) = self.paragraphs.pop() {
                    self.finish_paragraph(paragraph);
                }
            }
            b"pPr" => self.in_paragraph_props = false,
            b"numPr" => self.in_numbering_props = false,
            b"rPr" => self.in_run_props = false,
            b"r" => {
                if let Some(run) = self.run.take() {
                    self.finish_run(run);
                }
            }
            b"t" => self.in_text = false,
            b"hyperlink" => {
                if let Some(link) = self.link.take() {
                    self.finish_link(link);
                }
            }
            b"tc" => {
                if let Some(table) = self.tables.last_mut() {
                    let cell = table.cell.take().unwrap_or_default();
                    table.row.push(cell);
                    for _ in 1..self.cell_span {
                        table.row.push(String::new());
                    }
                }
                self.cell_span = 1;
            }
            b"tcPr" => self.in_cell_props = false,
            b"tr" => {
                if let Some(table) = self.tables.last_mut() {
                    let row = std::mem::take(&mut table.row);
                    if !row.is_empty() {
                        table.rows.push(row);
                    }
                }
            }
            b"tbl" => {
                if let Some(table) = self.tables.pop() {
                    let rendered = markdown::render_table(&table.rows);
                    self.append_block(&rendered);
                }
            }
            b"drawing" => self.finish_drawing(),
            _ => {}
        }
    }

    fn text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if let Some(run) = self.run.as_mut() {
            run.text.push_str(&markdown::escape_inline(text));
        } else if let Some(paragraph) = self.paragraphs.last_mut() {
            paragraph.text.push_str(&markdown::escape_inline(text));
        }
    }

    fn finish_run(&mut self, run: Run) {
        if run.text.is_empty() {
            return;
        }
        let rendered = wrap_run(&run);
        if let Some(link) = self.link.as_mut() {
            link.text.push_str(&rendered);
        } else if let Some(paragraph) = self.paragraphs.last_mut() {
            paragraph.text.push_str(&rendered);
        }
    }

    fn finish_link(&mut self, link: Link) {
        let text = link.text;
        if text.is_empty() {
            return;
        }
        let target = link.target.and_then(|id| {
            if id.starts_with('#') {
                Some(id)
            } else {
                self.relationships.get(&id).cloned()
            }
        });
        let rendered = match target {
            Some(url) if !url.is_empty() => {
                let url = if url.contains([' ', '(', ')']) {
                    format!("<{url}>")
                } else {
                    url
                };
                format!("[{text}]({url})")
            }
            _ => text,
        };
        if let Some(paragraph) = self.paragraphs.last_mut() {
            paragraph.text.push_str(&rendered);
        }
    }

    fn footnote_reference(&mut self, event: &BytesStart<'_>) {
        let Some(id) = attribute(event, b"id") else {
            return;
        };
        if self.footnotes.contains_key(&id) {
            if !self.used_footnotes.contains(&id) {
                self.used_footnotes.push(id.clone());
            }
            self.text(&format!("[^{id}]"));
        }
    }

    fn finish_paragraph(&mut self, paragraph: Paragraph) {
        let text = paragraph.text.trim().to_string();
        if text.is_empty() {
            return;
        }

        let style = paragraph
            .style
            .as_deref()
            .and_then(|id| self.styles.get(id));
        let heading = style
            .and_then(|info| info.heading)
            .or_else(|| heading_from_style_id(paragraph.style.as_deref().unwrap_or("")));
        let quote = style.is_some_and(|info| info.quote);

        let mut block = String::new();
        if let Some(level) = heading {
            self.last_block_was_list = false;
            block.push_str(&markdown::heading(level, &text));
            block.push_str("\n\n");
        } else if let Some(num_id) = paragraph.num_id.as_deref() {
            let level = paragraph.ilvl.as_deref().unwrap_or("0");
            let indent = "  ".repeat(level.parse::<usize>().unwrap_or(0));
            match self.numbering.kind(num_id, level) {
                ListKind::Bullet => {
                    block.push_str(&format!("{indent}- {text}\n"));
                }
                ListKind::Ordered => {
                    let counter = self
                        .counters
                        .entry((num_id.to_string(), level.to_string()))
                        .or_insert(0);
                    *counter += 1;
                    block.push_str(&format!("{indent}{}. {text}\n", *counter));
                }
            }
            self.last_block_was_list = true;
        } else if quote {
            self.last_block_was_list = false;
            for line in text.lines() {
                block.push_str("> ");
                block.push_str(line);
                block.push('\n');
            }
            block.push('\n');
        } else {
            if self.last_block_was_list {
                block.push('\n');
            }
            self.last_block_was_list = false;
            block.push_str(&text);
            block.push_str("\n\n");
        }

        if self.append_to_cell(&block) {
            return;
        }
        self.out.push_str(&block);
    }

    fn append_block(&mut self, block: &str) {
        if !self.append_to_cell(block) {
            self.out.push_str(block);
            if !block.ends_with('\n') {
                self.out.push('\n');
            }
        }
    }

    fn append_to_cell(&mut self, block: &str) -> bool {
        if let Some(table) = self.tables.last_mut() {
            if let Some(cell) = table.cell.as_mut() {
                let trimmed = block.trim();
                if trimmed.is_empty() {
                    return true;
                }
                if !cell.is_empty() {
                    cell.push_str("<br>");
                }
                cell.push_str(trimmed);
                return true;
            }
        }
        false
    }

    fn finish_drawing(&mut self) {
        self.in_drawing = false;
        let alt = self
            .drawing_alt
            .take()
            .unwrap_or_else(|| "gambar".to_string());
        let Some(embed) = self.drawing_embed.take() else {
            return;
        };
        let Some(target) = self.relationships.get(&embed).cloned() else {
            return;
        };

        let rendered = if target.starts_with("http://") || target.starts_with("https://") {
            format!("![{}]({target})", markdown::escape_inline(&alt))
        } else {
            let Some(bytes) = self.media.get(&target) else {
                return;
            };
            let relative = if let Some(existing) = self.image_names.get(&target) {
                existing.clone()
            } else {
                let extension = target
                    .rsplit('.')
                    .next()
                    .filter(|ext| {
                        !ext.is_empty()
                            && ext.len() <= 8
                            && ext.chars().all(|c| c.is_ascii_alphanumeric())
                    })
                    .unwrap_or("bin")
                    .to_ascii_lowercase();
                let stem = sanitize_asset_stem(self.source_stem);
                let name = format!("assets/{stem}-image-{}.{extension}", self.assets.len() + 1);
                self.image_names.insert(target.clone(), name.clone());
                self.assets.push(Asset {
                    relative_path: name.clone(),
                    bytes: bytes.clone(),
                });
                name
            };
            format!("![{}]({relative})", markdown::escape_inline(&alt))
        };

        if let Some(paragraph) = self.paragraphs.last_mut() {
            paragraph.text.push_str(&rendered);
        }
    }

    fn finish(mut self) -> (String, Vec<Asset>) {
        if !self.used_footnotes.is_empty() && !self.out.ends_with("\n\n") {
            self.out.push('\n');
        }
        for id in &self.used_footnotes {
            if let Some(text) = self.footnotes.get(id) {
                self.out.push_str(&format!("[^{id}]: {text}\n"));
            }
        }
        (self.out, self.assets)
    }
}

fn sanitize_asset_stem(stem: &str) -> String {
    let mut out = String::new();
    for ch in stem.chars() {
        if ch.is_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
        } else if ch.is_whitespace() {
            out.push('_');
        }
    }
    let out = out.trim_matches('_').to_string();
    if out.is_empty() {
        "dokumen".to_string()
    } else {
        out
    }
}

fn wrap_run(run: &Run) -> String {
    let text = &run.text;
    let leading_len = text.len() - text.trim_start().len();
    let end = text.trim_end().len();
    if leading_len >= end {
        return text.clone();
    }
    let leading = &text[..leading_len];
    let core = &text[leading_len..end];
    let trailing = &text[end..];

    let emphasis = if run.bold && run.italic {
        "***"
    } else if run.bold {
        "**"
    } else if run.italic {
        "*"
    } else {
        ""
    };
    let strike = if run.strike { "~~" } else { "" };
    format!("{leading}{strike}{emphasis}{core}{emphasis}{strike}{trailing}")
}

fn heading_from_style_id(style_id: &str) -> Option<u8> {
    let normalized = style_id.to_ascii_lowercase().replace([' ', '_'], "");
    for level in 1..=6u8 {
        if normalized == format!("heading{level}") {
            return Some(level);
        }
    }
    if normalized == "title" {
        return Some(1);
    }
    None
}

fn heading_from_name(name: &str) -> Option<u8> {
    let normalized = name.trim().to_ascii_lowercase();
    if normalized == "title" {
        return Some(1);
    }
    let rest = normalized.strip_prefix("heading")?;
    rest.trim()
        .parse::<u8>()
        .ok()
        .filter(|level| (1..=6).contains(level))
}

fn local_name<'a, 'b: 'a>(event: &'a BytesStart<'b>) -> &'a [u8] {
    event.local_name().into_inner().as_bytes()
}

fn end_local_name<'a, 'b: 'a>(event: &'a BytesEnd<'b>) -> &'a [u8] {
    event.local_name().into_inner().as_bytes()
}

fn attribute(event: &BytesStart<'_>, key: &[u8]) -> Option<String> {
    for attribute in event.attributes().flatten() {
        if attribute.key.local_name().into_inner().as_bytes() == key {
            return attribute
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .ok()
                .map(|value| value.into_owned());
        }
    }
    None
}

fn on_off(event: &BytesStart<'_>) -> bool {
    match attribute(event, b"val") {
        Some(value) => !matches!(value.as_str(), "0" | "false" | "off"),
        None => true,
    }
}

fn parse_styles(xml: &str) -> Styles {
    let mut styles = Styles::new();
    let mut current_id: Option<String> = None;
    let mut current_info = StyleInfo::default();
    let mut reader = Reader::from_str(xml);

    loop {
        match reader.read_event() {
            Ok(Event::Start(event)) | Ok(Event::Empty(event)) => match local_name(&event) {
                b"style" => {
                    current_id = attribute(&event, b"styleId");
                    current_info = StyleInfo::default();
                }
                b"name" => {
                    if let Some(name) = attribute(&event, b"val") {
                        current_info.heading = heading_from_name(&name);
                        current_info.quote = name.to_ascii_lowercase().contains("quote");
                    }
                }
                _ => {}
            },
            Ok(Event::End(event)) => {
                if end_local_name(&event) == b"style" {
                    if let Some(id) = current_id.take() {
                        let mut info = current_info.clone();
                        if info.heading.is_none() {
                            info.heading = heading_from_style_id(&id);
                        }
                        styles.insert(id, info);
                    }
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(_) => break,
        }
    }
    styles
}

fn parse_numbering(xml: &str) -> Numbering {
    let mut abstract_formats: HashMap<String, Vec<ListKind>> = HashMap::new();
    let mut num_to_abstract: HashMap<String, String> = HashMap::new();
    let mut current_abstract: Option<String> = None;
    let mut current_level: Option<usize> = None;
    let mut current_num: Option<String> = None;

    let mut reader = Reader::from_str(xml);
    loop {
        match reader.read_event() {
            Ok(Event::Start(event)) | Ok(Event::Empty(event)) => match local_name(&event) {
                b"abstractNum" => {
                    current_abstract = attribute(&event, b"abstractNumId");
                }
                b"lvl" => {
                    current_level = attribute(&event, b"ilvl").and_then(|value| value.parse().ok());
                }
                b"numFmt" => {
                    if let (Some(abstract_id), Some(level)) =
                        (current_abstract.as_ref(), current_level)
                    {
                        let format = attribute(&event, b"val").unwrap_or_default();
                        let kind = if format == "bullet" {
                            ListKind::Bullet
                        } else {
                            ListKind::Ordered
                        };
                        let levels = abstract_formats.entry(abstract_id.clone()).or_default();
                        if levels.len() <= level {
                            levels.resize(level + 1, ListKind::Ordered);
                        }
                        levels[level] = kind;
                    }
                }
                b"num" => current_num = attribute(&event, b"numId"),
                b"abstractNumId" => {
                    if let (Some(num_id), Some(abstract_id)) =
                        (current_num.as_ref(), attribute(&event, b"val"))
                    {
                        num_to_abstract.insert(num_id.clone(), abstract_id);
                    }
                }
                _ => {}
            },
            Ok(Event::End(event)) => match end_local_name(&event) {
                b"abstractNum" => current_abstract = None,
                b"num" => current_num = None,
                _ => {}
            },
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(_) => break,
        }
    }

    let formats = num_to_abstract
        .into_iter()
        .map(|(num_id, abstract_id)| {
            let levels = abstract_formats
                .get(&abstract_id)
                .cloned()
                .unwrap_or_default();
            (num_id, levels)
        })
        .collect();

    Numbering { formats }
}

fn parse_footnotes(xml: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut current_id: Option<String> = None;
    let mut text = String::new();
    let mut in_text = false;
    let mut reader = Reader::from_str(xml);

    loop {
        match reader.read_event() {
            Ok(Event::Start(event)) => match local_name(&event) {
                b"footnote" => {
                    current_id = attribute(&event, b"id");
                    text.clear();
                }
                b"t" => in_text = true,
                _ => {}
            },
            Ok(Event::Empty(event)) => {
                if local_name(&event) == b"footnote" {
                    current_id = attribute(&event, b"id");
                    text.clear();
                }
            }
            Ok(Event::Text(value)) if in_text && current_id.is_some() => {
                let raw = value.into_inner();
                if let Ok(decoded) = quick_xml::escape::unescape(&raw) {
                    text.push_str(&decoded);
                }
            }
            Ok(Event::End(event)) => match end_local_name(&event) {
                b"t" => in_text = false,
                b"p" if current_id.is_some() => text.push(' '),
                b"footnote" => {
                    if let Some(id) = current_id.take() {
                        if id != "0" && id != "-1" {
                            map.insert(id, text.trim().to_string());
                        }
                    }
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(_) => break,
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_names_map_to_heading_levels() {
        assert_eq!(heading_from_name("Heading 1"), Some(1));
        assert_eq!(heading_from_name("heading 4"), Some(4));
        assert_eq!(heading_from_name("Normal"), None);
        assert_eq!(heading_from_style_id("Heading2"), Some(2));
    }

    #[test]
    fn asset_stem_is_filesystem_safe() {
        assert_eq!(
            sanitize_asset_stem("Laporan Akhir (2026)"),
            "Laporan_Akhir_2026"
        );
        assert_eq!(sanitize_asset_stem("///"), "dokumen");
    }

    #[test]
    fn run_wrapping_preserves_spaces() {
        let run = Run {
            bold: true,
            text: " tebal ".to_string(),
            ..Run::default()
        };
        assert_eq!(wrap_run(&run), " **tebal** ");
    }
}
