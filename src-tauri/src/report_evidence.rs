use crate::{cdp, error, permitted, qa_capture, screenshot, Events, Profile, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::{
    collections::{HashSet, VecDeque},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Url, Webview};

const MAX_SCREENSHOT: usize = 4 * 1024 * 1024;
const MAX_RECORDS: usize = 20;
static NEXT_TOKEN: AtomicU64 = AtomicU64::new(1);

pub(crate) struct Draft {
    token: u64,
    pub(crate) profile: Profile,
    pub(crate) tab: String,
    pub(crate) generation: u64,
    pub(crate) page: Url,
    context: Value,
    entries: Vec<Value>,
    png: Option<Vec<u8>>,
}

pub(crate) struct Selection<'a> {
    pub context: &'a Value,
    entries: Vec<&'a Value>,
    png: Option<&'a [u8]>,
}

fn console_location(row: &Value) -> Option<String> {
    let frame = row["stack"]
        .as_array()
        .and_then(|frames| frames.iter().find(|frame| frame["url"].is_string()))
        .unwrap_or(&row["source"]);
    let mut url = frame["url"].as_str().and_then(qa_capture::safe_url)?;
    if let Some(line) = frame["line"]
        .as_u64()
        .and_then(|value| value.checked_add(1))
    {
        use std::fmt::Write;
        let _ = write!(url, ":{line}");
        if let Some(column) = frame["column"]
            .as_u64()
            .and_then(|value| value.checked_add(1))
        {
            let _ = write!(url, ":{column}");
        }
    }
    Some(url)
}

fn records<'a>(candidates: impl Iterator<Item = &'a Value>) -> Vec<Value> {
    let mut network = VecDeque::new();
    let mut console: VecDeque<Value> = VecDeque::new();
    for row in candidates {
        let time = &row["timestamp"];
        let time = time.as_f64().filter(|value| value.is_finite());
        let entry = match row["event"].as_str() {
            Some("Runtime.consoleAPICalled" | "Runtime.exceptionThrown")
                if row["level"] == "error" =>
            {
                let Some(message) = row["message"].as_str() else {
                    continue;
                };
                let label = qa_capture::safe_console_message(message);
                if label.trim().is_empty() {
                    continue;
                }
                let source = console_location(row);
                let target = row["target"]
                    .as_str()
                    .filter(|target| *target == "child")
                    .unwrap_or("page");
                let previous = console
                    .iter()
                    .position(|entry| {
                        entry["label"] == label
                            && entry["source"].as_str() == source.as_deref()
                            && entry["target"] == target
                    })
                    .and_then(|index| console.remove(index));
                let occurrences = previous
                    .as_ref()
                    .and_then(|entry| entry["occurrences"].as_u64())
                    .unwrap_or(0)
                    + 1;
                console.push_back(json!({"kind":"console","label":label,"timestamp":time,
                    "source":source,"target":target,"occurrences":occurrences}));
                continue;
            }
            Some("Network.responseReceived" | "Network.loadingFailed") => {
                let status = row["status"]
                    .as_u64()
                    .filter(|status| (400..=599).contains(status));
                let failure = row["failure"].as_str().map(qa_capture::safe_text);
                if status.is_none() && failure.is_none() {
                    continue;
                }
                let url = row["url"]
                    .as_str()
                    .and_then(qa_capture::safe_url)
                    .unwrap_or_else(|| "Request URL unavailable".into());
                let method = row["method"]
                    .as_str()
                    .filter(|method| {
                        matches!(
                            *method,
                            "GET" | "POST" | "PATCH" | "PUT" | "DELETE" | "OPTIONS" | "HEAD"
                        )
                    })
                    .unwrap_or("");
                let result = status
                    .map(|status| status.to_string())
                    .or(failure)
                    .unwrap_or_default();
                json!({"kind":"network","label":format!("{method} {url} · {result}").trim(),"timestamp":time})
            }
            _ => continue,
        };
        if network.len() == MAX_RECORDS / 2 {
            network.pop_front();
        }
        network.push_back(entry);
    }
    console.drain(..console.len().saturating_sub(MAX_RECORDS / 2));
    let mut records: Vec<_> = network.into_iter().chain(console).collect();
    for (index, row) in records.iter_mut().enumerate() {
        row["key"] = json!(index + 1);
    }
    records
}

