use super::responsive_sync::{Config as SyncConfig, SyncState};
use crate::{
    cdp, error, permitted,
    responsive_native::{BoxRect, Preview},
    tab_tools::{Device, TabTools},
    Libraries, Result, Tabs,
};
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    thread::JoinHandle,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Manager, Url};
use windows::Win32::{
    Foundation::{HANDLE, WAIT_OBJECT_0},
    System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
};

pub(crate) const MAX_PREVIEWS: usize = 6;

#[derive(Default)]
pub(crate) struct Workspace {
    operation: Mutex<()>,
    live: Mutex<Option<Session>>,
    opened: AtomicBool,
    cleanup: Mutex<Vec<JoinHandle<()>>>,
}

struct Folder {
    path: PathBuf,
    owned: bool,
    browser_process: Option<OwnedHandle>,
}
impl Folder {
    fn new(stamp: u128) -> Result<Self> {
        #[cfg(feature = "phase2-spike")]
        if std::env::var("TESKIFY_RESPONSIVE_SPIKE").as_deref() == Ok("1") {
            return Ok(Self {
                path: crate::phase2_spike::root().map_err(error)?.join("webview"),
                owned: false,
                browser_process: None,
            });
        }
        if let Some(root) = fixture_root() {
            let path = root.join("webview");
            if std::env::var_os("WEBVIEW2_USER_DATA_FOLDER")
                .and_then(|folder| PathBuf::from(folder).canonicalize().ok())
                .as_ref()
                == Some(&path)
            {
                return Ok(Self {
                    path,
                    owned: false,
                    browser_process: None,
                });
            }
        }
        let root = std::env::temp_dir().canonicalize().map_err(error)?;
        let path = root.join(format!("teskify-responsive-{}-{stamp}", std::process::id()));
        std::fs::create_dir(&path).map_err(error)?;
        Ok(Self {
            path,
            owned: true,
            browser_process: None,
        })
    }

    fn track_browser(&mut self, view: &tauri::Webview) {
        if self.owned
            && self.browser_process.as_ref().is_none_or(|handle| unsafe {
                WaitForSingleObject(HANDLE(handle.as_raw_handle()), 0) == WAIT_OBJECT_0
            })
        {
            let Ok(pid) = crate::with_core(view, |core| unsafe {
                let mut pid = 0;
                core.BrowserProcessId(&mut pid)?;
                Ok(pid)
            }) else {
                return;
            };
            self.browser_process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }
                .ok()
                .map(|handle| unsafe { OwnedHandle::from_raw_handle(handle.0) });
        }
    }

    fn release(&mut self) -> Option<JoinHandle<()>> {
        if !self.owned {
            return None;
        }
        self.owned = false;
        let path = self.path.clone();
        let process = self.browser_process.take();
        Some(std::thread::spawn(move || {
            if let Some(process) = process {
                unsafe { WaitForSingleObject(HANDLE(process.as_raw_handle()), 5000) };
            }
            if !remove_workspace_folder(&path, 40) {
                eprintln!("Teskify could not release a temporary Responsive Workspace folder");
            }
        }))
    }
}

fn fixture_root() -> Option<PathBuf> {
    if std::env::var("TESKIFY_PHASE1_SMOKE").as_deref() != Ok("responsive") {
        return None;
    }
    let root = crate::productivity::test_exports()?.canonicalize().ok()?;
    let temp = std::env::temp_dir().canonicalize().ok()?;
    (root.parent() == Some(temp.as_path())
        && root.file_name()?.to_str()?.starts_with("teskify-smoke-"))
    .then_some(root)
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = self.release();
    }
}

