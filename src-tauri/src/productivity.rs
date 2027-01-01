use crate::{benchmark_processes, cdp, error, permitted, with_core, Result};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{mpsc, Mutex},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, EventTarget, Manager, Url, Webview};
use webview2_com::{
    take_pwstr, AcceleratorKeyPressedEventHandler, ClearBrowsingDataCompletedHandler,
    GetNonDefaultPermissionSettingsCompletedHandler, Microsoft::Web::WebView2::Win32::*,
    PrintToPdfCompletedHandler, SetPermissionStateCompletedHandler, TrySuspendCompletedHandler,
};
use windows::Win32::{
    Foundation::{CloseHandle, FILETIME},
    System::{
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX},
        Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ},
    },
    UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_F11, VK_MENU, VK_SHIFT},
};
use windows_core::{Interface, HSTRING};

pub unsafe fn subscribe_shortcuts(
    controller: &ICoreWebView2Controller,
    app: AppHandle,
    tab: String,
) -> windows_core::Result<i64> {
    let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let (mut kind, mut key, mut status) = Default::default();
        args.KeyEventKind(&mut kind)?;
        if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN {
            return Ok(());
        }
        args.VirtualKey(&mut key)?;
        args.PhysicalKeyStatus(&mut status)?;
        let control = GetKeyState(i32::from(VK_CONTROL.0)) < 0;
        let shift = GetKeyState(i32::from(VK_SHIFT.0)) < 0;
        let alt = GetKeyState(i32::from(VK_MENU.0)) < 0;
        if alt {
            return Ok(());
        }
        let action = match (key, control, shift) {
            (key, false, false) if key == u32::from(VK_F11.0) => "fullscreen",
            (0x1b, false, false)
                if app
                    .get_window("main")
                    .is_some_and(|window| window.is_fullscreen().unwrap_or(false)) =>
            {
                "exit-fullscreen"
            }
            (0x4c, true, false) => "address",
            (0x46, true, false) => "find",
            (0x54, true, false) => "new-tab",
            (0x54, true, true) => "reopen-tab",
            (0x57, true, false) => "close-tab",
            (0x09, true, false) => "next-tab",
            (0x09, true, true) => "previous-tab",
            (0x49, true, true) => "inspector",
            _ => return Ok(()),
        };
        args.SetHandled(true)?;
        if !status.WasKeyDown.as_bool() {
            let app = app.clone();
            let tab = tab.clone();
            tauri::async_runtime::spawn_blocking(move || {
                if matches!(action, "address" | "find" | "new-tab") {
                    if let Some(shell) = app.get_webview("main") {
                        let _ = shell.set_focus();
                    }
                }
                let _ = app.emit_to(
                    EventTarget::webview("main"),
                    "browser-shortcut",
                    json!({"tab":tab,"action":action}),
                );
            });
        }
        Ok(())
    }));
    let mut token = 0;
    controller.add_AcceleratorKeyPressed(&handler, &mut token)?;
    Ok(token)
}

pub fn core_async<T: Send + 'static>(
    view: &Webview,
    start: impl FnOnce(ICoreWebView2, mpsc::Sender<Result<T>>) -> windows_core::Result<()>
        + Send
        + 'static,
) -> Result<T> {
    core_async_timeout(view, Duration::from_secs(25), start)
}

fn core_async_timeout<T: Send + 'static>(
    view: &Webview,
    timeout: Duration,
    start: impl FnOnce(ICoreWebView2, mpsc::Sender<Result<T>>) -> windows_core::Result<()>
        + Send
        + 'static,
) -> Result<T> {
    let (send, receive) = mpsc::channel();
    view.with_webview(move |platform| {
        if let Err(e) = unsafe { platform.controller().CoreWebView2() }
            .and_then(|core| start(core, send.clone()))
        {
            let _ = send.send(Err(error(e)));
        }
    })
    .map_err(error)?;
    receive.recv_timeout(timeout).map_err(error)?
}

pub fn sleep(view: &Webview) -> Result<bool> {
    core_async_timeout(view, Duration::from_secs(3), |core, done| unsafe {
        let core = core.cast::<ICoreWebView2_3>()?;
        let resume = core.clone();
        let handler = TrySuspendCompletedHandler::create(Box::new(move |status, suspended| {
            let suspended_ok = status.is_ok() && suspended;
            if done
                .send(status.map(|()| suspended).map_err(error))
                .is_err()
                && suspended_ok
            {
                // A late result must not leave the tab suspended after the caller timed out.
                let _ = resume.Resume();
            }
            Ok(())
        }));
        core.TrySuspend(&handler)
    })
}