impl Draft {
    pub(crate) fn prepare(
        app: &AppHandle,
        view: &Webview,
        events: &Events,
        profile: Profile,
        screenshot_requested: bool,
    ) -> Result<(Self, Value)> {
        let page = view.url().map_err(error)?;
        if !permitted(&page) {
            return Err("Open a website to collect report evidence".into());
        }
        let (generation, entries) = {
            let state = events.lock().map_err(error)?;
            if state.profile != Some(profile)
                || state
                    .navigation
                    .as_ref()
                    .is_none_or(|value| value["success"] != true)
            {
                return Err("Wait for the active page to finish loading".into());
            }
            (
                state.navigation_generation,
                records(state.inspector.document_records(state.document_event_start)),
            )
        };
        let metrics = cdp(view, "Page.getLayoutMetrics", json!({}))?;
        let viewport = &metrics["cssLayoutViewport"];
        let about = crate::productivity::about(app)?;
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(error)?
            .as_millis() as u64;
        let context = json!({"url":qa_capture::safe_url(page.as_str()),"capturedAt":timestamp,
            "os":"Windows","appVersion":about["version"],"webviewVersion":about["runtime"],
            "width":viewport["clientWidth"].as_u64(),"height":viewport["clientHeight"].as_u64()});
        let (png, preview) = if screenshot_requested {
            let (capture, preview) = screenshot::Capture::take_page(view)?;
            (
                Some(capture.into_page_png(MAX_SCREENSHOT)?),
                Some(preview["src"].clone()),
            )
        } else {
            (None, None)
        };
        if view.url().map_err(error)? != page
            || events.lock().map_err(error)?.navigation_generation != generation
        {
            return Err("The page changed during evidence capture. Try again.".into());
        }
        let token = NEXT_TOKEN.fetch_add(1, Ordering::Relaxed);
        let response =
            json!({"token":token,"context":context,"entries":entries,"screenshot":preview});
        Ok((
            Self {
                token,
                profile,
                tab: view.label().into(),
                generation,
                page,
                context,
                entries,
                png,
            },
            response,
        ))
    }

    pub(crate) fn matches(&self, token: u64, profile: Profile) -> bool {
        self.token == token && self.profile == profile
    }

    pub(crate) fn select(&self, data: &Value) -> Result<Selection<'_>> {
        let selected = data["selectedEvidence"]
            .as_array()
            .ok_or("Invalid evidence selection")?;
        if selected.len() > MAX_RECORDS {
            return Err("Too many evidence records".into());
        }
        let mut keys = HashSet::new();
        let mut entries = Vec::new();
        for key in selected {
            let key = key
                .as_u64()
                .filter(|key| *key > 0 && *key <= self.entries.len() as u64)
                .ok_or("Selected evidence is no longer available")?;
            if keys.insert(key) {
                entries.push(&self.entries[key as usize - 1]);
            }
        }
        let png = match data["includeScreenshot"].as_bool() {
            Some(true) => Some(
                self.png
                    .as_deref()
                    .ok_or("Screenshot is no longer available")?,
            ),
            Some(false) => None,
            None => return Err("Invalid screenshot selection".into()),
        };
        Ok(Selection {
            context: &self.context,
            entries,
            png,
        })
    }
}

pub(crate) fn items(db: &Connection, id: i64) -> Result<Vec<Value>> {
    let mut statement = db.prepare("SELECT id, kind, label, timestamp FROM bug_report_evidence WHERE report_id=?1 ORDER BY id").map_err(error)?;
    let result = statement.query_map([id], |row| Ok(json!({"key":row.get::<_,i64>(0)?,
        "kind":row.get::<_,String>(1)?,"label":row.get::<_,String>(2)?,"timestamp":row.get::<_,Option<f64>>(3)?})))
        .map_err(error)?.collect::<rusqlite::Result<Vec<_>>>().map_err(error)?;
    Ok(result)
}

