# TESKIFY

## Product, UX & Engineering Blueprint

**Product:** Windows-first QA Browser\
**Former codename:** Qara\
**Release target:** v0.1.0\
**Document version:** 4.1\
**Status** Phase 2 exit checks passed on the tested Windows baseline. Phase 3C has bulk Excel, JSON, Markdown and offline HTML ZIP export. Phase 3D remains pending. [Phase 2 completion report](docs/phase-2-completion.md) · [Phase 3 plan](PHASE_3_EXECUTION_PLAN.md)\
**Tagline:** Browse. Inspect. Automate. Integrate.

> Teskify is a desktop browser built for software quality work. The browser
> is the center of the product. QA inspection, headed and headless
> automation, API testing, integrations, and AI-agent connectivity
> extend that browser experience.

------------------------------------------------------------------------

# 0. Document status

This blueprint updates v3 for Teskify and adds Phase 1.5 to v0.1.0. The Windows results document the implementation and remaining release coverage. [Phase 0 results](docs/phase-0-results.md) · [Phase 1 completion](docs/phase-1-completion.md) · [Phase 1.5 results](docs/phase-1-5-results.md)

Keep WebView2 as the visible runtime, keep privileged IPC exclusive to the trusted shell, and validate engine capabilities on Windows before advertising them. Keep Playwright-managed browser processes separate and retain bidirectional MCP as specified for later versions.

------------------------------------------------------------------------

# 1. Product Definition

## 1.1 Product vision

Teskify is a **Windows desktop browser designed for QA engineers and
developers**. It combines everyday browsing with practical website
inspection and testing workflows. It can run a visible browser for
manual work and orchestrate separate headless browser sessions for
automation.

Teskify also connects to external QA tools and AI agents through native
integrations, APIs, CLI/SDK adapters, and Model Context Protocol (MCP).

## 1.2 Product positioning

**Teskify is a QA Browser, not a generic QA platform with a browser
embedded in it.**

The browser remains the primary surface: - Users browse websites in
Teskify. - Users inspect the active page and its behavior. - Users launch
automation sessions related to a site or workspace. - Users collect
evidence and create bug reports. - Users connect external QA tools and
AI agents to extend workflows.

The product should feel like a browser first and a QA workbench second.

## 1.3 Product promise

**Browse. Inspect. Automate. Integrate.**

A user should be able to: 1. Open a website in Teskify. 2. Inspect network
activity, console messages, and responsive layouts. 3. Capture
reproducible evidence. 4. Run headed or headless browser automation. 5.
Use API and external QA tools. 6. Connect AI agents to approved Teskify
capabilities. 7. Export or send test evidence to issue and test
management systems.

## 1.4 Problem statement

Web QA workflows are fragmented across browsers, DevTools, automation
runners, API clients, screenshot tools, issue trackers, and AI
assistants. Testers repeatedly move data between tools and manually
assemble evidence.

Teskify reduces this fragmentation by making the browser the central
workspace and connecting the surrounding tools through a consistent
integration layer.

## 1.5 Target users

  -----------------------------------------------------------------------
  Persona                             Main need
  ----------------------------------- -----------------------------------
  Manual QA Engineer                  Browse, inspect, perform
                                      exploratory testing, capture
                                      evidence

  QA Automation Engineer              Run tests, inspect failures, view
                                      screenshots and traces

  Frontend Developer                  Debug network, console, and
                                      responsive behavior

  Mobile QA Engineer                  Access mobile automation tools and
                                      test evidence

  QA Lead                             Review reports, connect test
                                      management tools, standardize
                                      workflows

  AI-assisted developer/tester        Allow an agent to use approved
                                      browser and QA tools
  -----------------------------------------------------------------------

## 1.6 Product principles

-   **Browser-centric:** browser navigation and web content remain the
    primary experience.
-   **Discoverable QA:** surface frequently used QA tools directly, with compact controls, clear icons and descriptive tooltips. Keep manual and automation workflows consistent, preserve space for web content, and retain Teskify's existing branding, shell and design tokens.
-   **Human + agent:** all important workflows should be usable by a
    person; selected workflows may also be exposed to agents.
-   **Local-first:** local browsing data and evidence stay on the device
    unless the user explicitly exports or shares them.
-   **Integration-friendly:** use existing tools rather than
    reimplementing every mature QA product.
-   **Engine separation:** visible browsing and headless automation are
    different runtime modes.
-   **Evidence-oriented:** test results should be accompanied by useful
    screenshots, logs, traces, and metadata.
-   **Secure by default:** websites and external tool servers are
    untrusted until granted specific permissions.
-   **Measured performance:** do not promise lower memory use than
    Chromium browsers without benchmarks.

------------------------------------------------------------------------

# 2. Product Scope and Architecture at a Glance

## 2.1 Authoritative release scope

This table and Section 15 are the source of truth. **MVP means v0.1.0.**
Future specifications, diagrams, tests, backlog and optional research do not
expand this scope. Moving features between versions requires an explicit
product decision; align conflicting text with this allocation.

| Version | Committed scope |
| --- | --- |
| v0.1.0 - Browser & QA Foundation (MVP) | Tauri 2 + Rust + WebView2; tabs/navigation; bookmarks/history; Phase 1.5 Browser Experience & Productivity; Phase 2 Built-in QA Toolkit including Network, Console, the multi-device Responsive Testing Workspace, Tester Mode, QA utilities and screenshots; Phase 3 local bug reporting; Phase 4 First-Run Experience & Onboarding and direct access to released QA tools |
| v0.1.1 - Browser Experience Enhancement | Customizable Quick Access Toolbar, pinned tools, shortcut management, Command Palette and relevant context actions. Retain existing browser enhancement plans and their assignments |
| v0.1.2 - Advanced QA Toolkit | Smart Inspector, Element Inspector, Smart Selector, Locator Generator, Selector Validator, Locator Collection, Performance Inspector and Accessibility Inspector |
| v0.2 - API Testing | API Client; HTTP methods; headers/authentication; request collections; environment variables; response viewer |
| v0.3 - Browser Automation | Separate Playwright runtime; headless browser; headed automation; Browser Lab; session management; screenshot/trace artifacts |
| v0.4 - Integration & MCP | MCP Server; MCP Client; external MCP connections; Integration Hub; tool discovery; permission management |
| v0.5.0+ - Extended QA Ecosystem | Cypress/Appium/Maestro; Jira/GitHub/Qase/TestRail; AI Assistant and advanced QA orchestration in approved increments; cloud-dependent variants deferred to v2.0.0 |
| v1.0.0 - Stable Release | Stable Windows release of approved capabilities, with compatibility, upgrade, reliability and documentation gates |
| v2.0.0 - Cloud & Collaboration | Opt-in cloud and collaboration planning, including deferred cloud-dependent variants, subject to privacy, security and architecture review |

Phase 1.5 adds everyday browser productivity to v0.1.0. Existing local Personal and Work profiles remain supported. Named workspaces, advanced profiles, credentials, cloud account/sync, extensions and advanced HAR stay deferred or unassigned. v0.5+ is delivered in increments.

## 2.2 Long-term logical architecture

The diagram describes the long-term product, not the v0.1 deployment. API,
automation and Integration Hub components follow their assigned releases.

Teskify consists of five logical layers:

1.  **Teskify Desktop Browser** --- the main user interface and visible
    browsing experience.
2.  **Teskify Core** --- Rust services for browser lifecycle, sessions,
    events, storage, permissions, and orchestration.
3.  **Browser & QA Runtimes** --- WebView2 for headed browsing;
    Playwright-managed browsers for headless and automation sessions.
4.  **Integration Hub** --- adapters for MCP, CLI, SDK, REST APIs, and
    native tools.
5.  **Evidence & Workflow Layer** --- network/console data, screenshots,
    traces, bug reports, and external issue/test management workflows.

``` mermaid
flowchart TB
    USER[Human User]
    AGENT[External AI Agents]
    EXTMCP[External MCP Servers]
    subgraph DESKTOP[Teskify Desktop]
        UI[Browser UI - React]
        CORE[Teskify Core - Rust]
        STORE[(SQLite + Local Evidence)]
        subgraph RUNTIMES[Browser Runtimes]
            WV[Headed Browser - WebView2]
            PW[Automation Runtime - Playwright]
            CH[Chromium Headless / Headed]
        end
        subgraph QA[Built-in QA Services]
            NET[Network Inspector]
            CON[Console Inspector]
            VIEW[Responsive Testing Workspace]
            CAP[Capture & Bug Reports]
            API[API Client]
        end
        subgraph HUB[Integration Hub]
            REG[Integration Registry]
            MCPCLIENT[MCP Client]
            MCPSERVER[MCP Server]
            ADAPTERS[CLI / SDK / REST Adapters]
        end
        EVIDENCE[Evidence & Results]
    end
    USER --> UI
    UI <--> CORE
    CORE <--> STORE
    CORE <--> WV
    CORE <--> PW
    PW --> CH
    WV --> NET
    WV --> CON
    WV --> VIEW
    PW --> EVIDENCE
    NET --> EVIDENCE
    CON --> EVIDENCE
    CAP --> EVIDENCE
    API --> CORE
    CORE <--> HUB
    AGENT <--> MCPSERVER
    MCPCLIENT <--> EXTMCP
    REG --> ADAPTERS
    ADAPTERS <--> CORE
    EVIDENCE <--> STORE
```

This is a logical diagram. Exact process boundaries and WebView2/CDP
access must be decided through technical spikes.

------------------------------------------------------------------------

# 3. Core Product Modules

## 3.1 Browser Core

The visible browser is the central product surface.

| Feature | Description | Release |
| --- | --- | --- |
| Tabs | Create, close, switch, reorder | v0.1 |
| Address bar | URL navigation and search | v0.1 |
| Navigation | Back, forward, reload, stop | v0.1 |
| Loading states | Progress, page errors, indicators | v0.1 |
| Bookmarks | Save, edit, delete, organize | v0.1 |
| History | Record and search visited pages | v0.1 |
| Downloads | Native transfers, progress, cancel, open file location | v0.1 / Phase 1.5 |
| Workspaces | Named tab groups | Deferred; not an MVP gate |
| Local profiles | Existing Personal and Work contexts | v0.1 baseline |
| Extensions | Browser extension ecosystem | Out of scope initially |

### Phase 1.5 browser experience and productivity

