import React from 'react';
import { createRoot } from 'react-dom/client';
import { BrowserShell } from './browser';
import { PhaseZero, probe } from './phase-zero';
import { runBrowserSmoke } from './phase-one-checks';
import { browser } from './browser-api';
import { runResourceChecks } from './resource-checks';
import { runProductivityChecks } from './phase-1-5-checks';
import { runResponsiveChecks } from './responsive-checks';
import { runScreenshotChecks } from './screenshot-checks';
import { runInspectorChecks } from './inspector-checks';
import './browser.css';

const root = createRoot(document.getElementById('root')!);
probe('status').then(async status => {
  if (status.resourceSmoke) {
    root.render(<p style={{margin:16}}>Teskify resource test</p>);
    void runResourceChecks();
  }
  else if (status.smoke) root.render(<div style={{margin:8}}><PhaseZero /></div>);
  else {
    const {mode} = await browser('appearance');
    const freshSmoke=['write','responsive','capture','inspector'].some(phase=>phase===status.browserSmoke);
    root.render(<BrowserShell initialAppearance={mode} restore={!freshSmoke} testStorage={!!status.browserSmoke} privateWindow={status.privateWindow}/>);
    if (status.browserSmoke === 'write' || status.browserSmoke === 'read') void runBrowserSmoke(status.browserSmoke);
    if (status.browserSmoke === 'productivity' || status.browserSmoke === 'private') void runProductivityChecks(status.browserSmoke);
    if (status.browserSmoke === 'responsive') void runResponsiveChecks();
    if (status.browserSmoke === 'capture') void runScreenshotChecks();
    if (status.browserSmoke === 'inspector') void runInspectorChecks();
  }
}).catch(e => root.render(<p role="alert">Teskify could not start: {String(e)}</p>));
