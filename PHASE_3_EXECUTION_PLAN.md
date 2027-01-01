# Teskify Phase 3 — Local Evidence and Bug Reporting

**Status** 3A and 3B are implemented. 3C exports all saved reports in the active profile to Excel, JSON, Markdown or an offline HTML ZIP. Report deletion with confirmation and report-owned evidence cleanup is implemented. Phase 3D Windows exit checks were run on 1 January 2027; observed results are recorded below. Phase 3 delivers QARA-030–036 for v0.1.0. The [blueprint](TESKIFY_PROJECT_BLUEPRINT_v4.md#v01--phase-3---local-evidence-and-bug-reporting) defines the scope.

**3A verification** The Windows productivity smoke created a report through the new workbench, reopened it from the issue list, and verified Work had no copy of the Personal report. The Rust migration test reopened a schema version 1 library, preserved its settings, and verified report persistence, update and stale revision rejection. [Windows smoke](docs/evidence/phase-3a-productivity.json)

**3B verification** The Windows smoke prepared evidence from a native tab, attached one HTTP failure, one Console error, and a viewport PNG, then reopened the report and verified the PNG bytes. It removed the screenshot, rejected reuse of the evidence token, and denied a cross-profile save. [Windows smoke](docs/evidence/phase-3b-productivity.json)

**3C export verification** The Windows bulk-report build passed 15 Rust tests and the productivity smoke, including checking the generated Excel, JSON and Markdown files, profile isolation, delete confirmation/cancel, and preservation of unaffected reports. The earlier single-report path also verified optional PNG output and quick-note export. [Earlier export smoke](docs/evidence/phase-3c-report-export-smoke.json)

## Existing implementation

- The structured report workbench is available from the browser menu and the Inspector. Each local issue has a BUG identifier, status, priority, severity, description, steps, and expected and actual results. The Inspector still offers the quick JSON note. [Workbench](src/bug-reports.tsx) · [Inspector](src/inspector.tsx)
- The local library uses rusqlite. Schema version 2 adds structured reports to each profile database. Updates check the report revision to prevent stale overwrites. Reporting keeps the existing private-window and trusted-shell boundaries. [Report storage](src-tauri/src/reports.rs) · [SQLite library](src-tauri/src/library.rs) · [IPC capability](src-tauri/capabilities/trusted-ui.json)
- Reuse the Inspector’s bounded, redacted Network and Console records, plus local PNG capture. Associate evidence with the chosen report only after an explicit selection. [Inspector buffer](src-tauri/src/inspector_events.rs) · [Sanitization](src-tauri/src/qa_capture.rs) · [Capture](src-tauri/src/screenshot.rs)

## Implementation order

| Milestone | Backlog | Deliverable and acceptance |
| --- | --- | --- |
| **3A — Report model and composer** | QARA-030, QARA-031 | Add a versioned SQLite migration for reports. Create, edit, review, save, and reopen a report after restart. Support title, description, reproduction steps, expected and actual results, severity, and priority. Verify existing library data and legacy JSON files survive. |
| **3B — Environment and evidence** | QARA-032–034 | Capture the chosen page’s sanitized URL, timestamp, Teskify version, OS, and viewport. Let the user review and attach selected Console errors, Network failures, and screenshots. Reopen without the live source tab. Validate ownership, size limits, delete behavior, and cleanup on failed saves. |
| **3C — Local export** | QARA-035, QARA-036 | Export all saved reports from the active profile to Excel, JSON, Markdown or an offline HTML ZIP with issue details, environment and textual evidence. Keep quick-note export available. HTML uses relative attachment links and includes saved PNGs only on explicit choice. |
| **3D — Windows exit checks** | AC-09 and the Phase 3 portion of AC-10 | Verify migration, persistence, evidence recovery and deletion, export, IPC isolation, and Phase 2 regressions. Record results and unresolved failures before marking Phase 3 complete. |

## Decisions to validate before implementation

- Schema version 3 stores reviewed evidence and screenshots up to 4 MiB as report-owned SQLite rows and bounded BLOBs. Version 4 preserves report IDs after deletion. Report creation and evidence writes share a transaction. The HTML bundle will materialize approved attachments for offline export.
- Bind evidence selection to the active report, profile, and source tab or navigation generation. Resolve selected records through the trusted host. Save the reviewed, sanitized snapshot so reopening is independent of live Inspector buffers.
- Apply redaction at persistence and export boundaries. Reject unsafe paths. Handle report text as text in HTML. Screenshots need explicit content review because metadata sanitization cannot remove secrets visible in pixels.
- Keep the v0.1.0 flow local. Onboarding remains QARA-086 in Phase 4. The fullscreen desktop overlay remains proposed under QARA-087. Current screenshot capture is sufficient for Phase 3 evidence work.
- Excel writes text cells. Bulk Excel, JSON and Markdown include textual evidence and leave PNG files in the report store. The earlier single-report path supports an optional PNG; quick-note export remains separate. Exports use the native save dialog.

## Offline HTML export

From Bug Reports choose **Offline HTML (.zip)**, optionally check **Include saved screenshots**, then select **Export all reports**. Select **Open HTML** to open the exported snapshot in the default HTML app. Teskify extracts a temporary copy for this action. For a permanent copy outside Teskify, extract the saved ZIP and open `index.html`. The index links to the reports, and saved screenshots use relative paths under `attachments/`. The report reads escaped text, uses no remote assets and is generated from one active-profile read snapshot. The ZIP is staged beside the destination and published only after it is complete. The Windows smoke verified the relocated bundle and exact PNG bytes. A local Edge render verified that the index and image display. Phase 3D native Save dialog cancel and overwrite, plus a relocated offline HTML open, are recorded in the results below. The supported Windows matrix remains a Phase 4 item. [Windows smoke](docs/evidence/phase-3c-offline-html-smoke.json) · [QA Toolkit Enhancement](docs/qa-toolkit-enhancement.md)

## Validation checklist

- [ ] Migrate a version 1 Personal and Work library with existing bookmarks, history, and settings. Check that a failed migration leaves existing data usable.
- [ ] Compose independently in Personal and Work. Save, restart, reopen, edit, and delete. Verify private-window restrictions and deny report commands from a website WebView.
- [ ] Attach specific evidence to a report, navigate or close the source tab, then reopen the report. Reject stale or cross-profile selections, oversized files, and unsafe paths. Simulate a failed attachment write and check for incomplete records or orphan files.
- [ ] Use synthetic secrets in URL components, headers, bodies, and Console text. Confirm sensitive values stay out of stored and exported evidence. Export text containing HTML and confirm it opens as inert text.
- [ ] Open exported JSON and the relocated HTML bundle offline. Verify attachment links, cancellation, and error feedback. Repeat Phase 2 regressions for capture, Inspector, and Responsive Workspace.

## Phase 3D Windows results

Observed on 1 January 2027, Windows 10.0.26300, WebView2 159.0.4402.78, from `main` at `1ef42ef` plus the smoke harness fix in this change. Live `%LOCALAPPDATA%\com.qara.phasezero\browser.sqlite3` hash stayed `5A603F5173C7CD5ED6D688918809C1614471A39CCE893D29616C4BCFCD3136C9`. No live `%LOCALAPPDATA%\com.teskify.browser\browser.sqlite3` was created.

- `npm.cmd run build` and locked `cargo build --features tauri/custom-protocol` passed. `cargo test --locked` passed 22 tests, including schema v1 reopen, Personal/Work legacy copy, and HTML attachment-failure preservation.
- README smokes passed: write, read, zero, productivity, private, capture, inspector, responsive. Productivity verified Excel/JSON/Markdown files, the relocated HTML ZIP, exact PNG bytes, and `Open HTML`.
- The relocated ZIP was extracted to a folder with spaces. Edge opened `index.html` over `file://`. The index, escaped `<script>fixture</script>` text, relative `attachments/bug-2-3.png` link, and the viewport image rendered. The exported JSON opened and contained the fixture titles without `fixture-hidden`.
- Native Save used an isolated `TESKIFY_PHASE1_SMOKE=preview` profile so the live library was not opened. Cancel closed **Save as — teskify** and wrote no file. Saving Excel to `D:\Temp\teskify-phase3d-native-export\phase3d-native.xlsx` wrote a workbook with `Teskify fixture report`. Saving the same path again showed **phase3d-native.xlsx already exists. Would you like to replace it?** with **Replace** and **Cancel**. After that prompt the destination file was rewritten.
- `scripts/smoke.ps1` needed a UTF-8 BOM so Windows PowerShell 5.1 keeps the bookmark fixture `é`, and `Add-Type -AssemblyName System.IO.Compression.FileSystem` so the productivity ZIP checks can load `ZipFile`.

Still open: a failed v1 library migration on a real Personal/Work database with bookmarks and history; a dedicated GUI restart/reopen of a saved report; oversized or unsafe attachment paths in the GUI; GUI error feedback for a denied export destination; and the Phase 4 Windows/WebView2 matrix. The last checklist box stays open because denied-destination error feedback was covered by a Rust unit test, not a GUI run.
