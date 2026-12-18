# Panduan Rilis Markdoit

Dokumen ini menjelaskan cara membuat rilis Markdoit dari nol sampai artefak siap dibagikan.

## 1. Lokasi nomor versi

Versi harus diubah di semua tempat ini dan selalu sama:

| File | Field |
| --- | --- |
| `Cargo.toml` (root) | `[workspace.package] version` |
| `apps/markdoit-desktop/tauri.conf.json` | `version` |
| `CHANGELOG.md` | entri versi baru |

`Cargo.lock` ikut ter-update otomatis saat build berikutnya.

## 2. Checklist pra-rilis

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets
```

- Detector UI (bila ada perubahan frontend): jalankan `impeccable detect` pada file yang berubah.
- Smoke test GUI manual: konversi satu file untuk tiap kelompok format (PDF scan, DOCX, XLSX, CSV, HTML, TXT, JSON, SRT, gambar), cek pratinjau, edit-simpan, tema terang/gelap, dan tombol batalkan.
- Perbarui `CHANGELOG.md` (format Keep a Changelog, versi SemVer).

## 3. Build artefak

```powershell
# CLI (release)
cargo build --release -p markdoit-cli

# Aplikasi desktop (debug cepat)
cargo build -p markdoit-desktop

# Installer NSIS (release + LTO; butuh tauri-cli v2 dan NSIS)
cargo install tauri-cli --version "^2"   # sekali saja
cd apps/markdoit-desktop
cargo tauri build
```

Hasil:

- `target\release\markdoit-cli.exe`
- `target\release\markdoit-desktop.exe`
- `target\release\bundle\nsis\Markdoit_<versi>_x64-setup.exe`

## 4. Paket portable

Zip berisi file berikut (struktur datar, tanpa folder):

```
LICENSE
logo.png
README.md
markdoit-cli.exe
markdoit-desktop.exe
```

```powershell
$ver = "0.1.0"
$stage = "target\portable"
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item LICENSE, logo.png, README.md $stage
Copy-Item target\release\markdoit-cli.exe, target\release\markdoit-desktop.exe $stage
Compress-Archive -Path "$stage\*" -DestinationPath "dist\Markdoit-$ver-portable-x64.zip" -Force
Remove-Item -Recurse -Force $stage
```

## 5. Distribusi

- Simpan artefak di `dist/` dengan penamaan yang sudah dipakai:
  - `Markdoit_<versi>_x64-setup.exe`
  - `Markdoit-<versi>-portable-x64.zip`
- Bersihkan artefak versi lama dari `dist/` bila sudah tidak dibutuhkan.
- Installer NSIS memakai mode `currentUser` (tidak butuh admin) dan memasang WebView2 bila belum ada.

## 6. Setelah rilis

- Verifikasi installer di mesin bersih: install, jalankan, konversi satu file, uninstall.
- Simpan hash SHA-256 artefak untuk audit distribusi:

```powershell
Get-FileHash dist\Markdoit_<versi>_x64-setup.exe -Algorithm SHA256
```
