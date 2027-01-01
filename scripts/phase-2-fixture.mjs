import { createServer } from 'node:http';

let cacheHits = 0;
let documentHits = 0;
let workerHits = 0;
let frameHits = 0;
const origin = 'http://127.0.0.1:4319';
const auxiliary = createServer((req, res) => {
  if (req.url === '/frame-signal') frameHits++;
  res.writeHead(200, { 'Content-Type': 'text/html', 'Cache-Control': 'no-store' });
  res.end(req.url.split('?')[0] === '/frame' ? '<script>console.debug("spike-frame");fetch("/frame-signal");</script>' : 'frame-signal');
});

const fixture = createServer(async (req, res) => {
  const { pathname, searchParams } = new URL(req.url, origin);
  const reply = (body, headers = {}, status = 200) => {
    res.writeHead(status, { 'Content-Type': 'text/plain', 'Cache-Control': 'no-store', ...headers });
    res.end(body);
  };
  if (pathname === '/responsive' || pathname === '/responsive-next' || pathname === '/responsive-bench') {
    reply(`<!doctype html><meta name="viewport" content="width=device-width, initial-scale=1">
      <meta name="teskify-responsive" content="fixture-v1">
      <title>Responsive fixture</title>
      <style>body{margin:0;min-height:2400px;background:#e4eee9}button{position:absolute;left:100px;top:100px;width:80px;height:40px}input{position:absolute;left:95px;top:160px;width:120px}h1{font:20px system-ui}
      #submit-test{top:200px}#next-test{position:absolute;left:100px;top:260px} @media(min-width:600px){body{background:#e0e3f2}}</style>
      <h1>Device fixture</h1><button id="tap" type="button">Test control</button><input id="sample" type="text" maxlength="48" autocomplete="off" aria-label="Pattern">
      <form><button id="submit-test" type="submit">Submit test</button></form><a id="next-test" href="/responsive-next">Next page</a>
      ${pathname==='/responsive-bench' ? '<div style="margin-top:290px">'+Array.from({length:550},(_,i)=>`<article style="padding:6px;border-bottom:1px solid #ccc">Layout sample ${i+1}<p>Responsive fixture content</p></article>`).join('')+'</div>' : ''}
      <script>
        window.hits=0;
        window.unsafeHits=0;
        document.querySelector('#tap').addEventListener('click',()=>window.hits++);
        document.querySelector('form').addEventListener('submit',event=>{ event.preventDefault();window.unsafeHits++; });
      </script>`, {'Content-Type':'text/html'});
  } else if (['/sync-site','/sync-site/next','/sync-site/spa'].includes(pathname)) {
    reply(`<!doctype html><meta name="viewport" content="width=device-width, initial-scale=1">
      <title>Responsive page navigation</title>
      <style>body{min-height:2000px}a{position:absolute;left:100px}#next{top:260px}#spa{top:300px}#private{top:340px}</style>
      <h1>Responsive page navigation</h1>
      <a id="next" href="/sync-site/next">Next page</a>
      <a id="spa" href="/sync-site/spa">SPA page</a>
      <a id="private" href="/sync-site?access_token=synthetic-test-value">Private link</a>
      <script>document.querySelector('#spa').addEventListener('click',event=>{
        event.preventDefault(); history.pushState({}, '', event.currentTarget.href);
      });</script>`, {'Content-Type':'text/html'});
  } else if (pathname === '/page') {
    documentHits++;
    reply('<!doctype html><meta name="viewport" content="width=device-width, initial-scale=1"><title>Phase 2 fixture</title><h1>Phase 2 fixture</h1>',
      { 'Content-Type': 'text/html', 'Cache-Control': 'max-age=120' });
  } else if (pathname === '/counts') {
    reply(JSON.stringify({ cacheHits, documentHits, workerHits, frameHits }), { 'Content-Type': 'application/json' });
  } else if (pathname === '/cache') {
    reply(String(++cacheHits), { 'Cache-Control': 'max-age=120' });
  } else if (pathname === '/echo') {
    const chunks = [];
    for await (const chunk of req) chunks.push(chunk);
    reply('fixture-response:' + Buffer.concat(chunks).toString('utf8'), { 'X-Spike-Response': 'synthetic' });
  } else if (pathname === '/redirect') {
    reply('redirect', { Location: '/delayed', 'X-Spike-Hop': 'redirect' }, 302);
  } else if (pathname === '/delayed') {
    setTimeout(() => reply('delayed', { 'X-Spike-Hop': 'final' }), 120);
  } else if (pathname === '/large') {
    const body = 'x'.repeat(128 * 1024);
    reply(body, { 'Content-Length': Buffer.byteLength(body) });
  } else if (pathname === '/ua') {
    reply(JSON.stringify({ ua: req.headers['user-agent'] ?? '', hints: !!req.headers['sec-ch-ua'] }));
  } else if (pathname === '/worker.js') {
    reply('console.debug("spike-worker");fetch("/worker-signal");', { 'Content-Type': 'text/javascript' });
  } else if (pathname === '/sw.js') {
    reply('self.addEventListener("activate", e => e.waitUntil(self.clients.claim()));self.addEventListener("fetch", e => {if(new URL(e.request.url).pathname==="/sw-item")e.respondWith(new Response("worker"));});', { 'Content-Type': 'text/javascript' });
  } else if (pathname === '/sw-item') {
    reply('server');
  } else if (pathname === '/worker-signal') {
    workerHits++;
    reply('worker');
  } else if (pathname === '/burst') {
    reply(searchParams.get('i') ?? '');
  } else {
    reply('ok');
  }
});

auxiliary.listen(4320, '127.0.0.1', () => fixture.listen(4319, '127.0.0.1'));
