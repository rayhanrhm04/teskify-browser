//! Explicitly built Windows feasibility harness. It has no frontend command surface.
use crate::{cdp, error, productivity, qa_capture, run, with_core, Result};
use base64::Engine;
use serde_json::{json, Value};
use std::{
    collections::VecDeque,
    io,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Instant,
};
use tauri::{AppHandle, Manager, Webview};
use webview2_com::{
    take_pwstr, DevToolsProtocolEventReceivedEventHandler, GetCookiesCompletedHandler,
    Microsoft::Web::WebView2::Win32::*,
};
use windows_core::{Interface, HSTRING};

const PAGE: &str = "http://127.0.0.1:4319/page";
const EVENTS: &[&str] = &[
    "Network.requestWillBeSent",
    "Network.requestWillBeSentExtraInfo",
    "Network.responseReceived",
    "Network.responseReceivedExtraInfo",
    "Network.loadingFinished",
    "Runtime.consoleAPICalled",
    "Target.attachedToTarget",
];

type Trace = Arc<Mutex<VecDeque<(&'static str, Value)>>>;

pub fn root() -> io::Result<PathBuf> {
    let invalid =
        || io::Error::other("Use scripts/phase-2-spike.ps1 to create an isolated test profile");
    let root = std::env::var_os("TESKIFY_PHASE2_SPIKE_DIR")
        .map(PathBuf::from)
        .ok_or_else(invalid)?;
    let profile = std::env::var_os("WEBVIEW2_USER_DATA_FOLDER").map(PathBuf::from);
    if root.parent() != Some(std::env::temp_dir().as_path())
        || !root
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("teskify-phase2-"))
        || profile.as_deref() != Some(root.join("webview").as_path())
        || !root.is_dir()
    {
        return Err(invalid());
    }
    Ok(root)
}

pub fn launch(app: AppHandle, root: PathBuf) {
    tauri::async_runtime::spawn_blocking(move || {
        let executed = if std::env::var("TESKIFY_RESPONSIVE_SPIKE").as_deref() == Ok("benchmark") {
            responsive_benchmark(&app)
        } else if std::env::var_os("TESKIFY_RESPONSIVE_SPIKE").is_some() {
            responsive(&app, root.join("webview"))
        } else {
            exercise(&app)
        };
        let report = match executed {
            Ok(data) => data,
            Err(reason) => json!({"completed":false,"setupError":reason}),
        };
        let written = serde_json::to_vec_pretty(&report)
            .map_err(error)
            .and_then(|body| std::fs::write(root.join("report.json"), body).map_err(error));
        app.exit(i32::from(written.is_err()));
    });
}

