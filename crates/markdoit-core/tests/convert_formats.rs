//! Integration test: dokumen sumber asli dibuat di temp dir, lalu dikonversi
//! end-to-end melalui API publik.

use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use markdoit_core::{
    convert_batch, convert_path, ConvertOptions, OcrMode, OutputPolicy, SourceFormat,
};

fn write_zip(path: &Path, entries: &[(&str, &[u8])]) {
    let file = File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    for (name, data) in entries {
        let options = if *name == "mimetype" {
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored)
        } else {
            zip::write::SimpleFileOptions::default()
        };
        zip.start_file(*name, options).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();
}

fn options() -> ConvertOptions {
    ConvertOptions {
        timestamp: Some("2026-12-13 09:51:00".to_string()),
        ..ConvertOptions::default()
    }
}

fn docx_fixture(path: &Path) {
    let document = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing">
 <w:body>
  <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Bab I Pendahuluan</w:t></w:r></w:p>
  <w:p><w:pPr><w:pStyle w:val="Heading2"/></w:pPr><w:r><w:t>1.1 Latar Belakang</w:t></w:r></w:p>
  <w:p><w:r><w:t xml:space="preserve">Ini teks </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>tebal</w:t></w:r><w:r><w:t> dan </w:t></w:r><w:r><w:rPr><w:i/></w:rPr><w:t>miring</w:t></w:r><w:r><w:t>.</w:t></w:r></w:p>
  <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Poin pertama</w:t></w:r></w:p>
  <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Poin kedua</w:t></w:r></w:p>
  <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t>Langkah satu</w:t></w:r></w:p>
  <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t>Langkah dua</w:t></w:r></w:p>
  <w:tbl>
   <w:tr><w:tc><w:p><w:r><w:t>Nama</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Nilai</w:t></w:r></w:p></w:tc></w:tr>
   <w:tr><w:tc><w:p><w:r><w:t>Alpha</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>10</w:t></w:r></w:p></w:tc></w:tr>
   <w:tr><w:tc><w:tcPr><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>Gabungan</w:t></w:r></w:p></w:tc></w:tr>
  </w:tbl>
  <w:p><w:r><w:t>Lihat </w:t></w:r><w:hyperlink r:id="rId5"><w:r><w:t>situs ini</w:t></w:r></w:hyperlink><w:r><w:t>.</w:t></w:r></w:p>
  <w:p><w:r><w:t>Catatan</w:t></w:r><w:r><w:footnoteReference w:id="1"/></w:r></w:p>
  <w:p><w:r><w:drawing><wp:inline><wp:docPr id="1" name="Gambar" descr="Ilustrasi uji"/><a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData><a:blip r:embed="rId7"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>
 </w:body>
</w:document>"#;

    let styles = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
 <w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/></w:style>
 <w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/></w:style>
 <w:style w:type="paragraph" w:styleId="Quote"><w:name w:val="Quote"/></w:style>
</w:styles>"#;

    let numbering = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
 <w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/></w:lvl></w:abstractNum>
 <w:abstractNum w:abstractNumId="1"><w:lvl w:ilvl="0"><w:numFmt w:val="decimal"/></w:lvl></w:abstractNum>
 <w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
 <w:num w:numId="2"><w:abstractNumId w:val="1"/></w:num>
</w:numbering>"#;

    let footnotes = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:footnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
 <w:footnote w:id="0"><w:p><w:r><w:t>separator</w:t></w:r></w:p></w:footnote>
 <w:footnote w:id="1"><w:p><w:r><w:t>Teks catatan kaki.</w:t></w:r></w:p></w:footnote>
</w:footnotes>"#;

    let rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
 <Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.com" TargetMode="External"/>
 <Relationship Id="rId7" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/gambar1.png"/>
</Relationships>"#;

    let core = r#"<?xml version="1.0" encoding="UTF-8"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/">
 <dc:title>Dokumen Uji</dc:title>
</cp:coreProperties>"#;

    write_zip(
        path,
        &[
            ("word/document.xml", document.as_bytes()),
            ("word/styles.xml", styles.as_bytes()),
            ("word/numbering.xml", numbering.as_bytes()),
            ("word/footnotes.xml", footnotes.as_bytes()),
            ("word/_rels/document.xml.rels", rels.as_bytes()),
            ("word/media/gambar1.png", b"\x89PNG\r\n\x1a\nFIXTURE"),
            ("docProps/core.xml", core.as_bytes()),
        ],
    );
}

