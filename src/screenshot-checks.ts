import { browser } from './browser-api';
import { probe, until } from './phase-zero';

type Raster = {width:number;height:number;sample:number[]};

export async function runScreenshotChecks() {
  const report:Record<string,unknown>={mode:'capture'};
  const pageUrl='http://127.0.0.1:4317/capture?tab=A';
  const matches=(actual:number[],expected:number[])=>actual.length===3 && actual.every((component,i)=>Math.abs(component-expected[i])<=2);
  const evidence=()=>probe('capture-fixture-evidence');
  const dialog=()=>document.querySelector<HTMLDialogElement>('.screenshot-dialog[open]');
  const button=async(label:string,root:ParentNode=document)=>{
    const control=await until(async()=>Array.from(root.querySelectorAll<HTMLButtonElement>('button'))
      .find(item=>!item.disabled && (item.getAttribute('aria-label')===label || item.textContent?.trim()===label)),Boolean);
    control!.click();
  };
  const open=async()=>{
    await button('Capture screenshot');
    const preview=await until(async()=>dialog(),Boolean);
    const image=await until(async()=>preview!.querySelector('img'),item=>!!item?.naturalWidth);
    return {preview:preview!,image:image!};
  };
  const closed=async()=>{
    await until(async()=>dialog(),value=>!value);
    await until(()=>probe('visibility'),Boolean);
  };
  const require=(name:string,result:unknown)=>{
    report[name]=!!result;
    if (!result) throw new Error(name);
  };
  const rejects=(promise:Promise<unknown>)=>promise.then(()=>false,()=>true);
  try {
    const start=await until(async()=>document.querySelector<HTMLInputElement>('input[aria-label="Search the web"]'),Boolean);
    start!.value=pageUrl;
    start!.form!.requestSubmit();
    await until(()=>browser('page').catch(()=>null),page=>page?.url===pageUrl && !page.loading);
    require('externalPageCannotInvokePrivilegedIpc',['bridge-absent','denied'].includes(await probe('isolation')));
    require('desktopCameraOutsideAddressBar',document.querySelector('.toolbar > button[aria-label="Capture desktop"]') &&
      !document.querySelector('.address button[aria-label^="Capture"]'));
    await button('Inspector');
    await button('Capture & Bug Report');
    const cancelled=await open();
    require('nativeViewHiddenOnlyDuringPreview',!(await probe('visibility')));
    await button('Cancel',cancelled.preview);
    await closed();
    require('cancelWritesNoFile',Object.keys(await evidence()).length===0);

    const whole=await open();
    const expected=[whole.image.naturalWidth,whole.image.naturalHeight];
    await button('Save viewport',whole.preview);
    await closed();
    const viewport=(await evidence()).viewport as Raster;
    report.viewport=viewport;
    require('viewportPngMatchesPreview',viewport.width===expected[0] && viewport.height===expected[1] && matches(viewport.sample,[36,114,72]));

    await browser('zoom',{factor:1.25});
    const adjusted=await probe('measure');
    report.zoomedPageDpr=adjusted.dpr;
    const cropped=await open();
    const surface=cropped.preview.querySelector<HTMLElement>('.screenshot-image')!;
    const rasterWidth=cropped.image.naturalWidth;
    const rasterHeight=cropped.image.naturalHeight;
    const box=surface.getBoundingClientRect();
    function pointer(type:string,fraction:number,buttons:number) {
      surface.dispatchEvent(new PointerEvent(type,{bubbles:true,pointerId:1,isPrimary:true,pointerType:'mouse',button:0,buttons,
        clientX:box.left+box.width*fraction,clientY:box.top+box.height*fraction}));
    }
    pointer('pointerdown',.86,1);
    pointer('pointermove',.63,1);
    pointer('pointerup',.63,0);
    const selection=await until(async()=>cropped.preview.querySelector('output')!.textContent,
      value=>value!==`${rasterWidth} × ${rasterHeight} px`);
    await button('Save selected area',cropped.preview);
    await closed();
    const region=(await evidence()).area as Raster;
    report.area=region;
    require('areaMatchesRasterAtZoom',selection===`${region.width} × ${region.height} px` && matches(region.sample,[36,114,72]) &&
      Math.abs(region.width/rasterWidth-.23)<.01 && Math.abs(region.height/rasterHeight-.23)<.01);

    const frozen=await browser('capture-preview');
    const copied=await browser('capture-copy',{handle:frozen.handle,area:{x:0,y:0,width:47,height:29}});
    report.nativeClipboardFixtureRoundTrip=copied.nativeFixtureRoundTrip ?? null;
    require('clipboardBitmapMatchesSelection',copied.width===47 && copied.height===29 && copied.nativeFixtureRoundTrip!==false);
    require('invalidCropRejected',await rejects(browser('capture-save',{handle:frozen.handle,area:{x:frozen.width,y:0,width:1,height:1}})));
    require('tabCannotChangeThroughOverlay',await rejects(browser('navigate',{url:pageUrl.replace('A','B')})));
    await browser('capture-end',{handle:frozen.handle});
    require('expiredHandleCannotSave',await rejects(browser('capture-save',{handle:frozen.handle,area:null})));
    require('originalTabStillActive',(await browser('page')).url===pageUrl && await probe('visibility'));

    await button('Capture desktop');
    const desktop=await until(async()=>dialog(),Boolean);
    const screen=await until(async()=>desktop!.querySelector('img'),item=>!!item?.naturalWidth);
    const size=desktop!.querySelector('output')?.textContent?.match(/(\d+) × (\d+)/);
    require('desktopCaptureShowsVirtualScreen',desktop!.classList.contains('screenshot-desktop') && !!size &&
      Number(size[1])>=screen!.naturalWidth && Number(size[2])>=screen!.naturalHeight &&
      Number(size[1])>viewport.width && Number(size[2])>=viewport.height);
    report.desktop={width:Number(size![1]),height:Number(size![2]),previewWidth:screen!.naturalWidth,previewHeight:screen!.naturalHeight};
    require('desktopCaptureCoversLiveTab',!(await probe('visibility')));
    desktop!.dispatchEvent(new KeyboardEvent('keydown',{key:'c',ctrlKey:true,bubbles:true}));
    await closed();
    require('desktopCopyShortcutReturnsToBrowser',document.querySelector('.feedback')?.textContent?.includes('Ctrl+V'));
    report.passed=true;
  } catch (error) {
    report.passed=false;
    report.error=String(error);
    report.message=dialog()?.querySelector('[role="alert"]')?.textContent ?? document.querySelector('.feedback')?.textContent;
  }
  await probe('report',report);
}
