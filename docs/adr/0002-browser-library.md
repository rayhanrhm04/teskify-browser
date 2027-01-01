# ADR 0002: Local browser library and blank tabs

Use bundled SQLite through rusqlite for bookmarks, history and browser preferences. The browser core owns the connection. The first migration creates three tables and records the schema version. A separate database is used for smoke tests. Reads and writes use bound SQL values. Bookmarks and visits remain on the device.

Keep a new tab in React until it receives an address. Then give it a native WebView2 child. A blank tab or library panel covers the previous view by hiding its native controller. When a site is visible, the shell measures the viewport and passes both its position and size to the native controller. This keeps the child inside the page area when the sidebar turns into a tab strip. Each loaded tab retains its native navigation state without allocating a controller for every blank tab.