fn remove_workspace_folder(path: &std::path::Path, attempts: u8) -> bool {
    if !path.exists() {
        return true;
    }
    let (Ok(resolved), Ok(parent)) = (path.canonicalize(), std::env::temp_dir().canonicalize())
    else {
        return false;
    };
    if resolved.parent() != Some(parent.as_path())
        || !resolved
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with("teskify-responsive-"))
    {
        return false;
    }
    for _ in 0..attempts {
        if !resolved.exists() || std::fs::remove_dir_all(&resolved).is_ok() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(120));
    }
    false
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Settings {
    width: u32,
    height: u32,
    dpr: f64,
    touch: bool,
    user_agent: String,
}
impl Settings {
    fn checked(value: &Value) -> Result<Self> {
        let settings: Self = serde_json::from_value(value.clone()).map_err(error)?;
        Device::validated(&settings.metrics(1.0))?;
        if settings.user_agent.len() > 512
            || !settings
                .user_agent
                .bytes()
                .all(|byte| (0x20..=0x7e).contains(&byte))
        {
            return Err("Invalid device User-Agent".into());
        }
        Ok(settings)
    }
    fn metrics(&self, scale: f64) -> Value {
        json!({"width":self.width,"height":self.height,"dpr":self.dpr,"touch":self.touch,"scale":scale})
    }
}

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Position {
    id: u32,
    bounds: BoxRect,
    clip: BoxRect,
    scale: f64,
}
impl Position {
    fn checked(value: &Value) -> Result<Self> {
        let position: Self = serde_json::from_value(value.clone()).map_err(error)?;
        position.validate()?;
        Ok(position)
    }
    fn validate(&self) -> Result<()> {
        self.bounds.checked()?;
        self.clip.checked()?;
        if self.id == 0 || self.id > 1000000 || !(0.15..=1.0).contains(&self.scale) {
            return Err("Invalid preview position or scale".into());
        }
        Ok(())
    }
}

pub(crate) struct DeviceView {
    pub preview: Preview,
    pub visible: bool,
    settings: Settings,
    applied: TabTools,
    position: Option<(Position, f64)>,
}
impl DeviceView {
    fn place(&mut self, position: Position) -> Result<()> {
        let dpi = self.preview.view.window().scale_factor().map_err(error)?;
        if self.position != Some((position, dpi)) {
            self.visible = self.preview.place(position.bounds, position.clip)?;
            if self.visible {
                self.applied.apply(
                    &self.preview.view,
                    "qa-responsive",
                    &json!({"device":self.settings.metrics(position.scale)}),
                )?;
                self.applied.apply(
                    &self.preview.view,
                    "qa-user-agent",
                    &json!({"userAgent":self.settings.user_agent}),
                )?;
            }
            self.position = Some((position, dpi));
        }
        Ok(())
    }

    pub(crate) fn navigate(&mut self, address: &Url) -> Result<()> {
        self.preview.follow.discard();
        self.preview.view.navigate(address.clone()).map_err(error)
    }

    fn reload_current(&mut self) -> Result<()> {
        let url = self.preview.view.url().map_err(error)?;
        self.navigate(&http(url.as_str())?)
    }
}

struct Session {
    source: String,
    token: String,
    stamp: u128,
    folder: Folder,
    destination: Option<Url>,
    devices: BTreeMap<u32, DeviceView>,
    shared: bool,
    profile_epoch: u32,
    limit: usize,
    sync: SyncState,
}

fn http(raw: &str) -> Result<Url> {
    if raw.len() <= 4096 {
        if let Ok(address) = Url::parse(raw.trim()) {
            if permitted(&address) && address.host_str().is_some() {
                return Ok(address);
            }
        }
    }
    Err("Enter a valid HTTP or HTTPS URL without credentials".into())
}

fn initial_address(source: &Url) -> Result<(Url, bool)> {
    if !permitted(source) {
        return Err("Open an HTTP or HTTPS website first".into());
    }
    if crate::responsive_follow::public_page_address(source) {
        return Ok((source.clone(), false));
    }
    let mut seed = source.clone();
    let sensitive = crate::responsive_follow::sensitive_path(source);
    let review = sensitive || seed.query().is_some() || seed.fragment().is_some();
    seed.set_query(None);
    seed.set_fragment(None);
    if sensitive {
        seed.set_path("/");
    }
    Ok((seed, review))
}

