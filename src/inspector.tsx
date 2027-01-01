import React, { useLayoutEffect, useRef, useState } from 'react';
import { Camera, ChevronDown, ChevronUp, Download, Plus, X } from 'lucide-react';
import { browser, reportFormats, type InspectorDomain, type InspectorEvent, type ReportFormat, type TabTools } from './browser-api';
import { isFailed, RequestDetails, RequestTable, type Request } from './inspector-network';
import { QaTools, type QaSection } from './qa-tools';
import type { Profile } from './spaces';
export { requestsFrom } from './inspector-network';

const tabs = ['Network', 'Console', 'Responsive', 'Tools', 'Capture & Bug Report'] as const;
type Section = typeof tabs[number];
export type InspectorSelection = {section:Section; kind:string; query:string; selected?:string; consoleQuery:string; level:Level; title:string; notes:string; qaSection:QaSection};
export const inspectorDefaults:InspectorSelection = {section:'Network',kind:'All',query:'',consoleQuery:'',level:'All',title:'',notes:'',qaSection:'Tester Mode'};
const minHeight=120;
const maxHeight=580;
const levels = ['All', 'log', 'info', 'warning', 'error', 'debug'] as const;
type Level = typeof levels[number];
export function consoleFrom(events: InspectorEvent[]) {
  return events.filter(event => event.event.startsWith('Runtime.') && event.message).map(event => ({
    ...event,
    level: event.level === 'assert' ? 'error' : event.level === 'trace' ? 'debug'
      : levels.slice(1).some(level => level === event.level) ? event.level : 'log',
  }));
}

