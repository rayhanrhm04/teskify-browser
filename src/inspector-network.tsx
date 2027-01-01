import React, { useState } from 'react';
import { browser, type InspectorEvent, type InspectorHeader, type InspectorTiming } from './browser-api';

export type Request = {
  id:string; key:number; url?:string; host?:string; path?:string; method?:string; status?:number;
  resource?:string; mime?:string; started?:number; finished?:number; bytes?:number; failure?:string;
  target?:string; cached?:boolean; serviceWorker?:boolean; timing?:InspectorTiming;
  requestHeaders?:InspectorHeader[]; responseHeaders?:InspectorHeader[];
  payloadAvailable?:boolean; previewAvailable?:boolean;
};

function addHeaders(base:InspectorHeader[] = [], extra?:InspectorHeader[]) {
  return extra?.length ? [...base,...extra.filter(header=>!base.some(item=>item.name===header.name))] : base;
}

export function requestsFrom(events: InspectorEvent[]) {
  const requests = new Map<number, Request>();
  for (const event of events) {
    const key = event.traceKey;
    if (key == null) continue;
    if (event.event === 'Network.requestWillBeSent') {
      const redirect = event.redirect;
      const previous = redirect && requests.get(redirect.key);
      if (previous) Object.assign(previous,{
        finished:event.timestamp,status:redirect.status,responseHeaders:redirect.headers,
        timing:redirect.timing,payloadAvailable:false,previewAvailable:false,
      });
      requests.set(key,{
        id:String(key),key,host:event.host,url:event.url,path:event.path,method:event.method,
        resource:event.resource,started:event.timestamp,requestHeaders:event.requestHeaders,
        payloadAvailable:event.payloadAvailable,target:event.target,
      });
      continue;
    }
    const request = requests.get(key);
    if (!request) continue;
    switch (event.event) {
      case 'Network.responseReceived':
        Object.assign(request,{
          resource:event.resource ?? request.resource,status:event.status,mime:event.mime,
          requestHeaders:addHeaders(request.requestHeaders,event.extraRequestHeaders),
          responseHeaders:addHeaders(event.responseHeaders,event.extraResponseHeaders),timing:event.timing,
          cached:request.cached || event.cached,serviceWorker:event.serviceWorker,
        });
        break;
      case 'Network.requestServedFromCache': request.cached=true; break;
      case 'Network.requestWillBeSentExtraInfo':
        request.requestHeaders=addHeaders(request.requestHeaders,event.extraRequestHeaders);
        break;
      case 'Network.responseReceivedExtraInfo':
        request.responseHeaders=addHeaders(request.responseHeaders,event.extraResponseHeaders);
        break;
      case 'Network.loadingFinished':
        Object.assign(request,{finished:event.timestamp,bytes:event.bytes,previewAvailable:event.previewAvailable});
        break;
      case 'Network.loadingFailed':
        Object.assign(request,{finished:event.timestamp,failure:event.failure ?? 'Request failed'});
        break;
    }
  }
  return Array.from(requests.values());
}

export function isFailed(row:Request) {
  return !!row.failure || (row.status ?? 0) >= 400;
}

function status(row:Request) {
  return row.failure ? 'Failed' : row.status ?? (row.finished == null ? 'Pending' : '—');
}

function duration(row:Request) {
  return row.started != null && row.finished != null ? formatMs((row.finished - row.started)*1000) : '—';
}

function formatMs(value:number) {
  return Math.max(0, Math.round(value))+' ms';
}

function size(row:Request) {
  return row.bytes == null ? '—' : row.bytes >= 1024 ? (row.bytes/1024).toFixed(1)+' KiB' : row.bytes+' B';
}

