import { invoke } from '@tauri-apps/api/core';

export type Page = { url: string; title: string; back: boolean; forward: boolean; loading: boolean; fault: number | null; favicon: string | null; epoch?:number };
export type Entry = { id: number; title: string; url: string; date: string };
export type Engine = 'duckduckgo' | 'google' | 'bing';
export type SearchEngine = Engine | 'custom';
export type ResourceUsage = {workingBytes:number; privateBytes:number; cpu:number|null; processes:number; missing:number};
export type Download = {id:number; name:string; state:'downloading'|'completed'|'cancelled'|'interrupted'; received:number; total:number|null; reason:number|null};
export type Appearance = 'light' | 'dark' | 'system';
export type InspectorHeader = {name:string; value:string};
export type InspectorTiming = Partial<Record<'dns'|'connect'|'tls'|'ttfb',number|null>>;
export type InspectorEvent = {
  event: string; requestId?: string; host?: string; path?: string; method?: string; status?: number; fixture?: string;
  resource?: string; mime?: string; timestamp?: number; bytes?: number; level?: string; message?: string;
  traceKey?:number; url?:string; target?:string; failure?:string; cached?:boolean; serviceWorker?:boolean;
  requestHeaders?:InspectorHeader[]; responseHeaders?:InspectorHeader[]; timing?:InspectorTiming;
  extraRequestHeaders?:InspectorHeader[]; extraResponseHeaders?:InspectorHeader[];
  redirect?:{key:number; status:number; headers:InspectorHeader[]; timing:InspectorTiming};
  payloadAvailable?:boolean; previewAvailable?:boolean;
  stack?:{function:string; url?:string|null; line?:number|null; column?:number|null}[];
};
export type InspectorDomain = 'network' | 'console';
export type InspectorBatch = {generation:number; first:number; next:number; dropped:number; reset:boolean; more:boolean; entries:InspectorEvent[]};
export type Dimensions = {width: number; height: number};
export type DevicePreview = Dimensions & {dpr:number; touch:boolean; scale:number};
export type ResponsiveSession = {session:string;url:string;requiresReview:boolean;limit:number;max:number};
export type ResponsiveDeviceStatus = {id:number;epoch:number;loading:boolean;failed:boolean;visible:boolean};
export type TesterSettings = {enabled:boolean; disableCache:boolean; bypassWorker:boolean; blockedOrigins:string[]};
export type TabTools = {device:DevicePreview|null; tester:TesterSettings; userAgent:string};
export type CookieRow = {name:string; domain:string; path:string; secure:boolean; httpOnly:boolean; session:boolean; sameSite?:string|null; partitioned:boolean; editable:boolean};
export type Environments = Partial<Record<'local'|'development'|'staging'|'production',string>>;
export type BugFields = {title:string;description:string;steps:string;expected:string;actual:string;status:string;severity:string;priority:string};
export type BugSummary = {id:number;title:string;status:string;priority:string;updatedAt:string};
export type ReportContext = {url:string|null;capturedAt:number;os:string;appVersion:string;webviewVersion:string;width:number|null;height:number|null};
export type ReportEvidence = {key:number;kind:'console'|'network'|'screenshot';label:string;timestamp:number|null;source?:string|null;occurrences?:number};
export type ReportEvidenceDraft = {token:number;context:ReportContext;entries:ReportEvidence[];screenshot:string|null};
export const reportFormats=[['xlsx','Excel (.xlsx)'],['json','JSON (.json)'],['md','Markdown (.md)']] as const;
export type ReportFormat=typeof reportFormats[number][0];
type ReportExport={file:string;attachment:string|null};
export type BugReport = {id:number;fields:BugFields;revision:number;createdAt:string;updatedAt:string;context:ReportContext|null;evidence:ReportEvidence[]};
export const engines: Record<Engine, { label: string; base: string }> = {
  duckduckgo: { label: 'DuckDuckGo', base: 'https://duckduckgo.com/' },
  google: { label: 'Google', base: 'https://www.google.com/search' },
  bing: { label: 'Bing', base: 'https://www.bing.com/search' },
};