fn limit(data: &Value) -> Result<usize> {
    data["limit"]
        .as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .filter(|n| (2..=MAX_PREVIEWS).contains(n))
        .ok_or_else(|| format!("Choose a limit between 2 and {MAX_PREVIEWS} devices"))
}
fn device_id(data: &Value) -> Result<u32> {
    data["id"]
        .as_u64()
        .filter(|n| (1..=1000000).contains(n))
        .map(|n| n as u32)
        .ok_or_else(|| "Unknown device".into())
}
fn require_device<'a>(session: &'a mut Session, data: &Value) -> Result<&'a mut DeviceView> {
    session
        .devices
        .get_mut(&device_id(data)?)
        .ok_or_else(|| "Device is not live".into())
}

impl Workspace {
    pub(crate) fn needs_shutdown_cleanup(&self) -> bool {
        self.opened.load(Ordering::Acquire)
            || self
                .cleanup
                .lock()
                .is_ok_and(|jobs| jobs.iter().any(|job| !job.is_finished()))
    }

    fn wait_for_cleanup(&self) -> Result<()> {
        let jobs = std::mem::take(&mut *self.cleanup.lock().map_err(error)?);
        for job in jobs {
            let _ = job.join();
        }
        Ok(())
    }
    pub(crate) fn run(&self, app: &AppHandle, operation: &str, data: Value) -> Result<Value> {
        let _operation = self.operation.lock().map_err(error)?;
        let mut session = self.live.lock().map_err(error)?.take();
        let result = self.dispatch(app, operation, &data, &mut session);
        *self.live.lock().map_err(error)? = session;
        result
    }

