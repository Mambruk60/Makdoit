//! PPTX -> Markdown deterministik.
//!
//! Slide dibaca sesuai urutan `presentation.xml`, teks dipertahankan apa adanya,
//! list/tabel/emphasis/hyperlink dipetakan ke Markdown. Gambar tidak diekstrak.

use std::collections::HashMap;
use std::io::Cursor;

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use zip::ZipArchive;

use crate::error::{MarkdoitError, Result};
use crate::markdown;

use super::{ooxml, RawDocument};

pub(super) fn convert(bytes: &[u8], path_label: &str) -> Result<RawDocument> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .map_err(|err| MarkdoitError::parse("PPTX", path_label, err.to_string()))?;

    let core_xml = ooxml::read_zip_entry(&mut archive, "docProps/core.xml").unwrap_or_default();
    let title = ooxml::extract_dc_title(&core_xml);

    let presentation_xml =
        ooxml::read_zip_entry(&mut archive, "ppt/presentation.xml").unwrap_or_default();
    let presentation_rels_xml =
        ooxml::read_zip_entry(&mut archive, "ppt/_rels/presentation.xml.rels").unwrap_or_default();
    let presentation_rels = ooxml::parse_relationships(&presentation_rels_xml);

    let mut slide_paths = ordered_slide_paths(&presentation_xml, &presentation_rels);
    if slide_paths.is_empty() {
        let mut names: Vec<String> = archive
            .file_names()
            .filter_map(|name| name.ok().map(|name| name.into_owned()))
            .filter(|name| name.starts_with("ppt/slides/slide") && name.ends_with(".xml"))
            .collect();
        names.sort_by_key(|name| slide_number(name));
        slide_paths = names;
    }

    let mut body = String::new();
    for (index, slide_path) in slide_paths.iter().enumerate() {
        let Some(slide_xml) = ooxml::read_zip_entry(&mut archive, slide_path) else {
            continue;
        };
        let rels_xml = ooxml::read_zip_entry(&mut archive, &relationships_path(slide_path))
            .unwrap_or_default();
        let relationships = ooxml::parse_relationships(&rels_xml);

        let mut content = convert_slide(&slide_xml, &relationships, path_label)?;
        if let Some(target) = relationships
            .values()
            .find(|target| target.to_ascii_lowercase().contains("notesslide"))
        {
            let notes_path = resolve_ppt_target("ppt/slides", target);
            if let Some(notes_xml) = ooxml::read_zip_entry(&mut archive, &notes_path) {
                let notes = notes_text(&notes_xml);
                if !notes.is_empty() {
                    content.push_str("\n> **Catatan Slide:**\n");
                    for line in notes.lines() {
                        content.push_str("> ");
                        content.push_str(line);
                        content.push('\n');
                    }
                }
            }
        }

        if content.trim().is_empty() {
            continue;
        }
        body.push_str(&format!("## Slide {}\n\n", index + 1));
        body.push_str(content.trim_end());
        body.push_str("\n\n");
    }

    Ok(RawDocument::new(title, body))
}

