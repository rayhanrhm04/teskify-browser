import { browser, resolveAddress, type InspectorEvent } from './browser-api';
import { requestsFrom } from './inspector-network';
import { probe, until } from './phase-zero';

const origin = 'http://127.0.0.1:4317';
const first = `${origin}/?tab=A`;
const second = `${origin}/?tab=B`;
type QaFixtureReply = {
  cache:{hit:number}|null; worker:string; document:number;
  agent:{nav:string;server:{ua:string;hints:boolean}};
};
async function qaFixture<K extends keyof QaFixtureReply>(id:string,operation:K) {
  return await probe('qa-fixture',{id,operation}) as QaFixtureReply[K];
}

export async function runProductivityChecks(mode:'productivity'|'private') {
  const results:Record<string,unknown> = {mode};
  const errors:Record<string,string> = {};
  async function check(name:string, task:()=>Promise<boolean>) {
    try { results[name] = await task(); if (!results[name]) errors[name]='Assertion failed'; }
    catch (error) { results[name]=false;errors[name]=String(error); }
  }
  const tabs = () => Array.from(document.querySelectorAll<HTMLButtonElement>('.tab-list [role=tab]'));
  async function button(selector:string) {
    const node=await until(async()=>document.querySelector<HTMLButtonElement>(selector),value=>!!value && !value.disabled);
    node!.click();
  }
  async function load(id:string, title:string) {
    await until(()=>browser('page',{id}),page=>page.title===title && !page.loading);
  }
  async function openStart(url:string) {
    const field=await until(async()=>document.querySelector<HTMLInputElement>('input[aria-label="Search the web"]'),Boolean);
    field!.value=url;
    field!.form!.requestSubmit();
  }
  async function runtimePage(url:string,title:string,profile='personal') {
    const id=await browser('open',{url,profile});
    await load(id,title);
    return id;
  }

  await until(async()=>document.querySelector('.browser-shell'),Boolean);
  if (mode==='private') {
    await check('incognitoControllerAndPrivateLabel',async()=>{
      const id=await runtimePage(`${origin}/profile`,'Clean profile');
      return !!document.querySelector('.private-label') && (await browser('close',{id})).closed;
    });
    await check('storageSharedWithinPrivateSession',async()=>{
      const writer=await runtimePage(`${origin}/profile?set=personal`,'Personal data present');
      const reader=await runtimePage(`${origin}/profile`,'Personal data present');
      await browser('close',{id:reader});await browser('close',{id:writer});
      return true;
    });
    await check('privateHistoryEmpty',async()=>(await browser('history')).length===0);
    await check('privateEvidencePathDenied',async()=>{
      const denied=await Promise.allSettled([browser('capture'),browser('capture-preview'),browser('capture-desktop'),browser('capture-copy',{handle:1}),browser('capture-save',{handle:1})]);
      return denied.every(result=>result.status==='rejected' && String(result.reason).includes('private window'));
    });
  } else {
    await check('settingsSearchAndCategory',async()=>{
      await button('.tools button:last-child');
      const input=await until(async()=>document.querySelector<HTMLInputElement>('[aria-label="Search settings"]'),Boolean);
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value')!.set!.call(input,'notifications');
      input!.dispatchEvent(new Event('input',{bubbles:true}));
      await until(async()=>Array.from(document.querySelectorAll('.settings-nav button'),el=>el.textContent),items=>items.length===1 && items[0]==='Privacy');
      await button('.settings-nav button');
      await until(async()=>document.querySelector('.settings-options h2')?.textContent,value=>value==='Privacy');
      await button('.library-heading button');
      return true;
    });
    await check('reopenAndDuplicateThroughMenu',async()=>{
      await openStart(first);
      await until(async()=>tabs().map(tab=>tab.title),titles=>titles.includes('Fixture A'));
      await button('[aria-label="Browser menu"]');
      await until(async()=>document.querySelector('.browser-menu'),Boolean);
      if (!(await probe('visibility'))) throw new Error('Opening the browser menu hid the active website');
      const choose=async(label:string)=>{
        const item=await until(async()=>Array.from(document.querySelectorAll<HTMLButtonElement>('.browser-menu button')).find(btn=>btn.textContent?.startsWith(label)),btn=>!!btn && !btn.disabled);
        item!.click();
      };
      await choose('Duplicate tab');
      await until(async()=>tabs().map(tab=>tab.title),titles=>titles.filter(title=>title==='Fixture A').length===2);
      await button('.tab.selected button.tab-close');
      await until(async()=>tabs().length,value=>value===1);
      await button('[aria-label="Browser menu"]');
      await choose('Reopen closed tab');
      await until(async()=>tabs().map(tab=>tab.title),titles=>titles.filter(title=>title==='Fixture A').length===2);
      await button('.tab.selected button.tab-close');
      await until(async()=>tabs().length,value=>value===1);
      await button('.tab.selected button.tab-close');
      await until(async()=>document.querySelector('.start-search'),Boolean);
      return true;
    });
    await check('inspectorBoundedDeltasAndIndependentClear',async()=>{
      const a=await runtimePage(first+'&burst=1','Fixture A');
      const b=await runtimePage(second,'Fixture B');
      try {
        const firstBatch=await until(()=>browser('inspector-batch',{id:a}),batch=>batch.console.dropped>0 && batch.network.entries.some(row=>row.fixture==='A'));
        const other=await until(()=>browser('inspector-batch',{id:b}),batch=>batch.network.entries.some(row=>row.fixture==='B'));
        const cursors={network:{generation:firstBatch.network.generation,after:firstBatch.network.next},console:{generation:firstBatch.console.generation,after:firstBatch.console.next}};
        const next=await browser('inspector-batch',{id:a,cursors});
        if (firstBatch.console.entries.length!==32 || !firstBatch.console.more || next.console.next<=firstBatch.console.next || next.console.reset || other.network.entries.some(row=>row.fixture==='A')) return false;
        await browser('clear-events',{id:a,domain:'network'});
        const cleared=await browser('inspector-batch',{id:a,cursors});
        return cleared.network.reset && !cleared.console.reset && cleared.console.entries.length>0;
      } finally {await browser('close',{id:a});await browser('close',{id:b});}
    });
    await check('qaNetworkDetailsAndConsoleCapture',async()=>{
      async function network(id:string) {
        const entries:InspectorEvent[]=[];
        let batch=(await browser('inspector-batch',{id})).network;
        while (true) {
          entries.push(...batch.entries);
          if (!batch.more) return entries;
          batch=(await browser('inspector-batch',{id,cursors:{network:{generation:batch.generation,after:batch.next}}})).network;
          if (batch.reset) return [];
        }
      }
      function require(value:unknown, message:string) {
        if (!value) throw new Error(message);
      }
      async function denied(id:string,key:number) {
        try { await browser('inspector-preview',{id,key,kind:'response'});return false; }
        catch { return true; }
      }
      const a=await runtimePage(first+'&qa=1','Fixture A');
      try {
        const events=await until(()=>network(a),entries=>{
          const rows=requestsFrom(entries);
          return rows.some(row=>row.path==='/slow' && row.failure) &&
            rows.some(row=>row.path==='/qa-end' && row.finished) &&
            rows.some(row=>row.path==='/qa-echo' && row.finished);
        });
        const rows=requestsFrom(events);
        const row=(path:string)=>rows.find(row=>row.path===path)!;
        const original=row('/qa-redirect'), hop=row('/qa-hop'), end=row('/qa-end'), echo=row('/qa-echo');
        require(original.status===302 && hop.status===302 && end.status===200 && new Set([original.key,hop.key,end.key]).size===3,'Redirect hops were merged');
        require((end.finished!-end.started!)*1000>=90 && end.bytes!>0,'Delayed request lacks valid waterfall timing or size');
        require(row('/qa-missing').status===404 && row('/qa-fault').status===500 && !!row('/failure').failure && !!row('/slow').failure,'HTTP and transport failures were not isolated');
        require(echo.method==='POST' && echo.requestHeaders?.some(header=>header.name==='authorization' && header.value==='[redacted]'),'Request header missing or unmasked');
        require(echo.responseHeaders?.some(header=>header.name==='set-cookie' && header.value==='[redacted]'),'Response cookie header missing or unmasked');
        require(!JSON.stringify(events).includes('fixture-hidden'),'Sensitive fixture values entered the event feed');
        const payload=await browser('inspector-preview',{id:a,key:echo.key,kind:'payload'});
        const response=await browser('inspector-preview',{id:a,key:echo.key,kind:'response'});
        require(payload.text.includes('fixture submitted') && payload.text.includes('[redacted]') && response.text.includes('fixture accepted') &&
          response.text.includes('[redacted]') && !JSON.stringify([payload,response]).includes('fixture-hidden'),'Preview redaction or decoding failed');
        require(await denied(a,original.key) && await denied(a,row('/qa-binary').key) && await denied(a,row('/qa-large').key),'Unsafe or stale response was served');
        const before=await until(()=>browser('inspector-batch',{id:a}),batch=>batch.console.entries.some(event=>!!event.stack?.length && event.level==='error'));
        for (const level of ['log','info','warning','error','debug']) {
          require(before.console.entries.some(event=>event.level===level && event.message?.includes('qa-'+level+'-A')),'Missing console level '+level);
        }
        require(!JSON.stringify(before.console).includes('fixture-hidden'),'Sensitive console value entered IPC');
        const b=await runtimePage(second,'Fixture B');
        try {
          require(await denied(a,echo.key),'Inactive tab preview succeeded');
          const other=await until(()=>browser('inspector-batch',{id:b}),batch=>batch.console.entries.some(event=>event.message?.includes('teskify-console-B')));
          require(!other.console.entries.some(event=>event.message?.includes('qa-info-A')) && !other.network.entries.some(event=>event.path==='/qa-echo'),'Inspector lanes crossed tab boundaries');
        } finally {await browser('close',{id:b});}
        await browser('switch',{id:a});
        await browser('inspector-preserve',{id:a,domain:'network',enabled:true});
        await browser('navigate',{id:a,url:second});
        await load(a,'Fixture B');
        const after=await until(()=>browser('inspector-batch',{id:a}),batch=>batch.console.entries.some(event=>event.message?.includes('teskify-console-B')));
        require(after.preserve.network && !after.preserve.console && after.network.generation===before.network.generation &&
          after.console.generation>before.console.generation && !after.console.entries.some(event=>event.message?.includes('qa-info-A')),'Preserve is not independent across navigation');
        await browser('clear-events',{id:a,domain:'console'});
        const cleared=await browser('inspector-batch',{id:a});
        require(cleared.network.generation===after.network.generation && cleared.console.generation>after.console.generation,'Console clear touched Network');
        await browser('clear-events',{id:a,domain:'network'});
        require(await denied(a,echo.key),'Cleared request still served a response');
        return true;
      } finally {await browser('close',{id:a});}
    });
    await check('qaLateRedirectAfterClear',async()=>{
      const id=await runtimePage(first+'&qa-clear=1','Fixture A');
      try {
        await until(()=>browser('inspector-batch',{id}),batch=>batch.network.entries.some(event=>
          event.event==='Network.requestWillBeSent' && event.path==='/qa-delayed-redirect'));
        await browser('clear-events',{id,domain:'network'});
        const done=await until(()=>browser('inspector-batch',{id}),batch=>batch.console.entries.some(event=>event.message==='qa-clear-finished'));
        return !done.network.entries.some(event=>event.path==='/qa-delayed-redirect' || event.path==='/qa-end');
      } finally {await browser('close',{id});}
    });
    const toolUrl=origin+'/qa-tools';
    await browser('surface',{covered:false});
    const tester={enabled:true,disableCache:true,bypassWorker:true,blockedOrigins:[] as string[]};
    await check('qaResponsiveDimensionsScaleTouchAndReset',async()=>{
      const id=await runtimePage(toolUrl+'?responsive=1','QA tools fixture');
      try {
        const initial=await probe('measure',{id});
        const device={width:390,height:680,dpr:2,touch:true,scale:0.55};
        await browser('qa-responsive',{id,device});
        const phone=await until(()=>probe('measure',{id}),value=>value?.width===390 && value.height===680 && value.dpr===2);
        await probe('qa-fixture',{id,operation:'scaled-click'});
        await load(id,'QA target clicked');
        await browser('qa-responsive',{id,device:{...device,width:680,height:390,scale:0.7}});
        const landscape=await until(()=>probe('measure',{id}),value=>value?.width===680 && value.height===390 && value.landscape);
        await browser('qa-responsive',{id,device:null});
        const restored=await until(()=>probe('measure',{id}),value=>value?.width===initial.width && value.height===initial.height && value.dpr===initial.dpr);
        results.qaResponsiveMeasurements={initial,phone,landscape,restored};
        return phone.touch===1 && phone.screenWidth===390 && landscape.screenWidth===680 && restored.touch===initial.touch;
      } finally {await browser('close',{id});}
    });
    await check('qaTesterIsolationCachePrivacyAndHardReload',async()=>{
      const a=await runtimePage(toolUrl+'?mode=a','QA tools fixture');
      const b=await runtimePage(toolUrl+'?mode=b','QA tools fixture');
      function assert(value:unknown,message:string): asserts value { if (!value) throw new Error(message); }
      try {
        await browser('switch',{id:a});
        assert(await qaFixture(a,'worker')==='worker','Fixture service worker did not control the page');
        const first=await qaFixture(a,'cache');
        assert(first && (await qaFixture(a,'cache'))?.hit===first.hit,'Default cache was not reused');
        await browser('qa-tester',{id:a,tester});
        assert(await qaFixture(a,'worker')==='server','Service worker bypass did not reach the server');
        const next=await qaFixture(a,'cache');
        assert(next && next.hit>first.hit && ((await qaFixture(a,'cache'))?.hit ?? 0)>next.hit,'Disabling cache did not reach the server');
        await browser('qa-tester',{id:a,tester:{...tester,blockedOrigins:[origin]}});
        assert((await qaFixture(a,'cache'))==null,'Blocked origin was fetched');
        await browser('switch',{id:b});
        assert(!(await browser('qa-state',{id:b})).tester.enabled && !!(await qaFixture(b,'cache')),'Tester settings changed the peer tab');
        assert(!(await browser('sleep-tab',{id:a})).changed && !(await browser('unload-tab',{id:a})).changed,'Tester tab was suspended or unloaded');
        await browser('switch',{id:a});
        await browser('qa-tester',{id:a,tester:{...tester,enabled:false}});
        assert((await browser('qa-state',{id:a})).tester.enabled===false && await qaFixture(a,'worker')==='worker','Disabling Tester Mode did not restore the worker');
        const restored=await qaFixture(a,'cache');
        assert(restored && (await qaFixture(a,'cache'))?.hit===restored.hit,'Disabling Tester Mode did not restore caching');
        const documentRun=await qaFixture(a,'document');
        await browser('qa-hard-reload',{id:a});
        await until(()=>qaFixture(a,'document'),count=>count>documentRun);
        await browser('switch',{id:b});
        await browser('protect-tab',{id:a,protected:true});
        assert(!(await browser('sleep-tab',{id:a})).changed,'Independent manual protection was not preserved');
        await browser('protect-tab',{id:a,protected:false});
        assert((await browser('sleep-tab',{id:a})).changed,'Disabling Tester Mode left its protection enabled');
        return true;
      } finally {await browser('close',{id:a});await browser('close',{id:b});}
    });
    await check('qaCookieScopeUserAgentAndEnvironment',async()=>{
      const url=toolUrl+'?seed=1';
      const a=await runtimePage(url,'QA tools fixture');
      const b=await runtimePage(toolUrl+'?work=1','QA tools fixture','work');
      function assert(value:unknown,message:string) { if (!value) throw new Error(message); }
      try {
        const other=await browser('qa-cookies',{id:b,profile:'work',url:toolUrl,operation:'list'});
        assert(other.rows?.every(row=>row.name!=='qa_scope'),'Cookie crossed profiles');
        await browser('switch',{id:a});
        const scope={id:a,profile:'personal',url};
        const list=await browser('qa-cookies',{...scope,operation:'list'});
        const row=list.rows?.find(item=>item.name==='qa_scope' && item.path==='/qa-tools');
        assert(list.rows?.filter(item=>item.name==='qa_scope').length===2 && row?.httpOnly && row.sameSite==='Strict','Distinct cookie paths and attributes missing');
        assert(!JSON.stringify(list).includes('fixture-narrow'),'Cookie value entered list data');
        const key={name:row!.name,domain:row!.domain,path:row!.path};
        const target={...scope,key,epoch:list.epoch};
        assert((await browser('qa-cookies',{...target,operation:'reveal'})).value==='fixture-narrow','Wrong cookie revealed');
        await browser('qa-cookies',{...target,operation:'edit',value:'fixture-edited'});
        assert((await browser('qa-cookies',{...target,operation:'reveal'})).value==='fixture-edited','Cookie edit did not persist');
        await browser('qa-cookies',{...target,operation:'delete',confirmed:true});
        const after=await browser('qa-cookies',{...scope,operation:'list'});
        assert(after.rows?.filter(item=>item.name==='qa_scope').map(item=>item.path).join(',')==='/','Scoped delete removed the sibling cookie');
        const before=await qaFixture(a,'agent');
        const override='Teskify-fixture/2H';
        await browser('qa-user-agent',{id:a,userAgent:override});
        const agent=await qaFixture(a,'agent');
        const peer=await qaFixture(b,'agent');
        assert(agent.nav===override && agent.server.ua===override && peer.nav===before.nav,'User-Agent override was not isolated');
        await browser('qa-user-agent',{id:a,userAgent:''});
        const restored=await qaFixture(a,'agent');
        assert(restored.nav===before.nav && restored.server.ua===before.server.ua,'User-Agent reset did not restore WebView2 defaults');
        results.qaUserAgentHints={before:before.server.hints,during:agent.server.hints,restored:restored.server.hints};
        await browser('qa-save-environment',{profile:'personal',name:'production',url:toolUrl});
        assert((await browser('qa-environments',{profile:'personal'})).production===toolUrl,'Environment URL did not persist');
        assert(!(await browser('qa-environments',{profile:'work'})).production,'Environment crossed profiles');
        let denied=false;
        try {await browser('qa-open-environment',{id:a,profile:'personal',name:'production'});} catch {denied=true;}
        assert(denied,'Production navigated without confirmation');
        await browser('qa-open-environment',{id:a,profile:'personal',name:'production',confirmUrl:toolUrl});
        await until(()=>browser('page',{id:a}),page=>page.url===toolUrl && !page.loading && page.epoch!==list.epoch);
        denied=false;
        try {await browser('qa-cookies',{...target,operation:'reveal'});} catch {denied=true;}
        return denied;
      } finally {
        await browser('qa-save-environment',{profile:'personal',name:'production',url:''});
        await browser('close',{id:a});await browser('close',{id:b});
      }
    });
    await browser('surface',{covered:true});
    await check('inspectorDockAndPerTabSelection',async()=>{
      await openStart(first);
      await until(async()=>tabs().map(tab=>tab.title),titles=>titles.includes('Fixture A'));
      const full=await browser('placement');
      await button('[aria-label="Inspector"]');
      const original=await until(()=>browser('placement'),value=>value.height<full.height);
      const splitter=await until(async()=>document.querySelector<HTMLElement>('[aria-label="Resize Inspector"]'),Boolean);
      splitter!.dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowUp',bubbles:true}));
      const resized=await until(()=>browser('placement'),value=>value.height<original.height);
      await button('[aria-label="Collapse Inspector"]');
      await until(()=>browser('placement'),value=>value.height>original.height);
      await button('[aria-label="Expand Inspector"]');
      await until(()=>browser('placement'),value=>value.height===resized.height);
      await until(async()=>document.querySelector('.request-waterfall span'),Boolean);
      const console=await until(async()=>Array.from(document.querySelectorAll<HTMLButtonElement>('.inspector-head [role=tab]')).find(item=>item.textContent?.startsWith('Console')),Boolean);
      console!.click();
      await until(async()=>document.querySelector('.console-messages')?.textContent,text=>!!text?.includes('teskify-console-A'));
      const search=document.querySelector<HTMLInputElement>('[aria-label="Filter console"]')!;
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value')!.set!.call(search,'teskify-console-A');
      search.dispatchEvent(new Event('input',{bubbles:true}));
      await until(async()=>document.querySelector('.console-messages')?.textContent,text=>!!text?.includes('teskify-console-A') && !text.includes('teskify-exception-A'));
      await button('[aria-label="New tab"]');
      await openStart(second);
      await until(async()=>tabs().map(tab=>tab.title),titles=>titles.includes('Fixture B'));
      if (!document.querySelector('.inspector-head [aria-selected=true]')?.textContent?.startsWith('Network')) return false;
      tabs().find(tab=>tab.title==='Fixture A')!.click();
      await until(async()=>document.querySelector('.console-messages')?.textContent,text=>!!text?.includes('teskify-console-A') && !text.includes('teskify-console-B'));
      await button('[aria-label="Close inspector"]');
      await button('.tab.selected .tab-close');
      await until(async()=>tabs().length,count=>count===1);
      await button('.tab.selected .tab-close');
      await until(async()=>document.querySelector('.start-search'),Boolean);
      return true;
    });
    await check('customSearchValidatedAndEncoded',async()=>{
      const template='https://example.com/?q={searchTerms}';
      await browser('save-settings',{searchEngine:'custom',customSearch:template});
      let rejected=false;
      try {await browser('save-settings',{searchEngine:'custom',customSearch:'file:///{searchTerms}'});} catch {rejected=true;}
      const saved=await browser('settings');
      const query=new URL(resolveAddress('é & #','custom',saved.customSearch ?? '')!).searchParams.get('q');
      await browser('reset-preferences');
      return rejected && saved.searchEngine==='custom' && query==='é & #';
    });
    await check('realResourceCounters',async()=>{
      const id=await runtimePage(`${origin}/benchmark`,'Resource fixture');
      const before=await browser('resource-usage');
      try {
        const after=await until(async()=>{
          await new Promise(resolve=>setTimeout(resolve,350));
          return browser('resource-usage');
        },usage=>usage.cpu!==null && usage.cpu>0);
        results.resources=after;
        return before.processes>1 && after.privateBytes>0 && after.workingBytes>0;
      } finally {await browser('close',{id});}
    });
    await check('protectSleepResumeAndUnload',async()=>{
      const a=await runtimePage(first,'Fixture A');
      const b=await runtimePage(second,'Fixture B');
      try {
        await browser('protect-tab',{id:a,protected:true});
        const protectedResult=await browser('sleep-tab',{id:a});
        await browser('protect-tab',{id:a,protected:false});
        const except=await browser('sleep-tab',{id:a,exceptions:[origin]});
        const active=await browser('sleep-tab',{id:b});
        let slowCompleted=false;
        const slow=browser('sleep-tab',{id:a,testSlowSleep:true}).finally(()=>{slowCompleted=true;});
        await new Promise(resolve=>setTimeout(resolve,75));
        await browser('switch',{id:a});
        const switchedBeforeSleep= !slowCompleted && (await browser('page',{id:a})).title==='Fixture A';
        const interrupted=await slow;
        await browser('switch',{id:b});
        const slept=await browser('sleep-tab',{id:a});
        await browser('switch',{id:a});
        await load(a,'Fixture A');
        await browser('switch',{id:b});
        const unloaded=await browser('unload-tab',{id:a});
        return !protectedResult.changed && !except.changed && !active.changed && switchedBeforeSleep &&
          !interrupted.changed && slept.changed && unloaded.changed;
      } finally {for (const id of [a,b]) {try {await browser('close',{id});} catch {}}}
    });
    await check('profileAndOriginDataClearing',async()=>{
      const work=await runtimePage(`${origin}/profile?set=personal`,'Personal data present','work');
      const id=await runtimePage(`${origin}/profile?set=personal`,'Personal data present');
      try {
        let mismatch=false;
        try {await browser('clear-site',{id,origin:'https://elsewhere.example'});} catch {mismatch=true;}
        await browser('clear-site',{id,origin});
        await browser('navigate',{id,url:`${origin}/profile`});
        await load(id,'Partial leak');
        await browser('clear-profile-data',{id,kind:'combined'});
        await browser('reload',{id});
        await load(id,'Clean profile');
        await browser('switch',{id:work});
        await browser('navigate',{id:work,url:`${origin}/profile`});
        await load(work,'Personal data present');
        await browser('clear-history',{profile:'personal'});
        return mismatch && (await browser('history')).length===0 && (await browser('history',{profile:'work'})).length>0;
      } finally {await browser('close',{id});await browser('close',{id:work});}
    });
    await check('permissionWriteAndReset',async()=>{
      const id=await runtimePage(first,'Fixture A');
      try {
        await browser('site-permission',{id,origin,kind:'notifications',state:'block'});
        const blocked=await browser('site-permission',{id,origin,kind:'notifications'});
        await browser('site-permission',{id,origin,kind:'notifications',state:'reset'});
        const reset=await browser('site-permission',{id,origin,kind:'notifications'});
        return blocked?.state==='block' && reset?.state==='reset';
      } finally {await browser('close',{id});}
    });
    await check('zoomAndPdf',async()=>{
      const id=await runtimePage(first,'Fixture A');
      try {
        const before=await probe('measure',{id});
        await browser('zoom',{id,factor:1.5});
        await until(()=>probe('measure',{id}),value=>value.width<before.width);
        await browser('zoom',{id,factor:1});
        await until(()=>probe('measure',{id}),value=>value.width===before.width);
        return !!(await browser('save-pdf',{id}))?.file;
      } finally {await browser('close',{id});}
    });
    await check('nativeFindAndFullscreen',async()=>{
      const id=await runtimePage(first,'Fixture A');
      try {
        await browser('find',{id,operation:'search',text:'fixture A'});
        await until(()=>browser('find',{id,operation:'status'}),value=>value.count===1);
        await browser('window-action',{operation:'fullscreen'});
        await until(()=>browser('window-action',{operation:'fullscreen-state'}),value=>value===true);
        await browser('window-action',{operation:'exit-fullscreen'});
        await until(()=>browser('window-action',{operation:'fullscreen-state'}),value=>value===false);
        return true;
      } finally {await browser('close',{id});}
    });
    await check('downloadProgressCancelAndComplete',async()=>{
      const id=await runtimePage(first,'Fixture A');
      try {
        await browser('navigate',{id,url:`${origin}/download-fixture?slow=1`});
        const running=await until(()=>browser('downloads'),items=>items.some(item=>item.state==='downloading' && item.received>0));
        const download=running.find(item=>item.state==='downloading')!;
        await browser('cancel-download',{downloadId:download.id});
        await until(()=>browser('downloads'),items=>items.some(item=>item.id===download.id && item.state==='cancelled'));
        await browser('navigate',{id,url:`${origin}/download-fixture`});
        await until(()=>browser('downloads'),items=>items.some(item=>item.state==='completed' && item.received===8192));
        return (await browser('downloads',{profile:'work'})).length===0;
      } finally {await browser('close',{id});}
    });
    await check('bookmarkAndHistoryImport',async()=>{
      const bookmarks=await browser('preview-import',{kind:'bookmarks'});
      const imported=await browser('commit-import');
      const history=await browser('preview-import',{kind:'history'});
      const visits=await browser('commit-import');
      const saved=await browser('export-bookmarks');
      return bookmarks?.ready===1 && bookmarks.skipped===1 && imported.imported===1 && history?.ready===1 && visits.imported===1 && !!saved?.file;
    });
    await check('runtimeAbout',async()=>{const about=await browser('about');results.runtime=about.runtime;return !!about.version && !!about.runtime;});
    await check('structuredBugReportCreateAndReopen',async()=>{
      await button('[aria-label="Browser menu"]');
      const menuItem=await until(async()=>Array.from(document.querySelectorAll<HTMLButtonElement>('.browser-menu button')).find(node=>node.textContent==='Bug reports'),Boolean);
      menuItem!.click();
      await button('.bug-toolbar .bug-primary');
      const summary=await until(async()=>document.querySelector<HTMLInputElement>('.bug-editor input'),Boolean);
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value')!.set!.call(summary,'Fixture QA issue');
      summary!.dispatchEvent(new Event('input',{bubbles:true}));
      await until(async()=>summary!.value,value=>value==='Fixture QA issue');
      await button('.bug-editor button[type="submit"]');
      await until(async()=>document.querySelector('.bug-content h2')?.textContent,value=>value==='Fixture QA issue');
      await button('.library-heading button');
      await button('[aria-label="Browser menu"]');
      const reopen=await until(async()=>Array.from(document.querySelectorAll<HTMLButtonElement>('.browser-menu button')).find(node=>node.textContent==='Bug reports'),Boolean);
      reopen!.click();
      await button('.bug-list li button');
      await until(async()=>document.querySelector('.bug-content h2')?.textContent,value=>value==='Fixture QA issue');
      const work=await browser('bug-reports',{profile:'work'});
      await button('.library-heading button');
      return work.rows.length===0;
    });
    await check('structuredReportEvidenceAndAttachmentLifecycle',async()=>{
      await browser('surface',{covered:false});
      const id=await runtimePage(first+'&qa=1&repeat=1','Fixture A');
      try {
        await until(()=>browser('prepare-report-evidence',{id,profile:'personal',screenshot:false}),draft=>
          draft.entries.some(row=>row.kind==='network' && row.label.includes('500')) &&
          draft.entries.some(row=>row.kind==='console' && row.label.includes('current is not defined')));
        const draft=await browser('prepare-report-evidence',{id,profile:'personal',screenshot:true});
        const network=draft.entries.find(item=>item.kind==='network' && item.label.includes('500'));
        const console=draft.entries.filter(item=>item.kind==='console' && item.label.includes('current is not defined'));
        if (!network || console.length!==1 || console[0].occurrences!==5 || !console[0].source ||
            !draft.entries.some(item=>item.label.includes("Unexpected token '}'")) ||
            !draft.entries.some(item=>item.label==='[redacted]') || !draft.screenshot?.startsWith('data:image/png;base64,') ||
            !draft.context.width || !draft.context.height || draft.context.url?.includes('?') ||
            JSON.stringify(draft.entries).includes('fixture-hidden')) throw new Error('Evidence is unavailable or unsafe');
        const fields={title:'Fixture with QA evidence',description:'=2+3\r<script>fixture</script>',steps:'',expected:'',actual:'',status:'Open',priority:'Medium',severity:'Major'};
        const save={fields,evidenceToken:draft.token,selectedEvidence:[network.key,console[0].key],includeScreenshot:true};
        const attempt=await browser('save-structured-report',{...save,profile:'work'}).then(()=>true,()=>false);
        if (attempt) throw new Error('Wrong profile accepted evidence');
        const saved=await browser('save-structured-report',save);
        const reopened=await browser('bug-report',{reportId:saved.id});
        const screenshot=reopened.evidence.find(item=>item.kind==='screenshot');
        if (reopened.evidence.length!==3 || !screenshot || reopened.context?.url!==draft.context.url ||
            !reopened.evidence.some(item=>item.label.includes('Occurrences: 5') && item.label.includes('Source:'))) {
          throw new Error('Evidence did not reopen with grouped Console details');
        }
        const image=await browser('report-attachment',{reportId:saved.id,evidenceId:screenshot.key});
        if (image.src!==draft.screenshot) throw new Error('The saved PNG differs from the reviewed image');
        for (const format of ['xlsx','json','md'] as const) {
          const output=await browser('export-bug-report',{reportId:saved.id,format,includeScreenshot:true});
          if (!output?.file.endsWith('.'+format) || (format==='md' && !output.attachment?.endsWith('.png'))) {
            throw new Error('Report export failed for '+format);
          }
        }
        const note=await browser('export-quick-note',{id,title:'Fixture quick note',notes:'Local export',format:'md'});
        if (!note?.file.endsWith('.md')) throw new Error('Quick note export failed');
        const other=await browser('save-structured-report',{profile:'work',fields:{...fields,title:'Work-only report'}});
        let bundle;
        try {
          bundle=await browser('export-bug-reports',{profile:'personal',format:'html',includeScreenshots:true});
        } finally {
          await browser('delete-bug-report',{profile:'work',reportId:other.id,revision:other.revision});
        }
        if (!bundle?.file.endsWith('.zip') || bundle.count!==2) throw new Error('Offline HTML bundle export failed');
        const wrongProfile=await browser('open-report-html',{profile:'work'}).then(()=>true,()=>false);
        const opened=await browser('open-report-html',{profile:'personal'});
        if (wrongProfile || !opened.file.endsWith('index.html')) throw new Error('Offline HTML preview scope failed');
        results.openedReportHtml=opened.file;
        results.exportFixtureReportId=saved.id;
        const updated=await browser('save-structured-report',{reportId:saved.id,revision:saved.revision,fields,removeEvidence:[screenshot.key]});
        const removed=await browser('report-attachment',{reportId:saved.id,evidenceId:screenshot.key}).then(()=>false,()=>true);
        const stale=await browser('save-structured-report',save).then(()=>false,()=>true);
        return removed && stale && updated.evidence.length===2;
      } finally {await browser('close',{id});}
    });
    await check('bulkReportExportAndDelete',async()=>{
      function assert(value:unknown,message:string) { if (!value) throw new Error(message); }
      const fields={title:'Work-only report',description:'',steps:'',expected:'',actual:'',status:'Open',priority:'Medium',severity:'Major'};
      const empty=await browser('export-bug-reports',{profile:'work',format:'json'}).then(()=>false,()=>true);
      const work=await browser('save-structured-report',{profile:'work',fields});
      const personal=(await browser('bug-reports',{profile:'personal'})).rows;
      assert(empty && personal.length===2,'Unexpected reports before bulk export');
      await button('[aria-label="Browser menu"]');
      const menuItem=await until(async()=>Array.from(document.querySelectorAll<HTMLButtonElement>('.browser-menu button')).find(node=>node.textContent==='Bug reports'),Boolean);
      menuItem!.click();
      await button('.bug-export button[type="submit"]');
      await until(async()=>document.querySelector('.bug-toolbar [role="status"]')?.textContent,value=>value==='2 reports exported.');
      for (const format of ['json','md'] as const) {
        const exported=await browser('export-bug-reports',{profile:'personal',format});
        assert(exported?.count===2 && exported.file.endsWith('.'+format),'Bulk export failed for '+format);
      }
      const remove=personal[0];
      await button('.bug-list li:first-child button');
      await until(async()=>document.querySelector('.bug-content h2')?.textContent,value=>value===remove.title);
      await button('.bug-section-heading .bug-delete');
      await button('.bug-delete-confirm button:first-child');
      assert((await browser('bug-report',{reportId:remove.id})).id===remove.id,'Cancel deleted a report');
      await button('.bug-section-heading .bug-delete');
      await button('.bug-delete-confirm .bug-delete');
      await until(async()=>document.querySelector('.bug-toolbar [role="status"]')?.textContent,value=>value===`BUG-${remove.id} deleted.`);
      const remaining=await browser('bug-reports',{profile:'personal'});
      const workAfter=await browser('bug-report',{profile:'work',reportId:work.id});
      const deleted=await browser('bug-report',{profile:'personal',reportId:remove.id}).then(()=>false,()=>true);
      await button('.library-heading button');
      return deleted && remaining.rows.length===1 && remaining.rows[0].id===personal[1].id && workAfter.fields.title===fields.title;
    });
  }
  results.passed=Object.keys(errors).length===0;
  results.errors=errors;
  await probe('phase15-report',results);
}