export function Inspector({view, requests, messages, tools, profile, url, epoch, pageLoading, sendQa, selection, onSelection, collapsed, onCollapse, height, onHeight, dropped, loading, error, onResponsive, onScreenshot, onBugReport, onClose, onClear, preserve, onPreserve}: {
  view?: string; requests: Request[]; messages: InspectorEvent[];
  tools:TabTools; profile:Profile; url?:string; epoch?:number; pageLoading:boolean;
  sendQa:(action:'qa-tester'|'qa-user-agent'|'qa-hard-reload',data:object)=>Promise<void>;
  selection:InspectorSelection; onSelection:(change:Partial<InspectorSelection>)=>void;
  collapsed:boolean; onCollapse:()=>void; height:number; onHeight:(height:number)=>void;
  dropped:Record<InspectorDomain,number>; loading:boolean; error?:string;
  preserve:Record<InspectorDomain,boolean>; onPreserve:(domain:InspectorDomain,enabled:boolean)=>Promise<void>;
  onResponsive: () => Promise<void>; onScreenshot: () => Promise<void>; onBugReport: (screenshot:boolean) => Promise<void>; onClose: () => void; onClear: (domain:InspectorDomain) => Promise<void>;
}) {
  const {section,kind,query,selected,consoleQuery,level,title,notes}=selection;
  const [feedback,setFeedback] = useState('');
  const [noteFormat,setNoteFormat]=useState<ReportFormat>('json');
  const [busy,setBusy] = useState(false);
  const [space,setSpace]=useState(maxHeight);
  const [preview,setPreview]=useState<number>();
  const dock=useRef<HTMLElement>(null);
  const drag=useRef<{start:number; y:number; height:number}|undefined>(undefined);
  const clamp=(value:number)=>Math.round(Math.max(minHeight,Math.min(space,value)));
  const dockHeight=clamp(preview ?? height);

  useLayoutEffect(()=>{
    const pane=dock.current?.parentElement;
    if (!pane) return;
    const resize=()=>{
      const chrome=(pane.querySelector('.chrome')?.clientHeight ?? 0)+(pane.querySelector('.browser-status')?.clientHeight ?? 0);
      setSpace(Math.max(minHeight,Math.min(maxHeight,Math.floor(pane.clientHeight*.60),pane.clientHeight-chrome-150)));
    };
    resize();
    const observer=new ResizeObserver(resize);
    observer.observe(pane);
    const toolbar=pane.querySelector('.chrome');
    if (toolbar) observer.observe(toolbar);
    return ()=>observer.disconnect();
  },[]);
  const errors = messages.filter(row => row.level === 'error').length;
  const failed = requests.filter(isFailed).length;
  const filters: Record<string,string[]> = {All:[], 'Fetch/XHR':['Fetch','XHR'],JS:['Script'],CSS:['Stylesheet'],Images:['Image'],Doc:['Document'],Failed:[]};
  const needle = query.trim().toLowerCase();
  const visible = requests.filter(row =>
    (kind === 'All' || (kind === 'Failed' ? isFailed(row) : filters[kind].includes(row.resource ?? ''))) &&
    (!needle || [row.url,row.path,row.host,row.method,row.status,row.resource,row.failure].some(value => String(value ?? '').toLowerCase().includes(needle))));
  const detail = visible.find(row => row.id === selected) ?? visible[0];

  const consoleNeedle=consoleQuery.trim().toLowerCase();
  const visibleMessages=messages.filter(row=>
    (level==='All' || row.level===level) && (!consoleNeedle ||
      [row.message,row.level,...(row.stack ?? []).flatMap(frame=>[frame.function,frame.url])]
        .some(value=>value?.toLowerCase().includes(consoleNeedle))));

  async function act(action: () => Promise<string | void>) {
    setBusy(true);
    setFeedback('');
    try { setFeedback((await action()) ?? ''); }
    catch (error) { setFeedback(String(error)); }
    finally { setBusy(false); }
  }

  const stream = section==='Network' ? 'network' : section==='Console' ? 'console' : null;
  function controls(domain:InspectorDomain) {
    return <>
      <button disabled={!view || busy || loading} aria-pressed={preserve[domain]}
        onClick={()=>void act(()=>onPreserve(domain,!preserve[domain]))}>Preserve log</button>
      <button disabled={!view || busy} onClick={()=>void act(async()=>{
        await onClear(domain);
        if (domain==='network') onSelection({selected:undefined});
      })}>Clear</button>
    </>;
  }
  return <section ref={dock} className={'inspector'+(collapsed ? ' dock-collapsed' : '')} aria-label="Page inspector" style={collapsed ? undefined : {height:dockHeight}}>
    {!collapsed && <div className="inspector-splitter" role="separator" tabIndex={0} aria-label="Resize Inspector" aria-orientation="horizontal"
      aria-controls="inspector-content" aria-valuemin={minHeight} aria-valuemax={space} aria-valuenow={dockHeight}
      onPointerDown={event=>{
        if (event.button!==0) return;
        event.currentTarget.setPointerCapture(event.pointerId);
        drag.current={start:dockHeight,y:event.clientY,height:dockHeight};
      }} onPointerMove={event=>{
        if (!drag.current || !event.currentTarget.hasPointerCapture(event.pointerId)) return;
        drag.current.height=clamp(drag.current.start+drag.current.y-event.clientY);
        setPreview(drag.current.height);
      }} onPointerUp={event=>{
        if (!drag.current || !event.currentTarget.hasPointerCapture(event.pointerId)) return;
        onHeight(drag.current.height);drag.current=undefined;setPreview(undefined);
      }} onLostPointerCapture={()=>{drag.current=undefined;setPreview(undefined);}}
      onKeyDown={event=>{
        if (!['ArrowUp','ArrowDown','Home','End'].includes(event.key)) return;
        event.preventDefault();
        const next=event.key==='Home' ? minHeight : event.key==='End' ? space : dockHeight+(event.key==='ArrowUp' ? 24 : -24);
        onHeight(clamp(next));
      }}><span/></div>}
    <div className="inspector-head">
      {collapsed ? <span className="inspector-collapsed-label">Inspector</span> : <div role="tablist" aria-label="Inspector panels">
        {tabs.map(value => <button key={value} role="tab" aria-selected={section === value} onClick={() => { onSelection({section:value});setFeedback(''); }}>
          {value} {value === 'Network' && requests.length > 0 && <small>({requests.length})</small>}
          {value === 'Console' && errors > 0 && <small className="bad">({errors} error{errors === 1 ? '' : 's'})</small>}
        </button>)}
      </div>}
      <div className="inspector-window-actions">
        <button className="icon" aria-label={collapsed ? 'Expand Inspector' : 'Collapse Inspector'} aria-expanded={!collapsed} aria-controls="inspector-content" onClick={onCollapse}>{collapsed ? <ChevronUp/> : <ChevronDown/>}</button>
        <button className="icon" aria-label="Close inspector" onClick={onClose}><X/></button>
      </div>
    </div>
    <div id="inspector-content" className="inspector-content" hidden={collapsed}>
    {stream && (error || loading || dropped[stream]>0) && <p className="inspector-output" role="status">{error ? `Inspector feed unavailable: ${error}` : loading ? 'Loading events…' : `${dropped[stream].toLocaleString()} older or oversized events omitted`}</p>}
    {!collapsed && (section === 'Network' ? <>
      <div className="inspector-tools">
        {Object.keys(filters).map(filter => <button key={filter} aria-pressed={kind === filter} onClick={() => onSelection({kind:filter})}>
          {filter}{filter === 'Failed' && failed > 0 ? ' ('+failed+')' : ''}
        </button>)}
        <input aria-label="Filter requests" placeholder="Filter requests…" value={query} onChange={e => onSelection({query:e.target.value})}/>
        {controls('network')}
      </div>
      {visible.length ? <div className="inspector-network">
        <RequestTable rows={visible} detail={detail} select={id=>onSelection({selected:id})}/>
        {detail && <RequestDetails key={view+'-'+detail.id} view={view} row={detail}/>}
      </div> : <p className="inspector-empty">{!view ? 'Open a page to inspect network requests.' : requests.length ? 'No matching requests.' : 'No network requests captured.'}</p>}
    </> : section === 'Console' ? <>
      <div className="inspector-tools">
        <label className="console-level">Level <select value={level} onChange={event=>onSelection({level:event.target.value as Level})}>
          {levels.map(value=><option key={value} value={value}>{value==='All' ? 'All levels' : value[0].toUpperCase()+value.slice(1)}</option>)}
        </select></label>
        <span className="console-count">{visibleMessages.length} / {messages.length}</span>
        <input aria-label="Filter console" placeholder="Filter console…" value={consoleQuery} onChange={event=>onSelection({consoleQuery:event.target.value})}/>
        {controls('console')}
      </div>
      <div className="console-messages">{visibleMessages.length ? visibleMessages.map((row,index) => <article key={row.timestamp+'-'+index}>
        <span className={'console-level-label '+(row.level === 'error' ? 'bad' : '')}>{row.level}
          {row.timestamp != null && <time title={new Date(row.timestamp).toLocaleString()}>{new Date(row.timestamp).toLocaleTimeString()}</time>}
        </span>
        <div className="console-entry">
          <code>{row.message}</code>
          {row.target === 'child' && <small>Child frame / worker</small>}
          {!!row.stack?.length && <details><summary>Stack trace</summary><ol>{row.stack.map((frame,i)=><li key={i}>
            <code>{frame.function || '(anonymous)'}{frame.url && ' · '+frame.url}{frame.line != null && ':'+(frame.line+1)}{frame.column != null && ':'+(frame.column+1)}</code>
          </li>)}</ol></details>}
        </div>
      </article>) : <p className="inspector-empty">{!view ? 'Open a page to inspect the console.' : messages.length ? 'No matching messages.' : 'No console messages captured.'}</p>}</div>
    </> : section === 'Responsive' ? <div className="inspector-form">
      <button disabled={!view || busy} onClick={()=>void act(onResponsive)}>Open Responsive Workspace</button>
    </div>
      : section === 'Tools' ? <QaTools view={view} url={url} epoch={epoch} pageLoading={pageLoading} profile={profile}
        section={selection.qaSection} onSection={qaSection=>onSelection({qaSection})} tools={tools} send={sendQa}/>
      : <form className="inspector-form inspector-capture" onSubmit={e => {
      e.preventDefault();
      if (view) void act(async () => {
        const exported=await browser('export-quick-note',{id:view,title,notes,format:noteFormat});
        if(exported)return 'Saved '+exported.file;
      });
    }}>
      <div className="inspector-capture-content">
        <div className="inspector-capture-actions" aria-label="Capture and report actions">
          <button type="button" disabled={!view || busy || pageLoading} onClick={()=>void onScreenshot()}><Camera/> Capture screenshot</button>
          <button type="button" className="capture-primary" disabled={busy || pageLoading} onClick={()=>void onBugReport(false)}><Plus/> New bug report</button>
          <button type="button" disabled={busy || pageLoading || !view} onClick={()=>void onBugReport(true)}>New report with screenshot</button>
        </div>
        <details className="inspector-note">
          <summary>Quick note</summary>
          <div className="inspector-note-fields">
            <label>Bug title<input required maxLength={160} value={title} onChange={e => onSelection({title:e.target.value})}/></label>
            <label>Notes<textarea rows={3} maxLength={8000} value={notes} onChange={e => onSelection({notes:e.target.value})}/></label>
            <div className="inspector-note-footer">
              <label>Format<select value={noteFormat} onChange={e=>setNoteFormat(e.target.value as ReportFormat)}>
                {reportFormats.map(([value,label])=><option key={value} value={value}>{label}</option>)}
              </select></label>
              <button type="submit" disabled={!view || busy || !title.trim()}><Download/> Export note</button>
            </div>
          </div>
        </details>
      </div>
    </form>)}
    {feedback && <p className="inspector-output" role="status">{feedback}</p>}
    </div>
  </section>;
}
