import type { Page } from './browser-api';

export type Profile = 'personal' | 'work';
export const profiles: Profile[] = ['personal','work'];
export const tones = {
  plum: { label:'Plum', color:'#b7a1c9', ink:'#574469' },
  moss: { label:'Moss', color:'#91bfa8', ink:'#285747' },
  dusk: { label:'Dusk', color:'#9aafd0', ink:'#344d74' },
  clay: { label:'Clay', color:'#d6a58c', ink:'#75402e' },
};
export type Tone = keyof typeof tones;
export type Tab = { key: number; view?: string; page?: Page; requested?: string; savedTitle?: string; pinned?: boolean; group?: string; sleeping?: boolean; automatic?:boolean; protected?:boolean; inactiveSince?:number; zoom?:number };
export type Group = { id: string; title: string; parent?: string; collapsed?: boolean };
export type Favorite = { url: string; title: string };
export type Space = { tabs: Tab[]; active: number; groups: Group[]; favorites: Favorite[]; tone: Tone; tint: number; accent?:string; memorySaver?:boolean; sleepMinutes?:number; exceptions?:string[] };
export type Spaces = Record<Profile, Space>;

const key = 'teskify.sidebar.v1';
const legacyKey = 'qara.sidebar.v1';
const defaults = (): Spaces => ({
  personal:{tabs:[{key:0}],active:0,groups:[],favorites:[],tone:'plum',tint:33},
  work:{tabs:[{key:1}],active:1,groups:[],favorites:[],tone:'moss',tint:38},
});

function sidebarStorageKey(testStorage: boolean, legacy = false) {
  return (legacy ? legacyKey : key) + (testStorage ? '.test' : '');
}

function readSidebarStorage(testStorage: boolean) {
  const current = localStorage.getItem(sidebarStorageKey(testStorage));
  if (current != null) return current;
  const legacy = localStorage.getItem(sidebarStorageKey(testStorage, true));
  if (legacy != null) {
    localStorage.setItem(sidebarStorageKey(testStorage), legacy);
    return legacy;
  }
  return null;
}

export function loadSpaces(restore: boolean, testStorage = false, restoreTabs = true): Spaces {
  const original = defaults();
  if (!restore) return original;
  try {
    const stored = JSON.parse(readSidebarStorage(testStorage) ?? 'null');
    let next = 2;
    for (const profile of profiles) {
      const space = stored?.[profile] as Space | undefined;
      if (!space || !Array.isArray(space.tabs) || !Array.isArray(space.groups) || !Array.isArray(space.favorites)) continue;
      const tabs = restoreTabs ? space.tabs.slice(0,23).map(({key,requested,savedTitle,pinned,group}) => ({previousKey:key,key:next++,requested,savedTitle,pinned,group})) : [];
      original[profile] = {
        tabs:[...original[profile].tabs,...tabs.map(({previousKey:_,...item})=>item)],
        active:(!testStorage && tabs.find(item=>item.previousKey===space.active)?.key) || original[profile].active, groups:space.groups, favorites:space.favorites,
        tone:Object.hasOwn(tones,space.tone) ? space.tone : original[profile].tone,
        tint:Number.isFinite(space.tint) ? Math.min(80,Math.max(0,space.tint)) : original[profile].tint,
        accent: typeof space.accent === 'string' && /^#[0-9a-f]{6}$/i.test(space.accent) ? space.accent : undefined,
        memorySaver:space.memorySaver === true,
        sleepMinutes: Number.isInteger(space.sleepMinutes) ? Math.max(1,Math.min(120,space.sleepMinutes!)) : 15,
        exceptions: Array.isArray(space.exceptions) ? space.exceptions.filter(origin => typeof origin === 'string').slice(0,100) : [],
      };
    }
  } catch { return defaults(); }
  return original;
}

export function saveSpaces(spaces: Spaces, testStorage = false) {
  const data = Object.fromEntries(profiles.map(profile => {
    const space = spaces[profile];
    return [profile,{...space,tabs:space.tabs.flatMap(tab => {
      const url = tab.page?.url?.startsWith('http') ? tab.page.url : tab.requested;
      return url ? [{key:tab.key,requested:url,savedTitle:tab.page?.title || tab.savedTitle,pinned:tab.pinned,group:tab.group}] : [];
    })}];
  }));
  localStorage.setItem(sidebarStorageKey(testStorage),JSON.stringify(data));
}

export function moveGroup(groups: Group[], child: string, parent?: string) {
  let ancestor = parent;
  const seen = new Set<string>();
  while (ancestor) {
    if (ancestor === child || seen.has(ancestor)) return groups;
    seen.add(ancestor);
    ancestor = groups.find(group => group.id === ancestor)?.parent;
  }
  return groups.map(group => group.id === child ? {...group,parent} : group);
}

export type ShellPreferences = {layout:'auto'|'vertical'|'horizontal'; startup:'new'|'restore'|'url'; startupUrl:string; inspectorHeight:number};
export const shellDefaults: ShellPreferences = {layout:'auto',startup:'restore',startupUrl:'',inspectorHeight:310};

export function readShellPreferences(testStorage = false): ShellPreferences {
  try {
    const saved = JSON.parse(localStorage.getItem(testStorage ? 'teskify.preferences.test' : 'teskify.preferences') ?? '{}');
    return {
      layout: ['auto','vertical','horizontal'].includes(saved.layout) ? saved.layout : 'auto',
      startup: ['new','restore','url'].includes(saved.startup) ? saved.startup : 'restore',
      startupUrl: typeof saved.startupUrl === 'string' ? saved.startupUrl : '',
      inspectorHeight: Number.isFinite(saved.inspectorHeight) ? Math.min(580,Math.max(120,saved.inspectorHeight)) : shellDefaults.inspectorHeight,
    };
  } catch { return shellDefaults; }
}

export function saveShellPreferences(value:ShellPreferences, testStorage = false) {
  localStorage.setItem(testStorage ? 'teskify.preferences.test' : 'teskify.preferences',JSON.stringify(value));
}

export function webUrl(input:string) {
  const url = new URL(input.trim());
  if (!['http:','https:'].includes(url.protocol) || url.username || url.password || url.hostname === 'tauri.localhost') {
    throw new Error('Enter an HTTP or HTTPS URL without credentials.');
  }
  return url;
}