export function RequestTable({rows, detail, select}:{rows:Request[]; detail?:Request; select:(id:string)=>void}) {
  const origin = Math.min(...rows.flatMap(row=>row.started == null ? [] : [row.started]));
  const end = Math.max(...rows.flatMap(row=>[row.finished ?? row.started ?? origin]));
  const range = Math.max(0.001,end-origin);
  return <div className="request-scroll"><table>
    <thead><tr><th>Status</th><th>Method</th><th>Path</th><th>Type</th><th>Size</th><th>Time</th><th title="Relative to the first visible request">Waterfall</th></tr></thead>
    <tbody>{rows.map(row => <tr key={row.id} className={detail?.id === row.id ? 'current' : ''} onClick={() => select(row.id)}>
      <td className={isFailed(row) ? 'bad' : row.status ? 'good' : ''}>{status(row)}</td>
      <td>{row.method ?? '—'}</td><td><button title={row.url} aria-pressed={detail?.id === row.id}
        onClick={event=>{event.stopPropagation();select(row.id);}}>{row.path ?? 'Request'}</button></td>
      <td>{row.resource ?? '—'}</td><td>{size(row)}</td><td>{duration(row)}</td>
      <td>{row.started != null && <div className="request-waterfall" title={formatMs((row.started-origin)*1000)+' offset · '+(row.finished == null ? 'Pending' : duration(row))}>
        <span className={isFailed(row) ? 'failed' : row.finished == null ? 'pending' : ''}
          style={{left:Math.min(98,100*(row.started-origin)/range)+'%',width:100*Math.max(0,(row.finished ?? row.started)-row.started)/range+'%'}}/>
      </div>}</td>
    </tr>)}</tbody>
  </table></div>;
}

function Headers({label, values}:{label:string; values?:InspectorHeader[]}) {
  return <details><summary>{label} ({values?.length ?? 0})</summary>
    {values?.length ? <dl>{values.map(({name,value})=><React.Fragment key={name}><dt>{name}</dt><dd>{value}</dd></React.Fragment>)}</dl>
      : <p className="inspector-detail-note">No headers captured.</p>}
  </details>;
}

const timings = {dns:'DNS',connect:'Connect',tls:'TLS',ttfb:'Time to first byte'} as const;
type PreviewKind = 'payload' | 'response';

export function RequestDetails({view, row}:{view?:string;row:Request}) {
  const [preview,setPreview] = useState<{kind:PreviewKind; text?:string; error?:string}>();
  const busy=!!preview && preview.text===undefined && preview.error===undefined;
  async function load(kind:PreviewKind) {
    if (!view || busy) return;
    setPreview({kind});
    try { setPreview({kind,text:(await browser('inspector-preview',{id:view,key:row.key,kind})).text}); }
    catch (error) { setPreview({kind,error:String(error)}); }
  }
  return <aside className="request-detail" aria-label="Request details">
    <strong>{row.method} {row.path ?? 'Request'}</strong>
    <dl>
      <dt>URL</dt><dd>{row.url ?? '—'}</dd><dt>Status</dt><dd>{status(row)}</dd>
      <dt>Content type</dt><dd>{row.mime ?? '—'}</dd><dt>Size / time</dt><dd>{size(row)} / {duration(row)}</dd>
      {row.failure && <><dt>Failure</dt><dd>{row.failure}</dd></>}
      {(row.cached || row.serviceWorker) && <><dt>Source</dt><dd>{row.serviceWorker ? 'Service worker' : 'Cache'}</dd></>}
      {row.target === 'child' && <><dt>Target</dt><dd>Child frame / worker</dd></>}
      {(Object.keys(timings) as (keyof InspectorTiming)[]).map(phase=>{
        const time=row.timing?.[phase];
        return time == null ? null : <React.Fragment key={phase}><dt>{timings[phase]}</dt><dd>{formatMs(time)}</dd></React.Fragment>;
      })}
    </dl>
    <p className="inspector-detail-note">Captured headers · sensitive values hidden</p>
    <Headers label="Request headers" values={row.requestHeaders}/>
    <Headers label="Response headers" values={row.responseHeaders}/>
    <div className="request-preview-actions">
      <button disabled={!row.payloadAvailable || busy || !view} onClick={()=>void load('payload')}>View payload</button>
      <button disabled={!row.previewAvailable || busy || !view} onClick={()=>void load('response')}>View response</button>
    </div>
    {preview ? <div aria-live="polite">
      {busy ? <p className="inspector-detail-note">Loading {preview.kind}…</p>
        : preview.error ? <p className="bad">{preview.error}</p>
        : <><p className="inspector-detail-note">{preview.kind === 'payload' ? 'Request payload' : 'Response preview'}</p><pre>{preview.text || '(empty)'}</pre></>}
    </div> : !row.payloadAvailable && !row.previewAvailable && <p className="inspector-detail-note">Preview unavailable for this request state, size, or content type.</p>}
  </aside>;
}