fn ordered_slide_paths(
    presentation_xml: &str,
    relationships: &HashMap<String, String>,
) -> Vec<String> {
    if presentation_xml.is_empty() {
        return Vec::new();
    }
    let mut paths = Vec::new();
    let mut reader = Reader::from_str(presentation_xml);
    loop {
        match reader.read_event() {
            Ok(Event::Start(event)) | Ok(Event::Empty(event)) => {
                if event.local_name().into_inner() == "sldId" {
                    if let Some(id) = ooxml::attribute(&event, b"r:id") {
                        if let Some(target) = relationships.get(&id) {
                            paths.push(resolve_ppt_target("ppt", target));
                        }
                    }
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(_) => break,
        }
    }
    paths
}

fn resolve_ppt_target(base_dir: &str, target: &str) -> String {
    let target = target.replace('\\', "/");
    let combined = if target.starts_with('/') {
        target.trim_start_matches('/').to_string()
    } else if base_dir.is_empty() {
        target
    } else {
        format!("{base_dir}/{target}")
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in combined.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

fn relationships_path(part_path: &str) -> String {
    let normalized = part_path.replace('\\', "/");
    match normalized.rsplit_once('/') {
        Some((dir, file)) => format!("{dir}/_rels/{file}.rels"),
        None => format!("_rels/{normalized}.rels"),
    }
}

fn slide_number(name: &str) -> u32 {
    name.trim_end_matches(".xml")
        .rsplit('/')
        .next()
        .unwrap_or("")
        .trim_start_matches("slide")
        .parse()
        .unwrap_or(u32::MAX)
}

fn convert_slide(
    xml: &str,
    relationships: &HashMap<String, String>,
    path_label: &str,
) -> Result<String> {
    let mut parser = SlideParser::new(relationships);
    parser.parse(xml, path_label)?;
    Ok(parser.finish())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListKind {
    Bullet,
    Ordered,
}

#[derive(Debug, Default)]
struct SlideParagraph {
    level: u8,
    list: Option<ListKind>,
    text: String,
}

#[derive(Debug, Default)]
struct SlideRun {
    bold: bool,
    italic: bool,
    link: Option<String>,
    text: String,
}

#[derive(Debug, Default)]
struct TableState {
    rows: Vec<Vec<String>>,
    row: Vec<String>,
    cell: Option<String>,
}

struct SlideParser<'a> {
    relationships: &'a HashMap<String, String>,
    out: String,
    paragraph: Option<SlideParagraph>,
    run: Option<SlideRun>,
    in_text: bool,
    tables: Vec<TableState>,
    counters: HashMap<u8, usize>,
    last_was_list: bool,
}

impl<'a> SlideParser<'a> {
    fn new(relationships: &'a HashMap<String, String>) -> Self {
        Self {
            relationships,
            out: String::new(),
            paragraph: None,
            run: None,
            in_text: false,
            tables: Vec::new(),
            counters: HashMap::new(),
            last_was_list: false,
        }
    }

    fn parse(&mut self, xml: &str, path_label: &str) -> Result<()> {
        let mut reader = Reader::from_str(xml);
        loop {
            match reader.read_event() {
                Ok(Event::Start(event)) => self.start(&event),
                Ok(Event::Empty(event)) => self.empty(&event),
                Ok(Event::End(event)) => self.end(event.local_name().into_inner()),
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
                Err(err) => return Err(MarkdoitError::parse("PPTX", path_label, err.to_string())),
            }
        }
        Ok(())
    }

    fn start(&mut self, event: &BytesStart<'_>) {
        match event.local_name().into_inner() {
            "p" => self.paragraph = Some(SlideParagraph::default()),
            "pPr" => self.apply_paragraph_props(event),
            "buChar" => {
                if let Some(paragraph) = self.paragraph.as_mut() {
                    paragraph.list = Some(ListKind::Bullet);
                }
            }
            "buAutoNum" => {
                if let Some(paragraph) = self.paragraph.as_mut() {
                    paragraph.list = Some(ListKind::Ordered);
                }
            }
            "r" => self.run = Some(SlideRun::default()),
            "rPr" => self.apply_run_props(event),
            "hlinkClick" => {
                if let Some(run) = self.run.as_mut() {
                    run.link = ooxml::attribute(event, b"r:id");
                }
            }
            "t" => self.in_text = true,
            "tbl" => self.tables.push(TableState::default()),
            "tr" => {
                if let Some(table) = self.tables.last_mut() {
                    table.row = Vec::new();
                }
            }
            "tc" => {
                if let Some(table) = self.tables.last_mut() {
                    table.cell = Some(String::new());
                }
            }
            _ => {}
        }
    }

    fn empty(&mut self, event: &BytesStart<'_>) {
        match event.local_name().into_inner() {
            "pPr" => self.apply_paragraph_props(event),
            "rPr" => self.apply_run_props(event),
            "buChar" => {
                if let Some(paragraph) = self.paragraph.as_mut() {
                    paragraph.list = Some(ListKind::Bullet);
                }
            }
            "buAutoNum" => {
                if let Some(paragraph) = self.paragraph.as_mut() {
                    paragraph.list = Some(ListKind::Ordered);
                }
            }
            "br" => {
                let in_cell = self.tables.last().is_some_and(|table| table.cell.is_some());
                self.text(if in_cell { "<br>" } else { "  \n" });
            }
            "hlinkClick" => {
                if let Some(run) = self.run.as_mut() {
                    run.link = ooxml::attribute(event, b"r:id");
                }
            }
            _ => {}
        }
    }

    fn end(&mut self, name: &str) {
        match name {
            "t" => self.in_text = false,
            "r" => {
                if let Some(run) = self.run.take() {
                    self.finish_run(run);
                }
            }
            "p" => {
                if let Some(paragraph) = self.paragraph.take() {
                    self.finish_paragraph(paragraph);
                }
            }
            "tc" => {
                if let Some(table) = self.tables.last_mut() {
                    let cell = table.cell.take().unwrap_or_default();
                    table.row.push(cell);
                }
            }
            "tr" => {
                if let Some(table) = self.tables.last_mut() {
                    let row = std::mem::take(&mut table.row);
                    if !row.is_empty() {
                        table.rows.push(row);
                    }
                }
            }
            "tbl" => {
                if let Some(table) = self.tables.pop() {
                    let rendered = markdown::render_table(&table.rows);
                    self.append_block(&rendered);
                }
            }
            _ => {}
        }
    }

    fn apply_paragraph_props(&mut self, event: &BytesStart<'_>) {
        if let Some(paragraph) = self.paragraph.as_mut() {
            paragraph.level = ooxml::attribute(event, b"lvl")
                .and_then(|value| value.parse().ok())
                .unwrap_or(0);
        }
    }

    fn apply_run_props(&mut self, event: &BytesStart<'_>) {
        if let Some(run) = self.run.as_mut() {
            run.bold = ooxml::attribute(event, b"b").as_deref() == Some("1");
            run.italic = ooxml::attribute(event, b"i").as_deref() == Some("1");
        }
    }

    fn text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let escaped = markdown::escape_inline(text);
        if let Some(run) = self.run.as_mut() {
            run.text.push_str(&escaped);
        } else if let Some(paragraph) = self.paragraph.as_mut() {
            paragraph.text.push_str(&escaped);
        }
    }

    fn finish_run(&mut self, run: SlideRun) {
        if run.text.is_empty() {
            return;
        }
        let mut rendered = wrap_emphasis(&run.text, run.bold, run.italic);
        if let Some(id) = run.link {
            if let Some(target) = self.relationships.get(&id) {
                rendered = format!("[{rendered}]({target})");
            }
        }
        if let Some(paragraph) = self.paragraph.as_mut() {
            paragraph.text.push_str(&rendered);
        }
    }

    fn finish_paragraph(&mut self, paragraph: SlideParagraph) {
        let text = paragraph.text.trim().to_string();
        if text.is_empty() {
            return;
        }

        let mut block = String::new();
        if let Some(kind) = paragraph.list {
            let indent = "  ".repeat(paragraph.level as usize);
            match kind {
                ListKind::Bullet => block.push_str(&format!("{indent}- {text}\n")),
                ListKind::Ordered => {
                    let counter = self.counters.entry(paragraph.level).or_insert(0);
                    *counter += 1;
                    block.push_str(&format!("{indent}{}. {text}\n", *counter));
                }
            }
            self.last_was_list = true;
        } else {
            self.counters.clear();
            if self.last_was_list {
                block.push('\n');
            }
            self.last_was_list = false;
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

    fn finish(self) -> String {
        self.out
    }
}

fn notes_text(xml: &str) -> String {
    let mut out = String::new();
    let mut in_text = false;
    let mut reader = Reader::from_str(xml);
    loop {
        match reader.read_event() {
            Ok(Event::Start(event)) => {
                if event.local_name().into_inner() == "t" {
                    in_text = true;
                }
            }
            Ok(Event::End(event)) => match event.local_name().into_inner() {
                "t" => in_text = false,
                "p" => out.push('\n'),
                _ => {}
            },
            Ok(Event::Text(value)) if in_text => {
                let raw = value.into_inner();
                if let Ok(decoded) = quick_xml::escape::unescape(&raw) {
                    out.push_str(&decoded);
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(_) => break,
        }
    }
    out.trim().to_string()
}

fn wrap_emphasis(text: &str, bold: bool, italic: bool) -> String {
    let leading_len = text.len() - text.trim_start().len();
    let end = text.trim_end().len();
    if leading_len >= end {
        return text.to_string();
    }
    let marker = if bold && italic {
        "***"
    } else if bold {
        "**"
    } else if italic {
        "*"
    } else {
        ""
    };
    if marker.is_empty() {
        return text.to_string();
    }
    format!(
        "{}{marker}{}{marker}{}",
        &text[..leading_len],
        &text[leading_len..end],
        &text[end..]
    )
}
