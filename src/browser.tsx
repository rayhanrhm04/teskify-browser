import React, { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { ArrowLeft, ArrowRight, ArrowUpRight, Bookmark, Camera, ChevronDown, ChevronRight, Clock3, Ellipsis, File, Globe, Minus, MonitorSmartphone, Moon, PanelBottom, PanelLeft, Pin, Plus, RotateCw, Search, Settings, Square, Sun, X } from 'lucide-react';
import { browser, engines, resolveAddress, type Appearance, type CapturePreview, type Dimensions, type Entry, type ResourceUsage, type ResponsiveSession, type SearchEngine } from './browser-api';
import { Inspector, consoleFrom, inspectorDefaults, requestsFrom, type InspectorSelection } from './inspector';
import { useInspectorFeed } from './inspector-feed';
import { useTabTools } from './tab-tools';
import { isFailed } from './inspector-network';
import { SettingsPage, mib, type Category } from './settings';
import { FindBar } from './find-bar';
import { ResponsiveWorkspace } from './responsive-workspace';
import { ScreenshotPreview } from './screenshot';
import { BugReports } from './bug-reports';
import type { ReportEvidenceDraft } from './browser-api';

import { loadSpaces, moveGroup, profiles, readShellPreferences, saveShellPreferences, saveSpaces, shellDefaults, tones, webUrl, type Group, type Profile, type ShellPreferences, type Space, type Tab } from './spaces';
const darkLogo = new URL('../logo/teskify-app-icons/teskify-icon-hitam.png',import.meta.url).href;
const lightLogo = new URL('../logo/teskify-app-icons/teskify-icon-putih.png',import.meta.url).href;
type Panel = 'bookmarks' | 'history' | 'settings' | 'reports';
type Draft = { entryId?: number; title: string; url: string };

function domain(url?: string) {
  if (!url) return '';
  try { return new URL(url).hostname; } catch { return ''; }
}

function label(tab: Tab) {
  return tab.page?.title || tab.savedTitle || domain(tab.requested) || 'New tab';
}

const profileDefaults = {personal:{tone:'plum',tint:33},work:{tone:'moss',tint:38}} as const;

export function BrowserShell({restore = true, testStorage = false, initialAppearance, privateWindow = false}: {
  restore?: boolean; testStorage?: boolean; initialAppearance: Appearance; privateWindow?:boolean;
}) {
  const [preferences,setPreferences] = useState(() => privateWindow || (testStorage && !restore) ? shellDefaults : readShellPreferences(testStorage));
  const [spaces, setSpaces] = useState(() => loadSpaces(!privateWindow && restore,testStorage,preferences.startup === 'restore' || testStorage));
  const [profile, setProfile] = useState<Profile>('personal');
  const next = useRef(1 + Math.max(...profiles.flatMap(name => spaces[name].tabs.map(item => item.key))));
  const space = spaces[profile];
  const {tabs,active,groups,favorites,tone,tint} = space;
  function editSpace(edit: (value: Space) => Space) {
    setSpaces(old => ({...old,[profile]:edit(old[profile])}));
  }
  function setTabs(edit: Tab[] | ((tabs: Tab[]) => Tab[])) {
    editSpace(old => ({...old,tabs:typeof edit === 'function' ? edit(old.tabs) : edit}));
  }
  function setActive(active: number) {
    const now = Date.now();
    editSpace(old => ({...old,active,tabs:old.tabs.map(item => item.key===old.active && item.key!==active ? {...item,inactiveSince:now} : item)}));
  }
  const [groupName,setGroupName] = useState('');
  const [dragGroup,setDragGroup] = useState<string>();

  const [panel, setPanel] = useState<Panel | null>(null);
  const [composeReport,setComposeReport]=useState(false);
  const [reportEvidence,setReportEvidence]=useState<ReportEvidenceDraft>();
  useEffect(()=>{
    if (panel!=='reports' && reportEvidence) {
      void browser('discard-report-evidence',{profile,token:reportEvidence.token}).catch(()=>{});
      setReportEvidence(undefined);
    }
  },[panel,profile,reportEvidence]);
  const [responsive,setResponsive]=useState<ResponsiveSession>();
  const [address, setAddress] = useState('');
  const [query, setQuery] = useState('');
  const [bookmarks, setBookmarks] = useState<Entry[]>([]);
  const [history, setHistory] = useState<Entry[]>([]);
  const [engine, setEngine] = useState<SearchEngine>('duckduckgo');
  const [customSearch,setCustomSearch] = useState('');
  const [category,setCategory] = useState<Category>('Appearance');
  const [menu,setMenu] = useState(false);
  const menuElement = useRef<HTMLDivElement>(null);
  const menuToggle = useRef<HTMLButtonElement>(null);
  const menuUpdates = useRef(Promise.resolve());
  const syncMenu = useRef<(() => void) | null>(null);
  const [findOpen,setFindOpen] = useState(false);
  const [resources,setResources] = useState<ResourceUsage|null>(null);
  const [resourceError,setResourceError] = useState('');
  const [appearance, setAppearance] = useState(initialAppearance);
  const [effectiveTheme,setEffectiveTheme] = useState<'dark' | 'light'>(initialAppearance === 'dark' ? 'dark' : 'light');
  const [recent,setRecent] = useState<Entry[]>([]);
  const [inspectorOpen,setInspectorOpen] = useState(false);
  const [inspectorCollapsed,setInspectorCollapsed] = useState(false);
  const [inspectorSelections,setInspectorSelections] = useState<Partial<Record<number,InspectorSelection>>>({});
  const [dimensions,setDimensions] = useState<Dimensions>();
  const [capture,setCapture] = useState<CapturePreview>();
  const [draft, setDraft] = useState<Draft>();
  const [feedback, setFeedback] = useState('');
  const [busy, setBusy] = useState(false);
  const [drag, setDrag] = useState<number>();
  const sidebarOpen = preferences.layout === 'auto' ? window.innerWidth >= 720 : preferences.layout === 'vertical';
  const locked = useRef(false);
  const closedTabs = useRef<Record<Profile,Tab[]>>({personal:[],work:[]});
  const startupHandled = useRef(false);
  const contentShortcut = useRef<(payload:{tab:string;action:string})=>void>(()=>{});
  const addressField = useRef<HTMLInputElement>(null);
  const viewport = useRef<HTMLElement>(null);
  const tab = tabs.find(t => t.key === active);
  const view = tab?.view;
  const liveViews=profiles.flatMap(name=>spaces[name].tabs.flatMap(item=>item.view ? [item.view] : [])).join(',');
  const qa=useTabTools(privateWindow ? undefined : view,!panel && !responsive && !capture,liveViews);
  const feed=useInspectorFeed(privateWindow || responsive ? undefined : view,inspectorOpen && !inspectorCollapsed && !panel && !capture,liveViews);
  const inspectorRequests=useMemo(()=>requestsFrom(feed.network),[feed.network]);
  const inspectorMessages=useMemo(()=>consoleFrom(feed.console),[feed.console]);
  const currentUrl = tab?.page?.url && tab.page.url !== 'about:blank' ? tab.page.url : tab?.requested;
  const loading = !!view && (tab?.page?.loading ?? true);
  const showStart = !view && !panel;

  useLayoutEffect(() => {
    const element = menuElement.current;
    if (!menu || !view || panel || !element) return;
    let live = true;
    const update = () => {
      menuUpdates.current = menuUpdates.current.then(async () => {
        if (!live) return;
        const {left,top,right,bottom} = element.getBoundingClientRect();
        await browser('menu-cutout',{id:view,bounds:[Math.floor(left),Math.floor(top),Math.ceil(right),Math.ceil(bottom)]});
      }).catch(error => {
        if (live) { setFeedback(String(error));setMenu(false); }
      });
    };
    const observer = new ResizeObserver(update);
    observer.observe(element);
    syncMenu.current = update;
    return () => {
      live=false;
      syncMenu.current=null;
      observer.disconnect();
      menuUpdates.current = menuUpdates.current.then(async () => { await browser('menu-cutout',{id:view}); }).catch(error => {
        setFeedback(String(error));
      });
    };
  },[menu,view,panel]);

  useEffect(() => {
    if (!menu) return;
    const dismiss = (event:PointerEvent) => {
      if (!(event.target instanceof Node)) return;
      if (!menuElement.current?.contains(event.target) && !menuToggle.current?.contains(event.target)) setMenu(false);
    };
    document.addEventListener('pointerdown',dismiss,true);
    return () => document.removeEventListener('pointerdown',dismiss,true);
  },[menu]);

  useEffect(() => { setFindOpen(false); },[view,panel]);

  async function perform(task: () => Promise<void>) {
    if (locked.current) return;
    locked.current = true;
    setBusy(true);
    setFeedback('');
    try { await task(); }
    catch (error) { setFeedback(String(error)); }
    finally { locked.current = false; setBusy(false); }
  }

  async function layout() {
    if (!viewport.current) return;
    const {left, top, right, bottom} = viewport.current.getBoundingClientRect();
    const x = Math.ceil(left);
    const y = Math.ceil(top);
    const width = Math.floor(right) - x;
    const height = Math.floor(bottom) - y;
    if (width >= 1 && height >= 1) {
      await browser('layout', {x, y, width, height});
      syncMenu.current?.();
      setDimensions(old => old?.width === width && old.height === height ? old : {width,height});
    }
  }

  useLayoutEffect(() => {
    const system = window.matchMedia('(prefers-color-scheme: dark)');
    const sync = () => {
      const effective = appearance === 'system'
        ? system.matches ? 'dark' : 'light'
        : appearance;
      document.documentElement.dataset.theme = effective;
      setEffectiveTheme(effective);
    };
    sync();
    if (appearance === 'system') system.addEventListener('change', sync);
    return () => system.removeEventListener('change', sync);
  }, [appearance]);

  async function changeAppearance(mode: Appearance) {
    await browser('save-appearance',{mode});
    setAppearance(mode);
  }

  useEffect(() => {
    if (!showStart) return;
    let live = true;
    browser('history',{profile}).then(rows => {
      if (live) setRecent(rows.filter((row,index) => rows.findIndex(item => item.url === row.url) === index).slice(0,5));
    }).catch(() => { if (live) setRecent([]); });
    return () => { live = false; };
  }, [showStart,profile]);

  useEffect(() => {
    let live=true;
    let pending=false;
    let changed=false;
    let frame=0;
    function schedule() {
      changed=true;
      if (pending) return;
      pending=true;
      frame=requestAnimationFrame(async()=>{
        changed=false;
        try {await layout();} catch (error) {if (live) setFeedback(String(error));}
        pending=false;
        if (live && changed) schedule();
      });
    }
    const observer = new ResizeObserver(schedule);
    if (viewport.current) observer.observe(viewport.current);
    return () => {live=false;cancelAnimationFrame(frame);observer.disconnect();};
  }, [responsive]);

  useEffect(() => { if (!privateWindow) saveSpaces(spaces,testStorage); }, [spaces,testStorage,privateWindow]);
  useEffect(() => { if (!privateWindow) saveShellPreferences(preferences,testStorage); },[preferences,testStorage,privateWindow]);

  useEffect(() => {
    let live = true;
    let timer: ReturnType<typeof setTimeout>;
    async function sample() {
      if (!document.hidden) {
        try {
          const usage=await browser('resource-usage');
          if (live) { setResources(usage); setResourceError(''); }
        } catch (reason) { if (live) { setResources(null); setResourceError(String(reason)); } }
      }
      if (live) timer=setTimeout(sample,2500);
    }
    const begin=setTimeout(sample,2500);
    return () => {live=false;clearTimeout(begin);clearTimeout(timer);};
  },[]);

  useEffect(() => {
    let live = true;
    browser('settings',{profile}).then(result => { if (live) { setEngine(result.searchEngine);setCustomSearch(result.customSearch ?? ''); } }).catch(e => {
      if (live) setFeedback(String(e));
    });
    return () => { live = false; };
  }, [profile]);

  useEffect(() => {
    let live = true;
    const task = setTimeout(() => {
      if (panel === 'history') {
        browser('history', {query,profile}).then(rows => { if (live) setHistory(rows); }).catch(e => { if (live) setFeedback(String(e)); });
      } else if (!panel || panel === 'bookmarks') {
        browser('bookmarks', {query: panel ? query : '',profile}).then(rows => { if (live) setBookmarks(rows); }).catch(e => { if (live) setFeedback(String(e)); });
      }
    }, 70);
    return () => { live = false; clearTimeout(task); };
  }, [panel, query, draft, profile]);

  useEffect(() => {
    if (!view) return;
    let live = true;
    let timer: ReturnType<typeof setTimeout>;
    async function refresh() {
      try {
        const page = await browser('page', {id:view});
        if (live) setTabs(t => t.map(item => item.view === view && JSON.stringify(item.page) !== JSON.stringify(page) ? {...item,page} : item));
      } catch {
        // Keep the last page state if a background poll fails during a window or tab transition.
      }
      if (live) timer = setTimeout(refresh, 250);
    }
    void refresh();
    return () => { live = false; clearTimeout(timer); };
  }, [view]);

  useEffect(() => {
    if (document.activeElement !== addressField.current) setAddress(currentUrl ?? '');
  }, [currentUrl]);

  async function selectTab(target: Tab) {
    let child = target.view;
    const protect = target.protected;
    if (!child && target.requested) {
      await layout();
      child = await browser('open',{url:target.requested,profile,protect});
      if (target.zoom && target.zoom!==1) await browser('zoom',{id:child,factor:target.zoom});
    } else if (child) await browser('switch', {id:child,protect});
    setTabs(old => old.map(item => item.key === target.key ? {...item,view:child,sleeping:false,automatic:false,protected:protect,inactiveSince:undefined} : item));
    await browser('surface', {covered: !child});
    setActive(target.key);
    setAddress(target.page?.url === 'about:blank' ? target.requested ?? '' : target.page?.url ?? target.requested ?? '');
    setPanel(null);
    setMenu(false);
    setDraft(undefined);
  }

  async function changeProfile(name: Profile) {
    if (name === profile) return;
    await browser('surface', {covered:true});
    const target = spaces[name].tabs.find(item => item.key === spaces[name].active);
    if (target?.view) {
      await browser('switch',{id:target.view,protect:target.protected});
      await browser('surface',{covered:false});
      setSpaces(old => ({...old,[name]:{...old[name],tabs:old[name].tabs.map(item => item.key===target.key ? {...item,sleeping:false,automatic:false} : item)}}));
    } else if (target?.requested) {
      await layout();
      const child = await browser('open',{url:target.requested,profile:name,protect:target.protected});
      setSpaces(old => ({...old,[name]:{...old[name],tabs:old[name].tabs.map(item => item.key === target.key ? {...item,view:child} : item)}}));
      await browser('surface',{covered:false});
    }
    setBookmarks([]); setHistory([]); setQuery(''); setDraft(undefined);
    setPanel(null); setAddress(target?.page?.url ?? target?.requested ?? '');
    setProfile(name);
    setMenu(false);
  }

  async function openFavorite(url: string) {
    const existing = tabs.find(item => (item.page?.url ?? item.requested) === url);
    if (existing) { await selectTab(existing); return; }
    if (tabs.length >= 24) throw Error('Close a tab before opening another.');
    const target: Tab = {key:next.current++,requested:url};
    await layout();
    const child = await browser('open',{url,profile});
    const ready = {...target,view:child};
    setTabs(old => [...old,ready]);
    await selectTab(ready);
  }

  function toggleFavorite() {
    if (!currentUrl || !tab) return;
    editSpace(old => ({...old,favorites:old.favorites.some(item => item.url === currentUrl)
      ? old.favorites.filter(item => item.url !== currentUrl)
      : [...old.favorites,{url:currentUrl,title:label(tab)}]}));
  }

  function addGroup() {
    const title = groupName.trim();
    if (!title) return;
    const group: Group = {id:crypto.randomUUID(),title};
    editSpace(old => ({...old,groups:[...old.groups,group]}));
    setGroupName('');
  }

  async function addTab() {
    if (tabs.length >= 24) return;
    const target = {key:next.current++};
    await selectTab(target);
    setTabs([...tabs,target]);
    setTimeout(() => addressField.current?.focus(), 0);
  }

  async function closeTab(target: Tab) {
    const remaining = tabs.filter(t => t.key !== target.key);
    const fallback = remaining[Math.max(0,tabs.indexOf(target)-1)] ?? {key:next.current++};
    if (active === target.key) await browser('surface', {covered:true});
    try { if (target.view) await browser('close', {id:target.view}); }
    catch (error) { if (active===target.key && !panel) await browser('surface',{covered:false}); throw error; }
    const requested = target.page?.url && target.page.url !== 'about:blank' ? target.page.url : target.requested;
    if (requested) closedTabs.current[profile] = [{...target,requested,view:undefined,page:undefined,savedTitle:label(target)},...closedTabs.current[profile]].slice(0,20);
    setInspectorSelections(old=>{const next={...old};delete next[target.key];return next;});
    setTabs(remaining.length ? remaining : [fallback]);
    if (active === target.key) await selectTab(fallback);
  }

  async function insertTab(target: Tab, index = tabs.length) {
    if (tabs.length >= 24) throw Error('Close a tab before opening another.');
    const item:Tab = {...target,key:next.current++,view:undefined,sleeping:false,automatic:false};
    if (item.requested) {
      await layout();
      item.view = await browser('open',{url:item.requested,profile,protect:item.protected});
      if (item.zoom && item.zoom!==1) await browser('zoom',{id:item.view,factor:item.zoom});
    }
    setTabs(old => [...old.slice(0,index),item,...old.slice(index)]);
    await selectTab(item);
  }

  async function reopenTab() {
    const target = closedTabs.current[profile][0];
    if (!target) return;
    await insertTab(target);
    closedTabs.current[profile].shift();
  }

  function reorder(from: number, to: number) {
    if (from === to) return;
    setTabs(previous => {
      const source = previous.find(t => t.key === from);
      const target = previous.findIndex(t => t.key === to);
      if (!source || target < 0) return previous;
      const updated = previous.filter(t => t.key !== from);
      updated.splice(target,0,source);
      return updated;
    });
  }

  async function go(value: string) {
    if (!tab) return;
    const url = resolveAddress(value,engine,customSearch);
    if (!url) return;
    await layout();
    if (tab.view) await browser('navigate', {id:tab.view,url});
    const child = tab.view ?? await browser('open', {url,profile,protect:tab.protected});
    setTabs(t => t.map(item => item.key === tab.key ? {...item, view:child,requested:url,page:undefined} : item));
    await browser('surface', {covered:false});
    setPanel(null);
    setMenu(false);
    setDraft(undefined);
    setAddress(url);
    addressField.current?.blur();
  }

  async function showPanel(nextPanel: Panel) {
    const closing = panel === nextPanel;
    await browser('surface', {covered: !closing || !view});
    setPanel(closing ? null : nextPanel);
    setMenu(false);
    setDraft(undefined);
    setQuery('');
  }

  async function showReports(compose=false,screenshot=false) {
    if (privateWindow) return;
    const evidence=compose && view
      ? await browser('prepare-report-evidence',{id:view,profile,screenshot})
      : undefined;
    setComposeReport(compose);
    await showPanel('reports');
    setReportEvidence(evidence);
  }

  function toggleSidebar() { setPreferences(previous => ({...previous,layout:sidebarOpen ? 'horizontal' : 'vertical'})); }

  async function saveEngine(newEngine:SearchEngine, template?:string) {
    await browser('save-settings',{searchEngine:newEngine,customSearch:template,profile});
    setEngine(newEngine);
    if (newEngine==='custom') setCustomSearch(template ?? '');
  }

  async function resetSettings() {
    await changeAppearance('system');
    await browser('reset-preferences',{profile});
    await changeMemorySaver(false);
    setPreferences(shellDefaults);
    setEngine('duckduckgo');setCustomSearch('');
    editSpace(old => ({...old,...profileDefaults[profile],accent:undefined,sleepMinutes:15,exceptions:[]}));
    setFeedback('Settings reset.');
  }

  async function protectTab(protectedTab:boolean) {
    if (!tab || !view) return;
    await browser('protect-tab',{id:view,protected:protectedTab});
    setTabs(old => old.map(item => item.key===tab.key ? {...item,protected:protectedTab} : item));
  }

  async function toggleInspector() {
    if (!inspectorOpen) setInspectorCollapsed(false);
    setInspectorOpen(!inspectorOpen);
  }

  async function openResponsive() {
    if (!view || panel || privateWindow) return;
    const session=await browser('responsive-enter',{source:view});
    setMenu(false);
    setResponsive(session);
  }

  const memoryJob=useRef<{profile:Profile;cancelled:boolean;done:Promise<string|undefined>}|undefined>(undefined);

  async function changeMemorySaver(enabled:boolean) {
    editSpace(old => ({...old,memorySaver:enabled}));
    if (!enabled) {
      const job=memoryJob.current;
      if (job?.profile===profile) job.cancelled=true;
      const pending=job?.profile===profile ? await job.done : undefined;
      for (const item of tabs) {
        if (!item.view || (!item.automatic && item.view!==pending)) continue;
        await browser('resume-tab',{id:item.view});
        setTabs(old => old.map(candidate => candidate.key===item.key ? {...candidate,sleeping:false,automatic:false} : candidate));
      }
    }
  }

  async function manageInactive(action:'sleep-tab'|'unload-tab') {
    let changed=0;
    let skipped=0;
    for (const item of tabs) {
      if (!item.view || item.key===active || item.protected || (action==='sleep-tab' && item.sleeping)) continue;
      const result = await browser(action,{id:item.view,exceptions:space.exceptions ?? []});
      if (!result.changed) { skipped++; continue; }
      changed++;
      const patch = action==='sleep-tab' ? {sleeping:true,automatic:false} : {view:undefined,page:undefined,sleeping:false,automatic:false,requested:item.page?.url || item.requested,savedTitle:label(item)};
      setTabs(old => old.map(tab => tab.key===item.key ? {...tab,...patch} : tab));
    }
    setFeedback(`${changed} tabs ${action==='sleep-tab' ? 'put to sleep' : 'unloaded'}${skipped ? ` · ${skipped} skipped` : ''}.`);
  }

  const memoryTick = useRef<()=>void>(()=>{});
  memoryTick.current = () => {
    if (!space.memorySaver || locked.current || memoryJob.current) return;
    const eligible = tabs.filter(item => item.view && item.key!==active && !item.protected && !item.sleeping
      && item.inactiveSince && Date.now()-item.inactiveSince >= (space.sleepMinutes ?? 15)*60000);
    if (!eligible.length) return;
    const job={profile,cancelled:false,done:Promise.resolve<string|undefined>(undefined)};
    memoryJob.current=job;
    job.done=(async()=>{
      for (const item of eligible) {
        if (job.cancelled || locked.current) return;
        const result=await browser('sleep-tab',{id:item.view,exceptions:space.exceptions ?? []});
        if (!result.changed) continue;
        if (!job.cancelled) editSpace(old=>({
          ...old,tabs:old.tabs.map(candidate=>candidate.view===item.view && candidate.key!==old.active
            ? {...candidate,sleeping:true,automatic:true} : candidate),
        }));
        return item.view;
      }
    })().catch(()=>undefined).finally(()=>{memoryJob.current=undefined;});
  };
  useEffect(() => {
    const timer=setInterval(() => memoryTick.current(),15000);
    return () => clearInterval(timer);
  },[]);

  useEffect(() => {
    if (startupHandled.current) return;
    startupHandled.current=true;
    if (privateWindow || testStorage) return;
    if (preferences.startup==='url' && preferences.startupUrl) void perform(() => go(preferences.startupUrl));
    else if (preferences.startup==='restore' && tab?.requested) void perform(() => selectTab(tab));
  });

  async function menuAction(task:()=>Promise<void>) {
    setMenu(false);
    await task();
  }

  async function showSettings(next:Category) {
    setCategory(next);
    await browser('surface',{covered:true});
    setPanel('settings');setMenu(false);
  }

  async function zoomPage(factor:number) {
    if (!view || !tab) return;
    await browser('zoom',{id:view,factor});
    setTabs(old => old.map(item => item.key===tab.key ? {...item,zoom:factor} : item));
  }

  function openScreenshot() {
    return perform(async()=>{
      if (!view || loading || capture) return;
      setCapture(await browser('capture-preview',{id:view}));
    });
  }

  function openDesktopScreenshot() {
    return perform(async()=>{
      if (capture || privateWindow) return;
      setCapture(await browser('capture-desktop'));
    });
  }

  function switchTabBy(offset: number) {
    const index = tabs.findIndex(item => item.key === active);
    const target = tabs[(index + offset + tabs.length) % tabs.length];
    if (target) void perform(() => selectTab(target));
  }

  contentShortcut.current = payload => {
    if (payload.tab!==view || panel || menu || responsive || capture) return;
    switch (payload.action) {
      case 'address': addressField.current?.focus();addressField.current?.select();break;
      case 'find': setFindOpen(true);break;
      case 'fullscreen': windowAction('fullscreen');break;
      case 'exit-fullscreen': windowAction('exit-fullscreen');break;
      case 'new-tab': void perform(addTab);break;
      case 'reopen-tab': void perform(reopenTab);break;
      case 'close-tab': if (tab) void perform(() => closeTab(tab));break;
      case 'next-tab': switchTabBy(1);break;
      case 'previous-tab': switchTabBy(-1);break;
      case 'inspector': if (!privateWindow) void perform(toggleInspector);break;
    }
  };

  useEffect(() => {
    const subscription=listen<{tab:string;action:string}>('browser-shortcut',event=>contentShortcut.current(event.payload));
    void subscription.catch(error => console.error('Browser shortcut subscription failed',error));
    return () => {void subscription.then(unlisten=>unlisten(),()=>{});};
  },[]);

  useEffect(() => {
    function shortcuts(e: KeyboardEvent) {
      if (responsive || capture || e.defaultPrevented || e.isComposing || e.repeat) return;
      if (e.key==='F11') {e.preventDefault();windowAction('fullscreen');return;}
      if (e.key==='Escape') {if (menu) setMenu(false); else if (findOpen) setFindOpen(false); else windowAction('exit-fullscreen');return;}
      if (!e.ctrlKey) return;
      switch (e.key.toLowerCase()) {
        case 'l': e.preventDefault(); addressField.current?.focus(); addressField.current?.select(); break;
        case 'b': e.preventDefault(); toggleSidebar(); break;
        case 'i': if (e.shiftKey && !privateWindow) { e.preventDefault(); void perform(toggleInspector); } break;
        case 's': if (e.altKey) { e.preventDefault(); toggleSidebar(); } break;
        case 't': e.preventDefault(); void perform(e.shiftKey ? reopenTab : addTab); break;
        case 'f': if (view && !panel) { e.preventDefault();setFindOpen(true); } break;
        case 'w': if (tab) { e.preventDefault(); void perform(() => closeTab(tab)); } break;
        case 'tab': e.preventDefault(); switchTabBy(e.shiftKey ? -1 : 1); break;
      }
    }
    window.addEventListener('keydown', shortcuts);
    return () => window.removeEventListener('keydown', shortcuts);
  });

  const [popupQueue, setPopupQueue] = useState<{source:string; url:string; profile:Profile}[]>([]);
  const openingPopup = useRef(false);

  useEffect(() => {
    if (responsive) return;
    let live = true;
    let timer: ReturnType<typeof setTimeout>;
    async function poll() {
      try {
        const pending = await browser('pending-windows');
        if (live && pending.length) setPopupQueue(current => [...current, ...pending]);
      } catch {
        // Keep polling if a popup arrives while the shell is switching tabs or profiles.
      }
      if (live) timer = setTimeout(poll, 200);
    }
    void poll();
    return () => { live = false; clearTimeout(timer); };
  }, [responsive]);

  useEffect(() => {
    const item = popupQueue[0];
    if (!item || responsive || openingPopup.current || locked.current || busy) return;
    if (item.profile !== profile) {
      void perform(() => changeProfile(item.profile));
      return;
    }
    openingPopup.current = true;
    void perform(async () => {
      try {
        if (item.url === 'about:blank') {
          if (tabs.length >= 24) setFeedback('Close a tab before opening another.');
          else await addTab();
          return;
        }
        if (tabs.length >= 24) {
          const source = tabs.find(tab => tab.view === item.source);
          const target = source?.view ?? view;
          if (target) await browser('navigate', {id: target, url: item.url});
          else setFeedback('Close a tab before opening another.');
          return;
        }
        await insertTab({key: 0, requested: item.url});
      } finally {
        openingPopup.current = false;
        setPopupQueue(current => current.slice(1));
      }
    });
  }, [popupQueue, profile, responsive, tabs, view, busy]);

  function renderTab(item: Tab) {
    const index = tabs.indexOf(item);
    return <div key={item.key}
            className={'tab'+(item.key === active ? ' selected' : '')+(drag === item.key ? ' dragging' : '')}
            draggable onDragStart={e => { setDrag(item.key); e.dataTransfer.setData('text/plain',String(item.key)); }}
            onDragEnd={() => setDrag(undefined)} onDragOver={e => { if (drag !== undefined) e.preventDefault(); }}
            onDrop={e => { if (drag !== undefined) { e.preventDefault(); reorder(drag,item.key); setDrag(undefined); } }}>
            <button role="tab" aria-selected={item.key === active} title={label(item)}
              onKeyDown={e => {
                const offset = ['ArrowLeft','ArrowUp'].includes(e.key) ? -1 : ['ArrowRight','ArrowDown'].includes(e.key) ? 1 : 0;
                if (!offset) return;
                const target = tabs[index+offset];
                if (!target) return;
                e.preventDefault();
                if (e.altKey) reorder(item.key,target.key);
                else void perform(() => selectTab(target));
              }} onClick={() => void perform(() => selectTab(item))}>
                <span className={'tab-mark'+((item.view || item.requested) ? '' : ' blank') + (item.pinned ? ' pinned' : '')} aria-hidden="true">
                  {item.page?.favicon ? <img className="site-favicon" alt="" src={item.page.favicon}/>
                    : item.pinned ? <Pin/> : (item.view || item.requested) ? <Globe/> : <File/>}
                  {item.pinned && item.page?.favicon && <span className="pinned-dot"/>}
                </span><span className="tab-label">{label(item)}</span>{item.sleeping && <Moon className="tab-sleep" aria-label="Sleeping"/>}
            </button>
            <button className="tab-close" title="Close tab" aria-label={'Close '+label(item)} disabled={busy}
              onClick={() => void perform(() => closeTab(item))}><X/></button>
          </div>;
    }

  function renderGroup(group: Group): React.ReactNode {
    return <div className="tab-group" key={group.id}
      onDragOver={e => { if (drag !== undefined || dragGroup) { e.preventDefault(); e.stopPropagation(); } }}
      onDrop={e => {
        if (drag === undefined && !dragGroup) return;
        e.preventDefault(); e.stopPropagation();
        if (dragGroup) editSpace(old => ({...old,groups:moveGroup(old.groups,dragGroup,group.id)}));
        else setTabs(old => old.map(item => item.key === drag ? {...item,group:group.id,pinned:false} : item));
        setDrag(undefined); setDragGroup(undefined);
      }}>
      <button className="group-label" type="button" draggable onDragStart={e => { setDragGroup(group.id); e.dataTransfer.setData('text/plain',group.id); }}
        onDragEnd={() => setDragGroup(undefined)} aria-expanded={!group.collapsed}
        onClick={() => editSpace(old => ({...old,groups:old.groups.map(g => g.id === group.id ? {...g,collapsed:!g.collapsed} : g)}))}>
        {group.collapsed ? <ChevronRight/> : <ChevronDown/>}<span>{group.title}</span>
      </button>
      {!group.collapsed && <div className="group-children" role="group" aria-label={group.title}>
        {tabs.filter(item => item.group === group.id && !item.pinned).map(renderTab)}
        {groups.filter(child => child.parent === group.id).map(renderGroup)}
      </div>}
    </div>;
  }

  const entries = panel === 'history' ? history : bookmarks;
  const canRetry = !panel && tab?.page?.fault != null;
  const failed = inspectorRequests.filter(isFailed).length;
  const errors = inspectorMessages.filter(row => row.level === 'error').length;
  const windowAction = (operation: string) => void browser('window-action',{operation}).catch(error => setFeedback(String(error)));
  const theme = {'--profile-color': space.accent ?? tones[tone].color, '--profile-ink': tones[tone].ink, '--profile-strength': tint+'%'} as React.CSSProperties;
  const zoom = tab?.zoom ?? 1;
  const pageTools = !!view && !panel;
  if (responsive) return <ResponsiveWorkspace initial={responsive} onBack={()=>setResponsive(undefined)} theme={theme} resources={resources}/>;
  return <main className={'browser-shell'+(sidebarOpen ? ' rail-open' : ' rail-closed')} style={theme}>
    <aside className="rail" id="browser-rail" aria-label="Tabs and library">
      <div className="rail-heading" data-tauri-drag-region>
        <span className="brand" data-tauri-drag-region="deep"><img className="brand-mark" src={effectiveTheme === 'dark' ? lightLogo : darkLogo} alt="" draggable={false}/>Teskify</span>
        {privateWindow ? <span className="private-label">Private</span> : <label className="profile-choice"><span className="sr-only">Browser profile</span><select aria-label="Browser profile" value={profile} disabled={busy}
          onChange={e => { const name = e.target.value as Profile; void perform(() => changeProfile(name)); }}>
          <option value="personal">Personal</option><option value="work">Work</option>
        </select></label>}
      </div>
      {sidebarOpen && <div className="favorites">
        <div className="section-title"><span>Favorites</span>{currentUrl && <button type="button" className="icon" title="Toggle favorite for this page"
          aria-label={favorites.some(item => item.url === currentUrl) ? 'Remove favorite' : 'Add favorite'} onClick={toggleFavorite}>{favorites.some(item => item.url === currentUrl) ? <Minus/> : <Plus/>}</button>}</div>
        {favorites.length ? <div className="favorite-grid">{favorites.map(item => <button key={item.url} title={item.title} aria-label={'Open favorite '+item.title} onClick={() => void perform(() => openFavorite(item.url))}>
          <Globe aria-hidden="true"/><small>{item.title}</small>
        </button>)}</div> : <p className="no-favorites">No favorites yet</p>}
      </div>}
      <div className="tabs-heading">
        <span>Tabs</span>
        <button className="icon" title="New tab (Ctrl+T)" aria-label="New tab" disabled={tabs.length >= 24 || busy} onClick={() => void perform(addTab)}><Plus/></button>
      </div>
      <div className="tab-list" role="tablist" aria-label="Browser tabs" aria-orientation={sidebarOpen ? 'vertical' : 'horizontal'}
        data-tauri-drag-region={sidebarOpen ? undefined : true}>
        {!sidebarOpen && tabs.map(renderTab)}
        {sidebarOpen && <>
          {tabs.filter(item => item.pinned).map(renderTab)}
          {groups.filter(group => !group.parent).map(group => renderGroup(group))}
          {tabs.filter(item => !item.pinned && !item.group).map(renderTab)}
        </>}
      </div>
      {!sidebarOpen && <div className="title-bar-grip" aria-hidden="true" data-tauri-drag-region/>}
      {sidebarOpen && <details className="organize">
        <summary>Organize tabs</summary>
        <div className="organize-body">
          {tab && <><button disabled={!tab.requested} onClick={() => setTabs(items => items.map(item => item.key === active ? {...item,pinned:!item.pinned,group:item.pinned ? item.group : undefined} : item))}>{tab.pinned ? 'Unpin current tab' : 'Pin current tab'}</button>
          {!!groups.length && <label>Move current tab<select value={tab.group ?? ''} onChange={e => { const destination = e.target.value; setTabs(items => items.map(item => item.key === active ? {...item,group:destination || undefined,pinned:false} : item)); }}>
            <option value="">Outside groups</option>{groups.map(g => <option key={g.id} value={g.id}>{g.title}</option>)}
          </select></label>}</>}
          <form className="group-create" onSubmit={e => { e.preventDefault(); addGroup(); }}>
            <input aria-label="Group name" placeholder="Group name" maxLength={48} value={groupName} onChange={e => setGroupName(e.target.value)}/>
            <button type="submit" disabled={!groupName.trim()}>Add</button>
          </form>
          {groups.map(group => <label className="group-setting" key={group.id}>{group.title}
            <button type="button" aria-label={'Remove group '+group.title} onClick={() => editSpace(old => ({
              ...old,
              groups:old.groups.filter(g => g.id !== group.id).map(g => g.parent === group.id ? {...g,parent:group.parent} : g),
              tabs:old.tabs.map(item => item.group === group.id ? {...item,group:group.parent} : item),
            }))}>Remove group</button>
            <select aria-label={'Parent of '+group.title} value={group.parent ?? ''} onChange={e => {
              const parent=e.target.value; editSpace(old => ({...old,groups:moveGroup(old.groups,group.id,parent || undefined)}));
            }}>
              <option value="">Top level</option>{groups.filter(candidate => candidate.id !== group.id).map(candidate => {
                const unavailable=moveGroup(groups,group.id,candidate.id) === groups;
                return <option key={candidate.id} value={candidate.id} disabled={unavailable}>{candidate.title}</option>;
              })}
            </select>
          </label>)}
        </div>
      </details>}
      <div className="tools">
        {(['bookmarks','history','settings'] as const).map(item => <button key={item}
          className={'tool'+(panel === item ? ' pressed' : '')} aria-pressed={panel === item} disabled={busy}
          onClick={() => void perform(() => showPanel(item))}>
          <span className="tool-mark" aria-hidden="true">{item === 'bookmarks' ? <Bookmark/> : item === 'history' ? <Clock3/> : <Settings/>}</span>
          {item[0].toUpperCase()+item.slice(1)}
        </button>)}
      </div>
    </aside>
    <div className="browser-pane">
    <header className="chrome">
      <div className="toolbar">
        <div className="navigation">
          <button className="icon rail-toggle" aria-label="Toggle sidebar" aria-controls="browser-rail"
            aria-expanded={sidebarOpen} title={sidebarOpen ? 'Collapse sidebar' : 'Expand sidebar'} onClick={toggleSidebar}>
            <PanelLeft/>
          </button>
          <button className="icon" aria-label="Back" title="Back" disabled={!tab?.page?.back || !!panel || busy} onClick={() => void perform(async () => { await browser('back',{id:view}); })}><ArrowLeft/></button>
          <button className="icon" aria-label="Forward" title="Forward" disabled={!tab?.page?.forward || !!panel || busy} onClick={() => void perform(async () => { await browser('forward',{id:view}); })}><ArrowRight/></button>
          <button className="icon" aria-label={loading ? 'Stop' : 'Reload'} title={loading ? 'Stop' : 'Reload'} disabled={!view || !!panel || busy} onClick={() => void perform(async () => { await browser(loading ? 'stop' : 'reload',{id:view}); })}>{loading ? <X/> : <RotateCw/>}</button>
        </div>
        <form className="address" onSubmit={e => { e.preventDefault(); void perform(() => go(address)); }}>
          <Search aria-hidden="true" className="address-search"/>
          <input ref={addressField} type="text" spellCheck={false} aria-label="Search or enter address"
            placeholder="Search or enter address" value={address} onChange={e => setAddress(e.target.value)}
            onBlur={() => { if (!locked.current) setAddress(currentUrl ?? ''); }} />
          <button type="submit" className="icon" title="Go" aria-label="Go" disabled={!address.trim() || busy}><ArrowUpRight/></button>
          <button type="button" className="icon star" title="Save bookmark" aria-label="Save bookmark" disabled={!currentUrl || busy} onClick={() => void perform(async () => {
            if (!currentUrl) return;
            await browser('surface',{covered:true});
            const list = await browser('bookmarks',{query:currentUrl,profile});
            const existing = list.find(row => row.url === currentUrl);
            setPanel('bookmarks'); setQuery('');
            setDraft({entryId:existing?.id,title:existing?.title ?? (tab ? label(tab) : ''),url:currentUrl});
          })}><Bookmark/></button>
        </form>
        {!privateWindow && <button className="toolbar-action" aria-label="Responsive Mode" title="Responsive Mode"
          disabled={!pageTools || busy} onClick={()=>void perform(openResponsive)}><MonitorSmartphone/><span>Responsive</span></button>}
        <button className="toolbar-action" aria-label="Inspector" aria-pressed={inspectorOpen && !panel}
          disabled={!!panel || privateWindow || busy} onClick={() => void perform(toggleInspector)}><PanelBottom/><span>Inspector</span></button>
        {!privateWindow && <button type="button" className="icon" title="Capture desktop" aria-label="Capture desktop"
          disabled={busy} onClick={()=>void openDesktopScreenshot()}><Camera/></button>}
        <button ref={menuToggle} type="button" className="icon" aria-label="Browser menu" aria-expanded={menu} aria-controls="browser-menu" disabled={busy} onClick={() => setMenu(open => !open)}><Ellipsis/></button>
        <label className="toolbar-theme">{effectiveTheme === 'dark' ? <Moon/> : <Sun/>}
          <select aria-label="Appearance mode" value={appearance} disabled={busy}
            onChange={e => { const mode=e.target.value as Appearance; void perform(() => changeAppearance(mode)); }}>
            <option value="light">Light</option><option value="dark">Dark</option><option value="system">System</option>
          </select>
        </label>
        <div className="window-controls">
          <button className="icon" aria-label="Minimize window" onClick={() => windowAction('minimize')}><Minus/></button>
          <button className="icon" aria-label="Toggle maximize window" onClick={() => windowAction('maximize')}><Square/></button>
          <button className="icon close-window" aria-label="Close window" onClick={() => windowAction('close')}><X/></button>
        </div>
      </div>
      {findOpen && view && !panel && <FindBar key={view} view={view} onClose={() => setFindOpen(false)}/>}
      <div className={'progress'+(loading && !panel ? ' loading' : '')} />
    </header>
    {menu && <div ref={menuElement} className="browser-menu" id="browser-menu" aria-label="Browser actions">
      <button onClick={() => void perform(() => menuAction(addTab))}>New tab <kbd>Ctrl+T</kbd></button>
      <button onClick={() => void perform(() => menuAction(async () => {await browser('private-window');}))}>New private window</button>
      <button disabled={!closedTabs.current[profile].length} onClick={() => void perform(() => menuAction(reopenTab))}>Reopen closed tab <kbd>Ctrl+Shift+T</kbd></button>
      <button disabled={!currentUrl || !tab} onClick={() => void perform(() => menuAction(() => insertTab({key:0,requested:currentUrl,savedTitle:tab && label(tab),group:tab?.group},tabs.indexOf(tab!)+1)))}>Duplicate tab</button>
      <button disabled={!view} aria-pressed={!!tab?.protected} onClick={() => void perform(() => menuAction(() => protectTab(!tab?.protected)))}>{tab?.protected ? 'Remove testing protection' : 'Protect tab for testing'}</button>
      <div className="menu-zoom" aria-label="Page zoom"><span>Zoom</span><button aria-label="Zoom out" disabled={!pageTools || zoom<=0.5} onClick={() => void perform(() => zoomPage(Math.max(0.5,Math.round((zoom-0.1)*100)/100)))}>−</button><button aria-label="Reset zoom" disabled={!pageTools} onClick={() => void perform(() => zoomPage(1))}>{Math.round(zoom*100)}%</button><button aria-label="Zoom in" disabled={!pageTools || zoom>=2} onClick={() => void perform(() => zoomPage(Math.min(2,Math.round((zoom+0.1)*100)/100)))}>+</button></div>
      <button onClick={() => void perform(() => menuAction(async () => {await browser('window-action',{operation:'fullscreen'});}))}>Fullscreen <kbd>F11</kbd></button>
      <button disabled={!pageTools} onClick={() => void perform(() => menuAction(async () => {setFindOpen(true);}))}>Find in page <kbd>Ctrl+F</kbd></button>
      {!privateWindow && <button disabled={!pageTools} onClick={() => void perform(() => menuAction(() => qa.send('qa-hard-reload',{})))}>Hard reload</button>}
      <button disabled={!pageTools} onClick={() => void perform(() => menuAction(async () => {await browser('print',{id:view});}))}>Print</button>
      <button disabled={!pageTools} onClick={() => void perform(() => menuAction(async () => {const pdf=await browser('save-pdf',{id:view});if (pdf) setFeedback('PDF saved.');}))}>Save page as PDF</button>
      <hr/>
      <button onClick={() => void perform(() => showSettings('Downloads'))}>Downloads</button>
      <button onClick={() => void perform(() => showSettings('Performance'))}>Resource monitor</button>
      {!privateWindow && <button onClick={()=>void perform(()=>showReports())}>Bug reports</button>}
      {!privateWindow && <button disabled={!view || loading || !!panel || busy}
        onClick={()=>void perform(()=>showReports(true))}>Report current page</button>}
      <button onClick={() => void perform(() => showSettings('General'))}>Settings</button>
    </div>}
    <div className="viewport-slot">
    <section ref={viewport} className={'viewport'+(showStart ? ' start' : '')} aria-label={panel ?? 'Browser viewport'}>
      {showStart && <div className="start-content">
        <h1>New tab</h1>
        <form className="start-search" onSubmit={e => {
          e.preventDefault();
          const input = new FormData(e.currentTarget).get('address');
          void perform(() => go(String(input ?? '')));
        }}>
          <input name="address" aria-label="Search the web" placeholder={'Search with '+(engine==='custom' ? 'your search engine' : engines[engine].label)+' or enter a URL'}/>
          <button type="submit" disabled={busy}>Open</button>
        </form>
        <p className="start-shortcut"><span><kbd>Ctrl</kbd> <kbd>L</kbd> Focus address bar</span>
          <span><kbd>Ctrl</kbd> <kbd>B</kbd> Toggle sidebar</span>
          <span><kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>I</kbd> Inspector</span></p>
        {!!recent.length && <div className="saved"><h2>Recent</h2>
          {recent.map(row => <button key={row.id} onClick={() => void perform(() => go(row.url))}>
            <span>{row.title || domain(row.url)}</span><small>{domain(row.url)}</small></button>)}
        </div>}
      </div>}
      {panel && <div className={panel === 'settings' ? 'library settings-library' : 'library'}>
        <div className="library-heading"><h1>{panel==='reports'?'Bug reports':panel[0].toUpperCase()+panel.slice(1)}</h1>
          <button onClick={() => void perform(() => showPanel(panel))}>Back to browser</button></div>
        {panel === 'reports' ? <BugReports key={profile} profile={profile} startNew={composeReport} initialEvidence={reportEvidence}
          onReleaseEvidence={()=>setReportEvidence(undefined)}/> : panel === 'settings' ? <SettingsPage category={category} choose={setCategory} profile={profile} privateWindow={privateWindow}
          appearance={appearance} changeAppearance={changeAppearance} preferences={preferences} updatePreferences={setPreferences}
          space={space} editSpace={editSpace} engine={engine} customSearch={customSearch} saveEngine={saveEngine} busy={busy}
          perform={task => void perform(task)} feedback={setFeedback} resources={resources} resourceError={resourceError} view={view} url={currentUrl}
          sleepAll={() => manageInactive('sleep-tab')} unloadAll={() => manageInactive('unload-tab')} memorySaver={changeMemorySaver} reset={resetSettings}/> : <>
          <div className="library-actions">
            <input aria-label={'Search '+panel} placeholder={'Search '+panel} value={query} onChange={e => setQuery(e.target.value)}/>
            {panel === 'bookmarks' && <button onClick={() => setDraft({title:'',url:''})}>Add bookmark</button>}
          </div>
          {draft && panel === 'bookmarks' && <form className="editor" onSubmit={e => {
            e.preventDefault();
            void perform(async () => { await browser('save-bookmark',{...draft,profile}); setDraft(undefined); });
          }}>
            <label>Title<input value={draft.title} onChange={e => setDraft({...draft,title:e.target.value})}/></label>
            <label>Address<input required value={draft.url} onChange={e => setDraft({...draft,url:e.target.value})}/></label>
            <div><button disabled={busy} type="submit">Save</button><button type="button" onClick={() => setDraft(undefined)}>Cancel</button></div>
          </form>}
          {!entries.length && !draft && <p className="empty">{query ? 'No matching entries.' : panel === 'bookmarks' ? 'No bookmarks yet.' : 'No history yet.'}</p>}
          <ul className="entries">{entries.map(row => <li key={row.id}>
            <button className="entry-text" title={row.url} onClick={() => void perform(() => go(row.url))}>
              <span>{row.title || domain(row.url)}</span><small>{row.url}</small>
            </button>
            {panel === 'bookmarks' ? <button onClick={() => setDraft({entryId:row.id,title:row.title,url:row.url})}>Edit</button> :
              <time>{row.date.slice(0,16)}</time>}
            <button aria-label={'Remove '+row.title} onClick={() => void perform(async () => {
              await browser(panel === 'history' ? 'delete-visit' : 'delete-bookmark',{entryId:row.id,profile});
              if (panel === 'history') setHistory(old => old.filter(entry => entry.id !== row.id));
              else { setBookmarks(old => old.filter(entry => entry.id !== row.id)); if (draft?.entryId === row.id) setDraft(undefined); }
            })}>Remove</button>
          </li>)}</ul>
        </>}
      </div>}
    </section>
    </div>
    {inspectorOpen && !panel && <Inspector key={active} view={view} requests={inspectorRequests} messages={inspectorMessages}
      selection={inspectorSelections[active] ?? inspectorDefaults} onSelection={change=>setInspectorSelections(old=>({...old,[active]:{...(old[active] ?? inspectorDefaults),...change}}))}
      collapsed={inspectorCollapsed} onCollapse={()=>setInspectorCollapsed(old=>!old)}
      height={preferences.inspectorHeight} onHeight={inspectorHeight=>setPreferences(old=>({...old,inspectorHeight}))}
      dropped={{network:feed.networkDropped,console:feed.consoleDropped}} loading={feed.loading} error={feed.error}
      tools={qa.tools} onResponsive={()=>perform(openResponsive)} onScreenshot={openScreenshot} onBugReport={screenshot=>perform(()=>showReports(true,screenshot))} sendQa={qa.send} profile={profile} url={currentUrl} epoch={tab?.page?.epoch} pageLoading={loading}
      onClose={() => setInspectorOpen(false)} onClear={feed.clear} preserve={feed.preserve} onPreserve={feed.setPreserve}/>}
    <footer className="browser-status"><span>{loading ? 'Loading' : canRetry ? 'Load failed' : 'Ready'}</span>
      <span>{privateWindow ? 'Private' : profile === 'personal' ? 'Personal' : 'Work'}</span>
      {qa.tools.tester.enabled && <button className="qa-active" onClick={()=>{
        setInspectorSelections(old=>({...old,[active]:{...(old[active] ?? inspectorDefaults),section:'Tools',qaSection:'Tester Mode'}}));
        setInspectorCollapsed(false);
        setInspectorOpen(true);
      }}>Tester Mode</button>}
      {dimensions && <span>{dimensions.width} × {dimensions.height}</span>}
      <span className="status-spacer"/>
      {resources && <button className="status-metrics" onClick={() => void perform(() => showSettings('Performance'))} title="Open resource monitor">{mib(resources.workingBytes)} RAM{resources.cpu===null ? '' : ` · ${resources.cpu.toFixed(1)}% CPU`}</button>}
      {errors > 0 && <span className="bad">{errors} error{errors === 1 ? '' : 's'}</span>}
      {failed > 0 && <span className="bad">{failed} failed</span>}
    </footer>
    {(!!feedback || canRetry) && <div className="feedback" role="status">
      {feedback || 'Could not load this page.'} {feedback
        ? <button onClick={() => setFeedback('')}>Dismiss</button>
        : <button onClick={() => void perform(async () => { await browser('reload',{id:view}); })}>Retry</button>}
    </div>}
    </div>
    {capture && <ScreenshotPreview capture={capture} onClose={message=>{
      setCapture(undefined);
      if (message) setFeedback(message);
    }}/>}
  </main>;
}