pub fn resume(view: &Webview) -> Result<()> {
    with_core(view, |core| unsafe {
        core.cast::<ICoreWebView2_3>()?.Resume()
    })
}

pub fn playing_audio(view: &Webview) -> Result<bool> {
    with_core(view, |core| unsafe {
        let mut playing = Default::default();
        core.cast::<ICoreWebView2_8>()?
            .IsDocumentPlayingAudio(&mut playing)?;
        Ok(playing.as_bool())
    })
}

pub fn is_private(view: &Webview) -> Result<bool> {
    with_core(view, |core| unsafe {
        let mut value = Default::default();
        core.cast::<ICoreWebView2_13>()?
            .Profile()?
            .IsInPrivateModeEnabled(&mut value)?;
        Ok(value.as_bool())
    })
}

pub fn about(app: &AppHandle) -> Result<Value> {
    let shell = app.get_webview("main").ok_or("Missing browser shell")?;
    let runtime = with_core(&shell, |core| unsafe {
        let mut value = Default::default();
        core.cast::<ICoreWebView2_2>()?
            .Environment()?
            .BrowserVersionString(&mut value)?;
        Ok(take_pwstr(value))
    })?;
    Ok(json!({"version":app.package_info().version.to_string(),"runtime":runtime}))
}

pub fn print(view: &Webview) -> Result<()> {
    with_core(view, |core| unsafe {
        core.cast::<ICoreWebView2_16>()?
            .ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER)
    })
}

pub fn find(view: &Webview, data: &Value) -> Result<Value> {
    let operation = data["operation"].as_str().unwrap_or("search").to_owned();
    let text = data["text"].as_str().unwrap_or("").trim().to_owned();
    if text.len() > 512 || (operation == "search" && text.is_empty()) {
        return Err("Enter a search term up to 512 bytes".into());
    }
    with_core(view, move |core| unsafe {
        let find = core.cast::<ICoreWebView2_28>()?.Find()?;
        match operation.as_str() {
            "search" => {
                let options = core
                    .cast::<ICoreWebView2_2>()?
                    .Environment()?
                    .cast::<ICoreWebView2Environment15>()?
                    .CreateFindOptions()?;
                options.SetFindTerm(&HSTRING::from(text))?;
                options.SetSuppressDefaultFindDialog(true)?;
                options.SetShouldHighlightAllMatches(true)?;
                let handler = webview2_com::FindStartCompletedHandler::create(Box::new(|result| {
                    if let Err(error) = result {
                        eprintln!("Find in page failed: {error}");
                    }
                    Ok(())
                }));
                find.Start(&options, &handler)?;
            }
            "next" => find.FindNext()?,
            "previous" => find.FindPrevious()?,
            "stop" => {
                find.Stop()?;
                return Ok(json!({"count":0,"index":-1}));
            }
            "status" => {}
            _ => {
                return Err(windows_core::Error::from_hresult(windows_core::HRESULT(
                    0x80070057_u32 as i32,
                )))
            }
        }
        let (mut count, mut index) = (0, -1);
        find.MatchCount(&mut count)?;
        find.ActiveMatchIndex(&mut index)?;
        Ok(json!({"count":count,"index":index}))
    })
}

pub fn close_find(view: &Webview) {
    let _ = with_core(view, |core| unsafe {
        core.cast::<ICoreWebView2_28>()?.Find()?.Stop()
    });
}

pub fn save_pdf(view: &Webview, app: &AppHandle) -> Result<Value> {
    let Some(path) = save_path(app, "PDF document", "pdf", "page.pdf")? else {
        return Ok(Value::Null);
    };
    let result_path = path.clone();
    let ok = core_async(view, move |core, done| unsafe {
        let handler = PrintToPdfCompletedHandler::create(Box::new(move |status, success| {
            let _ = done.send(status.map(|()| success).map_err(error));
            Ok(())
        }));
        core.cast::<ICoreWebView2_7>()?.PrintToPdf(
            &HSTRING::from(path.as_os_str()),
            None::<&ICoreWebView2PrintSettings>,
            &handler,
        )
    })?;
    if !ok {
        return Err("WebView2 could not save the PDF".into());
    }
    Ok(json!({"file":result_path}))
}

pub fn save_path(
    app: &AppHandle,
    label: &str,
    extension: &str,
    name: &str,
) -> Result<Option<PathBuf>> {
    save_path_in(app, label, extension, name, None)
}

