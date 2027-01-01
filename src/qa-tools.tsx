import React, { useEffect, useState } from 'react';
import { browser, type CookieRow, type Environments, type TabTools, type TesterSettings } from './browser-api';
import type { Profile } from './spaces';

type InspectorAction = 'qa-tester'|'qa-user-agent'|'qa-hard-reload';

function useAction() {
  const [busy,setBusy]=useState(false);
  const [error,setError]=useState('');
  async function run(task:()=>Promise<void>) {
    setBusy(true);
    setError('');
    try { await task(); }
    catch (reason) { setError(String(reason)); }
    finally { setBusy(false); }
  }
  return {busy,error,run};
}

function Problem({error}:{error:string}) {
  return error ? <p className="qa-problem" role="status">{error}</p> : null;
}

function TesterForm({settings,send}:{settings:TesterSettings;send:(action:InspectorAction,data:object)=>Promise<void>}) {
  const [cache,setCache]=useState(settings.disableCache);
  const [worker,setWorker]=useState(settings.bypassWorker);
  const [origins,setOrigins]=useState(settings.blockedOrigins.join('\n'));
  const {busy,error,run}=useAction();
  return <form className="qa-form" onSubmit={event=>{
    event.preventDefault();
    void run(()=>send('qa-tester',{tester:{enabled:true,disableCache:cache,bypassWorker:worker,blockedOrigins:origins.split(/\s+/).filter(Boolean)}}));
  }}>
    <p className="qa-note">Tester Mode keeps this tab awake. Profile tracking prevention stays in effect.</p>
    <div className="qa-row">
      <label className="qa-check"><input type="checkbox" checked={cache} onChange={event=>setCache(event.target.checked)}/>Disable HTTP cache</label>
      <label className="qa-check"><input type="checkbox" checked={worker} onChange={event=>setWorker(event.target.checked)}/>Bypass service workers</label>
    </div>
    <label>Blocked origins<textarea rows={2} maxLength={2048} placeholder="https://metrics.example.com" value={origins} onChange={event=>setOrigins(event.target.value)}/></label>
    <p className="qa-note">Enter one origin per line to block requests from this page.</p>
    <div className="qa-row">
      <button disabled={busy}>{settings.enabled ? 'Apply settings' : 'Enable Tester Mode'}</button>
      {settings.enabled && <button type="button" disabled={busy} onClick={()=>void run(async()=>{
        await send('qa-tester',{tester:{enabled:false,disableCache:false,bypassWorker:false,blockedOrigins:[]}});
        setCache(false);setWorker(false);setOrigins('');
      })}>Turn off Tester Mode</button>}
      <button type="button" disabled={busy} onClick={()=>void run(()=>send('qa-hard-reload',{}))}>Hard reload</button>
    </div>
    <Problem error={error}/>
  </form>;
}

const agents = {
  'Mobile Safari':'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1',
  'Android Chrome':'Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36',
};

function AgentForm({userAgent,send}:{userAgent:string;send:(action:InspectorAction,data:object)=>Promise<void>}) {
  const [draft,setDraft]=useState(userAgent);
  const {busy,error,run}=useAction();
  return <form className="qa-form" onSubmit={event=>{event.preventDefault();void run(()=>send('qa-user-agent',{userAgent:draft.trim()}));}}>
    <div className="qa-row">
      {Object.entries(agents).map(([label,value])=><button key={label} type="button" onClick={()=>setDraft(value)}>{label}</button>)}
      <button disabled={busy} type="button" onClick={()=>void run(async()=>{await send('qa-user-agent',{userAgent:''});setDraft('');})}>Restore browser default</button>
    </div>
    <label>User-Agent<input required maxLength={512} value={draft} placeholder="Browser default" onChange={event=>setDraft(event.target.value)}/></label>
    <div className="qa-row"><button disabled={busy || draft.trim()===userAgent}>Apply User-Agent</button>
      <span className="qa-note">{userAgent ? 'Override active' : 'Browser default'}</span></div>
    <p className="qa-note">Reload to test the main request. Overrides can suppress User-Agent Client Hints.</p>
    <Problem error={error}/>
  </form>;
}

