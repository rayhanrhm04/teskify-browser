use crate::{cdp_session, error, Events, Result};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use tauri::{Url, Webview};

pub const PREVIEW_BYTES: u64 = 8192;
pub fn network_options() -> Value {
    json!({"maxTotalBufferSize":262144,"maxResourceBufferSize":16384,"maxPostDataSize":8193})
}

#[derive(Default)]
pub struct Capture {
    next: u64,
    requests: HashMap<(String, String), Request>,
    children: HashSet<String>,
    pub previewing: bool,
}

struct Request {
    key: u64,
    request_type: Option<String>,
    response_type: Option<String>,
    complete: bool,
    extra: Option<ExtraHeaders>,
}

#[derive(Default)]
struct ExtraHeaders {
    confirmed: bool,
    request: Option<Value>,
    response: Option<Value>,
}

fn normalized(key: &str) -> String {
    key.chars()
        .filter(char::is_ascii_alphanumeric)
        .flat_map(char::to_lowercase)
        .collect()
}

pub(crate) fn sensitive(key: &str) -> bool {
    let name = normalized(key);
    [
        "password",
        "passwd",
        "secret",
        "token",
        "credential",
        "apikey",
        "authorization",
        "cookie",
        "session",
        "privatekey",
        "signature",
    ]
    .iter()
    .any(|word| name.contains(word))
        || matches!(name.as_str(), "key" | "code" | "auth" | "sid" | "otp")
}

pub fn safe_url(raw: &str) -> Option<String> {
    let url = Url::parse(raw).ok().filter(crate::permitted)?;
    let mut previous_sensitive = false;
    let path: Vec<_> = url
        .path()
        .split('/')
        .map(|part| {
            let hidden = previous_sensitive
                || part.contains(['%', '@'])
                || (part.len() >= 24
                    && part
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.')));
            previous_sensitive = !part.is_empty() && sensitive(part);
            if hidden {
                "[redacted]"
            } else {
                part
            }
        })
        .collect();
    Some(
        format!("{}{}", url.origin().ascii_serialization(), path.join("/"))
            .chars()
            .take(380)
            .collect(),
    )
}

pub(crate) fn safe_console_message(raw: &str) -> String {
    let first_line = raw.lines().next().unwrap_or_default();
    let diagnostic = first_line.strip_prefix("Uncaught ").unwrap_or(first_line);
    if let Some(symbol) = diagnostic
        .strip_prefix("SyntaxError: Unexpected token '")
        .and_then(|value| value.strip_suffix('\''))
        .filter(|value| value.len() == 1 && b"{}[](),;:.+-*/=<>!?".contains(&value.as_bytes()[0]))
    {
        return format!("SyntaxError: Unexpected token '{symbol}'");
    }
    safe_text(raw)
}

pub fn safe_text(raw: &str) -> String {
    let raw = truncate(raw, 8192);
    let lower = raw.to_ascii_lowercase();
    if [
        "bearer ",
        "basic ",
        "authorization",
        "set-cookie",
        "api_key",
        "api key",
        "api-key",
        "apikey",
        "password",
        "passwd",
        "secret",
        "token",
        "cookie=",
        "cookie:",
        "sessionid",
        "session id",
        "credential",
        "-----begin",
        "eyj",
    ]
    .iter()
    .any(|term| lower.contains(term))
    {
        return "[redacted]".into();
    }
    raw.split_whitespace()
        .map(|part| {
            let token =
                part.trim_matches(|c| matches!(c, '(' | ')' | '<' | '>' | '"' | '\'' | '[' | ']'));
            if token.contains("://") {
                return safe_url(token).unwrap_or_else(|| "[redacted URL]".into());
            }
            if token.contains(['@', '?', '#'])
                || (token.len() >= 24
                    && token
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.')))
            {
                return "[redacted]".into();
            }
            part.to_owned()
        })
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(1200)
        .collect()
}

fn truncate(text: &str, max: usize) -> &str {
    &text[..text.floor_char_boundary(max.min(text.len()))]
}

fn header<'a>(headers: &'a Value, key: &str) -> Option<&'a str> {
    headers
        .as_object()?
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(key))?
        .1
        .as_str()
}