pub(crate) fn save_path_in(
    app: &AppHandle,
    label: &str,
    extension: &str,
    name: &str,
    directory: Option<&Path>,
) -> Result<Option<PathBuf>> {
    if let Some(directory) = test_exports() {
        return Ok(Some(directory.join(name)));
    }
    let window = app.get_window("main").ok_or("Missing window")?;
    let mut dialog = rfd::FileDialog::new()
        .set_parent(&window)
        .add_filter(label, &[extension])
        .set_file_name(name);
    if let Some(directory) = directory {
        dialog = dialog.set_directory(directory);
    }
    let path = dialog.save_file();
    match path {
        Some(path)
            if !path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case(extension)) =>
        {
            Err(format!("Choose a .{extension} file"))
        }
        path => Ok(path),
    }
}

pub fn test_exports() -> Option<PathBuf> {
    if std::env::var_os("TESKIFY_PHASE0_SMOKE").is_some()
        || matches!(
            std::env::var("TESKIFY_PHASE1_SMOKE").as_deref(),
            Ok("productivity" | "private" | "responsive" | "capture" | "inspector")
        )
    {
        std::env::var_os("TESKIFY_TEST_EXPORT_DIR").map(PathBuf::from)
    } else {
        None
    }
}

pub fn show_in_explorer(path: &Path, select: bool) -> Result<Value> {
    if (select && !path.is_file()) || (!select && !path.is_dir()) {
        return Err("That location is no longer available".into());
    }
    let mut command = std::process::Command::new("explorer.exe");
    if select {
        command.arg("/select,");
    }
    command.arg(path).spawn().map_err(error)?;
    Ok(Value::Null)
}

pub fn clear_profile(view: &Webview, kind: &str) -> Result<()> {
    let kind = match kind {
        "cookies" => COREWEBVIEW2_BROWSING_DATA_KINDS_COOKIES,
        "cache" => COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE,
        "storage" => COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_DOM_STORAGE,
        "combined" => {
            COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE | COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE
        }
        _ => return Err("Choose a site data category".into()),
    };
    core_async(view, move |core, done| unsafe {
        let profile = core
            .cast::<ICoreWebView2_13>()?
            .Profile()?
            .cast::<ICoreWebView2Profile2>()?;
        let handler = ClearBrowsingDataCompletedHandler::create(Box::new(move |status| {
            let _ = done.send(status.map_err(error));
            Ok(())
        }));
        profile.ClearBrowsingData(kind, &handler)
    })
}

pub fn clear_current_storage(view: &Webview, expected: Option<&str>) -> Result<Value> {
    let origin = current_origin(view)?;
    if expected != Some(&origin) {
        return Err("The active website changed".into());
    }
    cdp(
        view,
        "Storage.clearDataForOrigin",
        json!({
            "origin":origin,"storageTypes":"local_storage,indexeddb,cache_storage,service_workers"
        }),
    )?;
    Ok(json!({"origin":origin}))
}

fn current_origin(view: &Webview) -> Result<String> {
    let url = view.url().map_err(error)?;
    if !permitted(&url) {
        return Err("Open a website first".into());
    }
    Ok(url.origin().ascii_serialization())
}

