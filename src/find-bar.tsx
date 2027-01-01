import { useEffect, useState } from 'react';
import { browser } from './browser-api';

export function FindBar({view,onClose}:{view:string;onClose:()=>void}) {
  const [text,setText]=useState('');
  const [query,setQuery]=useState('');
  const [result,setResult]=useState({count:0,index:-1});
  const [error,setError]=useState('');
  useEffect(()=>{
    if (!query) return;
    let live=true;
    let timer:ReturnType<typeof setTimeout>;
    async function update(operation:string) {
      try {
        const result=await browser('find',{id:view,operation,text:query});
        if (live) {setResult(result);setError('');timer=setTimeout(()=>void update('status'),250);}
      } catch (error) {if (live) setError(String(error));}
    }
    void update('search');
    return ()=>{live=false;clearTimeout(timer);};
  },[view,query]);
  useEffect(()=>()=>{void browser('find',{id:view,operation:'stop'}).catch(()=>{});},[view]);
  async function jump(operation:'next'|'previous') {
    try { setResult(await browser('find',{id:view,operation})); }
    catch (error) {setError(String(error));}
  }
  return <form className="find-bar" onSubmit={e=>{e.preventDefault();if (text.trim()===query && query) void jump('next');else if (text.trim()) setQuery(text.trim());else {setQuery('');setResult({count:0,index:-1});void browser('find',{id:view,operation:'stop'}).catch(()=>{});}}}>
    <input aria-label="Find text" placeholder="Find in page" autoFocus maxLength={200} value={text} onChange={e=>setText(e.target.value)}/>
    <button type="submit">Find</button>
    <span role="status">{error || (query ? result.count>0 ? `${Math.max(result.index,0)+1} / ${result.count}` : 'No matches' : '')}</span>
    <button type="button" disabled={!result.count} onClick={()=>void jump('previous')}>Previous</button>
    <button type="button" disabled={!result.count} onClick={()=>void jump('next')}>Next</button>
    <button type="button" onClick={onClose}>Close</button>
  </form>;
}