fn responsive(app: &AppHandle, folder: PathBuf) -> Result<Value> {
    use crate::responsive_native::{BoxRect, Preview};
    const URL: &str = "http://127.0.0.1:4319/responsive";
    let (original_id, original) = open(app, "personal")?;
    eval(&original, "localStorage.setItem('spike-origin','original')")?;
    original.hide().map_err(error)?;
    let phone = Preview::open(app, "responsive-spike-phone", &folder, *b"spike-phone-0001")?;
    let tablet = Preview::open(
        app,
        "responsive-spike-tablet",
        &folder,
        *b"spike-tablet-001",
    )?;
    let width = 390;
    cdp(
        &phone.view,
        "Emulation.setDeviceMetricsOverride",
        json!({"width":width,"height":640,"scale":0.55,"deviceScaleFactor":2,"mobile":false}),
    )?;
    cdp(
        &tablet.view,
        "Emulation.setDeviceMetricsOverride",
        json!({"width":768,"height":1024,"scale":0.5,"deviceScaleFactor":1,"mobile":false}),
    )?;
    let canvas = BoxRect {
        x: 40,
        y: 115,
        width: 520,
        height: 560,
    };
    let left = BoxRect {
        x: 80,
        y: 145,
        width: 215,
        height: 352,
    };
    let right = BoxRect {
        x: 320,
        y: 145,
        width: 384,
        height: 512,
    };
    if !phone.place(left, canvas)? || !tablet.place(right, canvas)? {
        return Err("Both preview windows must be visible".into());
    }
    for view in [&phone.view, &tablet.view] {
        view.navigate(URL.parse().map_err(error)?).map_err(error)?;
        let mut ready = false;
        for _ in 0..40 {
            if eval(view, "document.title").ok().as_ref() == Some(&json!("Responsive fixture")) {
                ready = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        if !ready {
            return Err("Preview did not load the fixture".into());
        }
    }
    let metrics="({width:innerWidth,height:innerHeight,dpr:devicePixelRatio,wide:matchMedia('(min-width:600px)').matches})";
    let first = eval(&phone.view, metrics)?;
    let second = eval(&tablet.view, metrics)?;
    crate::fixture_click(&phone.view)?;
    let mut hits = Value::Null;
    for _ in 0..20 {
        hits = eval(&phone.view, "window.hits")?;
        if hits == 1 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(80));
    }
    let right_region = tablet.region();
    let moved = BoxRect { x: -55, ..left };
    let _ = phone.place(moved, canvas)?;
    let left_region = phone.region();
    let after_scroll = eval(&phone.view, metrics)?;
    eval(&phone.view,"localStorage.setItem('spike-preview','phone');document.cookie='spikePreview=phone; Path=/'")?;
    let storage="({data:localStorage.getItem('spike-preview'),cookies:document.cookie,source:localStorage.getItem('spike-origin')})";
    let isolated = eval(&tablet.view, storage)?;
    let shared = Preview::open(
        app,
        "responsive-spike-shared",
        &folder,
        *b"spike-phone-0001",
    )?;
    let _ = shared.place(left, canvas)?;
    shared
        .view
        .navigate(URL.parse().map_err(error)?)
        .map_err(error)?;
    let mut shared_result = Value::Null;
    for _ in 0..40 {
        if let Ok(value) = eval(&shared.view, storage) {
            shared_result = value;
        }
        if shared_result["data"] == "phone" {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let reused = [&phone, &tablet, &shared].map(|preview| preview.hwnd);
    for preview in [&phone, &tablet, &shared] {
        preview.close()?;
    }
    let mut destroyed = true;
    for hwnd in reused {
        destroyed &= crate::was_window_destroyed(app, hwnd)?;
    }
    original.show().map_err(error)?;
    let retained = eval(&original, "localStorage.getItem('spike-origin')")? == "original";
    run(app, "close", json!({"id":original_id}))?;
    let passed = first == after_scroll
        && first["width"] == 390
        && first["height"] == 640
        && first["dpr"] == 2
        && second["width"] == 768
        && second["height"] == 1024
        && second["wide"] == true
        && right_region[2] > 0
        && left_region[0] > 0
        && hits == 1
        && isolated["data"].is_null()
        && isolated["source"].is_null()
        && isolated["cookies"] == ""
        && shared_result["data"] == "phone"
        && shared_result["cookies"] == "spikePreview=phone"
        && shared_result["source"].is_null()
        && destroyed
        && retained;
    Ok(
        json!({"completed":true,"passed":passed,"runtime":productivity::about(app)?,"phone":first,"tablet":second,
        "phoneAfterScroll":after_scroll,"rightClip":right_region,"leftClip":left_region,"nativeClickCount":hits,
        "isolated":isolated,"shared":shared_result,"controllersDestroyed":destroyed,"originalRetained":retained}),
    )
}

fn exercise(app: &AppHandle) -> Result<Value> {
    let runtime = productivity::about(app)?;
    let (a, first) = open(app, "personal")?;
    let (b, second) = open(app, "work")?;
    let trace = Trace::default();
    let listeners = attach(&first, trace.clone())?;
    let mut results = serde_json::Map::new();
    check(&mut results, "networkAndWaterfall", || {
        network(&first, &second, &trace)
    });
    check(&mut results, "bodyBudget", || body_budget(&first, &trace));
    check(&mut results, "consoleAndChildCoverage", || {
        console(&first, &trace)
    });
    check(&mut results, "attachedTargetSessions", || {
        target_sessions(&first, &trace)
    });
    check(&mut results, "cacheAndReload", || {
        cache(app, &a, &first, &second)
    });
    check(&mut results, "serviceWorkerBypass", || {
        service_worker(&first, &second)
    });
    check(&mut results, "deviceMetricsAndCapture", || {
        run(app, "switch", json!({"id":a}))?;
        device(&first)
    });
    check(&mut results, "cookieIdentityAndIsolation", || {
        cookies(&first, &second)
    });
    check(&mut results, "privacySettingScope", || {
        privacy(app, &first, &second)
    });
    check(&mut results, "userAgentAndRestore", || {
        user_agent(&first, &second)
    });
    check(&mut results, "burstBaseline", || burst(app, &a, &first));
    let removed = with_core(&first, move |core| unsafe {
        for (event, token) in &listeners {
            core.GetDevToolsProtocolEventReceiver(&HSTRING::from(*event))?
                .remove_DevToolsProtocolEventReceived(*token)?;
        }
        Ok(listeners.len())
    })?;
    let first_close = run(app, "close", json!({"id":a}))?;
    let second_close = run(app, "close", json!({"id":b}))?;
    Ok(
        json!({"completed":true,"runtime":runtime,"results":results,"cleanup":{
            "spikeListenersRemoved":removed,"first":first_close,"second":second_close
        }}),
    )
}

fn responsive_benchmark(app: &AppHandle) -> Result<Value> {
    let (source, original) = open(app, "personal")?;
    // The main shell and original tab already use the runner's isolated folder.
    // Allow fresh workspace controllers to use the same dedicated folder path as production.
    std::env::remove_var("WEBVIEW2_USER_DATA_FOLDER");
    let sampler = app.state::<productivity::ResourceSampler>();
    let baseline = sampler.sample(app)?;
    let ceiling = 1500 * 1024 * 1024_u64;
    let mut cases = Vec::new();
    for count in [1_u32, 2, 4, 6] {
        let started = Instant::now();
        let workspace = app.state::<crate::responsive::Workspace>();
        let start = workspace.run(app, "responsive-enter", json!({"source":source}))?;
        let token = start["session"]
            .as_str()
            .ok_or("Missing benchmark workspace token")?;
        let action = |name: &str, mut data: Value| {
            data["session"] = json!(token);
            workspace.run(app, name, data)
        };
        action(
            "responsive-preferences",
            json!({"limit":count.max(2),"shared":false}),
        )?;
        action(
            "responsive-address",
            json!({"url":"http://127.0.0.1:4319/responsive-bench"}),
        )?;
        let clip = json!({"x":16,"y":90,"width":1140,"height":650});
        let mut views = Vec::new();
        let mut loaded_at = Vec::new();
        let mut positions = Vec::new();
        for id in 1..=count {
            let width = if id % 2 == 0 { 412 } else { 390 };
            let bounds = json!({"x":16+(id-1)*186,"y":145,"width":(width as f64*0.44).round() as u32,"height":300});
            let position = json!({"id":id,"bounds":bounds,"clip":clip,"scale":0.44});
            action(
                "responsive-open",
                json!({
                    "position":position,
                    "settings":{"width":width,"height":680,"dpr":2,"touch":false,"userAgent":""}
                }),
            )?;
            positions.push(position);
            let view = app
                .get_webview(&format!("responsive-{token}-{id}"))
                .ok_or("Preview not registered")?;
            let mut ready = false;
            for _ in 0..40 {
                if eval(&view, "document.querySelectorAll('article').length").ok()
                    == Some(json!(550))
                {
                    ready = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(70));
            }
            if !ready {
                return Err(format!("Preview {id} failed under load {count}"));
            }
            loaded_at.push(started.elapsed().as_millis());
            let hwnd = crate::child_hwnd(&view)?;
            views.push((id, view, hwnd));
        }
        std::thread::sleep(std::time::Duration::from_millis(400));
        let idle = sampler.sample(app)?;
        let mut clip_latency = Vec::new();
        for offset in [100, 35, 0, 100, 0] {
            let mut shifted = positions.clone();
            for item in &mut shifted {
                item["bounds"]["x"] = json!(
                    item["bounds"]["x"]
                        .as_i64()
                        .ok_or("Invalid benchmark bounds")?
                        - offset
                );
            }
            let start = Instant::now();
            let errors = action("responsive-layout", json!({"positions":shifted}))?;
            if !errors.as_object().is_some_and(|items| items.is_empty()) {
                return Err("Benchmark placement failed".into());
            }
            clip_latency.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        let limit_blocked = count == 1
            || action("responsive-open", json!({}))
                .is_err_and(|reason| reason.contains("live device limit"));
        let mut latency = Vec::new();
        let mut real_clicks = 0;
        // Native input and page-observed results, rather than timing the call alone.
        for _ in 0..3 {
            for (_, view, _) in &views {
                let before = eval(view, "window.hits")?
                    .as_u64()
                    .ok_or("Missing click counter")?;
                let now = Instant::now();
                crate::fixture_click_scaled(view, 0.44, 140.0, 120.0)?;
                for _ in 0..30 {
                    if eval(view, "window.hits")?.as_u64() == Some(before + 1) {
                        real_clicks += 1;
                        latency.push(now.elapsed().as_secs_f64() * 1000.0);
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
            }
        }
        let reload_time = Instant::now();
        let reload = action("responsive-reload", json!({}))?;
        let mut loaded_again = 0;
        for (_, view, _) in &views {
            for _ in 0..30 {
                if eval(view, "window.hits").ok() == Some(json!(0)) {
                    loaded_again += 1;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(60));
            }
        }
        let reload_ms = reload_time.elapsed().as_millis();
        std::thread::sleep(std::time::Duration::from_millis(350));
        let workload = sampler.sample(app)?;
        let p50 = percentile(&mut latency, 0.50);
        let p95 = percentile(&mut latency, 0.95);
        let clip_p95 = percentile(&mut clip_latency, 0.95);
        let close_started = Instant::now();
        action("responsive-exit", json!({}))?;
        let cleanup = views
            .iter()
            .all(|(_, _, hwnd)| crate::was_window_destroyed(app, *hwnd).unwrap_or(false));
        let titles_pass = eval(&original, "document.title")? == "Phase 2 fixture";
        let close_ms = close_started.elapsed().as_millis();
        std::thread::sleep(std::time::Duration::from_millis(750));
        let after = sampler.sample(app)?;
        let folder_prefix = format!("teskify-responsive-{}-", std::process::id());
        let mut folder_released = false;
        let cleanup_deadline = Instant::now() + std::time::Duration::from_secs(10);
        while Instant::now() < cleanup_deadline {
            folder_released = !std::fs::read_dir(std::env::temp_dir())
                .map_err(error)?
                .flatten()
                .any(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .starts_with(&folder_prefix)
                });
            if folder_released {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(120));
        }
        let cleanup_ms = close_started.elapsed().as_millis();
        let peak = idle["privateBytes"]
            .as_u64()
            .unwrap_or(u64::MAX)
            .max(workload["privateBytes"].as_u64().unwrap_or(u64::MAX));
        let passed = cleanup
            && folder_released
            && titles_pass
            && real_clicks == count * 3
            && loaded_again == count
            && limit_blocked
            && peak <= ceiling
            && p95.is_some_and(|ms| ms <= 350.0)
            && clip_p95.is_some_and(|ms| ms <= 350.0)
            && reload["skipped"]
                .as_array()
                .is_some_and(|rows| rows.is_empty());
        cases.push(json!({"devices":count,"passed":passed,"readyMs":loaded_at,"idle":idle,"workload":workload,
            "clicks":real_clicks,"inputP50Ms":p50,"inputP95Ms":p95,"scrollLayoutP95Ms":clip_p95,"limitAttemptBlocked":limit_blocked,
            "reloadMs":reload_ms,"reloadsCompleted":loaded_again,
            "closeMs":close_ms,"cleanupMs":cleanup_ms,"allHwndDestroyed":cleanup,"qaDataFolderReleased":folder_released,"originalPreserved":titles_pass,"afterExit":after}));
    }
    run(app, "close", json!({"id":source}))?;
    let highest = cases
        .iter()
        .filter(|row| row["passed"] == true)
        .filter_map(|row| row["devices"].as_u64())
        .max();
    Ok(
        json!({"completed":true,"passed":highest.is_some_and(|limit|limit>=2),"supportedLimitOnTestMachine":highest,
        "runtime":productivity::about(app)?,"baseline":baseline,"privateBytesCeiling":ceiling,"inputP95CeilingMs":350,
        "fixture":"550 article elements per live device, three native clicks per device, and group reload",
        "storage":"production workspace data folder, isolated named profiles","cases":cases}),
    )
}

fn percentile(values: &mut [f64], quantile: f64) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    let rank = (values.len() as f64 * quantile).ceil() as usize;
    rank.checked_sub(1)
        .and_then(|index| values.get(index))
        .copied()
}

fn check(
    results: &mut serde_json::Map<String, Value>,
    name: &str,
    task: impl FnOnce() -> Result<Value>,
) {
    let started = Instant::now();
    eprintln!("Phase 2 spike: {name}");
    let outcome = match task() {
        Ok(observed) => json!({"observed":observed}),
        Err(reason) => json!({"failedOrBlocked":reason}),
    };
    results.insert(
        name.to_owned(),
        json!({"elapsedMs":started.elapsed().as_millis(),"result":outcome}),
    );
}

fn open(app: &AppHandle, profile: &str) -> Result<(String, Webview)> {
    let id = run(app, "open", json!({"url":PAGE,"profile":profile}))?
        .as_str()
        .ok_or("Missing tab ID")?
        .to_owned();
    let view = app.get_webview(&id).ok_or("Missing fixture WebView")?;
    for _ in 0..75 {
        if eval(&view, "document.title")
            .ok()
            .and_then(|value| value.as_str().map(str::to_owned))
            .as_deref()
            == Some("Phase 2 fixture")
        {
            return Ok((id, view));
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Err("The isolated fixture page did not load".into())
}

fn eval(view: &Webview, expression: &str) -> Result<Value> {
    let reply = cdp(
        view,
        "Runtime.evaluate",
        json!({"expression":expression,"awaitPromise":true,"returnByValue":true}),
    )?;
    if reply.get("exceptionDetails").is_some() {
        return Err("Fixture expression failed".into());
    }
    Ok(reply["result"]["value"].clone())
}

fn attach(view: &Webview, trace: Trace) -> Result<Vec<(&'static str, i64)>> {
    with_core(view, move |core| unsafe {
        let mut listeners = vec![];
        for &event in EVENTS {
            let receiver = core.GetDevToolsProtocolEventReceiver(&HSTRING::from(event))?;
            let trace = trace.clone();
            let handler = DevToolsProtocolEventReceivedEventHandler::create(Box::new(
                move |_, args| {
                    if let Some(args) = args {
                        let mut raw = Default::default();
                        args.ParameterObjectAsJson(&mut raw)?;
                        let raw = take_pwstr(raw);
                        if raw.len() <= 64 * 1024 {
                            if let Ok(mut value) = serde_json::from_str::<Value>(&raw) {
                                if let Ok(session) = args.cast::<ICoreWebView2DevToolsProtocolEventReceivedEventArgs2>() {
                                let mut id=Default::default();
                                if session.SessionId(&mut id).is_ok() {value["spikeSourceSession"]=json!(take_pwstr(id));}
                            }
                                let mut trace = trace.lock().unwrap();
                                if trace.len() == 128 {
                                    trace.pop_front();
                                }
                                trace.push_back((event, value));
                            }
                        }
                    }
                    Ok(())
                },
            ));
            let mut token = 0;
            receiver.add_DevToolsProtocolEventReceived(&handler, &mut token)?;
            listeners.push((event, token));
        }
        Ok(listeners)
    })
}

fn observed(trace: &Trace) -> Vec<(&'static str, Value)> {
    trace.lock().unwrap().iter().cloned().collect()
}

fn network(a: &Webview, b: &Webview, trace: &Trace) -> Result<Value> {
    eval(a,"(async()=>{await (await fetch('/echo',{method:'POST',headers:{'X-Spike-Request':'synthetic'},body:'fixture-payload'})).text();await (await fetch('/redirect')).text();return true})()")?;
    eval(b, "fetch('/echo?other-profile').then(x=>x.text())")?;
    let rows = observed(trace);
    let request = rows
        .iter()
        .find(|(event, data)| {
            *event == "Network.requestWillBeSent" && data["request"]["method"] == "POST"
        })
        .ok_or("Missing POST event")?;
    let id = &request.1["requestId"];
    let response = rows
        .iter()
        .find(|(event, data)| *event == "Network.responseReceived" && &data["requestId"] == id)
        .ok_or("Missing POST response event")?;
    let has = |headers: &Value, name: &str| {
        headers
            .as_object()
            .is_some_and(|fields| fields.keys().any(|key| key.eq_ignore_ascii_case(name)))
    };
    let redirect = rows
        .iter()
        .find(|(event, data)| {
            *event == "Network.requestWillBeSent" && data["redirectResponse"]["status"] == 302
        })
        .ok_or("Missing redirect hop")?;
    let redirect_id = &redirect.1["requestId"];
    let end = rows
        .iter()
        .find(|(event, data)| {
            *event == "Network.loadingFinished" && &data["requestId"] == redirect_id
        })
        .ok_or("Missing redirect finish")?;
    let elapsed = (end.1["timestamp"].as_f64().unwrap_or_default()
        - redirect.1["timestamp"].as_f64().unwrap_or_default())
        * 1000.0;
    let timing = rows.iter().any(|(event, data)| {
        *event == "Network.responseReceived"
            && &data["requestId"] == redirect_id
            && data["response"]["timing"]["receiveHeadersEnd"].is_number()
    });
    Ok(
        json!({"requestHeader":has(&request.1["request"]["headers"],"x-spike-request"),"responseHeader":has(&response.1["response"]["headers"],"x-spike-response"),
        "requestExtraInfo":rows.iter().any(|(event,data)|*event=="Network.requestWillBeSentExtraInfo" && &data["requestId"]==id),
        "responseExtraInfo":rows.iter().any(|(event,data)|*event=="Network.responseReceivedExtraInfo" && &data["requestId"]==id),
        "redirectHopUsesSameId":rows.iter().filter(|(event,data)|*event=="Network.requestWillBeSent" && &data["requestId"]==redirect_id).count()==2,
        "redirectFinalDurationMs":elapsed,"redirectResourceTiming":timing,
        "postMatches":cdp(a,"Network.getRequestPostData",json!({"requestId":id}))?["postData"]=="fixture-payload",
        "bodyMatches":cdp(a,"Network.getResponseBody",json!({"requestId":id}))?["body"]=="fixture-response:fixture-payload",
        "otherTabLeaked":rows.iter().any(|(_,data)|data["request"]["url"].as_str().is_some_and(|url|url.ends_with("?other-profile"))) }),
    )
}

fn body_budget(view: &Webview, trace: &Trace) -> Result<Value> {
    let get_body = |query: &str| -> Result<Value> {
        let path = format!("/large?{query}");
        eval(
            view,
            &format!("fetch('{path}').then(x=>x.text()).then(x=>x.length)"),
        )?;
        let rows = observed(trace);
        let row = rows
            .iter()
            .rev()
            .find(|(_, data)| {
                data["response"]["url"]
                    .as_str()
                    .is_some_and(|url| url.ends_with(&path))
            })
            .ok_or("Missing large response")?;
        cdp(
            view,
            "Network.getResponseBody",
            json!({"requestId":row.1["requestId"]}),
        )
    };
    cdp(
        view,
        "Network.enable",
        json!({"maxTotalBufferSize":524288,"maxResourceBufferSize":262144,"maxPostDataSize":8193}),
    )?;
    let control = get_body("control")?["body"].as_str().map(str::len);
    cdp(
        view,
        "Network.enable",
        json!({"maxTotalBufferSize":65536,"maxResourceBufferSize":32768,"maxPostDataSize":2048}),
    )?;
    let response = get_body("limited");
    cdp(view, "Network.enable", qa_capture::network_options())?;
    Ok(match response {
        Ok(data) => {
            json!({"controlBytes":control,"largePayloadReturnedBytes":data["body"].as_str().map(str::len)})
        }
        Err(reason) => {
            json!({"controlBytes":control,"largePayloadEvictedOrRejected":true,"runtimeError":reason})
        }
    })
}

fn target_sessions(view: &Webview, trace: &Trace) -> Result<Value> {
    cdp(
        view,
        "Target.setAutoAttach",
        json!({"autoAttach":true,"waitForDebuggerOnStart":false,"flatten":true}),
    )?;
    let result = (|| {
        eval(view,"(()=>{window.phaseWorker2=new Worker('/worker.js?session');const frame=document.createElement('iframe');frame.src='http://localhost:4320/frame?session';document.body.append(frame);return true})()")?;
        std::thread::sleep(std::time::Duration::from_millis(450));
        let mut verified = vec![];
        for (_, entry) in observed(trace)
            .into_iter()
            .filter(|(event, _)| *event == "Target.attachedToTarget")
        {
            let Some(session) = entry["sessionId"].as_str() else {
                continue;
            };
            let Some(kind) = entry["targetInfo"]["type"].as_str() else {
                continue;
            };
            let url = entry["targetInfo"]["url"].as_str().unwrap_or_default();
            if !matches!(kind, "worker" | "iframe")
                || (!url.is_empty()
                    && !url.starts_with("http://127.0.0.1:4319/")
                    && !url.starts_with("http://localhost:4320/"))
            {
                continue;
            }
            let command = |method: &'static str, params: Value| {
                productivity::core_async(view, {
                    let session = session.to_owned();
                    move |core, done| unsafe {
                        let handler =
                            webview2_com::CallDevToolsProtocolMethodCompletedHandler::create(
                                Box::new(move |status, _| {
                                    let _ = done.send(status.map_err(error));
                                    Ok(())
                                }),
                            );
                        core.cast::<ICoreWebView2_11>()?
                            .CallDevToolsProtocolMethodForSession(
                                &HSTRING::from(session),
                                &HSTRING::from(method),
                                &HSTRING::from(params.to_string()),
                                &handler,
                            )
                    }
                })
            };
            let reply = command("Runtime.enable", json!({})).and_then(|()| {
                command(
                    "Runtime.evaluate",
                    json!({"expression":"console.info('spike-session')"}),
                )
            });
            let match_id = observed(trace).iter().any(|(event, data)| {
                *event == "Runtime.consoleAPICalled"
                    && data["args"][0]["value"] == "spike-session"
                    && data["spikeSourceSession"] == session
            });
            verified.push(json!({"kind":kind,"commandCompleted":reply.is_ok(),"consoleAttributedToSession":match_id,"error":reply.err()}));
        }
        Ok(json!({"targets":verified}))
    })();
    cdp(
        view,
        "Target.setAutoAttach",
        json!({"autoAttach":false,"waitForDebuggerOnStart":false,"flatten":true}),
    )?;
    result
}

fn console(view: &Webview, trace: &Trace) -> Result<Value> {
    let auxiliary = "http://localhost:4320/frame";
    eval(view,&format!("(()=>{{for(const name of ['log','info','warn','error','debug'])console[name]('spike-'+name);window.phaseWorker=new Worker('/worker.js');const frame=document.createElement('iframe');frame.src='{auxiliary}';document.body.append(frame);return true}})()"))?;
    std::thread::sleep(std::time::Duration::from_millis(1200));
    let counts = eval(view, "fetch('/counts').then(x=>x.json())")?;
    let rows = observed(trace);
    let levels: Vec<_> = rows
        .iter()
        .filter_map(|(event, data)| (*event == "Runtime.consoleAPICalled").then_some(&data["type"]))
        .collect();
    let worker = rows
        .iter()
        .any(|(_, data)| data["args"][0]["value"] == "spike-worker");
    let frame = rows
        .iter()
        .any(|(_, data)| data["args"][0]["value"] == "spike-frame");
    Ok(
        json!({"levels":levels,"stackAvailable":rows.iter().any(|(_,data)| data["stackTrace"]["callFrames"].is_array()),
        "workerConsoleInDefaultSession":worker,"frameConsoleInDefaultSession":frame,"workerRequestsReceived":counts["workerHits"],"frameRequestsReceived":counts["frameHits"]}),
    )
}

fn cache(app: &AppHandle, id: &str, a: &Webview, b: &Webview) -> Result<Value> {
    let hit = |view: &Webview| eval(view, "fetch('/cache').then(r=>r.text())");
    let previous = hit(a)?;
    let reused = hit(a)?;
    let other = hit(b)?;
    cdp(a, "Network.setCacheDisabled", json!({"cacheDisabled":true}))?;
    let disabled = hit(a)?;
    let other_after = hit(b)?;
    cdp(
        a,
        "Network.setCacheDisabled",
        json!({"cacheDisabled":false}),
    )?;
    let restored_first = hit(a)?;
    let restored_next = hit(a)?;
    let before = eval(
        a,
        "fetch('/counts').then(x=>x.json()).then(x=>x.documentHits)",
    )?;
    cdp(a, "Page.reload", json!({"ignoreCache":true}))?;
    let mut after = Value::Null;
    for _ in 0..30 {
        after = eval(
            a,
            "fetch('/counts').then(x=>x.json()).then(x=>x.documentHits)",
        )
        .unwrap_or(Value::Null);
        if after
            .as_u64()
            .is_some_and(|val| Some(val) > before.as_u64())
            && run(app, "page", json!({"id":id}))?["loading"] == false
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(120));
    }
    Ok(
        json!({"normalCacheReused":previous==reused,"disableHitsServer":disabled!=reused,"workProfileUntouched":other==other_after,
        "reEnabledCache":restored_first==restored_next,"hardReloadHitServer":after.as_u64()>before.as_u64()}),
    )
}

fn service_worker(a: &Webview, b: &Webview) -> Result<Value> {
    eval(a,"(async()=>{await navigator.serviceWorker.register('/sw.js');await navigator.serviceWorker.ready;return true})()")?;
    let mut controlled = false;
    for _ in 0..30 {
        controlled = eval(a, "Boolean(navigator.serviceWorker.controller)")? == true;
        if controlled {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let item = "fetch('/sw-item').then(x=>x.text())";
    let original = eval(a, item)?;
    cdp(a, "Network.setBypassServiceWorker", json!({"bypass":true}))?;
    let bypass = eval(a, item)?;
    let other = eval(b, item)?;
    cdp(a, "Network.setBypassServiceWorker", json!({"bypass":false}))?;
    let restored = eval(a, item)?;
    Ok(
        json!({"controlled":controlled,"original":original,"bypass":bypass,"workProfile":other,"restored":restored}),
    )
}

fn device(view: &Webview) -> Result<Value> {
    let measure="({width:innerWidth,height:innerHeight,dpr:devicePixelRatio,touch:navigator.maxTouchPoints})";
    let initial = eval(view, measure)?;
    cdp(
        view,
        "Emulation.setDeviceMetricsOverride",
        json!({"width":390,"height":640,"deviceScaleFactor":2,"mobile":true}),
    )?;
    cdp(
        view,
        "Emulation.setTouchEmulationEnabled",
        json!({"enabled":true,"maxTouchPoints":2}),
    )?;
    let emulated = eval(view, measure)?;
    let capture = cdp(
        view,
        "Page.captureScreenshot",
        json!({"format":"png","clip":{"x":0,"y":0,"width":120,"height":80,"scale":1}}),
    )?;
    let bytes = crate::STANDARD
        .decode(capture["data"].as_str().ok_or("No PNG bytes")?)
        .map_err(error)?;
    if bytes.len() < 24 || !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("Capture was not PNG".into());
    }
    cdp(
        view,
        "Emulation.setTouchEmulationEnabled",
        json!({"enabled":false}),
    )?;
    cdp(view, "Emulation.clearDeviceMetricsOverride", json!({}))?;
    Ok(
        json!({"initial":initial,"emulated":emulated,"restored":eval(view,measure)?,
        "capturePixels":[u32::from_be_bytes(bytes[16..20].try_into().unwrap()),u32::from_be_bytes(bytes[20..24].try_into().unwrap())]}),
    )
}

fn cookies(a: &Webview, b: &Webview) -> Result<Value> {
    let read = |view: &Webview| {
        productivity::core_async(view, |core, done| unsafe {
            let manager = core.cast::<ICoreWebView2_5>()?.CookieManager()?;
            let handler = GetCookiesCompletedHandler::create(Box::new(move |status, items| {
                let value = status
                    .and_then(|()| {
                        let Some(items) = items else { return Ok(None) };
                        let mut count = 0;
                        items.Count(&mut count)?;
                        for index in 0..count {
                            let item = items.GetValueAtIndex(index)?;
                            let mut raw = Default::default();
                            item.Name(&mut raw)?;
                            if take_pwstr(raw) == "spike_cookie" {
                                let mut raw = Default::default();
                                item.Value(&mut raw)?;
                                return Ok(Some(take_pwstr(raw)));
                            }
                        }
                        Ok(None)
                    })
                    .map_err(error);
                let _ = done.send(value);
                Ok(())
            }));
            manager.GetCookies(&HSTRING::from(PAGE), &handler)
        })
    };
    let set = |value: &'static str| {
        with_core(a, move |core| unsafe {
            let manager = core.cast::<ICoreWebView2_5>()?.CookieManager()?;
            let item = manager.CreateCookie(
                &HSTRING::from("spike_cookie"),
                &HSTRING::from(value),
                &HSTRING::from("127.0.0.1"),
                &HSTRING::from("/"),
            )?;
            item.SetIsHttpOnly(true)?;
            manager.AddOrUpdateCookie(&item)
        })
    };
    set("first")?;
    let created = read(a)?;
    set("edited")?;
    let edited = read(a)?;
    let other = read(b)?;
    with_core(a, |core| unsafe {
        core.cast::<ICoreWebView2_5>()?
            .CookieManager()?
            .DeleteCookiesWithDomainAndPath(
                &HSTRING::from("spike_cookie"),
                &HSTRING::from("127.0.0.1"),
                &HSTRING::from("/"),
            )
    })?;
    Ok(
        json!({"created":created.as_deref()==Some("first"),"edited":edited.as_deref()==Some("edited"),"workProfileUntouched":other.is_none(),"deleted":read(a)?.is_none()}),
    )
}

fn privacy(app: &AppHandle, a: &Webview, b: &Webview) -> Result<Value> {
    let (peer_id, peer) = open(app, "personal")?;
    let level = |view: &Webview| {
        with_core(view, |core| unsafe {
            let profile = core
                .cast::<ICoreWebView2_13>()?
                .Profile()?
                .cast::<ICoreWebView2Profile3>()?;
            let mut level = Default::default();
            profile.PreferredTrackingPreventionLevel(&mut level)?;
            Ok(level.0)
        })
    };
    let set = |value: i32| {
        with_core(a, move |core| unsafe {
            core.cast::<ICoreWebView2_13>()?
                .Profile()?
                .cast::<ICoreWebView2Profile3>()?
                .SetPreferredTrackingPreventionLevel(COREWEBVIEW2_TRACKING_PREVENTION_LEVEL(value))
        })
    };
    let original = level(a)?;
    let other = level(b)?;
    let new = if original == COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT.0 {
        COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED.0
    } else {
        COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT.0
    };
    set(new)?;
    let changed = level(a);
    let peer_level = level(&peer);
    let other_after = level(b);
    set(original)?;
    let restored = level(a)? == original;
    run(app, "close", json!({"id":peer_id}))?;
    Ok(
        json!({"targetLevelChanged":changed?==new,"sameProfilePeerAlsoChanged":peer_level?==new,"workProfileUntouched":other_after?==other,"restored":restored,"behaviorOnTrackingTrafficTested":false}),
    )
}

fn user_agent(a: &Webview, b: &Webview) -> Result<Value> {
    let sample =
        "(async()=>({js:navigator.userAgent,network:await fetch('/ua').then(x=>x.json())}))()";
    let before = eval(a, sample)?;
    let other = eval(b, sample)?;
    cdp(
        a,
        "Emulation.setUserAgentOverride",
        json!({"userAgent":"TeskifyFixtureUA/2A"}),
    )?;
    let during = eval(a, sample)?;
    let other_after = eval(b, sample)?;
    cdp(a, "Emulation.setUserAgentOverride", json!({"userAgent":""}))?;
    Ok(
        json!({"navigatorChanged":during["js"]=="TeskifyFixtureUA/2A","serverHeaderChanged":during["network"]["ua"]=="TeskifyFixtureUA/2A",
        "clientHintsPresentBefore":before["network"]["hints"],"clientHintsPresentDuring":during["network"]["hints"],
        "workProfileUntouched":other_after==other,"restored":eval(a,sample)?==before}),
    )
}

fn burst(app: &AppHandle, id: &str, view: &Webview) -> Result<Value> {
    let before = app.state::<productivity::ResourceSampler>().sample(app)?;
    let time = Instant::now();
    let last=eval(view,"(async()=>{for(let i=0;i<500;i++)console.log('spike-burst',i);await Promise.all(Array.from({length:120},(_,i)=>fetch('/burst?i='+i).then(r=>r.text())));return true})()")?;
    let elapsed = time.elapsed().as_millis();
    let reading = Instant::now();
    let events = run(app, "events", json!({"id":id}))?;
    let read_time = reading.elapsed().as_micros();
    let after = app.state::<productivity::ResourceSampler>().sample(app)?;
    Ok(
        json!({"fixtureCompleted":last,"burstMillis":elapsed,"recorderCount":events.as_array().map(Vec::len),"snapshotReadMicros":read_time,
        "serializedSnapshotBytes":serde_json::to_vec(&events).map_err(error)?.len(),"before":before,"after":after}),
    )
}
