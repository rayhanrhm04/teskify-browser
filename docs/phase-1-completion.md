# Laporan penyelesaian Phase 1 — Teskify

**Status: selesai untuk tujuh butir finalisasi.** Download manager dan named workspace menyusul sesuai scope yang disepakati.

| Checklist finalisasi | Hasil |
| --- | --- |
| Favicon asli | Sidebar dan tab strip menampilkan favicon yang diambil oleh WebView2. Uji Windows mengecek PNG dari dua halaman fixture dengan warna yang berbeda dan memastikan favicon diperbarui setelah navigasi di tab yang sama. Tab tanpa ikon memakai ikon bawaan Teskify. |
| Benchmark RAM dan CPU | Lulus pada build debug Windows 10.0.26300 dengan 12 prosesor logis. Pengukuran mencakup proses Teskify dan proses terkait yang dilaporkan oleh WebView2. |
| Uji kebocoran memori | Lulus untuk satu putaran pemanasan dan delapan putaran pengukuran, masing-masing lima tab. Setelah putaran terakhir, total memori privat turun 9,17 MiB terhadap titik ukur pertama setelah pemanasan. Kenaikan terbesar saat semua tab sudah ditutup sebesar 45,55 MiB, di bawah ambang uji 65,22 MiB. |
| Cleanup setelah tab ditutup | 45 dari 45 jendela WebView tab dihancurkan, state setiap tab dilepas, dan 405 listener dicabut. Tidak ada WebView halaman yang tersisa pada titik ukur setelah penutupan maupun PID sampel yang tersisa setelah aplikasi keluar. |
| Uji regresi | Build TypeScript/Vite dan Rust lulus. Smoke test Windows mencakup tab, navigasi, bookmark, riwayat, tampilan, pemisahan profil, Network dan Console Inspector, viewport, PNG, dan isolasi IPC. |
| Penyimpanan setelah restart | Proses kedua membaca kembali bookmark, riwayat, mesin pencari, tampilan gelap, tema profil, tab tersemat, favorit dan grup. Cookie persisten dan `localStorage` pada situs fixture juga terbaca kembali di profil Personal. Situs tetap menentukan masa berlaku sesi login. |
| Completion report | Pengukuran, bukti pengujian, dan instruksi pengulangan tersedia di bawah. |

## Benchmark Windows

| Kondisi | Memori privat (MiB) | Working set (MiB) | CPU total mesin | Proses |
| --- | ---: | ---: | ---: | ---: |
| 0 tab, setelah startup | 195,46 | 346,62 | 2,42% | 6 |
| 1 tab fixture | 280,43 | 441,96 | 0,91% | 7 |
| 5 tab fixture, sampel pertama | 510,27 | 768,64 | 0,59% | 11 |
| 0 tab, sampel terakhir | 316,91 | 400,98 | 0,60% | 6 |

Pada sembilan sampel dengan lima tab, CPU rata-rata 0,54% dari kapasitas mesin dan puncaknya 1,39%. Memori privat tertinggi yang tercatat pada kondisi tersebut sebesar 583,60 MiB. Angka CPU dihitung dari perubahan waktu CPU selama interval sampel sekitar 1,25 detik.

Fixture memberi beban yang dapat diulang dengan alokasi 12 MiB per tab dan aktivitas berkala. Penjumlahan working set dapat menghitung halaman memori bersama lebih dari sekali, sehingga ambang uji menggunakan memori privat. Sesudah tab ditutup, runtime masih dapat menahan proses bersama hingga aplikasi selesai. Hasil mencakup beban fixture pendek pada satu mesin dengan build debug. Penggunaan lama, situs lain, dan build release berada di luar cakupan pengukuran ini. [Model proses WebView2](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/process-model)

## Bukti dan pengulangan

- [Benchmark sumber daya dan 45 penutupan tab](evidence/teskify-phase-1-resources.json)
- [Regresi Phase 1 dan favicon](evidence/final-phase-1-write.json)
- [Persistensi setelah restart](evidence/final-phase-1-read.json)
- [Regresi Phase 0 termasuk IPC dan WebView2](evidence/final-phase-0-smoke.json)

Jalankan dari root proyek di Developer PowerShell dengan port 4317 bebas. Jalankan tahap `write` dan `read` berurutan untuk menguji persistensi antarproses.

```powershell
npm.cmd ci
npm.cmd run build
cargo build --locked --manifest-path src-tauri/Cargo.toml --features tauri/custom-protocol --bin teskify
.\scripts\smoke.ps1 -Phase write
.\scripts\smoke.ps1 -Phase read
.\scripts\smoke.ps1 -Phase zero
.\scripts\benchmark-resources.ps1
```

Smoke test memakai database uji dan menulis hasil ke `%LOCALAPPDATA%\com.teskify.browser`. Benchmark memakai profil WebView2 dan database di direktori sementara yang terpisah. Integrasi favicon menggunakan `GetFavicon` dan `FaviconChanged`. [Referensi ICoreWebView2_15](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2_15)
