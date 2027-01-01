use crate::{
    cdp_guarded, error, permitted, AppHandle, Events, Profile, Result, Tabs, Url, Webview,
};
use serde_json::{json, Value};
use std::sync::Mutex;
use tauri::Manager;
use webview2_com::{take_pwstr, Microsoft::Web::WebView2::Win32::ICoreWebView2};

#[derive(Clone)]
struct Scope {
    app: AppHandle,
    events: Events,
    id: String,
    url: Url,
    epoch: u64,
}

impl Scope {
    fn verify(&self, core: &ICoreWebView2) -> Result<()> {
        let registry = self.app.state::<Mutex<Tabs>>();
        let tabs = registry
            .try_lock()
            .map_err(|_| "Tab is changing. Retry the cookie action.")?;
        if tabs.active.as_deref() != Some(&self.id) || tabs.covered {
            return Err("Select the cookie’s tab again".into());
        }
        let state = self.events.lock().map_err(error)?;
        let mut source = Default::default();
        unsafe { core.Source(&mut source) }.map_err(error)?;
        let actual = take_pwstr(source).parse::<Url>().ok().map(cookie_url);
        if state.icon_generation != self.epoch || actual.as_ref() != Some(&self.url) {
            return Err("Page changed. Reload the cookie list.".into());
        }
        Ok(())
    }
}

fn cookie_url(mut url: Url) -> Url {
    url.set_query(None);
    url.set_fragment(None);
    url
}

fn read(view: &Webview, scope: Scope) -> Result<Vec<Value>> {
    let url = scope.url.as_str().to_owned();
    let reply = cdp_guarded(
        view,
        "",
        "Network.getCookies",
        json!({"urls":[url]}),
        move |core| scope.verify(core),
    )?;
    let list = reply["cookies"]
        .as_array()
        .ok_or("WebView2 did not return cookies for this page")?;
    if list.len() > 256 {
        return Err("The site exceeds the 256-cookie inspection limit".into());
    }
    Ok(list.clone())
}

fn partitioned(cookie: &Value) -> bool {
    !cookie["partitionKey"].is_null() || cookie["partitionKeyOpaque"] == true
}

const IDENTITY: [&str; 3] = ["name", "domain", "path"];

fn matches_key(cookie: &Value, key: &Value) -> bool {
    IDENTITY
        .iter()
        .all(|field| cookie[*field].is_string() && cookie[*field] == key[*field])
}

fn same_source(cookie: &Value, old: &Value) -> bool {
    ["sourcePort", "sourceScheme"]
        .iter()
        .all(|field| cookie[*field] == old[*field])
}

pub fn run(app: &AppHandle, view: &Webview, events: &Events, data: &Value) -> Result<Value> {
    let source = view.url().map_err(error)?;
    let expected = data["url"]
        .as_str()
        .ok_or("Select a website first")?
        .parse::<Url>()
        .map_err(error)?;
    if !permitted(&source) || cookie_url(source.clone()) != cookie_url(expected) {
        return Err("Page changed. Reload the cookie list.".into());
    }
    let epoch = {
        let state = events.lock().map_err(error)?;
        if state.profile != Some(Profile::from_data(data)?) {
            return Err("Choose a tab from the selected profile".into());
        }
        if state
            .navigation
            .as_ref()
            .is_some_and(|event| event["event"] == "navigation:starting")
        {
            return Err("Wait for the page to finish loading".into());
        }
        state.icon_generation
    };
    let scope = Scope {
        app: app.clone(),
        events: events.clone(),
        id: view.label().to_owned(),
        url: cookie_url(source),
        epoch,
    };
    let operation = data["operation"].as_str().ok_or("Choose a cookie action")?;
    if operation != "list" && data["epoch"].as_u64() != Some(epoch) {
        return Err("Page changed. Reload the cookie list.".into());
    }
    let cookies = read(view, scope.clone())?;

    if operation == "list" {
        let rows = cookies.iter().map(|cookie| json!({
            "name":cookie["name"],"domain":cookie["domain"],"path":cookie["path"],
            "httpOnly":cookie["httpOnly"],"secure":cookie["secure"],"session":cookie["session"],
            "sameSite":cookie["sameSite"],"partitioned":partitioned(cookie),
            "editable":!partitioned(cookie) && cookies.iter().filter(|item|matches_key(item,cookie)).count()==1,
        })).collect::<Vec<_>>();
        return Ok(json!({"epoch":epoch,"rows":rows}));
    }

    let key = &data["key"];
    let mut matching = cookies.iter().filter(|cookie| matches_key(cookie, key));
    let cookie = matching
        .next()
        .ok_or("Cookie changed. Reload the cookie list.")?;
    if partitioned(cookie) || matching.next().is_some() {
        return Err("This cookie is partitioned or its identity is ambiguous".into());
    }
    if operation == "reveal" {
        let verification = scope.clone();
        crate::with_core(view, move |core| Ok(verification.verify(&core)))??;
        return Ok(json!({"value":cookie["value"]}));
    }
    let mut params = json!({"name":cookie["name"],"domain":cookie["domain"],"path":cookie["path"]});
    let command = match operation {
        "edit" => {
            let value = data["value"].as_str().filter(|text| text.len()<=4096 && text.bytes().all(|b| matches!(b, 0x21 | 0x23..=0x2b | 0x2d..=0x3a | 0x3c..=0x5b | 0x5d..=0x7e)))
                .ok_or("Use a valid cookie value of at most 4096 bytes")?;
            params["value"] = json!(value);
            for field in [
                "secure",
                "httpOnly",
                "sameSite",
                "priority",
                "sourceScheme",
                "sourcePort",
                "expires",
            ] {
                if !cookie[field].is_null() && (field != "expires" || cookie["session"] != true) {
                    params[field] = cookie[field].clone();
                }
            }
            "Network.setCookie"
        }
        "delete" if data["confirmed"] == true => "Network.deleteCookies",
        _ => return Err("Confirm the cookie action first".into()),
    };
    let verification = scope.clone();
    let result = cdp_guarded(view, "", command, params, move |core| {
        verification.verify(core)
    })
    .map_err(|_| "WebView2 did not complete the cookie action")?;
    if operation == "edit" && result["success"] != true {
        return Err("WebView2 rejected the cookie value".into());
    }
    let after =
        read(view, scope).map_err(|_| "Cookie action was sent. Reload the list to verify it.")?;
    let exact = after
        .iter()
        .find(|item| !partitioned(item) && matches_key(item, cookie) && same_source(item, cookie));
    let verified = if operation == "edit" {
        exact.is_some_and(|item| item["value"] == data["value"])
    } else {
        exact.is_none()
    };
    if !verified {
        return Err("The cookie store did not confirm the expected change".into());
    }
    Ok(json!({"changed":true}))
}