pub(crate) fn add(db: &Connection, id: i64, selection: Selection<'_>) -> Result<()> {
    for entry in selection.entries {
        let mut label = entry["label"].as_str().unwrap_or_default().to_owned();
        if entry["kind"] == "console" {
            use std::fmt::Write;
            if let Some(count) = entry["occurrences"].as_u64().filter(|count| *count > 1) {
                let _ = write!(label, "\nOccurrences: {count}");
            }
            if let Some(source) = entry["source"].as_str() {
                let _ = write!(label, "\nSource: {source}");
            }
        }
        db.execute(
            "INSERT INTO bug_report_evidence(report_id,kind,label,timestamp) VALUES(?1,?2,?3,?4)",
            params![
                id,
                entry["kind"].as_str(),
                label,
                entry["timestamp"].as_f64()
            ],
        )
        .map_err(error)?;
    }
    if let Some(png) = selection.png {
        db.execute("INSERT INTO bug_report_evidence(report_id,kind,label,png) VALUES(?1,'screenshot','Viewport screenshot',?2)",
            params![id,png]).map_err(error)?;
    }
    Ok(())
}

pub(crate) fn remove(db: &Connection, id: i64, data: &Value) -> Result<()> {
    let Some(keys) = data.get("removeEvidence") else {
        return Ok(());
    };
    let keys = keys
        .as_array()
        .filter(|keys| keys.len() <= MAX_RECORDS + 1)
        .ok_or("Invalid evidence removal")?;
    for key in keys {
        let key = key
            .as_i64()
            .filter(|key| *key > 0)
            .ok_or("Invalid evidence ID")?;
        db.execute(
            "DELETE FROM bug_report_evidence WHERE report_id=?1 AND id=?2",
            params![id, key],
        )
        .map_err(error)?;
    }
    Ok(())
}

pub(crate) fn attachment(db: &Connection, id: i64, key: i64) -> Result<Value> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    Ok(
        json!({"src":format!("data:image/png;base64,{}",STANDARD.encode(attachment_bytes(db,id,key)?))}),
    )
}

pub(crate) fn attachment_bytes(db: &Connection, id: i64, key: i64) -> Result<Vec<u8>> {
    let bytes: Vec<u8> = db.query_row("SELECT png FROM bug_report_evidence WHERE report_id=?1 AND id=?2 AND kind='screenshot' AND length(png)<=?3",
        params![id,key,MAX_SCREENSHOT as i64],|row| row.get(0)).optional().map_err(error)?.ok_or("Screenshot not found")?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_repeated_errors_by_location_and_keeps_syntax_diagnostics() {
        let exception = |text: &str, line| {
            json!({
                "event":"Runtime.exceptionThrown","level":"error","message":text,
                "source":{"url":"https://site.test/app.js?token=fixture-hidden","line":line,"column":4}
            })
        };
        let data = [
            exception("Uncaught ReferenceError: current is not defined", 12),
            exception("Uncaught ReferenceError: current is not defined", 12),
            exception("Uncaught ReferenceError: current is not defined", 35),
            exception("Uncaught SyntaxError: Unexpected token '}'", 72),
            exception("Authorization: Bearer fixture-hidden", 72),
        ];
        let items = records(data.iter());
        assert_eq!(items.len(), 4);
        assert_eq!(items[0]["occurrences"], 2);
        assert_eq!(items[0]["source"], "https://site.test/app.js:13:5");
        assert_eq!(items[1]["occurrences"], 1);
        assert_eq!(items[2]["label"], "SyntaxError: Unexpected token '}'");
        assert_eq!(items[3]["label"], "[redacted]");
        assert!(!serde_json::to_string(&items)
            .unwrap()
            .contains("fixture-hidden"));
    }
}
