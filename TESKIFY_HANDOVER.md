# Teskify development handover

Teskify is a Windows desktop QA browser targeting public v0.1.0. This handover covers the verified Phase 2 baseline, desktop screenshot update and Phase 3 local reporting. The [product blueprint and roadmap](TESKIFY_PROJECT_BLUEPRINT_v4.md#12-development-roadmap) govern release scope.

## Implementation and milestones

| Milestone | Status | Current behavior or remaining work |
| --- | --- | --- |
| Phase 0, 1, and 1.5 | Complete on the tested baseline | Native browser hosting, tab lifecycle and navigation, local bookmarks and history, profiles, themes, Settings, private windows, downloads, and productivity tools. |
| Phase 2, 2A–2J | Complete on the tested baseline | Network and Console Inspector, multi-device Responsive Workspace, Tester Mode, scoped QA utilities, and PNG capture. The subsequent desktop update moved the camera beside Inspector and added full desktop capture, area selection in a frozen preview, and Windows clipboard copy. |
| Phase 3, local evidence and bug reporting | 3A–3C implemented. 3D Windows exit checks recorded on 1 January 2027; remaining library-migration and matrix items stay open. | The composer supports environment metadata, Network/Console evidence and a reviewed viewport screenshot. The workbench exports all saved reports in the active profile to Excel, JSON, Markdown or an offline HTML ZIP with optional saved screenshots. Report deletion cleans up saved evidence. Native Save cancel and overwrite, relocated offline HTML, and Phase 2 capture/Inspector/Responsive smokes were observed on the tested Windows baseline. |
| Phase 4, Release & Hardening | Pending | Validate the installer and supported Windows/WebView2 matrix. Deliver onboarding (QARA-086, AC-18) and direct access to released QA tools (QARA-088, AC-19). Fullscreen desktop selection remains proposed under QARA-087. |
| v0.1.1 and v0.1.2 | Planned | Customize QA access in v0.1.1. Validate and deliver Smart, Performance and Accessibility Inspectors in v0.1.2. Screen Recording remains unassigned pending feasibility. [QA Toolkit Enhancement](docs/qa-toolkit-enhancement.md) |

[Phase 2 completion report](docs/phase-2-completion.md) · [Current desktop screenshot build](src-tauri/target/debug/teskify-desktop-screenshot.exe)

## Architecture and source map

| Area | Decision and entry points |
| --- | --- |
| Browser and persistence | Tauri 2, Rust, React/TypeScript, native child WebView2 controllers, and local SQLite. Regular sites are isolated from privileged shell IPC. See [main.rs](src-tauri/src/main.rs), [trusted-ui.json](src-tauri/capabilities/trusted-ui.json), [library.rs](src-tauri/src/library.rs), [browser.tsx](src/browser.tsx), and [settings.tsx](src/settings.tsx). |
| Inspector and Tester Mode | Bounded per-tab Network and Console buffers. Rust redacts data before IPC and serves eligible body previews on demand. Tester Mode owns tab-scoped overrides and restores prior settings. See [inspector_events.rs](src-tauri/src/inspector_events.rs), [qa_capture.rs](src-tauri/src/qa_capture.rs), [tab_tools.rs](src-tauri/src/tab_tools.rs), and [inspector-feed.ts](src/inspector-feed.ts). |
| Responsive Workspace | Live native controllers with isolated QA sessions by default and an explicit shared QA option. The original tab survives workspace exit. See [responsive.rs](src-tauri/src/responsive.rs), [responsive_native.rs](src-tauri/src/responsive_native.rs), [responsive_follow.rs](src-tauri/src/responsive_follow.rs), and [responsive-workspace.tsx](src/responsive-workspace.tsx). |
| Capture | CDP captures a tab. Win32 GDI captures the virtual desktop. Rust owns the original raster, validates crop geometry, and writes PNGs or a bitmap to the Windows clipboard on user action. The shell currently displays the frozen image in a dialog. See [screen.rs](src-tauri/src/screen.rs), [screenshot.rs](src-tauri/src/screenshot.rs), and [screenshot.tsx](src/screenshot.tsx). |

See [hosting ADR](docs/adr/0001-webview2-hosting.md), [SQLite ADR](docs/adr/0002-browser-library.md), and [QA toolkit ADR](docs/adr/0004-phase-2-qa-toolkit.md).

## Latest recorded tests and limitations

- Desktop screenshot build passed TypeScript/Vite, 11 Rust unit tests, and the capture, private, Responsive, Phase 0, and productivity smokes. The capture smoke measured a 4560 × 1280 virtual desktop and verified crop pixels, bitmap dimensions, the Ctrl+C flow, and tab restoration. Native clipboard round-trip and paste into another application remain unverified. The clipboard was occupied and Windows denied creation of an isolated window station. [Desktop screenshot smoke](docs/evidence/desktop-screenshot-smoke.json)
- Phase 2 baseline on Windows x64 10.0.26300 with WebView2 159.0.4402.78 passed Phase 1 write/read and the QA gates. Inspector steady p95 was 239 ms, with recovery after 1,000 requests and 10,000 Console messages. Browser cleanup passed 45 tab closes. Responsive benchmarks passed at 1, 2, 4, and 6 devices. Six is the measured ceiling on that machine, with three as the default. An earlier run left one temporary fixture folder. The final benchmark cleaned every folder it created. [Inspector load](docs/evidence/phase-2-final-inspector.json) · [Browser cleanup](docs/evidence/phase-2-final-resources.json) · [Workspace benchmark](docs/evidence/phase-2-final-workspace-resources.json)
- Mixed-DPI selection, IME, minimum Windows/WebView2 versions, and installer behavior still need release validation. Native Save dialog cancel and overwrite were exercised on 1 January 2027; see the Phase 3D results in the [Phase 3 execution plan](PHASE_3_EXECUTION_PLAN.md). Responsive URL sync covers verified same-origin navigation. Click and text replay remain limited to the verified local fixture. Desktop capture has a 48-megapixel budget and is unavailable in Teskify private windows. [Release coverage](docs/phase-2-completion.md) · [Capture limits](docs/adr/0004-phase-2-qa-toolkit.md)

## Lightshot-like fullscreen screenshot overlay

**Proposed Phase 4 follow-up (QARA-087).** The current camera captures the desktop and opens a scaled preview dialog. The proposal moves selection onto a fullscreen overlay in Teskify’s visual style.

- **Launch and select.** Use the camera beside Inspector. Freeze the virtual desktop before the overlay appears, then dim the area outside the selection. Support drag selection, resizing or redrawing, a visible pixel-size readout, and a full-desktop action. Keep the page-only capture entry in Inspector.
- **Copy, save, and cancel.** Provide Copy and Ctrl+C, Save PNG with an explicit destination, and Escape or Cancel. Copy makes the image available for Ctrl+V in an image-capable app. Cancellation leaves files and clipboard contents untouched.
- **Preserve native geometry and state.** Map selection to original raster pixels at mixed Windows scaling, across monitor boundaries, and with negative monitor coordinates. Use a single capture session, restore focus, release overlay windows and snapshot memory on every exit path, and handle capture or save errors without leaving the desktop covered.
- **Verify before marking complete.** Test one and multiple monitors, mixed DPI and negative coordinates, exact output pixels for selected area and full desktop, real paste into a Windows application, PNG save/cancel, and repeated launch/cancel. Preserve the trusted-shell IPC and private-window policy.

## Next implementation tasks

1. Finish any remaining Phase 3D checklist items that the 1 January 2027 Windows run left open, then start Phase 4 only after that review. See the [Phase 3 execution plan](PHASE_3_EXECUTION_PLAN.md).
2. In Phase 4, run the Windows release matrix and verify the existing screenshot clipboard path end to end. Deliver QARA-086, QARA-088 and the installer gates.
3. Confirm whether QARA-087 belongs in public v0.1.0, then validate the fullscreen overlay approach and implement it in its approved scope.
