# Sidebar and profile preview

Teskify's sidebar has two local profiles, Personal and Work. Each keeps its own open tabs, groups, favorite shortcuts, bookmarks, history, search setting, and appearance. Use Settings for the four color palettes and intensity, or Organize tabs to pin the active tab and nest groups. Favorite shortcuts reopen a matching tab when it is already present. Pins and group assignments are remembered across restart, and restored tabs load when selected.

Personal retains its existing WebView2 data and library. Work uses a named WebView2 profile and a separate SQLite file. This uses [WebView2's profile isolation](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/multi-profile-support). The Windows fixture wrote a cookie and local-storage value in Personal, then opened the same origin in Work and found neither value. It also checked separate libraries and favorites, profile switching, nested groups, pinning, and persistence.

The screenshots use local fixture data. The current UI offers Personal and Work and does not import Arc or Dia data. Live page state and browser back/forward stacks are retained when switching profiles during a run. After restart, Teskify restores tab links and their organization.

- [Sidebar, favorites, pin and nested groups](evidence/teskify-profiles-preview.jpg)
- [Write and browser isolation checks](evidence/profiles-phase-1-write.json)
- [Restart and preference checks](evidence/profiles-phase-1-read.json)
- [Phase 0 regression](evidence/profiles-phase-0-smoke.json)
