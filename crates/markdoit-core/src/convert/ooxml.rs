//! Utilitas bersama untuk format OOXML (DOCX, PPTX) dan EPUB.

use std::collections::HashMap;
use std::io::{Read, Seek};

use quick_xml::events::Event;
use quick_xml::Reader;
use zip::ZipArchive;

/// Baca satu entry ZIP sebagai byte mentah tanpa mengekstrak ke disk.
pub(super) fn read_zip_bytes<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
) -> Option<Vec<u8>> {
    let mut file = archive.by_name(name).ok()?;
    let mut buffer = Vec::new();
    file.read_to_end(&mut buffer).ok()?;
    Some(buffer)
}

/// Baca satu entry ZIP sebagai UTF-8 (lossy) tanpa mengekstrak ke disk.
pub(super) fn read_zip_entry<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
) -> Option<String> {
    read_zip_bytes(archive, name).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// Baca `Relationships` OOXML menjadi peta Id -> Target.
pub(super) fn parse_relationships(xml: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut reader = Reader::from_str(xml);
    loop {
        match reader.read_event() {
            Ok(Event::Start(event)) | Ok(Event::Empty(event)) => {
                if event.local_name().into_inner() == "Relationship" {
                    if let (Some(id), Some(target)) =
                        (attribute(&event, b"Id"), attribute(&event, b"Target"))
                    {
                        map.insert(id, target);
                    }
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(_) => break,
        }
    }
    map
}

/// Ambil teks pertama dari elemen `<title>` (mis. `dc:title` di core.xml).
pub(super) fn extract_dc_title(xml: &str) -> Option<String> {
    if xml.is_empty() {
        return None;
    }
    let mut reader = Reader::from_str(xml);
    let mut in_title = false;
    let mut title = String::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(event)) => {
                if event.local_name().into_inner() == "title" {
                    in_title = true;
                }
            }
            Ok(Event::Text(value)) if in_title => {
                let raw = value.into_inner();
                if let Ok(decoded) = quick_xml::escape::unescape(&raw) {
                    title.push_str(&decoded);
                }
            }
            Ok(Event::End(event)) => {
                if event.local_name().into_inner() == "title" {
                    break;
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(_) => break,
        }
    }
    let title = title.trim().to_string();
    (!title.is_empty()).then_some(title)
}

/// Ambil nilai atribut berdasarkan nama lengkap (mis. `r:id` atau `Id`).
pub(super) fn attribute(event: &quick_xml::events::BytesStart<'_>, key: &[u8]) -> Option<String> {
    for attribute in event.attributes().flatten() {
        if attribute.key.as_ref().as_bytes() == key {
            return attribute
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .ok()
                .map(|value| value.into_owned());
        }
    }
    None
}
