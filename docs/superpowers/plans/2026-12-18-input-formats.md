# Format Input Baru Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Markdoit bisa mengonversi TXT, MD, JSON, JSONL, XML, SRT, VTT, dan gambar (OCR) menjadi Markdown dengan kebijakan integritas yang sama seperti format yang sudah ada.

**Architecture:** Setiap format baru menjadi satu modul extractor kecil di `crates/markdoit-core/src/convert/` yang mengembalikan `RawDocument`; `SourceFormat` di `model.rs` menjadi titik dispatch. Helper teks bersama (decoding encoding dan fenced code block) dipindah ke lokasi bersama agar dipakai ulang. OCR gambar memakai engine Windows yang sudah dipakai PDF, dengan engine/stream dipisah menjadi helper bersama.

**Tech Stack:** Rust 2021, `serde_json` (sudah ada di workspace dependencies), `encoding_rs`, `windows` crate (`Media_Ocr`, `Graphics_Imaging`, `Storage_Streams`) untuk OCR.

**Spec:** Desain disetujui lewat percakapan dengan pengguna (tidak ada file spec terpisah): batch 1 = TXT, MD, JSON, JSONL, XML, SRT, VTT, gambar; ditunda = EML/MSG, RTF, audio/video.

## Global Constraints

- Kebijakan integritas: tidak ada teks yang diringkas, ditafsirkan ulang, atau ditulis ulang model bahasa. Ekstraksi apa adanya, Rust hanya menambah struktur Markdown.
- Output deterministik: urutan field frontmatter tetap, tidak ada timestamp baru selain `converted_at` yang sudah ada.
- Error selalu lewat `MarkdoitError` dengan format dan path: `MarkdoitError::parse("<FORMAT>", path_label, pesan)`.
- Tidak ada dependency eksternal baru: `serde_json`, `encoding_rs`, `windows` sudah tersedia.
- OCR hanya di Windows (`#[cfg(windows)]`), dengan pesan jelas di platform lain.
- Komentar dan pesan pengguna berbahasa Indonesia, mengikuti gaya modul yang ada.
- Lingkungan ini **bukan git repo**: langkah commit dihilangkan; verifikasi = `cargo test` dan `cargo clippy --all-targets`.

## Review Focus

