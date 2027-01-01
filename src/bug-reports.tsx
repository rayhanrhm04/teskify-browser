import { useEffect, useRef, useState } from 'react';
import { Bug, Download, ExternalLink, Plus, Trash2 } from 'lucide-react';
import { browser, reportFormats, type BugFields, type BugReport, type BugSummary, type ReportContext, type ReportEvidence, type ReportEvidenceDraft, type ReportFormat } from './browser-api';
import type { Profile } from './spaces';
import './bug-reports.css';

const defaults:BugFields={title:'',description:'',steps:'',expected:'',actual:'',status:'Open',priority:'Medium',severity:'Major'};
const evidenceLabels={console:'Console error',network:'Network failure',screenshot:'Screenshot'};
const textFields=[['description','Description'],['steps','Steps to reproduce'],['expected','Expected result'],['actual','Actual result']] as const;
const choices=[
  ['status','Status',['Open','In progress','Resolved']],
  ['priority','Priority',['Highest','High','Medium','Low','Lowest']],
  ['severity','Severity',['Blocker','Critical','Major','Minor','Trivial']],
] as const;

function Environment({context}:{context:ReportContext}) {
  return <section className="bug-body"><h3>Environment</h3><dl className="bug-context">
    <dt>Page</dt><dd>{context.url ?? 'Unavailable'}</dd>
    <dt>Captured</dt><dd>{new Date(context.capturedAt).toLocaleString()}</dd>
    <dt>Runtime</dt><dd>{context.os} · Teskify {context.appVersion} · WebView2 {context.webviewVersion}</dd>
    <dt>Viewport</dt><dd>{context.width && context.height ? `${context.width} × ${context.height} CSS px` : 'Unavailable'}</dd>
  </dl></section>;
}

function EvidenceText({item}:{item:ReportEvidence}) {
  const hidden=item.label==='[redacted]' || item.label.startsWith('[redacted]\n');
  const label=hidden ? item.label.replace('[redacted]','Message hidden for privacy') : item.label;
  return <span className="bug-evidence-text">
    <span className="bug-evidence-meta">
      <small>{evidenceLabels[item.kind]}</small>
      {(item.occurrences ?? 0)>1 && <span className="bug-evidence-count">{item.occurrences} occurrences</span>}
    </span>
    <span className="bug-evidence-label">{label}</span>
    {item.source && <small className="bug-evidence-source">{item.source}</small>}
  </span>;
}

