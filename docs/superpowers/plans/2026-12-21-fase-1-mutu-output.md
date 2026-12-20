# Fase 1 Mutu Output Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Meningkatkan mutu output Markdown: audit halaman kosong (zero-truncation), pembuangan header/footer PDF yang berulang, dan normalisasi teks (ligatur, zero-width, mojibake konservatif).

**Architecture:** Audit menambah field `empty_pages` ke `RawDocument` → `ConvertedDocument` → `ConvertReport` → frontmatter. Pembersihan margin adalah fungsi murni di `pdf.rs` yang bekerja pada `Vec<String>` halaman setelah OCR. Normalisasi teks adalah fungsi murni di `markdown.rs` yang diterapkan sekali di `assemble()` untuk semua format.

**Tech Stack:** Rust 2021, `regex` (sudah ada), tanpa dependency baru.

**Spec:** Roadmap `C:\Users\chagg\.opencode\plan\2026-12-20-roadmap-fitur-markdoit.md` (Fase 1: #10, #7, #15).

## Global Constraints

- Kebijakan integritas: tidak ada teks yang ditulis ulang atau ditafsirkan. Normalisasi hanya boleh menyentuh karakter tak terlihat, ligatur tipografis, dan pemulihan encoding rusak yang terverifikasi; tanda kutip/gaya tipografi dibiarkan.
- Semua pesan dan komentar berbahasa Indonesia, mengikuti gaya modul yang ada.
- Error lewat `MarkdoitError` dengan format dan path.
- Output deterministik: urutan field frontmatter tetap, tidak ada timestamp baru.
- Test yang perlu OCR harus di-skip bila language pack tidak tersedia (pola di `tests/ocr.rs`).
- Commit per task dengan pesan berbahasa Indonesia.

## Review Focus

- Baris tepi yang mirip judul asli (mis. heading bab yang juga muncul di footer) tidak boleh terhapus sampai halaman kehilangan isi.
- Halaman yang seluruh isinya memang hanya satu baris judul tidak boleh dikosongkan oleh pembersihan margin.
- Normalisasi mojibake tidak boleh merusak teks yang sudah benar (mis. "Ã" yang memang bagian dari nama).
- Nomor halaman romawi/desimal harus dianggap satu kelas yang sama.
- Input non-UTF8 (Windows-1252) tetap utuh setelah normalisasi.

---

### Task 1: Normalisasi teks (ligatur, zero-width, mojibake konservatif)

**Files:**
- Modify: `crates/markdoit-core/src/markdown.rs`
- Modify: `crates/markdoit-core/src/convert/mod.rs` (`assemble`)
- Test: unit di `markdown.rs`; integrasi di `crates/markdoit-core/tests/convert_formats.rs`

**Interfaces:**
- Produces: `pub fn normalize_text(input: &str) -> String` di `markdown.rs`.
- Consumes: `markdown::normalize_newlines` sudah ada.

Aturan:
- Ligatur: `ﬀ→ff ﬃ→ffi ﬄ→ffl ﬁ→fi ﬂ→fl ﬅ→st ﬆ→st`.
- Zero-width: buang `U+200B`, `U+2060`, `U+FEFF` (BOM di tengah teks), `U+00AD` (soft hyphen). `U+200C`/`U+200D` (ZWNJ/ZWJ) dibiarkan karena bermakna di beberapa aksara.
- Mojibake konservatif: bila teks memuat salah satu pola `"Ã"`, `"Â"`, `"â€"` dan hasil `windows-1252 → bytes → UTF-8` valid serta jumlah karakter pengganti (`U+FFFD`) tidak bertambah, pakai hasil re-decode. Selain itu biarkan.
- Urutan: mojibake → ligatur → zero-width. Terapkan pada `raw.body` di `assemble()` sebelum `trim_blank_edges`.

- [ ] **Step 1: Write the failing tests** di `markdown.rs`

```rust
#[test]
fn normalizes_ligatures_and_zero_width() {
    assert_eq!(normalize_text("ﬁle ﬂow ﬃx"), "file flow ffix");
    assert_eq!(normalize_text("a\u{200B}b\u{FEFF}c\u{00AD}d"), "abcd");
    assert_eq!(normalize_text("x\u{200D}y"), "x\u{200D}y"); // ZWJ dipertahankan
}

#[test]
fn repairs_verified_mojibake_only() {
    // "â€œkutipanâ€\u{9d}" adalah UTF-8 yang dibaca sebagai Windows-1252.
    assert_eq!(normalize_text("â€œhaloâ€\u{9d}"), "“halo”");
    // Teks yang sudah benar tidak diubah.
    assert_eq!(normalize_text("Ã adalah huruf Portugis."), "Ã adalah huruf Portugis.");
    assert_eq!(normalize_text("teks biasa"), "teks biasa");
}
```

Catatan: kasus kedua `Ã` sendirian adalah Windows-1252 yang tidak valid sebagai UTF-8 berpasangan, jadi re-decode harus gagal dan teks dibiarkan. Sesuaikan test dengan perilaku yang benar setelah dicoba - nilai yang diuji adalah: mojibake nyata diperbaiki, teks benar tidak berubah.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p markdoit-core --lib markdown`
Expected: FAIL - `normalize_text` belum ada.

- [ ] **Step 3: Implement `normalize_text`** di `markdown.rs` dan panggil di `assemble()`

```rust
pub fn normalize_text(input: &str) -> String { /* sesuai aturan di atas */ }
```

Di `assemble`: `raw.body = markdown::trim_blank_edges(&markdown::normalize_newlines(&markdown::normalize_text(&raw.body)));`

- [ ] **Step 4: Tambah test integrasi** di `convert_formats.rs`

```rust
#[test]
fn converted_output_has_normalized_text() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("teks.txt");
    fs::write(&path, "ﬁle a\u{200B}b").unwrap();
    let doc = convert_path(&path, &options()).unwrap();
    assert!(doc.body.contains("file ab"));
}
```

- [ ] **Step 5: Run all tests**

Run: `cargo test -p markdoit-core` lalu `cargo clippy -p markdoit-core --all-targets`
Expected: PASS, tanpa warning.

- [ ] **Step 6: Commit**

```powershell
git add -A; git commit -m "Normalisasi teks: ligatur, zero-width, dan mojibake konservatif"
```

---

### Task 2: Buang header/footer berulang pada PDF

**Files:**
- Modify: `crates/markdoit-core/src/convert/pdf.rs`
- Test: unit di `pdf.rs`; integrasi di `crates/markdoit-core/tests/convert_formats.rs`

**Interfaces:**
- Produces: `fn strip_repeated_margins(pages: &mut [String]) -> usize` (jumlah baris yang dibuang), dipanggil di `convert()` setelah `merge_ocr` dan sebelum perakitan body.
- Consumes: `Vec<String>` halaman hasil `merge_ocr`.

Aturan:
- Hanya bila `pages.len() >= 3`.
- Kandidat: 2 baris non-kosong pertama dan 2 terakhir setiap halaman.
- Signature baris: trim, lowercase, setiap deret digit → `#`, spasi dirapatkan. Baris yang seluruhnya angka atau angka romawi kecil (`12`, `iv`, `xiv`) memakai signature `__nomor__` sehingga nomor romawi dan desimal dianggap satu kelas. Baris campuran seperti `Halaman 3 dari 40` menjadi `halaman # dari #`.
- Threshold: muncul di `max(3, 30% halaman)` halaman berbeda pada zona yang sama (atas/bawah).
- Jangan pernah mengosongkan halaman: bila setelah pembuangan isi halaman menjadi kosong, kembalikan aslinya untuk halaman itu.
- Hanya baris di zona tepi yang boleh dibuang - isi tengah tidak tersentuh.

