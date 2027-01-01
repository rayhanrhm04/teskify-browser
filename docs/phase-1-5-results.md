# Teskify — Hasil Phase 1.5

Phase 1.5 mengimplementasikan enam area Browser Experience & Productivity pada v0.1.0. Verifikasi dilakukan pada build debug Windows 10.0.26300 dengan WebView2 159.0.4402.78.

| Gate | Implementasi dan bukti |
| --- | --- |
| AC-13 Settings dan tab | Settings berkategori dengan pencarian, tema dan aksen, startup, pencarian kustom, About, layout tab, reopen, duplicate dan lazy restore. Smoke memeriksa navigasi Settings, pencarian kustom, reopen/duplicate, dan regresi tema, profil, grup serta persistensi. Uji desktop memverifikasi Ctrl+T dari halaman dan menggeser jendela 76 × 50 piksel lewat bar tab horizontal tanpa error. |
| AC-14 Resource | Indikator RAM/CPU memakai counter Windows untuk app dan proses WebView2. Native suspend, resume, unload, pengecualian situs dan proteksi tab diuji. Benchmark 45 tab mencatat pelepasan semua HWND dan 495 listener. Kenaikan tertinggi memori privat setelah pemanasan 2,39 MiB, di bawah ambang 68,52 MiB. Sampel terakhir 18,60 MiB lebih rendah daripada sampel pertama setelah pemanasan. |
| AC-15 Privasi | Native InPrivate terverifikasi, storage tersedia di tab dalam sesi yang sama, dan kunjungan privat tidak tersimpan sebagai riwayat. Smoke menguji penolakan scope yang salah, clear storage origin, clear data profil, isolasi profil lain, serta set/read/reset izin notifikasi. |
| AC-16 Produktivitas dan data | Zoom, fullscreen, jumlah hasil Find, isi header PDF, progress/cancel/complete unduhan dan isolasi daftar, impor HTML/CSV dan ekspor bookmark teruji. Print Preview terbuka dari menu pada halaman fixture dan dapat dibatalkan. |

## Batas verifikasi dan cakupan

- Clear situs menargetkan local storage, IndexedDB, Cache Storage dan service worker. Cookies serta cache HTTP dapat dibersihkan pada cakupan profil. Izin notifikasi tersedia per situs, sementara pengiriman notifikasi juga tunduk pada Windows. Autoplay mengikuti kebijakan WebView2 karena dukungan kontrol yang andal belum tervalidasi.
- CSV history mendukung UTF-8 dengan kolom `url,title,visited_at`. Impor bookmark HTML meratakan folder. Daftar unduhan berlaku untuk sesi aplikasi yang berjalan.
- Bukti otomatis memakai fixture lokal dan satu versi runtime. Matriks Windows/WebView2 minimum, DPI campuran lintas monitor, pengiriman notifikasi OS, kondisi permission pada subframe, dan dialog native pada kombinasi perangkat/printer lain masih memerlukan verifikasi release. Installer tetap berada di gate Phase 4.

## Bukti Windows

- [Smoke test produktivitas](evidence/phase-1-5-productivity.json)
- [Smoke test privat](evidence/phase-1-5-private.json)
- [Benchmark dan cleanup](evidence/phase-1-5-resources.json)
- Regresi [Phase 1 write](evidence/phase-1-5-regression-write.json), [restart](evidence/phase-1-5-regression-read.json), dan [Phase 0, termasuk IPC](evidence/phase-1-5-regression-zero.json).
- [Keputusan arsitektur](adr/0003-browser-productivity.md) dan [matriks pengujian](../PHASE_1_5_TEST_PLAN.md).

```powershell
npm.cmd run build
cargo build --locked --manifest-path src-tauri/Cargo.toml --features tauri/custom-protocol --bin teskify
.\scripts\smoke.ps1 -Phase productivity
.\scripts\smoke.ps1 -Phase private
.\scripts\smoke.ps1 -Phase write
.\scripts\smoke.ps1 -Phase read
.\scripts\smoke.ps1 -Phase zero
.\scripts\benchmark-resources.ps1 -OutputFile "$PWD\docs\evidence\phase-1-5-resources.json"
```
