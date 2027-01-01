use crate::{cdp, permitted, qa_capture, with_core, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{Url, Webview};
use webview2_com::{
    take_pwstr, DevToolsProtocolEventReceivedEventHandler,
    Microsoft::Web::WebView2::Win32::ICoreWebView2,
};
use windows_core::HSTRING;

const WORLD: &str = "teskify-responsive-link";
const BINDING: &str = "__teskifyFollowDeviceLink";
const LINK_EVENT: &str = "Runtime.bindingCalled";
const REQUEST_EVENT: &str = "Network.requestWillBeSent";
const LINK_LIFETIME: Duration = Duration::from_secs(5);

// Capture the intent, not the click. Other previews only navigate after the
// source commits the exact address of a trusted, same-origin anchor.
const COLLECT_LINK: &str = r#"(() => {
    if (window !== window.top) return;
    window.addEventListener('click', event => {
        if (!event.isTrusted || event.button !== 0 || event.altKey || event.ctrlKey || event.shiftKey || event.metaKey) return;
        const link = event.composedPath().find(element => element instanceof HTMLAnchorElement);
        if (!link || !link.href || !link.hasAttribute('href') || link.hasAttribute('download') ||
            link.hasAttribute('ping') || link.closest('form, [contenteditable], [role=button]') ||
            (link.target && link.target.toLowerCase() !== '_self') || link.origin !== location.origin ||
            link.href === location.href || link.href.length > 3072 || location.href.length > 3072) return;
        globalThis.__teskifyFollowDeviceLink(JSON.stringify({from:location.href,to:link.href}));
    }, true);
})()"#;

struct Link {
    url: Url,
    created: Instant,
    document: Option<u64>,
    request_verified: bool,
}

#[derive(Deserialize)]
struct Anchor {
    from: Url,
    to: Url,
}

#[derive(Default)]
pub(crate) struct FollowObserver {
    pending: Arc<Mutex<Option<Link>>>,
    tokens: Vec<(&'static str, i64)>,
}

pub(crate) fn sensitive_path(url: &Url) -> bool {
    qa_capture::safe_url(url.as_str()).is_none_or(|path| path.contains("[redacted]"))
        || url.path().len() > 350
        || url.path().split('/').any(|part| {
            matches!(
                part.to_ascii_lowercase().as_str(),
                "accept"
                    | "decline"
                    | "delete"
                    | "remove"
                    | "checkout"
                    | "pay"
                    | "payment"
                    | "consent"
                    | "signin"
                    | "sign-in"
                    | "signout"
                    | "sign-out"
                    | "login"
                    | "logout"
                    | "oauth"
                    | "authorize"
                    | "auth"
                    | "reset"
                    | "verify"
                    | "token"
            )
        })
}

fn can_follow(from: &Url, to: &Url) -> bool {
    permitted(from)
        && permitted(to)
        && from.origin() == to.origin()
        && from != to
        && !sensitive_path(from)
        && !sensitive_path(to)
        && to.fragment().is_none_or(|fragment| {
            fragment.len() <= 64
                && fragment
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
        })
        && to.query_pairs().all(|(key, value)| {
            !qa_capture::sensitive(&key)
                && !matches!(
                    key.to_ascii_lowercase().as_str(),
                    "state" | "redirect" | "return" | "return_to" | "action"
                )
                && key.len() <= 64
                && value.len() <= 160
        })
}

pub(crate) fn public_page_address(url: &Url) -> bool {
    if sensitive_path(url) {
        return false;
    }
    let mut base = url.clone();
    base.set_query(None);
    base.set_fragment(None);
    base == *url
        || (can_follow(&base, url)
            && url.query_pairs().all(|(key, value)| {
                matches!(key.as_ref(), "v" | "list" | "t" | "start" | "page" | "lang")
                    && value.len() <= 80
                    && value
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
            }))
}

fn listen(
    view: &Webview,
    event: &'static str,
    receive: impl Fn(Value) + 'static + Send,
) -> Result<i64> {
    with_core(view, move |core| unsafe {
        let receiver = core.GetDevToolsProtocolEventReceiver(&HSTRING::from(event))?;
        let handler =
            DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut raw = Default::default();
                    args.ParameterObjectAsJson(&mut raw)?;
                    let raw = take_pwstr(raw);
                    if raw.len() <= 64 * 1024 {
                        if let Ok(payload) = serde_json::from_str(&raw) {
                            receive(payload);
                        }
                    }
                }
                Ok(())
            }));
        let mut token = 0;
        receiver.add_DevToolsProtocolEventReceived(&handler, &mut token)?;
        Ok(token)
    })
}

