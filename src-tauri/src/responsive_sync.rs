use crate::responsive::DeviceView;
use crate::{cdp, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};
use tauri::Url;

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Config {
    source: Option<u32>,
    follow: bool,
    reload: bool,
    scroll: bool,
    click: bool,
    text: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            source: None,
            follow: true,
            reload: true,
            scroll: true,
            click: false,
            text: false,
        }
    }
}

#[derive(Clone, Copy)]
struct World {
    epoch: u64,
    context: u64,
}

#[derive(Default)]
pub(crate) struct SyncState {
    config: Config,
    worlds: BTreeMap<u32, World>,
    sample_source: Option<u32>,
    last_url: Option<Url>,
    applied_scroll: BTreeMap<u32, (u64, [f64; 2])>,
    last_sample: Option<Instant>,
}

fn controlled(url: &Url) -> bool {
    url.origin().ascii_serialization() == "http://127.0.0.1:4319"
        && matches!(url.path(), "/responsive" | "/responsive-next")
        && url.query().is_none()
        && url.fragment().is_none()
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Interaction {
    Click,
    Text { value: String },
}

// The only document where click/text collection is enabled is the supplied
// loopback fixture. The marker and exact controls are checked at both ends.
const COLLECT: &str = r#"(() => {
    const valid = location.origin === 'http://127.0.0.1:4319'
      && ['/responsive', '/responsive-next'].includes(location.pathname)
      && !location.search && !location.hash
      && document.querySelector('meta[name="teskify-responsive"][content="fixture-v1"]');
    const events = globalThis.__teskifyResponsiveEvents ??= [];
    if (valid && !globalThis.__teskifyResponsiveInstalled) {
        globalThis.__teskifyResponsiveInstalled = true;
        window.addEventListener('click', event => {
            const item = event.target;
            if (event.isTrusted && item instanceof HTMLButtonElement && item.id === 'tap'
                && item.type === 'button' && !item.form && !item.disabled && events.length < 12) {
                events.push({kind:'click'});
            }
        }, true);
        window.addEventListener('input', event => {
            const item = event.target;
            if (event.isTrusted && !event.isComposing && item instanceof HTMLInputElement
                && item.id === 'sample' && item.type === 'text' && !item.form && !item.disabled
                && /^[A-Za-z0-9 .,_-]{0,48}$/.test(item.value) && events.length < 12) {
                events.push({kind:'text',value:item.value});
            }
        }, true);
    }
    const scroll = document.scrollingElement;
    const axis = (offset, width, visible) => Math.max(0, Math.min(1, offset / Math.max(1, width - visible)));
    return {url:location.href, fixture:!!valid, events:events.splice(0,12),
      scroll: scroll ? [axis(scroll.scrollLeft,scroll.scrollWidth,scroll.clientWidth),
                        axis(scroll.scrollTop,scroll.scrollHeight,scroll.clientHeight)] : [0,0]};
})()"#;

fn apply_script(origin: &str, scroll: Option<[f64; 2]>, interactions: &[Interaction]) -> String {
    // Interpolated values are serialized data, never compiled selectors or source strings.
    let data = json!({"origin":origin,"scroll":scroll,"events":interactions});
    format!(
        r#"(() => {{
      const payload = {data};
      if (location.origin !== payload.origin) return false;
      const scroller = document.scrollingElement;
      if (payload.scroll && scroller) {{
        scroller.scrollTo({{left:payload.scroll[0] * (scroller.scrollWidth - scroller.clientWidth),
          top:payload.scroll[1] * (scroller.scrollHeight - scroller.clientHeight), behavior:'instant'}});
      }}
      if (location.origin !== 'http://127.0.0.1:4319'
          || !['/responsive', '/responsive-next'].includes(location.pathname) || location.search || location.hash
          || !document.querySelector('meta[name="teskify-responsive"][content="fixture-v1"]')) return true;
      for (const event of payload.events) {{
        if (event.kind === 'click') {{
          const node = document.querySelector('button#tap[type=button]');
          if (node instanceof HTMLButtonElement && !node.form && !node.disabled) node.click();
        }} else if (event.kind === 'text') {{
          const node = document.querySelector('input#sample[type=text]');
          if (node instanceof HTMLInputElement && !node.form && !node.disabled && !node.readOnly) {{
            Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(node,event.value);
            node.dispatchEvent(new Event('input',{{bubbles:true}}));
          }}
        }}
      }}
      return true;
    }})()"#
    )
}

