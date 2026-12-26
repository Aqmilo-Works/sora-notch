// The pages as a Mac shows them: in WebKit (what WKWebView is), with a Mac's user agent. Settings must offer everything the
// Windows page offers, in the same order; the panel must draw every tab without errors and never say "PC" or "Windows".
// Screenshots (WebKit on a Mac, Chrome on Windows): tests/artifacts/mac-*.png
const {chromium,webkit}=require('playwright');
const http=require('node:http'),fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict');
const artifacts=path.join(__dirname,'artifacts');fs.mkdirSync(artifacts,{recursive:true});
const root=path.resolve(__dirname,'../ui');
const TYPES={'.js':'text/javascript','.css':'text/css','.svg':'image/svg+xml','.woff2':'font/woff2','.png':'image/png'};
const server=http.createServer((req,res)=>{const u=req.url.split('?')[0],file=path.join(root,u==='/'?'index.html':u.slice(1));if(!file.startsWith(root)||!fs.existsSync(file)){res.writeHead(404);return res.end()}res.setHeader('Content-Type',TYPES[path.extname(file)]||'text/html');res.end(fs.readFileSync(file))});
const MAC='Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)';
// The models a Mac offers, from the catalogue itself: the entries that are not Windows-only.
const rust=fs.readFileSync(path.resolve(__dirname,'../src/local_ai.rs'),'utf8').split('pub const CATALOG')[1].split('\n];')[0];
const parts=[...rust.matchAll(/(#\[cfg\((not\()?win\)?\)\]\s*)?Part \{ id: "([^"]+)", group: "([^"]+)", kind: "([^"]+)", name: "([^"]+)", detail: ("[^"]*"|\w+)/g)].filter(m=>!m[1]||m[2]).map(m=>({part:{id:m[3],group:m[4],kind:m[5],name:m[6],detail:m[7].replaceAll('"',''),license:'MIT',url:'',sha256:'',size:5e7,min_ram_gb:1},installed:m[5]==='engine',ready:false,progress:null,rtf:null,warn:false}));
assert.ok(['speech-engine','speech-vad','asr-0.6b','asr-1.7b','qwen35-4b'].every(id=>parts.some(p=>p.part.id===id))&&!parts.some(p=>/whisper|vulkan/.test(p.part.id)),'a Mac has the models of Windows');
const mock=parts=>{
  const L={};window.__calls=[];
  let desk={shortcut:'Ctrl+Alt+Space',hide_maximized:false,game_mode:'auto',edge_handle:true,feature_agents:true,feature_meeting:true,feature_local_ai:true,feature_whatsapp:true,notch_size:100,panel_size:80,notification_size:60,mascot:{head:'circle',sleep:3}};
  const media={title:'Song',artist:'Artist',album:'Album',source:'com.apple.Safari',playing:true,position:20,duration:200,playback_rate:1,artwork:null,can_seek:true,can_play:true,can_next:true,can_previous:true};
  window.__emit=(n,p)=>L[n]?.({payload:p});
  window.__TAURI__={event:{listen:async(n,f)=>{L[n]=f;return()=>{}}},core:{invoke:async(name,args={})=>{window.__calls.push({name,args});
    switch(name){
      case'desktop_preferences':return{preferences:desk,shortcut_active:true};
      case'set_desktop_preferences':desk=args.preferences;return{preferences:desk,shortcut_active:true};
      case'labs_state':return{agents:true,meeting:true,local_ai:true,whatsapp:true,store:false};
      case'media_status':return media;
      case'shelf_list':return[{path:'/Users/a/proposal.pdf',name:'proposal.pdf',size:123000,directory:false,available:true}];
      case'weather':return{current:{temperature_2m:27.2,apparent_temperature:29.4,relative_humidity_2m:72,weather_code:0,is_day:1}};
      case'meeting_list':return{folder:'/Users/a/Documents/Sora Recordings',items:[],consent_seen:true};
      case'meeting_scan':return{isolation:true,build:1,candidates:[]};
      case'app_version':return'1.2.2';
      case'permissions_state':return{screen:false,microphone:true,disk:window.__calls.some(c=>c.name==='permission_ask'&&c.args.what==='disk'),accessibility:false};
      case'startup_enabled':return true;
      case'window_visible':return true;
      case'notch_displays':return[{id:'a',label:'Built-in',primary:true},{id:'b',label:'External',primary:false}];
      case'agent_capabilities':case'send_files':case'send_add':return[];
      case'agent_hooks':return{claude_code:false,codex:false,stale:[]};
      case'wa_state':return{state:'off',qr:null,me:'',error:''};
      case'ai_status':return{on:true,parts,hardware:{ram_gb:16,free_ram_gb:8,cores:8,avx2:true,disk_free_gb:100,on_battery:false},selected:{transcript:'asr-1.7b',summary:'qwen35-4b'},recommend:{tier:'Pro',transcript:'asr-1.7b',summary:'qwen35-4b',notes:[]},job:null};
      case'cloud_ai_get':return{on:false,provider:'claude',model:'',url:'',has_key:false,ready:false,label:'Claude'};
      default:return null;
    }}}};
};
(async()=>{
  await new Promise(r=>server.listen(0,'127.0.0.1',r));
  const base=`http://127.0.0.1:${server.address().port}/`;
  const [safari,chrome]=await Promise.all([webkit.launch(),chromium.launch({channel:process.env.PW_CHANNEL||'chrome'})]);
  const open=async(browser,ua,url,viewport)=>{const c=await browser.newContext({viewport,deviceScaleFactor:2,...(ua?{userAgent:ua}:{})}),p=await c.newPage();p.errors=[];p.on('pageerror',e=>p.errors.push(e.message));await p.addInitScript(mock,parts);await p.goto(base+url);await p.evaluate(()=>document.fonts.ready);return p};
  // ---- Settings
  const size={width:900,height:700};
  const [mac,win]=await Promise.all([open(safari,MAC,'settings.html',size),open(chrome,null,'settings.html',size)]);
  for(const p of [mac,win])await p.waitForFunction(()=>!document.querySelector('#maximize-toggle').disabled);
  const read=p=>p.evaluate(()=>[...document.querySelectorAll('.panel')].map(s=>({section:s.id,groups:[...s.querySelectorAll('.group-title')].map(t=>t.textContent.trim()),rows:[...s.querySelectorAll('.row')].filter(r=>r.id!=='uninstall-row').map(r=>r.querySelector('strong')?.textContent.trim()||r.textContent.trim())})));
  const [m,w]=await Promise.all([read(mac),read(win)]);
  assert.deepEqual(await mac.locator('.tab').allTextContents().then(l=>l.map(t=>t.trim())),['General','Notch','AI Agent','Meeting','Chat']);
  const EXTRA=['Full Disk Access','Screen & System Audio Recording','Microphone','Accessibility','Local Network'];
  m.forEach((s,i)=>{
    assert.deepEqual(s.groups.filter(g=>g!=='macOS permissions'),w[i].groups,s.section);
    assert.deepEqual(s.rows.filter(r=>!EXTRA.includes(r)).map(r=>r==='Open at login'?'Start with Windows':r),w[i].rows,s.section);
  });
  assert.deepEqual(m.flatMap(s=>s.rows).filter(r=>EXTRA.includes(r)).sort(),[...EXTRA,...EXTRA.slice(0,3)].sort(),'the permissions macOS asks for');
  assert.equal(await mac.locator('#shortcut-record').textContent(),'⌃⌥Space');
  for(const s of ['general','notch','agent','meeting','chats']){
    await mac.locator(`.tab[data-section=${s}]`).click();
    const text=await mac.locator('#content').innerText();
    assert.doesNotMatch(text,/\bPC\b|Windows|Ctrl/,s);
    await mac.waitForTimeout(400);await mac.screenshot({path:path.join(artifacts,`mac-settings-${s}.png`)});
  }
  assert.deepEqual(await mac.locator('#pkgs-bundles .pkg-card strong').allTextContents(),['Lite','Pro'],'the packages of Windows');
  // Every choice is there and saves: the mascot, the notch's place, Game Mode, and a size.
  await mac.locator('.tab[data-section=notch]').click();
  await mac.locator('#mascot-head button[data-v=square]').click();
  await mac.locator('#position-seg button[data-v=left]').click();
  await mac.locator('#game-mode-seg button[data-v=always]').click();
  await mac.locator('#display-seg button').nth(1).click();
  await mac.waitForFunction(()=>{const p=window.__calls.filter(c=>c.name==='set_desktop_preferences').pop()?.args.preferences;return p?.mascot.head==='square'&&p.notch_position==='left'&&p.game_mode==='always'&&p.notch_display==='b'});
  await mac.locator('.tab[data-section=chats]').click();
  // What macOS already allows says so; asking for the rest goes through Sora, and the answer shows everywhere.
  const allowed=()=>mac.evaluate(()=>[...document.querySelectorAll('[data-allow]')].map(b=>b.dataset.allow+' '+b.textContent));
  assert.deepEqual((await allowed()).slice(0,5),['screen Allow','microphone Allowed','disk Allow','accessibility Allow','network Open']);
  await mac.locator('#panel-chats .row',{hasText:'Full Disk Access'}).getByRole('button').click();
  await mac.waitForFunction(()=>[...document.querySelectorAll('[data-allow=disk]')].every(b=>b.textContent==='Allowed'&&b.disabled));
  assert.equal(await win.locator('[data-allow]').count(),0,'nothing of this on Windows');
  // Indonesian: the Mac's own words are translated too.
  await mac.locator('.tab[data-section=general]').click();await mac.locator('#lang-seg button[data-v=id]').click();
  assert.match(await mac.locator('#panel-general').innerText(),/Buka saat login/);
  assert.match(await mac.locator('#panel-notch').evaluate(e=>e.textContent),/Saat Mac tidak dipakai selama/);
  assert.deepEqual(mac.errors,[]);assert.deepEqual(win.errors,[]);
  // ---- the panel, with and without a camera housing
  const view={width:760,height:420};
  for(const [name,camera] of [['panel',''],['panel-camera','&camera=1']]){
    const [a,b]=await Promise.all([open(safari,MAC,`index.html?panel=1&scale=1&tab=home${camera}`,view),open(chrome,null,`index.html?panel=1&scale=1&tab=home${camera}`,view)]);
    for(const p of [a,b])await p.waitForFunction(()=>window.__calls.some(c=>c.name==='panel_ready'),null,{timeout:5000});
    // The notch itself is the black behind the page; here the page stands alone.
    for(const p of [a,b]){await p.addStyleTag({content:'html{background:#000}'});await p.evaluate(()=>window.__emit('panel-show'));}
    const tabs=await a.evaluate(()=>[...document.querySelectorAll('[data-tab]')].filter(t=>t.offsetWidth).map(t=>t.dataset.tab));
    assert.deepEqual(tabs,await b.evaluate(()=>[...document.querySelectorAll('[data-tab]')].filter(t=>t.offsetWidth).map(t=>t.dataset.tab)),'the same tabs');
    assert.ok(tabs.length>=4&&tabs.includes('send'),String(tabs));
    assert.equal(await a.evaluate(()=>getComputedStyle(document.querySelector('#notch')).backgroundColor),'rgba(0, 0, 0, 0)','the notch behind the page gives the black, so it joins the housing');
    for(const t of tabs){
      for(const p of [a,b])await p.evaluate(t=>document.querySelector(`[data-tab="${t}"]`).click(),t);
      await a.waitForTimeout(500);
      const text=await a.evaluate(()=>document.body.innerText);
      assert.doesNotMatch(text,/\bPC\b|Windows/,t);
      // AirDrop: only a Mac has it, and starts with it.
      if(t==='send')for(const [p,first] of [[a,'AirDrop'],[b,'LocalSend']]){assert.equal(await p.locator('#send-via').textContent(),first);assert.equal(await p.locator('#method-menu button').first().textContent(),first)}
      for(const [p,os] of [[a,'mac'],[b,'win']])await p.screenshot({path:path.join(artifacts,`mac-${name}-${t}-${os}.png`)});
    }
    // A page that gets no frames (its window is still hidden) still says it is ready.
    assert.deepEqual(a.errors,[]);assert.deepEqual(b.errors,[]);
  }
  const hidden=await (async()=>{const c=await safari.newContext({viewport:view,userAgent:MAC}),p=await c.newPage();await p.addInitScript(mock,parts);await p.addInitScript(()=>{window.requestAnimationFrame=()=>0});await p.goto(base+'index.html?panel=1&scale=1&tab=home');return p})();
  await hidden.waitForFunction(()=>window.__calls.some(c=>c.name==='panel_ready'),null,{timeout:5000,polling:100});
  await Promise.all([safari.close(),chrome.close()]);server.close();console.log('mac-ui: PASS');
})().catch(e=>{console.error(e);process.exit(1)});