fn epub_fixture(path: &Path) {
    let container = r#"<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
 <rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>"#;

    let opf = r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id">
 <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
  <dc:title>Buku Uji</dc:title><dc:identifier id="id">urn:uuid:123456</dc:identifier><dc:language>id</dc:language>
 </metadata>
 <manifest>
  <item id="c1" href="chapter1.xhtml" media-type="application/xhtml+xml"/>
  <item id="c2" href="chapter2.xhtml" media-type="application/xhtml+xml"/>
 </manifest>
 <spine><itemref idref="c1"/><itemref idref="c2"/></spine>
</package>"#;

    let chapter1 = r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Bab Satu</title></head>
<body><h1>Bab Satu</h1><p>Isi <strong>pertama</strong>.</p></body></html>"#;

    let chapter2 = r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Bab Dua</title></head>
<body><h2>Bab Dua</h2><ul><li>satu</li><li>dua</li></ul>
<table><tr><th>Kolom</th><th>Nilai</th></tr><tr><td>A</td><td>1</td></tr></table></body></html>"#;

    write_zip(
        path,
        &[
            ("mimetype", b"application/epub+zip"),
            ("META-INF/container.xml", container.as_bytes()),
            ("OEBPS/content.opf", opf.as_bytes()),
            ("OEBPS/chapter1.xhtml", chapter1.as_bytes()),
            ("OEBPS/chapter2.xhtml", chapter2.as_bytes()),
        ],
    );
}

fn xlsx_fixture(path: &Path) {
    let content_types = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
 <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
 <Default Extension="xml" ContentType="application/xml"/>
 <Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
 <Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
</Types>"#;
    let rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
 <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>"#;
    let workbook = r#"<?xml version="1.0" encoding="UTF-8"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
 <sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets>
</workbook>"#;
    let workbook_rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
 <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
</Relationships>"#;
    let sheet = r#"<?xml version="1.0" encoding="UTF-8"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>
 <row r="1"><c r="A1" t="inlineStr"><is><t>Nama</t></is></c><c r="B1" t="inlineStr"><is><t>Nilai</t></is></c></row>
 <row r="2"><c r="A2" t="inlineStr"><is><t>Alpha</t></is></c><c r="B2"><v>10</v></c></row>
 <row r="3"><c r="A3" t="inlineStr"><is><t>Beta</t></is></c><c r="B3"><v>20</v></c></row>
</sheetData></worksheet>"#;

    write_zip(
        path,
        &[
            ("[Content_Types].xml", content_types.as_bytes()),
            ("_rels/.rels", rels.as_bytes()),
            ("xl/workbook.xml", workbook.as_bytes()),
            ("xl/_rels/workbook.xml.rels", workbook_rels.as_bytes()),
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
        ],
    );
}

fn ods_fixture(path: &Path) {
    let content = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.2">
 <office:body><office:spreadsheet>
  <table:table table:name="Lembar1">
   <table:table-row><table:table-cell office:value-type="string"><text:p>Nama</text:p></table:table-cell><table:table-cell office:value-type="string"><text:p>Nilai</text:p></table:table-cell></table:table-row>
   <table:table-row><table:table-cell office:value-type="string"><text:p>Beta</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="42"><text:p>42</text:p></table:table-cell></table:table-row>
  </table:table>
 </office:spreadsheet></office:body>
</office:document-content>"#;
    let manifest = r#"<?xml version="1.0" encoding="UTF-8"?>
<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0">
 <manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.spreadsheet"/>
 <manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/>
</manifest:manifest>"#;

    write_zip(
        path,
        &[
            (
                "mimetype",
                b"application/vnd.oasis.opendocument.spreadsheet",
            ),
            ("META-INF/manifest.xml", manifest.as_bytes()),
            ("content.xml", content.as_bytes()),
        ],
    );
}

