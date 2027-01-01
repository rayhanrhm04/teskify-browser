mod downloads;
mod inspector_events;
mod library;
mod migrate;
mod nav;
#[cfg(feature = "phase2-spike")]
mod phase2_spike;
mod productivity;
mod qa_capture;
mod qa_cookies;
mod report_evidence;
mod report_export;
mod reports;
mod responsive;
mod responsive_follow;
mod responsive_native;
mod responsive_sync;
mod screen;
mod screenshot;
mod tab_tools;
use base64::{engine::general_purpose::STANDARD, Engine};
use library::Library;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{mpsc, Arc, Mutex, Weak},
    time::Duration,
};
use tauri::{
    webview::{NewWindowResponse, WebviewBuilder},
    AppHandle, LogicalPosition, LogicalSize, Manager, Rect, Url, Webview, WebviewUrl,
};
use webview2_com::{
    take_pwstr, CallDevToolsProtocolMethodCompletedHandler,
    DevToolsProtocolEventReceivedEventHandler, FaviconChangedEventHandler,
    GetFaviconCompletedHandler,
    Microsoft::Web::WebView2::Win32::{
        ICoreWebView2, ICoreWebView2DevToolsProtocolEventReceivedEventArgs,
        ICoreWebView2DevToolsProtocolEventReceivedEventArgs2, ICoreWebView2Environment8,
        ICoreWebView2_11, ICoreWebView2_15, ICoreWebView2_2, COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG,
    },
    NavigationCompletedEventHandler, NavigationStartingEventHandler, NewWindowRequestedEventHandler,
};
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::IsWindow};
use windows::Win32::{
    Foundation::{POINT, RECT},
    Graphics::Gdi::{
        ClientToScreen, CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn,
        RGN_DIFF,
    },
    UI::{
        HiDpi::GetDpiForWindow,
        WindowsAndMessaging::{GetWindowRect, IsChild},
    },
};
use windows_core::{Interface, HSTRING};

type Result<T> = std::result::Result<T, String>;
type Events = Arc<Mutex<TabEvents>>;

#[derive(Default)]
struct TabEvents {
    tools: Arc<Mutex<tab_tools::TabTools>>,
    protected: bool,
    sleeping: bool,
    sleep_pending: Option<bool>,
    profile: Option<Profile>,
    inspector: inspector_events::InspectorEvents,
    capture: qa_capture::Capture,
    preserve_network: bool,
    preserve_console: bool,
    navigation: Option<Value>,
    navigation_generation: u64,
    document_event_start: u64,
    favicon: Option<String>,
    icon_generation: u64,
    listeners: Vec<Listener>,
}

#[derive(Clone, Copy)]
enum Listener {
    Download(i64),
    Shortcut(i64),
    Starting(i64),
    Completed(i64),
    Favicon(i64),
    NewWindow(i64),
    DevTools(&'static str, i64),
}

const EVENTS: &[&str] = &[
    "Network.requestWillBeSent",
    "Network.requestWillBeSentExtraInfo",
    "Network.responseReceived",
    "Network.responseReceivedExtraInfo",
    "Network.loadingFailed",
    "Network.loadingFinished",
    "Network.requestServedFromCache",
    "Runtime.consoleAPICalled",
    "Runtime.exceptionThrown",
    "Target.attachedToTarget",
    "Target.detachedFromTarget",
];

#[derive(Default)]
struct Tabs {
    next: u32,
    active: Option<String>,
    views: HashMap<String, Events>,
    bounds: Option<Rect>,
    covered: bool,
    responsive: bool,
    screenshot: Option<ScreenshotSession>,
    report_evidence: Option<report_evidence::Draft>,
}

struct ScreenshotSession {
    capture: screenshot::Capture,
    tab: Option<String>,
    was_covered: bool,
}

fn record(events: &Events, value: Value) {
    let bytes = value.to_string().len();
    let mut events = events.lock().unwrap();
    if value["event"] == "navigation:starting" {
        events.navigation_generation += 1;
        if value["redirected"] != true {
            events.document_event_start = events.inspector.position();
        }
        events.favicon = None;
        events.icon_generation += 1;
        if value["redirected"] != true {
            if !events.preserve_network {
                let _ = events.inspector.clear(Some("network"));
                events.capture.clear();
            }
            if !events.preserve_console {
                let _ = events.inspector.clear(Some("console"));
            }
        }
    }
    if matches!(
        value["event"].as_str(),
        Some("navigation:starting" | "navigation:completed")
    ) {
        events.navigation = Some(value.clone());
    }
    events.inspector.push(value, bytes);
}

fn resume_tab_view(view: &Webview, events: &Events) -> Result<()> {
    let needs_resume = {
        let mut events = events.lock().map_err(error)?;
        if let Some(cancelled) = events.sleep_pending.as_mut() {
            *cancelled = true;
        }
        events.sleeping || events.sleep_pending.is_some()
    };
    if needs_resume {
        productivity::resume(view)?;
        events.lock().map_err(error)?.sleeping = false;
    }
    Ok(())
}

fn refresh_favicon(core: &ICoreWebView2, state: &Weak<Mutex<TabEvents>>) {
    let (Ok(core), Some(events)) = (core.cast::<ICoreWebView2_15>(), state.upgrade()) else {
        return;
    };
    let generation = {
        let mut events = events.lock().unwrap();
        events.icon_generation += 1;
        events.icon_generation
    };
    let state = state.clone();
    let handler = GetFaviconCompletedHandler::create(Box::new(move |status, stream| {
        let Some(events) = state.upgrade() else {
            return Ok(());
        };
        let image = status.ok().and(stream).and_then(|stream| {
            // The runtime encodes the icon as PNG. Bound reads before creating a data URL.
            let mut buffer = vec![0u8; 64 * 1024];
            let mut read = 0;
            unsafe {
                stream.Read(
                    buffer.as_mut_ptr().cast(),
                    buffer.len() as u32,
                    Some(&mut read),
                )
            }
            .ok()
            .ok()?;
            let len = read as usize;
            if len >= buffer.len() || len < 24 || !buffer.starts_with(b"\x89PNG\r\n\x1a\n") {
                return None;
            }
            Some(format!(
                "data:image/png;base64,{}",
                STANDARD.encode(&buffer[..len])
            ))
        });
        let mut events = events.lock().unwrap();
        if events.icon_generation == generation {
            events.favicon = image;
        }
        Ok(())
    }));
    let _ = unsafe { core.GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &handler) };
}

fn fixture(url: &Url) -> bool {
    url.scheme() == "http" && url.host_str() == Some("127.0.0.1") && url.port() == Some(4317)
}

fn permitted(url: &Url) -> bool {
    nav::permitted(url)
}

#[derive(Clone)]
struct PendingWindow {
    source: String,
    url: String,
    profile: Profile,
}

#[derive(Default)]
struct PendingWindows(Mutex<Vec<PendingWindow>>);

fn queue_popup(app: &AppHandle, source: &str, profile: Profile, raw: &str) {
    let Ok(url) = Url::parse(raw) else {
        return;
    };
    if !nav::popup_allowed(&url) {
        return;
    }
    let pending = app.state::<PendingWindows>();
    let Ok(mut queue) = pending.0.lock() else {
        return;
    };
    if queue
        .iter()
        .any(|item| item.source == source && item.url == url.as_str())
    {
        return;
    }
    if queue.len() >= 8 {
        queue.remove(0);
    }
    queue.push(PendingWindow {
        source: source.to_owned(),
        url: url.as_str().to_owned(),
        profile,
    });
}

fn lock_shell_webview(shell: &Webview) -> Result<()> {
    shell
        .with_webview(|platform| {
            let result = unsafe {
                platform.controller().CoreWebView2().and_then(|core| {
                    let starting = NavigationStartingEventHandler::create(Box::new(|_, args| {
                        if let Some(args) = args {
                            let mut uri = Default::default();
                            args.Uri(&mut uri)?;
                            let allowed = Url::parse(&take_pwstr(uri))
                                .is_ok_and(|url| nav::shell_navigation_allowed(&url));
                            if !allowed {
                                args.SetCancel(true)?;
                            }
                        }
                        Ok(())
                    }));
                    let mut token = 0;
                    core.add_NavigationStarting(&starting, &mut token)?;
                    let popup = NewWindowRequestedEventHandler::create(Box::new(|_, args| {
                        if let Some(args) = args {
                            args.SetHandled(true)?;
                        }
                        Ok(())
                    }));
                    let mut token = 0;
                    core.add_NewWindowRequested(&popup, &mut token)?;
                    Ok(())
                })
            };
            if let Err(error) = result {
                eprintln!("Trusted shell navigation lock unavailable: {error}");
            }
        })
        .map_err(error)
}

fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn cdp(view: &Webview, method: &str, params: Value) -> Result<Value> {
    cdp_session(view, "", method, params)
}

fn cdp_session(view: &Webview, session: &str, method: &str, params: Value) -> Result<Value> {
    cdp_guarded(view, session, method, params, |_| Ok(()))
}

fn cdp_guarded(
    view: &Webview,
    session: &str,
    method: &str,
    params: Value,
    guard: impl FnOnce(&ICoreWebView2) -> Result<()> + Send + 'static,
) -> Result<Value> {
    let (send, receive) = mpsc::channel();
    let method = method.to_owned();
    let session = session.to_owned();
    view.with_webview(move |platform| {
        let launch = unsafe {
            platform.controller().CoreWebView2().and_then(|core| {
                if let Err(reason) = guard(&core) {
                    let _ = send.send(Err(reason));
                    return Ok(());
                }
                let reply = send.clone();
                let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
                    move |status, body| {
                        let result = status
                            .map_err(error)
                            .and_then(|()| serde_json::from_str(&body).map_err(error));
                        let _ = reply.send(result);
                        Ok(())
                    },
                ));
                let method = HSTRING::from(method);
                let params = HSTRING::from(params.to_string());
                if session.is_empty() {
                    core.CallDevToolsProtocolMethod(&method, &params, &handler)
                } else {
                    core.cast::<ICoreWebView2_11>()?
                        .CallDevToolsProtocolMethodForSession(
                            &HSTRING::from(session),
                            &method,
                            &params,
                            &handler,
                        )
                }
            })
        };
        if let Err(e) = launch {
            let _ = send.send(Err(error(e)));
        }
    })
    .map_err(error)?;
    receive
        .recv_timeout(Duration::from_secs(8))
        .map_err(error)?
}

