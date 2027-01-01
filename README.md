# Teskify

Windows QA browser, formerly Qara. See the [product blueprint](TESKIFY_PROJECT_BLUEPRINT_v4.md), [Phase 2 completion report](docs/phase-2-completion.md), [Phase 1.5 results](docs/phase-1-5-results.md), and [hosting ADR](docs/adr/0001-webview2-hosting.md).

Prerequisites are Node.js 22, Rust with the Windows MSVC toolchain, Visual Studio Build Tools with C++ and a Windows SDK, and the Microsoft Edge WebView2 Runtime.

Use a Developer PowerShell for Visual Studio if Cargo cannot find `link.exe`. If Rust was installed without updating PATH, add `$env:USERPROFILE\.cargo\bin` to the current session before building.

```powershell
npm.cmd ci
npm.cmd run build
cargo build --locked --manifest-path src-tauri/Cargo.toml --features tauri/custom-protocol
.\src-tauri\target\debug\teskify.exe
```

Enter an address or search in the toolbar or on the New tab screen. Use the sidebar for tabs, **Bookmarks**, **History**, and **Settings**. The first toolbar button collapses the sidebar into a compact tab strip. Switch between **Personal** and **Work** in the sidebar and choose a color and intensity in **Settings**. Use **Favorites** to keep a shortcut to the current page. **Organize tabs** lets you pin a tab, create a group, and choose its parent group. Drag a tab into a group or drag a group onto another group to nest it. A focused tab can also move with Alt+Up/Down in the sidebar or Alt+Left/Right in the strip.

Personal keeps the library in `%LOCALAPPDATA%\com.teskify.browser\browser.sqlite3`. Work has a separate SQLite library and WebView2 profile. Teskify remembers pinned tabs, groups, shortcuts, profile colors and the global Light, Dark or System mode. Saved tabs load when selected after restart. See the [profile checks and limitations](docs/profile-preview.md).

On the first launch after this rename, Teskify copies existing local data from `%LOCALAPPDATA%\com.qara.phasezero\` into `%LOCALAPPDATA%\com.teskify.browser\` when the new folder does not already contain a library. That copy includes the Personal and Work SQLite files, reports, and WebView2 profile data. Named Work and smoke profiles are renamed to the Teskify profile identifiers. Sidebar state stored under `qara.sidebar.v1` is copied to `teskify.sidebar.v1`. The old folder is left in place after the new path is in use. Close any older build before the first Teskify launch so the copy can read the previous files.

Open the **…** browser menu to reopen or duplicate a tab, protect a tab for testing, open a private window, zoom, enter fullscreen, find text, print, save a PDF, or view Downloads. **Settings** contains startup, appearance, tabs, performance, privacy, and local data tools. Use the footer metrics to jump to Performance. Memory saver starts off. Tabs opened with the Inspector are protected until you remove their testing protection. Links that request a new window, including `target=_blank` and `window.open`, open a tab in the same profile when the address is allowed.

Use **Inspector** for live Network and Console activity, Tester Mode, the Cookie Manager, User-Agent settings and environment switching. Network details show redacted headers and bounded payload or response previews when requested. Open **Responsive Mode** to compare live previews at different viewport sizes with shared navigation, scrolling and reload enabled by default. The camera beside **Inspector** captures the full Windows desktop. Drag to select an area, then press **Ctrl+C** or click **Copy** to paste the image in another app. The preview can also save a PNG. For a screenshot of just the active page, open **Inspector → Capture & Bug Report**.

Run the regression suites against the built executable with port 4317 free:

```powershell
.\scripts\smoke.ps1 -Phase write
.\scripts\smoke.ps1 -Phase read
.\scripts\smoke.ps1 -Phase zero
.\scripts\smoke.ps1 -Phase productivity
.\scripts\smoke.ps1 -Phase private
.\scripts\smoke.ps1 -Phase capture
.\scripts\smoke.ps1 -Phase inspector
.\scripts\smoke.ps1 -Phase responsive
```

The write and read runs exercise the Phase 1 shell and use a separate test database. The zero run retains the Phase 0 harness and checks CDP, viewport, capture and IPC. Productivity, private, capture, Inspector and Responsive runs use isolated test data and write reports under `%LOCALAPPDATA%\com.teskify.browser`. The Responsive fixture uses ports 4319 and 4320.

Run `.\scripts\benchmark-resources.ps1` with port 4317 free to measure the Windows debug build. The benchmark uses a fresh temporary WebView2 data directory, samples Teskify and its WebView2 process group, and tests native child cleanup over 45 tab closes. It writes JSON metrics under `docs/evidence`.

Each loaded tab has its own controller. Tabs in the same profile share that profile's site data. Installer packaging is separate from the desktop build above.
