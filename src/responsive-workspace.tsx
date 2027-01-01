import React, {useEffect,useLayoutEffect,useRef,useState} from 'react';
import {ArrowLeft,Camera,Minus,Plus,RotateCw,Settings2,Square,X} from 'lucide-react';
import {browser,type ResourceUsage,type ResponsiveDeviceStatus,type ResponsiveSession} from './browser-api';
import './responsive-workspace.css';

type Settings = {width:number;height:number;dpr:number;touch:boolean;userAgent:string};
type Card = {id:number;name:Preset;settings:Settings;phase:'waiting'|'starting'|'live'|'error';error?:string};
type Sync = {source:number|null;follow:boolean;reload:boolean;scroll:boolean;click:boolean;text:boolean};
const syncDefaults:Sync={source:null,follow:true,reload:true,scroll:true,click:false,text:false};
const ios='Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1';
const android='Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36';
const presets = {
  iPhone:{width:390,height:844,dpr:3,touch:true,userAgent:ios},
  'iPhone SE':{width:375,height:667,dpr:2,touch:true,userAgent:ios},
  Android:{width:412,height:915,dpr:2,touch:true,userAgent:android},
  'Compact Android':{width:360,height:800,dpr:2,touch:true,userAgent:android},
  Tablet:{width:768,height:1024,dpr:2,touch:true,userAgent:''},
  Desktop:{width:1440,height:900,dpr:1,touch:false,userAgent:''},
  Laptop:{width:1280,height:800,dpr:1,touch:false,userAgent:''},
  Custom:{width:800,height:600,dpr:0,touch:false,userAgent:''},
} satisfies Record<string,Settings>;
type Preset = keyof typeof presets;
const presetGroups:Record<string,Preset[]> = {
  Mobile:['iPhone','iPhone SE','Android','Compact Android'],Tablet:['Tablet'],
  Desktop:['Desktop','Laptop'],Custom:['Custom'],
};
const defaults:Preset[]=['iPhone','Android','Desktop'];
const modes=[
  ['follow','Follow URL'],['reload','Sync reload'],['scroll','Sync scroll'],['click','Sync click'],['text','Sync text'],
] as const;
const mib=(bytes:number)=>Math.round(bytes/1048576).toLocaleString()+' MiB';
const fixtureHelp='Click and text mirroring is available only in the verified local QA fixture with isolated sessions.';
const modeHelp={follow:'Follow same-site page links from the source device.',reload:'Reload the shared page when the source device reloads.',scroll:'Match scroll progress across devices on the same page.',click:fixtureHelp,text:fixtureHelp};

function card(id:number,name:Preset):Card {
  return {id,name,settings:{...presets[name],userAgent:''},phase:'waiting'};
}
function zoomScale(value:number,settings:Settings,height:number) {
  if (value) return value;
  return Math.max(.15,Math.min(1,Math.floor(Math.max(160,height-86)/settings.height*100)/100));
}

function DeviceSettings({initial,presetAgent,onApply,busy}:{initial:Settings;presetAgent:string;onApply:(settings:Settings)=>void;busy:boolean}) {
  const [draft,setDraft]=useState(initial);
  return <form className="responsive-emulation" onSubmit={event=>{event.preventDefault();onApply(draft);}}>
    <label>Width<input type="number" min={120} max={2560} value={draft.width || ''} required onChange={event=>setDraft({...draft,width:Number(event.target.value)})}/></label>
    <label>Height<input type="number" min={120} max={2560} value={draft.height || ''} required onChange={event=>setDraft({...draft,height:Number(event.target.value)})}/></label>
    <label>DPR<select value={draft.dpr} onChange={event=>setDraft({...draft,dpr:Number(event.target.value)})}>
      <option value={0}>System</option><option value={1}>1×</option><option value={2}>2×</option><option value={3}>3×</option>
    </select></label>
    <label className="responsive-check"><input type="checkbox" checked={draft.touch} onChange={event=>setDraft({...draft,touch:event.target.checked})}/>Touch</label>
    <label className="wide">User-Agent<input maxLength={512} value={draft.userAgent} placeholder="Browser default" onChange={event=>setDraft({...draft,userAgent:event.target.value})}/></label>
    {presetAgent && <button type="button" className="wide" disabled={busy} onClick={()=>setDraft({...draft,userAgent:draft.userAgent===presetAgent?'':presetAgent})}>
      {draft.userAgent===presetAgent?'Use browser User-Agent':'Use device User-Agent'}
    </button>}
    <button type="button" disabled={busy} onClick={()=>setDraft({...draft,width:draft.height,height:draft.width})}>Rotate</button>
    <button disabled={busy}>Apply</button>
  </form>;
}

