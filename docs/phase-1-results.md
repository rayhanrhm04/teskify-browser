# Phase 1 Windows results

The locked native build and the TypeScript/Vite production build passed. The browser opens from `src-tauri/target/debug/teskify.exe`. The shell was also inspected in its actual Windows window.

| Criterion | Result |
| --- | --- |
| AC-01 Startup | The packaged frontend launched in WebView2. An invalid runtime path scoped to one test process produced the explicit missing-runtime diagnostic on stderr. No WebView2 installation was removed. |
| AC-02 Tabs | Two fixture pages opened in independent tabs. Keyboard reorder, switch and close passed. The measured page viewport matched the browser area. HTTP fixture and the regression suite's public HTTPS page loaded. |
| AC-03 Navigation | URL and search resolution, back, forward, reload, stop, loading and the disconnected fixture error were exercised. |
| AC-04 Persistence | Bookmark create, edit and delete passed. The second app process found the first process's bookmark, matching history and search engine. History entry removal passed. |

Evidence: [write run](evidence/phase-1-write.json), [restart run](evidence/phase-1-read.json), [runtime diagnostic](evidence/phase-1-runtime-error.json), and [Phase 0 regression](evidence/phase-1-phase-0-regression.json). The regression covers per-tab Network/Runtime events, screenshot capture, responsive dimensions and untrusted IPC denial. See [the README](../README.md) to rerun.

The fixture uses the standard Windows WebView2 profile and a separate SQLite test database. Display scaling and runtime-version matrices still require broader coverage. Startup diagnostics are currently emitted on stderr. Browser chrome shortcuts are handled while focus is in the trusted shell. Inspector UI belongs to Phase 2.
