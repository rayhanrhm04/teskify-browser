import { browser } from './browser-api';

const rounds = 8;
const tabsPerRound = 5;
const fixture = 'http://127.0.0.1:4317/benchmark';
const pause = (ms: number) => new Promise(resolve => setTimeout(resolve,ms));

async function waitFor(check: () => Promise<boolean>, timeoutMs: number) {
  const deadline = performance.now() + timeoutMs;
  while (performance.now() < deadline) {
    if (await check()) return;
    await pause(100);
  }
  throw new Error('Timed out waiting for the benchmark checkpoint');
}

export async function runResourceChecks() {
  const open = new Set<string>();
  let sequence = 0;
  let closed = 0;
  let listenersRemoved = 0;
  let destroyed = 0;
  let failure: string | null = null;

  async function checkpoint(stage: string, cycle: number) {
    const marker = String(++sequence);
    await browser('resource-sample',{stage,cycle,marker});
    await waitFor(async () => (await browser('resource-ack')) === marker,45000);
  }

  async function openTab(index: number) {
    const url = fixture+'?run='+index;
    const id = await browser('open',{url});
    open.add(id);
    await waitFor(async () => {
      const page = await browser('page',{id});
      return page.url === url && !page.loading && page.title === 'Resource fixture';
    },10000);
  }

  async function closeTabs() {
    for (const id of Array.from(open).reverse()) {
      const result = await browser('close',{id});
      open.delete(id);
      if (!result.closed || !result.stateReleased || !result.nativeWindowDestroyed ||
          result.listenerCount < 9 || result.listenerCount !== result.listenersRemoved) {
        throw new Error('Tab cleanup failed: '+JSON.stringify(result));
      }
      let removed = false;
      try { await browser('page',{id}); } catch { removed = true; }
      if (!removed) throw new Error('Closed tab still responds');
      closed++;
      listenersRemoved += result.listenersRemoved;
      destroyed++;
    }
  }

  try {
    await browser('layout',{x:0,y:48,width:960,height:620});
    await checkpoint('idle',0);
    await openTab(0);
    await checkpoint('one-tab',0);
    for (let i=1;i<tabsPerRound;i++) await openTab(i);
    await checkpoint('five-tabs',0);
    await closeTabs();
    await pause(1500);
    await checkpoint('settled',0);
    for (let cycle=1;cycle<=rounds;cycle++) {
      for (let i=0;i<tabsPerRound;i++) await openTab(cycle*tabsPerRound+i);
      await checkpoint('five-tabs',cycle);
      await closeTabs();
      await pause(1500);
      await checkpoint('settled',cycle);
    }
  } catch (err) {
    failure = String(err);
  } finally {
    for (const id of open) {
      try { await browser('close',{id}); } catch { /* Shutdown closes any remaining test pages. */ }
    }
  }

  await browser('resource-result',{passed:!failure,closed,listenersRemoved,destroyed,rounds,tabsPerRound,error:failure});
  await waitFor(async () => (await browser('resource-ack')) === 'shutdown',45000);
  await browser('window-action',{operation:'close'});
}