fn pptx_fixture(path: &Path) {
    let presentation = r#"<?xml version="1.0" encoding="UTF-8"?>
<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
 <p:sldIdLst>
  <p:sldId id="256" r:id="rId2"/>
  <p:sldId id="257" r:id="rId3"/>
 </p:sldIdLst>
</p:presentation>"#;

    let presentation_rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
 <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide2.xml"/>
 <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/>
</Relationships>"#;

    let slide2 = r#"<?xml version="1.0" encoding="UTF-8"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
 <p:cSld><p:spTree><p:sp><p:txBody>
  <a:p><a:r><a:t>Halo dari slide pertama</a:t></a:r></a:p>
  <a:p><a:pPr lvl="0"><a:buChar char="•"/></a:pPr><a:r><a:t>Poin A</a:t></a:r></a:p>
  <a:p><a:r><a:rPr b="1" i="1"/><a:t>Tebal miring</a:t></a:r></a:p>
 </p:txBody></p:sp></p:spTree></p:cSld>
</p:sld>"#;

    let slide1 = r#"<?xml version="1.0" encoding="UTF-8"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
 <p:cSld><p:spTree>
  <p:sp><p:txBody>
   <a:p><a:r><a:t>Slide kedua</a:t></a:r></a:p>
   <a:p><a:r><a:rPr><a:hlinkClick r:id="rId1"/></a:rPr><a:t>Tautan</a:t></a:r></a:p>
  </p:txBody></p:sp>
  <p:graphicFrame><a:graphic><a:graphicData><a:tbl>
   <a:tr><a:tc><a:txBody><a:p><a:r><a:t>Kolom</a:t></a:r></a:p></a:txBody></a:tc><a:tc><a:txBody><a:p><a:r><a:t>Nilai</a:t></a:r></a:p></a:txBody></a:tc></a:tr>
   <a:tr><a:tc><a:txBody><a:p><a:r><a:t>A</a:t></a:r></a:p></a:txBody></a:tc><a:tc><a:txBody><a:p><a:r><a:t>1</a:t></a:r></a:p></a:txBody></a:tc></a:tr>
  </a:tbl></a:graphicData></a:graphic></p:graphicFrame>
 </p:spTree></p:cSld>
</p:sld>"#;

    let slide1_rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
 <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.com" TargetMode="External"/>
</Relationships>"#;

    let slide2_rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
 <Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide1.xml"/>
</Relationships>"#;

    let notes = r#"<?xml version="1.0" encoding="UTF-8"?>
<p:notes xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
 <p:cSld><p:spTree><p:sp><p:txBody>
  <a:p><a:r><a:t>Catatan pembicara untuk slide pertama.</a:t></a:r></a:p>
 </p:txBody></p:sp></p:spTree></p:cSld>
</p:notes>"#;

    let core = r#"<?xml version="1.0" encoding="UTF-8"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/">
 <dc:title>Presentasi Uji</dc:title>
</cp:coreProperties>"#;

    write_zip(
        path,
        &[
            ("ppt/presentation.xml", presentation.as_bytes()),
            (
                "ppt/_rels/presentation.xml.rels",
                presentation_rels.as_bytes(),
            ),
            ("ppt/slides/slide2.xml", slide2.as_bytes()),
            ("ppt/slides/slide1.xml", slide1.as_bytes()),
            ("ppt/slides/_rels/slide1.xml.rels", slide1_rels.as_bytes()),
            ("ppt/slides/_rels/slide2.xml.rels", slide2_rels.as_bytes()),
            ("ppt/notesSlides/notesSlide1.xml", notes.as_bytes()),
            ("docProps/core.xml", core.as_bytes()),
        ],
    );
}

fn pdf_fixture(path: &Path) {
    use lopdf::content::{Content, Operation};
    use lopdf::{dictionary, Document, Object, Stream};

    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica"
    });
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! { "F1" => font_id }
    });
    let line = |text: &str| Operation::new("Tj", vec![Object::string_literal(text)]);
    let content = Content {
        operations: vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 16.into()]),
            Operation::new("Td", vec![72.into(), 720.into()]),
            line("BAB I PENDAHULUAN"),
            Operation::new("Td", vec![0.into(), (-24).into()]),
            line("1.1 Latar Belakang"),
            Operation::new("Td", vec![0.into(), (-24).into()]),
            line("Ini isi paragraf pertama PDF."),
            Operation::new("ET", vec![]),
        ],
    };
    let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "Contents" => content_id,
        "Resources" => resources_id,
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
    });
    let pages = dictionary! { "Type" => "Pages", "Kids" => vec![page_id.into()], "Count" => 1 };
    doc.objects.insert(pages_id, Object::Dictionary(pages));
    let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog_id);
    doc.save(path).unwrap();
}