- `.md` input di folder yang sama dengan output: konversi tidak boleh menimpa file sumbernya sendiri.
- Konten yang mengandung deretan backtick (mis. string JSON `"```"`): fenced code block harus tetap utuh.
- Subtitle aneh (CRLF, cue tanpa indeks, blok tanpa teks, timestamp di tengah blok): tidak boleh panic saat slicing.
- File teks non-UTF8 (Windows-1252): karakter tidak boleh hilang diam-diam.
- Gambar yang tidak bisa didekode: error jelas menyebut IMAGE, bukan panic atau output kosong.

---

### Task 1: Varian `SourceFormat`, decoding teks bersama, dan extractor TXT/MD

**Files:**
- Modify: `crates/markdoit-core/src/model.rs`
- Modify: `crates/markdoit-core/src/convert/mod.rs`
- Modify: `crates/markdoit-core/src/convert/csv_doc.rs`
- Modify: `crates/markdoit-core/src/error.rs`
- Create: `crates/markdoit-core/src/convert/text_doc.rs`
- Test: `crates/markdoit-core/tests/convert_formats.rs`

**Interfaces:**
- Consumes: `RawDocument::new(title: Option<String>, body: String)`.
- Produces:
  - `SourceFormat` varian baru: `Txt, Md, Json, Jsonl, Xml, Srt, Vtt, Image` (semua match `from_extension`, `label`, `extension` diperbarui).
  - `pub(super) fn decode_text(bytes: &[u8]) -> Cow<'_, str>` di `convert/mod.rs` (dipindah dari `csv_doc.rs`).
  - `pub(super) fn text_doc::convert(bytes: &[u8]) -> Result<RawDocument>`.

- [ ] **Step 1: Write the failing test** di `convert_formats.rs`

```rust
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
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p markdoit-core --test convert_formats txt_and_md -- --nocapture`
Expected: FAIL - `.txt` ditolak sebagai format tidak didukung.

- [ ] **Step 3: Implement**

`model.rs`: tambahkan 8 varian ke `SourceFormat`; `from_extension` memetakan:
`txt` -> Txt; `md | markdown` -> Md; `json` -> Json; `jsonl | ndjson` -> Jsonl; `xml` -> Xml; `srt` -> Srt; `vtt` -> Vtt; `png | jpg | jpeg | bmp | tif | tiff` -> Image.
`label()`: `TXT, MD, JSON, JSONL, XML, SRT, VTT, IMAGE`. `extension()`: `txt, md, json, jsonl, xml, srt, vtt, png`.

`convert/mod.rs`: pindahkan `decode_text` dari `csv_doc.rs` apa adanya (`pub(super)`), tambah `mod text_doc;`, dan dispatch:

```rust
SourceFormat::Txt | SourceFormat::Md => text_doc::convert(bytes)?,
```

`error.rs`: perbarui pesan `UnsupportedFormat` agar menyebut daftar format baru.

`text_doc.rs`:

```rust
pub(super) fn convert(bytes: &[u8]) -> Result<RawDocument> {
    Ok(RawDocument::new(None, super::decode_text(bytes).into_owned()))
}
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p markdoit-core --test convert_formats` dan `cargo test -p markdoit-core` (unit csv tetap lulus dengan `decode_text` di lokasi baru).
Expected: PASS.

---

### Task 2: JSON / JSONL extractor

**Files:**
- Create: `crates/markdoit-core/src/convert/json_doc.rs`
- Modify: `crates/markdoit-core/src/convert/mod.rs`
- Modify: `crates/markdoit-core/src/markdown.rs`
- Test: `crates/markdoit-core/tests/convert_formats.rs`

**Interfaces:**
- Consumes: `decode_text`, `markdown::fenced_block`.
- Produces:
  - `pub fn fenced_block(content: &str, language: &str) -> String` di `markdown.rs`.
  - `pub(super) fn json_doc::convert(bytes: &[u8], path_label: &str, format: SourceFormat) -> Result<RawDocument>`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn json_is_pretty_printed_in_fenced_block() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data.json");
    fs::write(&path, r#"{"a":1,"b":[2,3]}"#).unwrap();
    let doc = convert_path(&path, &options()).unwrap();
    assert!(doc.body.contains("```json"));
    assert!(doc.body.contains("\"a\": 1"));
}

#[test]
fn invalid_json_reports_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rusak.json");
    fs::write(&path, "{bukan json").unwrap();
    let err = convert_path(&path, &options()).unwrap_err();
    assert!(err.to_string().contains("JSON"));
}

#[test]
fn jsonl_preserves_lines_when_any_line_is_invalid() {
    let dir = tempfile::tempdir().unwrap();
    let valid = dir.path().join("baris.jsonl");
    fs::write(&valid, "{\"a\":1}\n{\"b\":2}\n").unwrap();
    let doc = convert_path(&valid, &options()).unwrap();
    assert!(doc.body.contains("\"a\": 1"));

    let mixed = dir.path().join("campur.jsonl");
    fs::write(&mixed, "{\"a\":1}\nbukan json\n").unwrap();
    let doc = convert_path(&mixed, &options()).unwrap();
    assert!(doc.body.contains("bukan json"));
    assert!(doc.body.contains("{\"a\":1}"), "baris asli dipertahankan utuh");
}

