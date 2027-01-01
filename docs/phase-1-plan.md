# Phase 1 execution

1. Reuse the isolated native child views and provide a tab strip, navigation toolbar and viewport sized to the window.
2. Wire WebView2 navigation, title, loading, failure and back/forward state into the toolbar. Keep the Phase 0 harness available in its smoke mode.
3. Add SQLite bookmarks, history and browser preferences under the local app data directory.
4. Build with the installed Windows SDK. Verify address entry, tab lifecycle, navigation, layout, library mutations and persistence across restart. Recheck the existing Phase 0 smoke suite.
