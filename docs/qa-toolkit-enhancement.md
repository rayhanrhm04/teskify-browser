# Teskify QA Toolkit Enhancement

The [product blueprint](../TESKIFY_PROJECT_BLUEPRINT_v4.md#21-authoritative-release-scope) assigns release scope. This specification covers design, feasibility and acceptance. The release claims below depend on fixture tests on the supported Windows and WebView2 matrix.

## Quick access and discoverability

Keep browsing primary. Reuse the existing toolbar, status bar, contextual Inspector, design tokens and Light, Dark and System themes. Keep the website viewport usable, including narrow windows and Windows display scaling. The toolbar audit must check width, focus, child WebView overlap, tooltip clarity, active states and duplication of actions across existing surfaces before choosing final placement.

| Tool | Current entry point or status | Release action |
| --- | --- | --- |
| Responsive Workspace and Screenshot Capture | Browser toolbar. Viewport capture also lives in Inspector. | Keep direct access in v0.1.0 and distinguish desktop and viewport capture by label. |
| Network and Console Inspectors | Tabs inside the contextual Inspector. | Add direct actions in v0.1.0 that open the existing dock at the right tab. |
| Tester Mode | Inspector Tools and a contextual status entry. | Make the action discoverable before activation and show which tab is protected. |
| Bug Reporting | Browser menu and Inspector capture section. | Give the existing report flow a direct primary entry in v0.1.0. Preserve the current composer and evidence policy. |
| Smart, Performance and Accessibility Inspectors | Planned. | Register direct actions as each feature becomes functional in v0.1.2. |
| Screen Recording | Release unassigned. | Spike QARA-099 must validate target capture, permission and recording indicator, stop/cancel and cleanup, local output, and measured CPU/memory/disk use. Keep any recording action hidden until the feature ships. |

For v0.1.0, one click from the normal browser surface opens, focuses or toggles the intended tool for the active eligible tab. Use named icons with descriptive tooltips and keyboard-accessible controls. At supported compact sizes, retain direct access through the visible shell or dock. Keep complementary context actions where useful.

For v0.1.1, route pins, shortcut bindings, the searchable Command Palette and context actions through one typed shell action registry. Keep static action IDs and shared availability predicates. Persist pin order and shortcut overrides locally, with reversible defaults. Reserve OS/browser shortcuts and reject conflicts. Validate keyboard navigation, focus return, tab switches and private-window behavior. The registry reflects the installed release. Shipped actions that require a live page may be disabled with a reason.

## Smart Inspector

- **Element Inspector.** Add an explicit picker for hover and selected highlighting, DOM attributes, selected computed styles, bounds and position, accessible role and name, and parent/child navigation. Show the frame context. Prove same-origin and cross-origin frame behavior separately, and support open Shadow DOM when validated. Show an understandable unavailable state for inaccessible contexts.
- **Smart Selector and Selector Validator.** Generate ranked candidates, validate current match count and uniqueness, highlight matches, and allow manual selector tests with syntax feedback. Prefer role/name, labels, test attributes and stable semantic attributes. Flag generated IDs/classes, long chains, positional selectors and fragile paths. Explain the trade-offs and supply alternatives. Stability is a heuristic estimate from the current page. The engine runs locally without AI services, credentials or network calls.
- **Locator Generator.** Generate, validate and copy Playwright, Cypress, Selenium, Robot Framework, CSS and XPath outputs. Cover Playwright `getByRole`, `getByTestId`, `getByLabel` and `getByText`, plus CSS attribute selectors and relative semantic XPath when appropriate. Escaping, exact or partial matching, role/name logic, configured test-id attributes, and frame/shadow behavior vary by framework and binding. Document supported dialects and validate emitted snippets against versioned fixtures using the corresponding test tools. In-app evaluation verifies the live query available to Teskify. Identify syntax-only or live-match-only validation explicitly. The installed toolkit does not need a bundled automation runner.
- **Locator Collection.** Save versioned, structured locator records in profile-local SQLite. Include project/page group labels, custom name and description, strategy/value and supported context metadata. Provide search, filtering, edit/delete, JSON export and framework code snippet export. Reuse existing navigation and profile boundaries. Use stable IDs and a small versioned export contract for future user-directed Browser Lab consumption in v0.3.0.

## Performance Inspector

Reuse the Network Inspector event pipeline for request counts, transferred size, JS/CSS/images/fonts, failed and slow resources and timeline. Add local lab LCP, CLS and INP when the runtime and observation window support them. Display measurement start/end, conditions, and interaction count for INP. Mark absent interactions, late attachment and unavailable values. Distinguish local lab data from real-user field data. Field data services are outside this release.

Measure DNS, connection, TLS, TTFB, DOMContentLoaded and page loading duration. Test cache hits, reused connections, redirects, cross-origin timing restrictions and incomplete navigations so zero, unavailable and measured values are distinguishable. Evaluate long tasks, network throttling, offline simulation and CPU throttling independently on WebView2. Test tab scope and restore settings after disabling, switching targets or encountering errors. Preserve bounded local run history with comparison, configurable budgets and report export. Compare only runs with matching metric definitions and show differences in test conditions. Starting, stopping and closing an inspector must bound collection, tear down listeners and preserve the existing Network session.

## Accessibility Inspector

Evaluate a locally bundled, pinned axe-core or equivalent engine and verify license and runtime compatibility. Scan on demand. Cover missing alt text, contrast, form labels, accessible names, ARIA validity, heading hierarchy and supported keyboard checks. Present severity, relevant element highlights, explanations and remediation, and allow local export. For inaccessible frames and roots, show scan coverage. Distinguish automated findings, inconclusive results and manual checks such as actual focus order, keyboard workflows and assistive technology use. An automated scan cannot establish full WCAG compliance.

## Architecture and data boundaries

- Keep Rust, Tauri 2, React, TypeScript, WebView2, SQLite and supported CDP. Reuse the existing tab lifecycle, contextual dock, permissions, bounded per-tab streams and export paths. Use on-demand sessions in the existing app process where feasible.
- Scope inspector requests, node IDs and results to profile, tab, frame and navigation generation. Invalidate stale targets and clear highlights, instrumentation and listeners on navigation, stop and close. Compare behavior when a tab is reactivated, unloaded or closed during an operation. Use narrow trusted-shell IPC contracts and bounded validation. Expose no raw CDP bridge or privileged command to a website.
- Return only needed attributes and text. Preserve redaction, exclude input values and credentials, and avoid persistent DOM snapshots or raw performance traces by default. Sanitize page identifiers and render page/locator text literally. Store/export only explicitly selected data; retain private-window restrictions. Local features work offline. User-configured external integrations retain their approved versions, while features requiring a Teskify cloud service start at v2.0.0.

## Feasibility and acceptance

| Gate | Dependencies and risks | Exit evidence |
| --- | --- | --- |
| QARA-088, v0.1.0 direct entry | Existing shell, dock, viewport geometry and conditional actions. Crowding or native WebView covering host UI. | Open each released primary tool in one click; verify tooltips, active state, keyboard focus, Light/Dark/System, supported sizes and scaling, private and empty tabs. No future tool placeholders. |
| QARA-090–092, v0.1.1 access | Action registry, local preferences and content-to-shell shortcuts. Shortcut collisions and persistence across upgrades. | Pin/unpin/reorder and remap/reset across restart. Open the palette from shell/content, use keyboard and restore focus. Match visibility/availability across pin, palette and context routes. |
| QARA-093, Element Inspector | CDP DOM/overlay and accessible tree candidates require Windows validation. Frames, shadow roots and DPI may affect targeting. | Test nested elements, independent tabs, navigation mid-pick, iframe origins and open/closed roots. Confirm highlight alignment under scroll/zoom/DPI and report unsupported contexts. |
| QARA-094–096, locators | Framework semantics and escaping, unstable DOM, SQLite migration and project isolation. | Test zero/one/multiple matches, dynamic IDs, accessible-name differences, quoting/Unicode and supported frame/root contexts. Verify selected candidates with versioned framework fixtures, clipboard copy, collection CRUD, restart, profile isolation, JSON and code export. |
| QARA-097, Performance Inspector | WebView2/CDP timing and supported emulation, bounded data, device variability. | Compare controlled fixture timings against a reference in the test harness. Test cache, redirect and cross-origin cases, missing INP, throttling/offline and restoration. Verify budgets, comparisons, history, exports and cross-tab isolation. Compare idle CPU/memory with collection disabled and enabled, record targets after baseline measurement. |
| QARA-098, Accessibility Inspector | Scan engine, WebView2 coverage, cross-origin frames, page mutation and scan cost. | Use positive and negative fixtures for rule coverage. Check severity, visible highlights, remediation, partial coverage, manual flags, export, cancel/timeout and teardown. Measure scan load and verify browser responsiveness. |
| QARA-099, Screen Recording spike | Native or WebView2-compatible capture approach is unverified. Consider user consent, multimonitor/DPI, protected content, file size and performance. | Record capability, failure cases, bounded resource use and a release-scope recommendation before scheduling implementation. |

Run targeted unit and fixture tests, Windows desktop interaction and scaling checks, and regressions for navigation, Inspector streaming, Responsive Workspace, screenshot and bug reports. Record supported runtime versions and limitations. Feasibility findings inform scope before implementation commitments.
