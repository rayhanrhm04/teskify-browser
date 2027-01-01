import { useEffect, useRef, useState } from 'react';
import { browser, type TabTools } from './browser-api';

export const defaultTester = {enabled:false,disableCache:false,bypassWorker:false,blockedOrigins:[]};
const emptyTools:TabTools = {device:null,tester:defaultTester,userAgent:''};
type Action = 'qa-tester' | 'qa-user-agent' | 'qa-hard-reload';

export function useTabTools(view:string|undefined, visible:boolean, liveViews:string) {
  const [byView,setByView]=useState<Partial<Record<string,TabTools>>>({});
  const queue=useRef(Promise.resolve());
  const current=useRef({view,visible});
  current.current={view,visible};

  useEffect(()=>{
    const live=new Set(liveViews.split(','));
    setByView(previous=>Object.fromEntries(Object.entries(previous).filter(([id])=>live.has(id))));
  },[liveViews]);

  useEffect(()=>{
    if (!view || !visible) return;
    let live=true;
    browser('qa-state',{id:view}).then(snapshot=>{
      if (live) setByView(previous=>({...previous,[view]:snapshot}));
    }).catch(()=>{});
    return ()=>{ live=false; };
  },[view,visible]);

  function send(action:Action,data:object) {
    if (!view || !visible) return Promise.reject(new Error('Select a website tab first'));
    const operation=queue.current.then(async()=>{
      if (current.current.view!==view || !current.current.visible) throw new Error('Select the target website tab first');
      try {
        const snapshot=await browser(action,{...data,id:view});
        if (current.current.view===view) setByView(previous=>({...previous,[view]:snapshot}));
      } catch (error) {
        if (current.current.view===view && current.current.visible) {
          try {
            const snapshot=await browser('qa-state',{id:view});
            if (current.current.view===view) setByView(previous=>({...previous,[view]:snapshot}));
          } catch {}
        }
        throw error;
      }
    });
    queue.current=operation.catch(()=>{});
    return operation;
  }

  const tools=view ? byView[view] ?? emptyTools : emptyTools;
  return {tools,send};
}
