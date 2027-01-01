# Phase 0 execution plan

Scope: v0.1 technical feasibility on Windows. Phase 1 requires evaluation of every gate below.

| Step | Proof | Evidence |
| --- | --- | --- |
| 1 | Build Tauri 2 / Rust / React with an installed WebView2 Runtime | Toolchain versions, build result and launch |
| 2 | Host HTTPS content in a separate child WebView2; create, switch and close two tabs | Per-tab lifecycle and navigation logs |
| 3 | Subscribe to Network and Runtime CDP domains on each hosted controller before test navigation | Distinct request, response, console and exception markers per tab |
| 4 | Resize the active native view and measure the CSS viewport; capture a PNG of the loaded child | Actual dimensions and saved image |
| 5 | Deny untrusted navigation to privileged origins and verify external content cannot run the privileged probe | Allowed trusted control and denied external request |
| 6 | Record results, limitations and alternatives | Phase 0 report and ADR |

Use a deterministic loopback fixture for repeatable assertions and an external HTTPS page for a separate smoke test. Keep capture buffers bounded and omit request bodies and headers. The UI is a small test harness. API testing, automation and integrations belong to later releases.
