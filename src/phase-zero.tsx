import React, { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';

type InspectorEvent = {
  event: string;
  https?: boolean;
  fixture?: string;
  status?: number;
  console?: string;
  exception?: string;
  success?: boolean;
};

type Reply = {
  status: { trusted: boolean; smoke: boolean; browserSmoke: 'write' | 'read' | 'preview' | 'productivity' | 'private' | 'responsive' | 'capture' | 'inspector' | null; resourceSmoke: boolean; privateWindow?:boolean };
  'responsive-fixture':unknown;
  'capture-fixture-evidence':Record<string,{width:number;height:number;sample:number[]}>;
  'inspector-fixture-load':null;
  'phase15-report':null;
  open: string;
  'pending-windows': {source:string; url:string; profile:string}[];
  switch: null;
  close: { active: string | null; closed: boolean };
  events: InspectorEvent[];
  resize: null;
  measure: { width: number; height: number; dpr: number; touch:number; landscape:boolean; screenWidth:number };
  'qa-fixture':unknown;
  visibility: boolean;
  capture: { file: string; width: number; height: number };
  isolation: string;
  report: string;
};

export function probe<Action extends keyof Reply>(action: Action, data: object = {}) {
  return invoke<Reply[Action]>('probe', { action, data });
}
const fixture = 'http://127.0.0.1:4317/';
const delay = (ms: number) => new Promise(resolve => setTimeout(resolve, ms));

export async function until<T>(read: () => Promise<T>, validate: (value: T) => boolean) {
  let last: T | undefined;
  for (let attempt = 0; attempt < 40; attempt++) {
    last = await read();
    if (validate(last)) return last;
    await delay(200);
  }
  const observed = Array.isArray(last) ? last.slice(-12) : last;
  throw new Error('Timed out waiting for evidence. Last observation: ' + JSON.stringify(observed));
}

async function smoke(httpsUrl: string) {
  const result: Record<string, unknown> = {};
  const check = (name: string, condition: boolean) => {
    result[name] = condition;
    if (!condition) throw new Error(name);
  };
  const open: string[] = [];
  try {
    check('trustedIpc', (await probe('status')).trusted === true);
    for (const forbidden of ['file:///C:/', 'http://tauri.localhost/', 'https://tauri.localhost/']) {
      let denied = false;
      try {
        const id = await probe('open', {url: forbidden});
        open.push(id);
      } catch { denied = true; }
      check('navigationDenied:' + forbidden, denied);
    }
    const a = await probe('open', { url: fixture + '?tab=A' });
    open.push(a);
    const b = await probe('open', { url: fixture + '?tab=B' });
    open.push(b);
    for (const [id, marker] of [[a, 'A'], [b, 'B']]) {
      const events = await until(() => probe('events', {id}), rows =>
        rows.some(e => e.event === 'page:Started') &&
        rows.some(e => e.event === 'page:Finished') &&
        rows.some(e => e.event === 'Network.requestWillBeSent' && e.fixture === marker) &&
        rows.some(e => e.event === 'Network.responseReceived' && e.fixture === marker && e.status === 200) &&
        rows.some(e => e.console === 'teskify-console-' + marker) &&
        rows.some(e => e.exception === 'teskify-exception-' + marker));
      result['events' + marker] = events;
      const other = marker === 'A' ? 'B' : 'A';
      check('isolatedEvents' + marker, !events.some(e =>
        e.fixture === other || e.console === 'teskify-console-' + other ||
        e.exception === 'teskify-exception-' + other));
    }
    await probe('switch', { id: a });
    check('controllerVisibility', await probe('visibility', { id: a }) &&
      !(await probe('visibility', { id: b })));
    await probe('resize', { id: a, width: 390, height: 400 });
    const viewport = await until(() => probe('measure', {id:a}), v => v?.width === 390 && v.height === 400);
    const screenshot = await probe('capture', {id:a});
    result.viewport = viewport;
    result.screenshot = screenshot;
    check('captureDimensions', Math.abs(screenshot.width - 390 * viewport.dpr) <= 1 &&
      Math.abs(screenshot.height - 400 * viewport.dpr) <= 1);
    const externalIpc = await probe('isolation', {id:a});
    result.externalIpc = externalIpc;
    check('untrustedIpc', ['denied', 'bridge-absent'].includes(externalIpc));
    const closed = await probe('close', {id:a});
    check('activeFallback', closed.closed && closed.active === b);
    open.splice(open.indexOf(a), 1);
    let rejected = false;
    try { await probe('events', {id:a}); } catch { rejected = true; }
    check('closedTabInaccessible', rejected);
    const broken = await probe('open', {url: fixture + 'failure'});
    open.push(broken);
    result.navigationFailure = await until(() => probe('events', {id:broken}), rows =>
      rows.some(e => e.event === 'navigation:completed' && e.success === false));
    await probe('close', {id:broken});
    open.pop();
    const external = await probe('open', {url:httpsUrl});
    open.push(external);
    result.httpsEvents = await until(() => probe('events', {id:external}), rows =>
      rows.some(e => e.event === 'page:Finished' && e.https) &&
      rows.some(e => e.event === 'Network.responseReceived' &&
        typeof e.status === 'number' && e.status >= 200 && e.status < 400));
    result.passed = true;
  } catch (e) {
    result.passed = false;
    result.error = String(e);
  } finally {
    for (const id of open.reverse()) {
      try {
        if (!(await probe('close', {id})).closed) throw new Error('Tab still registered');
      } catch (e) {
        result.passed = false;
        result.cleanupErrors = [...(Array.isArray(result.cleanupErrors) ? result.cleanupErrors : []), String(e)];
      }
    }
  }
  result.report = await probe('report', result);
  return result;
}

export function PhaseZero() {
  const [url, setUrl] = useState('https://example.com/');
  const [tabs, setTabs] = useState<string[]>([]);
  const [active, setActive] = useState<string | null>(null);
  const [message, setMessage] = useState('');
  const [busy, setBusy] = useState(false);

  async function run(task: () => Promise<unknown>) {
    setBusy(true);
    try { setMessage(JSON.stringify(await task())); }
    catch (e) { setMessage(String(e)); }
    finally { setBusy(false); }
  }

  useEffect(() => {
    probe('status').then(status => {
      if (status.smoke) void run(() => smoke(url));
    }).catch(e => setMessage(String(e)));
  }, []);

  useEffect(() => {
    let live = true;
    const timer = setInterval(() => {
      void probe('pending-windows').then(async pending => {
        if (!live) return;
        for (const item of pending) {
          if (item.url === 'about:blank') continue;
          const id = await probe('open', {url: item.url});
          if (!live) return;
          setTabs(current => current.includes(id) ? current : [...current, id]);
          setActive(id);
        }
      }).catch(() => {});
    }, 250);
    return () => { live = false; clearInterval(timer); };
  }, []);

  return <main>
    <strong>Teskify Phase 0</strong>
    <p>
      <input aria-label="HTTPS or fixture URL" value={url} onChange={e => setUrl(e.target.value)} size={45}/>
      <button disabled={busy || tabs.length >= 2} onClick={() => run(async () => {
        const id = await probe('open', {url});
        setTabs([...tabs, id]); setActive(id); return id;
      })}>Open tab</button>
      <button disabled={busy || tabs.length > 0} onClick={() => run(() => smoke(url))}>Run fixture checks</button>
    </p>
    <p>
      {tabs.map(id => <button key={id} disabled={busy || id === active} onClick={() => run(async () => {
        await probe('switch', {id}); setActive(id); return id;
      })}>{id}</button>)}
      <button disabled={busy || !active} onClick={() => run(async () => {
        const closed = await probe('close', {id:active});
        setTabs(tabs.filter(id => id !== active)); setActive(closed.active); return closed;
      })}>Close tab</button>
      <button disabled={busy || !active} onClick={() => run(async () => {
        await probe('resize', {id:active, width:390, height:400});
        return until(() => probe('measure', {id:active}), v => v?.width === 390 && v.height === 400);
      })}>Resize to 390 × 400</button>
      <button disabled={busy || !active} onClick={() => run(() => probe('capture', {id:active}))}>Save PNG</button>
      <button disabled={busy || !active} onClick={() => run(async () =>
        (await probe('events', {id:active})).slice(-4))}>Latest events</button>
    </p>
    <output aria-live="polite" style={{display:'block',maxHeight:45,overflow:'auto'}}>
      {busy ? 'Running…' : message}
    </output>
  </main>;
}


