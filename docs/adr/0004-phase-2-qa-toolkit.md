# ADR 0004 — Built-in QA Toolkit

**Status** Implemented for the Windows desktop build. See the Phase 2 completion report for runtime and test coverage.

## Inspector data and tab isolation

The Rust host subscribes to WebView2 DevTools events per controller. Network and Console keep separate bounded buffers and cursors. The frontend pulls batches for the selected tab. Rust sanitizes exported event fields and serves a supported payload or response preview only when the user opens it. Capture preview requests are scoped to the active tab and its request generation. The trusted React shell is the only WebView that can use the app's IPC commands.

## Responsive Workspace and Tester Mode

Each device uses a native child WebView and its own emulated CSS viewport. The app clips controllers to their cards and the canvas. Windows positions and scales the native surfaces while the browser's original controller stays alive. Fresh isolated QA sessions are the default. The explicit shared QA policy recreates the devices in a fresh shared context. Follow URL uses a trusted anchor intent and a verified committed destination. The shared reload performs a fresh GET. Scroll uses relative progress on matching URLs. Click/text replay stays scoped to the verified local fixture.

The workspace closes the controllers before removing its temporary user data folder. Cleanup waits on the dedicated WebView2 browser process and retries folder removal with a bounded delay. Returning to the normal browser starts cleanup in the background. Closing Teskify waits for its pending cleanup jobs. [WebView2 process and folder lifetime](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/process-related-events?tabs=win32cpp#handle-main-browser-process-exited)

Tester Mode applies tab-scoped cache, service worker and origin blocking overrides. It stores the prior app-owned settings and restores them on exit. Browser-wide profile policy carries separate scope and remains with the existing browser controls.

## Screenshot capture

The Inspector captures the active visible tab using `Page.captureScreenshot` and rejects a page change during acquisition. The camera beside Inspector captures the virtual Windows desktop, including attached displays, using GDI in a per-monitor DPI-aware thread. React opens the selection dialog over a frozen preview after the native surface is hidden. The UI converts the displayed selection to integer pixels of the original raster. Rust keeps one snapshot and validates the capture handle and region. Full page-viewport export preserves the original PNG bytes. Desktop previews are scaled for display while save and copy use the original pixel coordinates. [Virtual screen metrics](https://learn.microsoft.com/en-us/windows/win32/gdi/multiple-monitor-system-metrics)

The page budget is 20 megapixels and 24 MiB of base64 IPC data. The desktop budget is 48 megapixels with a smaller preview passed to the shell. Copy places a bitmap on the Windows clipboard after an explicit user action. Save uses a native picker and an atomic replacement in the destination folder. Cancel discards the snapshot and restores the browser. Private windows continue to block these screenshot actions. Individual device captures remain available in the Responsive Workspace. [CDP screenshot](https://chromedevtools.github.io/devtools-protocol/tot/Page/#method-captureScreenshot) · [Windows clipboard](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setclipboarddata)

The Windows smoke test captured a 4560 × 1280 virtual desktop, exercised the Ctrl+C flow, and verified the bitmap dimensions and crop bytes. The native clipboard round trip was skipped because the interactive clipboard already contained data and Windows denied creation of a separate window station. [Desktop screenshot smoke](../evidence/desktop-screenshot-smoke.json)