export function BugReports({profile,startNew,initialEvidence,onReleaseEvidence}:{
  profile:Profile;startNew:boolean;initialEvidence?:ReportEvidenceDraft;onReleaseEvidence:()=>void;
}) {
  const [rows,setRows]=useState<BugSummary[]>([]);
  const [more,setMore]=useState(false);
  const [page,setPage]=useState(0);
  const [revision,setRevision]=useState(0);
  const [listLoading,setListLoading]=useState(true);
  const [listError,setListError]=useState('');
  const [report,setReport]=useState<BugReport>();
  const [draft,setDraft]=useState<BugFields|undefined>(startNew?defaults:undefined);
  const [busy,setBusy]=useState(false);
  const [message,setMessage]=useState('');
  const [savedMessage,setSavedMessage]=useState('');
  const [exportFormat,setExportFormat]=useState<ReportFormat|'html'>('xlsx');
  const [includeScreenshots,setIncludeScreenshots]=useState(false);
  const [htmlReady,setHtmlReady]=useState(false);
  const [confirmDelete,setConfirmDelete]=useState(false);
  const [evidence,setEvidence]=useState(initialEvidence);
  const [selected,setSelected]=useState<number[]>([]);
  const [attachScreenshot,setAttachScreenshot]=useState(false);
  const [removed,setRemoved]=useState<number[]>([]);
  const [preview,setPreview]=useState<{key:number;src:string}>();
  const active=useRef(false);
  const locked=useRef(false);

  useEffect(()=>{
    active.current=true;
    return ()=>{active.current=false;};
  },[]);
  useEffect(()=>{
    let current=true;
    setListLoading(true);
    setListError('');
    browser('bug-reports',{profile,offset:page*100}).then(result=>{
      if (current) {setRows(result.rows);setMore(result.hasMore);}
    }).catch(error=>{if(current)setListError(String(error));})
      .finally(()=>{if(current)setListLoading(false);});
    return ()=>{current=false;};
  },[profile,page,revision]);

  async function run(task:()=>Promise<void>) {
    if (locked.current) return;
    locked.current=true;
    setBusy(true);
    setMessage('');
    setSavedMessage('');
    try {await task();}
    catch(error) {if(active.current)setMessage(String(error));}
    finally {locked.current=false;if(active.current)setBusy(false);}
  }

  function change(key:keyof BugFields,value:string) {
    setDraft(fields=>fields ? {...fields,[key]:value} : fields);
  }

  function releaseEvidence() {
    if(evidence) void browser('discard-report-evidence',{profile,token:evidence.token}).catch(()=>{});
    setEvidence(undefined);
    onReleaseEvidence();
    setSelected([]);
    setAttachScreenshot(false);
  }

  function toggle(items:number[],key:number) {
    return items.includes(key) ? items.filter(item=>item!==key) : [...items,key];
  }

  const choicesView=<dl className="bug-details">
    {choices.map(([key,label])=><div key={key}><dt>{label}</dt><dd>{report?.fields[key]}</dd></div>)}
  </dl>;
  return <div className="bug-workspace">
    <div className="bug-toolbar">
      <button type="button" className="bug-primary" disabled={busy || !!draft} onClick={()=>{
        releaseEvidence();setReport(undefined);setPreview(undefined);setRemoved([]);setDraft(defaults);
        setConfirmDelete(false);setMessage('');setSavedMessage('');
      }}><Plus size={15}/> New report</button>
      <form className="bug-export" onSubmit={event=>{
        event.preventDefault();
        void run(async()=>{
          const result=await browser('export-bug-reports',{
            profile,format:exportFormat,includeScreenshots:exportFormat==='html' && includeScreenshots,
          });
          if(result && active.current) {
            if(exportFormat==='html') setHtmlReady(true);
            setSavedMessage(`${result.count} ${result.count===1?'report':'reports'} exported.`);
          }
        });
      }}>
        <select aria-label="Export format" value={exportFormat} disabled={busy}
          onChange={event=>{setExportFormat(event.target.value as ReportFormat|'html');setIncludeScreenshots(false);}}>
          {reportFormats.map(([value,label])=><option key={value} value={value}>{label}</option>)}
          <option value="html">Offline HTML (.zip)</option>
        </select>
        {exportFormat==='html' && <label className="bug-html-screenshots">
          <input type="checkbox" checked={includeScreenshots} disabled={busy}
            onChange={event=>setIncludeScreenshots(event.target.checked)}/> Include saved screenshots
        </label>}
        <button type="submit" disabled={busy || listLoading || !!listError || rows.length===0}>
          <Download size={15}/> Export all reports
        </button>
        {exportFormat==='html' && htmlReady && <button type="button" disabled={busy}
          onClick={()=>void run(async()=>{
            await browser('open-report-html',{profile});
            if(active.current) setSavedMessage('HTML report opened.');
          })}><ExternalLink size={15}/> Open HTML</button>}
      </form>
      {savedMessage && <p role="status">{savedMessage}</p>}
      {message && <p role="alert">{message}</p>}
    </div>
    <aside className="bug-list" aria-label="Saved bug reports">
      {listError && <p role="alert">{listError} <button onClick={()=>setRevision(n=>n+1)}>Retry</button></p>}
      {listLoading ? <p role="status">Loading reports…</p> : !listError && !rows.length && <p>No saved reports.</p>}
      {!listLoading && !listError && <ul>{rows.map(row=><li key={row.id}>
        <button disabled={busy || !!draft} aria-current={report?.id===row.id ? 'true' : undefined}
          onClick={()=>void run(async()=>{
            const result=await browser('bug-report',{profile,reportId:row.id});
            if(active.current){setReport(result);setPreview(undefined);setConfirmDelete(false);}
          })}>
          <small>BUG-{row.id} · {row.status}</small><strong>{row.title}</strong><small>{row.priority} priority</small>
        </button>
      </li>)}</ul>}
      {(page>0 || more) && <div className="bug-actions">
        <button disabled={busy || listLoading || page===0} onClick={()=>setPage(n=>n-1)}>Previous</button>
        <button disabled={busy || listLoading || !more} onClick={()=>setPage(n=>n+1)}>Next</button>
      </div>}
    </aside>
    <section className="bug-content" aria-label="Bug report detail">
      {!draft && !report && <p>Select a report or create one.</p>}
      {draft ? <form className="bug-editor" onSubmit={event=>{
        event.preventDefault();
        void run(async()=>{
          const result=await browser('save-structured-report',{profile,reportId:report?.id,revision:report?.revision,fields:draft,
            evidenceToken:evidence?.token,selectedEvidence:selected,includeScreenshot:attachScreenshot,removeEvidence:removed});
          if(active.current) {
            releaseEvidence();setRemoved([]);setReport(result);setDraft(undefined);setPreview(undefined);setPage(0);setRevision(n=>n+1);
          }
        });
      }}>
        <div className="bug-section-heading"><Bug size={17}/><h2>{report ? 'Edit BUG-'+report.id : 'New bug report'}</h2></div>
        <label>Summary<input value={draft.title} required maxLength={160} onChange={e=>change('title',e.target.value)}/></label>
        <div className="bug-details">{choices.map(([key,label,options])=><label key={key}>{label}
          <select value={draft[key]} onChange={e=>change(key,e.target.value)}>
            {options.map(option=><option key={option}>{option}</option>)}
          </select>
        </label>)}</div>
        {textFields.map(([key,label])=><label key={key}>{label}
          <textarea rows={key==='steps'?4:2} maxLength={8000} value={draft[key]} onChange={e=>change(key,e.target.value)}/>
        </label>)}
        {evidence && <>
          <Environment context={evidence.context}/>
          <button type="button" disabled={busy} onClick={releaseEvidence}>Remove captured context</button>
          <fieldset className="bug-evidence"><legend>Evidence to attach</legend>
            {evidence.entries.length>0 && <p className="bug-evidence-hint">Select errors and failed requests from the page to include in the report.</p>}
            {!evidence.entries.length && !evidence.screenshot && <p>No Network failures or Console errors on this page.</p>}
            {evidence.entries.map(item=><label key={item.key}><input type="checkbox" checked={selected.includes(item.key)}
              onChange={()=>setSelected(items=>toggle(items,item.key))}/><EvidenceText item={item}/></label>)}
            {evidence.screenshot && <>
              <img className="bug-screenshot" src={evidence.screenshot} alt="Screenshot to review before attaching"/>
              <label><input type="checkbox" checked={attachScreenshot} onChange={event=>setAttachScreenshot(event.target.checked)}/>
                Attach this screenshot</label>
            </>}
          </fieldset>
        </>}
        {report && report.evidence.length>0 && <fieldset className="bug-evidence"><legend>Remove saved evidence</legend>
          {report.evidence.map(item=><label key={item.key}><input type="checkbox" checked={removed.includes(item.key)}
            onChange={()=>setRemoved(items=>toggle(items,item.key))}/><EvidenceText item={item}/></label>)}
        </fieldset>}
        <div className="bug-actions"><button type="submit" className="bug-primary" disabled={busy}>Save report</button>
          <button type="button" disabled={busy} onClick={()=>{releaseEvidence();setRemoved([]);setDraft(undefined);setMessage('');}}>Cancel</button></div>
      </form> : report && <>
        <div className="bug-section-heading"><Bug size={17}/><small>BUG-{report.id}</small>
          <div className="bug-actions">
            <button disabled={busy} onClick={()=>{setConfirmDelete(false);setDraft(report.fields);setMessage('');}}>Edit report</button>
            <button type="button" className="bug-delete" disabled={busy} aria-expanded={confirmDelete}
              onClick={()=>setConfirmDelete(shown=>!shown)}><Trash2 size={15}/> Delete report</button>
          </div>
        </div>
        {confirmDelete && <div className="bug-delete-confirm" role="group" aria-label={`Confirm deletion of BUG-${report.id}`}>
          <p>Delete BUG-{report.id} and its saved evidence permanently?</p>
          <div className="bug-actions">
            <button type="button" disabled={busy} onClick={()=>setConfirmDelete(false)}>Cancel</button>
            <button type="button" className="bug-delete" disabled={busy} onClick={()=>void run(async()=>{
              await browser('delete-bug-report',{profile,reportId:report.id,revision:report.revision});
              if(active.current) {
                setReport(undefined);setPreview(undefined);setConfirmDelete(false);setPage(0);setRevision(n=>n+1);
                setSavedMessage(`BUG-${report.id} deleted.`);
              }
            })}>Delete permanently</button>
          </div>
        </div>}
        <h2>{report.fields.title}</h2>
        {choicesView}
        {textFields.filter(([key])=>report.fields[key]).map(([key,label])=><section className="bug-body" key={key}>
          <h3>{label}</h3><p>{report.fields[key]}</p>
        </section>)}
        {report.context && <Environment context={report.context}/>}
        {report.evidence.length>0 && <section className="bug-body"><h3>Evidence</h3><ul className="bug-saved-evidence">
          {report.evidence.map(item=><li key={item.key}>
            {item.kind==='screenshot' ? <>
              <button disabled={busy} onClick={()=>void run(async()=>{
                if(preview?.key===item.key) {setPreview(undefined);return;}
                const result=await browser('report-attachment',{profile,reportId:report.id,evidenceId:item.key});
                if(active.current)setPreview({key:item.key,src:result.src});
              })}>{preview?.key===item.key?'Hide screenshot':'View screenshot'}</button>
              {preview?.key===item.key && <img className="bug-screenshot" src={preview.src} alt="Saved viewport screenshot"/>}
            </> : <EvidenceText item={item}/>}
          </li>)}
        </ul></section>}
      </>}
    </section>
  </div>;
}