| Dimension | Feature specification |
| --- | --- |
| Settings | Dedicated searchable categorized Settings, General, Appearance, Light/Dark/System, custom accent, startup behavior, custom search engine, keyboard shortcut reference and routing, About |
| Tabs | Horizontal/vertical, restore at startup, reopen closed, pin, duplicate, group, lazy load, sleep, unload, never-sleep sites, bulk sleep |
| Performance | Real RAM/CPU for app and relevant WebView2 processes, resource monitor, opt-in memory saver, configurable timeout, native cleanup and leak prevention |
| Privacy | Isolated private windows, history clearing, selected-profile site data clearing, current-site data clearing, site permissions, Windows notification settings, conditional stop autoplay |
| Productivity | Zoom, fullscreen, find, print, save to PDF, Downloads with progress, cancellation and Explorer location |
| Data | Import/export bookmarks, history import where source format is supported, open app data folder, confirmed settings reset |

The execution plan specifies per-feature dependencies, risk, priority and acceptance. Phase 1.5 maintains the existing QA behaviors. The full v0.1 Inspector and evidence scope remains assigned to Phases 2 and 3. Ad/tracker blocking, reader mode, picture-in-picture, advanced profiles, named workspaces, password management, Google account/cloud sync, extensions, API Client, Playwright and MCP are outside Phase 1.5. The existing Inspector remains covered by regression checks during Phase 1.5. [Phase 1.5 execution plan](PHASE_1_5_EXECUTION_PLAN.md)

## 3.2 Built-in QA Toolkit

| Feature | Description | Release |
| --- | --- | --- |
| Network Inspector | Live per-tab method, sanitized URL, status, type, size, duration, failure type and waterfall. Search, filters, preserve and clear | Phase 2 |
| Request details | Available request and response headers with redaction, and explicit bounded request payload and response previews | Phase 2 |
| Console Inspector | Live per-tab log, info, warning, error and debug. Stack when available, search, level filters, preserve and clear | Phase 2 |
| Responsive Testing Workspace | Same-window workspace with multiple live WebView2 devices, shared navigation, a scrollable canvas and controls for each device. Custom and preset viewports, orientation, independent scaling, reload and PNG capture. DPR, touch and device User-Agent are capability gated. | Phase 2, 2F |
| Tester Mode | Active indicator, independent protection from sleep/unload, HTTP cache and service worker controls, tab-scoped blocking for selected origins, restoration on deactivation | Phase 2 |
| QA utilities | Disable cache, hard reload, Cookie Manager view/edit/delete, User-Agent and Local/Development/Staging/Production switching | Phase 2 |
| Screenshot capture | Inspector captures the active tab. The camera beside Inspector captures the virtual Windows desktop. The frozen preview supports area selection, local PNG save, and Windows clipboard copy. | Phase 2 baseline and desktop screenshot follow-up |
| Bug report composer | Description, steps, expected/actual and selected evidence | Phase 3 |
| Environment metadata | URL, timestamp, OS, app version and viewport for evidence | Phase 3 |
| HAR support | Import/export with completeness/redaction checks | Deferred |

Network and Console Inspectors remain mandatory MVP features. If a supported
event source cannot be proven, report a blocker and options. Do not silently
omit the features, substitute mock data or mark v0.1 accepted.

Network and Console reuse the collapsible and resizable contextual Inspector. Responsive Mode uses the same Teskify components and Light, Dark and System themes in a dedicated page. The workspace-specific native capabilities are gated by 2F.1. [Phase 2 feasibility](PHASE_2_FEASIBILITY_REPORT.md)

### Responsive Mode

Open a website in the browser and select **Responsive Mode**. The dedicated workspace opens in the same app window and uses the active tab URL under the workspace URL policy. **Back to Browser** restores the original tab and its state, including independently configured browser settings. Workspace exit releases all preview resources.

The workspace has a shared address bar, individual and shared reload controls, Add Device, presets, synchronization settings and preview zoom. Its horizontal canvas contains real interactive WebView2 instances, each with a header showing its name and CSS viewport dimensions, settings, reload, screenshot and remove actions. Mobile presets include iPhone and Android sizes. Tablet, desktop and custom devices support orientation and independent interaction. Preview zoom leaves CSS dimensions and breakpoints fixed. Previews share the browser User-Agent by default to reduce server-side mobile redirects. Device-specific and custom User-Agents remain available in device settings.

Follow URL, Sync reload and Sync scroll are on when the workspace opens. Auto follows ordinary same-origin links from any live preview and uses the last focused live device for proportional scrolling. The user can select a fixed source and control each sync option separately. The shared reload uses a fresh GET to the address in the workspace bar. Click and text mirroring default off and are available only in the verified local Teskify fixture in isolated sessions. Form and transaction controls are excluded from replay.

