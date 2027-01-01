import { browser, resolveAddress } from './browser-api';
import { probe, until } from './phase-zero';

const fixture = 'http://127.0.0.1:4317/';
const urlA = fixture + '?tab=A';
const urlB = fixture + '?tab=B';
const bookmarkTitle = 'Phase 1 fixture bookmark';

export async function runBrowserSmoke(mode: 'write' | 'read') {
  const results: Record<string, unknown> = {mode};
  const require = (name: string, value: boolean) => {
    results[name] = value;
    if (!value) throw new Error(name);
  };
  const page = () => browser('page');
  const ready = async (url: string) => {
    const result = await until(() => page().catch(() => null), p => !!p && p.url === url && !p.loading);
    return result!;
  };
  const clickable = async (selector: string) => {
    const node = await until(async () => document.querySelector<HTMLButtonElement>(selector), el => !!el && !el.disabled);
    node!.click();
  };
  function choose(field: HTMLSelectElement, value: string) {
    field.value = value;
    field.dispatchEvent(new Event('change',{bubbles:true}));
  }
  async function chooseProfile(value:'personal'|'work') {
    const field = await until(async () => document.querySelector<HTMLSelectElement>('select[aria-label="Browser profile"]'), value => !!value && !value.disabled);
    choose(field!,value);
    await until(async () => document.querySelector('.browser-status')?.textContent, text => !!text?.includes(value==='work' ? 'Work' : 'Personal'));
  }
  async function createGroup(title: string) {
    const field = document.querySelector<HTMLInputElement>('input[aria-label="Group name"]')!;
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value')!.set!.call(field,title);
    field.dispatchEvent(new Event('input',{bubbles:true}));
    await until(async () => field.form!.querySelector('button')?.disabled, disabled => disabled === false);
    field.form!.requestSubmit();
    await until(async () => Array.from(document.querySelectorAll('.group-label')).some(node => node.textContent?.includes(title)), Boolean);
  }
  async function openFromStart(url: string) {
    const field = await until(async () => document.querySelector<HTMLInputElement>('input[aria-label="Search the web"]'),
      el => !!el && el.form?.querySelector<HTMLButtonElement>('button[type=submit]')?.disabled === false);
    field!.value = url;
    field!.form!.requestSubmit();
    await ready(url);
  }
  async function iconColor(source: string) {
    const image = new Image();
    image.src = source;
    await image.decode();
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = 1;
    const context = canvas.getContext('2d')!;
    context.drawImage(image,0,0,1,1);
    return Array.from(context.getImageData(0,0,1,1).data).slice(0,3).join(',');
  }
  try {
    if (mode === 'write') {
      await browser('qa-save-environment',{profile:'personal',name:'staging',url:fixture+'qa-tools'});
      await until(async () => document.querySelector('.start-content .start-shortcut'), Boolean);
      require('urlAndQueryResolution', resolveAddress('example.com', 'duckduckgo') === 'https://example.com/' &&
        resolveAddress('release checklist', 'bing') === 'https://www.bing.com/search?q=release+checklist');
      await openFromStart(urlA);
      require('shortcutHintStaysInNewTab', !document.querySelector('.toolbar .start-shortcut'));
      const firstIcon = await until(page, tab => !!tab.favicon?.startsWith('data:image/png;base64,'));
      require('nativeFaviconFixtureA', await iconColor(firstIcon.favicon!) === '39,91,181');
      await until(async () => document.querySelector<HTMLImageElement>('.tab.selected .site-favicon'),
        image => !!image?.complete && image.naturalWidth > 0);
      const sizes = await probe('measure');
      const viewport = document.querySelector('.viewport')!.getBoundingClientRect();
      require('fillsViewport', sizes.width === Math.floor(viewport.width) && sizes.height === Math.floor(viewport.height));
      const sidebar = 'button[aria-label="Toggle sidebar"]';
      const original = await browser('placement');
      await clickable(sidebar);
      const collapsed = await until(() => browser('placement'), value => value.width > original.width && value.x < original.x);
      await clickable(sidebar);
      const opened = await until(() => browser('placement'), value => value.width === original.width && value.x === original.x);
      require('sidebarReflowsNativeViewport', collapsed.width > opened.width && collapsed.x < opened.x);

      await browser('navigate', {url:urlB});
      require('nativeBackAvailable', (await ready(urlB)).back);
      const secondIcon = await until(page, tab => !!tab.favicon && tab.favicon !== firstIcon.favicon);
      require('nativeFaviconAfterNavigation', await iconColor(secondIcon.favicon!) === '215,118,32');
      await clickable('button[aria-label="Back"]');
      require('backAndForwardState', (await ready(urlA)).forward);
      await clickable('button[aria-label="Forward"]');
      await ready(urlB);
      const previous = (await browser('history',{query:urlB})).length;
      await clickable('button[aria-label="Reload"]');
      await until(() => browser('history',{query:urlB}), rows => rows.length > previous);
      require('reload', true);

      await browser('navigate', {url:fixture+'slow'});
      await until(page, p => p.loading);
      await clickable('button[aria-label="Stop"]');
      await until(page, p => !p.loading);
      require('stop', true);

      await browser('navigate', {url:fixture+'failure'});
      await until(page, p => p.fault !== null);
      require('loadFailure', true);
      await browser('navigate', {url:urlA});
      await ready(urlA);

      const tabs = () => Array.from(document.querySelectorAll<HTMLButtonElement>('[role=tab]'));
      await until(async () => tabs()[0]?.title, title => title === 'Fixture A');
      await clickable('button[aria-label="New tab"]');
      await openFromStart(urlB);
      await until(async () => tabs().map(t => t.title), titles => titles[0] === 'Fixture A' && titles[1] === 'Fixture B');
      tabs()[0].dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowRight',altKey:true,bubbles:true}));
      await until(async () => tabs().map(t => t.title), titles => titles[0] === 'Fixture B' && titles[1] === 'Fixture A');
      tabs()[1].click();
      await ready(urlA);
      await until(async () => tabs()[1]?.getAttribute('aria-selected'), active => active === 'true');
      await clickable('button[aria-label="Close Fixture A"]');
      await ready(urlB);
      require('tabCreateReorderSwitchClose', tabs().length === 1);

      await browser('navigate', {url:fixture+'popup'});
      await ready(fixture+'popup');
      await browser('popup-fixture');
      await until(async () => tabs().map(tab => tab.title), titles => titles.includes('Fixture B') && titles.length === 2);
      require('targetBlankOpensTab', (await page()).url === urlB);
      await clickable('button[aria-label="Close Fixture B"]');
      await until(async () => tabs().map(tab => tab.title), titles => titles.length === 1 && titles[0] === 'Popup fixture');
      await ready(fixture+'popup');
      await browser('navigate', {url:urlB});
      await ready(urlB);

      await browser('save-bookmark',{url:urlA,title:'Before edit'});
      const entry = (await browser('bookmarks',{query:urlA}))[0];
      await browser('save-bookmark',{entryId:entry.id,url:urlA,title:bookmarkTitle});
      require('bookmarkUpdate', (await browser('bookmarks',{query:bookmarkTitle}))[0]?.id === entry.id);
      await browser('save-settings',{searchEngine:'bing'});

      await clickable('button[aria-label="Add favorite"]');
      await until(async () => document.querySelector('button[aria-label="Open favorite Fixture B"]'), Boolean);
      document.querySelector<HTMLDetailsElement>('.organize')!.open = true;
      Array.from(document.querySelectorAll<HTMLButtonElement>('.organize button')).find(node => node.textContent === 'Pin current tab')!.click();
      await until(async () => document.querySelector('.tab-mark.pinned'), Boolean);
      await createGroup('Release checks');
      await createGroup('Fixtures');
      const parent = document.querySelector<HTMLSelectElement>('select[aria-label="Parent of Fixtures"]')!;
      choose(parent,Array.from(parent.options).find(option => option.text === 'Release checks')!.value);
      await clickable('button[aria-label="New tab"]');
      await openFromStart(urlA);
      const destination = document.querySelector<HTMLSelectElement>('.organize label select')!;
      choose(destination,Array.from(destination.options).find(option => option.text === 'Fixtures')!.value);
      const nested = '[role=group][aria-label="Release checks"] [role=group][aria-label="Fixtures"] [role=tab]';
      await until(async () => document.querySelector(nested), Boolean);
      require('nestedGroupsPinnedTabsAndFavorites', true);

      const theme = () => (document.querySelector('.browser-shell') as HTMLElement).style.getPropertyValue('--profile-color');
      const personalColor = theme();
      const marker = await browser('open',{url:fixture+'profile?set=personal',profile:'personal'});
      await until(() => browser('page',{id:marker}), p => p.title === 'Personal data present');
      await chooseProfile('work');
      await until(async () => theme(), color => color !== personalColor);
      await openFromStart(fixture+'profile');
      await until(page, p => p.title === 'Clean profile');
      require('profilesIsolateCookiesAndLocalStorage', true);
      require('profilesSeparateLibraries', (await browser('bookmarks',{profile:'work',query:bookmarkTitle})).length === 0);
      require('profilesSeparateFavorites', document.querySelector('.favorite-grid') === null);
      const workColor = theme();
      await clickable('button.tool:last-child');
      await clickable('button[aria-label="Dusk"]');
      await until(async () => theme(), color => color !== workColor && color !== personalColor);
      const range = document.querySelector<HTMLInputElement>('input[type=range]')!;
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value')!.set!.call(range,'54');
      range.dispatchEvent(new Event('input',{bubbles:true}));
      await until(async () => (document.querySelector('.browser-shell') as HTMLElement).style.getPropertyValue('--profile-strength'),
        strength => strength === '54%');
      require('profileColorAndIntensity', true);
      await chooseProfile('personal');
      await until(async () => theme(), color => color === personalColor);
      await ready(urlA);
      await browser('close',{id:marker});
      require('switchRetainsPersonalWorkspace', !!document.querySelector(nested));
      await clickable('button.tool:last-child');
      for (const mode of ['light','system','dark'] as const) {
        const choice = await until(async () => Array.from(document.querySelectorAll<HTMLButtonElement>('.appearance-options button'))
          .find(button => button.textContent?.toLowerCase() === mode), Boolean);
        if (choice?.getAttribute('aria-pressed') !== 'true') {
          await until(async () => choice?.disabled, disabled => disabled === false);
          choice!.click();
        }
        await until(() => browser('appearance'), value => value.mode === mode);
        const effective = mode === 'system' ? matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light' : mode;
        await until(async () => document.documentElement.dataset.theme, theme => theme === effective);
      }
      require('lightDarkAndSystemAppearance', true);
      await clickable('button.tool:last-child');
      await ready(urlA);
      const full = await browser('placement');
      await clickable('button[aria-label="Inspector"]');
      await until(() => browser('placement'), size => size.height < full.height);
      await until(async () => document.querySelector('.request-scroll')?.textContent, text => !!text?.includes('/sample'));
      require('inspectorShowsLiveRequests', true);
      const findInspectorTab = async (name: string) => until(async () =>
        Array.from(document.querySelectorAll<HTMLButtonElement>('.inspector-head [role=tab]'))
          .find(button => button.textContent?.trim().startsWith(name)), Boolean);
      (await findInspectorTab('Console'))!.click();
      await until(async () => document.querySelector('.console-messages')?.textContent,
        text => !!text?.includes('teskify-console-A'));
      require('inspectorShowsLiveConsole', true);
      (await findInspectorTab('Responsive'))!.click();
      const workspace = await until(async () => Array.from(document.querySelectorAll<HTMLButtonElement>('.inspector-form button'))
        .find(button => button.textContent==='Open Responsive Workspace'), Boolean);
      require('responsiveWorkspaceEntry', !workspace!.disabled);
      (await findInspectorTab('Capture & Bug Report'))!.click();
      const newReport = await until(async () => Array.from(document.querySelectorAll<HTMLButtonElement>('.inspector-capture-actions button'))
        .find(button => button.textContent?.includes('New bug report')), button => !!button && !button.disabled);
      newReport!.click();
      const summary = await until(async () => document.querySelector<HTMLInputElement>('.bug-editor input'), Boolean);
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value')!.set!.call(summary,'Teskify fixture report');
      summary!.dispatchEvent(new Event('input',{bubbles:true}));
      await until(async () => summary!.value, value => value === 'Teskify fixture report');
      (await until(async () => document.querySelector<HTMLButtonElement>('.bug-editor button[type="submit"]'), button => !!button && !button.disabled))!.click();
      await until(async () => document.querySelector('.bug-content h2')?.textContent, value => value === 'Teskify fixture report');
      const saved = (await browser('bug-reports',{profile:'personal'})).rows.find(row => row.title === 'Teskify fixture report');
      require('inspectorSavedBugReport', !!saved);
      results.inspectorReportFile = 'BUG-' + saved!.id;
    } else {
      require('restartEnvironment', (await browser('qa-environments',{profile:'personal'})).staging === fixture+'qa-tools' &&
        !(await browser('qa-environments',{profile:'work'})).staging);
      await browser('qa-save-environment',{profile:'personal',name:'staging',url:''});
      const b = (await browser('bookmarks',{query:bookmarkTitle}))[0];
      require('restartBookmark', b?.url === urlA);
      const visits = await browser('history',{query:urlA});
      require('restartHistoryAndSearch', visits.length > 0 && visits.every(visit => visit.url === urlA));
      require('restartSettings', (await browser('settings')).searchEngine === 'bing');
      await until(async () => document.documentElement.dataset.theme, theme => theme === 'dark');
      require('restartDarkAppearance', (await browser('appearance')).mode === 'dark');
      await until(async () => document.querySelector('.tab-mark.pinned'), Boolean);
      require('restartPinnedFavoritesAndGroups', !!document.querySelector('button[aria-label="Open favorite Fixture B"]') &&
        !!document.querySelector('[role=group][aria-label="Release checks"] [role=group][aria-label="Fixtures"] [role=tab]'));
      await chooseProfile('work');
      await until(async () => (document.querySelector('.browser-shell') as HTMLElement).style.getPropertyValue('--profile-strength'),
        strength => strength === '54%');
      require('restartProfileTheme', true);
      await chooseProfile('personal');
      const marker = await browser('open',{url:fixture+'profile',profile:'personal'});
      await until(() => browser('page',{id:marker}), page => page.title === 'Personal data present');
      require('restartPersistentCookieAndSiteStorage', (await browser('close',{id:marker})).stateReleased);
      await browser('delete-bookmark',{entryId:b.id});
      require('bookmarkDelete', (await browser('bookmarks',{query:bookmarkTitle})).length === 0);
      await browser('delete-visit',{entryId:visits[0].id});
      require('historyDelete', !(await browser('history',{query:urlA})).some(v => v.id === visits[0].id));
    }
    results.passed = true;
  } catch (e) {
    results.passed = false;
    results.error = String(e);
    results.feedback = document.querySelector('.feedback')?.textContent;
    results.tabs = Array.from(document.querySelectorAll('[role=tab]'), item => item.textContent);
  }
  await probe('report',results);
}