#[test]
fn fence_grows_when_content_contains_backticks() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("kode.json");
    fs::write(&path, r#"{"snippet":"```rust"}"#).unwrap();
    let doc = convert_path(&path, &options()).unwrap();
    assert!(doc.body.starts_with("````json"), "body:\n{}", doc.body);
    assert!(doc.body.contains("```rust"));
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cargo test -p markdoit-core --test convert_formats json`
Expected: FAIL - format tidak didukung.

- [ ] **Step 3: Implement**

`markdown::fenced_block`: hitung deretan backtick terpanjang di `content`; fence = `"`"` diulang `max(3, longest + 1)`; hasil `fence + language + "\n" + content.trim_end_matches('\n') + "\n" + fence + "\n"`.

`json_doc::convert`:
- `Json`: parse `serde_json::Value` (error -> `MarkdoitError::parse("JSON", ...)`), `to_string_pretty`, bungkus `fenced_block(&pretty, "json")`.
- `Jsonl`: semua baris non-kosong harus valid; bila **semua** valid -> pretty-print tiap baris lalu gabung dengan baris kosong; bila ada satu saja yang invalid -> pakai teks asli apa adanya di dalam fence (tidak ada data yang hilang). Baris kosong di akhir diabaikan.

Dispatch di `convert/mod.rs`:

```rust
SourceFormat::Json | SourceFormat::Jsonl => json_doc::convert(bytes, &source_file, format)?,
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p markdoit-core --test convert_formats json`
Expected: PASS.

---

### Task 3: XML extractor

**Files:**
- Create: `crates/markdoit-core/src/convert/xml_doc.rs`
- Modify: `crates/markdoit-core/src/convert/mod.rs`
- Test: `crates/markdoit-core/tests/convert_formats.rs`

**Interfaces:**
- Consumes: `decode_text`, `markdown::fenced_block`.
- Produces: `pub(super) fn xml_doc::convert(bytes: &[u8]) -> Result<RawDocument>`.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn xml_is_kept_verbatim_in_fenced_block() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data.xml");
    fs::write(&path, "<?xml version=\"1.0\"?>\n<akar><item a=\"1\">Nilai</item></akar>\n").unwrap();
    let doc = convert_path(&path, &options()).unwrap();
    assert!(doc.body.starts_with("```xml"));
    assert!(doc.body.contains("<?xml version=\"1.0\"?>"));
    assert!(doc.body.contains("<item a=\"1\">Nilai</item>"));
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cargo test -p markdoit-core --test convert_formats xml_is`
Expected: FAIL.

- [ ] **Step 3: Implement**

```rust
pub(super) fn convert(bytes: &[u8]) -> Result<RawDocument> {
    let text = super::decode_text(bytes);
    Ok(RawDocument::new(None, markdown::fenced_block(&text, "xml")))
}
```

Dispatch: `SourceFormat::Xml => xml_doc::convert(bytes)?,`

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p markdoit-core --test convert_formats xml_is`
Expected: PASS.

---

### Task 4: Subtitle extractor SRT / VTT

**Files:**
- Create: `crates/markdoit-core/src/convert/subtitle.rs`
- Modify: `crates/markdoit-core/src/convert/mod.rs`
- Test: `crates/markdoit-core/tests/convert_formats.rs`

**Interfaces:**
- Consumes: `decode_text`.
- Produces: `pub(super) fn subtitle::convert(bytes: &[u8], format: SourceFormat) -> Result<RawDocument>`.

Aturan format (dibagi dua fungsi internal `srt_cues(text) -> Vec<String>` dan `vtt_cues(text) -> Vec<String>`):
- Blok dipisah baris kosong; CRLF dinormalisasi dulu.
- SRT: baris berisi `-->` menandai awal teks; baris sebelum itu (indeks cue) dibuang; sisa baris digabung dengan spasi menjadi satu paragraf per cue.
- VTT: blok `WEBVTT`, `NOTE`, `STYLE`, `REGION` dilewati; baris berisi `-->` boleh diikuti setting (abaikan); baris tepat sebelum timestamp yang bukan timestamp adalah cue id (dibuang).
- Cue tanpa teks dilewati; teks cue dikeluarkan apa adanya (tag inline seperti `<i>` tidak diubah).

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn srt_and_vtt_cues_become_paragraphs() {
    let dir = tempfile::tempdir().unwrap();
    let srt = dir.path().join("video.srt");
    fs::write(
        &srt,
        "1\r\n00:00:01,000 --> 00:00:04,000\r\nHalo dunia\r\n\r\n2\r\n00:00:05,000 --> 00:00:07,000\r\nBaris dua\r\nmelanjut\r\n\r\n3\r\n00:00:08,000 --> 00:00:09,000\r\n\r\n",
    )
    .unwrap();
    let doc = convert_path(&srt, &options()).unwrap();
    assert!(doc.body.contains("Halo dunia"));
    assert!(doc.body.contains("Baris dua melanjut"));

    let vtt = dir.path().join("video.vtt");
    fs::write(
        &vtt,
        "WEBVTT\n\nNOTE komentar\n\ncue-1\n00:00.000 --> 00:02.000 align:middle\nDari VTT\n",
    )
    .unwrap();
    let doc = convert_path(&vtt, &options()).unwrap();
    assert!(doc.body.contains("Dari VTT"));
    assert!(!doc.body.contains("komentar"));
    assert!(!doc.body.contains("align"));
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cargo test -p markdoit-core --test convert_formats srt_and_vtt`
Expected: FAIL.

- [ ] **Step 3: Implement** sesuai aturan di atas; dispatch:

```rust
SourceFormat::Srt | SourceFormat::Vtt => subtitle::convert(bytes, format)?,
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p markdoit-core --test convert_formats srt_and_vtt`
Expected: PASS.

---

### Task 5: Gambar via OCR Windows

**Files:**
- Modify: `crates/markdoit-core/src/convert/ocr.rs`
- Create: `crates/markdoit-core/src/convert/image.rs`
- Modify: `crates/markdoit-core/src/convert/mod.rs`
- Test: `crates/markdoit-core/tests/ocr.rs`

**Interfaces:**
- Consumes: `ExtractionMethod`, `RawDocument`, fixture `tests/fixtures/scan-page.jpg`.
- Produces (di `ocr.rs`):
  - `fn create_ocr_engine() -> Result<(windows::Media::Ocr::OcrEngine, String)>` (cfg windows; nama engine `windows-media-ocr/<language>`).
  - `fn stream_from_bytes(bytes: &[u8]) -> Result<windows::Storage::Streams::InMemoryRandomAccessStream>` (cfg windows).
  - `pub(super) fn ocr_image(bytes: &[u8]) -> Result<OcrOutput>` (cfg windows; non-windows: error "OCR gambar saat ini hanya tersedia di Windows 11.").
- Produces (di `image.rs`): `pub(super) fn convert(bytes: &[u8], path_label: &str) -> Result<RawDocument>`.

Perilaku: `ocr_image` membuat decoder bitmap dari stream, mengambil `SoftwareBitmap`, menjalankan `RecognizeAsync`, mengembalikan `OcrOutput { page_count: 1, engine, texts: vec![(0, normalize_ocr_text(...))] }`. `image::convert` memetakan hasilnya ke `RawDocument` dengan `page_count = Some(1)`, `ocr_pages = 1`, `extraction = ExtractionMethod::Ocr`, `ocr_engine = Some(engine)`; error OCR dibungkus `MarkdoitError::parse("IMAGE", path_label, ...)`.

Refactor `ocr_pages` (PDF) agar memakai `create_ocr_engine` dan `stream_from_bytes` yang sama - perilaku tidak berubah.

- [ ] **Step 1: Write the failing test** di `tests/ocr.rs`

```rust
#[test]
fn image_file_is_ocrd_end_to_end() {
    let jpeg = fixture_jpeg();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scan.jpg");
    std::fs::write(&path, &jpeg).unwrap();

    let opts = ConvertOptions {
        timestamp: Some("2026-12-13 10:00:00".to_string()),
        ..ConvertOptions::default()
    };
    let reports = convert_batch(&[path], Some(dir.path()), &opts, OutputPolicy::Overwrite, |_| {});
    let report = &reports[0];
    if let Some(error) = &report.error {
        if error.contains("tidak ada bahasa OCR") {
            eprintln!("dilewati: language pack OCR tidak terpasang");
            return;
        }
        panic!("konversi gambar gagal: {error}");
    }
    assert!(report.ocr_pages >= 1);
    let output = std::fs::read_to_string(dir.path().join("scan.md")).unwrap();
    assert!(output.contains("LAPORAN HASIL SCAN"), "output:\n{output}");
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cargo test -p markdoit-core --test ocr image_file`
Expected: FAIL - `.jpg` tidak didukung.

- [ ] **Step 3: Implement** sesuai Interfaces; dispatch:

```rust
SourceFormat::Image => image::convert(bytes, &source_file)?,
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p markdoit-core --test ocr` (3 test OCR PDF lama tetap lulus).
Expected: PASS.

Tambahan test gambar rusak (decoder menolak -> error jelas, bukan panic):

```rust
#[test]
fn unreadable_image_reports_clear_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rusak.png");
    std::fs::write(&path, b"bukan gambar").unwrap();
    let opts = ConvertOptions::default();
    let reports = convert_batch(&[path], Some(dir.path()), &opts, OutputPolicy::Overwrite, |_| {});
    let error = reports[0].error.as_deref().expect("harus gagal");
    assert!(error.contains("IMAGE"), "error harus menyebut format: {error}");
}
```

---

### Task 6: .md input tidak menimpa file sumbernya

**Files:**
- Modify: `crates/markdoit-core/src/convert/mod.rs` (`plan_output_paths`)
- Test: `crates/markdoit-core/tests/convert_formats.rs`

**Interfaces:**
- Consumes: `plan_output_paths(inputs: &[PathBuf], output_dir: Option<&Path>, policy: OutputPolicy) -> Vec<PathBuf>`.
- Produces: perilaku baru - semua path input dianggap "sudah dipakai" saat menghitung nama unik.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn md_input_never_overwrites_itself() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("catatan.md");
    fs::write(&path, "# Asli\n").unwrap();

    let reports = convert_batch(&[path.clone()], None, &options(), OutputPolicy::Overwrite, |_| {});
    assert!(reports[0].ok, "{:?}", reports[0].error);
    assert_eq!(fs::read_to_string(&path).unwrap(), "# Asli\n", "file sumber utuh");
    let output = reports[0].output_path.as_deref().unwrap();
    assert!(output.ends_with("catatan-2.md"), "output: {output}");
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cargo test -p markdoit-core --test convert_formats md_input_never`
Expected: FAIL - file sumber berubah / output menimpa input.

- [ ] **Step 3: Implement**

Di `plan_output_paths`, inisialisasi `used` dengan semua path input:

```rust
let mut used: HashSet<String> = inputs.iter().map(|input| path_key(input)).collect();
```

(Tidak berpengaruh untuk format non-`.md` karena ekstensi output berbeda.)

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p markdoit-core --test convert_formats md_input_never`
Expected: PASS.

---

### Task 7: Daftar ekstensi GUI dan dokumentasi

**Files:**
- Modify: `apps/markdoit-desktop/src/lib.rs` (`FILTER_EXTENSIONS`)
- Modify: `apps/markdoit-desktop/ui/app.js` (`SUPPORTED`)
- Modify: `README.md`

**Interfaces:**
- Consumes: `SourceFormat::from_extension` sebagai sumber kebenaran daftar ekstensi.
- Produces: GUI menerima semua ekstensi baru; README akurat.

- [ ] **Step 1: Update daftar ekstensi**

Tambahkan ke kedua daftar: `txt, md, markdown, json, jsonl, ndjson, xml, srt, vtt, png, jpg, jpeg, bmp, tif, tiff`.

- [ ] **Step 2: Build dan jalankan seluruh test**

Run: `cargo build --workspace` lalu `cargo test --workspace`
Expected: semua lulus.

- [ ] **Step 3: Update README**

Perbarui: jumlah format sumber di bagian Fitur, tabel Stack bila perlu, tabel Catatan per Format (TXT/MD/JSON/XML/SRT/VTT/IMAGE), bagian CLI bila menyebut daftar format, dan bagian Testing (test baru).