- [ ] **Step 1: Write the failing unit test** di `pdf.rs`

```rust
#[test]
fn strips_repeated_headers_and_page_numbers() {
    let mut pages: Vec<String> = (1..=5)
        .map(|n| format!("LAPORAN TAHUNAN\nIsi halaman {n}.\n{n}"))
        .collect();
    let removed = strip_repeated_margins(&mut pages);
    assert!(removed > 0);
    assert_eq!(pages[0], "Isi halaman 1.");
    assert_eq!(pages[4], "Isi halaman 5.");
}

#[test]
fn keeps_unique_edge_lines_and_never_empties_page() {
    let mut pages = vec![
        "Judul Sekali Saja\nIsi A.".to_string(),
        "Isi B.".to_string(),
        "Isi C.".to_string(),
    ];
    strip_repeated_margins(&mut pages);
    assert!(pages[0].contains("Judul Sekali Saja"));

    // Halaman yang hanya berisi baris berulang tidak boleh dikosongkan.
    let mut pages = vec![
        "Judul\n1".to_string(),
        "Judul\n2".to_string(),
        "Judul\n3".to_string(),
    ];
    strip_repeated_margins(&mut pages);
    assert!(pages.iter().all(|p| !p.trim().is_empty()));
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cargo test -p markdoit-core --lib pdf::tests`
Expected: FAIL - fungsi belum ada.

- [ ] **Step 3: Implement `strip_repeated_margins`** dan panggil di `convert()`

Setelah merge_ocr, sebelum loop perakitan body:

```rust
let _ = strip_repeated_margins(&mut pages);
```

- [ ] **Step 4: Test integrasi** dengan PDF multi-halaman

Tambahkan helper `pdf_pages_fixture(path, pages: &[&str])` di `convert_formats.rs` mengikuti `pdf_fixture` yang ada (lopdf, satu halaman per entri, teks per halaman `HEADER\nisi\nFOOTER`).

