//! Integration test OCR end-to-end: PDF hasil scan (halaman berisi gambar
//! tanpa lapisan teks) harus dikonversi lewat OCR Windows menjadi Markdown.
//!
//! Berjalan hanya di Windows dengan language pack OCR terpasang; bila tidak
//! ada engine OCR, test dilewati dengan pesan alih-alih gagal.

#![cfg(windows)]

use std::path::Path;

use markdoit_core::{convert_batch, ConvertOptions, OutputPolicy};

fn fixture_jpeg() -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/scan-page.jpg");
    std::fs::read(path).expect("fixture gambar scan ada")
}

/// PDF satu halaman berisi gambar JPEG saja (tanpa teks), opsional terenkripsi
/// dengan owner password (user password kosong).
fn scanned_pdf_fixture(
    path: &Path,
    jpeg: &[u8],
    width: i64,
    height: i64,
    encrypt: bool,
    broken_extra_stream: bool,
) {
    use lopdf::content::{Content, Operation};
    use lopdf::{dictionary, Document, Object, Stream};

    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let image_id = doc.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => width,
            "Height" => height,
            "ColorSpace" => "DeviceRGB",
            "BitsPerComponent" => 8,
            "Filter" => "DCTDecode",
        },
        jpeg.to_vec(),
    ));
    let resources_id = doc.add_object(dictionary! {
        "XObject" => dictionary! { "Im1" => image_id }
    });
    let content = Content {
        operations: {
            let mut ops = Vec::new();
            if broken_extra_stream {
                // Operasi teks dengan font yang tidak ada di resources:
                // pdf-extract panic, renderer Windows mengabaikannya.
                ops.push(Operation::new("BT", vec![]));
                ops.push(Operation::new("Tf", vec!["F9".into(), 12.into()]));
                ops.push(Operation::new("Tj", vec![Object::string_literal("halo")]));
                ops.push(Operation::new("ET", vec![]));
            }
            ops.push(Operation::new("q", vec![]));
            ops.push(Operation::new(
                "cm",
                vec![
                    612.into(),
                    0.into(),
                    0.into(),
                    792.into(),
                    0.into(),
                    0.into(),
                ],
            ));
            ops.push(Operation::new("Do", vec!["Im1".into()]));
            ops.push(Operation::new("Q", vec![]));
            ops
        },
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
    if encrypt {
        use lopdf::{EncryptionState, EncryptionVersion, Permissions};
        // Trailer /ID wajib ada sebelum enkripsi (dipakai algoritma kunci).
        doc.trailer.set(
            "ID",
            vec![
                Object::string_literal(b"markdoit-fixture-0001".as_slice()),
                Object::string_literal(b"markdoit-fixture-0001".as_slice()),
            ],
        );
        let version = EncryptionVersion::V2 {
            document: &doc,
            owner_password: "pemilik",
            user_password: "",
            key_length: 128,
            permissions: Permissions::all(),
        };
        let state = EncryptionState::try_from(version).unwrap();
        doc.encrypt(&state).unwrap();
    }
    doc.save(path).unwrap();
}

fn run_scan_case(encrypt: bool, broken_extra_stream: bool) {
    let jpeg = fixture_jpeg();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scan.pdf");
    scanned_pdf_fixture(&path, &jpeg, 1240, 1754, encrypt, broken_extra_stream);

    let opts = ConvertOptions {
        timestamp: Some("2026-12-13 10:00:00".to_string()),
        ..ConvertOptions::default()
    };
    let reports = convert_batch(
        &[path],
        Some(dir.path()),
        &opts,
        OutputPolicy::Overwrite,
        |_| {},
    );
    let report = &reports[0];
    if let Some(error) = &report.error {
        if error.contains("tidak ada bahasa OCR") {
            eprintln!("dilewati: language pack OCR tidak terpasang");
            return;
        }
        panic!("konversi scan gagal: {error}");
    }
    assert!(report.ok);
    assert!(report.ocr_pages >= 1, "halaman scan harus lewat OCR");

    let output = std::fs::read_to_string(dir.path().join("scan.md")).unwrap();
    assert!(
        output.contains("LAPORAN HASIL SCAN"),
        "teks hasil scan tidak terbaca:\n{output}"
    );
    assert!(
        output.contains("extraction: \"ocr\""),
        "frontmatter harus mencatat metode OCR:\n{output}"
    );
}

#[test]
fn scanned_pdf_is_ocrd_end_to_end() {
    run_scan_case(false, false);
}

#[test]
fn encrypted_scanned_pdf_is_ocrd_end_to_end() {
    run_scan_case(true, false);
}

/// Lapisan teks yang membuat pdf-extract panic tidak boleh menggagalkan file:
/// OCR Windows tetap dijalankan.
#[test]
fn broken_text_layer_falls_back_to_ocr() {
    run_scan_case(false, true);
}

/// Gambar scan (JPEG) dikonversi langsung sebagai gambar lewat OCR, tanpa PDF.
#[test]
fn scanned_jpeg_is_ocrd_end_to_end() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scan.jpg");
    std::fs::write(&path, fixture_jpeg()).unwrap();

    let opts = ConvertOptions {
        timestamp: Some("2026-12-13 10:00:00".to_string()),
        ..ConvertOptions::default()
    };
    let reports = convert_batch(
        &[path],
        Some(dir.path()),
        &opts,
        OutputPolicy::Overwrite,
        |_| {},
    );
    let report = &reports[0];
    if let Some(error) = &report.error {
        if error.contains("tidak ada bahasa OCR") {
            eprintln!("dilewati: language pack OCR tidak terpasang");
            return;
        }
        panic!("konversi scan gambar gagal: {error}");
    }
    assert!(report.ok);
    assert!(report.ocr_pages >= 1, "gambar scan harus lewat OCR");

    let output = std::fs::read_to_string(dir.path().join("scan.md")).unwrap();
    assert!(
        output.contains("LAPORAN HASIL SCAN"),
        "teks hasil scan tidak terbaca:\n{output}"
    );
}

/// Gambar rusak harus menjadi error parse IMAGE yang jelas, bukan panic.
#[test]
fn broken_image_reports_image_parse_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rusak.png");
    std::fs::write(&path, b"bukan gambar").unwrap();

    let reports = convert_batch(
        &[path],
        Some(dir.path()),
        &ConvertOptions::default(),
        OutputPolicy::Overwrite,
        |_| {},
    );
    let error = reports[0].error.as_deref().unwrap_or_default();
    assert!(
        error.contains("IMAGE"),
        "error gambar rusak harus menyebut IMAGE: {error}"
    );
}