function CookieForm({view,profile,url}:{view:string;profile:Profile;url:string}) {
  const [list,setList]=useState<{epoch:number; rows:CookieRow[]}>();
  const [index,setIndex]=useState(0);
  const [reveal,setReveal]=useState<string>();
  const [edit,setEdit]=useState(false);
  const [value,setValue]=useState('');
  const [confirm,setConfirm]=useState(false);
  const {busy,error,run}=useAction();
  const selected=list?.rows[index];

  function reset() {setReveal(undefined);setEdit(false);setValue('');setConfirm(false);}
  async function load() {
    reset();
    const next=await browser('qa-cookies',{id:view,profile,url,operation:'list'});
    if (next.epoch==null || !next.rows) throw new Error('Cookie list is unavailable');
    setList({epoch:next.epoch,rows:next.rows});
    setIndex(0);
  }
  async function cookie(operation:'reveal'|'edit'|'delete') {
    if (!selected || !list) return;
    const {name,domain,path}=selected;
    const result=await browser('qa-cookies',{id:view,profile,url,epoch:list.epoch,key:{name,domain,path},operation,value:operation==='edit' ? value : undefined,confirmed:confirm});
    if (operation==='reveal') setReveal(result.value ?? '');
    else await load();
  }

  return <div className="qa-form">
    <div className="qa-row"><button disabled={busy} onClick={()=>void run(load)}>{list ? 'Refresh cookies' : 'Load cookies'}</button>
      {list && <span className="qa-note">{list.rows.length} cookies for this page</span>}</div>
    <p className="qa-note">Edits and deletions affect tabs sharing the {profile==='work' ? 'Work' : 'Personal'} profile and cookie scope.</p>
    {list && !list.rows.length && <p className="qa-note">No matching cookies.</p>}
    {!!list?.rows.length && selected && <>
      <label>Cookie<select value={index} disabled={busy} onChange={event=>{setIndex(Number(event.target.value));reset();}}>
        {list.rows.map((row,i)=><option key={i} value={i}>{row.name || '(unnamed)'} · {row.domain}{row.path}{row.partitioned ? ' · partitioned' : ''}</option>)}
      </select></label>
      <p className="qa-note">{[selected.secure && 'Secure',selected.httpOnly && 'HttpOnly',selected.session && 'Session',selected.sameSite,selected.partitioned && 'Partitioned'].filter(Boolean).join(' · ')}</p>
      {selected.editable ? <>
        <div className="qa-row">
          <button disabled={busy} onClick={()=>reveal===undefined ? void run(()=>cookie('reveal')) : setReveal(undefined)}>{reveal===undefined ? 'Reveal value' : 'Hide value'}</button>
          <button disabled={busy} onClick={()=>{reset();setEdit(true);}}>Edit value</button>
          <button disabled={busy} onClick={()=>{reset();setConfirm(true);}}>Delete cookie</button>
        </div>
        {reveal!==undefined && <output className="qa-cookie-value">{reveal || '(empty)'}</output>}
        {edit && <form className="qa-fields" onSubmit={event=>{event.preventDefault();void run(()=>cookie('edit'));}}>
          <label>New value<input autoComplete="off" type="password" maxLength={4096} value={value} onChange={event=>setValue(event.target.value)}/></label>
          <button disabled={busy}>Save value</button><button type="button" disabled={busy} onClick={reset}>Cancel</button>
        </form>}
        {confirm && <div className="qa-row"><span>Delete {selected.name} from {selected.domain}{selected.path}?</span>
          <button className="bad" disabled={busy} onClick={()=>void run(()=>cookie('delete'))}>Confirm delete</button>
          <button disabled={busy} onClick={reset}>Cancel</button></div>}
      </> : <p className="qa-note">Read-only cookie metadata. Partitioned or ambiguous cookies are protected.</p>}
    </>}
    <Problem error={error}/>
  </div>;
}

const environmentNames = {local:'Local',development:'Development',staging:'Staging',production:'Production'} as const;
type Environment = keyof Environments;

function EnvironmentForm({view,profile}:{view:string;profile:Profile}) {
  const [saved,setSaved]=useState<Environments>({});
  const [name,setName]=useState<Environment>('local');
  const [text,setText]=useState<string>();
  const [confirm,setConfirm]=useState(false);
  const [loaded,setLoaded]=useState(false);
  const {busy,error,run}=useAction();

  useEffect(()=>{
    void run(async()=>{setSaved(await browser('qa-environments',{profile}));setLoaded(true);});
  },[profile]);

  async function open() {
    await browser('qa-open-environment',{id:view,profile,name,confirmUrl:confirm ? saved[name] : undefined});
    setConfirm(false);
  }

  return <form className="qa-form" onSubmit={event=>{
    event.preventDefault();
    void run(async()=>{
      await browser('qa-save-environment',{profile,name,url:text ?? saved[name] ?? ''});
      setSaved(await browser('qa-environments',{profile}));setText(undefined);setConfirm(false);
    });
  }}>
    <div className="qa-fields">
      <label>Environment<select value={name} onChange={event=>{setName(event.target.value as Environment);setText(undefined);setConfirm(false);}}>
        {Object.entries(environmentNames).map(([key,label])=><option key={key} value={key}>{label}</option>)}
      </select></label>
      <label className="qa-stretch">Base URL<input type="url" maxLength={2048} value={text ?? saved[name] ?? ''} placeholder="https://staging.example.com/" onChange={event=>{setText(event.target.value);setConfirm(false);}}/></label>
      <button disabled={busy || !loaded || text===undefined}>Save URL</button>
    </div>
    {saved[name] && <div className="qa-row">
      <span className="qa-note qa-target">{saved[name]}</span>
      <button type="button" disabled={busy || text!==undefined} onClick={()=>{
        if (name==='production' && !confirm) setConfirm(true);
        else void run(open);
      }}>{confirm ? 'Confirm Production' : 'Open '+environmentNames[name]}</button>
      {confirm && <button type="button" onClick={()=>setConfirm(false)}>Cancel</button>}
    </div>}
    <Problem error={error}/>
  </form>;
}

const sections=['Tester Mode','Cookies','User-Agent','Environment'] as const;
export type QaSection=typeof sections[number];

export function QaTools({view,url,profile,epoch,pageLoading,section,onSection,tools,send}:{
  view?:string;url?:string;profile:Profile;epoch?:number;pageLoading:boolean;section:QaSection;onSection:(section:QaSection)=>void;
  tools:TabTools;send:(action:InspectorAction,data:object)=>Promise<void>;
}) {
  if (!view) return <p className="inspector-empty">Open a website tab to use testing tools.</p>;
  return <>
    <div className="inspector-tools qa-tools-nav">{sections.map(item=><button key={item} aria-pressed={section===item} onClick={()=>onSection(item)}>{item}</button>)}</div>
    <div className="inspector-form">
      {section==='Tester Mode' ? <TesterForm settings={tools.tester} send={send}/>
        : section==='Cookies' ? (url && !pageLoading ? <CookieForm key={view+':'+epoch+':'+url} view={view} profile={profile} url={url}/> : <p className="qa-note">Wait for the website to load.</p>)
        : section==='User-Agent' ? <AgentForm userAgent={tools.userAgent} send={send}/>
        : <EnvironmentForm key={profile} view={view} profile={profile}/>}
    </div>
  </>;
}