fn ensure_world(
    worlds: &mut BTreeMap<u32, World>,
    id: u32,
    device: &DeviceView,
) -> Result<(u64, bool)> {
    let epoch = {
        let status = device.preview.navigation.lock().map_err(crate::error)?;
        if !device.visible || status.loading || status.failed {
            return Err("Preview not ready".into());
        }
        status.epoch
    };
    if let Some(world) = worlds.get(&id).filter(|world| world.epoch == epoch) {
        return Ok((world.context, false));
    }
    let tree = cdp(&device.preview.view, "Page.getFrameTree", json!({}))?;
    let frame = tree["frameTree"]["frame"]["id"]
        .as_str()
        .ok_or("Missing document frame")?;
    let result = cdp(
        &device.preview.view,
        "Page.createIsolatedWorld",
        json!({"frameId":frame,"worldName":"teskify-responsive-sync"}),
    )?;
    let context = result["executionContextId"]
        .as_u64()
        .ok_or("Missing isolated device context")?;
    let status = device.preview.navigation.lock().map_err(crate::error)?;
    if status.epoch != epoch || status.loading {
        return Err("Preview document changed".into());
    }
    worlds.insert(id, World { epoch, context });
    Ok((context, true))
}

fn ready(device: &DeviceView) -> bool {
    device.visible
        && device
            .preview
            .navigation
            .lock()
            .is_ok_and(|state| !state.loading && !state.failed)
}

