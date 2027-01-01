# Teskify v0.1 Phase 0 evaluation

The Windows proof of concept passed the Phase 0 smoke checks on Windows x64 build 26300 and WebView2 159.0.4402.78. See the [raw smoke report](evidence/phase-0-smoke.json) and [captured tab A](evidence/fixture-tab-a.png).

| Gate | Status | Recorded evidence |
| --- | --- | --- |
| Tauri / Rust / React boot | Pass | TypeScript check and Vite build passed. Native build and launch passed with Tauri 2.13.1, Rust 1.101.0, Wry 0.58.2 and webview2-com 0.39.1. |
| External HTTPS and navigation lifecycle | Pass | `https://example.com/` returned HTTP 200 and completed navigation. The disconnected fixture route emitted `Network.loadingFailed` and native navigation completion with `success: false`. |
| Multi-tab lifecycle | Pass | Two child controllers ran at once. Switching made A visible and B hidden. Closing A removed its registration, rejected later reads, and restored B. |
| Network CDP | Pass | A/B fixture requests and HTTP 200 responses appeared only in their respective buffers. |
| Runtime console | Pass | Each tab captured its own `Runtime.consoleAPICalled` and `Runtime.exceptionThrown` markers. |
| Responsive viewport | Pass | The active page reported an actual viewport of 390 × 400 CSS pixels at DPR 1. |
| Screenshot | Pass | CDP saved a 390 × 400 PNG. Visual inspection confirmed the fixture A content. |
| IPC isolation | Pass for the tested boundary | The bundled UI could invoke `probe`, and the fixture page's invocation was denied. The navigation policy rejected file and Tauri-local origins. |

The machine initially lacked an active MSVC linker and Windows SDK. The first passing build used MSVC 14.44 and Windows SDK 10.0.26100 components extracted to a temporary directory from Microsoft's SDK NuGet packages. After the standard SDK tools were installed, the documented Cargo command and smoke script both passed again from the Visual Studio developer environment. The linked evidence is from this second run. See the [README](../README.md) for reproduction.

Limitations:

- The smoke run covers one Windows build and one installed WebView2 Runtime. Startup with an absent runtime and installer distribution still require verification.
- The close assertion verifies host registration and access cleanup. It does not measure native process reclamation or memory under tab churn.
- Fixed child rectangles were tested at DPR 1. DPI changes, dynamic window layout, profile isolation and full DevTools event coverage were outside the harness.
- IPC evidence covers the command and origin cases listed above. Full security review, including additional frame, navigation and capability cases, remains separate.

Disposition: the eight Phase 0 foundation checks passed on this host. [ADR 0001](adr/0001-webview2-hosting.md) records the validated path and alternatives. Phase 1 implementation has not begun.