impl FollowObserver {
    pub(crate) fn attach(
        &mut self,
        view: &Webview,
        epoch: impl Fn() -> Option<u64> + Send + 'static,
    ) -> Result<()> {
        let tree = cdp(view, "Page.getFrameTree", json!({}))?;
        let frame = tree["frameTree"]["frame"]["id"]
            .as_str()
            .ok_or("Missing top-level preview frame")?
            .to_owned();
        let pending = Arc::downgrade(&self.pending);
        self.tokens.push((
            LINK_EVENT,
            listen(view, LINK_EVENT, move |event| {
                let Some(pending) = pending.upgrade() else {
                    return;
                };
                if event["name"] != BINDING {
                    return;
                }
                let Some(anchor) = event["payload"]
                    .as_str()
                    .filter(|value| value.len() <= 8192)
                    .and_then(|value| serde_json::from_str::<Anchor>(value).ok())
                else {
                    return;
                };
                let document = epoch();
                if let Ok(mut pending) = pending.lock() {
                    *pending = can_follow(&anchor.from, &anchor.to).then(|| Link {
                        url: anchor.to,
                        created: Instant::now(),
                        document,
                        request_verified: false,
                    });
                };
            })?,
        ));
        let pending = Arc::downgrade(&self.pending);
        self.tokens.push((
            REQUEST_EVENT,
            listen(view, REQUEST_EVENT, move |event| {
                if event["type"] != "Document" || event["frameId"] != frame {
                    return;
                }
                let Some(pending) = pending.upgrade() else {
                    return;
                };
                let Ok(mut pending) = pending.lock() else {
                    return;
                };
                let Some(link) = pending.as_mut() else {
                    return;
                };
                let request = &event["request"];
                let actual = request["url"]
                    .as_str()
                    .and_then(|value| Url::parse(value).ok());
                let mut expected = link.url.clone();
                expected.set_fragment(None);
                if link.created.elapsed() < LINK_LIFETIME
                    && event.get("redirectResponse").is_none()
                    && request["method"] == "GET"
                    && request["hasPostData"] != true
                    && actual.as_ref() == Some(&expected)
                {
                    link.request_verified = true;
                } else {
                    *pending = None;
                }
            })?,
        ));
        cdp(view, "Runtime.enable", json!({}))?;
        cdp(view, "Page.enable", json!({}))?;
        cdp(
            view,
            "Runtime.addBinding",
            json!({"name":BINDING,"executionContextName":WORLD}),
        )?;
        cdp(
            view,
            "Network.enable",
            json!({"maxTotalBufferSize":0,"maxResourceBufferSize":0,"maxPostDataSize":0}),
        )?;
        cdp(
            view,
            "Page.addScriptToEvaluateOnNewDocument",
            json!({"source":COLLECT_LINK,"worldName":WORLD}),
        )?;
        Ok(())
    }

    pub(crate) fn discard(&self) {
        if let Ok(mut pending) = self.pending.lock() {
            *pending = None;
        }
    }

    pub(crate) fn committed(&self, view: &Webview, epoch: u64) -> Option<(Instant, Url)> {
        let mut pending = self.pending.lock().ok()?;
        let link = pending.as_ref()?;
        if link.created.elapsed() >= LINK_LIFETIME {
            *pending = None;
            return None;
        }
        // Never block on the WebView's UI thread while a callback needs this mutex.
        let expected = link.url.clone();
        let created = link.created;
        drop(pending);
        if view.url().ok().as_ref() != Some(&expected) {
            return None;
        }
        let mut pending = self.pending.lock().ok()?;
        let link = pending.as_ref()?;
        if link.created != created || (Some(epoch) != link.document && !link.request_verified) {
            return None;
        }
        pending.take().map(|link| (link.created, link.url))
    }

    pub(crate) unsafe fn detach(core: &ICoreWebView2, tokens: &[(&str, i64)]) {
        for (event, token) in tokens {
            if let Ok(receiver) = core.GetDevToolsProtocolEventReceiver(&HSTRING::from(*event)) {
                let _ = receiver.remove_DevToolsProtocolEventReceived(*token);
            }
        }
    }

    pub(crate) fn tokens(&self) -> Vec<(&'static str, i64)> {
        self.tokens.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_same_origin_page_links_without_replaying_sensitive_urls() {
        let source = Url::parse("https://example.test/").unwrap();
        for href in ["/about", "/watch?v=abc-123", "/docs#overview"] {
            assert!(can_follow(&source, &source.join(href).unwrap()), "{href}");
        }
        for href in [
            "/logout",
            "/orders/delete",
            "/?access_token=abc",
            "/?action=save",
            "/#key=abc",
            "https://elsewhere.test/",
        ] {
            assert!(!can_follow(&source, &source.join(href).unwrap()), "{href}");
        }
    }
}
