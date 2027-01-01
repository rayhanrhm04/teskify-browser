import { browser } from './browser-api';
import { probe, until } from './phase-zero';

type Fixture = {width:number;height:number;dpr:number;hits:number;unsafe:number;
  scroll:number;text:string;cookie:string;storage:string|null;url:string;load:number;agent:string};

export async function runResponsiveChecks() {
  const report:Record<string,unknown>={mode:'responsive'};
  const fixture = (id:number,operation:string)=>probe('responsive-fixture',{id,operation});
  const read=async(id:number)=>await fixture(id,'read') as Fixture;
  const input=async(label:string)=>await until(async()=>document.querySelector<HTMLInputElement>('input[aria-label="'+label+'"]'),Boolean);
  const button=async(label:string)=>{
    const found=await until(async()=>Array.from(document.querySelectorAll<HTMLButtonElement>('button'))
      .find(node=>!node.disabled && (node.getAttribute('aria-label')===label || node.textContent?.trim()===label)),Boolean);
    found!.click();
  };
  function check(name:string,value:unknown) {
    report[name]=!!value;
    if (!value) throw new Error(name);
  }
  const target='http://127.0.0.1:4319/responsive';
  try {
    const start=await input('Search the web');
    start!.value=target;
    start!.form!.requestSubmit();
    const original=await until(()=>browser('page').catch(()=>null),page=>page?.url===target && !page.loading);
    await button('Responsive Mode');
    await until(async()=>document.querySelector('[aria-label="Responsive Testing Workspace"]'),Boolean);
    const first=await until(()=>read(1).catch(()=>null),page=>page?.width===390 && page.height===844);
    const second=await until(()=>read(2).catch(()=>null),page=>page?.width===412 && page.height===915);
    report.devices={first:[first!.width,first!.height,first!.dpr],second:[second!.width,second!.height,second!.dpr]};
    check('initialAddress', (await input('Workspace URL'))!.value===target);
    check('multiDeviceLive', first?.dpr===3 && second?.dpr===2);
    check('sameDefaultUserAgent',first?.agent && first.agent===second?.agent);
    await fixture(1,'seed');
    check('isolatedStorage', (await read(1)).storage==='sentinel' && (await read(2)).storage===null && !(await read(2)).cookie);
    const values=()=>Array.from(document.querySelectorAll<HTMLLabelElement>('.responsive-options label'));
    const syncInput=(label:string)=>values().find(node=>node.textContent?.trim()===label)?.querySelector<HTMLInputElement>('input');
    check('clickAndTextOffInitially', !syncInput('Sync click')?.checked && !syncInput('Sync text')?.checked);
    const source=values().find(node=>node.textContent?.startsWith('Source'))?.querySelector('select');
    await until(async()=>source?.querySelector('[value="1"]'),Boolean);
    check('autoSourceAndEnabledDefaults',source?.value==='' && ['Follow URL','Sync reload','Sync scroll'].every(label=>syncInput(label)?.checked && !syncInput(label)?.disabled));
    source!.value='1';
    source!.dispatchEvent(new Event('change',{bubbles:true}));
    for (const feature of ['Sync click','Sync text']) {
      const toggle=await until(async()=>syncInput(feature),item=>!!item && !item.disabled);
      toggle!.click();
      await until(async()=>syncInput(feature)?.checked,checked=>checked===true);
    }
    await fixture(1,'click');
    await until(()=>read(2),page=>page.hits===1);
    check('exactlyOneClick', (await read(1)).hits===1);
    await fixture(1,'unsafe-click');
    await until(()=>read(1),page=>page.unsafe===1);
    await fixture(1,'type');
    await until(()=>read(2),page=>page.text==='Fixture 42');
    check('unsafeControlNotMirrored', (await read(2)).unsafe===0 && (await read(2)).hits===1);
    await fixture(1,'scroll');
    await until(()=>read(2),page=>page.scroll>300);
    check('scrollFollowed',true);
    const canvas=document.querySelector<HTMLElement>('.responsive-canvas')!;
    canvas.scrollLeft=140;
    await until(async()=>canvas.scrollLeft,offset=>offset>50);
    check('scrollPreservesViewport',(await read(1)).width===390 && (await read(2)).width===412);
    const screenshot=await fixture(2,'capture') as {saved:boolean;width:number;height:number};
    report.png=screenshot;
    check('deviceCapture',screenshot.saved && screenshot.width===824 && screenshot.height===1830);
    canvas.scrollLeft=0;
    await button('Settings for iPhone 1');
    await button('Rotate');
    await button('Apply');
    await until(()=>read(1),page=>page.width===844 && page.height===390);
    check('deviceSettingsIndependent',(await read(2)).width===412);
    await fixture(1,'top');
    await until(()=>read(1),page=>page.scroll===0);
    await fixture(1,'next-click');
    await until(()=>read(1),page=>page.url==='/responsive-next');
    const mirrored=await until(()=>read(2),page=>page.url==='/responsive-next');
    check('followNavigation', (await input('Workspace URL'))!.value.endsWith('/responsive-next'));
    const sourceBeforeReload=await read(1);
    await button('Reload iPhone 1');
    await until(()=>read(1),page=>page.load>sourceBeforeReload.load);
    await until(()=>read(2),page=>page.load>mirrored.load);
    check('sourceReloadMirrored',true);
    await button('Add Device');
    await until(async()=>document.querySelector('[aria-label="Tablet device 4"]')?.textContent,body=>!!body?.includes('Waiting'));
    await button('Remove Desktop 3');
    canvas.scrollLeft=canvas.scrollWidth;
    const tablet=await until(()=>read(4).catch(()=>null),page=>page?.width===768 && page.url==='/responsive-next');
    check('lazyReplacement',tablet?.height===1024);
    canvas.scrollLeft=0;
    const sessionPolicy=values().find(node=>node.textContent?.startsWith('Sessions'))?.querySelector('select');
    sessionPolicy!.value='shared';
    sessionPolicy!.dispatchEvent(new Event('change',{bubbles:true}));
    await button('Apply session policy');
    await until(()=>read(1).catch(()=>null),page=>page?.width===844 && page.storage===null);
    await until(()=>read(2).catch(()=>null),page=>page?.width===412);
    await fixture(1,'seed');
    await until(()=>read(2).catch(()=>null),page=>page?.storage==='sentinel' && page.cookie.includes('qaFixture=sentinel'));
    check('sharedPolicyExplicit',true);
    await button('Back to Browser');
    const restored=await until(()=>browser('page'),page=>page.url===target && !document.querySelector('.responsive-shell'));
    check('originalTabRetained',original?.epoch===restored.epoch && !restored.loading);
    await button('Responsive Mode');
    await until(()=>read(1).catch(()=>null),page=>page?.width===390);
    check('ephemeralAfterExit',(await read(1)).storage===null && !(await read(1)).cookie);
    const sharedAddress=await input('Workspace URL');
    const site='http://127.0.0.1:4319/sync-site';
    const addressSetter=Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value')!.set!;
    addressSetter.call(sharedAddress,site);
    sharedAddress!.dispatchEvent(new Event('input',{bubbles:true}));
    sharedAddress!.form!.requestSubmit();
    await until(()=>read(1),page=>page.url==='/sync-site');
    await until(()=>read(2).catch(()=>null),page=>page?.url==='/sync-site');
    check('publicSiteControls',['Follow URL','Sync reload','Sync scroll'].every(label=>syncInput(label)?.checked && !syncInput(label)?.disabled)
      && ['Sync click','Sync text'].every(label=>syncInput(label)?.disabled));
    await fixture(2,'focus');
    await fixture(2,'scroll');
    await until(()=>read(1),page=>page.scroll>200);
    check('autoScrollFollowsFocusedDevice',true);
    await fixture(2,'top');
    await until(()=>read(1),page=>page.scroll===0);
    await fixture(2,'next-click');
    await until(()=>read(1),page=>page.url==='/sync-site/next');
    check('autoFollowsSecondDevice', (await read(2)).url==='/sync-site/next' && sharedAddress!.value===site+'/next');
    await fixture(1,'spa-click');
    await until(()=>read(2),page=>page.url==='/sync-site/spa');
    check('autoFollowsSpaAndKeepsViewports',(await read(1)).width===390 && (await read(2)).width===412);
    await fixture(2,'sensitive-click');
    await until(()=>read(2),page=>page.url==='/sync-site');
    check('sensitiveLinkNotMirrored',(await read(1)).url==='/sync-site/spa' && sharedAddress!.value===site+'/spa');
    const beforeGroupReload=await read(2);
    await button('Reload Android 2');
    await until(()=>read(2),page=>page.url==='/sync-site/spa' && page.load>beforeGroupReload.load);
    check('groupReloadResynchronizes', (await read(1)).url==='/sync-site/spa');
    for (const feature of ['Follow URL','Sync reload']) {
      const toggle=await until(async()=>syncInput(feature),item=>!!item && !item.disabled);
      toggle!.click();
      await until(async()=>syncInput(feature)?.checked,checked=>checked===false);
    }
    const unchanged=await read(1);
    await fixture(2,'next-click');
    const independent=await until(()=>read(2),page=>page.url==='/sync-site/next');
    await button('Reload Android 2');
    await until(()=>read(2),page=>page.url==='/sync-site/next' && page.load>independent.load);
    check('optOutKeepsIndependentNavigationAndReload',(await read(1)).load===unchanged.load && sharedAddress!.value===site+'/spa');
    await button('Back to Browser');
    await until(async()=>document.querySelector('.responsive-shell'),value=>!value);
    report.passed=true;
  } catch (error) {
    report.passed=false;
    report.error=String(error);
    report.workspaceMessage=document.querySelector('.responsive-message')?.textContent ?? document.querySelector('.feedback')?.textContent;
    report.devicesVisible=Array.from(document.querySelectorAll('.responsive-card'),item=>item.textContent);
  }
  await probe('report',report);
}