fn pdf_pages_fixture(path: &Path, pages: &[&str]) {
    use lopdf::content::{Content, Operation};
    use lopdf::{dictionary, Document, Object, Stream};

    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica"
    });
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! { "F1" => font_id }
    });
    let mut kids = Vec::new();
    for page in pages {
        let mut operations = vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 16.into()]),
            Operation::new("Td", vec![72.into(), 720.into()]),
        ];
        for (index, line) in page.lines().enumerate() {
            if index > 0 {
                operations.push(Operation::new("Td", vec![0.into(), (-24).into()]));
            }
            operations.push(Operation::new("Tj", vec![Object::string_literal(line)]));
        }
        operations.push(Operation::new("ET", vec![]));
        let content = Content { operations };
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "Contents" => content_id,
            "Resources" => resources_id,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        });
        kids.push(page_id.into());
    }
    let count = kids.len() as i64;
    let pages_dict = dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count };
    doc.objects.insert(pages_id, Object::Dictionary(pages_dict));
    let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog_id);
    doc.save(path).unwrap();
}

#[test]
fn pdf_repeated_margins_are_removed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("laporan.pdf");
    pdf_pages_fixture(
        &path,
        &[
            "LAPORAN TAHUNAN\nIsi 1.\n1",
            "LAPORAN TAHUNAN\nIsi 2.\n2",
            "LAPORAN TAHUNAN\nIsi 3.\n3",
            "LAPORAN TAHUNAN\nIsi 4.\n4",
        ],
    );

    let doc = convert_path(&path, &options()).unwrap();
    // Kemunculan pertama (halaman 1) per signature per zona dipertahankan agar
    // heading asli yang juga dipakai sebagai running header tidak hilang.
    assert_eq!(
        doc.body.matches("LAPORAN TAHUNAN").count(),
        1,
        "body: {}",
        doc.body
    );
    for expected in ["Isi 1.", "Isi 2.", "Isi 3.", "Isi 4."] {
        assert!(doc.body.contains(expected), "body: {}", doc.body);
    }
}

#[test]
fn pdf_reports_empty_pages_for_audit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scan.pdf");
    pdf_pages_fixture(&path, &["Isi yang ada.", ""]);

    let opts = ConvertOptions {
        ocr: OcrMode::Off,
        ..options()
    };
    let doc = convert_path(&path, &opts).unwrap();
    assert_eq!(doc.empty_pages, 1);
    assert!(
        doc.markdown.contains("empty_pages: 1"),
        "markdown: {}",
        doc.markdown
    );
}

#[test]
fn pdf_extracts_text_with_heading_heuristics() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("makalah.pdf");
    pdf_fixture(&path);

    let doc = convert_path(&path, &options()).unwrap();
    assert!(
        doc.body.contains("# BAB I PENDAHULUAN"),
        "body: {}",
        doc.body
    );
    assert!(
        doc.body.contains("## 1.1 Latar Belakang"),
        "body: {}",
        doc.body
    );
    assert!(
        doc.body.contains("Ini isi paragraf pertama PDF."),
        "body: {}",
        doc.body
    );
}

#[test]
fn docx_preserves_structure_and_text() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("laporan.docx");
    docx_fixture(&path);

    let doc = convert_path(&path, &options()).unwrap();
    assert_eq!(doc.title, "Dokumen Uji");
    assert_eq!(doc.source_format, SourceFormat::Docx);
    assert!(doc.body.contains("# Bab I Pendahuluan"));
    assert!(doc.body.contains("## 1.1 Latar Belakang"));
    assert!(doc.body.contains("Ini teks **tebal** dan *miring*."));
    assert!(doc.body.contains("- Poin pertama"));
    assert!(doc.body.contains("1. Langkah satu"));
    assert!(doc.body.contains("2. Langkah dua"));
    assert!(doc.body.contains("| Nama | Nilai |"));
    assert!(doc.body.contains("| Alpha | 10 |"));
    assert!(doc.body.contains("| Gabungan |  |"));
    assert!(doc.body.contains("[situs ini](https://example.com)"));
    assert!(doc.body.contains("[^1]"));
    assert!(doc.body.contains("[^1]: Teks catatan kaki."));
    assert!(doc
        .body
        .contains("![Ilustrasi uji](assets/laporan-image-1.png)"));
    assert_eq!(doc.assets.len(), 1);
    assert_eq!(doc.assets[0].relative_path, "assets/laporan-image-1.png");

    assert!(doc.markdown.starts_with("---\ntitle: \"Dokumen Uji\""));
    assert!(doc
        .markdown
        .contains("converted_at: \"2026-12-13 09:51:00\""));
    assert!(doc.markdown.contains("# Peta Baca"));
    assert!(doc
        .markdown
        .contains("[Bab I Pendahuluan](#bab-i-pendahuluan)"));
    assert!(doc
        .markdown
        .contains("  - [1.1 Latar Belakang](#11-latar-belakang)"));
}

