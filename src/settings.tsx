import { useEffect, useState, type ReactNode } from 'react';
import { Database, Download as DownloadIcon, Gauge, Info, Keyboard, Palette, PanelTop, Search, Settings2, Shield } from 'lucide-react';
import { browser, engines, type Appearance, type Download, type ResourceUsage, type SearchEngine } from './browser-api';
import { tones, webUrl, type Profile, type ShellPreferences, type Space, type Tone } from './spaces';

const categories = ['General','Appearance','Tabs','Performance','Privacy','Downloads','Data','Shortcuts','About'] as const;
export type Category = typeof categories[number];

const icons = {General:Settings2,Appearance:Palette,Tabs:PanelTop,Performance:Gauge,Privacy:Shield,Downloads:DownloadIcon,Data:Database,Shortcuts:Keyboard,About:Info};

const keywords: Record<Category,string> = {
  General:'startup new restore custom URL search engine DuckDuckGo Google Bing',
  Appearance:'theme light dark system profile accent preset color intensity',
  Tabs:'vertical horizontal sidebar restore sleeping unload protect tab layout',
  Performance:'RAM CPU working set private bytes memory saver timeout never sleep origin',
  Privacy:'history clear cookies cache site data storage indexedDB permissions camera microphone location Windows notifications',
  Downloads:'progress transferred cancel file open folder Explorer',
  Data:'import export bookmarks history HTML CSV open data folder reset settings',
  Shortcuts:'keyboard hotkeys Ctrl Shift Alt F11 Escape find tab address fullscreen',
  About:'app version Windows WebView2 runtime browser engine',
};

export function mib(bytes:number) { return `${Math.round(bytes/1048576).toLocaleString()} MiB`; }

type Props = {
  category:Category; choose:(category:Category)=>void; profile:Profile; privateWindow:boolean;
  appearance:Appearance; changeAppearance:(mode:Appearance)=>Promise<void>;
  preferences:ShellPreferences; updatePreferences:(value:ShellPreferences)=>void;
  space:Space; editSpace:(edit:(value:Space)=>Space)=>void;
  engine:SearchEngine; customSearch:string; saveEngine:(engine:SearchEngine, custom?:string)=>Promise<void>;
  busy:boolean; perform:(task:()=>Promise<void>)=>void; feedback:(message:string)=>void;
  resources:ResourceUsage|null; resourceError:string; view?:string; url?:string;
  sleepAll:()=>Promise<void>; unloadAll:()=>Promise<void>; memorySaver:(enabled:boolean)=>Promise<void>;
  reset:()=>Promise<void>;
};

function Row({title, description, children}:{title:string;description?:string;children:ReactNode}) {
  return <div className="setting-row"><div><h3>{title}</h3>{description && <p>{description}</p>}</div><div className="setting-control">{children}</div></div>;
}

