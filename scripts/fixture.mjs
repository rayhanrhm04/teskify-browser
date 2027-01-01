import { createServer } from 'node:http';

const icons = { A: 'iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAIAAACQkWg2AAAAF0lEQVR4nGNQj95KEmIY1TCqYeuw1QAAyOU3ENzcIOEAAAAASUVORK5CYII=', B: 'iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAIAAACQkWg2AAAAF0lEQVR4nGO4XqZAEmIY1TCqQWHYagAAwtFtEJ/AOeUAAAAASUVORK5CYII=' };
let toolHits=0;
let toolDocuments=0;

createServer((req, res) => {
  const url = new URL(req.url, 'http://127.0.0.1:4317');
  const tab = url.searchParams.get('tab') === 'B' ? 'B' : 'A';
  if (url.pathname === '/capture') {
    res.writeHead(200,{'Content-Type':'text/html','Cache-Control':'no-store'}).end(`<!doctype html>
      <meta name="viewport" content="width=device-width, initial-scale=1"><title>Screenshot fixture ${tab}</title>
      <style>html,body{margin:0;width:100%;height:100%;overflow:hidden} body{background:${tab==='A'?'#bf2424':'#7124bf'}}
      section{position:absolute;top:50%;left:50%;width:50%;height:50%;background:${tab==='A'?'#247248':'#244dbf'}}</style>
      <section aria-label="Target crop quadrant"></section>`);
    return;
  }
  if (url.pathname === '/qa-perf') {
    res.writeHead(200,{'Content-Type':'text/html','Cache-Control':'no-store'}).end(`<!doctype html><title>Inspector performance fixture</title>
      <script>
      window.startPerfMarkers=()=>{
        let sequence=0;
        const timer=setInterval(()=>{
          console.info('qa-perf-steady '+(++sequence)+' '+Date.now());
          if(sequence===16) clearInterval(timer);
        },330);
      };
      window.startPerfBurst=async()=>{
        let requests=0;
        for(let batch=0;batch<50;batch++) {
          for(let i=0;i<200;i++) console.debug('qa-perf-burst',batch*200+i);
          const responses=await Promise.all(Array.from({length:20},(_,i)=>fetch('/sample?run='+(batch*20+i))));
          requests+=responses.filter(response=>response.ok).length;
          await Promise.all(responses.map(response=>response.text()));
        }
        console.info('qa-perf-complete '+requests+' 10000');
      };
      </script>`);
    return;
  }
  if (url.pathname === '/qa-tool-cache' || url.pathname === '/qa-tool-agent' || url.pathname === '/qa-tool-worker') {
    const cache=url.pathname==='/qa-tool-cache';
    const body=JSON.stringify(cache ? {hit:++toolHits} : url.pathname==='/qa-tool-worker' ? 'server'
      : {ua:req.headers['user-agent'],hints:!!req.headers['sec-ch-ua']});
    res.writeHead(200,{'Content-Type':'application/json','Content-Length':Buffer.byteLength(body),'Cache-Control':cache ? 'public, max-age=600' : 'no-store'}).end(body);
    return;
  }
  if (url.pathname === '/qa-tool-sw.js') {
    res.writeHead(200,{'Content-Type':'text/javascript','Cache-Control':'no-store'}).end(`
      self.addEventListener('install',()=>self.skipWaiting());
      self.addEventListener('activate',event=>event.waitUntil(clients.claim()));
      self.addEventListener('fetch',event=>{
        if (new URL(event.request.url).pathname==='/qa-tool-worker') event.respondWith(Response.json('worker'));
      });
    `);
    return;
  }
  if (url.pathname === '/qa-tools') {
    res.writeHead(200,{
      'Content-Type':'text/html',
      'Cache-Control':'public, max-age=600',
      ...(url.searchParams.has('seed') ? {'Set-Cookie':['qa_scope=fixture-root; Path=/; HttpOnly; SameSite=Lax','qa_scope=fixture-narrow; Path=/qa-tools; HttpOnly; SameSite=Strict']} : {}),
    });
    res.end(`<!doctype html><meta name="viewport" content="width=device-width, initial-scale=1"><title>QA tools fixture</title>
      <style>body {margin:0;background:#1a6750} button {position:absolute; left:100px; top:100px;width:80px;height:40px}</style>
      <button id="tap" onclick="document.title='QA target clicked'">QA target</button>
      <script>
        window.qaDocumentRun=${++toolDocuments};
        window.qaWorker=async()=> {
          if (!navigator.serviceWorker.controller) {
            await navigator.serviceWorker.register('/qa-tool-sw.js');
            await navigator.serviceWorker.ready;
            if (!navigator.serviceWorker.controller) await new Promise(resolve=>navigator.serviceWorker.addEventListener('controllerchange',resolve,{once:true}));
          }
          return fetch('/qa-tool-worker',{cache:'no-store'}).then(response=>response.json());
        };
      </script>`);
    return;
  }
  if (url.pathname === '/qa-redirect' || url.pathname === '/qa-hop') {
    const next = url.pathname === '/qa-redirect' ? '/qa-hop' : '/qa-end';
    res.writeHead(302, { Location: next, 'Cache-Control': 'no-store' }).end();
    return;
  }
  if (url.pathname === '/qa-delayed-redirect') {
    const timer=setTimeout(()=>res.writeHead(302,{Location:'/qa-end'}).end(),1800);
    res.on('close',()=>clearTimeout(timer));
    return;
  }
  if (['/qa-end','/qa-echo','/qa-missing','/qa-fault','/qa-binary','/qa-large'].includes(url.pathname)) {
    const binary = url.pathname === '/qa-binary';
    const body = binary ? Buffer.alloc(8,42)
      : url.pathname === '/qa-large' ? JSON.stringify({description:'x'.repeat(9000)})
      : JSON.stringify({result:'fixture accepted',sessionId:'fixture-hidden-response'});
    const status = url.pathname === '/qa-missing' ? 404 : url.pathname === '/qa-fault' ? 500 : 200;
    req.resume();
    const timer=setTimeout(()=>res.writeHead(status,{
      'Content-Type':binary ? 'application/octet-stream' : 'application/json',
      'Content-Length':Buffer.byteLength(body), 'Cache-Control':'no-store',
      ...(url.pathname === '/qa-echo' ? {'Set-Cookie':'sample=fixture-hidden-cookie; Path=/; HttpOnly'} : {}),
    }).end(body), url.pathname === '/qa-end' ? 110 : 0);
    res.on('close',()=>clearTimeout(timer));
    return;
  }
  if (/^\/favicon-[AB]\.png$/.test(url.pathname)) {
    res.writeHead(200, { 'Content-Type': 'image/png' });
    res.end(Buffer.from(icons[url.pathname[9]], 'base64'));
    return;
  }
  if (url.pathname === '/benchmark') {
    res.writeHead(200, { 'Content-Type': 'text/html', 'Cache-Control': 'no-store' });
    res.end(`<!doctype html><title>Resource fixture</title><link rel="icon" href="/favicon-A.png"><h1>Resource fixture</h1>
      <script>
      window.fixtureMemory = new Uint8Array(12 * 1024 * 1024).fill(17);
      setInterval(() => {
        const until = performance.now() + 2;
        while (performance.now() < until) Math.sqrt(performance.now());
      }, 80);
      </script>`);
    return;
  }
  if (url.pathname === '/popup') {
    res.writeHead(200, { 'Content-Type': 'text/html', 'Cache-Control': 'no-store' });
    res.end(`<!doctype html><meta charset="utf-8"><title>Popup fixture</title>
    <body>
      <h1>Popup fixture</h1>
      <a id="popup" href="/?tab=B" target="_blank" style="position:absolute;left:100px;top:120px;display:inline-block;width:80px;height:24px">Open B</a>
    </body>`);
    return;
  }
  if (url.pathname === '/profile') {
    const set = url.searchParams.get('set') === 'personal';
    res.writeHead(200, { 'Content-Type': 'text/html', 'Cache-Control': 'no-store' });
    res.end(`<!doctype html><title>Checking profile</title><h1>Profile storage fixture</h1>
    <script>
    if (${set}) {
      document.cookie = 'teskify_profile_smoke=personal; Path=/; Max-Age=600; SameSite=Lax';
      localStorage.setItem('teskify_profile_smoke', 'personal');
    }
    document.title = document.cookie.includes('teskify_profile_smoke=personal') && localStorage.getItem('teskify_profile_smoke') === 'personal'
      ? 'Personal data present'
      : document.cookie.includes('teskify_profile_smoke=personal') || localStorage.getItem('teskify_profile_smoke') ? 'Partial leak' : 'Clean profile';
    </script>`);
    return;
  }
  if (url.pathname === '/slow') {
    const timer = setTimeout(() => res.end('Slow fixture'), 7000);
    res.on('close', () => clearTimeout(timer));
    return;
  }
  if (url.pathname === '/download-fixture') {
    const slow = url.searchParams.has('slow');
    res.writeHead(200, { 'Content-Type':'application/octet-stream', 'Content-Disposition':'attachment; filename="teskify-fixture.bin"', ...(slow ? {} : {'Content-Length':8192}) });
    if (!slow) { res.end(Buffer.alloc(8192,42)); return; }
    const timer=setInterval(() => res.write(Buffer.alloc(4096,42)),150);
    res.on('close',()=>clearInterval(timer));
    return;
  }
  if (url.pathname === '/failure') {
    req.socket.destroy();
    return;
  }
  if (url.pathname === '/sample') {
    res.writeHead(200, { 'Content-Type': 'text/plain', 'Cache-Control': 'no-store' });
    res.end(tab);
    return;
  }
  res.writeHead(200, { 'Content-Type': 'text/html', 'Cache-Control': 'no-store' });
  res.end(`<!doctype html><meta charset="utf-8"><title>Fixture ${tab}</title><link rel="icon" href="/favicon-${tab}.png">
    <body style="background:${tab === 'A' ? '#cee3ff' : '#f8dcba'}"><h1>Teskify fixture ${tab}</h1>
    <script>
    fetch('/sample?tab=${tab}');
    console.info('teskify-console-${tab}');
    ${url.searchParams.has('qa-clear') ? `
      fetch('/qa-delayed-redirect').then(response=>response.arrayBuffer()).then(()=>console.info('qa-clear-finished'));
    ` : ''}
    ${url.searchParams.has('qa') ? `
      fetch('/qa-redirect?credential=fixture-hidden-url').then(response=>response.arrayBuffer());
      fetch('/qa-echo',{method:'POST',headers:{'Content-Type':'application/json','Authorization':'Bearer fixture-hidden-header'},
        body:JSON.stringify({check:'fixture submitted',accessToken:'fixture-hidden-payload'})}).then(response=>response.arrayBuffer());
      for (const path of ['/qa-missing','/qa-fault','/qa-binary','/qa-large','/failure']) fetch(path).then(response=>response.arrayBuffer()).catch(()=>{});
      const cancel=new AbortController();
      fetch('/slow',{signal:cancel.signal}).catch(()=>{});
      setTimeout(()=>cancel.abort(),400);
      console.log('qa-log-${tab}', '<b>inert fixture</b>');
      console.info('qa-info-${tab}');
      console.warn('qa-warning-${tab}');
      console.error('qa-error-${tab}');
      console.debug('qa-debug-${tab}');
      console.info('Authorization: Bearer fixture-hidden-console');
      if (${url.searchParams.has('repeat')}) {
        for (let i=0;i<5;i++) console.error('Uncaught ReferenceError: current is not defined');
        console.error("Uncaught SyntaxError: Unexpected token '}'");
        console.error('Authorization: Bearer fixture-hidden-console-error');
      }
    ` : ''}
    ${url.searchParams.has('burst') ? "for (let i=0; i<200; i++) console.debug('fixture-burst',i);" : ''}
    setTimeout(() => { throw new Error('teskify-exception-${tab}'); }, 50);
    </script>`);
}).listen(4317, '127.0.0.1', () => console.log('Teskify fixture on 127.0.0.1:4317'));
