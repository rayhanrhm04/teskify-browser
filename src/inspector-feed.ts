import { useEffect, useRef, useState } from 'react';
import { browser, type InspectorBatch, type InspectorDomain, type InspectorEvent } from './browser-api';

type Stream = {generation:number; first:number; next:number; dropped:number; entries:InspectorEvent[]};
type Feed = Partial<Record<InspectorDomain,Stream>> & {preserve?:Record<InspectorDomain,boolean>};
const empty:InspectorEvent[] = [];
const defaultPreserve = {network:false,console:false};

function merge(previous:Stream|undefined, batch:InspectorBatch):Stream {
  if (previous && !batch.reset && previous.next===batch.next && previous.first===batch.first && previous.dropped===batch.dropped) return previous;
  const retained=previous && !batch.reset ? previous.entries.slice(Math.max(0,batch.first-previous.first)) : empty;
  return {generation:batch.generation,first:batch.first,next:batch.next,dropped:batch.dropped,entries:[...retained,...batch.entries]};
}

export function useInspectorFeed(view:string|undefined, expanded:boolean, liveViews:string) {
  const cache=useRef(new Map<string,Feed>());
  const queue=useRef(Promise.resolve());
  const refresh=useRef<(()=>void)|null>(null);
  const [,render]=useState(0);
  const [problem,setProblem]=useState<{view:string;message:string}>();

  useEffect(()=>{
    const live=new Set(liveViews.split(','));
    for (const id of cache.current.keys()) if (!live.has(id)) cache.current.delete(id);
  },[liveViews]);

  useEffect(()=>{
    if (!view) return;
    let live=true;
    let queued=false;
    let timer:ReturnType<typeof setTimeout>;
    function schedule(delay:number) {clearTimeout(timer);timer=setTimeout(poll,delay);}
    function poll() {
      if (!live || queued) return;
      if (document.hidden) {schedule(2500);return;}
      queued=true;
      queue.current=queue.current.then(async()=>{
        if (!live) return;
        let delay=expanded ? 250 : 2500;
        const last=cache.current.get(view!) ?? {};
        const cursor=(stream?:Stream)=>stream ? {generation:stream.generation,after:stream.next} : null;
        try {
          const batch=await browser('inspector-batch',{id:view,cursors:{network:cursor(last.network),console:cursor(last.console)}});
          if (!live) return;
          const network=merge(last.network,batch.network);
          const console=merge(last.console,batch.console);
          if (last.network!==network || last.console!==console || last.preserve?.network!==batch.preserve.network || last.preserve?.console!==batch.preserve.console) {
            cache.current.set(view!,{network,console,preserve:batch.preserve});
            render(value=>value+1);
          }
          setProblem(current=>current?.view===view ? undefined : current);
          if (expanded && (batch.network.more || batch.console.more)) delay=120;
        } catch (error) {
          if (live) setProblem({view:view!,message:String(error)});
          delay=2500;
        } finally {
          queued=false;
          if (live) schedule(delay);
        }
      });
    }
    refresh.current=poll;
    const visibility=()=>{if (!document.hidden) poll();};
    document.addEventListener('visibilitychange',visibility);
    poll();
    return ()=>{live=false;refresh.current=null;clearTimeout(timer);document.removeEventListener('visibilitychange',visibility);};
  },[view,expanded]);

  async function clear(domain:InspectorDomain) {
    if (!view) return;
    const operation=queue.current.then(async()=>{
      await browser('clear-events',{id:view,domain});
      const entry=cache.current.get(view);
      if (entry) {
        cache.current.set(view,{...entry,[domain]:undefined});
        render(value=>value+1);
      }
    });
    queue.current=operation.catch(()=>{});
    await operation;
    refresh.current?.();
  }

  async function setPreserve(domain:InspectorDomain, enabled:boolean) {
    if (!view) return;
    const operation=queue.current.then(async()=>{
      await browser('inspector-preserve',{id:view,domain,enabled});
      const entry=cache.current.get(view);
      if (entry) {
        cache.current.set(view,{...entry,preserve:{...(entry.preserve ?? defaultPreserve),[domain]:enabled}});
        render(value=>value+1);
      }
    });
    queue.current=operation.catch(()=>{});
    await operation;
    refresh.current?.();
  }

  const active=view ? cache.current.get(view) : undefined;
  return {
    network:active?.network?.entries ?? empty,
    console:active?.console?.entries ?? empty,
    networkDropped:active?.network?.dropped ?? 0,
    consoleDropped:active?.console?.dropped ?? 0,
    loading:!!view && !active,
    error:problem?.view===view ? problem?.message : undefined,
    clear,
    preserve:active?.preserve ?? defaultPreserve,
    setPreserve,
  };
}