fn event_summary(event: &str, payload: &Value) -> Value {
    let url = payload["request"]["url"]
        .as_str()
        .or(payload["response"]["url"].as_str());
    let fixture_marker = url
        .and_then(|url| Url::parse(url).ok())
        .filter(fixture)
        .filter(|url| url.path() == "/sample")
        .and_then(|url| {
            url.query_pairs().find_map(|(key, val)| {
                (key == "tab" && matches!(val.as_ref(), "A" | "B")).then(|| val.into_owned())
            })
        });
    let console_marker = payload["args"][0]["value"]
        .as_str()
        .filter(|value| matches!(*value, "teskify-console-A" | "teskify-console-B"));
    let exception = payload["exceptionDetails"]["exception"]["description"].as_str();
    let exception_marker = ["teskify-exception-A", "teskify-exception-B"]
        .into_iter()
        .find(|marker| exception.is_some_and(|v| v.contains(marker)));
    let parsed = url.and_then(|url| Url::parse(url).ok()).filter(permitted);
    let redacted = url.and_then(qa_capture::safe_url);
    let console_text = if event == "Runtime.consoleAPICalled" {
        payload["args"].as_array().map(|args| {
            args.iter()
                .take(8)
                .filter_map(|arg| {
                    arg["value"]
                        .as_str()
                        .map(str::to_owned)
                        .or_else(|| arg["value"].as_number().map(ToString::to_string))
                        .or_else(|| arg["description"].as_str().map(str::to_owned))
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
    } else if event == "Runtime.exceptionThrown" {
        exception
            .or(payload["exceptionDetails"]["text"].as_str())
            .map(str::to_owned)
    } else {
        None
    };
    json!({
        "event": event, "fixture": fixture_marker, "status": payload["response"]["status"],
        "console": console_marker, "exception": exception_marker,
        "requestId":payload["requestId"], "method":payload["request"]["method"],
        "host":parsed.as_ref().and_then(Url::host_str),
        "url":redacted,
        "path":parsed.as_ref().and_then(|url|redacted.as_deref()?.strip_prefix(&url.origin().ascii_serialization())),
        "resource":payload["type"], "timestamp":payload["timestamp"],
        "bytes":payload["encodedDataLength"], "mime":payload["response"]["mimeType"],
        "level": if event == "Runtime.exceptionThrown" { Some("error") } else { payload["type"].as_str() },
        "message":console_text.as_deref().map(qa_capture::safe_console_message),
        "stack":if event.starts_with("Runtime.") {qa_capture::console_stack(payload)} else {Value::Null},
        "source":if event=="Runtime.exceptionThrown" {
            let details=&payload["exceptionDetails"];
            json!({"url":details["url"].as_str().and_then(qa_capture::safe_url),"line":details["lineNumber"],"column":details["columnNumber"]})
        } else {Value::Null}
    })
}

fn subscribe(view: &Webview, events: Events, app: AppHandle, profile: Profile) -> Result<()> {
    let phase_zero = std::env::var_os("TESKIFY_PHASE0_SMOKE").is_some();
    let private = app.state::<Libraries>().private;
    let label = view.label().to_owned();
    let popup_app = app.clone();
    let popup_label = label.clone();
    let (send, receive) = mpsc::channel();
    view.with_webview(move |platform| {
        let result = unsafe {
            let controller = platform.controller();
            controller.CoreWebView2().and_then(|core| {
                if let Ok(token) =
                    productivity::subscribe_shortcuts(&controller, app.clone(), label.clone())
                {
                    events
                        .lock()
                        .unwrap()
                        .listeners
                        .push(Listener::Shortcut(token));
                }
                let starting_events = Arc::downgrade(&events);
                let starting = NavigationStartingEventHandler::create(Box::new(move |_, args| {
                    if let Some(events) = starting_events.upgrade() {
                        let mut redirected=Default::default();
                        if let Some(args)=args {args.IsRedirected(&mut redirected)?;}
                        record(&events, json!({"event":"navigation:starting","redirected":redirected.as_bool()}));
                    }
                    Ok(())
                }));
                let mut token = 0;
                core.add_NavigationStarting(&starting, &mut token)?;
                events
                    .lock()
                    .unwrap()
                    .listeners
                    .push(Listener::Starting(token));
                let navigation_events = Arc::downgrade(&events);
                let handler =
                    NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
                        if let (Some(args), Some(state)) = (args, navigation_events.upgrade()) {
                            let mut success = Default::default();
                            let mut error_status = Default::default();
                            args.IsSuccess(&mut success)?;
                            args.WebErrorStatus(&mut error_status)?;
                            record(
                                &state,
                                json!({
                                    "event": "navigation:completed",
                                    "success": success.as_bool(),
                                    "errorStatus": error_status.0
                                }),
                            );
                            if success.as_bool() {
                                if let Some(core) = sender {
                                    refresh_favicon(&core, &navigation_events);
                                    if !phase_zero && !private {
                                        let (url, title) = page_identity(&core)?;
                                        if Url::parse(&url).is_ok_and(|parsed| permitted(&parsed)) {
                                            let app = app.clone();
                                            tauri::async_runtime::spawn_blocking(move || {
                                                if let Err(err) = app
                                                    .state::<Libraries>()
                                                    .for_profile(profile)
                                                    .visit(&url, &title)
                                                {
                                                    eprintln!("Could not save history: {err}");
                                                }
                                            });
                                        }
                                    }
                                }
                            }
                        }
                        Ok(())
                    }));
                let mut token = 0;
                core.add_NavigationCompleted(&handler, &mut token)?;
                events
                    .lock()
                    .unwrap()
                    .listeners
                    .push(Listener::Completed(token));
                if let Ok(token) = downloads::subscribe(&core, label, profile) {
                    events
                        .lock()
                        .unwrap()
                        .listeners
                        .push(Listener::Download(token));
                }
                let popup = NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut uri = Default::default();
                        args.Uri(&mut uri)?;
                        queue_popup(&popup_app, &popup_label, profile, &take_pwstr(uri));
                        args.SetHandled(true)?;
                    }
                    Ok(())
                }));
                let mut token = 0;
                core.add_NewWindowRequested(&popup, &mut token)?;
                events
                    .lock()
                    .unwrap()
                    .listeners
                    .push(Listener::NewWindow(token));
                if let Ok(favicon_core) = core.cast::<ICoreWebView2_15>() {
                    let state = Arc::downgrade(&events);
                    let handler = FaviconChangedEventHandler::create(Box::new(move |sender, _| {
                        if let Some(core) = sender {
                            refresh_favicon(&core, &state);
                        }
                        Ok(())
                    }));
                    let mut token = 0;
                    if favicon_core
                        .add_FaviconChanged(&handler, &mut token)
                        .is_ok()
                    {
                        events
                            .lock()
                            .unwrap()
                            .listeners
                            .push(Listener::Favicon(token));
                    }
                }
                for &event in EVENTS {
                    let receiver = core.GetDevToolsProtocolEventReceiver(&HSTRING::from(event))?;
                    let state = Arc::downgrade(&events);
                    let handler = DevToolsProtocolEventReceivedEventHandler::create(Box::new(
                        move |sender, args| {
                            if let (Some(args), Some(events)) = (args, state.upgrade()) {
                                let mut raw = Default::default();
                                args.ParameterObjectAsJson(&mut raw)?;
                                let raw = take_pwstr(raw);
                                if let Ok(payload) = serde_json::from_str::<Value>(&raw) {
                                    record_inspector_event(event, payload, sender, &args, &events);
                                }
                            }
                            Ok(())
                        },
                    ));
                    let mut token = 0;
                    receiver.add_DevToolsProtocolEventReceived(&handler, &mut token)?;
                    events
                        .lock()
                        .unwrap()
                        .listeners
                        .push(Listener::DevTools(event, token));
                }
                Ok(())
            })
        };
        let _ = send.send(result.map_err(error));
    })
    .map_err(error)?;
    receive
        .recv_timeout(Duration::from_secs(8))
        .map_err(error)??;
    cdp(view, "Network.enable", qa_capture::network_options())?;
    cdp(view, "Runtime.enable", json!({}))?;
    let _ = cdp(
        view,
        "Target.setAutoAttach",
        json!({"autoAttach":true,"waitForDebuggerOnStart":false,"flatten":true,"filter":[{"type":"iframe"},{"type":"worker"},{"exclude":true}]}),
    );
    Ok(())
}

fn record_inspector_event(
    event: &str,
    payload: Value,
    sender: Option<ICoreWebView2>,
    args: &ICoreWebView2DevToolsProtocolEventReceivedEventArgs,
    events: &Events,
) {
    if event == "Target.attachedToTarget" {
        if let (Some(core), Some(session)) = (sender, payload["sessionId"].as_str()) {
            let supported = matches!(
                payload["targetInfo"]["type"].as_str(),
                Some("iframe" | "worker")
            );
            let attached = supported && events.lock().unwrap().capture.attach(session);
            if attached {
                enable_child_inspector(&core, session);
            }
        }
        return;
    }
    if event == "Target.detachedFromTarget" {
        if let Some(session) = payload["sessionId"].as_str() {
            events.lock().unwrap().capture.detach(session);
        }
        return;
    }
    let mut session = String::new();
    if let Ok(args) = args.cast::<ICoreWebView2DevToolsProtocolEventReceivedEventArgs2>() {
        let mut raw = Default::default();
        if unsafe { args.SessionId(&mut raw) }.is_ok() {
            session = take_pwstr(raw);
        }
    }
    let mut summary = event_summary(event, &payload);
    if !session.is_empty() {
        summary["target"] = json!("child");
    }
    let mut state = events.lock().unwrap();
    if !event.starts_with("Network.")
        || state
            .capture
            .enrich(event, &payload, &session, &mut summary)
    {
        let bytes = summary.to_string().len();
        state.inspector.push(summary, bytes);
    }
}

