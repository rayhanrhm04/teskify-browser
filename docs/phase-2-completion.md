# Teskify Phase 2 — Built-in QA Toolkit

Phase 2 v0.1.0 selesai pada baseline Windows x64 10.0.26300 dengan WebView2 159.0.4402.78 dan Tauri 2.13.1. Build Windows tersedia sebagai `src-tauri/target/debug/teskify-phase2.exe`. [Keputusan arsitektur](adr/0004-phase-2-qa-toolkit.md)

## Acceptance pada baseline Windows

| Gate | Status | Hasil |
| --- | --- | --- |
| AC-05 Network | Lulus | Fixture membuktikan metode, status, tipe, byte, timing, redirect per hop, kegagalan HTTP/transport, detail tersanitasi, batas preview, isolasi tab, preserve dan clear. [Uji produktivitas](evidence/phase-2-final-productivity.json) |
| AC-06 Console | Lulus | Lima level dan stack tersedia pada fixture. Filter tetap bekerja sesudah 10.000 pesan. Preserve dan clear Console terpisah dari Network. [Uji produktivitas](evidence/phase-2-final-productivity.json) · [Beban Inspector](evidence/phase-2-final-inspector.json) |
| AC-07 Responsive Workspace | Lulus | Dua preview interaktif pada smoke membuktikan dimensi CSS berbeda, clipping, rotasi, DPR, scroll, link reguler dan SPA, reload dan PNG per perangkat. Klik dan teks dibatasi ke fixture terverifikasi. Tab asal serta kebijakan sesi diverifikasi. Benchmark 1, 2, 4, dan 6 perangkat lulus. [Uji workspace](evidence/phase-2-final-responsive.json) · [Benchmark workspace](evidence/phase-2-final-workspace-resources.json) |
| AC-08 Capture | Lulus | Kamera dan Inspector memakai preview beku yang sama. Smoke memverifikasi PNG viewport 940 × 766, crop 216 × 176 pada zoom 125%, warna piksel fixture, cancel tanpa file, tab kembali terlihat, serta penolakan area dan handle yang tidak valid. Fixture memilih lokasi uji secara otomatis. Build biasa memakai dialog Windows. [Uji capture](evidence/phase-2-final-capture.json) |
| AC-17 Tester Mode dan utilitas | Lulus | Smoke mencakup proteksi tab, rollback Tester Mode, cache, hard reload, bypass service worker, blok origin per tab, Cookie Manager, User-Agent dan environment. Restart menguji persistensi pengaturan pada profil yang sesuai. [Uji produktivitas](evidence/phase-2-final-productivity.json) · [Uji restart](evidence/phase-2-final-read.json) |
| AC-10/11 Pemeriksaan Phase 2 | Lulus | Sentinel sensitif tersaring dari IPC Inspector dan tidak ditemukan pada SQLite app fixture. Situs fixture tidak mendapat akses IPC privileged. Capture diblokir di InPrivate. Benchmark menutup 45 child HWND, melepas 720 listener, dan berakhir tanpa proses terpantau tersisa. [Uji capture](evidence/phase-2-final-capture.json) · [InPrivate](evidence/phase-2-final-private.json) · [Benchmark lifecycle](evidence/phase-2-final-resources.json) |

## Regresi dan performa

- Build TypeScript/Vite dan 10 unit test Rust lulus. Smoke Phase 0, Phase 1 write/read, dan Phase 1.5 productivity/private lulus. [Phase 0](evidence/phase-2-final-zero.json) · [Phase 1 write](evidence/phase-2-final-write.json) · [Phase 1 read](evidence/phase-2-final-read.json) · [Phase 1.5](evidence/phase-2-final-productivity.json)
- Inspector tetap merender dan bisa difilter setelah burst 1.000 request dan 10.000 pesan Console. Bukti menyimpan latensi dari event fixture ke teks yang dirender, jumlah event tersisih, dan sampel RAM serta CPU saat panel tertutup, terbuka, dan difilter. [Beban Inspector](evidence/phase-2-final-inspector.json)
- Drift memori privat tertinggi pada benchmark lifecycle adalah 31,5 MiB dengan batas 66,54 MiB. Pada enam preview, p95 input native 36,3 ms. Jendela dan folder QA workspace dilepas pada semua putaran. Batas atas pada mesin uji adalah enam preview. Default workspace tetap tiga. [Benchmark lifecycle](evidence/phase-2-final-resources.json) · [Benchmark workspace](evidence/phase-2-final-workspace-resources.json)
- Putaran diagnosis sebelum perbaikan meninggalkan satu folder fixture QA sementara. Kebijakan eksekusi memblokir penghapusan manual folder tersebut. Benchmark terakhir memverifikasi folder yang dibuatnya sudah terhapus.

## Cakupan pengujian rilis

- Bukti native memakai satu mesin Windows dan satu runtime WebView2. DPI lintas monitor, IME, versi minimum Windows/WebView2, pemeriksaan manual pembatalan dan overwrite di dialog Windows, dan paket installer masuk matriks verifikasi rilis Phase 4.
- Sinkronisasi link berlaku pada navigasi satu origin yang terverifikasi. Situs dapat mengubah tujuan atau konten berdasarkan rute, sesi, atau kebijakan server. Replay klik dan teks tersedia di fixture lokal. Emulasi DPR, touch, dan User-Agent mengikuti kemampuan WebView2.
- Phase 3 mencakup laporan bug lanjutan dan pengelolaan evidence. [Blueprint](../TESKIFY_PROJECT_BLUEPRINT_v4.md)
