# Changelog

Semua perubahan penting pada Markdoit dicatat di file ini.
Format mengikuti [Keep a Changelog](https://keepachangelog.com/id/1.1.0/)
dan versi mengikuti [Semantic Versioning](https://semver.org/lang/id/).

## [Unreleased]

### Diubah

- **Normalisasi teks** hasil ekstraksi: ligatur tipografi (`ﬁ`, `ﬂ`, ...) diperluas,
  karakter zero-width yang tidak bermakna dibuang, dan mojibake khas
  "UTF-8 terbaca sebagai Windows-1252" (`Ã©`, `â€œ`) diperbaiki secara konservatif.
- **PDF**: header/footer dan nomor halaman yang berulang di tepi halaman dibuang
  otomatis, tanpa menyentuh baris isi di tengah halaman.

### Ditambahkan

- **Audit halaman kosong**: field `empty_pages` di frontmatter (hanya muncul bila
  lebih dari 0), laporan JSON, dan peringatan CLI untuk mendeteksi truncation
  saat ekstraksi PDF.

## [0.1.0] - 2026-12-18

Rilis pertama Markdoit: studio konversi dokumen ke Markdown yang deterministik,
offline, dan tanpa AI generatif untuk Windows 11.

### Ditambahkan

- **17 format sumber**: PDF, EPUB, DOCX, PPTX, XLSX, XLS, ODS, CSV, HTML/HTM,
  TXT, MD, JSON, JSONL, XML, SRT, VTT, dan gambar (PNG/JPG/JPEG/BMP/TIF/TIFF).
- **OCR lokal** untuk PDF hasil scan dan file gambar memakai
  `Windows.Data.Pdf` + `Windows.Media.Ocr` (offline, tanpa kirim data keluar).
  Halaman PDF yang punya lapisan teks tidak di-OCR.
- **Ekstraksi gambar DOCX** ke folder `assets/` di samping file `.md`.
- **YAML frontmatter** per output: judul, file sumber, format, waktu konversi,
  jumlah heading, jumlah kata, `source_sha256`, `extractor_version`, serta
  metadata OCR (`extraction`, `page_count`, `ocr_pages`, `ocr_engine`).
- **Peta Baca** (TOC bertingkat) dengan anchor slug kompatibel GitHub/Obsidian.
- **Aplikasi desktop Tauri v2**: drag & drop, pratinjau real-time, Peta Baca
  yang bisa diklik, editor Markdown bawaan, tema terang/gelap/sistem, dan
  tombol batalkan konversi.
- **CLI `markdoit-cli`**: batch folder rekursif, output tunggal/direktori/stdout,
  laporan JSON, `--dry-run`, `--timestamp`/`SOURCE_DATE_EPOCH` untuk output
  reproducible, serta kebijakan `--on-exists`.

### Keamanan

- Batch paralel (rayon) dengan batas keamanan arsip ZIP terhadap zip bomb.
- Nama aset divalidasi tidak keluar dari folder output.
- Pratinjau GUI disanitasi dengan DOMPurify; tautan eksternal dibuka lewat OS.
- Tidak ada panggilan jaringan saat runtime.