export function SettingsPage(props:Props) {
  const {category, choose, profile, privateWindow, preferences, updatePreferences, space, editSpace, perform, feedback, view, busy} = props;
  const [filter,setFilter] = useState('');
  const [engine,setEngine] = useState(props.engine);
  const [template,setTemplate] = useState(props.customSearch);
  const [startupUrl,setStartupUrl] = useState(preferences.startupUrl);
  const [startup,setStartup] = useState(preferences.startup);
  const [exception,setException] = useState('');
  const [downloads,setDownloads] = useState<Download[]>([]);
  const [metadata,setMetadata] = useState<{version:string;runtime:string}>();
  const [error,setError] = useState('');
  const [kind,setKind] = useState('combined');
  const [permission,setPermission] = useState('notifications');
  const [permissionState,setPermissionState] = useState('reset');
  const [permissionError,setPermissionError] = useState('');
  const matching = filter.trim().toLowerCase().split(/\s+/);
  const matches = categories.filter(item => matching.every(word => `${item} ${keywords[item]}`.toLowerCase().includes(word)));
  const origin = props.url ? new URL(props.url).origin : undefined;
  const profileName = privateWindow ? 'Private window' : profile === 'personal' ? 'Personal' : 'Work';

  useEffect(() => { setEngine(props.engine); setTemplate(props.customSearch); },[props.engine,props.customSearch]);
  useEffect(() => { setStartupUrl(preferences.startupUrl);setStartup(preferences.startup); },[preferences.startup,preferences.startupUrl]);
  useEffect(() => {
    setPermissionError('');
    if (category!=='Privacy' || !view || !origin) return;
    let live=true;
    browser('site-permission',{id:view,profile,kind:permission,origin})
      .then(value=>{if (live && value) setPermissionState(value.state);})
      .catch(reason=>{if (live) setPermissionError(String(reason));});
    return ()=>{live=false;};
  },[category,view,origin,profile,permission]);
  useEffect(() => {
    setError('');
    if (category !== 'Downloads' && category !== 'About') return;
    let live = true;
    let timer: ReturnType<typeof setTimeout>;
    async function refresh() {
      try {
        if (category === 'Downloads') {
          const rows = await browser('downloads',{profile});
          if (live) setDownloads(rows);
        } else {
          const information = await browser('about');
          if (live) setMetadata(information);
        }
        if (live) setError('');
      } catch (reason) { if (live) setError(String(reason)); }
      if (live && category === 'Downloads') timer = setTimeout(refresh,750);
    }
    void refresh();
    return () => { live = false; clearTimeout(timer); };
  },[category,profile]);

  function confirmAction(message:string, task:()=>Promise<void>) {
    if (window.confirm(message)) perform(task);
  }

  function importFile(kind:'bookmarks'|'history') {
    perform(async () => {
      const preview = await browser('preview-import',{profile,kind});
      if (!preview) return;
      if (!preview.ready || !window.confirm(`${preview.ready} valid rows and ${preview.skipped} skipped. Import into ${profileName}?`)) {
        await browser('cancel-import',{profile});
        return;
      }
      const result = await browser('commit-import',{profile});
      feedback(`${result.imported} entries imported. Existing entries were kept.`);
    });
  }

  return <div className="settings-page">
    <nav className="settings-nav" aria-label="Settings categories">
      <label className="settings-search"><Search aria-hidden="true"/><input aria-label="Search settings" placeholder="Search settings" value={filter} onChange={e => setFilter(e.target.value)}/></label>
      <div>{matches.map(item => {
        const Icon=icons[item];
        return <button type="button" key={item} aria-current={category === item ? 'page' : undefined} onClick={() => {choose(item);setFilter('');}}><Icon aria-hidden="true"/>{item}</button>;
      })}</div>
    </nav>
    <section aria-label={category} className="settings-options">
      {filter && !matches.length ? <p className="empty">No settings match “{filter}”.</p> : filter && !matches.includes(category) ?
        <p className="empty">Choose a matching category.</p> : <>
      <h2>{category}</h2>
      {category === 'General' && <>
        <Row title="On startup" description="Choose what opens in a new Teskify session.">
          <form onSubmit={e => {e.preventDefault();perform(async () => updatePreferences({...preferences,startup:'url',startupUrl:webUrl(startupUrl).href}));}}>
            <select aria-label="On startup" value={startup} onChange={e => {
              const startup = e.target.value as ShellPreferences['startup'];
              setStartup(startup);
              if (startup !== 'url') updatePreferences({...preferences,startup});
            }}><option value="restore">Restore tabs</option><option value="new">New tab</option><option value="url">Specific page</option></select>
            {startup === 'url' && <><input aria-label="Startup URL" type="url" placeholder="https://example.com/" required value={startupUrl} onChange={e => setStartupUrl(e.target.value)}/><button disabled={busy}>Save</button></>}
          </form>
        </Row>
        <Row title="Search engine" description={`Searches from the address bar in ${profileName}.`}>
          <form onSubmit={e => {e.preventDefault();perform(() => props.saveEngine(engine,template));}}>
            <select aria-label="Search engine" value={engine} onChange={e => setEngine(e.target.value as SearchEngine)}>
              {Object.entries(engines).map(([key,item]) => <option value={key} key={key}>{item.label}</option>)}<option value="custom">Custom</option>
            </select>
            {engine === 'custom' && <input aria-label="Custom search template" placeholder="https://example.com/?q={searchTerms}" value={template} onChange={e => setTemplate(e.target.value)} required/>}
            <button disabled={busy}>Save</button>
          </form>
        </Row>
      </>}
      {category === 'Appearance' && <>
        <Row title="App appearance" description="Applies to all profiles. System follows Windows.">
          <div className="appearance-options" role="group" aria-label="App appearance">{(['light','dark','system'] as const).map(mode => <button key={mode} aria-pressed={props.appearance===mode} disabled={busy || props.appearance===mode} onClick={() => perform(() => props.changeAppearance(mode))}>{mode[0].toUpperCase()+mode.slice(1)}</button>)}</div>
        </Row>
        <Row title={`${profileName} accent`} description="Choose a preset or pick a custom color.">
          <div className="swatches" aria-label="Profile color">{Object.entries(tones).map(([name,palette]) => <button key={name} aria-label={palette.label} aria-pressed={space.tone===name && !space.accent} style={{'--swatch':palette.color} as React.CSSProperties} onClick={() => editSpace(old => ({...old,tone:name as Tone,accent:undefined}))}/>)}</div>
          <input type="color" aria-label="Custom accent color" value={space.accent ?? tones[space.tone].color} onChange={e => {const accent=e.target.value;editSpace(old => ({...old,accent}));}}/>
        </Row>
        <Row title="Color intensity" description="Controls how strongly the accent tints the browser."><label>Color intensity <input type="range" min={0} max={80} value={space.tint} onChange={e => { const tint=Number(e.target.value); editSpace(old => ({...old,tint})); }}/></label></Row>
      </>}
      {category === 'Tabs' && <>
        <Row title="Tab layout" description="Choose a sidebar or a horizontal tab strip."><select aria-label="Tab layout" value={preferences.layout} onChange={e => updatePreferences({...preferences,layout:e.target.value as ShellPreferences['layout']})}><option value="auto">Automatic</option><option value="vertical">Vertical</option><option value="horizontal">Horizontal</option></select></Row>
        <Row title="Sleep inactive tabs" description="Keeps their page state. Active, protected, or busy tabs stay awake."><button disabled={busy} onClick={() => perform(props.sleepAll)}>Sleep inactive</button></Row>
        <Row title="Unload inactive tabs" description="Reopens eligible tabs from their URL. Unsaved forms and navigation state can be lost."><button disabled={busy} onClick={() => confirmAction('Unload eligible inactive tabs? Unsaved page state can be lost.',props.unloadAll)}>Unload inactive</button></Row>
      </>}
      {category === 'Performance' && <>
        <Row title="Resource usage" description="Teskify and the WebView2 processes in this window’s browser environment. Shared working-set pages may be counted in more than one process.">
          <div className="resource-detail">{props.resources ? <><span>{mib(props.resources.workingBytes)} working set</span><span>{mib(props.resources.privateBytes)} private</span><span>{props.resources.cpu===null ? 'Measuring CPU…' : `${props.resources.cpu.toFixed(2)}% CPU`}</span><span>{props.resources.processes} processes{props.resources.missing ? ` · ${props.resources.missing} unavailable` : ''}</span></> : props.resourceError || 'Measuring…'}</div>
        </Row>
        <Row title="Memory saver" description="Sleep eligible inactive tabs after the configured delay."><input aria-label="Memory saver" type="checkbox" checked={!!space.memorySaver} disabled={busy} onChange={e => {const enabled=e.target.checked;perform(() => props.memorySaver(enabled));}}/></Row>
        <Row title="Sleep timeout" description="Minutes of inactivity before a tab can sleep."><select aria-label="Sleep timeout" value={space.sleepMinutes ?? 15} onChange={e => {const sleepMinutes=Number(e.target.value);editSpace(old => ({...old,sleepMinutes}));}}>{[1,5,15,30,60,120].map(n => <option key={n} value={n}>{n} min</option>)}</select></Row>
        <Row title="Sites that never sleep" description="Exceptions apply to this profile and exact website origin.">
          <form onSubmit={e => {e.preventDefault();perform(async () => {const entry=webUrl(exception).origin;editSpace(old => ({...old,exceptions:Array.from(new Set([...(old.exceptions ?? []),entry])).slice(0,100)}));setException('');});}}><input aria-label="Never sleep origin" type="url" placeholder="https://example.com" value={exception} onChange={e => setException(e.target.value)} required/><button>Add</button></form>
          {(space.exceptions ?? []).map(entry => <button key={entry} onClick={() => editSpace(old => ({...old,exceptions:old.exceptions?.filter(item => item!==entry)}))}>Remove {entry}</button>)}
        </Row>
      </>}
      {category === 'Privacy' && <>
        <Row title="Browsing history" description={`Clear the visit list in ${profileName}.`}><button disabled={busy || privateWindow} onClick={() => confirmAction(`Clear browsing history in ${profileName}?`,async () => {const {removed}=await browser('clear-history',{profile});feedback(`${removed} history entries cleared.`);})}>Clear history</button></Row>
        <Row title="Profile site data" description="Applies to all websites in the current profile. Clearing cookies may sign you out. Open a website in this profile first.">
          <select aria-label="Site data type" value={kind} onChange={e => setKind(e.target.value)}><option value="combined">Cookies, cache and site data</option><option value="cookies">Cookies</option><option value="cache">HTTP cache</option><option value="storage">Site storage</option></select>
          <button disabled={busy || !view} onClick={() => confirmAction(`Clear the selected data for ${profileName}?`,async () => {await browser('clear-profile-data',{id:view,profile,kind});feedback('Selected profile data cleared.');})}>Clear data</button>
        </Row>
        <Row title="Current website storage" description={origin ? `${origin} · Local storage, IndexedDB, Cache Storage and service workers.` : 'Open a website to choose its storage.'}>
          <button disabled={busy || !origin || !view} onClick={() => confirmAction(`Clear selected storage for ${origin}?`,async () => {await browser('clear-site',{id:view,profile,origin});feedback(`Storage cleared for ${origin}. Reload the page to see changes.`);})}>Clear site storage</button>
        </Row>
        <Row title="Site permissions" description={origin ? `Set permissions for ${origin}. Notifications also depend on Windows settings.` : 'Open a website to manage its permissions.'}>
          <select aria-label="Permission type" value={permission} onChange={e => setPermission(e.target.value)}><option value="notifications">Windows notifications</option><option value="camera">Camera</option><option value="microphone">Microphone</option><option value="location">Location</option></select>
          <select aria-label="Permission decision" value={permissionState} onChange={e => setPermissionState(e.target.value)}><option value="reset">Browser default</option><option value="block">Block</option><option value="allow">Allow</option></select>
          <button disabled={busy || !view || !origin || !!permissionError} onClick={() => perform(async () => {await browser('site-permission',{id:view,profile,kind:permission,state:permissionState,origin});feedback(`Permission updated for ${origin}.`);})}>Apply permission</button>{permissionError && <small role="alert">{permissionError}</small>}
        </Row>
      </>}
      {category === 'Downloads' && <>
        <p>Downloads in {profileName} during this session.</p>
        {error && <p role="alert">{error}</p>}
        {!downloads.length && !error && <p className="empty">No downloads yet.</p>}
        {downloads.map(item => <Row title={item.name} description={`${item.state} · ${mib(item.received)}${item.total===null ? '' : ` of ${mib(item.total)}`}${item.reason ? ` · WebView2 code ${item.reason}` : ''}`} key={item.id}>
          {item.state==='downloading' && <><progress aria-label={`Progress for ${item.name}`} value={item.total===null || item.total<=0 ? undefined : item.received} max={item.total ?? 1}/><button disabled={busy} onClick={() => perform(async () => {await browser('cancel-download',{profile,downloadId:item.id});})}>Cancel</button></>}
          {item.state==='completed' && <button disabled={busy} onClick={() => perform(async () => {await browser('open-download-location',{profile,downloadId:item.id});})}>Open file location</button>}
        </Row>)}
      </>}
      {category==='Data' && <>
        <Row title="Bookmarks" description="Import or export an HTML bookmarks file. Imported folders are flattened."><button disabled={busy || privateWindow} onClick={() => importFile('bookmarks')}>Import bookmarks</button><button disabled={busy || privateWindow} onClick={() => perform(async () => {const value=await browser('export-bookmarks',{profile});if (value) feedback('Bookmarks exported.');})}>Export bookmarks</button></Row>
        <Row title="Import browsing history" description="UTF-8 CSV with columns url, title, visited_at in that order."><button disabled={busy || privateWindow} onClick={() => importFile('history')}>Import history</button></Row>
        <Row title="App data folder" description="Open Teskify’s local data folder in Explorer."><button disabled={busy || privateWindow} onClick={() => perform(async () => {await browser('open-data-folder');})}>Open folder</button></Row>
        <Row title="Reset settings" description={`Reset app appearance, tab layout and startup, plus ${profileName} preferences. Browsing data is kept.`}><button disabled={busy} onClick={() => confirmAction('Reset the listed settings to defaults?',props.reset)}>Reset settings</button></Row>
      </>}
      {category==='Shortcuts' && <dl className="shortcut-list">{[
        ['Address bar','Ctrl+L'],['New tab','Ctrl+T'],['Reopen closed tab','Ctrl+Shift+T'],['Close tab','Ctrl+W'],['Next / previous tab','Ctrl+Tab / Ctrl+Shift+Tab'],['Toggle sidebar','Ctrl+B'],['Find in page','Ctrl+F'],['Fullscreen','F11'],['Inspector','Ctrl+Shift+I'],
      ].map(([name,key]) => <div key={name}><dt>{name}</dt><dd><kbd>{key}</kbd></dd></div>)}<p>Toggle sidebar uses browser control focus.</p></dl>}
      {category==='About' && <><p>Teskify · Windows QA browser</p>{error ? <p role="alert">{error}</p> : metadata ? <p>Version {metadata.version}<br/>WebView2 {metadata.runtime}</p> : <p>Reading installed runtime…</p>}</>}
      </>}
    </section>
  </div>;
}
