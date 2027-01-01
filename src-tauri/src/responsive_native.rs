use crate::{cdp, error, permitted, responsive_follow::FollowObserver, with_core, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{
    webview::{NewWindowResponse, WebviewBuilder},
    AppHandle, LogicalPosition, LogicalSize, Manager, Rect, Url, Webview, WebviewUrl,
};
use webview2_com::{
    take_pwstr, DownloadStartingEventHandler, FocusChangedEventHandler,
    Microsoft::Web::WebView2::Win32::*, NavigationCompletedEventHandler,
    NavigationStartingEventHandler,
};
use windows::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::{ClientToScreen, CreateRectRgn, DeleteObject, SetWindowRgn},
    UI::{
        HiDpi::GetDpiForWindow,
        WindowsAndMessaging::{GetClientRect, GetWindowRect, IsChild},
    },
};
use windows_core::{Interface, HRESULT};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub(crate) struct BoxRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl BoxRect {
    pub(crate) fn checked(self) -> Result<Self> {
        if !(-50000..=50000).contains(&self.x)
            || !(-50000..=50000).contains(&self.y)
            || !(1..=4096).contains(&self.width)
            || !(1..=4096).contains(&self.height)
        {
            return Err("Invalid preview geometry".into());
        }
        Ok(self)
    }

    fn right(self) -> i32 {
        self.x + self.width
    }
    fn bottom(self) -> i32 {
        self.y + self.height
    }

    fn overlaps(self, other: Self) -> bool {
        self.x.max(other.x) < self.right().min(other.right())
            && self.y.max(other.y) < self.bottom().min(other.bottom())
    }
}

pub(crate) struct Preview {
    pub view: Webview,
    pub hwnd: isize,
    download_token: i64,
    navigation_tokens: (i64, i64),
    pub navigation: Arc<Mutex<Navigation>>,
    pub follow: FollowObserver,
    focused_at: Arc<Mutex<Option<Instant>>>,
    focus_token: i64,
    shown: AtomicBool,
}

#[derive(Default)]
pub(crate) struct Navigation {
    pub epoch: u64,
    pub loading: bool,
    pub failed: bool,
}

fn invalid() -> windows_core::Error {
    HRESULT(0x80070057u32 as i32).into()
}

fn verify_profile(
    core: &ICoreWebView2,
    profile_id: [u8; 16],
    folder: &Path,
) -> windows_core::Result<()> {
    unsafe {
        let profile = core.cast::<ICoreWebView2_13>()?.Profile()?;
        let mut private = Default::default();
        profile.IsInPrivateModeEnabled(&mut private)?;
        let mut name = Default::default();
        profile.ProfileName(&mut name)?;
        let expected: String = profile_id
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        if !private.as_bool() || take_pwstr(name) != expected {
            return Err(invalid());
        }
        let env = core
            .cast::<ICoreWebView2_2>()?
            .Environment()?
            .cast::<ICoreWebView2Environment7>()?;
        let mut path = Default::default();
        env.UserDataFolder(&mut path)?;
        let actual = PathBuf::from(take_pwstr(path))
            .canonicalize()
            .map_err(windows_core::Error::from)?;
        if actual != folder {
            return Err(invalid());
        }
        let settings = core.Settings()?;
        let convenience = settings.cast::<ICoreWebView2Settings4>()?;
        convenience.SetIsPasswordAutosaveEnabled(false)?;
        convenience.SetIsGeneralAutofillEnabled(false)?;
        settings.SetAreDefaultScriptDialogsEnabled(false)?;
        settings.SetIsZoomControlEnabled(false)?;
    }
    Ok(())
}