#[test]
fn docx_assets_are_written_next_to_markdown() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("laporan.docx");
    docx_fixture(&input);
    let output = dir.path().join("hasil");

    let reports = convert_batch(
        &[input],
        Some(&output),
        &options(),
        OutputPolicy::Overwrite,
        |_| {},
    );

    assert!(reports[0].ok, "{:?}", reports[0].error);
    assert!(output.join("laporan.md").is_file());
    let asset = output.join("assets").join("laporan-image-1.png");
    assert!(asset.is_file());
    assert_eq!(fs::read(asset).unwrap(), b"\x89PNG\r\n\x1a\nFIXTURE");
}

#[test]
fn epub_follows_spine_order_and_keeps_chapters() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("buku.epub");
    epub_fixture(&path);

    let doc = convert_path(&path, &options()).unwrap();
    assert_eq!(doc.title, "Buku Uji");
    assert!(doc.body.contains("# Bab Satu"));
    assert!(doc.body.contains("Isi **pertama**."));
    assert!(doc.body.contains("## Bab Dua"));
    assert!(doc.body.contains("- satu"));
    assert!(doc.body.contains("| Kolom | Nilai |"));
    let first = doc.body.find("# Bab Satu").unwrap();
    let second = doc.body.find("## Bab Dua").unwrap();
    assert!(first < second, "urutan spine harus dipertahankan");
}

#[test]
fn pptx_reads_slides_in_presentation_order() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("presentasi.pptx");
    pptx_fixture(&path);

    let doc = convert_path(&path, &options()).unwrap();
    assert_eq!(doc.title, "Presentasi Uji");
    assert!(doc.body.contains("## Slide 1"));
    assert!(doc.body.contains("## Slide 2"));
    assert!(doc.body.contains("- Poin A"));
    assert!(doc.body.contains("***Tebal miring***"));
    assert!(doc.body.contains("| Kolom | Nilai |"));
    assert!(doc.body.contains("[Tautan](https://example.com)"));
    assert!(doc.body.contains("Catatan Slide"));
    assert!(doc.body.contains("Catatan pembicara untuk slide pertama."));

    // Urutan mengikuti presentation.xml (slide2.xml tampil sebagai Slide 1).
    let first = doc.body.find("Halo dari slide pertama").unwrap();
    let second = doc.body.find("Slide kedua").unwrap();
    assert!(first < second);
}

#[test]
fn xlsx_and_ods_render_each_sheet_as_table() {
    let dir = tempfile::tempdir().unwrap();

    let xlsx = dir.path().join("data.xlsx");
    xlsx_fixture(&xlsx);
    let doc = convert_path(&xlsx, &options()).unwrap();
    assert!(doc.body.contains("# Sheet: Data"));
    assert!(doc.body.contains("| Nama | Nilai |"));
    assert!(doc.body.contains("| Alpha | 10 |"));
    assert!(doc.body.contains("| Beta | 20 |"));

    let ods = dir.path().join("data.ods");
    ods_fixture(&ods);
    let doc = convert_path(&ods, &options()).unwrap();
    assert!(doc.body.contains("# Sheet: Lembar1"));
    assert!(doc.body.contains("| Beta | 42 |"));
}

#[test]
fn csv_detects_delimiter_and_encoding() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("harga.csv");
    // ';' delimiter + Windows-1252 euro sign (0x80).
    fs::write(&path, b"barang;harga\nkopi;\x8010\n").unwrap();

    let doc = convert_path(&path, &options()).unwrap();
    assert!(doc.body.contains("| barang | harga |"));
    assert!(doc.body.contains("| kopi | €10 |"));
}