fn enable_child_inspector(core: &ICoreWebView2, session: &str) {
    let Ok(core) = core.cast::<ICoreWebView2_11>() else {
        return;
    };
    for (method, params) in [
        ("Network.enable", qa_capture::network_options()),
        ("Runtime.enable", json!({})),
    ] {
        let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
        let _ = unsafe {
            core.CallDevToolsProtocolMethodForSession(
                &HSTRING::from(session),
                &HSTRING::from(method),
                &HSTRING::from(params.to_string()),
                &handler,
            )
        };
    }
}

fn remove_listeners(view: &Webview, state: &Events) -> Result<(usize, usize)> {
    let listeners = state.lock().map_err(error)?.listeners.clone();
    let total = listeners.len();
    let (send, receive) = mpsc::channel();
    view.with_webview(move |platform| {
        let controller = platform.controller();
        let removed = unsafe { controller.CoreWebView2() }.map(|core| listeners
            .into_iter()
            .filter(|listener| unsafe {
                match *listener {
                    Listener::Shortcut(token) => controller.remove_AcceleratorKeyPressed(token),
                    Listener::Download(token) => core.cast::<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_4>()
                        .and_then(|core| core.remove_DownloadStarting(token)),
                    Listener::Starting(token) => core.remove_NavigationStarting(token),
                    Listener::Completed(token) => core.remove_NavigationCompleted(token),
                    Listener::Favicon(token) => core
                        .cast::<ICoreWebView2_15>()
                        .and_then(|core| core.remove_FaviconChanged(token)),
                    Listener::NewWindow(token) => core.remove_NewWindowRequested(token),
                    Listener::DevTools(name, token) => core
                        .GetDevToolsProtocolEventReceiver(&HSTRING::from(name))
                        .and_then(|receiver| receiver.remove_DevToolsProtocolEventReceived(token)),
                }
                .is_ok()
            })
            .count()).map_err(error);
        let _ = send.send(removed);
    }).map_err(error)?;
    let removed = receive
        .recv_timeout(Duration::from_secs(8))
        .map_err(error)??;
    Ok((removed, total))
}

fn child_hwnd(view: &Webview) -> Result<isize> {
    let (send, receive) = mpsc::channel();
    view.with_webview(move |platform| {
        let mut hwnd = HWND::default();
        let result = unsafe { platform.controller().ParentWindow(&mut hwnd) }
            .map_err(error)
            .and_then(|()| {
                if unsafe { IsWindow(Some(hwnd)) }.as_bool() {
                    Ok(hwnd.0 as isize)
                } else {
                    Err("Could not identify a live native child window".into())
                }
            });
        let _ = send.send(result);
    })
    .map_err(error)?;
    receive
        .recv_timeout(Duration::from_secs(8))
        .map_err(error)?
}

fn set_menu_cutout(view: &Webview, bounds: Option<[i32; 4]>) -> Result<()> {
    let host = view.window();
    let (send, receive) = mpsc::channel();
    view.with_webview(move |platform| {
        let result = (|| {
            let host = host.hwnd().map_err(error)?;
            let mut child = HWND::default();
            unsafe { platform.controller().ParentWindow(&mut child) }.map_err(error)?;
            // The page uses a Wry child window. Never change the region of the host itself.
            if !unsafe { IsChild(host, child) }.as_bool() {
                return Err("Could not identify the browser page window".into());
            }
            let Some([left, top, right, bottom]) = bounds else {
                return if unsafe { SetWindowRgn(child, None, true) } != 0 {
                    Ok(())
                } else {
                    Err("Could not restore the page window".into())
                };
            };
            let mut origin = POINT::default();
            if !unsafe { ClientToScreen(host, &mut origin) }.as_bool() {
                return Err("Could not locate the browser viewport".into());
            }
            let mut area = RECT::default();
            unsafe { GetWindowRect(child, &mut area) }.map_err(error)?;
            let scale = f64::from(unsafe { GetDpiForWindow(host) }) / 96.0;
            let near = |offset| (f64::from(offset) * scale).floor() as i32;
            let far = |offset| (f64::from(offset) * scale).ceil() as i32;
            let x = origin.x - area.left;
            let y = origin.y - area.top;
            let corner = far(20);
            let page =
                unsafe { CreateRectRgn(0, 0, area.right - area.left, area.bottom - area.top) };
            let menu = unsafe {
                CreateRoundRectRgn(
                    x + near(left),
                    y + near(top),
                    x + far(right),
                    y + far(bottom),
                    corner,
                    corner,
                )
            };
            let applied = !page.is_invalid()
                && !menu.is_invalid()
                && unsafe { CombineRgn(Some(page), Some(page), Some(menu), RGN_DIFF) }.0 != 0
                && unsafe { SetWindowRgn(child, Some(page), true) } != 0;
            if !menu.is_invalid() {
                let _ = unsafe { DeleteObject(menu.into()) };
            }
            // A successful SetWindowRgn transfers ownership of the region to Windows.
            if !applied && !page.is_invalid() {
                let _ = unsafe { DeleteObject(page.into()) };
            }
            if applied {
                Ok(())
            } else {
                Err("Could not make space for the browser menu".into())
            }
        })();
        let _ = send.send(result);
    })
    .map_err(error)?;
    receive
        .recv_timeout(Duration::from_secs(8))
        .map_err(error)?
}

fn was_window_destroyed(app: &AppHandle, handle: isize) -> Result<bool> {
    let (send, receive) = mpsc::channel();
    app.run_on_main_thread(move || {
        let exists = unsafe { IsWindow(Some(HWND(handle as *mut _))) }.as_bool();
        let _ = send.send(!exists);
    })
    .map_err(error)?;
    receive.recv_timeout(Duration::from_secs(8)).map_err(error)
}

fn benchmark_processes(app: &AppHandle) -> Result<Vec<i32>> {
    let shell = app.get_webview("main").ok_or("Main webview missing")?;
    let environment_processes = |view: &Webview| {
        with_core(view, |core| unsafe {
            let environment = core
                .cast::<ICoreWebView2_2>()?
                .Environment()?
                .cast::<ICoreWebView2Environment8>()?;
            let items = environment.GetProcessInfos()?;
            let mut count = 0;
            items.Count(&mut count)?;
            let mut pids = Vec::with_capacity(count as usize);
            for index in 0..count {
                let mut pid = 0;
                items.GetValueAtIndex(index)?.ProcessId(&mut pid)?;
                pids.push(pid);
            }
            Ok(pids)
        })
    };
    let mut pids = environment_processes(&shell)?;
    if let Some(preview) = shell
        .window()
        .webviews()
        .into_iter()
        .find(|view| view.label().starts_with("responsive-"))
    {
        if let Ok(preview_pids) = environment_processes(&preview) {
            pids.extend(preview_pids);
        }
    }
    pids.sort_unstable();
    pids.dedup();
    Ok(pids)
}

fn page_identity(core: &ICoreWebView2) -> windows_core::Result<(String, String)> {
    unsafe {
        let mut source = Default::default();
        core.Source(&mut source)?;
        let url = take_pwstr(source);
        let mut title = Default::default();
        core.DocumentTitle(&mut title)?;
        Ok((url, take_pwstr(title)))
    }
}

fn with_core<T: Send + 'static>(
    view: &Webview,
    f: impl FnOnce(ICoreWebView2) -> windows_core::Result<T> + Send + 'static,
) -> Result<T> {
    let (send, receive) = mpsc::channel();
    view.with_webview(move |platform| {
        let result = unsafe { platform.controller().CoreWebView2() }.and_then(f);
        let _ = send.send(result.map_err(error));
    })
    .map_err(error)?;
    receive
        .recv_timeout(Duration::from_secs(8))
        .map_err(error)?
}

fn snapshot(app: &AppHandle, view: &Webview) -> Result<Value> {
    let result = cdp(view, "Page.captureScreenshot", json!({"format":"png"}))?;
    let data = result["data"].as_str().ok_or("Missing image data")?;
    let bytes = STANDARD.decode(data).map_err(error)?;
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") || bytes.len() < 24 {
        return Err("Invalid PNG".into());
    }
    let width = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
    let dir = match productivity::test_exports() {
        Some(dir) => dir,
        None => app.path().app_local_data_dir().map_err(error)?,
    };
    std::fs::create_dir_all(&dir).map_err(error)?;
    let path = dir.join(format!("{}.png", view.label()));
    std::fs::write(&path, bytes).map_err(error)?;
    Ok(json!({"file":path,"width":width,"height":height}))
}

#[derive(Clone, Copy, PartialEq)]
enum Profile {
    Personal,
    Work,
}

impl Profile {
    fn from_data(data: &Value) -> Result<Self> {
        match &data["profile"] {
            Value::Null => Ok(Self::Personal),
            Value::String(name) if name == "personal" => Ok(Self::Personal),
            Value::String(name) if name == "work" => Ok(Self::Work),
            _ => Err("Unknown browser profile".into()),
        }
    }
}

struct Libraries {
    personal: Library,
    work: Library,
    private: bool,
}

impl Libraries {
    fn for_profile(&self, profile: Profile) -> &Library {
        match profile {
            Profile::Personal => &self.personal,
            Profile::Work => &self.work,
        }
    }
}

fn apply_appearance(app: &AppHandle, mode: &str) -> Result<()> {
    let theme = match mode {
        "light" => Some(tauri::Theme::Light),
        "dark" => Some(tauri::Theme::Dark),
        "system" => None,
        _ => return Err("Choose Light, Dark, or System".into()),
    };
    app.get_window("main")
        .ok_or("Main window missing")?
        .set_theme(theme)
        .map_err(error)
}