Preview devices use fresh isolated QA contexts by default. A shared ephemeral QA context is an explicit opt-in that recreates devices. Regular browser profiles retain their own cookies, storage and credentials. The user can sign in within the chosen QA context. The workspace initializes devices on visibility and includes per-device cleanup and memory/CPU monitoring. The default live-device limit is three. On the tested Windows configuration the 1, 2, 4 and 6 device benchmark supports a configurable limit of 2–6. [Milestone details](PHASE_2_EXECUTION_PLAN.md#2f--responsive-testing-workspace)

------------------------------------------------------------------------

### Advanced toolkit and screen recording

The [QA Toolkit Enhancement specification](docs/qa-toolkit-enhancement.md) defines Smart Inspector, Performance Inspector and Accessibility Inspector for v0.1.2, with a compatibility spike for each. Screen Recording is a planned quick-access tool with its release unassigned pending capture, privacy and performance feasibility. PNG capture and the proposed fullscreen selection overlay (QARA-087) are separate capabilities.

## 3.3 Browser Lab --- Headed and Headless (v0.3)

Browser Lab is a v0.3 feature, not an MVP deliverable. It manages automation
sessions independently from visible browsing tabs.

### Headed mode

A browser window is visible while automation runs.

Use cases: - Watch an automated test. - Debug a failing interaction. -
Perform exploratory automation. - Demonstrate a test flow. - Inspect a
session visually.

### Headless mode

A browser runs without a visible browser window.

Use cases: - Regression tests. - Smoke tests. - Parallel test
sessions. - Background checks. - CI-oriented execution. - AI-agent
workflows.

### Important runtime distinction

The planned runtime architecture uses: - **WebView2** for Teskify's visible
everyday browser. - **Playwright-managed browser processes** for
automation, including headless and headed Playwright sessions.

Do not assume a Playwright session can be attached to or control Teskify's
Tauri-hosted WebView2 instance. Do not claim that a headless session can
simply be switched into a WebView2 headed session.

### Browser Lab feature list

  -----------------------------------------------------------------------
  Feature                 Description             Release
  ----------------------- ----------------------- -----------------------
  Launch headless session Start                   v0.3
                          Playwright-managed      
                          browser without UI      

  Launch headed session   Start visible           v0.3
                          Playwright browser      

  Session manager         List, inspect, stop     v0.3
                          sessions                

  Multiple sessions       Run more than one       Later
                          automation session      

  Browser selection       Chromium initially;     Later
                          Firefox/WebKit later    

  Viewport configuration  Set width and height    v0.3

  Browser context         Isolated                v0.3
                          cookies/storage per     
                          session                 

  Screenshot              Capture page/session    v0.3
                          screenshot              

  Video recording         Record automation       Later
                          session                 

  Trace capture           Save Playwright trace   v0.3

  Console logs            Capture supported       v0.3
                          browser console output  

  Network artifacts       Capture supported       v0.3
                          request/failure data    

  Storage state           Save/load approved      Later,
                          session state           security-sensitive

  Proxy and throttling    Configure supported     Later
                          session network         
                          settings                

  Geolocation and locale  Configure supported     Later
                          browser context         
                          settings                
  -----------------------------------------------------------------------

### Hybrid debugging workflow (deferred enhancement after initial v0.3)

1.  A headless automation run fails.
2.  Teskify stores the test result, screenshot, trace, console output, and
    selected network evidence.
3.  The user selects **Debug Visually**.
4.  Teskify starts a new headed automation session.
5.  Teskify restores only approved context, such as URL, viewport, and
    explicitly selected storage state.
6.  The user replays or steps through the failing scenario.

This is a **replay/reconstruction workflow**, not a claim that the exact
headless process is converted into a WebView2 window.

## 3.4 API Client (v0.2)

The API Client is a built-in QA module, not a replacement for every API
platform.

v0.2 features, not MVP requirements: - GET, POST, PUT, PATCH, DELETE. - URL and query
parameters. - Headers. - JSON/raw body. - Basic authentication and
bearer token support. - Response status, headers, body, and duration. -
Save local requests and collections. - Environment variables. - Copy
request as cURL. - Import/export a simple collection format.

Deferred after v0.2: - Postman collection import. - OpenAPI import. - Environment
management enhancements. - Assertions and request chaining. - CLI
execution. - API test reporting.

Security: - Store secrets using Windows Credential Manager or another
OS-protected secret store where feasible. - Never include secrets in
logs or bug reports by default. - Warn before sending requests to
external hosts. - Do not automatically replay sensitive browser
requests.

## 3.5 Bug Capture & Evidence (v0.1 foundation)

A bug report can contain: - Title. - Description. - Steps to
reproduce. - Expected result. - Actual result. - Severity and
priority. - Current URL. - Timestamp. - Teskify version. - OS
information. - Viewport dimensions. - Screenshot attachments. -
User-selected console errors. - User-selected network failures. -
Optional automation run and trace references from v0.3; absent from the
v0.1 composer and acceptance criteria.

The workbench exports all saved reports in the active profile to Excel (.xlsx), JSON, Markdown (.md), or an offline HTML bundle (.zip), with environment details and textual evidence. HTML can also include saved screenshots when explicitly enabled. Extract the ZIP and open `index.html`; links to the PNGs remain relative to the extracted folder.

External issue creation belongs to v0.5+ and requires a connected, authorized
integration. v0.1 reporting is local, including file exports and attachments.

------------------------------------------------------------------------

# 4. Integration Hub (v0.4)

## 4.1 Purpose

The Integration Hub is implemented in v0.4, not MVP. It connects Teskify to the wider QA ecosystem. Teskify must
not rely on MCP being available for every external tool.

Supported integration approaches:

  -----------------------------------------------------------------------
  Method                              When to use
  ----------------------------------- -----------------------------------
  Native adapter                      A first-class Teskify integration is
                                      valuable and needs a polished UX

  MCP client                          An external MCP server exposes
                                      useful tools/resources/prompts

  MCP server                          Teskify needs to expose its own
                                      capabilities to external agents

  CLI adapter                         A tool is primarily operated
                                      through a command-line interface

  SDK adapter                         A stable language SDK is available

  REST/HTTP adapter                   A supported service API is
                                      available

  File import/export                  A portable format is the most
                                      reliable integration
  -----------------------------------------------------------------------

## 4.2 Target QA ecosystem

These are targets to evaluate, not a claim of official MCP availability.
Generic registry/MCP connectivity is v0.4; named QA/issue/test-management
adapters are v0.5+. Core Playwright runtime is v0.3. Unassigned tools remain
proposals rather than release commitments.

### Browser and UI automation

-   Playwright.
-   Cypress.
-   Selenium.
-   Appium.
-   Maestro.

### API and performance testing

-   Postman.
-   Bruno.
-   Newman.
-   k6.
-   Apache JMeter.

### Test management and issue tracking

-   Jira.
-   GitHub Issues.
-   Qase.
-   TestRail.
-   Linear.

### Quality, accessibility, and security

-   Lighthouse.
-   axe-core.
-   Pa11y.
-   OWASP ZAP.

### AI and agent clients

-   Codex.
-   Claude-compatible MCP clients.
-   Hermes and other MCP-compatible agents.
-   Custom MCP clients.

Integrate only where licensing, API availability, authentication, and
distribution terms permit.

## 4.3 Integration Hub UI

Create a dedicated **Integrations** page.

Each integration card should show: - Name and icon. - Category. -
Connection status. - Integration method (MCP, CLI, SDK, REST, native). -
Enabled/disabled state. - Last health check. - Configure action. - Test
connection action. - Disconnect/remove action.

Example conceptual registry:

  Integration           Method                      Status
  --------------------- --------------------------- --------------
  Playwright            Native/CLI or MCP adapter   Configurable
  Cypress               CLI                         Configurable
  Appium                CLI/SDK                     Configurable
  GitHub                REST API                    Configurable
  Jira                  REST API                    Configurable
  External MCP server   MCP                         Configurable
  k6                    CLI                         Configurable

Do not hardcode these as connected. Status must reflect actual
configuration and health checks.

## 4.4 Internal adapter contract

Create a stable internal integration abstraction. The following is
conceptual and may be refined after choosing async/runtime dependencies:

``` rust
#[async_trait::async_trait]
pub trait IntegrationAdapter: Send + Sync {
    fn id(&self) -> &'static str;
    fn name(&self) -> &'static str;
    fn kind(&self) -> IntegrationKind;

    async fn connect(&self) -> Result<()>;
    async fn health_check(&self) -> Result<HealthStatus>;
    async fn disconnect(&self) -> Result<()>;
}
```

The registry should manage: - Adapter metadata. - Configuration
references. - Lifecycle. - Health state. - Permissions. - Tool
discovery. - Error reporting. - Enable/disable state.

Do not store raw secrets in ordinary SQLite settings. Store references
to OS-protected credentials.

------------------------------------------------------------------------

# 5. MCP Architecture --- Bidirectional (v0.4)

MCP is a first-class v0.4 capability, not an MVP requirement or the only
integration method. Tool examples below are future schemas. Expose only
implemented and approved capabilities when v0.4 is delivered.

## 5.1 Teskify MCP Server

The Teskify MCP Server exposes approved Teskify capabilities to external AI
agents.

Potential tool categories:

### Browser tools

-   `teskify_browser_list_tabs`
-   `teskify_browser_get_active_tab`
-   `teskify_browser_navigate`
-   `teskify_browser_get_url`
-   `teskify_browser_screenshot`
-   `teskify_browser_get_page_title`

### Inspector tools

-   `teskify_network_list_requests`
-   `teskify_network_get_request`
-   `teskify_console_list_entries`
-   `teskify_responsive_set_viewport`

### Automation tools

-   `teskify_automation_create_session`
-   `teskify_automation_run`
-   `teskify_automation_get_status`
-   `teskify_automation_get_results`
-   `teskify_automation_get_artifacts`
-   `teskify_automation_stop`

### API tools

-   `teskify_api_send_request`
-   `teskify_api_get_collection`
-   `teskify_api_list_environments`

### Evidence tools

-   `teskify_bug_create_draft`
-   `teskify_bug_get_report`
-   `teskify_evidence_list`

Tool names and schemas are proposals. Design narrow, predictable
schemas. Do not expose a generic unrestricted shell or arbitrary
filesystem tool as part of the default MCP surface.

## 5.2 Teskify MCP Client

The Teskify MCP Client connects to external MCP servers and makes their
approved tools available through the Integration Hub.

Capabilities: - Add/remove external MCP server configuration. - Support
appropriate transports implemented by the selected SDK. - Discover tools
and metadata. - Display server identity and connection status. - Allow
users to enable only selected tools. - Apply per-server and per-tool
permissions. - Handle timeouts, cancellation, reconnection, and server
errors. - Log tool invocation metadata without leaking secrets. -
Clearly show which external server will receive a request.

Do not automatically trust a server simply because it speaks MCP.

## 5.3 Transport strategy

Initial candidate: - **stdio** for local MCP servers launched by the
user or Teskify. - **Streamable HTTP** for remote MCP servers when required
and supported by the chosen SDK.

Verify current protocol and SDK support before implementation. Do not
build around deprecated transport assumptions.

## 5.4 MCP security

-   Explicit user consent before adding a server.
-   Per-server trust and permission settings.
-   Per-tool allow/deny controls.
-   Separate read-only tools from actions that modify data or execute
    code.
-   Confirmation for destructive or externally visible actions.
-   Timeouts and cancellation.
-   Validate tool arguments.
-   Restrict local file access to explicit user-selected locations.
-   Never expose browser cookies, passwords, or authorization headers by
    default.
-   Redact sensitive content from tool results where practical.
-   Show audit history of agent actions.
-   Avoid allowing website content to inject instructions into
    privileged agent workflows.

## 5.5 Example AI-assisted workflow (v0.5+ ecosystem scenario)

User asks an external agent:

> Open the staging site, run the smoke test, inspect failures, and
> prepare a GitHub issue if a reproducible bug is found.

Possible flow: 1. Agent calls Teskify MCP to inspect the active browser or
create an automation session. 2. Teskify starts a Playwright-managed
session. 3. Test results and artifacts are stored in Teskify. 4. Agent
inspects the results and selected evidence. 5. Agent drafts a bug
report. 6. Teskify shows the draft to the user. 7. User confirms issue
creation. 8. The GitHub adapter creates the issue using the authorized
account.

The agent must not create external issues or perform destructive actions
without the configured approval policy.

------------------------------------------------------------------------

# 6. UX and Visual Design Specification

## 6.1 Design direction

Teskify should feel like a polished modern browser with professional
developer tooling.

Visual principles: - Dark-first theme. - Neutral charcoal surfaces. -
Restrained accent color. - Compact but readable controls. - Clear tab
hierarchy. - Consistent spacing and typography. - Data-dense inspector
panels with good readability. - Keyboard-first interactions where
useful. - No unnecessary gradients, oversized cards, or decorative
dashboard clutter.

The v0.1 UI exposes browser, bookmarks/history, QA inspection, the dedicated
Responsive Testing Workspace, capture/local reports and supporting settings.
API Client appears in v0.2, Browser Lab in v0.3, and Integrations in v0.4.
Named browsing workspaces remain deferred. Do not ship
nonfunctional future navigation or mock connected states. The layout and
sidebar below describe the long-term concept, not the full MVP UI.

The UI should prioritize the website viewport. QA panels should be
dockable, resizable, and collapsible.

## 6.2 Main browser layout

``` text
┌────────────────────────────────────────────────────────────────────┐
│ Teskify   Tab 1   Tab 2   Tab 3   +                    Window controls │
├────────────────────────────────────────────────────────────────────┤
│ Back  Forward  Reload  [ URL / Search                         ]    │
├──────┬─────────────────────────────────────────────────────────────┤
│      │                                                             │
│ Side │                                                             │
│ bar  │                      Website viewport                       │
│      │                                                             │
│      │                                                             │
│      │                                                             │
│      ├─────────────────────────────────────────────────────────────┤
│      │ Network | Console | Tools | Capture | Browser Lab           │
│      │                                                             │
│      │              Contextual QA inspector panel                  │
├──────┴─────────────────────────────────────────────────────────────┤
│ Status | Active workspace | Viewport | Browser/runtime indicators │
└────────────────────────────────────────────────────────────────────┘
```

## 6.3 Navigation and sidebar

Top bar: - Tabs and new-tab action. - Address/search bar. -
Back/forward/reload. - Bookmark action. - QA panel toggle. - Responsive
Mode button. - Main menu.

Sidebar: - Browser. - Bookmarks. - History. - Workspaces. - QA
Toolkit. - Browser Lab. - API Client. - Integrations. - Settings.

Keep the sidebar collapsible.

## 6.4 Browser Lab UI

Browser Lab should show: - Session list. - Session ID. -
Runtime/browser. - Headed/headless mode. - Status: starting, running,
passed, failed, stopped. - Current URL. - Start time and duration. -
Viewport. - Console/network artifact indicators. - Screenshot and trace
availability. - Stop/retry/debug actions.

Do not present a headless session as if it were the active WebView2 tab.
Make the runtime distinction clear.

## 6.5 Integrations UI

Use a clean searchable integration catalog with category filters: -
Automation. - API. - Issue tracking. - Test management. - Performance. -
Accessibility/security. - MCP servers.

Show actual connection status, not decorative mock statuses.

## 6.6 Accessibility

-   Keyboard navigation.
-   Visible focus states.
-   Appropriate contrast.
-   Accessible labels for icon buttons.
-   Do not rely on color alone for pass/fail or connection status.

## 6.7 First-Run Experience & Onboarding

Ship the dedicated, four-step onboarding flow in Phase 4 before the public v0.1.0 release.

| Step | Experience |
| --- | --- |
| 1. Welcome to Teskify | Use the existing Teskify logo and branding. Introduce Teskify as a hybrid browser built for software testing and explain how browsing and built-in QA tools fit together. |
| 2. Personalize Appearance | Offer Light, Dark, and System modes. Preview the selected mode live and immediately apply and persist it through the existing appearance settings. |
| 3. Discover Teskify | Introduce the Responsive Testing Workspace, Network Inspector, Console Inspector, Tester Mode, and Bug Reporting. Verify each item against the release build and show only features available in that build. |
| 4. Ready to Browse | Confirm the user is ready. **Start Browsing** records completion and opens the existing browser homepage. |

Show onboarding automatically on first launch after a fresh installation. Use local app settings for completion, independent of the installed version. A normal update preserves the existing state and does not trigger onboarding for an established installation.

Show **Back** where a prior step exists and **Next** before the final step. **Skip** is available throughout and records completion before opening the existing browser homepage. An interrupted session preserves any theme already applied. An incomplete first run can show the flow again on the next launch. **Replay onboarding** in Settings opens the same flow without resetting completion or preferences. All steps work offline and require no account.

Reuse Teskify's design tokens, components, and existing branding. Keep the flow minimal and welcoming within the existing window. Use subtle transitions and honor reduced-motion preferences. Preserve the existing browser UI. Keep content and actions accessible by keyboard and usable at supported window sizes and Windows display scaling settings.

------------------------------------------------------------------------

# 7. Technical Architecture

The [QA Toolkit Enhancement specification](docs/qa-toolkit-enhancement.md) defines the planned shell action registry, tab and navigation scoping, bounded measurement lifecycles and local locator storage. Framework snippet export in v0.1.2 uses local formatting and validation. The separate automation runtime first ships in v0.3.0.

## 7.1 Selected technology baseline and implementation timing

  -----------------------------------------------------------------------
  Layer                   Choice                  Notes
  ----------------------- ----------------------- -----------------------
  Desktop framework       Tauri 2                 Windows-first

  Core language           Rust                    Lifecycle,
                                                  integrations, storage

  Visible browser         Microsoft WebView2      Chromium-based

  WebView host            Tauri/Wry initially     Validate native
                                                  capabilities

  UI                      React + TypeScript      Desktop interface

  Styling                 Tailwind CSS            Consistent design
                                                  system

  State                   Zustand or lightweight  Avoid unnecessary
                          state                   global state

  Database                SQLite                  Local persistence

  DB access               SQLx or rusqlite        Choose one after spike

  Automation              Playwright              Separate managed
                                                  browser runtime

  MCP                     Rust MCP SDK            Verify current SDK and
                                                  transports

  API client              Rust HTTP client        Reuse safe HTTP
                                                  infrastructure

  Packaging               Tauri bundler           Windows installer
  -----------------------------------------------------------------------

The table retains the long-term stack; implementation timing is:

- v0.1: Tauri 2, Rust, WebView2/Tauri/Wry, React + TypeScript, Tailwind,
  lightweight state, SQLite, one selected DB library, Tauri bundler.
- v0.2: Rust HTTP client and OS-protected API credential storage.
- v0.3: managed Node.js/Playwright runtime.
- v0.4: maintained Rust MCP SDK/transports and integration registry.

Keep focused browser, inspector, evidence and storage boundaries. Extend
these as needed; do not install future dependencies, create empty service
layers or ship idle sidecars solely for architectural readiness. No stack
replacement is implied by this revision.

Do not add a backend server for the initial local-first desktop MVP
unless a concrete feature requires one.

### Phase 1.5 implementation boundaries

Reuse trusted React chrome, Rust WebView2 lifecycle and the existing rusqlite store. Rust associates each window, tab, profile and operation with its trusted context. Private windows require verified InPrivate behavior and ephemeral data with no normal library writes. Validate destructive operations by profile/origin and confirm in the UI. Native API capability is checked at runtime. The sampler counts app and owned WebView2 processes once each. Sleep and unload are separate native lifecycle transitions; user-visible reload semantics and QA protection are specified in the [execution plan](PHASE_1_5_EXECUTION_PLAN.md).

## 7.2 Process model

Suggested process boundaries across releases, not all initial processes:

-   Teskify Desktop process: Tauri + Rust core + React UI.
-   Playwright runner process (v0.3): Node.js runtime and Playwright.
-   Optional local MCP process (v0.4): separate process if needed for stdio
    interoperability.
-   External tools (v0.4 generic MCP; v0.5+ named adapters): launched or
    connected through configured adapters.

The v0.1 app starts no Playwright, MCP or external integration processes.
Optional experiments run separately from the shipping MVP.

The exact process model may change after feasibility testing. Avoid
launching a separate process for every tiny feature.

## 7.3 Browser runtime separation

### Headed WebView2

Responsibilities include everyday browsing, native tabs, navigation, bookmarks/history, the responsive workspace, and supported debugging instrumentation.

The workspace uses Tauri child WebViews in the existing window. Rust owns a workspace-specific controller registry and the React shell supplies card geometry. Windows clips each native preview to its card and the canvas while preserving the full emulated viewport. The browser registry manages the original tab separately. Workspace commands validate session, device and geometry. Synchronization also validates the document context. Controller creation, clipping, input, scaling, profile isolation and cleanup have fixture evidence on Windows. [Phase 2 feasibility](PHASE_2_FEASIBILITY_REPORT.md#review-2f--workspace-multi-device)

### Playwright automation runtime (v0.3)

Responsibilities: - Headless Chromium. - Headed Playwright browser. -
Test execution. - Browser contexts. - Screenshots. - Trace/video
artifacts where supported. - Console/network test artifacts. -
Automation session lifecycle.

Teskify Core provides a unified session and evidence model, but must
preserve which runtime produced each artifact.

## 7.4 Critical WebView2/CDP feasibility constraint

Tauri uses Wry to host platform webviews. Do not assume all native
WebView2 APIs or CDP functionality are directly available through stable
Tauri APIs.

Phase 0 must prove: 1. A website can be hosted in the selected Tauri/Wry
WebView2. 2. Navigation events are accessible. 3. The exact hosted
WebView2 instance can expose the required supported debugging interface.
4. Network events can be captured and mapped to the correct tab. 5.
Console/runtime events can be captured and mapped to the correct tab. 6.
Multiple WebView instances can be created, resized, and destroyed
reliably. 7. The UI can host/position those instances without breaking
layout. 8. Viewport dimensions and screenshot capture use a verified path.
9. External website content cannot invoke privileged Teskify IPC.

If the selected integration cannot expose the required APIs: - Evaluate
a custom Rust Windows WebView2 host or a narrowly scoped native
plugin. - Document maintenance and packaging trade-offs. - Keep the
browser abstraction independent of the specific host implementation. -
Do not rely on undocumented behavior without labeling it experimental. -
Do not expose an insecure remote debugging port in production.

## 7.5 Suggested Rust project structure

``` text
src-tauri/
├── src/
│   ├── main.rs
│   ├── lib.rs
│   ├── commands/
│   │   ├── browser.rs
│   │   ├── tabs.rs
│   │   ├── bookmarks.rs
│   │   ├── history.rs
│   │   ├── network.rs
│   │   ├── console.rs
│   │   ├── responsive.rs
│   │   ├── automation.rs
│   │   ├── api.rs
│   │   ├── integrations.rs
│   │   └── reports.rs
│   ├── browser/
│   │   ├── mod.rs
│   │   ├── manager.rs
│   │   ├── tab.rs
│   │   ├── navigation.rs
│   │   └── lifecycle.rs
│   ├── automation/
│   │   ├── mod.rs
│   │   ├── manager.rs
│   │   ├── process.rs
│   │   ├── session.rs
│   │   └── artifacts.rs
│   ├── cdp/
│   │   ├── mod.rs
│   │   ├── client.rs
│   │   ├── events.rs
│   │   └── types.rs
│   ├── integrations/
│   │   ├── mod.rs
│   │   ├── registry.rs
│   │   ├── adapter.rs
│   │   ├── mcp_client.rs
│   │   ├── mcp_server.rs
│   │   ├── cli.rs
│   │   └── rest.rs
│   ├── network/
│   ├── console/
│   ├── responsive/
│   ├── api_client/
│   ├── evidence/
│   ├── reports/
│   ├── storage/
│   │   ├── migrations/
│   │   └── repositories/
│   ├── security/
│   └── errors.rs
├── capabilities/
└── tauri.conf.json
```

Only create modules as they become necessary. This is a target
structure, not a mandate to create empty files.

## 7.6 Suggested frontend structure

``` text
src/
├── app/
├── components/
│   ├── browser/
│   ├── tabs/
│   ├── navigation/
│   ├── sidebar/
│   ├── panels/
│   ├── tables/
│   └── shared/
├── features/
│   ├── bookmarks/
│   ├── history/
│   ├── workspaces/
│   ├── network/
│   ├── console/
│   ├── responsive/
│   ├── browser-lab/
│   ├── api-client/
│   ├── integrations/
│   └── bug-capture/
├── hooks/
├── stores/
├── services/
├── types/
└── styles/
```

## 7.7 Frontend/backend communication

Use: - Tauri commands for request/response operations. - Tauri events or
channels for asynchronous event streams. - Typed TypeScript interfaces
for all boundaries. - Bounded buffers, batching, and throttling for
high-volume network events. - Explicit cancellation and error handling.

Example:

``` text
React Browser UI
    |
    | invoke("browser_navigate", { tabId, url })
    v
Rust Browser Manager
    |
    v
WebView2
    |
    | supported debugging events
    v
Rust Inspector Service
    |
    | emit("network-event", payload)
    v
React Network Inspector
```

Automation:

``` text
React Browser Lab
    |
    | invoke("automation_start", config)
    v
Rust Automation Manager
    |
    | spawn / manage process
    v
Node.js + Playwright Runner
    |
    v
Playwright Browser (headed or headless)
    |
    | results / artifacts / status
    v
Rust Automation Manager
    |
    v
Teskify Evidence Store + UI
```

------------------------------------------------------------------------

# 8. Data Model and Local Storage

Use SQLite with versioned migrations. Store large artifacts in the app
data directory and keep relative paths in the database.

## 8.1 Tables and migration timing

The model below preserves future technical detail; it does not require all
tables or columns to exist in MVP. Add migrations when their features arrive.

| Release | Schema scope |
| --- | --- |
| v0.1 | bookmarks, history, bug_reports, attachments, settings; attachments initially reference local reports |
| v0.2 | API requests/collections/environments and credential references; exact schema still requires design |
| v0.3 | automation_sessions, test_runs; add test-run artifact associations |
| v0.4 | integrations, permission configuration, audit metadata; exact schema still requires design |
| Deferred | workspaces, workspace_tabs when named workspaces are scheduled |

Future associations shown below describe evolution, not mandatory MVP columns.

### workspaces

-   id TEXT primary key.
-   name TEXT not null.
-   created_at TEXT.
-   updated_at TEXT.

### workspace_tabs

-   id TEXT primary key.
-   workspace_id TEXT foreign key.
-   url TEXT.
-   title TEXT.
-   position INTEGER.
-   created_at TEXT.

### bookmarks

-   id TEXT primary key.
-   title TEXT not null.
-   url TEXT not null.
-   folder TEXT nullable.
-   created_at TEXT.
-   updated_at TEXT.

### history

-   id TEXT primary key.
-   url TEXT not null.
-   title TEXT nullable.
-   visited_at TEXT not null.

### automation_sessions

-   id TEXT primary key.
-   runtime TEXT not null.
-   mode TEXT not null (headed/headless).
-   status TEXT not null.
-   start_url TEXT.
-   viewport_width INTEGER.
-   viewport_height INTEGER.
-   started_at TEXT.
-   finished_at TEXT nullable.
-   exit_code INTEGER nullable.
-   created_at TEXT.

### test_runs

-   id TEXT primary key.
-   session_id TEXT nullable.
-   integration_id TEXT nullable.
-   name TEXT.
-   status TEXT.
-   summary_json TEXT.
-   created_at TEXT.

### bug_reports

-   id TEXT primary key.
-   title TEXT not null.
-   description TEXT.
-   steps_to_reproduce TEXT.
-   expected_result TEXT.
-   actual_result TEXT.
-   severity TEXT.
-   url TEXT not null.
-   viewport_width INTEGER.
-   viewport_height INTEGER.
-   os_name TEXT.
-   app_version TEXT.
-   created_at TEXT not null.

### attachments

-   id TEXT primary key.
-   bug_report_id TEXT nullable.
-   test_run_id TEXT nullable.
-   file_name TEXT.
-   relative_path TEXT.
-   mime_type TEXT.
-   file_size INTEGER.
-   created_at TEXT.

### integrations

-   id TEXT primary key.
-   name TEXT not null.
-   kind TEXT not null.
-   enabled INTEGER not null.
-   config_json TEXT.
-   created_at TEXT.
-   updated_at TEXT.

### settings

-   key TEXT primary key.
-   value_json TEXT not null.
-   updated_at TEXT.

Do not store secrets in `config_json`. Store references to Windows
Credential Manager or another OS-protected credential store.

## 8.2 Evidence retention

-   Do not persist all browser network/console events indefinitely.
-   Use bounded in-memory buffers.
-   Persist only user-selected evidence or artifacts associated with a
    saved test run/report.
-   Provide delete and retention controls.
-   Avoid saving sensitive payloads by default.

------------------------------------------------------------------------

# 9. Security and Privacy

Teskify can browse arbitrary websites, execute automation, invoke external
tools, and send API requests. Security boundaries are mandatory.

Controls apply when each capability is introduced. Website/IPC isolation,
URL validation, safe file handling and evidence privacy are mandatory v0.1.
API credentials/execution arrive in v0.2, automation in v0.3, integration/MCP
permission management in v0.4. Deferring that product module never defers
MVP security boundaries.

## 9.1 Trust zones

1.  Trusted Teskify application UI.
2.  Untrusted external website content.
3.  Privileged Rust/native core.
4.  External MCP servers and integration processes.
5.  Automation runtime and test code.

Never treat content from an untrusted website or external MCP server as
trusted instructions.

## 9.2 Required controls

-   Keep Tauri IPC unavailable to arbitrary external websites.
-   Use strict Tauri capabilities and allowlists.
-   Validate URLs and allowed protocols.
-   Avoid broad filesystem access.
-   Restrict process execution to configured integrations and explicit
    user actions.
-   Validate CLI executable paths and arguments.
-   Do not concatenate untrusted input into shell command strings.
-   Prefer structured process arguments.
-   Use timeouts and cancellation for external processes.
-   Redact Authorization, Cookie, Set-Cookie, tokens, and other secrets.
-   Do not automatically store request/response bodies.
-   Limit file size and payload previews.
-   Ask before externally visible or destructive actions.
-   Keep audit records of agent and integration actions.
-   Store secrets in OS-protected storage.
-   Do not expose insecure remote debugging endpoints in production.

## 9.3 Permission categories

  Permission             Example
  ---------------------- --------------------------------------
  Browser read           Read active URL and tab metadata
  Browser control        Navigate, reload, create tabs
  Inspector read         Read network and console data
  Viewport control       Change viewport dimensions
  Screenshot             Capture browser content
  API execution          Send HTTP requests
  Automation execution   Run configured test jobs
  File access            Read/write approved evidence folders
  Integration access     Invoke a connected external tool
  Issue creation         Create Jira/GitHub issues

Read-only tools should be distinguishable from tools that execute code,
send requests, write files, or create external records.

------------------------------------------------------------------------

# 10. Performance and Reliability

Do not promise Teskify is lighter than Chrome or Edge without measurement.

## 10.1 Performance principles

-   Lazy-create browser sessions where practical.
-   Release WebView and automation resources when closed.
-   Bound event buffers.
-   Throttle high-frequency UI updates.
-   Avoid unbounded logs and payloads.
-   Keep long-running work off the UI thread.
-   Cancel child processes when sessions stop or Teskify exits.
-   Avoid launching unnecessary background processes.
-   Profile both visible and headless workloads.

## 10.2 Benchmark scenarios by release

v0.1 covers scenarios 1-6, screenshots in 9 and visible-tab cleanup in 10.
Automation sessions and traces are v0.3 validation, not MVP gates. Reliability
requirements below apply to each runtime when that runtime is introduced.

Record: 1. Cold startup. 2. Idle with a new tab. 3. One simple page. 4.
Five visible tabs. 5. Network inspector enabled. 6. Heavy page with many
requests. 7. One headless automation session. 8. Multiple headless
sessions. 9. Screenshot and trace capture. 10. Closing sessions and
returning to idle.

Record: - Startup time. - CPU. - Memory per process. - Process count. -
Stability. - Artifact size. - Test execution duration.

Compare against a named browser/tool on the same machine and test
workload.

## 10.3 Reliability requirements

-   Navigation failures must not crash Teskify.
-   Closed tabs must not continue receiving stale events.
-   Automation process crashes must be reported and cleaned up.
-   App shutdown must attempt to stop managed child processes.
-   Duplicate event subscriptions must be prevented.
-   Missing WebView2 Runtime must produce a useful error.
-   Corrupted local data must be handled gracefully where possible.
-   Integration failures must not crash the browser.

------------------------------------------------------------------------

# 11. Testing Strategy

Tests follow release scope. Future coverage is retained as a plan, not MVP
acceptance. Desktop-specific claims require verification on Windows.

## 11.1 Rust unit tests

- v0.1: URL validation, capability boundaries, secret redaction, tab lifecycle,
  report serialization, repositories, bounded event buffers.
- v0.2: HTTP request construction, authentication/credential references,
  collections and environment substitution.
- v0.3: session state, structured process arguments and cleanup.
- v0.4: adapter registry, per-tool permissions, MCP argument validation.

## 11.2 Integration tests

- v0.1: migrations, bookmark/history persistence, CDP parsing/tab attribution,
  screenshot/attachment storage, safe report export.
- v0.2: API execution against controlled fixtures, response parsing,
  collections/environments persistence, secret protection.
- v0.3: process lifecycle/cancellation, Playwright results, screenshot/trace
  artifacts and association with the correct session/run.
- v0.4: MCP schemas/discovery, permissions, health checks, timeout/cancellation,
  audit metadata redaction.

## 11.3 Manual desktop tests

- v0.1: launch/close, tabs/navigation, bookmarks/history, network/console,
  multi-device responsive workspace, screenshots, local report save/reopen/export,
  denied website IPC, restart/persistence, listener/resource cleanup.
- v0.2: HTTP methods, headers/authentication, collections, environment
  variables, response viewer and credential redaction.
- v0.3: headless/headed sessions, Browser Lab status/results, stop/cancel,
  artifact access and child-process cleanup.
- v0.4: Teskify MCP invocation, external MCP connection, discovery, permission
  denial, connection failure and audit history.
- Phase 1.5: settings and browser tools, private window and site data scope, download lifecycle and Windows display scaling. [Test plan](PHASE_1_5_TEST_PLAN.md)

## 11.4 MVP acceptance criteria - v0.1.0 only

| ID | Area | Required acceptance criterion |
| --- | --- | --- |
| AC-01 | Startup/runtime | Windows Tauri 2 + Rust app launches with WebView2; missing-runtime failure is understandable |
| AC-02 | Tabs | Create, switch, reorder and close independent visible tabs; HTTP/HTTPS pages load |
| AC-03 | Navigation | URL/search input, back, forward, reload, stop, loading and error states work |
| AC-04 | Bookmarks/history | Bookmark CRUD and history recording/search persist across restart |
| AC-05 | Network | Per-tab monitoring and waterfall, failed identification, search/filter, preserve, independent clear, bounded redacted headers/payload/previews and accurate unavailable states |
| AC-06 | Console | Per-tab live five-level messages, available stacks, search/filter, preserve and independent clear |
| AC-07 | Responsive Testing Workspace | In the same window, Responsive Mode opens the active page in at least two independently interactive WebView2 devices. Scrolling and scaling preserve CSS dimensions and pointer mapping. Per-device settings, reload and PNG work. Configurable navigation/scroll sync and gated click/text sync pass safety tests. Exit restores the original tab and releases preview resources. The supported device limit is backed by 1/2/4/6 benchmarks. DPR, touch and UA are capability gated. |
| AC-08 | Capture | The active tab is captured in a frozen preview. Saving the viewport or a selected region produces a correctly sized local PNG. Cancel discards the preview and restores the active tab. |
| AC-09 | Local reporting | Compose, save, review, reopen and delete reports with profile-scoped metadata and evidence. Bulk Excel, JSON and Markdown export all saved reports in the active profile. Offline HTML opens with supported attachments after relocation. |
| AC-10 | Security/privacy | Websites cannot invoke privileged IPC; URLs/protocols/file paths are validated; secrets are redacted; bodies are not captured automatically |
| AC-11 | Stability/performance | Normal flows/restart do not crash; closed tabs release listeners/resources; bounded events keep UI responsive; performance baseline recorded |
| AC-12 | Delivery | Windows installer verified; setup/build/run instructions, known limitations and regression results documented |
| AC-13 | Settings and tabs | Searchable Settings, preferences, restart behavior and tab lifecycle pass Phase 1.5 SET/TAB cases |
| AC-14 | Resource management | Actual process metrics and safe sleep/unload pass PERF and FND-05 cases, with QA protection |
| AC-15 | Privacy | Real window isolation, scoped clearing and site/Windows permissions pass applicable PRIV cases |
| AC-16 | Productivity and local data | Browsing tools, downloads and data operations pass PROD, DL and DATA cases for supported paths |
| AC-17 | Tester Mode and QA utilities | Tester Mode visibly protects the correct tab and restores prior app-owned settings. Cache/privacy scope, hard reload, Cookie Manager, UA and environment switching pass Phase 2 test cases |
| AC-18 | First-run onboarding | A fresh Windows install shows the four-step flow offline without an account. Back, Next, Skip, and Start Browsing work. Light, Dark, and System preview live and persist, including after interruption. Completion or skip survives restart and normal updates. Settings replay opens the flow with existing preferences and preserves completion. Discovery matches the release build. The flow works at supported window sizes and Windows display scaling settings and honors reduced motion. |
| AC-19 | QA tool discoverability | Released primary tools have direct, single-action entry points on the normal browser surface, with accessible names, tooltips and visible active state. Verify the default layout at supported window sizes and display scaling, in applicable tab and private-window states. See [QA Toolkit Enhancement](docs/qa-toolkit-enhancement.md#quick-access-and-discoverability). |

The [Phase 1.5 execution plan](PHASE_1_5_EXECUTION_PLAN.md) defines each case. Autoplay and history formats are conditional on validated support. Any other proposed reduction needs an explicit product decision.

The Phase 2 test plan maps AC-05 through AC-08 and AC-17 to Windows evidence. Unresolved capability or scope changes require a recorded decision. [Phase 2 test plan](PHASE_2_TEST_PLAN.md)

No API Client, Playwright runner, headless/headed automation, Browser Lab,
MCP Server/Client, Integration Hub, external MCP connection or integration
permission-management feature is a required v0.1 acceptance criterion.
An unproven Network/Console source requires an explicit architecture or
scope decision; it is not an automatic waiver of MVP requirements.

## 11.5 Acceptance targets for later releases

| Release | Acceptance targets |
| --- | --- |
| v0.1.1 | Pin, unpin and reorder existing tools; persist preferences; validate shortcut conflicts and keyboard navigation; command palette and contextual actions respect installed capabilities and selected tab |
| v0.1.2 | Verify inspection, locator ranking, validation, local collection and framework exports; validate lab performance metrics and controls; scan and export accessibility findings with explicit manual verification. See the [feature acceptance matrix](docs/qa-toolkit-enhancement.md#feasibility-and-acceptance) |
| v0.2 | Send GET/POST/PUT/PATCH/DELETE; apply headers/authentication and environment variables; save/reopen collections; display response status/headers/body/duration; protect secrets |
| v0.3 | Rust starts/monitors/stops separate Playwright headless/headed sessions; Browser Lab displays lifecycle/results; session-linked screenshot/trace artifacts are accessible; cancellation/shutdown cleans up managed processes |
| v0.4 | Approved Teskify MCP tools can be discovered/invoked; Teskify connects to configured external MCP servers; Integration Hub reflects actual state; per-server/per-tool permissions/denial work; timeout/cancellation and audit privacy verified |
| v0.5.0+ | Define acceptance per approved adapter, AI Assistant and orchestration increment without a required Teskify cloud backend |
| v1.0.0 | Pass the stable Windows release matrix, upgrade and recovery, accessibility and documented supported capabilities |
| v2.0.0 | Approve a separate opt-in data, permissions, sync and collaboration policy and validate offline behavior and privacy before release |

Refine later-release criteria before that release starts. They do not become
MVP requirements by appearing in this document.

------------------------------------------------------------------------

# 12. Development Roadmap

Sections 2.1 and 15 govern release scope. The earlier whole-product estimate
of 10-14 weeks is not a v0.1 commitment. Estimate each release after its
feasibility and dependencies are understood.

## v0.1 / Phase 0 - Mandatory browser technical feasibility

Tasks: scaffold the approved Tauri 2 + React + TypeScript app; confirm Windows
build environment and WebView2 Runtime behavior; host external HTTPS content;
verify navigation events; create/position/resize/destroy multiple WebViews;
prove supported Network and console/runtime events from the exact hosted
instance with per-tab attribution; spike viewport dimensions and screenshot
capture; verify external websites have no privileged Teskify IPC access.

Exit criteria: working Windows proof of concept, recorded evidence,
documented WebView2/CDP and multi-tab decisions, verified viewport/capture
path and website/IPC isolation, no unresolved MVP architecture blocker.
If blocked, present supported options/trade-offs before dependent work.

Optional research: a separate tiny Playwright runner or MCP/API assessment
may inform later decisions. It is not a mandatory Phase 0 deliverable or
MVP gate and requires no production services, future UI or shipping sidecars.

## v0.1 / Phase 1 - Browser foundation

Tasks: shell, tabs/lifecycle/ordering, URL/search input, back/forward/reload/
stop, loading/error states, bookmarks/history and supporting local settings.

Exit criteria: AC-01 through AC-04 pass; intended data survives restart.
API Client, Browser Lab and Integration Hub UI are not required.

## v0.1 / Phase 1.5 - Browser Experience & Productivity

Start with an approved Windows feasibility pass. Deliver Settings and tab enhancements, resource policies, privacy, browsing tools, downloads, and local data management in the order specified by the [execution plan](PHASE_1_5_EXECUTION_PLAN.md).

Exit criteria: AC-13 through AC-16 and Phase 0/1 regressions pass on Windows. Findings for conditional features and any unresolved decision are recorded before evaluation.

## v0.1 / Phase 2 - Built-in QA Toolkit

Milestones 2A–2J cover Windows feasibility, the contextual Inspector, bounded event batching, Network and Console, the Responsive Testing Workspace, Tester Mode, QA utilities, capture and regression. Revised 2F runs in order from multi-WebView feasibility (2F.1), dedicated workspace architecture (2F.2), multi-device preview (2F.3), device management and emulation (2F.4), interaction synchronization (2F.5), to performance and regression testing (2F.6). The product implementation gate follows the Windows spike. [Phase 2 execution plan](PHASE_2_EXECUTION_PLAN.md)

Exit criteria: AC-05 through AC-08 and AC-17 pass, with AC-10/11 checks for redaction, IPC isolation, lifecycle and event load. Phase 0, 1 and 1.5 regressions pass. [Phase 2 test plan](PHASE_2_TEST_PLAN.md)

## v0.1 / Phase 3 - Local evidence and bug reporting

Tasks: composer, environment metadata, selected console/network evidence,
attachments, local persistence, preview/reopen, Excel/JSON/Markdown/HTML export and redaction.

The [Phase 3 execution plan](PHASE_3_EXECUTION_PLAN.md) maps QARA-030–036 to milestones 3A–3D and the Windows validation checklist.

Exit criteria: AC-09 passes with AC-10 privacy checks on reports/attachments/
exports. No API request builder or external issue creation is required.

## v0.1 / Phase 4 - Release & Hardening

Tasks: regression/security review, lifecycle/load testing, accessibility and
keyboard review, performance baseline, installer, docs and known limitations.

**Milestone — First-Run Experience & Onboarding.** Deliver the [four-step flow](#67-first-run-experience--onboarding) in the installer build during Phase 4. Verify Discover Teskify against the released QA tools and the Phase 3 Bug Reporting flow. Evaluate AC-18 before the public v0.1.0 release.

**Proposed follow-up — Lightshot-like fullscreen desktop selection (QARA-087).** Confirm release scope before implementation. The [handover](TESKIFY_HANDOVER.md#lightshot-like-fullscreen-screenshot-overlay) defines fullscreen selection, native pixel mapping, copy/save/cancel, and cleanup. The existing screenshot acceptance criterion remains AC-08.

**QA tool discoverability (QARA-088).** Audit the toolbar, dock, status bar and report entry points, then verify direct access to existing tools in the release build. See AC-19.

Exit criteria: AC-01 through AC-19 pass in the Windows build.

## v0.1.1 - Browser Experience Enhancement

Audit shell actions and shortcuts, then deliver pinned and reorderable QA tools, shortcut customization, a Command Palette and applicable context actions. Preserve existing browser enhancement assignments. Verify keyboard/focus, saved preferences, private-window restrictions, compact layouts and Windows DPI.

## v0.1.2 - Advanced QA Toolkit

Validate WebView2 and CDP feasibility first. Deliver the Smart Inspector family, local locator collection and framework snippet exports, then Performance and Accessibility Inspectors with real fixture-backed data. Reuse the contextual Inspector and record unsupported capabilities. The [technical plan](docs/qa-toolkit-enhancement.md) defines the sequence and verification.

## v0.2 - API Testing

Tasks: Rust HTTP client; HTTP methods; URL/query/header/body builder;
authentication and protected credential references; collections/environment
variables; response viewer; supporting request export.

Exit criteria: v0.2 targets in Section 11.5 and relevant regression checks
pass. Validate HTTP/credential choices before dependent implementation.

## v0.3 - Browser Automation

Evaluate connecting saved locator records and open snippets to Browser Lab with explicit user action. Locator matching and snippet generation ship independently in v0.1.2. Automation execution stays in the separate v0.3.0 runtime.

Tasks: validate/pin Node.js/Playwright and packaging; Rust process lifecycle;
independent headless/headed sessions; Browser Lab; session status/results;
screenshot/trace artifacts; stop/cancel/shutdown cleanup. Keep the separate
WebView2 browsing boundary.

Exit criteria: v0.3 targets in Section 11.5 and regression checks pass;
artifact association and process cleanup verified. Debug Visually replay
is a deferred enhancement, not a gate for MVP or initial v0.3.

## v0.4 - Integration & MCP

Tasks: registry/adapter lifecycle; Integration Hub; separate MCP Server and
Client; external-server configuration; discovery; per-server/per-tool
permissions; health/audit metadata; timeouts/cancellation. Validate SDK and
transports; stdio/Streamable HTTP only as required and supported. Prove one
approved external MCP connection.

Exit criteria: v0.4 targets in Section 11.5 and regression checks pass;
no unrestricted default shell/filesystem tools; failures do not crash browsing.

## v0.5+ - Extended QA Ecosystem

Plan separate increments for Cypress/Appium/Maestro, Jira/GitHub/Qase/TestRail,
AI Assistant and advanced QA orchestration. Validate licensing, API access,
authentication, permissions and security per increment. Defer any capability
requiring a Teskify cloud backend to v2.0.0.

Exit criteria: defined per approved increment, not a single fixed release
promise. Unassigned enhancements stay outside committed scope.

## v1.0.0 - Stable Release

Validate supported Windows and WebView2 configurations, upgrades and local data recovery, accessibility, performance and support documentation for the approved stable feature set.

## v2.0.0 - Cloud & Collaboration

Plan opt-in cloud sync and collaboration after an architecture and privacy review. Establish data ownership, consent, sharing and conflict resolution, and validate offline continuity before committing capabilities.

------------------------------------------------------------------------

# 13. Versioned Backlog

Use these IDs in issues and pull requests. IDs are preserved from v2;
numbering does not imply release order. Only v0.1 groups are MVP obligations.
Unchecked items are planned work, not verified implementation status.

## v0.1 - Foundation

-   [ ] QARA-001 Scaffold Tauri 2 + React + TypeScript.
-   [ ] QARA-002 Configure Rust formatting, linting, and tests.
-   [ ] QARA-003 Configure frontend linting and type checking.
-   [ ] QARA-004 Verify WebView2 Runtime detection.
-   [ ] QARA-005 Host an external HTTPS page.
-   [ ] QARA-006 Verify navigation lifecycle.
-   [ ] QARA-007 Investigate CDP access for the exact WebView2.
-   [ ] QARA-008 Verify multi-WebView lifecycle.
-   [ ] QARA-009 Document architecture decisions.

QARA-005 through QARA-008 also verify external website/IPC isolation and
resource cleanup. QARA-028 and QARA-029 begin with minimal viewport/capture
spikes in Phase 0 before their full UI implementation. No new future-runtime
feature is implied by these proof tasks.

## v0.1 - Browser

-   [ ] QARA-010 Main browser shell.
-   [ ] QARA-011 Tab creation and closing.
-   [ ] QARA-012 Tab switching and ordering.
-   [ ] QARA-013 Address bar and URL validation.
-   [ ] QARA-014 Back/forward/reload/stop.
-   [ ] QARA-015 Navigation loading/error states.
-   [ ] QARA-016 Bookmarks CRUD.
-   [ ] QARA-017 History persistence and search.

## v0.1 - Phase 1.5 browser productivity backlog

- [ ] SET-01–08 Settings, customization and shortcuts.
- [ ] TAB-01–11 Tab experience and lifecycle.
- [ ] PERF-01–05 and FND-05 Resource measurement, memory saver and cleanup.
- [ ] PRIV-01–07 Private window, profile/origin privacy and permissions.
- [ ] PROD-01–05 and DL-01–02 Browsing tools and downloads (supersedes deferred QARA-018).
- [ ] DATA-01–05 Import, export and local data management.

The [execution plan](PHASE_1_5_EXECUTION_PLAN.md) owns the item status and priority. The [test plan](PHASE_1_5_TEST_PLAN.md) owns verification.

## v0.1 - Built-in QA

-   [ ] QARA-020 WebView inspector adapter.
-   [ ] QARA-021 Network event capture.
-   [ ] QARA-022 Network request table.
-   [ ] QARA-023 Network filters and search.
-   [ ] QARA-024 Request detail.
-   [ ] QARA-025 Sensitive data redaction.
-   [ ] QARA-026 Console event capture.
-   [ ] QARA-027 Console filters.
-   [ ] QARA-028 Responsive Testing Workspace, Milestones 2F.1–2F.6.
-   [ ] QARA-029 Screenshot capture.

The Phase 2 execution plan expands QARA-020–029 into QA-01, NET-01–06, CON-01–03, the workspace cases RESP-01–08 and CAP-01. QA-02–04 and UTIL-01–03 cover Tester Mode, cache/privacy, Cookie Manager, User-Agent and environment switching. [Phase 2 feature backlog](PHASE_2_EXECUTION_PLAN.md)

## v0.1 - Local evidence and reporting

-   [x] QARA-030 Bug report model.
-   [x] QARA-031 Bug report composer.
-   [x] QARA-032 Environment metadata.
-   [x] QARA-033 Attachment storage.
-   [x] QARA-034 Evidence selection.
-   [x] QARA-035 Bulk JSON, Excel and Markdown export for saved reports in the active profile.
-   [x] QARA-036 Offline HTML ZIP with report index, relative attachment links and optional saved PNGs.
## v0.2 - API Testing

-   [ ] QARA-037 API request builder (HTTP methods, headers, body and authentication).
-   [ ] QARA-038 API response viewer.
-   [ ] QARA-039 Local API collections and environment variables.
-   [ ] QARA-040 Credential protection.

## v0.3 - Browser Automation

-   [ ] QARA-050 Playwright runner proof of concept.
-   [ ] QARA-051 Automation process manager.
-   [ ] QARA-052 Headless session.
-   [ ] QARA-053 Headed session.
-   [ ] QARA-054 Session manager UI.
-   [ ] QARA-055 Screenshot artifacts.
-   [ ] QARA-056 Trace artifacts.
-   [ ] QARA-057 Console/network artifact parsing.
-   [ ] QARA-058 Stop/cancel/cleanup.

## v0.4 - Integration & MCP

-   [ ] QARA-060 Integration registry.
-   [ ] QARA-061 Adapter contract.
-   [ ] QARA-062 MCP Server proof of concept.
-   [ ] QARA-063 Expose approved browser tools.
-   [ ] QARA-064 Expose approved inspector tools.
-   [ ] QARA-065 MCP Client proof of concept.
-   [ ] QARA-066 External MCP server configuration.
-   [ ] QARA-067 Tool discovery and selection.
-   [ ] QARA-068 Per-tool permission manager.
-   [ ] QARA-069 Integration health checks.
-   [ ] QARA-070 Audit events.

## v0.1 - Hardening and release

-   [ ] QARA-080 Unit and integration tests.
-   [ ] QARA-081 Manual regression checklist.
-   [ ] QARA-082 Performance baseline.
-   [ ] QARA-083 Security review.
-   [ ] QARA-084 Windows installer.
-   [ ] QARA-085 Release documentation.
-   [ ] QARA-086 First-Run Experience & Onboarding. Implement the four-step flow, local completion and Settings replay. Verify appearance persistence, offline first launch, upgrade behavior, reduced motion, and window sizing and scaling against AC-18.
-   [ ] QARA-087 Lightshot-like fullscreen desktop selection. Proposed for Phase 4, pending release-scope approval. Verify mixed-DPI selection, original-pixel output, native paste, PNG save/cancel, and overlay teardown. [Requirements](TESKIFY_HANDOVER.md#lightshot-like-fullscreen-screenshot-overlay)
-   [ ] QARA-088 Audit and expose released primary QA tools through direct browser controls. Verify AC-19 on the installer build.

## v0.1.1 - Browser Experience Enhancement

- [ ] QARA-090 Customizable Quick Access Toolbar and persistent pins, including responsive defaults.
- [ ] QARA-091 Remappable keyboard shortcuts with conflict handling and applicable context actions.
- [ ] QARA-092 Command Palette backed by the same available shell actions.

## v0.1.2 - Advanced QA Toolkit

- [ ] QARA-093 Prove DOM inspection and highlighting in WebView2, then deliver Element Inspector.
- [ ] QARA-094 Local Smart Selector ranking, matching, validation and highlighting.
- [ ] QARA-095 Locator Generator with framework-specific output, verification and copy.
- [ ] QARA-096 Local Locator Collection with project/page grouping, editing, deletion, search and export.
- [ ] QARA-097 Performance Inspector with validated metrics, optional emulation and local reports.
- [ ] QARA-098 Accessibility Inspector with automated scan, visual highlighting and local reports.

Release-specific regression/security/packaging/docs also apply when future
releases are implemented; they do not add future features to MVP.

## Deferred and optional work - not MVP gates

- [ ] QARA-019 Basic workspaces - version unassigned.
- [ ] QARA-059 Debug Visually replay - after initial v0.3; version unassigned.
- [ ] QARA-099 Screen Recording spike. Determine capture target, privacy controls, cleanup and measured cost before assigning a release.
- [ ] Optional separate Playwright or MCP/API feasibility research; findings
  only, no MVP feature acceptance obligation.

## v0.5+ - Extended QA Ecosystem

- [ ] Schedule Cypress/Appium/Maestro adapters.
- [ ] Schedule Jira/GitHub/Qase/TestRail integrations.
- [ ] Define AI Assistant and its permission boundaries.
- [ ] Define advanced QA orchestration increments.
Assign new issue IDs when ecosystem increments are approved.

## v1.0.0 and v2.0.0 - Release planning

- [ ] Scope the v1.0.0 stable release verification and support baseline.
- [ ] Define the v2.0.0 opt-in cloud/collaboration architecture and privacy model separately from ecosystem increments.

------------------------------------------------------------------------

# 14. Definition of Done

A feature is not complete merely because the UI exists.

Every feature must: 1. Have clear acceptance criteria. 2. Have typed
frontend/backend contracts where applicable. 3. Handle loading, empty,
success, and error states. 4. Be tested at the appropriate level. 5.
Respect permissions and security boundaries. 6. Be manually verified in
a Windows build when desktop-specific. 7. Document meaningful
architectural or user-facing behavior changes. 8. Include cleanup
behavior for sessions, listeners, and child processes.

For bug fixes: - Add a regression test where practical. - Record
reproduction steps. - Verify the original issue is resolved.

------------------------------------------------------------------------

# 15. Release Strategy - Authoritative Version Allocation

This allocation and Section 2.1 are the source of truth. Early research is
allowed; implementation and acceptance follow the assigned version. Scope
changes require an explicit product decision.

## v0.1 - Browser & QA Foundation (MVP)

- Tauri 2 + Rust + WebView2 visible browser.
- Tab management and navigation.
- Bookmarks and history.
- Network Inspector and Console Inspector.
- Responsive Testing Workspace with live multi-device previews.
- Tester Mode and the Phase 2 QA utilities from Section 3.2.
- Screenshot capture.
- Local bug reporting, selected evidence and Excel, JSON, Markdown, and HTML export.
- Phase 1.5 Browser Experience & Productivity from Section 3.1, including native downloads and isolated private windows.
- Phase 4 First-Run Experience & Onboarding.
- Direct access to released primary QA tools (AC-19).

Release gate: Section 11.4 only, including security, reliability and Windows
delivery checks. Future feature delivery cannot block this release.

### Public v0.1.0 release checklist

- [ ] Verify the Windows installer and supported runtime configuration, run regressions against AC-01 through AC-19, and record the results and known limitations.
- [ ] On a clean installation, launch offline and verify Welcome, Appearance, Discover, and Ready to Browse. Check Back, Next, Skip, and Start Browsing, including the handoff to the existing browser homepage.
- [ ] Verify live preview and persistence for Light, Dark, and System. Interrupt onboarding after applying a theme and confirm the preference survives restart.
- [ ] Restart after completion and after Skip. Test normal upgrades for completed and established installations. Confirm automatic onboarding stays dismissed and Settings replay works with existing preferences and completion.
- [ ] Compare Discover Teskify against the exact release build. Verify the flow with keyboard input, reduced motion, supported window sizes, and Windows display scaling.
- [ ] Verify native desktop screenshot copy and paste. If QARA-087 is approved for this release, run its fullscreen, mixed-DPI, save/cancel, and cleanup checks.

## v0.1.1 - Browser Experience Enhancement

Customizable Quick Access Toolbar and pinned actions, shortcut management, a Command Palette and contextual shortcuts for available browser and QA tools.

## v0.1.2 - Advanced QA Toolkit

Smart Inspector (Element Inspector, Smart Selector, Locator Generator, Selector Validator and Locator Collection), Performance Inspector and Accessibility Inspector. Release claims follow the verified capabilities in the [technical plan](docs/qa-toolkit-enhancement.md).

## v0.2 - API Testing

- API Client and HTTP methods.
- Headers and authentication.
- Request collections and environment variables.
- Response viewer.

Release gate: v0.2 targets in Section 11.5 and relevant regression checks.

## v0.3 - Browser Automation

- Playwright integration as a separate managed automation runtime.
- Headless browser and headed automation.
- Browser Lab and session management.
- Screenshot and trace artifacts.

Release gate: v0.3 targets in Section 11.5 and relevant regression checks.
Do not assume Playwright controls Teskify's hosted WebView2.

## v0.4 - Integration & MCP

- MCP Server and MCP Client.
- External MCP server connections.
- Integration Hub and tool discovery.
- Permission management.

Release gate: v0.4 targets in Section 11.5 and relevant regression checks.
MCP complements native adapters, CLI/SDK, REST and file exchange.

## v0.5+ - Extended QA Ecosystem

- Cypress, Appium, Maestro.
- Jira, GitHub, Qase, TestRail.
- AI Assistant.
- Advanced QA orchestration.
- Defer cloud-dependent variants to v2.0.0.

Release gates are defined per increment. Other retained proposals (Selenium,
Bruno, Newman, k6, JMeter, Lighthouse, axe-core, Pa11y, ZAP, Linear, extra
browsers, HAR, video, advanced profiles) remain available for
assessment without an implied version commitment.

## v1.0.0 - Stable Release

Supported and verified Windows distribution of the approved stable browser and QA toolset.

## v2.0.0 - Cloud & Collaboration

Opt-in collaboration and cloud-dependent capabilities follow this release and its separate privacy and architecture gates. User-configured external integrations retain their existing release assignments.

## Release consistency map

| Release | Feature specification | Acceptance | Roadmap | Backlog |
| --- | --- | --- | --- | --- |
| v0.1.0 | 3.1, 3.2, 3.5, 6.7 and QA Toolkit Enhancement | 11.4 AC-01 through AC-19 | Phase 0; Phases 1, 1.5, 2, 3 and 4 | v0.1.0 groups, including QARA-086 and QARA-088 |
| v0.1.1 | QA Toolkit Enhancement | 11.5 v0.1.1 | Browser Experience Enhancement | QARA-090 through 092 |
| v0.1.2 | QA Toolkit Enhancement | 11.5 v0.1.2 | Advanced QA Toolkit | QARA-093 through 098 |
| v0.2 | 3.4 | 11.5 v0.2 | v0.2 API Testing | QARA-037 through 040 |
| v0.3 | 3.3 excluding deferred extras | 11.5 v0.3 | v0.3 Browser Automation | QARA-050 through 058 |
| v0.4 | 4-5 | 11.5 v0.4 | v0.4 Integration & MCP | QARA-060 through 070 |
| v0.5+ | 4.2 and approved future scopes | 11.5 per increment | v0.5+ increments | v0.5+ planning group |
| v1.0.0 | Approved stable feature set | 11.5 v1.0.0 | Stable Release | Stable release verification |
| v2.0.0 | Separate cloud/collaboration design | 11.5 v2.0.0 | Cloud & Collaboration | Cloud architecture and privacy planning |

Architecture/processes (7), migrations (8), controls (9), benchmarks (10)
and tests (11) follow the same release timing. None introduces additional
MVP feature gates. Deferred backlog is explicitly separated in Section 13.

------------------------------------------------------------------------

# 16. Open Technical Decisions

Phase 0 architecture is recorded in [Phase 0 results](docs/phase-0-results.md) and [hosting ADR](docs/adr/0001-webview2-hosting.md). Phase 1 uses rusqlite per the [library ADR](docs/adr/0002-browser-library.md). Windows/runtime support and installer distribution remain release validation work.

- v0.1 Phase 1.5: investigate downloads (4), private window isolation (7), per-origin data clearing, suspend/QA guards, process sampling, native find and print, notifications and autoplay per the [execution plan](PHASE_1_5_EXECUTION_PLAN.md).
- Deferred: advanced profiles, named workspaces and adapter priorities (17).
- v0.2: OS credential storage (15), initial authentication scope (16).
- v0.3: runner version/packaging/process lifecycle (9), artifact retention (10).
- v0.4: MCP SDK/transports (11), stdio lifecycle (12), remote authentication/
  trust (13), configured tool execution (14).
- v0.1.1: compact placement and focus behavior across the shell and native browser.
- v0.1.2: WebView2 DOM target coverage, selector semantics, measurement fidelity and scan overhead. See the [feasibility matrix](docs/qa-toolkit-enhancement.md#feasibility-and-acceptance).
- v0.5+: external CLI distribution (14) for named adapters and AI Assistant scope.
- v2.0.0: opt-in cloud collaboration architecture and privacy design.

Codex must investigate and document these rather than guessing:

1.  What supported mechanism exposes CDP for the exact WebView2 instance
    hosted by Tauri/Wry?
2.  Is one WebView per visible tab feasible and stable?
3.  How should WebViews be positioned/resized within the Tauri window?
4.  How should downloads be handled?
5.  Which screenshot API reliably captures web content?
6.  Can viewport changes use supported APIs rather than fragile script
    injection?
7.  How will browser profiles and private sessions be isolated?
8.  Which Windows and WebView2 Runtime versions will be supported?
9.  Should Playwright run as a managed Node.js sidecar, and how will its
    version be pinned?
10. How should Playwright artifacts be stored and cleaned up?
11. Which MCP Rust SDK and transports are currently supported and
    maintained?
12. How will stdio MCP server processes be launched, monitored, and
    stopped?
13. How will remote MCP authentication and trust be managed?
14. How will external CLI tools be installed, versioned, and located?
15. Which secrets should use Windows Credential Manager?
16. What is the API Client's initial supported authentication scope?
17. Which external integrations are worth first-class native adapters?

Create Architecture Decision Records (ADRs) in `docs/adr/` for decisions
with meaningful trade-offs.

------------------------------------------------------------------------

# 17. Documentation Structure

Maintain these files as the project evolves. Create future-runtime and
integration documents/ADRs when investigated, not as empty MVP deliverables:

``` text
docs/
├── PRD.md
├── ARCHITECTURE.md
├── UI_SPEC.md
├── BROWSER_RUNTIMES.md
├── INTEGRATIONS.md
├── MCP_ARCHITECTURE.md
├── DATABASE.md
├── SECURITY.md
├── TEST_PLAN.md
├── ROADMAP.md
├── CONTRIBUTING.md
└── adr/
    ├── 0001-tauri-webview2.md
    ├── 0002-cdp-integration.md
    ├── 0003-browser-runtime-separation.md
    ├── 0004-playwright-runner.md
    ├── 0005-mcp-client-server.md
    └── 0006-integration-adapters.md
```

This master blueprint may initially live as one file. Split it into the
documents above when implementation begins. Keep the master brief as an
index or concise source of truth.

------------------------------------------------------------------------

# 18. Phase 2 Implementation and Validation

The Phase 2 documents record supported WebView2 behavior, safeguards, evidence for 2A–2J and the tested exit gates. [Completion report](docs/phase-2-completion.md) · [Execution plan](PHASE_2_EXECUTION_PLAN.md) · [Test plan](PHASE_2_TEST_PLAN.md) · [Feasibility report](PHASE_2_FEASIBILITY_REPORT.md)

------------------------------------------------------------------------

# 19. Final Product Statement

Teskify is a Windows-first desktop QA browser. It provides a familiar
visible browsing experience through WebView2, integrated inspection and
evidence tools, and a separate Playwright-managed runtime for headed and
headless automation. Its future Integration Hub connects external QA tools
through native adapters, CLI/SDK integrations, REST APIs, and
bidirectional MCP support. The browser remains the center of the
product; automation and integrations extend its capabilities for human
testers and AI agents.

**Teskify --- Browse. Inspect. Automate. Integrate.**


------------------------------------------------------------------------

# 20. Revision Notes - v2 to v3

- Made version allocation authoritative and MVP synonymous with v0.1 only.
- Removed API, automation and MCP delivery from mandatory MVP acceptance.
- Split roadmap, test coverage and backlog by release; preserved existing IDs.
- Made browser/CDP, tab lifecycle, viewport/capture and IPC isolation the
  mandatory Phase 0 proof; separated optional future-technology research.
- Kept runtime separation, bidirectional MCP, adapter contracts, data models
  and relevant technical detail with explicit implementation timing.
- Deferred unassigned extras instead of expanding approved MVP scope.
- Preserved the Windows QA Browser vision, WebView2 and selected stack.
- Performed no application implementation or technical validation; v2 remains
  unchanged.

# 21. Revision Notes - v3 to v4

- Adopted Teskify branding and added Phase 1.5 to the MVP.
- Retained Windows WebView2 and later API, Playwright, MCP and ecosystem allocations.
- Aligned specification, Windows acceptance, backlog, roadmap and release strategy.