fn headers(raw: &Value) -> Value {
    let Some(raw) = raw.as_object() else {
        return json!([]);
    };
    let mut remaining = 960_usize;
    json!(raw
        .iter()
        .filter(|(name, _)| name.len() <= 48
            && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        .take(12)
        .filter_map(|(name, value)| {
            let name = name.to_ascii_lowercase();
            let allowed = matches!(
                name.as_str(),
                "accept"
                    | "content-type"
                    | "content-length"
                    | "content-encoding"
                    | "cache-control"
                    | "age"
                    | "vary"
            );
            let safe = if allowed {
                safe_text(value.as_str().unwrap_or_default())
                    .chars()
                    .take(72)
                    .collect::<String>()
            } else if name == "location" {
                value
                    .as_str()
                    .and_then(safe_url)
                    .unwrap_or_else(|| "[redacted]".into())
                    .chars()
                    .take(96)
                    .collect()
            } else {
                "[redacted]".into()
            };
            let entry = json!({"name":name,"value":safe});
            remaining = remaining.checked_sub(entry.to_string().len() + 1)?;
            Some(entry)
        })
        .collect::<Vec<_>>())
}

fn mime(value: &str) -> Option<String> {
    let kind = value.split(';').next()?.trim().to_ascii_lowercase();
    (matches!(
        kind.as_str(),
        "application/json" | "application/x-www-form-urlencoded" | "text/plain"
    ) || kind.ends_with("+json"))
    .then_some(kind)
}

fn timing(raw: &Value) -> Value {
    let end = |name: &str| raw[name].as_f64().filter(|n| *n >= 0.0 && n.is_finite());
    let span = |start: &str, end_name: &str| match (end(start), end(end_name)) {
        (Some(a), Some(b)) if b >= a => Some(b - a),
        _ => None,
    };
    json!({"dns":span("dnsStart","dnsEnd"),"connect":span("connectStart","connectEnd"),"tls":span("sslStart","sslEnd"),"ttfb":span("sendEnd","receiveHeadersStart")})
}

impl Capture {
    pub fn clear(&mut self) {
        self.requests.clear();
    }

    pub fn attach(&mut self, session: &str) -> bool {
        self.children.len() < 4 && self.children.insert(session.to_owned())
    }

    pub fn detach(&mut self, session: &str) {
        self.children.remove(session);
        self.requests.retain(|(target, _), _| target != session);
    }

    pub fn enrich(&mut self, name: &str, raw: &Value, session: &str, event: &mut Value) -> bool {
        let Some(id) = raw["requestId"].as_str().filter(|id| id.len() <= 160) else {
            return false;
        };
        let index = (session.to_owned(), id.to_owned());
        if name == "Network.requestWillBeSent" {
            let redirected = !raw["redirectResponse"].is_null();
            if redirected {
                let Some(old) = self.requests.get(&index) else {
                    return false;
                };
                let prior = &raw["redirectResponse"];
                event["redirect"] = json!({"key":old.key,"status":prior["status"],"headers":headers(&prior["headers"]),"timing":timing(&prior["timing"])});
            }
            if self.requests.len() >= 256 && !self.requests.contains_key(&index) {
                if let Some(oldest) = self
                    .requests
                    .iter()
                    .min_by_key(|(_, item)| item.key)
                    .map(|(key, _)| key.clone())
                {
                    self.requests.remove(&oldest);
                }
            }
            self.next += 1;
            let request = &raw["request"];
            let request_type = request["postData"]
                .as_str()
                .filter(|data| data.len() as u64 <= PREVIEW_BYTES)
                .and_then(|_| header(&request["headers"], "content-type"))
                .and_then(mime);
            event["requestHeaders"] = headers(&request["headers"]);
            event["payloadAvailable"] = json!(request_type.is_some());
            self.requests.insert(
                index.clone(),
                Request {
                    key: self.next,
                    request_type,
                    response_type: None,
                    complete: false,
                    extra: (!redirected).then(ExtraHeaders::default),
                },
            );
        }
        let Some(request) = self.requests.get_mut(&index) else {
            return false;
        };
        event["traceKey"] = json!(request.key);
        event["target"] = json!(if session.is_empty() { "page" } else { "child" });
        match name {
            "Network.responseReceived" => {
                let response = &raw["response"];
                let raw_headers = &response["headers"];
                let bounded = header(raw_headers, "content-length")
                    .and_then(|value| value.parse::<u64>().ok())
                    .is_some_and(|size| size <= PREVIEW_BYTES);
                let identity = header(raw_headers, "content-encoding")
                    .is_none_or(|value| value.eq_ignore_ascii_case("identity"));
                request.response_type = (bounded && identity)
                    .then(|| mime(response["mimeType"].as_str().unwrap_or_default()))
                    .flatten();
                event["responseHeaders"] = headers(raw_headers);
                event["timing"] = timing(&response["timing"]);
                event["cached"] = json!(
                    response["fromDiskCache"] == true || response["fromPrefetchCache"] == true
                );
                event["serviceWorker"] = json!(response["fromServiceWorker"] == true);
                if raw["hasExtraInfo"] == true {
                    // ExtraInfo lacks a hop ID. Only release it after a response with no redirects.
                    if let Some(extra) = &mut request.extra {
                        extra.confirmed = true;
                        event["extraRequestHeaders"] = extra.request.take().unwrap_or(Value::Null);
                        event["extraResponseHeaders"] =
                            extra.response.take().unwrap_or(Value::Null);
                    }
                } else {
                    request.extra = None;
                }
            }
            "Network.requestWillBeSentExtraInfo" | "Network.responseReceivedExtraInfo" => {
                let Some(extra) = &mut request.extra else {
                    return false;
                };
                let incoming = headers(&raw["headers"]);
                let request_header = name == "Network.requestWillBeSentExtraInfo";
                if extra.confirmed {
                    let field = if request_header {
                        "extraRequestHeaders"
                    } else {
                        "extraResponseHeaders"
                    };
                    *event = json!({"event":name,"traceKey":request.key,(field):incoming});
                } else {
                    if request_header {
                        extra.request = Some(incoming);
                    } else {
                        extra.response = Some(incoming);
                    }
                    return false;
                }
            }
            "Network.requestServedFromCache" => {
                event["cached"] = json!(true);
            }
            "Network.loadingFinished" => {
                request.complete = true;
                event["previewAvailable"] = json!(request.response_type.is_some());
            }
            "Network.loadingFailed" => {
                event["failure"] = json!(safe_text(
                    raw["errorText"].as_str().unwrap_or("Request failed")
                ));
            }
            _ => {}
        }
        true
    }
}

pub fn console_stack(raw: &Value) -> Value {
    let mut frames = Vec::new();
    let mut trace = raw
        .get("stackTrace")
        .or_else(|| raw["exceptionDetails"].get("stackTrace"));
    while let Some(node) = trace {
        if let Some(calls) = node["callFrames"].as_array() {
            for frame in calls.iter().take(8 - frames.len()) {
                frames.push(json!({"function":safe_text(frame["functionName"].as_str().unwrap_or_default()).chars().take(48).collect::<String>(),
                    "url":frame["url"].as_str().and_then(safe_url).map(|url|url.chars().take(130).collect::<String>()),"line":frame["lineNumber"],"column":frame["columnNumber"]}));
            }
        }
        if frames.len() >= 8 {
            break;
        }
        trace = node.get("parent");
    }
    json!(frames)
}

fn scrub_value(value: &mut Value) {
    match value {
        Value::Object(entries) => {
            for (key, value) in entries {
                if sensitive(key) {
                    *value = json!("[redacted]");
                } else {
                    scrub_value(value);
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                scrub_value(item);
            }
        }
        Value::String(text) => *text = safe_text(text),
        _ => {}
    }
}

fn preview_text(content_type: &str, text: &str) -> Result<String> {
    if content_type == "application/json" || content_type.ends_with("+json") {
        let mut data: Value =
            serde_json::from_str(text).map_err(|_| "Invalid JSON preview".to_owned())?;
        scrub_value(&mut data);
        serde_json::to_string_pretty(&data).map_err(error)
    } else if content_type == "application/x-www-form-urlencoded" {
        let mut url = Url::parse("https://fixture.invalid/").expect("valid form parsing base URL");
        url.set_query(Some(text));
        Ok(url
            .query_pairs()
            .map(|(key, value)| {
                format!(
                    "{}: {}",
                    safe_text(&key),
                    if sensitive(&key) {
                        "[redacted]".into()
                    } else {
                        safe_text(&value)
                    }
                )
            })
            .collect::<Vec<_>>()
            .join("\n"))
    } else {
        Ok(safe_text(text))
    }
}

pub fn preview(view: &Webview, events: &Events, key: u64, body: bool) -> Result<Value> {
    let (session, id, kind) = {
        let mut state = events.lock().map_err(error)?;
        let capture = &mut state.capture;
        if capture.previewing {
            return Err("A preview is already loading".into());
        }
        let ((session, id), request) = capture
            .requests
            .iter()
            .find(|(_, request)| request.key == key)
            .ok_or("Request expired or was redirected")?;
        let kind = if body {
            request.response_type.as_ref().filter(|_| request.complete)
        } else {
            request.request_type.as_ref()
        };
        let details = (
            session.clone(),
            id.clone(),
            kind.ok_or("Preview is unavailable for this request size, type or state")?
                .clone(),
        );
        capture.previewing = true;
        details
    };
    let reply = cdp_session(
        view,
        &session,
        if body {
            "Network.getResponseBody"
        } else {
            "Network.getRequestPostData"
        },
        json!({"requestId":id}),
    );
    let mut state = events.lock().map_err(error)?;
    state.capture.previewing = false;
    if !state
        .capture
        .requests
        .get(&(session, id))
        .is_some_and(|request| request.key == key)
    {
        return Err("Request is no longer available".into());
    }
    drop(state);
    let reply = reply.map_err(|_| "Preview expired or was unavailable in WebView2".to_owned())?;
    if reply["base64Encoded"] == true {
        return Err("Binary previews are not available".into());
    }
    let text = reply[if body { "body" } else { "postData" }]
        .as_str()
        .filter(|text| text.len() as u64 <= PREVIEW_BYTES)
        .ok_or("Preview exceeded the size limit")?;
    let sanitized = preview_text(&kind, text)?;
    Ok(json!({"text":truncate(&sanitized,PREVIEW_BYTES as usize)}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn masks_headers_urls_and_structured_secrets() {
        assert_eq!(
            safe_url("https://test.example/token/abcdef/check?q=private#fragment").unwrap(),
            "https://test.example/token/[redacted]/check"
        );
        let values =
            headers(&json!({"Authorization":"private-value","Content-Type":"application/json"}));
        assert!(!values.to_string().contains("private-value"));
        let value = preview_text(
            "application/json",
            r#"{"accessToken":"private-value","status":"ok"}"#,
        )
        .unwrap();
        assert!(value.contains("ok") && !value.contains("private-value"));
    }
    #[test]
    fn clear_detach_and_redirect_make_previous_requests_ineligible() {
        let mut capture = Capture::default();
        let start = json!({"requestId":"1","request":{}});
        assert!(capture.enrich("Network.requestWillBeSent", &start, "one", &mut json!({})));
        assert!(capture.enrich("Network.requestWillBeSent", &start, "two", &mut json!({})));
        let original = capture.next;
        let mut redirect = json!({});
        capture.enrich(
            "Network.requestWillBeSent",
            &json!({"requestId":"1","redirectResponse":{"status":302},"request":{}}),
            "two",
            &mut redirect,
        );
        assert_eq!(redirect["redirect"]["key"], original);
        assert_ne!(redirect["traceKey"], original);
        capture.detach("one");
        assert!(!capture.enrich("Network.loadingFinished", &start, "one", &mut json!({})));
        capture.clear();
        assert!(!capture.enrich("Network.loadingFinished", &start, "two", &mut json!({})));
        assert!(!capture.enrich(
            "Network.requestWillBeSent",
            &json!({"requestId":"1","redirectResponse":{"status":302}}),
            "two",
            &mut json!({}),
        ));
    }

    #[test]
    fn extra_headers_are_released_only_for_confirmed_unredirected_requests() {
        let mut capture = Capture::default();
        let start = json!({"requestId":"1","request":{}});
        let response = json!({"requestId":"1","hasExtraInfo":true,"response":{}});
        let cookies = json!({"requestId":"1","headers":{"Set-Cookie":"fixture-private"}});
        let mut event = json!({});
        assert!(capture.enrich("Network.requestWillBeSent", &start, "", &mut event));
        assert!(!capture.enrich(
            "Network.responseReceivedExtraInfo",
            &cookies,
            "",
            &mut event
        ));
        assert!(capture.enrich("Network.responseReceived", &response, "", &mut event));
        assert_eq!(event["extraResponseHeaders"][0]["value"], "[redacted]");
        assert!(capture.enrich(
            "Network.responseReceivedExtraInfo",
            &cookies,
            "",
            &mut event
        ));
        assert_eq!(event["extraResponseHeaders"][0]["name"], "set-cookie");

        let redirect = json!({"requestId":"1","request":{},"redirectResponse":{"status":302}});
        assert!(capture.enrich("Network.requestWillBeSent", &redirect, "", &mut json!({})));
        assert!(!capture.enrich(
            "Network.responseReceivedExtraInfo",
            &cookies,
            "",
            &mut json!({})
        ));
        let mut final_hop = json!({});
        assert!(capture.enrich("Network.responseReceived", &response, "", &mut final_hop));
        assert!(final_hop["extraResponseHeaders"].is_null());
    }
}