pub fn permissions(view: &Webview, data: &Value) -> Result<Value> {
    let origin = current_origin(view)?;
    if data["origin"].as_str() != Some(&origin) {
        return Err("The active website changed".into());
    }
    let kind = match data["kind"].as_str() {
        Some("camera") => COREWEBVIEW2_PERMISSION_KIND_CAMERA,
        Some("microphone") => COREWEBVIEW2_PERMISSION_KIND_MICROPHONE,
        Some("location") => COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION,
        Some("notifications") => COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS,
        _ => return Err("Unknown site permission".into()),
    };
    if data["state"].is_null() {
        return core_async(view, move |core, done| unsafe {
            let profile = core
                .cast::<ICoreWebView2_13>()?
                .Profile()?
                .cast::<ICoreWebView2Profile4>()?;
            let handler = GetNonDefaultPermissionSettingsCompletedHandler::create(Box::new(
                move |status, values| {
                    let result = status.and_then(|()| {
                        let Some(values) = values else {
                            return Ok("reset");
                        };
                        let mut count = 0;
                        values.Count(&mut count)?;
                        for index in 0..count {
                            let item = values.GetValueAtIndex(index)?;
                            let (mut uri, mut permission, mut state) = Default::default();
                            item.PermissionKind(&mut permission)?;
                            item.PermissionOrigin(&mut uri)?;
                            let uri = take_pwstr(uri);
                            if permission == kind
                                && Url::parse(&uri)
                                    .is_ok_and(|url| url.origin().ascii_serialization() == origin)
                            {
                                item.PermissionState(&mut state)?;
                                return Ok(if state == COREWEBVIEW2_PERMISSION_STATE_ALLOW {
                                    "allow"
                                } else if state == COREWEBVIEW2_PERMISSION_STATE_DENY {
                                    "block"
                                } else {
                                    "reset"
                                });
                            }
                        }
                        Ok("reset")
                    });
                    let _ = done.send(result.map(|state| json!({"state":state})).map_err(error));
                    Ok(())
                },
            ));
            profile.GetNonDefaultPermissionSettings(&handler)
        });
    }
    let state = match data["state"].as_str() {
        Some("allow") => COREWEBVIEW2_PERMISSION_STATE_ALLOW,
        Some("block") => COREWEBVIEW2_PERMISSION_STATE_DENY,
        Some("reset") => COREWEBVIEW2_PERMISSION_STATE_DEFAULT,
        _ => return Err("Invalid permission decision".into()),
    };
    core_async(view, move |core, done| unsafe {
        let (source, _) = crate::page_identity(&core)?;
        if !Url::parse(&source).is_ok_and(|url| url.origin().ascii_serialization() == origin) {
            let _ = done.send(Err("The active website changed".into()));
            return Ok(());
        }
        let profile = core
            .cast::<ICoreWebView2_13>()?
            .Profile()?
            .cast::<ICoreWebView2Profile4>()?;
        let handler = SetPermissionStateCompletedHandler::create(Box::new(move |status| {
            let _ = done.send(status.map_err(error));
            Ok(())
        }));
        profile.SetPermissionState(kind, &HSTRING::from(origin), state, &handler)
    })?;
    Ok(Value::Null)
}

#[derive(Default)]
pub struct ResourceSampler(Mutex<Option<(Instant, HashMap<u32, ProcessSample>)>>);

#[derive(Clone, Copy)]
struct ProcessSample {
    birth: u64,
    cpu: u64,
    working: usize,
    private: usize,
}

impl ResourceSampler {
    pub fn sample(&self, app: &AppHandle) -> Result<Value> {
        let mut pids: Vec<_> = benchmark_processes(app)?
            .into_iter()
            .filter_map(|pid| u32::try_from(pid).ok())
            .collect();
        pids.push(std::process::id());
        pids.sort_unstable();
        pids.dedup();
        let records: HashMap<_, _> = pids
            .iter()
            .filter_map(|&pid| process_sample(pid).ok().map(|sample| (pid, sample)))
            .collect();
        if records.is_empty() {
            return Err("Windows process counters are unavailable".into());
        }
        let now = Instant::now();
        let mut previous = self.0.lock().map_err(error)?;
        let cpu = previous.as_ref().and_then(|(sampled, last)| {
            let interval = now.duration_since(*sampled).as_secs_f64();
            if interval < 0.25 {
                return None;
            }
            let delta: u64 = records
                .iter()
                .filter_map(|(id, process)| {
                    last.get(id)
                        .filter(|old| old.birth == process.birth)
                        .map(|old| process.cpu.saturating_sub(old.cpu))
                })
                .sum();
            let logical = std::thread::available_parallelism().map_or(1, |count| count.get());
            Some((delta as f64 / 100_000.0 / interval / logical as f64).clamp(0.0, 100.0))
        });
        let working: usize = records.values().map(|s| s.working).sum();
        let private: usize = records.values().map(|s| s.private).sum();
        let count = records.len();
        *previous = Some((now, records));
        Ok(
            json!({"workingBytes":working,"privateBytes":private,"cpu":cpu,"processes":count,"missing":pids.len()-count}),
        )
    }
}

fn file_time(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

fn process_sample(pid: u32) -> windows_core::Result<ProcessSample> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, pid)?;
        let result = (|| {
            let mut stats = PROCESS_MEMORY_COUNTERS_EX::default();
            let size = std::mem::size_of_val(&stats) as u32;
            stats.cb = size;
            GetProcessMemoryInfo(
                process,
                (&mut stats as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
                size,
            )?;
            let [mut birth, mut exit, mut kernel, mut user] = [FILETIME::default(); 4];
            GetProcessTimes(process, &mut birth, &mut exit, &mut kernel, &mut user)?;
            Ok(ProcessSample {
                birth: file_time(birth),
                cpu: file_time(kernel) + file_time(user),
                working: stats.WorkingSetSize,
                private: stats.PrivateUsage,
            })
        })();
        let _ = CloseHandle(process);
        result
    }
}