type Actions = {
  'bug-reports':{rows:BugSummary[];hasMore:boolean};
  'bug-report':BugReport;
  'delete-bug-report':null;
  'save-structured-report':BugReport;
  'prepare-report-evidence':ReportEvidenceDraft;
  'discard-report-evidence':null;
  'report-attachment':{src:string};
  'export-bug-report':ReportExport|null;
  'export-bug-reports':{file:string;count:number}|null;
  'open-report-html':{file:string};
  'export-quick-note':ReportExport|null;
  layout: null; surface: null; 'menu-cutout':null; open: string; switch: null; close: {
    active: string | null; closed: boolean; listenersRemoved: number; listenerCount: number;
    stateReleased: boolean; nativeWindowDestroyed: boolean | null;
  };
  'resource-sample': null; 'resource-ack': string; 'resource-result': null;
  placement: { x: number; y: number; width: number; height: number };
  page: Page; navigate: null; back: null; forward: null; reload: null; stop: null;
  bookmarks: Entry[]; history: Entry[]; 'save-bookmark': null; 'delete-bookmark': null; 'delete-visit': null;
  settings: {searchEngine: SearchEngine; customSearch?:string|null}; 'save-settings': null;
  'private-window': null; about: {version:string; runtime:string}; 'resource-usage': ResourceUsage;
  'protect-tab':null; 'sleep-tab':{changed:boolean}; 'unload-tab':{changed:boolean}; 'resume-tab':null;
  'clear-history':{removed:number}; 'clear-site':{origin:string}; 'clear-profile-data':null; 'site-permission':{state:string}|null;
  zoom:null; find:{count:number;index:number}; print:null; 'save-pdf':{file:string}|null;
  downloads:Download[]; 'cancel-download':null; 'open-download-location':null;
  'preview-import':{ready:number;skipped:number}|null; 'commit-import':{imported:number}; 'cancel-import':null;
  'export-bookmarks':{file:string}|null; 'open-data-folder':null; 'reset-preferences':null;
  appearance: {mode: Appearance}; 'save-appearance': null;
  'window-action': boolean|null; events: InspectorEvent[]; 'clear-events': null;
  'inspector-batch': Record<InspectorDomain,InspectorBatch> & {preserve:Record<InspectorDomain,boolean>};
  'inspector-preserve': null; 'inspector-preview': {text:string};
  'qa-state':TabTools; 'qa-responsive':TabTools; 'qa-tester':TabTools; 'qa-hard-reload':TabTools; 'qa-user-agent':TabTools;
  'qa-cookies': {epoch?:number; rows?:CookieRow[]; value?:string; changed?:boolean};
  'qa-environments':Environments; 'qa-save-environment':null; 'qa-open-environment':null;
  'responsive-enter':ResponsiveSession; 'responsive-exit':null;
  'responsive-preferences':null; 'responsive-open':null; 'responsive-configure':null; 'responsive-remove':null;
  'responsive-layout':Record<number,string>; 'responsive-status':ResponsiveDeviceStatus[];
  'responsive-address':{url:string;failed:number[]}; 'responsive-reload':{skipped:number[]};
  'responsive-sync':null; 'responsive-tick':{followed?:string;failed?:number[]}|null;
  'responsive-capture':{saved:boolean;width?:number;height?:number};
  capture: {file: string; width: number; height: number};
  'capture-preview': CapturePreview;
  'capture-desktop': CapturePreview;
  'capture-copy': {width:number;height:number;nativeFixtureRoundTrip?:boolean|null};
  'capture-save': {file:string;width:number;height:number}|null;
  'capture-end': null;
  'save-bug-report': {file: string};
  'pending-windows': {source:string; url:string; profile:'personal'|'work'}[];
  'popup-fixture': null;
};

export type CapturePreview = {handle:number;src:string;width:number;height:number;source:'page'|'desktop'};

export function browser<A extends keyof Actions>(action: A, data: object = {}) {
  return invoke<Actions[A]>('probe', { action, data });
}

export function resolveAddress(input: string, engine: SearchEngine, template = '') {
  const value = input.trim();
  if (!value) return null;
  if (/^https?:\/\//i.test(value)) return new URL(value).href;
  if (/^(?:localhost|\[[\da-f:]+\]|(?:[\p{L}\d-]+\.)+[\p{L}\d-]+)(?::\d+)?(?:[/?#][^\s]*)?$/iu.test(value)) {
    const bare = new URL('https://' + value);
    if (bare.hostname === 'localhost' || bare.hostname === '[::1]' || bare.hostname.startsWith('127.')) bare.protocol = 'http:';
    return bare.href;
  }
  if (/^[\w+.-]+:\/\//.test(value) || /^(file|javascript|data|tauri|about|blob):/i.test(value)) {
    throw new Error('Use an HTTP or HTTPS address.');
  }
  if (engine === 'custom') return new URL(template.replace('{searchTerms}',encodeURIComponent(value))).href;
  const search = new URL(engines[engine].base);
  search.searchParams.set('q', value);
  return search.href;
}
