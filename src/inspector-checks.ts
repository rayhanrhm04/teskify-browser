import { browser } from './browser-api';
import { probe, until } from './phase-zero';

function waitForRender(test:()=>boolean, timeout:number) {
  return new Promise<void>((resolve,reject)=>{
    const observer=new MutationObserver(check);
    const deadline=setTimeout(()=>{observer.disconnect();reject(new Error('Inspector render timed out'));},timeout);
    function check() {
      if (!test()) return;
      clearTimeout(deadline);
      observer.disconnect();
      resolve();
    }
    observer.observe(document.body,{childList:true,subtree:true,characterData:true});
    check();
  });
}

export async function runInspectorChecks() {
  const report:Record<string,unknown>={mode:'inspector'};
  const samples=new Map<number,number>();
  const pageUrl='http://127.0.0.1:4317/qa-perf';
  const codes=()=>Array.from(document.querySelectorAll('.console-entry > code'),node=>node.textContent ?? '');
  const require=(name:string,condition:unknown)=>{
    report[name]=!!condition;
    if (!condition) throw new Error(name);
  };
  try {
    const start=await until(async()=>document.querySelector<HTMLInputElement>('[aria-label="Search the web"]'),Boolean);
    start!.value=pageUrl;
    start!.form!.requestSubmit();
    await until(()=>browser('page').catch(()=>null),page=>page?.url===pageUrl && !page.loading);
    report.closedInspector=await browser('resource-usage');
    document.querySelector<HTMLButtonElement>('button[aria-label="Inspector"]')!.click();
    const consoleTab=await until(async()=>Array.from(document.querySelectorAll<HTMLButtonElement>('.inspector [role=tab]'))
      .find(tab=>tab.textContent?.startsWith('Console')),Boolean);
    consoleTab!.click();
    await until(async()=>document.querySelector('.console-messages'),Boolean);
    await browser('clear-events',{domain:'console'});
    const steady=waitForRender(()=>{
      for (const code of codes()) {
        const marker=/^qa-perf-steady (\d+) (\d+)$/.exec(code);
        if (marker && !samples.has(Number(marker[1]))) samples.set(Number(marker[1]),Date.now()-Number(marker[2]));
      }
      return samples.size===16;
    },14000);
    await probe('inspector-fixture-load',{operation:'steady'});
    await steady;
    report.openInspector=await browser('resource-usage');
    const sorted=Array.from(samples.values()).sort((a,b)=>a-b);
    const p95=sorted[Math.ceil(sorted.length*.95)-1];
    report.steady={count:sorted.length,p95Ms:p95,samplesMs:sorted};
    require('steadyRenderWithinBudget',sorted[0]>=0 && p95<=500);

    const rendered=waitForRender(()=>codes().includes('qa-perf-complete 1000 10000'),35000);
    await probe('inspector-fixture-load',{operation:'burst'});
    await rendered;
    const bounded=await browser('inspector-batch');
    report.dropped={network:bounded.network.dropped,console:bounded.console.dropped};
    require('burstBoundedAndRecovered',bounded.network.dropped>0 && bounded.console.dropped>0 &&
      bounded.network.entries.length<=32 && bounded.console.entries.length<=32 && codes().length<=128);

    const filter=document.querySelector<HTMLInputElement>('input[aria-label="Filter console"]')!;
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value')!.set!.call(filter,'qa-perf-complete');
    filter.dispatchEvent(new Event('input',{bubbles:true}));
    await waitForRender(()=>codes().length===1 && codes()[0]==='qa-perf-complete 1000 10000',5000);
    report.filteredInspector=await browser('resource-usage');
    require('consoleFilterResponsiveAfterBurst',true);
    require('pageRemainsLive',(await browser('page')).url===pageUrl && await probe('visibility'));
    report.passed=true;
  } catch (error) {
    report.passed=false;
    report.error=String(error);
    report.steadySamplesSeen=samples.size;
    report.visibleMessages=codes().slice(-5);
    const observed=await browser('inspector-batch').catch(()=>null);
    report.latestBatch=observed?.console.entries.slice(-5).map(item=>item.message);
  }
  await probe('report',report);
}
