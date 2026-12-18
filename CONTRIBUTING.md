# Berkontribusi ke Markdoit

Terima kasih sudah tertarik membantu. Proyek ini kecil, jadi aturannya sederhana.

## Sebelum mulai

- Untuk bug atau ide fitur, buka issue dulu agar tidak ada pekerjaan ganda.
- Perubahan kecil (typo, dokumentasi) boleh langsung lewat pull request.

## Lingkungan

Prasyarat: Windows 11, Rust stable (toolchain MSVC), dan Visual Studio Build Tools dengan beban kerja C++.

```powershell
cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets
cargo fmt --all
```

## Aturan kode

- **Integritas data**: jangan pernah menambahkan pemrosesan yang menulis ulang, meringkas, atau menerjemahkan isi dokumen. Ekstraksi apa adanya; Rust hanya menambah struktur Markdown.
- **Tanpa dependency baru** tanpa alasan kuat - sebutkan alasannya di PR.
- Ikuti gaya yang ada: komentar dan pesan pengguna berbahasa Indonesia.
- Sertakan test untuk perilaku baru (unit di modul, integrasi di `crates/markdoit-core/tests/`).
- Format PDF/gambar memakai OCR Windows: test OCR di-skip otomatis bila language pack tidak terpasang.

## Pull request

1. Satu PR untuk satu perubahan yang jelas.
2. Pastikan `cargo fmt --all`, `cargo clippy --workspace --all-targets`, dan `cargo test --workspace` bersih.
3. Jelaskan apa yang berubah dan mengapa, plus cara mengujinya.
