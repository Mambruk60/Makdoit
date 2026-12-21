<p align="center">
  <img src="logo.png" width="96" alt="Markdoit logo" />
</p>

<h1 align="center">Markdoit</h1>

<p align="center">
  Studio konversi dokumen ke Markdown yang <strong>deterministik, offline, dan tanpa AI generatif</strong> untuk Windows 11.
</p>

<p align="center">
  <a href="https://github.com/Mambruk60/Makdoit/releases"><img alt="Rilis" src="https://img.shields.io/github/v/release/Mambruk60/Makdoit?label=rilis&color=4d7256" /></a>
  <a href="https://github.com/Mambruk60/Makdoit/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/Mambruk60/Makdoit/ci.yml?label=CI" /></a>
  <a href="https://github.com/Mambruk60/Makdoit/blob/main/LICENSE"><img alt="Lisensi MIT" src="https://img.shields.io/github/license/Mambruk60/Makdoit?label=lisensi&color=4d7256" /></a>
  <a href="https://mambruk60.github.io/Makdoit/"><img alt="Situs" src="https://img.shields.io/badge/situs-mambruk60.github.io-4d7256" /></a>
</p>

<p align="center">
  Dibangun dengan <strong>Rust + Tauri v2</strong>, satu workspace Cargo yang menghasilkan aplikasi desktop dan CLI.
</p>

> Kebijakan integritas data: tidak ada LLM yang menulis ulang, merangkum, menerjemahkan, atau memparafrase isi dokumen.
> Setiap kata, angka, dan tanda baca diekstrak apa adanya; Rust hanya menambahkan struktur Markdown (heading, tabel, daftar, kutipan).

---

## Mulai cepat

Target: **Windows 11 x64**. Cocok untuk arsip pribadi/tim dan pipeline AI yang membutuhkan Markdown setia dari dokumen.