impl Preview {
    pub(crate) fn open(
        app: &AppHandle,
        label: &str,
        folder: &Path,
        profile: [u8; 16],
    ) -> Result<Self> {
        let folder = folder.canonicalize().map_err(error)?;
        let host = app.get_window("main").ok_or("Missing workspace window")?;
        let builder = WebviewBuilder::new(
            label,
            WebviewUrl::External(Url::parse("about:blank").unwrap()),
        )
        .data_directory(folder.clone())
        .profile_identifier(profile)
        .incognito(true)
        .on_navigation(|url| url.as_str() == "about:blank" || permitted(url))
        // Responsive Workspace previews stay isolated: popups must not open product tabs.
        .on_new_window(|_, _| NewWindowResponse::Deny);
        let view = host
            .add_child(
                builder,
                LogicalPosition::new(-10000, -10000),
                LogicalSize::new(1, 1),
            )
            .map_err(error)?;
        let navigation = Arc::new(Mutex::new(Navigation::default()));
        let status = navigation.clone();
        let focused_at = Arc::new(Mutex::new(None));
        let initialize = (|| {
            view.hide().map_err(error)?;
            let hwnd = crate::child_hwnd(&view)?;
            let tokens = with_core(&view, move |core| unsafe {
                verify_profile(&core, profile, &folder)?;
                let handler = DownloadStartingEventHandler::create(Box::new(|_, args| {
                    if let Some(args) = args {
                        args.SetHandled(true)?;
                        args.SetCancel(true)?;
                    }
                    Ok(())
                }));
                let mut token = 0;
                core.cast::<ICoreWebView2_4>()?
                    .add_DownloadStarting(&handler, &mut token)?;
                let start_state = status.clone();
                let starting = NavigationStartingEventHandler::create(Box::new(move |_, _| {
                    if let Ok(mut state) = start_state.lock() {
                        state.epoch += 1;
                        state.loading = true;
                        state.failed = false;
                    }
                    Ok(())
                }));
                let completed =
                    NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                        let mut success = Default::default();
                        if let Some(args) = args {
                            args.IsSuccess(&mut success)?;
                        }
                        if let Ok(mut state) = status.lock() {
                            state.loading = false;
                            state.failed = !success.as_bool();
                        }
                        Ok(())
                    }));
                let (mut start, mut complete) = (0, 0);
                core.add_NavigationStarting(&starting, &mut start)?;
                core.add_NavigationCompleted(&completed, &mut complete)?;
                Ok((token, start, complete))
            })
            .map_err(|reason| {
                format!("WebView2 could not verify the isolated QA profile: {reason}")
            })?;
            let focus_state = focused_at.clone();
            let (send, receive) = mpsc::channel();
            view.with_webview(move |platform| {
                let handler = FocusChangedEventHandler::create(Box::new(move |_, _| {
                    if let Ok(mut focused) = focus_state.lock() {
                        *focused = Some(Instant::now());
                    }
                    Ok(())
                }));
                let mut token = 0;
                let result = unsafe { platform.controller().add_GotFocus(&handler, &mut token) };
                let _ = send.send(result.map(|_| token).map_err(error));
            })
            .map_err(error)?;
            let focus_token = receive
                .recv_timeout(Duration::from_secs(5))
                .map_err(error)??;
            Ok((hwnd, tokens, focus_token))
        })();
        match initialize {
            Ok((hwnd, (download_token, start, complete), focus_token)) => Ok(Self {
                view,
                hwnd,
                download_token,
                navigation_tokens: (start, complete),
                navigation,
                follow: FollowObserver::default(),
                focused_at,
                focus_token,
                shown: AtomicBool::new(false),
            }),
            Err(reason) => {
                let _ = view.close();
                Err(reason)
            }
        }
    }

    pub(crate) fn attach_follow(&mut self) -> Result<()> {
        let navigation = Arc::downgrade(&self.navigation);
        self.follow.attach(&self.view, move || {
            navigation.upgrade().and_then(|navigation| {
                navigation
                    .lock()
                    .ok()
                    .and_then(|state| (!state.loading && !state.failed).then_some(state.epoch))
            })
        })
    }

    pub(crate) fn focused_at(&self) -> Option<Instant> {
        self.focused_at.lock().ok().and_then(|focus| *focus)
    }

    pub(crate) fn place(&self, bounds: BoxRect, clip: BoxRect) -> Result<bool> {
        let bounds = bounds.checked()?;
        let clip = clip.checked()?;
        if !bounds.overlaps(clip) {
            self.show(false)?;
            return Ok(false);
        }
        self.view
            .set_bounds(Rect {
                position: LogicalPosition::new(bounds.x, bounds.y).into(),
                size: LogicalSize::new(bounds.width, bounds.height).into(),
            })
            .map_err(error)?;
        let host = self.view.window();
        let hwnd = self.hwnd;
        let (send, receive) = mpsc::channel::<Result<bool>>();
        self.view
            .with_webview(move |_| {
                let result = (|| {
                    let host = host.hwnd().map_err(error)?;
                    let child = HWND(hwnd as _);
                    if !unsafe { IsChild(host, child) }.as_bool() {
                        return Err("Preview window was replaced".into());
                    }
                    let mut origin = POINT::default();
                    let mut child_rect = RECT::default();
                    let mut client = RECT::default();
                    unsafe {
                        if !ClientToScreen(host, &mut origin).as_bool() {
                            return Err("Cannot locate workspace window".into());
                        }
                        GetWindowRect(child, &mut child_rect).map_err(error)?;
                        GetClientRect(host, &mut client).map_err(error)?;
                    }
                    let dpi = f64::from(unsafe { GetDpiForWindow(host) }) / 96.0;
                    let near = |v: i32| (f64::from(v) * dpi).ceil() as i32;
                    let far = |v: i32| (f64::from(v) * dpi).floor() as i32;
                    let left = (origin.x + near(clip.x).max(0) - child_rect.left).max(0);
                    let top = (origin.y + near(clip.y).max(0) - child_rect.top).max(0);
                    let right = (origin.x + far(clip.right()).min(client.right) - child_rect.left)
                        .min(child_rect.right - child_rect.left);
                    let bottom = (origin.y + far(clip.bottom()).min(client.bottom)
                        - child_rect.top)
                        .min(child_rect.bottom - child_rect.top);
                    if left >= right || top >= bottom {
                        return Ok(false);
                    }
                    let region = unsafe { CreateRectRgn(left, top, right, bottom) };
                    if region.is_invalid() {
                        return Err("Cannot allocate preview clipping region".into());
                    }
                    if unsafe { SetWindowRgn(child, Some(region), true) } == 0 {
                        let _ = unsafe { DeleteObject(region.into()) };
                        return Err("Cannot apply preview clipping region".into());
                    }
                    Ok(true)
                })();
                let _ = send.send(result);
            })
            .map_err(error)?;
        let visible = receive
            .recv_timeout(Duration::from_secs(5))
            .map_err(error)??;
        self.show(visible)?;
        Ok(visible)
    }

    pub(crate) fn show(&self, visible: bool) -> Result<()> {
        if visible != self.shown.load(Ordering::Relaxed) {
            if visible {
                self.view.show()
            } else {
                self.view.hide()
            }
            .map_err(error)?;
            self.shown.store(visible, Ordering::Relaxed);
        }
        Ok(())
    }

    #[cfg(feature = "phase2-spike")]
    pub(crate) fn region(&self) -> [i32; 4] {
        let mut rect = RECT::default();
        let _ = unsafe {
            windows::Win32::Graphics::Gdi::GetWindowRgnBox(HWND(self.hwnd as _), &mut rect)
        };
        [rect.left, rect.top, rect.right, rect.bottom]
    }

    pub(crate) fn close(&self) -> Result<()> {
        let token = self.download_token;
        let (start, complete) = self.navigation_tokens;
        let focus = self.focus_token;
        let follow = self.follow.tokens();
        let _ = self.view.hide();
        let _ = self.view.with_webview(move |platform| unsafe {
            let _ = platform.controller().remove_GotFocus(focus);
        });
        let _ = with_core(&self.view, move |core| unsafe {
            FollowObserver::detach(&core, &follow);
            let _ = core.remove_NavigationStarting(start);
            let _ = core.remove_NavigationCompleted(complete);
            core.cast::<ICoreWebView2_4>()?
                .remove_DownloadStarting(token)
        });
        self.view.close().map_err(error)
    }

    pub(crate) fn evaluate(&self, context: u64, expression: &str) -> Result<Value> {
        let result = cdp(
            &self.view,
            "Runtime.evaluate",
            json!({"contextId":context,"expression":expression,"returnByValue":true}),
        )?;
        if result.get("exceptionDetails").is_some() {
            return Err("The preview document changed".into());
        }
        Ok(result["result"]["value"].clone())
    }
}