```rust
#[test]
fn pdf_repeated_margins_are_removed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("laporan.pdf");
    pdf_pages_fixture(&path, &[
        "LAPORAN TAHUNAN\nIsi satu.\n1",
        "LAPORAN TAHUNAN\nIsi dua.\n2",
        "LAPORAN TAHUNAN\nIsi tiga.\n3",
        "LAPORAN TAHUNAN\nIsi empat.\n4",
    ]);
    let doc = convert_path(&path, &options()).unwrap();
    assert_eq!(doc.body.matches("LAPORAN TAHUNAN").count(), 0);
    for expected in ["Isi satu.", "Isi dua.", "Isi tiga.", "Isi empat."] {
        assert!(doc.body.contains(expected), "body: {}", doc.body);
    }
}
```

- [ ] **Step 5: Run tests**

Run: `cargo test -p markdoit-core` dan `cargo clippy -p markdoit-core --all-targets`
Expected: PASS.

- [ ] **Step 6: Commit**

```powershell
git add -A; git commit -m "PDF: buang header/footer dan nomor halaman yang berulang"
```

---

### Task 3: Audit zero-truncation (halaman kosong)

**Files:**
- Modify: `crates/markdoit-core/src/convert/mod.rs` (`RawDocument`, `assemble`)
- Modify: `crates/markdoit-core/src/convert/pdf.rs` (isi `empty_pages`)
- Modify: `crates/markdoit-core/src/model.rs` (`ConvertedDocument`, `ConvertReport`)
- Modify: `crates/markdoit-core/src/frontmatter.rs`
- Modify: `crates/markdoit-cli/src/main.rs` (peringatan ringkasan)
- Test: `frontmatter.rs`, `convert_formats.rs`, `crates/markdoit-cli/tests/cli.rs`

**Interfaces:**
- Produces: field `empty_pages: usize` di `RawDocument` (default 0), `ConvertedDocument`, dan `ConvertReport` (serde ikut otomatis).
- Produces: key `empty_pages` di frontmatter, hanya ditulis bila `> 0`.
- Consumes: hitungan halaman kosong dari `pdf.rs`.

- [ ] **Step 1: Write the failing tests**

Di `frontmatter.rs` (unit):

```rust
#[test]
fn writes_empty_pages_only_when_nonzero() {
    // Sesuai pola `omits_optional_fields`: empty_pages None -> key absen,
    // empty_pages Some(2) -> "empty_pages: 2" muncul setelah ocr_engine.
}
```

Di `convert_formats.rs` (integrasi, PDF dua halaman: satu berisi teks, satu kosong):

```rust
#[test]
fn blank_pages_are_counted_in_frontmatter() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dua.pdf");
    pdf_pages_fixture(&path, &["Isi yang ada.", ""]);
    let doc = convert_path(&path, &options()).unwrap();
    assert_eq!(doc.empty_pages, 1);
    assert!(doc.markdown.contains("empty_pages: 1"));
}
```

Di `crates/markdoit-cli/tests/cli.rs`: jalankan CLI dengan `--json` pada PDF berhalaman kosong dan assert `"empty_pages": 1` ada di laporan.

- [ ] **Step 2: Run to verify failure**

Run: `cargo test -p markdoit-core blank_pages` lalu `cargo test -p markdoit-cli`
Expected: FAIL - field belum ada.

- [ ] **Step 3: Implement**

- `RawDocument` + `ConvertedDocument` + `ConvertReport`: tambah `empty_pages: usize`.
- `pdf.rs`: setelah merge dan pembersihan margin, `document.empty_pages = pages.iter().filter(|p| p.trim().is_empty()).count();`
- `assemble`: teruskan `raw.empty_pages` ke dokumen, dan frontmatter menulis `empty_pages` bila `> 0` (urutan key setelah `ocr_engine`).
- `convert_one_to_file`: salin ke report.
- CLI: setelah ringkasan, bila ada file dengan `empty_pages > 0`, cetak satu baris peringatan, mis. `PERHATIAN: 1 file punya halaman kosong (audit truncation): scan.pdf`.

- [ ] **Step 4: Run all tests**

Run: `cargo test --workspace` dan `cargo clippy --workspace --all-targets`
Expected: PASS.

- [ ] **Step 5: Commit**

```powershell
git add -A; git commit -m "Audit zero-truncation: laporkan halaman kosong di frontmatter, report, dan CLI"
```

---

### Task 4: Dokumentasi dan verifikasi akhir

**Files:**
- Modify: `README.md` (catatan per format PDF + contoh frontmatter)
- Modify: `CHANGELOG.md`

- [ ] **Step 1:** Tambah ke README: `empty_pages` di daftar metadata PDF, dan catatan bahwa header/footer berulang dibuang.
- [ ] **Step 2:** Tambah entri CHANGELOG di bawah `[Unreleased]` (buat bagiannya bila belum ada).
- [ ] **Step 3: Verifikasi penuh**

Run: `cargo test --workspace; cargo clippy --workspace --all-targets; cargo fmt --all -- --check`
Expected: semuanya bersih.

- [ ] **Step 4: Commit dan push**

```powershell
git add -A; git commit -m "Dokumentasi: audit halaman kosong dan pembersihan margin PDF"; git push
```