export function ResponsiveWorkspace({initial,onBack,theme,resources}:{initial:ResponsiveSession;onBack:()=>void;theme:React.CSSProperties;resources:ResourceUsage|null}) {
  const session=initial.session;
  const [cards,setCards]=useState(()=>defaults.slice(0,initial.limit).map((name,i)=>card(i+1,name)));
  const [loadedAddress,setLoadedAddress]=useState(initial.url);
  const [addressDraft,setAddressDraft]=useState<string>();
  const address=addressDraft ?? loadedAddress;
  const [review,setReview]=useState(initial.requiresReview);
  const [preset,setPreset]=useState<Preset>('Tablet');
  const [zoom,setZoom]=useState(0);
  const [canvasHeight,setCanvasHeight]=useState(620);
  const [limit,setLimit]=useState(initial.limit);
  const [shared,setShared]=useState(false);
  const [policy,setPolicy]=useState<boolean>();
  const [sync,setSync]=useState<Sync>(syncDefaults);
  const [editing,setEditing]=useState<number>();
  const [statuses,setStatuses]=useState<ResponsiveDeviceStatus[]>([]);
  const [message,setMessage]=useState('');
  const [busy,setBusy]=useState(false);
  const canvas=useRef<HTMLDivElement>(null);
  const surfaces=useRef(new Map<number,HTMLElement>());
  const pending=useRef(new Set<number>());
  const next=useRef(4);
  const stopped=useRef(false);
  const lastGeometry=useRef('');
  const frame=useRef<(()=>void)|null>(null);
  const operationActive=useRef(false);
  const layoutInputs=useRef({cards,review,limit,zoom,canvasHeight});
  layoutInputs.current={cards,review,limit,zoom,canvasHeight};
  function update(id:number,change:Partial<Card>) {
    setCards(items=>items.map(item=>item.id===id ? {...item,...change} : item));
  }

  useLayoutEffect(()=>{
    const element=canvas.current;
    if (!element) return;
    let raf=0,active=true,inFlight=false,dirty=false;
    const schedule=()=>{
      dirty=true;
      if (!active || raf || inFlight || stopped.current) return;
      raf=requestAnimationFrame(()=>{raf=0;void place();});
    };
    async function place() {
      if (!active || stopped.current || !dirty || !element) return;
      dirty=false;
      inFlight=true;
      const model=layoutInputs.current;
      const box=element.getBoundingClientRect();
      const left=Math.ceil(box.left+element.clientLeft),top=Math.ceil(box.top+element.clientTop);
      const clip={x:left,y:top,width:element.clientWidth,height:element.clientHeight};
      const positioned=model.cards.flatMap(item=>{
        const surface=surfaces.current.get(item.id);
        if (!surface || clip.width<=0 || clip.height<=0) return [];
        const bounds=surface.getBoundingClientRect();
        return [{item,position:{id:item.id,clip,bounds:{x:Math.round(bounds.x),y:Math.round(bounds.y),width:Math.round(bounds.width),height:Math.round(bounds.height)},scale:zoomScale(model.zoom,item.settings,model.canvasHeight)}}];
      });
      try {
        const live=positioned.filter(({item})=>item.phase==='live').map(({position})=>position);
        const signature=JSON.stringify([window.devicePixelRatio,live]);
        if (signature!==lastGeometry.current) {
          const failures=await browser('responsive-layout',{session,positions:live});
          if (!active || stopped.current) return;
          lastGeometry.current=signature;
          if (Object.keys(failures).length) setMessage(Object.values(failures)[0]);
        }
        if (!model.review && !operationActive.current && !stopped.current && !pending.current.size &&
          model.cards.filter(item=>item.phase==='live').length<model.limit) {
          const ready=positioned.find(({item,position:{bounds}})=>item.phase==='waiting' &&
            bounds.width>0 && bounds.height>0 && bounds.x<clip.x+clip.width &&
            bounds.x+bounds.width>clip.x && bounds.y<clip.y+clip.height && bounds.y+bounds.height>clip.y);
          if (ready) {
            const {item,position}=ready;
            pending.current.add(item.id);
            update(item.id,{phase:'starting'});
            try {
              await browser('responsive-open',{session,position,settings:item.settings});
              if (active && !stopped.current) update(item.id,{phase:'live',error:undefined});
            } catch (error) {
              if (active && !stopped.current) update(item.id,{phase:'error',error:String(error)});
            } finally {
              pending.current.delete(item.id);
            }
          }
        }
      } catch (error) {
        if (active && !stopped.current) setMessage(String(error));
      } finally {
        inFlight=false;
        if (dirty) schedule();
      }
    }
    const resize=()=>{
      setCanvasHeight(element.clientHeight);
      schedule();
    };
    const observer=new ResizeObserver(resize);
    observer.observe(element);
    element.addEventListener('scroll',schedule,{passive:true});
    window.addEventListener('resize',resize);
    frame.current=schedule;
    resize();
    return ()=>{
      active=false;
      frame.current=null;
      cancelAnimationFrame(raf);
      observer.disconnect();
      element.removeEventListener('scroll',schedule);
      window.removeEventListener('resize',resize);
    };
  },[session]);
  useLayoutEffect(()=>{frame.current?.();},[cards,review,limit,zoom,canvasHeight,editing,busy]);

  useEffect(()=>{
    let active=true;
    let timer:ReturnType<typeof setTimeout>;
    async function poll() {
      if (!active || stopped.current) return;
      try {
        const status=await browser('responsive-status',{session});
        if (active && !stopped.current) setStatuses(status);
      } catch {}
      if (active) timer=setTimeout(poll,850);
    }
    void poll();
    return ()=>{active=false;clearTimeout(timer);};
  },[session]);

  useEffect(()=>{
    if (!sync.follow && !sync.scroll && !sync.click && !sync.text) return;
    let active=true;
    let timer:ReturnType<typeof setTimeout>;
    async function tick() {
      if (!active || stopped.current) return;
      if (!operationActive.current && !document.hidden) {
        try {
          const event=await browser('responsive-tick',{session});
          if (active && event?.followed) setLoadedAddress(event.followed);
          if (active && event?.failed?.length) setMessage(event.failed.length+' device(s) could not follow the link.');
        } catch (error) {if(active && !stopped.current) setMessage(String(error));}
      }
      if (active) timer=setTimeout(tick,130);
    }
    void tick();
    return ()=>{active=false;clearTimeout(timer);};
  },[session,sync]);

  async function run(action:()=>Promise<void>) {
    if (operationActive.current || stopped.current) return;
    operationActive.current=true;
    setBusy(true);setMessage('');
    try {await action();}
    catch (error) {setMessage(String(error));}
    finally {operationActive.current=false;setBusy(false);frame.current?.();}
  }

  async function exit() {
    if (stopped.current || operationActive.current) return;
    stopped.current=true;
    setBusy(true);
    try {
      await browser('responsive-exit',{session});
      onBack();
    } catch (error) {
      stopped.current=false;
      setBusy(false);
      setMessage(String(error));
    }
  }

  async function updateSync(changes:Partial<Sync>) {
    const config={...sync,...changes};
    await browser('responsive-sync',{session,config});
    setSync(config);
  }
  async function setPolicyNow(value:boolean) {
    const live=cards.filter(item=>item.phase==='live' || item.phase==='starting');
    for (const item of live) {
      await browser('responsive-remove',{session,id:item.id});
      update(item.id,{phase:'waiting',error:undefined});
    }
    await browser('responsive-preferences',{session,limit,shared:value});
    setShared(value);setPolicy(undefined);setSync({...sync,source:null,click:false,text:false});
    await browser('responsive-sync',{session,config:{...sync,source:null,click:false,text:false}});
  }

  const liveCount=cards.filter(item=>item.phase==='live').length;
  const waitingCount=cards.filter(item=>item.phase==='waiting' || item.phase==='starting').length;
  const fixtureOpen=!shared && /^http:\/\/127\.0\.0\.1:4319\/responsive(?:-next)?$/.test(loadedAddress);
  const syncLabels=modes.filter(([key])=>sync[key] && (fixtureOpen || (key!=='click' && key!=='text'))).map(([,label])=>label);
  return <main className="browser-shell rail-closed responsive-shell" style={theme} aria-label="Responsive Testing Workspace">
    <header className="responsive-toolbar" data-tauri-drag-region>
      <button type="button" disabled={busy} onClick={()=>void exit()}><ArrowLeft size={14}/> Back to Browser</button>
      <form onSubmit={event=>{
        event.preventDefault();
        void run(async()=>{
          const result=await browser('responsive-address',{session,url:address});
          setLoadedAddress(result.url);setAddressDraft(undefined);setReview(false);
          if (result.failed.length) setMessage(result.failed.length+' device(s) could not navigate.');
        });
      }}>
        <input autoComplete="off" aria-label="Workspace URL" type="url" value={address} onChange={event=>setAddressDraft(event.target.value)}
          onKeyDown={event=>{if(event.key==='Escape')setAddressDraft(undefined);}} required/>
        <button disabled={busy}>{review?'Load devices':'Go'}</button>
      </form>
      <div className="responsive-tools">
        <button type="button" disabled={busy || liveCount===0} title="Reload all eligible devices" aria-label="Reload all devices" onClick={()=>void run(async()=>{
          const result=await browser('responsive-reload',{session});
          if (result.skipped.length) setMessage(result.skipped.length+' device(s) could not reload the shared page.');
        })}><RotateCw size={14}/></button>
        <select aria-label="Device preset" value={preset} onChange={event=>setPreset(event.target.value as Preset)}>
          {Object.entries(presetGroups).map(([group,items])=><optgroup key={group} label={group}>
            {items.map(name=><option key={name}>{name}</option>)}
          </optgroup>)}
        </select>
        <button type="button" disabled={busy || cards.length>=12} onClick={()=>setCards(items=>[...items,card(next.current++,preset)])}><Plus size={14}/> Add Device</button>
        <select aria-label="Preview zoom" value={zoom} onChange={event=>setZoom(Number(event.target.value))}>
          <option value={0}>Fit</option>{[.25,.5,.75,1].map(scale=><option key={scale} value={scale}>{scale*100}%</option>)}
        </select>
      </div>
      <div className="window-controls">
        {([['minimize','Minimize',Minus],['maximize','Maximize or restore',Square],['close','Close window',X]] as const).map(([action,label,Icon])=>
          <button key={action} className="icon" type="button" aria-label={label}
            onClick={()=>void browser('window-action',{operation:action}).catch(error=>setMessage(String(error)))}><Icon/></button>)}
      </div>
    </header>
    <div className="responsive-options" aria-label="Synchronization and sessions">
      <label title="Auto follows links and reloads from any device, and scrolls from the last focused live device.">Source<select disabled={busy} value={sync.source ?? ''} onChange={event=>{
        const source=Number(event.target.value)||null;
        void run(()=>updateSync({source}));
      }}><option value="">Auto</option>{cards.filter(item=>item.phase==='live').map(item=><option key={item.id} value={item.id}>{item.name} {item.id}</option>)}</select></label>
      {modes.map(([key,label])=>{
        const unavailable=(key==='click' || key==='text') && !fixtureOpen;
        return <label key={key} title={modeHelp[key]} aria-disabled={unavailable || undefined}>
          <input type="checkbox" disabled={busy || unavailable} checked={sync[key] && !unavailable}
            aria-describedby={unavailable ? 'responsive-fixture-help' : undefined}
            onChange={event=>{const enabled=event.target.checked;void run(()=>updateSync({[key]:enabled}));}}/>{label}
        </label>;
      })}
      <label className="responsive-divider">Sessions<select disabled={busy} value={shared?'shared':'isolated'}
        onChange={event=>{const value=event.target.value==='shared';setPolicy(value);}}>
        <option value="isolated">Isolated per device</option><option value="shared">Shared QA session</option>
      </select></label>
      <label title="Remove a live device before lowering the limit below the number of running previews.">Live limit<select disabled={busy} value={limit} onChange={event=>{
        const value=Number(event.target.value);
        void run(async()=>{await browser('responsive-preferences',{session,limit:value,shared});setLimit(value);});
      }}>{Array.from({length:initial.max-1},(_,i)=>i+2).map(value=><option key={value} disabled={value<liveCount+pending.current.size}>{value}</option>)}</select></label>
    </div>
    {review && <p className="responsive-message">Review the address before loading devices. Tracking parameters or sensitive URL segments were removed.</p>}
    {policy!==undefined && <div className="responsive-message" role="status">
      {policy ? 'Devices will share a fresh QA session and can affect each other’s sign-in.' : 'Each device will receive its own fresh QA session.'}
      {' '}Changing policy recreates live previews. <button disabled={busy} onClick={()=>void run(()=>setPolicyNow(policy))}>Apply session policy</button>
      {' '}<button disabled={busy} onClick={()=>setPolicy(undefined)}>Cancel</button>
    </div>}
    {message && <div className="responsive-message" role="status">{message} <button onClick={()=>setMessage('')}>Dismiss</button></div>}
    <div className="responsive-canvas" ref={canvas} tabIndex={0} aria-label="Device canvas">
      <div className="responsive-track">
        {!cards.length && <p className="responsive-placeholder">Add a device to preview this page.</p>}
        {cards.map(item=>{
          const scale=zoomScale(zoom,item.settings,canvasHeight);
          const status=statuses.find(row=>row.id===item.id);
          const actionDisabled=busy || item.phase==='starting';
          return <section key={item.id} className="responsive-card" aria-label={item.name+' device '+item.id}
            style={{width:Math.max(230,Math.round(item.settings.width*scale)+2)}}>
            <header className="responsive-card-head">
              <span><strong>{item.name} {item.id}</strong><small>{item.settings.width} × {item.settings.height} · {Math.round(scale*100)}%</small></span>
              <div>
                <button className="icon" aria-label={'Settings for '+item.name+' '+item.id} aria-expanded={editing===item.id} disabled={actionDisabled}
                  onClick={()=>setEditing(editing===item.id?undefined:item.id)}><Settings2/></button>
                <button className="icon" aria-label={'Reload '+item.name+' '+item.id} disabled={actionDisabled || item.phase!=='live'}
                  onClick={()=>void run(async()=>{const {skipped}=await browser('responsive-reload',{session,id:item.id});if(skipped.length)setMessage('Open this address from the shared URL bar to reload it safely.');})}><RotateCw/></button>
                <button className="icon" aria-label={'Screenshot '+item.name+' '+item.id} disabled={actionDisabled || !status?.visible || status.loading || status.failed}
                  title={!status?.visible?'Bring the device into view to capture it':status.loading?'Wait for the page to load':status.failed?'Reload the page before capturing':'Save device screenshot'}
                  onClick={()=>void run(async()=>{const result=await browser('responsive-capture',{session,id:item.id});if(result.saved)setMessage('PNG saved · '+result.width+' × '+result.height);})}><Camera/></button>
                <button className="icon" aria-label={'Remove '+item.name+' '+item.id} disabled={actionDisabled}
                  onClick={()=>void run(async()=>{
                    if(item.phase==='live') await browser('responsive-remove',{session,id:item.id});
                    setCards(items=>items.filter(value=>value.id!==item.id));
                    if (sync.source===item.id) setSync(config=>({...config,source:null}));
                    if (editing===item.id) setEditing(undefined);
                  })}><X/></button>
              </div>
            </header>
            {editing===item.id && <DeviceSettings initial={item.settings} presetAgent={presets[item.name].userAgent} busy={actionDisabled} onApply={settings=>void run(async()=>{
              if(item.phase==='live') await browser('responsive-configure',{session,id:item.id,settings,scale:zoomScale(zoom,settings,canvasHeight)});
              update(item.id,{settings});setEditing(undefined);
            })}/>}
            <div className="responsive-screen" ref={element=>{if(element)surfaces.current.set(item.id,element);else surfaces.current.delete(item.id);}}
              style={{width:Math.round(item.settings.width*scale),height:Math.round(item.settings.height*scale)}}>
              {item.phase==='error' ? <p className="responsive-device-error">{item.error}<br/><button disabled={busy}
                onClick={()=>update(item.id,{phase:'waiting',error:undefined})}>Retry</button></p>
                : item.phase==='starting' ? <p>Starting preview…</p>
                : item.phase==='waiting' ? <p>{review?'Waiting for an address':liveCount>=limit?'Waiting for a live slot':'Loads when brought into view'}</p>
                : null}
            </div>
            {status?.failed && <p className="responsive-message">This device could not load the page.</p>}
          </section>;
        })}
      </div>
    </div>
    <footer className="responsive-footer">
      <span>{liveCount} / {limit} live{waitingCount ? ' · '+waitingCount+' queued' : ''}</span>
      {syncLabels.length>0 && <span>· {syncLabels.join(', ')}</span>}
      {!fixtureOpen && <span id="responsive-fixture-help" title={fixtureHelp}>· Click and text: QA fixture only</span>}
      {resources && <span className="status-spacer"/>}
      {resources && <span title="Teskify and tracked WebView2 processes">{mib(resources.workingBytes)} RAM{resources.cpu==null ? '' : ' · '+resources.cpu.toFixed(1)+'% CPU'}</span>}
    </footer>
  </main>;
}