#[test]
fn html_converts_semantics_to_markdown() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("halaman.html");
    fs::write(
        &path,
        r#"<html><head><title>Halaman Uji</title></head><body>
<h1>Judul</h1><p>Paragraf <em>miring</em> dan <a href="https://example.com">tautan</a>.</p>
<table><tr><th>A</th><th>B</th></tr><tr><td>1</td><td>2</td></tr></table>
</body></html>"#,
    )
    .unwrap();

    let doc = convert_path(&path, &options()).unwrap();
    assert_eq!(doc.title, "Halaman Uji");
    assert!(doc.body.contains("# Judul"));
    assert!(doc.body.contains("*miring*"));
    assert!(doc.body.contains("[tautan](https://example.com)"));
    assert!(doc.body.contains("| A | B |"));
}

#[test]
fn batch_is_parallel_and_keeps_unique_output_names() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("input");
    let output = dir.path().join("output");
    fs::create_dir_all(&input).unwrap();

    fs::write(input.join("catatan.csv"), "a,b\n1,2\n").unwrap();
    fs::write(
        input.join("catatan.html"),
        "<html><body><h1>Catatan</h1><p>halo</p></body></html>",
    )
    .unwrap();

    let inputs = vec![input.join("catatan.csv"), input.join("catatan.html")];
    let reports = convert_batch(
        &inputs,
        Some(&output),
        &options(),
        OutputPolicy::Overwrite,
        |_| {},
    );

    assert_eq!(reports.len(), 2);
    assert!(reports.iter().all(|r| r.ok));
    let names: Vec<String> = reports
        .iter()
        .map(|r| {
            Path::new(r.output_path.as_deref().unwrap())
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert!(names.contains(&"catatan.md".to_string()));
    assert!(names.contains(&"catatan-2.md".to_string()));
}

#[test]
fn unsupported_extension_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data.xyz");
    fs::write(&path, "{}").unwrap();
    let err = convert_path(&path, &options()).unwrap_err();
    assert!(err.to_string().contains("tidak didukung"));
}

#[test]
fn txt_and_md_are_passed_through() {
    let dir = tempfile::tempdir().unwrap();
    let txt = dir.path().join("catatan.txt");
    fs::write(&txt, "Baris pertama.\n\nBaris kedua.\n").unwrap();
    let doc = convert_path(&txt, &options()).unwrap();
    assert!(doc.body.contains("Baris pertama."));
    assert!(doc.body.contains("Baris kedua."));

    // File teks non-UTF8 (Windows-1252) tetap terbaca.
    let latin = dir.path().join("latin.txt");
    fs::write(&latin, b"kopi \x8010").unwrap();
    let doc = convert_path(&latin, &options()).unwrap();
    assert!(doc.body.contains("kopi €10"));

    let md = dir.path().join("ringkas.md");
    fs::write(&md, "# Judul\n\nTeks *miring* tetap.\n").unwrap();
    let doc = convert_path(&md, &options()).unwrap();
    assert!(doc.body.contains("# Judul"));
    assert!(doc.body.contains("Teks *miring* tetap."));
}

#[test]
fn txt_normalizes_ligatures_and_zero_width() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("normal.txt");
    fs::write(&path, "ﬁle a\u{200B}b").unwrap();
    let doc = convert_path(&path, &options()).unwrap();
    assert_eq!(doc.body, "file ab\n");
}

#[test]
fn txt_repairs_mojibake() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mojibake.txt");
    // Isi file adalah UTF-8 (e-acute) yang terbaca sebagai Windows-1252.
    fs::write(&path, "Kopi \u{C3}\u{A9}cer").unwrap();
    let doc = convert_path(&path, &options()).unwrap();
    assert_eq!(doc.body, "Kopi \u{E9}cer\n");
}

#[test]
fn md_input_never_overwrites_itself() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("catatan.md");
    fs::write(&path, "# Asli\n").unwrap();

    let reports = convert_batch(
        std::slice::from_ref(&path),
        None,
        &options(),
        OutputPolicy::Overwrite,
        |_| {},
    );
    assert!(reports[0].ok, "{:?}", reports[0].error);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "# Asli\n",
        "file sumber utuh"
    );
    let output = reports[0].output_path.as_deref().unwrap();
    assert!(output.ends_with("catatan-2.md"), "output: {output}");
}
