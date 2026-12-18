# Kebijakan Keamanan

## Versi yang didukung

Hanya rilis terbaru (tag `v*` terakhir) yang menerima perbaikan keamanan.

## Melaporkan celah keamanan

Jangan membuka issue publik untuk masalah keamanan. Laporkan secara privat:

- Buka [Security Advisory](https://github.com/Mambruk60/Makdoit/security/advisories/new) di repo ini, atau
- Kirim email ke pemilik repo (lihat profil GitHub Mambruk60).

Sertakan: versi Markdoit, langkah reproduksi, dan dampaknya.

Kami akan mengonfirmasi laporan secepat mungkin dan menyebutkan Anda di catatan rilis bila Anda setuju.

## Model ancaman

Markdoit memproses file dokumen yang tidak tepercaya: batas ukuran arsip ZIP, validasi path aset, dan sanitasi pratinjau sudah ada. Yang dianggap di luar cakupan: serangan fisik ke perangkat, dan dokumen berbahaya yang memancing pengguna membuka tautannya sendiri.