    fn dispatch(
        &self,
        app: &AppHandle,
        operation: &str,
        data: &Value,
        slot: &mut Option<Session>,
    ) -> Result<Value> {
        if operation == "responsive-enter" {
            if slot.is_some() {
                return Err("Responsive Workspace is already open".into());
            }
            if app.state::<Libraries>().private {
                return Err("Responsive Workspace is unavailable in a private window".into());
            }
            let source_id = data["source"].as_str().ok_or("Open a website first")?;
            let state = app.state::<Mutex<Tabs>>();
            let mut tabs = state.lock().map_err(error)?;
            if tabs.covered
                || tabs.active.as_deref() != Some(source_id)
                || !tabs.views.contains_key(source_id)
            {
                return Err("Select the source browser tab first".into());
            }
            let source = app
                .get_webview(source_id)
                .ok_or("Source tab is unavailable")?;
            let (seed, review) = initial_address(&source.url().map_err(error)?)?;
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(error)?
                .as_nanos();
            let token = format!("{}-{stamp:x}", std::process::id());
            let folder = Folder::new(stamp)?;
            source.hide().map_err(error)?;
            tabs.responsive = true;
            self.opened.store(true, Ordering::Release);
            *slot = Some(Session {
                source: source_id.into(),
                token: token.clone(),
                stamp,
                folder,
                destination: (!review).then_some(seed.clone()),
                devices: BTreeMap::new(),
                shared: false,
                profile_epoch: 0,
                limit: 3,
                sync: SyncState::default(),
            });
            return Ok(
                json!({"session":token,"url":seed,"requiresReview":review,"limit":3,"max":MAX_PREVIEWS}),
            );
        }
        if operation == "responsive-exit-window" && slot.is_none() {
            self.wait_for_cleanup()?;
            return Ok(Value::Null);
        }
        let session = slot.as_mut().ok_or("Responsive Workspace is closed")?;
        if operation != "responsive-exit-window"
            && !(operation == "responsive-fixture" && fixture_root().is_some())
            && data["session"].as_str() != Some(&session.token)
        {
            return Err("Responsive Workspace changed".into());
        }
        if matches!(operation, "responsive-exit" | "responsive-exit-window") {
            for id in session.devices.keys().copied().collect::<Vec<_>>() {
                session.devices[&id].preview.close()?;
                session.devices.remove(&id);
            }
            if let Some(job) = session.folder.release() {
                let mut cleanup = self.cleanup.lock().map_err(error)?;
                cleanup.retain(|job| !job.is_finished());
                cleanup.push(job);
            }
            let state = app.state::<Mutex<Tabs>>();
            let mut tabs = state.lock().map_err(error)?;
            if operation == "responsive-exit" {
                let source = app
                    .get_webview(&session.source)
                    .ok_or("Source tab closed")?;
                source.show().map_err(error)?;
                let _ = source.set_focus();
            }
            tabs.responsive = false;
            self.opened.store(false, Ordering::Release);
            *slot = None;
            drop(tabs);
            if operation == "responsive-exit-window" {
                self.wait_for_cleanup()?;
            }
            return Ok(Value::Null);
        }
        match operation {
            "responsive-preferences" => {
                let next = limit(data)?;
                if next < session.devices.len() {
                    return Err("Remove devices before lowering the live limit".into());
                }
                let shared = data["shared"]
                    .as_bool()
                    .ok_or("Choose a QA session policy")?;
                if shared != session.shared && !session.devices.is_empty() {
                    return Err("Remove live devices before changing the session policy".into());
                }
                if shared != session.shared {
                    session.profile_epoch += 1;
                    session.sync.reset();
                }
                session.limit = next;
                session.shared = shared;
                Ok(Value::Null)
            }
            "responsive-open" => {
                if session.devices.len() >= session.limit {
                    return Err("The live device limit was reached".into());
                }
                let position = Position::checked(&data["position"])?;
                if session.devices.contains_key(&position.id) {
                    return Err("Device is already live".into());
                }
                let destination = session
                    .destination
                    .clone()
                    .ok_or("Confirm the workspace address to load previews")?;
                let settings = Settings::checked(&data["settings"])?;
                let label = format!("responsive-{}-{}", session.token, position.id);
                let profile_key = u64::from(session.profile_epoch) << 32
                    | u64::from(if session.shared { 0 } else { position.id });
                let profile = (session.stamp ^ u128::from(profile_key)).to_be_bytes();
                let preview = Preview::open(app, &label, &session.folder.path, profile)?;
                let mut device = DeviceView {
                    preview,
                    visible: false,
                    settings,
                    applied: TabTools::default(),
                    position: None,
                };
                session.folder.track_browser(&device.preview.view);
                if let Err(reason) = device
                    .preview
                    .attach_follow()
                    .and_then(|()| device.place(position))
                    .and_then(|()| {
                        if !device.visible {
                            return Err("Scroll the device into view to initialize it".into());
                        }
                        device.navigate(&destination)
                    })
                {
                    let _ = device.preview.close();
                    return Err(reason);
                }
                session.devices.insert(position.id, device);
                Ok(Value::Null)
            }
            "responsive-layout" => {
                let values = data["positions"]
                    .as_array()
                    .filter(|rows| rows.len() <= MAX_PREVIEWS)
                    .ok_or("Invalid device layout")?;
                let mut errors = BTreeMap::new();
                for value in values {
                    let position = Position::checked(value)?;
                    if let Some(device) = session.devices.get_mut(&position.id) {
                        if let Err(reason) = device.place(position) {
                            let _ = device.preview.show(false);
                            device.visible = false;
                            errors.insert(position.id, reason);
                        }
                    }
                }
                Ok(json!(errors))
            }
            "responsive-configure" => {
                let settings = Settings::checked(&data["settings"])?;
                let device = require_device(session, data)?;
                let old = device.settings.clone();
                device.settings = settings;
                if let Some((mut position, _)) = device.position.take() {
                    let previous = position;
                    position.scale = data["scale"].as_f64().unwrap_or(position.scale);
                    if let Err(reason) = position.validate().and_then(|()| device.place(position)) {
                        device.settings = old;
                        device.position = None;
                        let _ = device.place(previous);
                        return Err(reason);
                    }
                }
                Ok(Value::Null)
            }
            "responsive-remove" => {
                let id = device_id(data)?;
                if let Some(device) = session.devices.get(&id) {
                    device.preview.close()?;
                }
                session.devices.remove(&id);
                session.sync.removed(id);
                Ok(Value::Null)
            }
            "responsive-address" => {
                let destination = http(data["url"].as_str().ok_or("Enter an address")?)?;
                session.destination = Some(destination.clone());
                session.sync.pause_events();
                Ok(
                    json!({"url":destination,"failed":navigate_all(&mut session.devices,&destination)}),
                )
            }
            "responsive-reload" => {
                let selected = data.get("id").map(|_| device_id(data)).transpose()?;
                session.sync.pause_events();
                let skipped = if let Some(id) = selected.filter(|id| !session.sync.reload_for(*id))
                {
                    let device = session.devices.get_mut(&id).ok_or("Device is not live")?;
                    device
                        .reload_current()
                        .err()
                        .map(|_| id)
                        .into_iter()
                        .collect()
                } else {
                    let address = session
                        .destination
                        .as_ref()
                        .ok_or("Confirm the shared address first")?;
                    navigate_all(&mut session.devices, address)
                };
                Ok(json!({"skipped":skipped}))
            }
            "responsive-status" => {
                let mut devices = Vec::new();
                for (&id, device) in &session.devices {
                    let status = device.preview.navigation.lock().map_err(error)?;
                    devices.push(json!({"id":id,"epoch":status.epoch,"loading":status.loading,"failed":status.failed,"visible":device.visible}));
                }
                Ok(json!(devices))
            }
            "responsive-sync" => {
                let config: SyncConfig =
                    serde_json::from_value(data["config"].clone()).map_err(error)?;
                session
                    .sync
                    .configure(config, session.shared, &session.devices)?;
                Ok(Value::Null)
            }
            "responsive-tick" => {
                let event = session.sync.tick(&mut session.devices)?;
                if let Some(url) = event["followed"].as_str() {
                    session.destination = Some(http(url)?);
                }
                Ok(event)
            }
            "responsive-capture" => capture(app, require_device(session, data)?),
            "responsive-fixture" if fixture_root().is_some() => {
                fixture(app, require_device(session, data)?, data)
            }
            _ => Err("Unknown Responsive Workspace action".into()),
        }
    }
}

