# ADR 0001: Windows child WebViews and per-view CDP

Status: accepted for the tested Phase 0 Windows configuration. See the [evaluation](../phase-0-results.md) for runtime evidence and remaining coverage.

Use a trusted React WebView for the harness and one native child WebView per browsing tab. Pin Tauri 2.13.1 and use its `unstable` feature for `Window::add_child`. On the UI thread obtain the specific WebView2 controller through `with_webview`, register native CDP receivers, and await domain enablement before navigating the child. No remote debugging listener is required. The PoC keeps COM objects on the WebView thread and attributes each callback to the buffer owned by that child.

Use the child bounds to change the viewport and query CSS dimensions separately. Use `Page.captureScreenshot` to capture child contents. Scope the application command to the trusted WebView with an app ACL and check its caller label in Rust. The WebView framework can expose its bridge object to a page while still rejecting privileged calls. A script-visible bridge object is therefore separate from effective access.

Tauri identifies the multi-WebView API as unstable, and `with_webview` makes the Windows binding version part of the dependency contract. Upgrades need the Phase 0 smoke checks. Separate child controllers share browser data unless profile management is explicitly configured. Native child rectangles also require deliberate layout, resize and focus handling in a production shell.

If child hosting or cleanup proves unsuitable, evaluate a small native WebView2 host for browsing while retaining the Tauri shell. This gives explicit control of controller creation, visibility and release at the cost of extra Windows code. Separate Tauri windows are simpler to lay out and useful as a diagnostic comparison, but would change the tab experience. If CDP screenshot capture is unreliable, compare native `CapturePreview`. If the CDP event path fails, test the native WebView2 network events for the supported subset and evaluate console support separately before changing scope.

References: [Tauri child WebViews](https://docs.rs/tauri/2.13.1/x86_64-pc-windows-msvc/tauri/window/struct.Window.html#method.add_child), [platform handle](https://docs.rs/tauri/2.13.1/x86_64-pc-windows-msvc/tauri/webview/struct.PlatformWebview.html), [WebView2 native APIs](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2?view=webview2-1.0.3296.44), [Tauri capabilities](https://v2.tauri.app/security/capabilities/).
