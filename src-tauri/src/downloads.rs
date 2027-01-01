use crate::{error, productivity, Result};
use serde_json::{json, Value};
use std::{cell::RefCell, path::PathBuf, sync::mpsc, time::Duration};
use tauri::AppHandle;
use webview2_com::{take_pwstr, DownloadStartingEventHandler, Microsoft::Web::WebView2::Win32::*};
use windows_core::Interface;

struct Download {
    id: u64,
    tab: String,
    profile: crate::Profile,
    operation: Option<ICoreWebView2DownloadOperation>,
    snapshot: Value,
    path: Option<PathBuf>,
}

#[derive(Default)]
struct Transfers {
    next: u64,
    entries: Vec<Download>,
}

thread_local! { static DOWNLOADS: RefCell<Transfers> = RefCell::new(Transfers::default()); }

pub unsafe fn subscribe(
    core: &ICoreWebView2,
    tab: String,
    profile: crate::Profile,
) -> windows_core::Result<i64> {
    let handler = DownloadStartingEventHandler::create(Box::new(move |_, args| {
        if let Some(args) = args {
            if let Some(directory) = productivity::test_exports() {
                let number = DOWNLOADS.with_borrow(|registry| registry.next + 1);
                let destination = directory.join(format!("test-download-{number}.bin"));
                args.SetResultFilePath(&windows_core::HSTRING::from(destination.as_os_str()))?;
                args.SetHandled(true)?;
            }
            let operation = args.DownloadOperation()?;
            DOWNLOADS.with_borrow_mut(|registry| {
                registry.next += 1;
                let mut entry = Download {
                    id: registry.next,
                    tab: tab.clone(),
                    profile,
                    operation: Some(operation),
                    snapshot: Value::Null,
                    path: None,
                };
                let _ = entry.update();
                registry.entries.push(entry);
                for item in &mut registry.entries {
                    let _ = item.update();
                }
                while registry.entries.len() > 100 {
                    let Some(index) = registry
                        .entries
                        .iter()
                        .position(|item| item.operation.is_none())
                    else {
                        break;
                    };
                    registry.entries.remove(index);
                }
            });
        }
        Ok(())
    }));
    let mut token = 0;
    core.cast::<ICoreWebView2_4>()?
        .add_DownloadStarting(&handler, &mut token)?;
    Ok(token)
}

impl Download {
    fn update(&mut self) -> windows_core::Result<()> {
        let Some(operation) = &self.operation else {
            return Ok(());
        };
        unsafe {
            let (mut state, mut received, mut total, mut path, mut reason) = Default::default();
            operation.State(&mut state)?;
            operation.BytesReceived(&mut received)?;
            operation.TotalBytesToReceive(&mut total)?;
            operation.ResultFilePath(&mut path)?;
            operation.InterruptReason(&mut reason)?;
            let path = PathBuf::from(take_pwstr(path));
            let running = state == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
            let (status, failed) = if running {
                ("downloading", None)
            } else if state == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
                ("completed", None)
            } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED {
                ("cancelled", None)
            } else {
                ("interrupted", Some(reason.0))
            };
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("Download");
            self.snapshot = json!({"id":self.id,"name":name,"state":status,"received":received,"total":(total>=0).then_some(total),"reason":failed});
            if status == "completed" {
                self.path = Some(path);
            }
            if !running {
                self.operation = None;
            }
            Ok(())
        }
    }
}

pub fn action(
    app: &AppHandle,
    profile: crate::Profile,
    action: &str,
    data: &Value,
) -> Result<Value> {
    let action = action.to_string();
    let id = data["downloadId"].as_u64();
    let tab = data["id"].as_str().map(str::to_owned);
    let (send, receive) = mpsc::channel();
    app.run_on_main_thread(move || {
        let result = DOWNLOADS.with_borrow_mut(|registry| -> Result<Value> {
            for item in &mut registry.entries {
                let _ = item.update();
            }
            if action == "download-active" {
                return Ok(json!(registry.entries.iter().any(|item| Some(
                    item.tab.as_str()
                ) == tab
                    .as_deref()
                    && item.operation.is_some())));
            }
            let mut entries = registry
                .entries
                .iter_mut()
                .filter(|item| item.profile == profile);
            if action == "downloads" {
                return Ok(json!(entries
                    .rev()
                    .filter_map(|item| (!item.snapshot.is_null()).then(|| item.snapshot.clone()))
                    .collect::<Vec<_>>()));
            }
            let item = entries
                .find(|item| Some(item.id) == id)
                .ok_or("Download is no longer available")?;
            if action == "cancel-download" {
                let operation = item.operation.as_ref().ok_or("Download already ended")?;
                unsafe { operation.Cancel() }.map_err(error)?;
                item.update().map_err(error)?;
                return Ok(Value::Null);
            }
            let path = item
                .path
                .as_deref()
                .ok_or("Download has no completed local file")?;
            productivity::show_in_explorer(path, true)
        });
        let _ = send.send(result);
    })
    .map_err(error)?;
    receive
        .recv_timeout(Duration::from_secs(8))
        .map_err(error)?
}