fn navigate_all(devices: &mut BTreeMap<u32, DeviceView>, address: &Url) -> Vec<u32> {
    devices
        .iter_mut()
        .filter_map(|(&id, device)| device.navigate(address).err().map(|_| id))
        .collect()
}

fn capture(app: &AppHandle, device: &DeviceView) -> Result<Value> {
    if !device.visible {
        return Err("Scroll the device into view before capture".into());
    }
    let status = device.preview.navigation.lock().map_err(error)?;
    if status.loading || status.failed {
        return Err("Wait for the preview to finish loading".into());
    }
    let epoch = status.epoch;
    drop(status);
    if !permitted(&device.preview.view.url().map_err(error)?) {
        return Err("Open a website in this preview before capture".into());
    }
    let layout = cdp(&device.preview.view, "Page.getLayoutMetrics", json!({}))?;
    let viewport = &layout["cssLayoutViewport"];
    let png = cdp(
        &device.preview.view,
        "Page.captureScreenshot",
        json!({
            "format":"png","captureBeyondViewport":true,"clip":{
                "x":viewport["pageX"],"y":viewport["pageY"],"width":device.settings.width,
                "height":device.settings.height,"scale":1
            }
        }),
    )?;
    let encoded = png["data"]
        .as_str()
        .filter(|data| data.len() <= 140 * 1024 * 1024)
        .ok_or("Screenshot exceeds the capture budget")?;
    let bytes = crate::STANDARD.decode(encoded).map_err(error)?;
    if bytes.len() < 24 || !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("WebView2 did not return a PNG".into());
    }
    let width = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
    let window = app.get_window("main").ok_or("Main window closed")?;
    let path = if let Some(root) = fixture_root() {
        Some(root.join("responsive-device.png"))
    } else {
        rfd::FileDialog::new()
            .set_parent(&window)
            .add_filter("PNG image", &["png"])
            .set_file_name("responsive-preview.png")
            .save_file()
    };
    if let Some(path) = path {
        if device.preview.navigation.lock().map_err(error)?.epoch != epoch {
            return Err("Page changed before the screenshot was saved".into());
        }
        std::fs::write(path, bytes).map_err(error)?;
        Ok(json!({"saved":true,"width":width,"height":height}))
    } else {
        Ok(json!({"saved":false}))
    }
}

