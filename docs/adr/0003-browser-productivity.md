# ADR 0003 — Phase 1.5 native browser operations

**Decision status:** implemented and exercised on Windows with WebView2 159.0.4402.78. See [Phase 1.5 evidence](../phase-1-5-results.md).

## Native boundary and window isolation

Reuse the trusted React shell and Rust command entry point. Newly introduced keyboard events target the `main` WebView. Native site WebViews receive neither privileged commands nor event access. Window startup enables non-client regions on the shell only when the runtime supports them.

Private windows run the same executable in a separate process with a dedicated temporary WebView2 user data folder. Child controllers request InPrivate mode. The backend checks the resulting native profile before navigation. The app opens an in-memory SQLite library, suppresses visit recording and shell session restore, and blocks default screenshot and report persistence. Closing the private process releases the data directory. Download and explicit PDF saves remain user-directed file operations.

## Resource and tab lifecycle

Working set, private bytes and elapsed CPU time come from Windows process counters for the app process and the WebView2 process list. PIDs are deduplicated. CPU deltas match process identity and normalize by available logical processors. The UI marks unavailable samples and does not attribute shared process memory to individual tabs. Measurements in a private window cover its own process and WebView2 environment. [WebView2 process model](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/process-model)

Suspension uses native `TrySuspend` and `Resume`. Closing a tab or unloading it removes the controller and listeners. Unload keeps the URL and selected browser metadata for a later reload. The backend checks active state, loading, protected state, site exceptions, audible playback and active downloads before attempting a background transition. Memory saver defaults off. Browser developers can explicitly protect a tab. Opening the Inspector applies protection through the same guard. [WebView2 suspend](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2_3)

## Scoped data changes

Profile-wide clearing uses explicit WebView2 data categories. Current-site clearing validates the selected origin and targets local storage, IndexedDB, Cache Storage and service workers. Cookies and HTTP cache are managed at profile scope because shared domains or cache behavior can affect other origins. Site permission reads and writes use WebView2 Profile4 for the selected origin and permission kind. Windows notification settings remain controlled by the operating system. [WebView2 Profile2](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2profile2) · [Profile4](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2profile4) · [CDP Storage](https://chromedevtools.github.io/devtools-protocol/tot/Storage/)

## Files and optional controls

Downloads stay under WebView2’s native transfer handling and use its reported state and byte counts. The Teskify list is session-local and grouped by profile. Rust stores the native path and exposes Explorer only for a completed file. The PDF path comes from a native save dialog. Import uses an HTML parser for bookmark files and a CSV parser for documented history exports. Preview and commit are scoped by profile and commits use a transaction. [WebView2 downloads](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2downloadoperation) · [WebView2 printing](https://learn.microsoft.com/en-us/microsoft-edge/webview2/how-to/print)

The autoplay control was conditional on reliable runtime support. The default WebView2 autoplay policy remains in effect. A future control requires a supported implementation and a QA behavior check.
