use crate::{cdp, error, permitted, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{Url, Webview};

const ENVIRONMENTS: [&str; 4] = ["local", "development", "staging", "production"];

pub fn environment_name(value: &Value) -> Result<&str> {
    value
        .as_str()
        .filter(|name| ENVIRONMENTS.contains(name))
        .ok_or_else(|| "Choose an environment".into())
}

pub fn environment_url(raw: &str) -> Result<Url> {
    let url = raw
        .trim()
        .parse::<Url>()
        .map_err(|_| "Enter an absolute HTTP or HTTPS URL")?;
    if raw.len() > 2048 || !permitted(&url) || url.query().is_some() || url.fragment().is_some() {
        return Err("Use an HTTP or HTTPS base URL without credentials, query, or fragment".into());
    }
    Ok(url)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Device {
    width: u32,
    height: u32,
    dpr: f64,
    touch: bool,
    scale: f64,
}

impl Device {
    pub(crate) fn validated(value: &Value) -> Result<Option<Self>> {
        let parsed: Option<Self> = serde_json::from_value(value.clone()).map_err(error)?;
        if let Some(device) = &parsed {
            if !(120..=2560).contains(&device.width)
                || !(120..=2560).contains(&device.height)
                || !(0.0..=3.0).contains(&device.dpr)
                || (device.dpr != 0.0 && device.dpr < 1.0)
                || !(0.02..=1.0).contains(&device.scale)
                || device.width as f64 * device.height as f64 * device.dpr.max(1.0).powi(2)
                    > 24_000_000.0
            {
                return Err(
                    "Viewport dimensions, DPR or preview scale exceed the supported range".into(),
                );
            }
        }
        Ok(parsed)
    }

    fn metrics(view: &Webview, device: Option<&Self>) -> Result<Value> {
        match device {
            None => cdp(view, "Emulation.clearDeviceMetricsOverride", json!({})),
            Some(device) => {
                let landscape = device.width > device.height;
                cdp(
                    view,
                    "Emulation.setDeviceMetricsOverride",
                    json!({
                        "width":device.width,"height":device.height,"screenWidth":device.width,
                        "screenHeight":device.height,"mobile":false,"deviceScaleFactor":device.dpr,"scale":device.scale,
                        "screenOrientation":{
                            "type":if landscape {"landscapePrimary"} else {"portraitPrimary"},
                            "angle":if landscape {90} else {0},
                        },
                    }),
                )
            }
        }
    }
}

#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Tester {
    enabled: bool,
    disable_cache: bool,
    bypass_worker: bool,
    blocked_origins: Vec<String>,
}

impl Tester {
    fn validated(data: &Value) -> Result<Self> {
        let mut desired: Self = serde_json::from_value(data.clone()).map_err(error)?;
        if !desired.enabled {
            return Ok(Self::default());
        }
        if desired.blocked_origins.len() > 8 {
            return Err("Enter up to eight HTTP or HTTPS origins".into());
        }
        for text in &mut desired.blocked_origins {
            let url = environment_url(text)?;
            if url.path() != "/" || text.contains('*') {
                return Err("Enter each blocked origin without a path or wildcard".into());
            }
            *text = url.origin().ascii_serialization();
        }
        desired.blocked_origins.sort_unstable();
        desired.blocked_origins.dedup();
        Ok(desired)
    }

    fn apply(&mut self, view: &Webview, desired: &Self) -> Result<()> {
        if self.disable_cache != desired.disable_cache {
            cdp(
                view,
                "Network.setCacheDisabled",
                json!({"cacheDisabled":desired.disable_cache}),
            )?;
            self.disable_cache = desired.disable_cache;
        }
        if self.bypass_worker != desired.bypass_worker {
            cdp(
                view,
                "Network.setBypassServiceWorker",
                json!({"bypass":desired.bypass_worker}),
            )?;
            self.bypass_worker = desired.bypass_worker;
        }
        if self.blocked_origins != desired.blocked_origins {
            let urls: Vec<_> = desired
                .blocked_origins
                .iter()
                .map(|origin| format!("{origin}/*"))
                .collect();
            cdp(view, "Network.setBlockedURLs", json!({"urls":urls}))?;
            self.blocked_origins.clone_from(&desired.blocked_origins);
        }
        self.enabled = desired.enabled;
        Ok(())
    }

    fn update(&mut self, view: &Webview, desired: Self) -> Result<()> {
        let previous = self.clone();
        if let Err(failure) = self.apply(view, &desired) {
            if let Err(rollback) = self.apply(view, &previous) {
                self.enabled = true;
                return Err(format!(
                    "Tester settings changed partially. Retry turning off Tester Mode. {rollback}"
                ));
            }
            return Err(format!(
                "WebView2 could not apply Tester settings: {failure}"
            ));
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct TabTools {
    device: Option<Device>,
    tester: Tester,
    user_agent: String,
}

impl TabTools {
    pub fn protected(&self) -> bool {
        self.tester.enabled
    }

    pub fn snapshot(&self) -> Value {
        json!({"device":self.device,"tester":self.tester,"userAgent":self.user_agent})
    }

    fn apply_device(&mut self, view: &Webview, desired: Option<Device>) -> Result<()> {
        if self.device == desired {
            return Ok(());
        }
        Device::metrics(view, desired.as_ref())?;
        let touch = |device: Option<&Device>| device.is_some_and(|device| device.touch);
        let configure_touch = |enabled| {
            cdp(
                view,
                "Emulation.setTouchEmulationEnabled",
                json!({"enabled":enabled,"maxTouchPoints":1}),
            )
        };
        if touch(self.device.as_ref()) != touch(desired.as_ref()) {
            if let Err(failure) = configure_touch(touch(desired.as_ref())) {
                Device::metrics(view, self.device.as_ref())?;
                return Err(format!(
                    "WebView2 could not apply touch emulation: {failure}"
                ));
            }
        }
        self.device = desired;
        Ok(())
    }

    pub fn apply(&mut self, view: &Webview, action: &str, data: &Value) -> Result<Value> {
        match action {
            "qa-state" => {}
            "qa-responsive" => self.apply_device(view, Device::validated(&data["device"])?)?,
            "qa-tester" => self
                .tester
                .update(view, Tester::validated(&data["tester"])?)?,
            "qa-hard-reload" => {
                cdp(view, "Page.reload", json!({"ignoreCache":true}))?;
            }
            "qa-user-agent" => {
                let value = data["userAgent"].as_str().ok_or("Enter a user agent")?;
                if value.len() > 512
                    || value.bytes().any(|byte| !(0x20..=0x7e).contains(&byte))
                    || (!value.is_empty() && value.trim().is_empty())
                {
                    return Err(
                        "Use up to 512 printable ASCII characters for the User-Agent".into(),
                    );
                }
                if value != self.user_agent {
                    cdp(
                        view,
                        "Emulation.setUserAgentOverride",
                        json!({"userAgent":value}),
                    )?;
                    self.user_agent = value.to_owned();
                }
            }
            _ => return Err("Unknown tab tool".into()),
        }
        Ok(self.snapshot())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn environments_and_block_rules_use_explicit_http_targets() {
        for url in [
            "file:///test",
            "https://a:b@site.test/",
            "https://site.test/?code=x",
            "https://site.test/#data",
        ] {
            assert!(environment_url(url).is_err(), "{url}");
        }
        assert_eq!(
            environment_url("http://localhost:3000/base/")
                .unwrap()
                .path(),
            "/base/"
        );
        assert!(Tester::validated(&json!({"enabled":true,"disableCache":false,"bypassWorker":false,"blockedOrigins":["https://*.test"]})).is_err());
        let tester = Tester::validated(&json!({"enabled":true,"disableCache":false,"bypassWorker":false,"blockedOrigins":["https://example.test/", "https://example.test"]})).unwrap();
        assert_eq!(tester.blocked_origins, ["https://example.test"]);
    }
}