fn fixture(app: &AppHandle, device: &DeviceView, data: &Value) -> Result<Value> {
    let url = device.preview.view.url().map_err(error)?;
    if url.origin().ascii_serialization() != "http://127.0.0.1:4319"
        || !matches!(
            url.path(),
            "/responsive"
                | "/responsive-next"
                | "/sync-site"
                | "/sync-site/next"
                | "/sync-site/spa"
        )
    {
        return Err("Action only available on the isolated Responsive fixture".into());
    }
    let result=match data["operation"].as_str() {
        Some("read") => cdp(&device.preview.view,"Runtime.evaluate",json!({"expression":
            "({width:innerWidth,height:innerHeight,dpr:devicePixelRatio,hits:window.hits,unsafe:window.unsafeHits,scroll:scrollY,text:document.querySelector('#sample')?.value,cookie:document.cookie,storage:localStorage.getItem('workspace-qa'),url:location.pathname,load:performance.timeOrigin,agent:navigator.userAgent})",
            "returnByValue":true
        }))?["result"]["value"].clone(),
        Some("focus") => {
            device.preview.view.set_focus().map_err(error)?;
            Value::Null
        }
        Some("click")|Some("unsafe-click")|Some("next-click")|Some("spa-click")|Some("sensitive-click") => {
            let scale=device.position.ok_or("Fixture position missing")?.0.scale;
            let (x,y)=match data["operation"].as_str(){Some("click")=>(140.0,120.0),Some("next-click")=>(120.0,269.0),Some("spa-click")=>(120.0,309.0),Some("sensitive-click")=>(120.0,349.0),_=>(140.0,220.0)};
            crate::fixture_click_scaled(&device.preview.view,scale,x,y)?
        }
        Some("scroll")|Some("top")|Some("type")|Some("seed") => {
            let expression=match data["operation"].as_str(){
                Some("scroll")=>"scrollTo(0,850)",
                Some("top")=>"scrollTo(0,0)",
                Some("type")=>"document.querySelector('#sample').focus()",
                _=>"localStorage.setItem('workspace-qa','sentinel');document.cookie='qaFixture=sentinel; Path=/'"
            };
            cdp(&device.preview.view,"Runtime.evaluate",json!({"expression":expression}))?;
            if data["operation"]=="type" {
                cdp(&device.preview.view,"Input.insertText",json!({"text":"Fixture 42"}))?;
            }
            Value::Null
        }
        Some("capture") => capture(app,device)?,
        _=>return Err("Unknown Responsive fixture action".into()),
    };
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_destination_minimizes_session_data() {
        let (url, review) =
            initial_address(&http("https://example.test/dashboard?q=private#fragment").unwrap())
                .unwrap();
        assert_eq!(url.as_str(), "https://example.test/dashboard");
        assert!(review);
        let (url, review) =
            initial_address(&http("https://example.test/reset/token/abc").unwrap()).unwrap();
        assert_eq!(url.as_str(), "https://example.test/");
        assert!(review);
        assert!(http("https://user:pass@example.test/").is_err());
        let address = http("https://www.youtube.com/watch?v=M7ABC_42&t=90s").unwrap();
        assert_eq!(initial_address(&address).unwrap(), (address, false));
    }
}
