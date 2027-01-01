import { useEffect, useRef, useState, type PointerEvent } from 'react';
import { X } from 'lucide-react';
import { browser, type CapturePreview } from './browser-api';
import './screenshot.css';

type Point = {x:number;y:number};
type Area = Point & {width:number;height:number};

function toPoint(event:PointerEvent<HTMLDivElement>, capture:CapturePreview):Point {
  const box=event.currentTarget.getBoundingClientRect();
  const normalize=(value:number,edge:number,size:number,pixels:number)=>
    Math.round(Math.min(1,Math.max(0,(value-edge)/size))*pixels);
  return {x:normalize(event.clientX,box.left,box.width,capture.width),
    y:normalize(event.clientY,box.top,box.height,capture.height)};
}

function rectangle(start:Point,end:Point):Area {
  return {x:Math.min(start.x,end.x),y:Math.min(start.y,end.y),
    width:Math.abs(end.x-start.x),height:Math.abs(end.y-start.y)};
}

export function ScreenshotPreview({capture,onClose}:{capture:CapturePreview;onClose:(message?:string)=>void}) {
  const dialog=useRef<HTMLDialogElement>(null);
  const drag=useRef<{pointer:number;start:Point}>(undefined);
  const [area,setArea]=useState<Area>();
  const [busy,setBusy]=useState(false);
  const [error,setError]=useState('');
  const saving=useRef(false);

  useEffect(()=>{
    const element=dialog.current;
    const trigger=document.activeElement instanceof HTMLElement ? document.activeElement : undefined;
    element?.showModal();
    return ()=>{element?.close();trigger?.focus();};
  },[]);

  async function finish(action:'save'|'copy'|'cancel') {
    if (saving.current) return;
    saving.current=true;
    setBusy(true);
    setError('');
    try {
      const target={handle:capture.handle,area:area ?? null};
      const result=action==='save' ? await browser('capture-save',target) : action==='copy' ? await browser('capture-copy',target) : null;
      if (action==='save' && !result) return;
      await browser('capture-end',{handle:capture.handle});
      onClose(action==='copy' ? 'Image copied. Press Ctrl+V to paste.' : result ? `PNG saved · ${result.width} × ${result.height}` : undefined);
    } catch (reason) { setError(String(reason)); }
    finally { saving.current=false;setBusy(false); }
  }

  const desktop=capture.source==='desktop';
  const size=area ?? capture;
  const emptySelection=!!area && (!area.width || !area.height);
  const scope=area ? 'selected area' : desktop ? 'full screen' : 'viewport';
  return <dialog ref={dialog} className={'screenshot-dialog'+(desktop?' screenshot-desktop':'')} aria-labelledby="screenshot-heading"
    onCancel={event=>{event.preventDefault();void finish('cancel');}}
    onKeyDown={event=>{
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase()==='c' && !emptySelection) {
        event.preventDefault();
        void finish('copy');
      }
    }}>
    <header className="screenshot-heading">
      <div><h2 id="screenshot-heading">{desktop?'Desktop screenshot':'Page screenshot'}</h2><p>Drag to select an area. Press Ctrl+C to copy.</p></div>
      <button type="button" className="icon" aria-label="Close screenshot preview" disabled={busy} onClick={()=>void finish('cancel')}><X/></button>
    </header>
    <div className="screenshot-stage">
      <div className="screenshot-image" aria-label="Screenshot selection" onPointerDown={event=>{
        if (busy || !event.isPrimary || event.button!==0 || drag.current) return;
        const start=toPoint(event,capture);
        drag.current={pointer:event.pointerId,start};
        setArea(rectangle(start,start));
        if (event.isTrusted) event.currentTarget.setPointerCapture(event.pointerId);
      }} onPointerMove={event=>{
        if (drag.current?.pointer===event.pointerId) setArea(rectangle(drag.current.start,toPoint(event,capture)));
      }} onPointerUp={event=>{
        if (drag.current?.pointer!==event.pointerId) return;
        const selection=rectangle(drag.current.start,toPoint(event,capture));
        drag.current=undefined;
        setArea(selection.width && selection.height ? selection : undefined);
      }} onPointerCancel={()=>{drag.current=undefined;setArea(undefined);}}>
        <img src={capture.src} alt={desktop?'Frozen preview of the Windows desktop':'Frozen screenshot of the active tab'} draggable={false}/>
        {area && <span className="screenshot-outline" style={{left:area.x/capture.width*100+'%',top:area.y/capture.height*100+'%',
          width:area.width/capture.width*100+'%',height:area.height/capture.height*100+'%'}}/>}
      </div>
    </div>
    {error && <p className="screenshot-error" role="alert">{error}</p>}
    <footer className="screenshot-footer">
      <output aria-live="polite">{size.width} × {size.height} px</output>
      {area && <button type="button" onClick={()=>setArea(undefined)} disabled={busy}>Clear selection</button>}
      <button type="button" onClick={()=>void finish('cancel')} disabled={busy}>Cancel</button>
      <button type="button" onClick={()=>void finish('save')} disabled={busy || emptySelection}>Save {scope}</button>
      <button type="button" className="screenshot-copy" onClick={()=>void finish('copy')} disabled={busy || emptySelection}>Copy {scope}</button>
    </footer>
  </dialog>;
}