impl SyncState {
    pub(crate) fn configure(
        &mut self,
        config: Config,
        shared: bool,
        devices: &BTreeMap<u32, DeviceView>,
    ) -> Result<()> {
        if config.source.is_some_and(|id| !devices.contains_key(&id)) {
            return Err("Source device is no longer live".into());
        }
        if (config.click && !self.config.click) || (config.text && !self.config.text) {
            if shared {
                return Err("Click and text mirroring require isolated QA sessions".into());
            }
            let (id, source) =
                Self::source(&config, devices).ok_or("Open a live fixture device first")?;
            let url = source.preview.view.url().map_err(crate::error)?;
            if !controlled(&url) {
                return Err(
                    "Click and text mirroring require the verified local Responsive fixture".into(),
                );
            }
            let (context, _) = ensure_world(&mut self.worlds, id, source)?;
            if source.preview.evaluate(context, COLLECT)?["fixture"] != true {
                return Err("The verified fixture contract is missing".into());
            }
        }
        if config.follow != self.config.follow || config.source != self.config.source {
            for device in devices.values() {
                device.preview.follow.discard();
            }
        }
        self.config = config;
        self.pause_events();
        Ok(())
    }
    pub(crate) fn reload_for(&self, id: u32) -> bool {
        self.config.reload && self.config.source.is_none_or(|source| source == id)
    }
    pub(crate) fn pause_events(&mut self) {
        self.worlds.clear();
        self.sample_source = None;
        self.last_url = None;
        self.applied_scroll.clear();
    }
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }
    pub(crate) fn removed(&mut self, id: u32) {
        self.worlds.remove(&id);
        self.applied_scroll.remove(&id);
        if self.config.source == Some(id) {
            self.config.source = None;
            self.pause_events();
        }
    }

    fn source<'a>(
        config: &Config,
        devices: &'a BTreeMap<u32, DeviceView>,
    ) -> Option<(u32, &'a DeviceView)> {
        if let Some(id) = config.source {
            return devices
                .get(&id)
                .filter(|device| ready(device))
                .map(|device| (id, device));
        }
        devices
            .iter()
            .filter(|(_, device)| ready(device))
            .max_by_key(|(&id, device)| (device.preview.focused_at(), std::cmp::Reverse(id)))
            .map(|(&id, device)| (id, device))
    }

    fn follow_address(&self, devices: &BTreeMap<u32, DeviceView>) -> Option<(u32, Url)> {
        devices
            .iter()
            .filter_map(|(&id, device)| {
                if self.config.source.is_some_and(|source| source != id) {
                    return None;
                }
                let epoch = {
                    let status = device.preview.navigation.lock().ok()?;
                    if status.loading || status.failed {
                        return None;
                    }
                    status.epoch
                };
                let (created, url) = device
                    .preview
                    .follow
                    .committed(&device.preview.view, epoch)?;
                Some((created, id, url))
            })
            .max_by_key(|(created, _, _)| *created)
            .map(|(_, id, url)| (id, url))
    }

    pub(crate) fn tick(&mut self, devices: &mut BTreeMap<u32, DeviceView>) -> Result<Value> {
        if !(self.config.follow || self.config.scroll || self.config.click || self.config.text)
            || self
                .last_sample
                .is_some_and(|last| last.elapsed() < Duration::from_millis(90))
        {
            return Ok(Value::Null);
        }
        self.last_sample = Some(Instant::now());
        if self.config.follow {
            if let Some((id, url)) = self.follow_address(devices) {
                let mut failed = Vec::new();
                for (&peer, device) in devices.iter_mut() {
                    if peer != id
                        && device.preview.view.url().ok().as_ref() != Some(&url)
                        && device.navigate(&url).is_err()
                    {
                        failed.push(peer);
                    }
                }
                self.pause_events();
                return Ok(json!({"followed":url,"failed":failed}));
            }
        }
        if !(self.config.scroll || self.config.click || self.config.text) {
            return Ok(Value::Null);
        }
        let Some((id, source)) = Self::source(&self.config, devices) else {
            return Ok(Value::Null);
        };
        let Ok((context, fresh)) = ensure_world(&mut self.worlds, id, source) else {
            return Ok(Value::Null);
        };
        let Ok(sample) = source.preview.evaluate(context, COLLECT) else {
            self.worlds.remove(&id);
            return Ok(Value::Null);
        };
        let Some(url) = sample["url"]
            .as_str()
            .and_then(|text| Url::parse(text).ok())
            .filter(crate::permitted)
        else {
            return Ok(Value::Null);
        };
        if source.preview.view.url().ok().as_ref() != Some(&url) {
            return Ok(Value::Null);
        }
        if self.sample_source.replace(id) != Some(id) {
            self.last_url = None;
            self.applied_scroll.clear();
        }
        let previous = self.last_url.replace(url.clone());
        let fixture = sample["fixture"] == true && controlled(&url);
        let mut events = Vec::new();
        if fixture && !fresh && previous.as_ref() == Some(&url) {
            for value in sample["events"].as_array().into_iter().flatten().take(12) {
                if let Ok(event) = serde_json::from_value::<Interaction>(value.clone()) {
                    let allowed = match &event {
                        Interaction::Click => self.config.click,
                        Interaction::Text { value } => {
                            self.config.text
                                && value.len() <= 48
                                && value
                                    .bytes()
                                    .all(|c| c.is_ascii_alphanumeric() || b" .,_-".contains(&c))
                        }
                    };
                    if allowed {
                        events.push(event);
                    }
                }
            }
        }
        let next: Option<[f64; 2]> = serde_json::from_value(sample["scroll"].clone()).ok();
        let scroll = next
            .filter(|ratio| self.config.scroll && ratio.iter().all(|n| (0.0..=1.0).contains(n)));
        if previous.as_ref() != Some(&url) {
            self.applied_scroll.clear();
        }
        if scroll.is_none() && events.is_empty() {
            return Ok(Value::Null);
        }
        let origin = url.origin().ascii_serialization();
        for (&peer, device) in devices.iter().filter(|(peer, _)| **peer != id) {
            let Ok(peer_address) = device.preview.view.url() else {
                continue;
            };
            if peer_address != url {
                continue;
            }
            let scroll = scroll.filter(|ratio| {
                device.preview.navigation.lock().is_ok_and(|state| {
                    self.applied_scroll.get(&peer) != Some(&(state.epoch, *ratio))
                })
            });
            if scroll.is_none() && events.is_empty() {
                continue;
            }
            let Ok((peer_context, _)) = ensure_world(&mut self.worlds, peer, device) else {
                continue;
            };
            let allowed = if fixture && peer_address == url {
                &events[..]
            } else {
                &[]
            };
            if device
                .preview
                .evaluate(peer_context, &apply_script(&origin, scroll, allowed))
                .is_err()
            {
                self.worlds.remove(&peer);
            } else if let (Some(ratio), Some(world)) = (scroll, self.worlds.get(&peer)) {
                self.applied_scroll.insert(peer, (world.epoch, ratio));
            }
        }
        Ok(Value::Null)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sync_refuses_non_fixture_destinations() {
        for address in [
            "https://example.test/responsive",
            "http://127.0.0.1:4319/responsive?credential=example",
            "http://127.0.0.1:4319/payment",
            "http://127.0.0.1:4319/responsive#data",
        ] {
            assert!(!controlled(&Url::parse(address).unwrap()));
        }
        assert!(controlled(
            &Url::parse("http://127.0.0.1:4319/responsive-next").unwrap()
        ));
    }
}