| Ingin | Ambil dari | File |
| --- | --- | --- |
| Aplikasi desktop (GUI) | [Releases](https://github.com/Mambruk60/Makdoit/releases) | `Markdoit_0.1.0_x64-setup.exe` |
| CLI | [Releases](https://github.com/Mambruk60/Makdoit/releases) | `Markdoit-0.1.0-portable-x64.zip` (berisi `markdoit-cli.exe`) |

```powershell
# konversi satu dokumen; hasil .md ditulis di sebelah file sumber
markdoit-cli laporan.pdf

# seluruh folder secara rekursif ke folder lain, plus laporan JSON
markdoit-cli -r -d hasil arsip --json --report hasil\laporan.json

# lihat hasil di layar tanpa menulis file
markdoit-cli --stdout catatan.docx
```

Installer NSIS memasang aplikasi desktop; CLI tersedia di paket portable atau bisa dibangun dari sumber (`cargo build --release -p markdoit-cli`).

---

## Fitur

- **17 format sumber**: PDF, EPUB, DOCX, PPTX, XLSX, XLS, ODS, CSV, HTML/HTM, TXT, MD, JSON, JSONL, XML, SRT, VTT, dan gambar (PNG, JPG, JPEG, BMP, TIF, TIFF).
- **OCR lokal untuk PDF hasil scan dan gambar**: halaman PDF tanpa lapisan teks dirender dengan `Windows.Data.Pdf` lalu dibaca `Windows.Media.Ocr` (offline, di Windows 11); file gambar dibaca langsung dengan OCR yang sama. Halaman yang punya teks asli tidak di-OCR.
- **Gambar DOCX** diekstrak ke folder `assets/` di samping file `.md` dan direferensikan sebagai `![alt](assets/...)`; pratinjau GUI menampilkannya lewat asset protocol Tauri.
- **YAML frontmatter** di setiap output: judul, file sumber, format, waktu konversi, jumlah heading, jumlah kata.
- **Peta Baca otomatis** (TOC bertingkat) dengan anchor slug yang kompatibel dengan GitHub dan Obsidian, termasuk sufiks `-1`, `-2` untuk judul kembar.
- **Batch paralel** multi-core dengan `rayon`; laporan per file tetap terurut sesuai input.
- **Dua antarmuka**: GUI Tauri v2 (drag & drop, pratinjau Markdown real-time, TOC yang bisa diklik) dan CLI `markdoit-cli.exe`.
- **100% offline**: seluruh pemrosesan lokal, aset frontend dibundel (marked + DOMPurify), tanpa CDN dan tanpa runtime Python.
- **Reproducible**: timestamp dapat dikunci via `--timestamp` atau `SOURCE_DATE_EPOCH`.

---

## Arsitektur Workspace

```
Markdoit/
├─ Cargo.toml                     # workspace + profil release
├─ crates/
│  ├─ markdoit-core/              # mesin konversi (library)
│  │  ├─ src/convert/             # extractor per format
│  │  ├─ src/toc.rs              # slug, TOC, statistik
│  │  ├─ src/frontmatter.rs      # YAML frontmatter
│  │  ├─ src/markdown.rs         # util tabel & escaping
│  │  ├─ benches/               # benchmark criterion
│  │  └─ tests/                 # integration test (fixture asli)
│  └─ markdoit-cli/              # binary markdoit-cli
├─ apps/
│  └─ markdoit-desktop/          # aplikasi Tauri v2
│     ├─ src/                    # command IPC (dialog, konversi, preview)
│     ├─ ui/                     # frontend vanilla JS/CSS + vendor lokal
│     ├─ capabilities/           # izin Tauri v2
│     └─ tauri.conf.json
├─ fuzz/                         # target cargo-fuzz (workspace terpisah)
└─ samples/                      # contoh dokumen & hasil konversi
```

| Komponen | Tanggung jawab |
| --- | --- |
| `markdoit-core` | Ekstraksi, normalisasi struktur, frontmatter, TOC, batch. Tidak tahu soal UI. |
| `markdoit-cli` | Parsing argumen, ekspansi direktori, pelaporan, exit code. |
| `markdoit-desktop` | Jendela Tauri, dialog native, event progres, pratinjau. Logika konversi tetap di core. |

---

## Stack

| Kebutuhan | Crate / teknologi |
| --- | --- |
| Desktop shell | `tauri` v2, `tauri-plugin-dialog`, `tauri-plugin-fs`, `tauri-plugin-shell`, Edge WebView2 |
| PDF | `pdf-extract` (ekstraksi teks per halaman) + OCR Windows (`windows` crate: `Data_Pdf`, `Media_Ocr`) |
| EPUB | `epub` (spine & metadata), `scraper`, `htmd` |
| DOCX | `quick-xml` + `zip` membaca OOXML (`document.xml`, `styles.xml`, `numbering.xml`, `footnotes.xml`, rels) |
| PPTX | `quick-xml` + `zip` membaca `presentation.xml` (urutan slide), `slides/*.xml`, rels (hyperlink) |
| XLSX / XLS / ODS | `calamine` |
| CSV | `csv` + `encoding_rs` |
| HTML / HTM | `htmd` + `scraper` |
| Paralelisme | `rayon` |
| Error & data | `thiserror`, `anyhow`, `serde`, `serde_json`, `chrono`, `regex` |
| Frontend | HTML + CSS + vanilla JS, `marked`, `DOMPurify` (keduanya dibundel lokal) |

DOCX sengaja dibaca langsung dari XML OOXML agar urutan paragraf, style heading, numbering, tabel, hyperlink, dan footnote bisa dipetakan persis tanpa lapisan perantara.

---

## Build & Jalankan

Prasyarat (sudah tersedia di mesin pengembangan ini):

- Windows 11 dengan WebView2 (bawaan Windows 11)
- Rust stable dengan toolchain `x86_64-pc-windows-msvc`
- Visual Studio Build Tools dengan beban kerja C++ (untuk linker MSVC)

```powershell
# seluruh workspace
cargo build --workspace

# test
cargo test --workspace

# CLI
cargo run -p markdoit-cli -- --help

# GUI
cargo run -p markdoit-desktop
```

Build release:

```powershell
cargo build --release -p markdoit-cli
cargo build --release -p markdoit-desktop
```

Membuat installer NSIS (butuh Tauri CLI):

```powershell
cargo install tauri-cli --version "^2"
cd apps/markdoit-desktop
cargo tauri build
# hasil: target/release/bundle/nsis/Markdoit_0.1.0_x64-setup.exe
```

---

## GUI

- Panel kiri: pilih/taruh dokumen, daftar file dengan status per file, folder output opsional, tombol konversi.
- Panel kanan: pratinjau Markdown lengkap dengan kartu metadata, Peta Baca yang dapat diklik, tabel, dan blok kode.
- Drag & drop file dari Explorer, atau dialog native.
- Toggle **OCR PDF hasil scan** (default aktif) untuk halaman tanpa lapisan teks.
- Pratinjau menampilkan gambar hasil ekstraksi, kartu metadata, dan Peta Baca yang dapat diklik.
- Editor Markdown bawaan: klik **Edit**, ubah, lalu **Simpan** (hanya untuk file hasil `.md`).
- Tema terang/gelap/sistem dan preferensi terakhir (folder output, OCR, tema) disimpan otomatis.
- Tombol **Batalkan Konversi** menghentikan batch yang sedang berjalan.
- Pintasan: `Ctrl+O` pilih dokumen, `Ctrl+Enter` konversi, `Esc` keluar dari editor.
- Nama output otomatis unik dalam satu batch (`catatan.md`, `catatan-2.md`, ...) bila ada nama file yang sama.
- Tombol **Buka Folder** membuka lokasi hasil di File Explorer.

Frontend memakai `window.__TAURI__` (`withGlobalTauri: true`) sehingga tidak memerlukan bundler Node.

---

## CLI

CLI `markdoit-cli.exe` (di paket portable) untuk batch dan otomasi: banyak file sekaligus, laporan JSON, dan output deterministik untuk pipeline (mis. pemrosesan arsip atau RAG).

```
markdoit-cli [OPTIONS] <INPUT>...
```

| Opsi | Keterangan |
| --- | --- |
| `-o, --output <FILE>` | Satu file output (hanya untuk satu input). |
| `-d, --output-dir <DIR>` | Direktori output untuk semua hasil. |
| `--stdout` | Cetak Markdown ke stdout (satu input). |
| `--no-toc` | Tanpa blok Peta Baca. |
| `--no-frontmatter` | Tanpa YAML frontmatter. |
| `--title <TITLE>` | Ganti judul dokumen. |
| `--timestamp <TS>` | Timestamp tetap `YYYY-MM-DD HH:MM:SS` (reproducible). |
| `--ocr <MODE>` | `auto` (default), `off`, atau `force` untuk PDF. `auto` hanya meng-OCR halaman tanpa teks. |
| `--on-exists <MODE>` | `overwrite` (default), `fail`, atau `suffix`. |
| `--json` | Cetak laporan JSON ke stdout (untuk otomasi). |
| `--report <FILE>` | Tulis laporan JSON (ringkasan + daftar file) ke file. |
| `--dry-run` | Tampilkan rencana file output tanpa menulis apa pun. |
| `-j, --jobs <N>` | Jumlah thread rayon (`0` = otomatis). |
| `-r, --recursive` | Telusuri subdirektori bila input berupa folder. |
| `-q, --quiet` | Hanya ringkasan. |

Contoh:

```powershell
# satu file ke file tertentu
markdoit-cli -o hasil.md samples\contoh.html

# batch satu folder ke folder lain
markdoit-cli -d out samples

# reproducible build dengan timestamp tetap
$env:SOURCE_DATE_EPOCH = "1797115200"
markdoit-cli samples\contoh.csv samples\contoh.html -d out --on-exists suffix

# lihat hasil tanpa menulis file
markdoit-cli --stdout samples\contoh.csv

# laporan JSON untuk otomasi + rencana output
markdoit-cli --json --report out\laporan.json -d out samples
markdoit-cli --dry-run -d out samples
```

Exit code: `0` bila semua berhasil, `1` bila ada file yang gagal.

---

## Format Output

```markdown
---
title: "Catatan Rapat Koordinasi"
source_file: "contoh.html"
source_format: "HTML"
converted_at: "2026-12-13 11:53:26"
total_headings: 4
word_count: 80
source_sha256: "33dc67138a893ec06d9ba8cb4606e255608e1c28dde2ee93a54a85ec1018b3b5"
extractor_version: "0.1.0"
---

# Peta Baca

- [Catatan Rapat Koordinasi](#catatan-rapat-koordinasi)
  - [Agenda](#agenda)
  - [Keputusan](#keputusan)

---

# Catatan Rapat Koordinasi
...
```

Untuk PDF, frontmatter juga memuat `extraction` (`text`, `ocr`, atau `text+ocr`), `page_count`, `ocr_pages` (bila OCR dipakai), `ocr_engine`, dan `empty_pages` (jumlah halaman kosong setelah ekstraksi/OCR; hanya muncul bila lebih dari 0, untuk audit truncation). Semua output memuat `source_sha256` dan `extractor_version` untuk audit.

Semua format melewati normalisasi teks sebelum ditulis: ligatur tipografi diperluas (`ﬁ` → `fi`), karakter zero-width yang tidak bermakna dibuang, dan mojibake yang jelas diperbaiki secara konservatif (hanya bila hasil re-decode valid). Selebihnya teks diteruskan apa adanya; tidak ada peringkasan, penerjemahan, atau penulisan ulang.

Aturan anchor (sama untuk TOC dan pratinjau GUI):

- huruf kecil; spasi menjadi `-`; tanda baca dibuang; `_` dan `-` dipertahankan; huruf non-ASCII dipertahankan.
- judul kembar mendapat sufiks `-1`, `-2`, dst.
- heading di dalam fenced code block diabaikan saat membangun TOC.

---

## Determinisme

Untuk input yang sama dan timestamp yang sama, output identik byte-per-byte:

- urutan laporan batch mengikuti urutan input;
- nama output unik dihitung lebih dulu sebelum konversi paralel;
- field frontmatter selalu dalam urutan tetap;
- `SOURCE_DATE_EPOCH` atau `--timestamp` menghilangkan satu-satunya sumber non-determinisme (waktu konversi).

Untuk PDF hasil scan, teks berasal dari OCR Windows sehingga hasil bergantung pada versi engine dan bahasa OCR yang terpasang; frontmatter mencatat `extraction`, `page_count`, `ocr_pages`, dan `ocr_engine` agar hasil dapat diaudit.

Heuristik heading PDF hanya **menambahkan** penanda `#` berdasarkan pola baris (penomoran bab/section, baris kapital). Teks heading itu sendiri tidak diubah.

---

## Catatan per Format

| Format | Yang dipertahankan | Batasan yang diketahui |
| --- | --- | --- |
| PDF | Teks semua halaman berurutan, paragraf, heading heuristik; header/footer dan nomor halaman yang berulang di tepi halaman dibuang otomatis; halaman scan dibaca OCR bila diaktifkan. | OCR bersifat perkiraan terbaik: bisa salah baca kata. OCR bergantung pada language pack Windows (en-US terpasang; id-ID opsional). Layout multi-kolom bisa menghasilkan urutan baca yang kurang ideal. |
| EPUB | Urutan `spine`, judul bab, heading, list, tabel, tautan. | Item non-linear (nav) dilewati. Gambar tidak diekstrak. |
| DOCX | Heading 1–6, bold/italic/strike, bullet/numbered list, tabel (termasuk `gridSpan`), hyperlink, footnote, gambar ke `assets/`. | Text box kompleks dan vertical merge tabel disederhanakan. |
| PPTX | Semua slide sesuai urutan presentasi, teks, bold/italic, bullet/numbered list, tabel, hyperlink. | Gambar dan speaker notes tidak diekstrak; bullet warisan layout master tidak selalu terdeteksi. |
| XLSX/XLS/ODS | Semua worksheet, nilai sel (termasuk tanggal), tabel Markdown. | Rumus dikonversi menjadi nilai hasil; format warna/font tidak relevan untuk Markdown. |
| CSV | Seluruh baris, deteksi delimiter `, ; \t \|`, encoding UTF-8/UTF-8 BOM/UTF-16 BOM/Windows-1252. | Baris pertama diperlakukan sebagai header tabel Markdown. |
| HTML | Elemen semantik (heading, paragraf, list, tabel, kutipan, tautan, kode). | Script/style dibuang; layout CSS tidak diterjemahkan. |
| TXT/MD | Teks file diteruskan apa adanya sebagai isi Markdown. | Tidak ada parsing struktur; hanya frontmatter dan Peta Baca yang ditambahkan seperti format lain. |
| JSON/JSONL | JSON di-pretty-print di dalam fenced block. JSONL dipertahankan utuh bila ditemukan baris yang tidak valid. | Struktur JSON tidak diubah menjadi heading atau tabel Markdown. |
| XML | Isi file dipertahankan apa adanya di dalam fenced block. | Tidak ada parsing XML; tag dan namespace tidak dinormalisasi. |
| SRT/VTT | Teks cue dijadikan paragraf berurutan. | Timestamp, nomor cue, dan metadata cue dibuang. |
| IMAGE | Teks dibaca dengan OCR Windows (`Windows.Media.Ocr`). | Butuh language pack OCR Windows yang terpasang; hasil OCR bisa salah baca. |

---

## Keamanan & Privasi

- Tidak ada panggilan jaringan saat runtime; aplikasi tidak mengirim dokumen ke mana pun.
- Pratinjau disanitasi dengan DOMPurify sebelum dirender.
- Command IPC dibatasi pada dialog file, konversi, pembacaan hasil Markdown (maks. 32 MB), dan membuka path di shell.
- Semua konversi berjalan di proses lokal dengan Rust memory-safe.

---

## Sampel

`samples/` berisi dokumen sumber dan hasil konversinya:

- `contoh.csv` → `contoh.md`
- `contoh.html` → `contoh-html.md`
- `contoh-gambar.docx` → `contoh-gambar.md` + `assets/contoh-gambar-image-1.png`

Untuk PDF hasil scan, gunakan file PDF sendiri; halaman tanpa teks akan diproses OCR.

---

## Testing

```powershell
cargo test --workspace
```

- **49 unit test**: slug/TOC, frontmatter, util tabel & fenced block, decoding teks (BOM/Windows-1252), normalisasi teks (ligatur, zero-width, mojibake), heuristik heading PDF (termasuk pemisahan heading OCR), pembersihan header/footer dan nomor halaman PDF (termasuk nomor romawi/campuran dan heading halaman pertama), merge teks+OCR, parsing DOCX, PPTX, CSV, HTML, spreadsheet, JSON/JSONL, subtitle, batas arsip ZIP, hash SHA-256, sanitasi nama aset.
- **25 integration test**: fixture DOCX, EPUB, PPTX, XLSX, ODS, CSV, HTML, PDF, TXT/MD, JSON/JSONL, XML, dan SRT/VTT dibuat sungguhan lalu dikonversi end-to-end, termasuk normalisasi teks, pembersihan margin PDF, audit halaman kosong, penulisan aset gambar, batch paralel, penamaan output unik, dan input `.md` yang tidak menimpa sumbernya.
- **5 integration test OCR** (Windows + language pack OCR): PDF hasil scan berisi gambar tanpa lapisan teks dikonversi end-to-end lewat OCR, termasuk PDF terenkripsi owner-password dan lapisan teks rusak yang membuat ekstraktor panic (jatuh ke OCR, bukan gagal); file gambar (JPEG) juga dikonversi lewat OCR, dan gambar rusak dilaporkan sebagai error IMAGE.
- **5 integration test CLI**: laporan JSON, `--report`, `--dry-run`, `--stdout`, batch campuran sukses/gagal, dan peringatan `empty_pages` untuk PDF dengan halaman kosong.

### Fuzzing & benchmark

```powershell
cargo install cargo-fuzz
cargo fuzz run convert_bytes fuzz/seeds   # butuh toolchain nightly

cargo bench -p markdoit-core          # criterion: CSV 1000 baris, HTML 200 bagian
```

---

## Dukung Markdoit

Markdoit gratis dan pengembangannya dibiayai donasi. Kalau alat ini membantu
alur kerja Anda, dukungan lewat [GitHub Sponsors](https://github.com/sponsors/Mambruk60)
membantu menambah format baru, memperbaiki bug, dan menjaga rilis tetap berjalan.

## Lisensi

MIT.