fn launch_private() -> Result<Value> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(error)?
        .as_nanos();
    let directory =
        std::env::temp_dir().join(format!("teskify-private-{}-{now}", std::process::id()));
    std::fs::create_dir(&directory).map_err(error)?;
    let spawned = std::process::Command::new(std::env::current_exe().map_err(error)?)
        .arg("--private-window")
        .env("WEBVIEW2_USER_DATA_FOLDER", &directory)
        .env_remove("TESKIFY_PHASE0_SMOKE")
        .env_remove("TESKIFY_PHASE1_SMOKE")
        .env_remove("TESKIFY_BENCHMARK_DIR")
        .spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(e) => {
            let _ = std::fs::remove_dir(&directory);
            return Err(error(e));
        }
    };
    std::thread::spawn(move || {
        let _ = child.wait();
        remove_private_directory(&directory);
    });
    Ok(Value::Null)
}

fn remove_private_directory(directory: &std::path::Path) {
    if directory.parent() != Some(std::env::temp_dir().as_path())
        || !directory
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("teskify-private-"))
    {
        return;
    }
    for _ in 0..20 {
        if std::fs::remove_dir_all(directory).is_ok() || !directory.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn active_capture(tabs: &Tabs, token: u64) -> Result<&ScreenshotSession> {
    tabs.screenshot
        .as_ref()
        .filter(|session| session.capture.id == token && tabs.active == session.tab)
        .ok_or_else(|| "Screenshot preview has changed".into())
}

fn show_screenshot(app: &AppHandle, tabs: &mut Tabs, capture: screenshot::Capture) -> Result<()> {
    if !tabs.covered {
        if let Some(view) = tabs.active.as_deref().and_then(|id| app.get_webview(id)) {
            view.hide().map_err(error)?;
        }
    }
    tabs.screenshot = Some(ScreenshotSession {
        capture,
        tab: tabs.active.clone(),
        was_covered: tabs.covered,
    });
    tabs.covered = true;
    Ok(())
}

fn run(app: &AppHandle, action: &str, data: Value) -> Result<Value> {
    if action.starts_with("responsive-") && action != "responsive-exit-window" {
        return app.state::<responsive::Workspace>().run(app, action, data);
    }
    let libraries = app.state::<Libraries>();
    if libraries.private
        && matches!(
            action,
            "capture"
                | "capture-preview"
                | "capture-desktop"
                | "capture-copy"
                | "capture-save"
                | "capture-end"
                | "save-bug-report"
                | "export-bug-report"
                | "export-bug-reports"
                | "open-report-html"
                | "export-quick-note"
                | "bug-reports"
                | "bug-report"
                | "delete-bug-report"
                | "report-attachment"
                | "prepare-report-evidence"
                | "discard-report-evidence"
                | "save-structured-report"
                | "open-data-folder"
                | "preview-import"
                | "export-bookmarks"
                | "inspector-preview"
                | "qa-state"
                | "qa-responsive"
                | "qa-tester"
                | "qa-hard-reload"
                | "qa-user-agent"
                | "qa-cookies"
                | "qa-open-environment"
                | "qa-environments"
                | "qa-save-environment"
        )
    {
        return Err("This action is unavailable in a private window".into());
    }
    match action {
        "open-report-html" => {
            return libraries
                .for_profile(Profile::from_data(&data)?)
                .open_report_html();
        }
        "export-bug-report" => {
            let format = report_export::Format::parse(&data)?;
            let profile = Profile::from_data(&data)?;
            return libraries
                .for_profile(profile)
                .export_report(&data)?
                .choose_destination(app, format);
        }
        "export-bug-reports" => {
            let profile = Profile::from_data(&data)?;
            let library = libraries.for_profile(profile);
            if data["format"] == "html" {
                let Some(path) = report_export::choose_html_path(app)? else {
                    return Ok(Value::Null);
                };
                return library.export_html(&path, data["includeScreenshots"] == true);
            }
            let format = report_export::Format::parse(&data)?;
            return library.export_reports()?.choose_destination(app, format);
        }
        "save-structured-report" => {
            let profile = Profile::from_data(&data)?;
            let library = libraries.for_profile(profile);
            let Some(token) = data.get("evidenceToken").filter(|token| !token.is_null()) else {
                return library.action(action, &data);
            };
            let token = token.as_u64().ok_or("Invalid evidence session")?;
            let state = app.state::<Mutex<Tabs>>();
            let mut tabs = state.lock().map_err(error)?;
            let draft = tabs
                .report_evidence
                .as_ref()
                .filter(|draft| draft.matches(token, profile))
                .ok_or(
                    "Evidence session expired. Remove the captured context or reopen the composer.",
                )?;
            let source = tabs
                .active
                .as_deref()
                .filter(|id| *id == draft.tab)
                .ok_or("The source tab changed")?;
            let view = app.get_webview(source).ok_or("The source tab closed")?;
            let events = tabs
                .views
                .get(source)
                .ok_or("The source tab closed")?
                .clone();
            if view.url().map_err(error)? != draft.page {
                return Err(
                    "The source page changed. Remove the captured context or reopen the composer."
                        .into(),
                );
            }
            let events = events.lock().map_err(error)?;
            if events.navigation_generation != draft.generation || events.profile != Some(profile) {
                return Err(
                    "The source page changed. Remove the captured context or reopen the composer."
                        .into(),
                );
            }
            let saved = library.save_report_with_evidence(&data, draft.select(&data)?)?;
            tabs.report_evidence = None;
            return Ok(saved);
        }
        "discard-report-evidence" => {
            let profile = Profile::from_data(&data)?;
            let token = data["token"].as_u64().ok_or("Invalid evidence session")?;
            let state = app.state::<Mutex<Tabs>>();
            let mut tabs = state.lock().map_err(error)?;
            if tabs
                .report_evidence
                .as_ref()
                .is_some_and(|draft| draft.matches(token, profile))
            {
                tabs.report_evidence = None;
            }
            return Ok(Value::Null);
        }
        "capture-fixture-evidence"
            if std::env::var("TESKIFY_PHASE1_SMOKE").as_deref() == Ok("capture") =>
        {
            let dir = productivity::test_exports().ok_or("Missing capture test directory")?;
            return screenshot::fixture_evidence(&dir);
        }
        "capture-save" => {
            let token = data["handle"].as_u64().ok_or("Missing screenshot handle")?;
            let area: Option<screenshot::Area> =
                serde_json::from_value(data["area"].clone()).map_err(error)?;
            let tabs = app.state::<Mutex<Tabs>>();
            {
                let tabs = tabs.lock().map_err(error)?;
                let capture = &active_capture(&tabs, token)?.capture;
                if let Some(area) = area {
                    capture.validate(area)?;
                }
            }
            let name = if area.is_some() {
                "selected-area.png"
            } else {
                "screenshot.png"
            };
            let Some(path) = productivity::save_path(app, "PNG image", "png", name)? else {
                return Ok(Value::Null);
            };
            let tabs = tabs.lock().map_err(error)?;
            return active_capture(&tabs, token)?.capture.save(&path, area);
        }
        "capture-copy" => {
            let token = data["handle"].as_u64().ok_or("Missing screenshot handle")?;
            let area: Option<screenshot::Area> =
                serde_json::from_value(data["area"].clone()).map_err(error)?;
            let tabs = app.state::<Mutex<Tabs>>();
            let tabs = tabs.lock().map_err(error)?;
            let capture = &active_capture(&tabs, token)?.capture;
            let (bitmap, width, height) = capture.clipboard_bitmap(area)?;
            let window = app.get_window("main").ok_or("Missing browser window")?;
            let owner = window.hwnd().map_err(error)?;
            let verified = if std::env::var("TESKIFY_PHASE1_SMOKE").as_deref() == Ok("capture")
                && productivity::test_exports().is_some()
            {
                if capture.is_desktop() {
                    None
                } else {
                    screen::verify_fixture_copy(owner, &bitmap)?
                }
            } else {
                screen::copy(owner, &bitmap)?;
                None
            };
            return Ok(json!({"width":width,"height":height,"nativeFixtureRoundTrip":verified}));
        }
        "phase15-report" => {
            let mode = std::env::var("TESKIFY_PHASE1_SMOKE").map_err(error)?;
            if !matches!(mode.as_str(), "productivity" | "private")
                || productivity::test_exports().is_none()
            {
                return Err("Phase 1.5 evidence requires test mode".into());
            }
            let mut data = data;
            if mode == "productivity" {
                let directory =
                    productivity::test_exports().ok_or("Missing test output directory")?;
                let pdf_ok = std::fs::read(directory.join("page.pdf"))
                    .is_ok_and(|content| content.starts_with(b"%PDF-") && content.len() > 1024);
                let html_ok = std::fs::read_to_string(directory.join("teskify-bookmarks.html"))
                    .is_ok_and(|content| {
                        content.contains("Smoke &amp; Unicode é")
                            && !content.contains("javascript:")
                    });
                let library = directory.join("library");
                let secrets_absent = [
                    library.join("browser.sqlite3"),
                    library.join("work/browser.sqlite3"),
                ]
                .iter()
                .all(|file| {
                    std::fs::read(file).is_ok_and(|bytes| {
                        !bytes
                            .windows(b"fixture-hidden".len())
                            .any(|window| window == b"fixture-hidden")
                    })
                });
                data["pdfFileVerified"] = json!(pdf_ok);
                data["bookmarkExportVerified"] = json!(html_ok);
                data["inspectorSecretsAbsentFromAppStorage"] = json!(secrets_absent);
                data["passed"] =
                    json!(data["passed"] == true && pdf_ok && html_ok && secrets_absent);
            }
            let directory = app.path().app_local_data_dir().map_err(error)?;
            std::fs::create_dir_all(&directory).map_err(error)?;
            std::fs::write(
                directory.join(format!("phase-1-5-{mode}.json")),
                serde_json::to_vec_pretty(&data).map_err(error)?,
            )
            .map_err(error)?;
            return Ok(Value::Null);
        }
        "private-window" => return launch_private(),
        "about" => return productivity::about(app),
        "resource-usage" => return app.state::<productivity::ResourceSampler>().sample(app),
        "open-data-folder" => {
            return productivity::show_in_explorer(
                &app.path().app_local_data_dir().map_err(error)?,
                false,
            )
        }
        "downloads" | "cancel-download" | "open-download-location" => {
            return downloads::action(app, Profile::from_data(&data)?, action, &data)
        }
        "preview-import" | "commit-import" | "cancel-import" | "export-bookmarks" => {
            return libraries
                .for_profile(Profile::from_data(&data)?)
                .file_action(app, action, &data)
        }
        _ => {}
    }
    if matches!(
        action,
        "resource-sample" | "resource-result" | "resource-ack"
    ) {
        let dir = std::env::var_os("TESKIFY_BENCHMARK_DIR").ok_or("Benchmark mode required")?;
        let dir = std::path::PathBuf::from(dir);
        if action == "resource-ack" {
            let marker = std::fs::read_to_string(dir.join("ack")).unwrap_or_default();
            return Ok(json!(marker.trim()));
        }
        let mut output = data;
        if action == "resource-sample" {
            output["pids"] = json!(benchmark_processes(app)?);
            output["activeViews"] = json!(app
                .state::<Mutex<Tabs>>()
                .lock()
                .map_err(error)?
                .views
                .len());
        }
        let name = if action == "resource-sample" {
            "checkpoint.json"
        } else {
            "result.json"
        };
        std::fs::write(
            dir.join(name),
            serde_json::to_vec_pretty(&output).map_err(error)?,
        )
        .map_err(error)?;
        return Ok(Value::Null);
    }
    if action == "window-action" {
        let window = app.get_window("main").ok_or("Main window missing")?;
        match data["operation"].as_str() {
            Some("minimize") => window.minimize(),
            Some("maximize") if window.is_maximized().map_err(error)? => window.unmaximize(),
            Some("maximize") => window.maximize(),
            Some("fullscreen") => window.set_fullscreen(!window.is_fullscreen().map_err(error)?),
            Some("exit-fullscreen") => window.set_fullscreen(false),
            Some("fullscreen-state") => return Ok(json!(window.is_fullscreen().map_err(error)?)),
            Some("close") => window.close(),
            _ => return Err("Unknown window action".into()),
        }
        .map_err(error)?;
        return Ok(Value::Null);
    }
    if matches!(action, "appearance" | "save-appearance") {
        let libraries = app.state::<Libraries>();
        if action == "appearance" {
            return Ok(json!({"mode":libraries.personal.appearance()?}));
        }
        let previous = libraries.personal.appearance()?;
        let mode = data["mode"]
            .as_str()
            .ok_or("Choose Light, Dark, or System")?;
        apply_appearance(app, mode)?;
        if let Err(err) = libraries.personal.save_appearance(mode) {
            let _ = apply_appearance(app, &previous);
            return Err(err);
        }
        return Ok(Value::Null);
    }
    if matches!(
        action,
        "bookmarks"
            | "history"
            | "save-bookmark"
            | "delete-bookmark"
            | "delete-visit"
            | "settings"
            | "save-settings"
            | "clear-history"
            | "reset-preferences"
            | "qa-environments"
            | "qa-save-environment"
            | "bug-reports"
            | "bug-report"
            | "delete-bug-report"
            | "report-attachment"
    ) {
        return app
            .state::<Libraries>()
            .for_profile(Profile::from_data(&data)?)
            .action(action, &data);
    }
    if action == "pending-windows" {
        let pending = app.state::<PendingWindows>();
        let mut queue = pending.0.lock().map_err(error)?;
        let items = queue
            .drain(..)
            .map(|item| {
                json!({
                    "source": item.source,
                    "url": item.url,
                    "profile": match item.profile {
                        Profile::Personal => "personal",
                        Profile::Work => "work",
                    }
                })
            })
            .collect::<Vec<_>>();
        return Ok(json!(items));
    }
    let state = app.state::<Mutex<Tabs>>();
    let mut tabs = state.lock().map_err(error)?;
    if tabs.responsive {
        if matches!(action, "layout" | "menu-cutout") {
            return Ok(Value::Null);
        }
        if matches!(
            action,
            "open"
                | "switch"
                | "close"
                | "unload-tab"
                | "surface"
                | "navigate"
                | "reload"
                | "back"
                | "forward"
                | "stop"
                | "capture"
                | "capture-preview"
                | "capture-desktop"
                | "prepare-report-evidence"
                | "save-bug-report"
                | "export-quick-note"
                | "qa-responsive"
                | "qa-tester"
                | "qa-user-agent"
                | "qa-cookies"
                | "qa-hard-reload"
                | "qa-open-environment"
        ) {
            return Err("Return to the browser tab first".into());
        }
    }
    if tabs.screenshot.is_some()
        && matches!(
            action,
            "open"
                | "switch"
                | "close"
                | "surface"
                | "navigate"
                | "reload"
                | "back"
                | "forward"
                | "stop"
                | "zoom"
                | "capture"
                | "capture-preview"
                | "capture-desktop"
                | "prepare-report-evidence"
        )
    {
        return Err("Close the screenshot preview first".into());
    }
    let id = data["id"]
        .as_str()
        .or(tabs.active.as_deref())
        .unwrap_or("")
        .to_owned();
    let view = app
        .get_webview(&id)
        .filter(|_| tabs.views.contains_key(&id));
    match action {
        "qa-state" | "qa-responsive" | "qa-tester" | "qa-hard-reload" | "qa-user-agent"
        | "qa-cookies" => {
            if tabs.active.as_deref() != Some(&id) || tabs.covered {
                return Err("Select the target website tab first".into());
            }
            let view = view.ok_or("Open a website first")?;
            let events = tabs.views[&id].clone();
            let tools = events.lock().map_err(error)?.tools.clone();
            drop(tabs);
            let mut tools = tools.lock().map_err(error)?;
            {
                let tabs = state.lock().map_err(error)?;
                if tabs.active.as_deref() != Some(&id) || tabs.covered {
                    return Err("Select the target website tab first".into());
                }
            }
            if action == "qa-cookies" {
                qa_cookies::run(app, &view, &events, &data)
            } else {
                tools.apply(&view, action, &data)
            }
        }
        "qa-open-environment" => {
            let profile = Profile::from_data(&data)?;
            if tabs.active.as_deref() != Some(&id)
                || tabs.covered
                || tabs.views.get(&id).is_none_or(|entry| {
                    entry.lock().ok().and_then(|entry| entry.profile) != Some(profile)
                })
            {
                return Err("Select a tab from the chosen profile first".into());
            }
            let name = tab_tools::environment_name(&data["name"])?;
            let all = libraries
                .for_profile(profile)
                .action("qa-environments", &data)?;
            let destination = all[name].as_str().ok_or("Save an environment URL first")?;
            if name == "production" && data["confirmUrl"].as_str() != Some(destination) {
                return Err("Confirm the saved Production URL before navigating".into());
            }
            view.ok_or("Open a website first")?
                .navigate(tab_tools::environment_url(destination)?)
                .map_err(error)?;
            Ok(Value::Null)
        }
        "status" => Ok(
            json!({"trusted":true,"smoke":std::env::var_os("TESKIFY_PHASE0_SMOKE").is_some(),"browserSmoke":std::env::var("TESKIFY_PHASE1_SMOKE").ok(),"resourceSmoke":std::env::var_os("TESKIFY_BENCHMARK_DIR").is_some(),"privateWindow":libraries.private}),
        ),
        "open" => {
            let profile = Profile::from_data(&data)?;
            let url = data["url"]
                .as_str()
                .ok_or("URL required")?
                .parse::<Url>()
                .map_err(error)?;
            if !permitted(&url) {
                return Err("Use an allowed HTTP or HTTPS address".into());
            }
            let label = format!("tab-{}", tabs.next);
            tabs.next += 1;
            let events = Arc::new(Mutex::new(TabEvents {
                profile: Some(profile),
                protected: data["protect"].as_bool() == Some(true),
                ..Default::default()
            }));
            let lifecycle = Arc::downgrade(&events);
            let window = app.get_window("main").ok_or("Main window missing")?;
            let (position, size) = tabs
                .bounds
                .as_ref()
                .map(|b| (b.position, b.size))
                .unwrap_or_else(|| {
                    (
                        LogicalPosition::new(8.0, 175.0).into(),
                        LogicalSize::new(640.0, 425.0).into(),
                    )
                });
            let popup_app = app.clone();
            let popup_label = label.clone();
            let builder =
                WebviewBuilder::new(&label, WebviewUrl::External("about:blank".parse().unwrap()))
                    .on_navigation(|url| url.as_str() == "about:blank" || permitted(url))
                    .on_new_window(move |url, _| {
                        queue_popup(&popup_app, &popup_label, profile, url.as_str());
                        NewWindowResponse::Deny
                    })
                    .on_page_load(move |_, event| {
                        if let Some(events) = lifecycle.upgrade() {
                            record(
                                &events,
                                json!({
                                    "event": format!("page:{:?}",event.event()),
                                    "https": event.url().scheme() == "https"
                                }),
                            );
                        }
                    });
            let builder = if libraries.private {
                builder.incognito(true)
            } else {
                match (std::env::var_os("TESKIFY_PHASE1_SMOKE").is_some(), profile) {
                    (true, Profile::Personal) => builder.profile_identifier(*b"tesk-test-p-0001"),
                    (true, Profile::Work) => builder.profile_identifier(*b"tesk-test-w-0001"),
                    (false, Profile::Work) => builder.profile_identifier(*b"tesk-work-v1-001"),
                    (false, Profile::Personal) => builder,
                }
            };
            let child = window.add_child(builder, position, size).map_err(error)?;
            if libraries.private && !productivity::is_private(&child).unwrap_or(false) {
                let _ = child.close();
                return Err("WebView2 did not open the tab in InPrivate mode".into());
            }
            if let Err(e) = subscribe(&child, events.clone(), app.clone(), profile)
                .and_then(|()| child.navigate(url).map_err(error))
            {
                let _ = child.close();
                return Err(e);
            }
            if let Some(previous) = tabs.active.as_deref().and_then(|id| app.get_webview(id)) {
                productivity::close_find(&previous);
                if let Err(e) = previous.hide() {
                    let _ = child.close();
                    return Err(error(e));
                }
            }
            if tabs.covered {
                if let Err(e) = child.hide() {
                    let _ = child.close();
                    return Err(error(e));
                }
            }
            tabs.views.insert(label.clone(), events);
            tabs.active = Some(label.clone());
            Ok(json!(label))
        }
        "switch" => {
            let child = view.ok_or("Unknown tab")?;
            resume_tab_view(&child, &tabs.views[&id])?;
            if data["protect"].as_bool() == Some(true) {
                tabs.views[&id].lock().map_err(error)?.protected = true;
            }
            if let Some(previous) = tabs
                .active
                .as_deref()
                .filter(|previous| *previous != id)
                .and_then(|id| app.get_webview(id))
            {
                productivity::close_find(&previous);
                previous.hide().map_err(error)?;
                if !tabs.covered {
                    if let Err(e) = child.show() {
                        let _ = previous.show();
                        return Err(error(e));
                    }
                }
            }
            tabs.active = Some(id);
            Ok(Value::Null)
        }
        "protect-tab" => {
            view.ok_or("Unknown tab")?;
            let protected = data["protected"]
                .as_bool()
                .ok_or("Invalid protection status")?;
            tabs.views[&id].lock().map_err(error)?.protected = protected;
            Ok(Value::Null)
        }
        "sleep-tab" | "unload-tab" | "close" => {
            let view = view.ok_or("Unknown tab")?;
            if action != "close" {
                let event = tabs.views[&id].lock().map_err(error)?;
                let busy = event
                    .navigation
                    .as_ref()
                    .is_none_or(|nav| nav["event"] == "navigation:starting");
                let testing = event
                    .tools
                    .try_lock()
                    .map_or(true, |tools| tools.protected());
                if tabs.active.as_deref() == Some(&id) || event.protected || testing || busy || event.sleep_pending.is_some() {
                    return Ok(json!({"changed":false}));
                }
                if event.sleeping && action == "sleep-tab" {
                    return Ok(json!({"changed":false}));
                }
                drop(event);
            }
            if action == "sleep-tab" {
                let events = tabs.views[&id].clone();
                events.lock().map_err(error)?.sleep_pending = Some(false);
                drop(tabs);
                let result = (|| {
                    let url = view.url().map_err(error)?;
                    if data["testSlowSleep"] == true
                        && std::env::var("TESKIFY_PHASE1_SMOKE").as_deref() == Ok("productivity")
                        && productivity::test_exports().is_some()
                        && fixture(&url)
                    {
                        std::thread::sleep(Duration::from_millis(900));
                    }
                    let origin = url.origin().ascii_serialization();
                    let excepted = data["exceptions"].as_array().is_some_and(|list| {
                        list.iter().any(|item| item.as_str() == Some(&origin))
                    });
                    if excepted || productivity::playing_audio(&view).unwrap_or(true)
                        || downloads::action(app, Profile::Personal, "download-active", &json!({"id":id}))?.as_bool() == Some(true)
                    {
                        return Ok(false);
                    }
                    if events.lock().map_err(error)?.sleep_pending != Some(false) {
                        return Ok(false);
                    }
                    productivity::sleep(&view)
                })();
                let tabs = state.lock().map_err(error)?;
                let eligible = {
                    let mut events = events.lock().map_err(error)?;
                    let cancelled = events.sleep_pending.take() == Some(true);
                    let testing = events.tools.try_lock().map_or(true, |tools| tools.protected());
                    !cancelled && tabs.active.as_deref() != Some(&id) && !events.protected && !testing
                };
                let suspended = result?;
                if suspended && !tabs.views.contains_key(&id) {
                    return Ok(json!({"changed":false}));
                }
                if suspended && !eligible {
                    productivity::resume(&view)?;
                }
                let sleeping = suspended && eligible;
                events.lock().map_err(error)?.sleeping = sleeping;
                return Ok(json!({"changed":sleeping}));
            }
            if action == "unload-tab" {
                let origin = view.url().map_err(error)?.origin().ascii_serialization();
                if data["exceptions"]
                    .as_array()
                    .is_some_and(|list| list.iter().any(|item| item.as_str() == Some(&origin)))
                    || productivity::playing_audio(&view).unwrap_or(true)
                {
                    return Ok(json!({"changed":false}));
                }
            }
            if downloads::action(app, Profile::Personal, "download-active", &json!({"id":id}))?
                .as_bool()
                == Some(true)
            {
                if action != "close" {
                    return Ok(json!({"changed":false}));
                }
                return Err(
                    "This tab is downloading a file. Finish or cancel it before closing the tab."
                        .into(),
                );
            }
            let hwnd = if std::env::var_os("TESKIFY_BENCHMARK_DIR").is_some() {
                Some(child_hwnd(&view)?)
            } else {
                None
            };
            let weak = Arc::downgrade(&tabs.views[&id]);
            let cleanup = remove_listeners(&view, &tabs.views[&id]);
            view.close().map_err(error)?;
            tabs.views.remove(&id);
            let destroyed = hwnd
                .map(|hwnd| was_window_destroyed(app, hwnd))
                .transpose()?;
            if tabs.active.as_deref() == Some(&id) {
                tabs.active = None;
                if let Some(next) = tabs.views.keys().min().cloned() {
                    if !tabs.covered {
                        let fallback = app.get_webview(&next).ok_or("Fallback tab missing")?;
                        resume_tab_view(&fallback, &tabs.views[&next])?;
                        fallback.show().map_err(error)?;
                    }
                    tabs.active = Some(next);
                }
            }
            if let Err(ref err) = cleanup {
                eprintln!("Could not detach tab listeners: {err}");
            }
            let (removed, total) = cleanup.unwrap_or_default();
            Ok(json!({
                "active":tabs.active,"closed":app.get_webview(&id).is_none(),"changed":true,
                "listenersRemoved":removed,"listenerCount":total,"stateReleased":weak.upgrade().is_none(),"nativeWindowDestroyed":destroyed
            }))
        }
        "resume-tab" => {
            let view = view.ok_or("Unknown tab")?;
            resume_tab_view(&view, &tabs.views[&id])?;
            Ok(Value::Null)
        }
        "zoom" | "print" | "save-pdf" | "find" | "clear-site" | "clear-profile-data"
        | "site-permission" => {
            let view = view.ok_or("Open a website first")?;
            if tabs.active.as_deref() != Some(&id) {
                return Err("Select the target tab first".into());
            }
            if matches!(
                action,
                "clear-profile-data" | "site-permission" | "clear-site"
            ) && tabs.views[&id].lock().map_err(error)?.profile
                != Some(Profile::from_data(&data)?)
            {
                return Err("Select a website in the chosen profile first".into());
            }
            match action {
                "zoom" => view
                    .set_zoom(
                        data["factor"]
                            .as_f64()
                            .filter(|zoom| (0.5..=2.0).contains(zoom))
                            .ok_or("Zoom must be between 50% and 200%")?,
                    )
                    .map_err(error)?,
                "print" => productivity::print(&view)?,
                "find" => return productivity::find(&view, &data),
                "save-pdf" => return productivity::save_pdf(&view, app),
                "clear-site" => {
                    return productivity::clear_current_storage(&view, data["origin"].as_str())
                }
                "clear-profile-data" => {
                    productivity::clear_profile(&view, data["kind"].as_str().unwrap_or(""))?
                }
                _ => return productivity::permissions(&view, &data),
            }
            Ok(Value::Null)
        }
        "menu-cutout" => {
            if data["bounds"].is_null() {
                if let Some(view) = view {
                    set_menu_cutout(&view, None)?;
                }
            } else if tabs.active.as_deref() == Some(&id) && !tabs.covered {
                let bounds: [i32; 4] =
                    serde_json::from_value(data["bounds"].clone()).map_err(error)?;
                if !bounds.iter().all(|point| (-20000..=20000).contains(point))
                    || bounds[2] <= bounds[0]
                    || bounds[3] <= bounds[1]
                {
                    return Err("Invalid menu bounds".into());
                }
                set_menu_cutout(&view.ok_or("Unknown tab")?, Some(bounds))?;
            }
            Ok(Value::Null)
        }
        "surface" => {
            let covered = data["covered"].as_bool().ok_or("Missing cover state")?;
            if let Some(current) = tabs.active.as_deref().and_then(|id| app.get_webview(id)) {
                if covered {
                    current.hide()
                } else {
                    current.show()
                }
                .map_err(error)?;
            }
            tabs.covered = covered;
            if !covered { tabs.report_evidence=None; }
            Ok(Value::Null)
        }
        "layout" => {
            let x = data["x"]
                .as_u64()
                .filter(|n| *n <= 20000)
                .ok_or("Invalid left edge")?;
            let y = data["y"]
                .as_u64()
                .filter(|n| *n <= 20000)
                .ok_or("Invalid top edge")?;
            let width = data["width"]
                .as_u64()
                .filter(|n| (1..=20000).contains(n))
                .ok_or("Invalid width")?;
            let height = data["height"]
                .as_u64()
                .filter(|n| (1..=20000).contains(n))
                .ok_or("Invalid height")?;
            let bounds = Rect {
                position: LogicalPosition::new(x as f64, y as f64).into(),
                size: LogicalSize::new(width as f64, height as f64).into(),
            };
            for id in tabs.views.keys() {
                if let Some(view) = app.get_webview(id) {
                    view.set_bounds(bounds.clone()).map_err(error)?;
                }
            }
            tabs.bounds = Some(bounds);
            Ok(Value::Null)
        }
        "placement" => {
            let view = view.ok_or("Unknown tab")?;
            let scale = view.window().scale_factor().map_err(error)?;
            let point = view.position().map_err(error)?.to_logical::<f64>(scale);
            let size = view.size().map_err(error)?.to_logical::<f64>(scale);
            Ok(json!({"x":point.x,"y":point.y,"width":size.width,"height":size.height}))
        }
        "navigate" => {
            let url = data["url"]
                .as_str()
                .ok_or("Address required")?
                .parse::<Url>()
                .map_err(error)?;
            if !permitted(&url) {
                return Err("Use an allowed HTTP or HTTPS address".into());
            }
            view.ok_or("Unknown tab")?.navigate(url).map_err(error)?;
            Ok(Value::Null)
        }
        "back" | "forward" | "reload" | "stop" => {
            let action = action.to_owned();
            with_core(&view.ok_or("Unknown tab")?, move |core| unsafe {
                match action.as_str() {
                    "back" => core.GoBack(),
                    "forward" => core.GoForward(),
                    "reload" => core.Reload(),
                    _ => core.Stop(),
                }
            })?;
            Ok(Value::Null)
        }
        "page" => {
            let view = view.ok_or("Unknown tab")?;
            let (nav, favicon, epoch) = {
                let state = tabs.views[&id].lock().map_err(error)?;
                (
                    state.navigation.clone(),
                    state.favicon.clone(),
                    state.icon_generation,
                )
            };
            let (url, title, back, forward) = with_core(&view, |core| unsafe {
                let (url, title) = page_identity(&core)?;
                let (mut back, mut forward) = (Default::default(), Default::default());
                core.CanGoBack(&mut back)?;
                core.CanGoForward(&mut forward)?;
                Ok((url, title, back.as_bool(), forward.as_bool()))
            })?;
            let loading = nav
                .as_ref()
                .is_some_and(|e| e["event"] == "navigation:starting");
            let fault = nav
                .filter(|e| e["success"] == false && e["errorStatus"] != 14)
                .and_then(|e| e["errorStatus"].as_i64());
            Ok(
                json!({"url":url,"title":title,"back":back,"forward":forward,"loading":loading,"fault":fault,"favicon":favicon,"epoch":epoch}),
            )
        }
        "events" => {
            let events = tabs.views.get(&id).ok_or("Unknown tab")?;
            Ok(events.lock().map_err(error)?.inspector.legacy_snapshot())
        }
        "inspector-batch" => {
            let events = tabs.views.get(&id).ok_or("Unknown tab")?;
            let cursors = data
                .get("cursors")
                .cloned()
                .map(serde_json::from_value)
                .transpose()
                .map_err(error)?
                .unwrap_or_default();
            let state = events.lock().map_err(error)?;
            let mut batch = state.inspector.batch(cursors);
            batch["preserve"] =
                json!({"network":state.preserve_network,"console":state.preserve_console});
            Ok(batch)
        }
        "inspector-preserve" => {
            let mut entry = tabs
                .views
                .get(&id)
                .ok_or("Unknown tab")?
                .lock()
                .map_err(error)?;
            let enabled = data["enabled"]
                .as_bool()
                .ok_or("Invalid preserve setting")?;
            match data["domain"].as_str() {
                Some("network") => entry.preserve_network = enabled,
                Some("console") => entry.preserve_console = enabled,
                _ => return Err("Invalid Inspector log".into()),
            }
            Ok(Value::Null)
        }
        "inspector-preview" => {
            if tabs.active.as_deref() != Some(&id) {
                return Err("Select the request’s tab".into());
            }
            let view = view.ok_or("Unknown tab")?;
            let events = tabs.views.get(&id).ok_or("Unknown tab")?.clone();
            let key = data["key"].as_u64().ok_or("Invalid request key")?;
            let body = match data["kind"].as_str() {
                Some("response") => true,
                Some("payload") => false,
                _ => return Err("Invalid preview kind".into()),
            };
            drop(tabs);
            let preview = qa_capture::preview(&view, &events, key, body)?;
            if state.lock().map_err(error)?.active.as_deref() != Some(&id) {
                return Err("Select the request’s tab".into());
            }
            Ok(preview)
        }
        "clear-events" => {
            let events = tabs.views.get(&id).ok_or("Unknown tab")?;
            let domain = data
                .get("domain")
                .map(|value| value.as_str().ok_or("Invalid Inspector log"))
                .transpose()?;
            let mut state = events.lock().map_err(error)?;
            state.inspector.clear(domain)?;
            if domain != Some("console") {
                state.capture.clear();
            }
            Ok(Value::Null)
        }
        "save-bug-report" => {
            let title = data["title"].as_str().unwrap_or("").trim();
            if title.is_empty() || title.chars().count() > 160 {
                return Err("Enter a title of 1–160 characters".into());
            }
            let notes = data["notes"]
                .as_str()
                .unwrap_or("")
                .chars()
                .take(8000)
                .collect::<String>();
            let source = view.ok_or("Open a page first")?.url().map_err(error)?;
            let mut url = source;
            url.set_query(None);
            url.set_fragment(None);
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(error)?
                .as_millis();
            let root = app.path().app_local_data_dir().map_err(error)?;
            let dir = if let Some(benchmark) = std::env::var_os("TESKIFY_BENCHMARK_DIR") {
                std::path::PathBuf::from(benchmark).join("library")
            } else if std::env::var_os("TESKIFY_PHASE1_SMOKE").is_some() {
                root.join("phase-1-test").join("reports")
            } else {
                root.join("reports")
            };
            std::fs::create_dir_all(&dir).map_err(error)?;
            let path = dir.join(format!("teskify-{now}.json"));
            let report = json!({"title":title,"notes":notes,"page":url,"createdAtUnixMs":now});
            std::fs::write(&path, serde_json::to_vec_pretty(&report).map_err(error)?)
                .map_err(error)?;
            Ok(json!({"file":path}))
        }
        "export-quick-note" => {
            if tabs.active.as_deref()!=Some(&id) || tabs.covered {
                return Err("Select the visible website tab first".into());
            }
            let page=view.ok_or("Open a website before exporting a note")?.url().map_err(error)?;
            if !permitted(&page) {return Err("Open an HTTP or HTTPS website first".into());}
            drop(tabs);
            let format=report_export::Format::parse(&data)?;
            report_export::Export::quick_note(&data,page.as_str())?.choose_destination(app,format)
        }
        "resize" => {
            let width = data["width"]
                .as_u64()
                .filter(|n| (200..=900).contains(n))
                .ok_or("Width 200-900")?;
            let height = data["height"]
                .as_u64()
                .filter(|n| (200..=550).contains(n))
                .ok_or("Height 200-550")?;
            view.ok_or("Unknown tab")?
                .set_size(LogicalSize::new(width as f64, height as f64))
                .map_err(error)?;
            Ok(Value::Null)
        }
        "measure" => Ok(cdp(
            &view.ok_or("Unknown tab")?,
            "Runtime.evaluate",
            json!({
                "expression":"({ width: innerWidth, height: innerHeight, dpr: devicePixelRatio, touch:navigator.maxTouchPoints, landscape:matchMedia('(orientation:landscape)').matches, screenWidth:screen.width })",
                "returnByValue":true
            }),
        )?["result"]["value"]
            .clone()),
        "qa-fixture" => {
            if std::env::var("TESKIFY_PHASE1_SMOKE").as_deref() != Ok("productivity") || productivity::test_exports().is_none() {
                return Err("Fixture action requires the isolated productivity test".into());
            }
            let view = view.ok_or("Unknown tab")?;
            if !fixture(&view.url().map_err(error)?) { return Err("Test only allowed on fixture".into()); }
            drop(tabs);
            if data["operation"] == "scaled-click" {
                if view.url().map_err(error)?.path() != "/qa-tools" {
                    return Err("Test only allowed on the QA tools page".into());
                }
                return fixture_click(&view);
            }
            let expression = match data["operation"].as_str() {
                Some("cache") => "fetch('/qa-tool-cache').then(response=>response.json()).catch(()=>null)",
                Some("agent") => "fetch('/qa-tool-agent',{cache:'no-store'}).then(response=>response.json()).then(server=>({server,nav:navigator.userAgent}))",
                Some("document") => "window.qaDocumentRun",
                Some("worker") => "window.qaWorker ? window.qaWorker() : null",
                _ => return Err("Unknown fixture operation".into()),
            };
            Ok(cdp(&view, "Runtime.evaluate", json!({"expression":expression,"returnByValue":true,"awaitPromise":true}))?["result"]["value"].clone())
        }
        "inspector-fixture-load" => {
            if std::env::var("TESKIFY_PHASE1_SMOKE").as_deref() != Ok("inspector") || productivity::test_exports().is_none() {
                return Err("Inspector load is available only in its isolated benchmark".into());
            }
            let view = view.ok_or("Unknown tab")?;
            if view.url().map_err(error)?.as_str() != "http://127.0.0.1:4317/qa-perf" {
                return Err("Open the Inspector benchmark fixture first".into());
            }
            drop(tabs);
            let expression=match data["operation"].as_str() {
                Some("steady")=>"window.startPerfMarkers(); void 0",
                Some("burst")=>"window.startPerfBurst(); void 0",
                _=>return Err("Unknown Inspector benchmark operation".into()),
            };
            let result = cdp(&view,"Runtime.evaluate",json!({"expression":expression}))?;
            if result.get("exceptionDetails").is_some() {
                return Err("Inspector fixture could not start its workload".into());
            }
            Ok(Value::Null)
        }
        "visibility" => {
            let (send, receive) = mpsc::channel();
            view.ok_or("Unknown tab")?
                .with_webview(move |platform| {
                    let mut visible = Default::default();
                    let result = unsafe { platform.controller().IsVisible(&mut visible) };
                    let _ = send.send(result.map(|()| visible.as_bool()).map_err(error));
                })
                .map_err(error)?;
            Ok(json!(receive
                .recv_timeout(Duration::from_secs(8))
                .map_err(error)??))
        }
        "capture" => {
            if tabs.active.as_deref() != Some(&id) {
                return Err("Select tab before capture".into());
            }
            snapshot(app, &view.ok_or("Unknown tab")?)
        }
        "capture-preview" => {
            if tabs.active.as_deref() != Some(&id) || tabs.covered {
                return Err("Select the visible website tab first".into());
            }
            let view = view.ok_or("Open a website first")?;
            let url = view.url().map_err(error)?;
            if !permitted(&url) { return Err("Open a website before capturing".into()); }
            let events = tabs.views[&id].clone();
            let generation = {
                let state = events.lock().map_err(error)?;
                if state.navigation.as_ref().is_none_or(|event| event["success"] != true) {
                    return Err("Wait for the page to finish loading".into());
                }
                state.navigation_generation
            };
            let (capture, preview) = screenshot::Capture::take_page(&view)?;
            if view.url().map_err(error)? != url || events.lock().map_err(error)?.navigation_generation != generation {
                return Err("The page changed during capture. Try again.".into());
            }
            show_screenshot(app,&mut tabs,capture)?;
            Ok(preview)
        }
        "prepare-report-evidence" => {
            if tabs.active.as_deref()!=Some(&id) || tabs.covered {
                return Err("Select the visible website tab first".into());
            }
            let view=view.ok_or("Open a website before collecting evidence")?;
            let profile=Profile::from_data(&data)?;
            let (draft, response)=report_evidence::Draft::prepare(app,&view,&tabs.views[&id],profile,data["screenshot"]==true)?;
            tabs.report_evidence=Some(draft);
            Ok(response)
        }
        "capture-desktop" => {
            let (capture, preview) = screenshot::Capture::take_desktop()?;
            show_screenshot(app,&mut tabs,capture)?;
            Ok(preview)
        }
        "capture-end" => {
            let token = data["handle"].as_u64().ok_or("Missing screenshot handle")?;
            let session = active_capture(&tabs, token)?;
            if !session.was_covered {
                if let Some(view) = session.tab.as_deref().and_then(|id| app.get_webview(id)) { view.show().map_err(error)?; }
            }
            tabs.covered = session.was_covered;
            tabs.screenshot = None;
            Ok(Value::Null)
        }
        "popup-fixture" => {
            if !matches!(
                std::env::var("TESKIFY_PHASE1_SMOKE").as_deref(),
                Ok("write" | "read")
            ) {
                return Err("Popup fixture requires the isolated browser smoke".into());
            }
            let view = view.ok_or("Unknown tab")?;
            if view.url().map_err(error)?.path() != "/popup" {
                return Err("Open the popup fixture first".into());
            }
            drop(tabs);
            fixture_click_scaled(&view, 1.0, 140.0, 128.0)
        }
        "isolation" => {
            let view = view.ok_or("Unknown tab")?;
            if !fixture(&view.url().map_err(error)?) {
                return Err("Test only allowed on fixture".into());
            }
            let result = cdp(
                &view,
                "Runtime.evaluate",
                json!({
                    "expression":"(async () => { if (!window.__TAURI_INTERNALS__?.invoke) return 'bridge-absent'; try { await window.__TAURI_INTERNALS__.invoke('probe', {action:'status',data:{}}); return 'unexpected-success'; } catch { return 'denied'; } })()",
                    "returnByValue":true,"awaitPromise":true
                }),
            )?;
            Ok(result["result"]["value"].clone())
        }
        "report" => {
            let dir = app.path().app_local_data_dir().map_err(error)?;
            std::fs::create_dir_all(&dir).map_err(error)?;
            let filename = match std::env::var("TESKIFY_PHASE1_SMOKE").as_deref() {
                Ok("write") => "phase-1-write.json",
                Ok("read") => "phase-1-read.json",
                Ok("responsive") => "phase-2f-responsive.json",
                Ok("capture") => "phase-2i-capture.json",
                Ok("inspector") => "phase-2j-inspector.json",
                _ => "phase-0-smoke.json",
            };
            let path = dir.join(filename);
            std::fs::write(&path, serde_json::to_vec_pretty(&data).map_err(error)?)
                .map_err(error)?;
            Ok(json!(path))
        }
        _ => Err("Unknown probe action".into()),
    }
}

fn fixture_click(view: &Webview) -> Result<Value> {
    fixture_click_scaled(view, 0.55, 140.0, 120.0)
}

fn fixture_click_scaled(view: &Webview, scale: f64, css_x: f64, css_y: f64) -> Result<Value> {
    use windows::Win32::{
        Foundation::{LPARAM, WPARAM},
        UI::WindowsAndMessaging::{
            EnumChildWindows, GetClassNameW, PostMessageW, WM_LBUTTONDOWN, WM_LBUTTONUP,
            WM_MOUSEMOVE,
        },
    };
    unsafe extern "system" fn find_widget(hwnd: HWND, result: LPARAM) -> windows_core::BOOL {
        let mut name = [0_u16; 64];
        let length = unsafe { GetClassNameW(hwnd, &mut name) }.max(0) as usize;
        if String::from_utf16_lossy(&name[..length]) == "Chrome_RenderWidgetHostHWND" {
            unsafe { *(result.0 as *mut HWND) = hwnd };
            return false.into();
        }
        true.into()
    }
    let dpi = view.window().scale_factor().map_err(error)?;
    let parent = HWND(child_hwnd(view)? as _);
    let mut target = HWND::default();
    unsafe {
        let _ = EnumChildWindows(
            Some(parent),
            Some(find_widget),
            LPARAM(&mut target as *mut HWND as isize),
        );
    };
    if target.is_invalid() {
        return Err("Fixture input widget was not found".into());
    }
    let x = (css_x * scale * dpi).round() as isize;
    let y = (css_y * scale * dpi).round() as isize;
    let point = LPARAM((y << 16) | x);
    for (message, flags) in [(WM_MOUSEMOVE, 0), (WM_LBUTTONDOWN, 1), (WM_LBUTTONUP, 0)] {
        unsafe { PostMessageW(Some(target), message, WPARAM(flags), point) }.map_err(error)?;
    }
    Ok(Value::Null)
}

#[tauri::command]
async fn probe(webview: Webview, app: AppHandle, action: String, data: Value) -> Result<Value> {
    if webview.label() != "main" {
        return Err("Trusted UI only".into());
    }
    tauri::async_runtime::spawn_blocking(move || run(&app, &action, data))
        .await
        .map_err(error)?
}

fn main() {
    #[cfg(feature = "phase2-spike")]
    let spike_root = phase2_spike::root().expect("Phase 2 spike requires isolated test storage");
    let private = std::env::args().any(|arg| arg == "--private-window");
    if private && std::env::var_os("WEBVIEW2_USER_DATA_FOLDER").is_none() {
        eprintln!("Private windows must be opened from Teskify");
        return;
    }
    let app = tauri::Builder::default()
        .setup(move |app| {
            if let Some(shell) = app.get_webview("main") {
                lock_shell_webview(&shell).map_err(std::io::Error::other)?;
                shell.with_webview(|platform| unsafe {
                    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings9;
                    let result = platform
                        .controller()
                        .CoreWebView2()
                        .and_then(|core| core.Settings())
                        .and_then(|settings| settings.cast::<ICoreWebView2Settings9>())
                        .and_then(|settings| settings.SetIsNonClientRegionSupportEnabled(true));
                    if let Err(error) = result {
                        eprintln!("Native title bar regions unavailable: {error}");
                    }
                })?;
            }
            #[cfg(not(feature = "phase2-spike"))]
            let dir = if let Some(root) = productivity::test_exports() {
                root.join("library")
            } else if let Some(root) = std::env::var_os("TESKIFY_BENCHMARK_DIR") {
                std::path::PathBuf::from(root).join("library")
            } else if std::env::var_os("TESKIFY_PHASE1_SMOKE").is_some() {
                app.path().app_local_data_dir()?.join("phase-1-test")
            } else {
                let dir = app.path().app_local_data_dir()?;
                if !private {
                    migrate::migrate_legacy_app_data(&dir).map_err(std::io::Error::other)?;
                }
                dir
            };
            #[cfg(feature = "phase2-spike")]
            let dir = spike_root.join("library");
            let personal = if private {
                Library::temporary()
            } else {
                Library::open(&dir)
            }
            .map_err(std::io::Error::other)?;
            let appearance = personal.appearance().map_err(std::io::Error::other)?;
            app.manage(Libraries {
                personal,
                work: if private {
                    Library::temporary()
                } else {
                    Library::open(&dir.join("work"))
                }
                .map_err(std::io::Error::other)?,
                private,
            });
            if private {
                app.get_window("main")
                    .expect("Missing browser window")
                    .set_title("Teskify — Private")?;
            }
            apply_appearance(app.handle(), &appearance).map_err(std::io::Error::other)?;
            #[cfg(feature = "phase2-spike")]
            phase2_spike::launch(app.handle().clone(), spike_root.clone());
            Ok(())
        })
        .manage(Mutex::new(Tabs::default()))
        .manage(PendingWindows::default())
        .manage(responsive::Workspace::default())
        .manage(productivity::ResourceSampler::default())
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle().clone();
                if app
                    .state::<responsive::Workspace>()
                    .needs_shutdown_cleanup()
                {
                    api.prevent_close();
                    let window = window.clone();
                    tauri::async_runtime::spawn_blocking(move || {
                        if app
                            .state::<responsive::Workspace>()
                            .run(&app, "responsive-exit-window", Value::Null)
                            .is_ok()
                        {
                            let _ = window.close();
                        }
                    });
                }
            }
        })
        .invoke_handler(tauri::generate_handler![probe])
        .build(tauri::generate_context!())
        .expect("Teskify startup failed; check WebView2 Runtime and the error above");
    if private {
        let directory = std::env::var_os("WEBVIEW2_USER_DATA_FOLDER").map(std::path::PathBuf::from);
        let code = app.run_return(|_, _| {});
        if let Some(directory) = directory {
            remove_private_directory(&directory);
        }
        std::process::exit(code);
    }
    app.run(|_, _| {});
}
