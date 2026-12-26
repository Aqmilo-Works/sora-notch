// An isolated notch-size fixture. No OS cursor, clipboard or network peers are used.
const fs=require('node:fs'),path=require('node:path'),http=require('node:http'),assert=require('node:assert/strict');
const {chromium}=require('playwright'),ui=path.resolve(__dirname,'../ui');
// On a Mac: AirDrop comes first, needs no device picked here, and its end (sent, closed, failed) arrives as an event.
async function airdrop(b,url){
 const page=await b.newPage({viewport:{width:720,height:234},userAgent:'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)'}),errors=[];page.on('pageerror',e=>errors.push(e.message));await page.goto(url);
 await page.evaluate(async()=>{
   const listeners={};window.__TAURI__={event:{listen:(n,cb)=>listeners[n]=cb}};window.__fire=(n,p)=>listeners[n]({payload:p});
   window.queue=['a.jpg','b.pdf','c.mov'].map(name=>({path:'/'+name,name,size:2048,available:true,directory:false}));
   const {createSend}=await import('./send.js');document.querySelector('#send').classList.add('active');
   const send=createSend(async(n,args)=>{
     if(n==='send_list')return window.queue;if(n==='send_remove'){window.queue=window.queue.filter(f=>!args.paths.includes(f.path));return window.queue}
     if(n==='send_scan'){window.scans=(window.scans||0)+1;return[]}if(n==='peer_state')return{on:false,contacts:[],pair:null};
     if(n==='airdrop_send'){window.dropped=(window.dropped||[]).concat([args.paths]);if(window.dropError)throw window.dropError;return null}
     return null},async()=>[]);window.send=send;send.enter();
 });
 await page.waitForFunction(()=>document.querySelector('#send-name').textContent!=='Choose files');
 const text=q=>page.locator(q).textContent();
 assert.deepEqual([await text('#send-via'),await text('#send-alias')],['AirDrop','iPhone, iPad or Mac'],'the way a new Mac starts with');
 await page.click('#send-source');if(await text('#send-count')!=='3 selected')await page.click('#send-all');await page.keyboard.press('Escape');
 await page.click('#send-peer');await page.waitForSelector('.air-hint');assert.equal(await page.locator('.radar .ring').first().isHidden(),true,'nothing pulses: Sora looks for nobody here');
 assert.deepEqual([await page.locator('#send-scan').isHidden(),await page.locator('#send-manual').isHidden()],[true,true]);assert.equal(await page.evaluate(()=>window.scans||0),0,'no LocalSend search either');
 await page.click('#method-button');assert.deepEqual(await page.locator('#method-menu button').allTextContents(),['AirDrop','LocalSend','Quick Share','QR Code','Contact']);
 await page.screenshot({path:path.join(__dirname,'artifacts','send-airdrop-menu.png')});await page.click('#method-menu button[data-method=airdrop]');await page.keyboard.press('Escape');
 assert.equal(await page.locator('#send-go').isDisabled(),false);await page.click('#send-go');await page.waitForFunction(()=>window.dropped?.length===1);
 assert.deepEqual((await page.evaluate(()=>window.dropped[0])).sort(),['/a.jpg','/b.pdf','/c.mov']);assert.match(await text('#send-note'),/AirDrop window/);
 await page.screenshot({path:path.join(__dirname,'artifacts','send-airdrop.png')});
 // Closed without sending: everything stays, and it can start again at once.
 await page.evaluate(()=>window.__fire('airdrop',{sent:false,paths:window.dropped[0],error:null}));assert.equal(await text('#send-note'),'');assert.equal(await page.locator('#send-go').isDisabled(),false);
 await page.evaluate(()=>window.__fire('airdrop',{sent:false,paths:window.dropped[0],error:'It broke.'}));assert.equal(await text('#send-note'),'It broke.');
 await page.evaluate(()=>window.dropError='AirDrop is not available. Turn on Wi-Fi and Bluetooth, then try again.');await page.click('#send-go');await page.waitForFunction(()=>/Bluetooth/.test(document.querySelector('#send-note').textContent));
 await page.evaluate(()=>{window.dropError=null});await page.click('#send-go');await page.waitForFunction(()=>window.dropped.length===3);
 await page.evaluate(()=>window.__fire('airdrop',{sent:true,paths:window.dropped[2],error:null}));await page.waitForFunction(()=>document.querySelector('#send-note').textContent==='Sent 3 files');
 assert.equal(await page.evaluate(()=>window.queue.length),0,'sent files leave Send');
 assert.deepEqual(errors,[]);await page.close();
}
async function run(){
 const section=fs.readFileSync(path.join(ui,'index.html'),'utf8').split('<section id="send"')[1].split('<section id="location-editor"')[0];
 const server=http.createServer((req,res)=>{if(req.url==='/'){res.setHeader('Content-Type','text/html');res.end('<body style="margin:0;background:#090b0a;color:white;font:13px Segoe UI"><style>button{background:none;border:0;color:inherit;cursor:pointer}</style><link rel="stylesheet" href="send.css"><link rel="stylesheet" href="peer.css"><main id="notch"><div class="panel-layout"><header><button id="share-disconnect" class="pill-button hidden">Disconnect</button><button id="peer-off" class="icon-button" type="button" aria-label="Turn off Direct Transfer" hidden>o</button><span class="info-wrap">i</span></header><section id="send"'+section+'</div></main>');return}
 const p=path.join(ui,req.url);if(!p.startsWith(ui+path.sep)||!fs.existsSync(p)){res.writeHead(404).end();return}res.setHeader('Content-Type',p.endsWith('.css')?'text/css':'application/javascript');res.end(fs.readFileSync(p))});
 await new Promise(r=>server.listen(0,'127.0.0.1',r));let b;
 try{
   b=await chromium.launch({channel:'chrome',headless:true});const page=await b.newPage({viewport:{width:720,height:234}});const errors=[];page.on('pageerror',e=>errors.push(e.message));await page.goto('http://127.0.0.1:'+server.address().port);
   await page.evaluate(async()=>{
     const {createSend}=await import('./send.js');const listeners={};window.__TAURI__={event:{listen:(name,cb)=>listeners[name]=cb}};window.__fire=(n,p)=>listeners[n]({payload:p});
     window.queue=Array.from({length:80},(_,i)=>({path:'item-'+i,name:'Field recording — '+i+'.wav',size:1024+i,available:true,directory:false}));
     document.querySelector('#send').classList.add('active');const send=createSend(async(n,args)=>{
       if(n==='file_thumbnail')return null;if(n==='send_list')return window.queue;if(n==='send_remove'){window.queue=window.queue.filter(f=>!args.paths.includes(f.path));return window.queue}
       if(n==='send_add'){for(const p of args.paths)if(!window.queue.some(f=>f.path===p))window.queue.push({path:p,name:p,size:5,available:true,directory:false});return window.queue}if(n==='send_scan'){window.scans=(window.scans||0)+1}if(n==='send_scan')return [{id:'test',alias:'Studio phone',address:'192.168.1.8:53317',protocol:'https'}];
       if(n==='web_share_start'){window.shared=args;window.starts=(window.starts||0)+1;return {url:'https://192.168.1.5:50000/s/x',code:'123456',width:21,modules:Array.from({length:441},(_,i)=>(i*7%3===0)?'1':'0').join(''),seconds:900,trusted:false}}
       if(n==='web_share_state')return window.shareState??null;
       if(n==='peer_state')return window.peer??{on:false,contacts:[],pair:null};
       if(n==='peer_enable'){window.enables=(window.enables||0)+1;window.peer={on:args.on,contacts:window.contacts||[],pair:null};listeners.peer?.({payload:{kind:'state',data:null}});if(window.slow)await new Promise(r=>window.release=r);return null}
       if(n==='peer_online')return args.id!=='mac';
       if(n==='peer_invite')return {code:'sora1.'+'1021c1f2'.repeat(8)+'.'+'ab'.repeat(14)+'9af3',seconds:600};
       if(n==='panel_tall'){window.tallPx=args.px;return null}
       if(n==='peer_add'){window.adds=(window.adds||0)+1;if(window.addSlow)await new Promise(r=>setTimeout(r,500));if(window.addError)throw 'That is this computer’s own code.';window.added=args.code;return null}
       if(n==='peer_confirm'){window.confirmed=args;return null}
       if(n==='peer_cancel'){window.cancelled=true;return null}
       if(n==='peer_send'){window.peerSent=args;await new Promise((ok,no)=>{window.peerDone=ok;window.peerFail=no});return args.paths}
       if(n==='web_share_open'){window.opened=args.device;return null}
       if(n==='web_share_decide'){window.decided=args.accept;return null}if(n==='web_share_reset'){window.reset=true;return null}if(n==='web_share_stop'){window.stopped=true;return null}
       if(n==='send_files'){window.selectedPaths=args.paths;listeners['send-progress']({payload:{index:1,files:80,name:'Field recording',sent:100,total:1000}});await new Promise(r=>window.finish=r);return {completed:args.paths.slice(0,2),skipped:78,error:null}}
     },async()=>[]);window.send=send;send.enter();
   });
   await page.waitForFunction(()=>document.querySelector('#send-name').textContent!=='Choose files');await page.click('#send-source');assert.equal(await page.locator('.batch-row').count(),80);await page.click('#send-all');
   assert.equal(await page.locator('#send-count').textContent(),'80 selected');
   assert(await page.locator('#send-list').evaluate(e=>e.scrollWidth>e.clientWidth&&e.scrollHeight<=e.clientHeight+1),'file cards scroll sideways, never down');
   await page.keyboard.press('Escape');await page.click('#send-peer');await page.waitForFunction(()=>window.scans>=1);await page.waitForSelector('.bubble');assert.equal(await page.evaluate(()=>window.scans),1,'the devices look around by themselves on opening');assert.match(await page.locator('#send-scan').textContent(),/Scan/);await page.click('#send-scan');await page.click('.bubble');await page.waitForFunction(()=>document.querySelector('#send-sheet').hidden);
   await page.click('#send-go');await page.waitForFunction(()=>window.selectedPaths?.length===80&&document.querySelector('#send-meter').value===100);
   await page.evaluate(()=>window.finish());await page.waitForFunction(()=>document.querySelector('#send-note').textContent.includes('78 declined'));
   await page.click('#send-source');assert.equal(await page.locator('.batch-row').count(),78,'sent files leave Send');assert.equal(await page.locator('.batch-row input:checked').count(),78);
   await page.keyboard.press('Escape');await page.evaluate(()=>window.send.add(['from-tray.pdf']));await page.click('#send-source');
   assert.equal(await page.locator('.batch-row').count(),79);assert(await page.locator('.batch-row input[value="from-tray.pdf"]').isChecked(),'Send to… selects the file');
   // QR Code: chosen from the method menu; then scan, devices, an offer from the phone, progress, a new QR after use, instant disconnect.
   const fire=(kind,data)=>page.evaluate(([k,d])=>window.__fire('web-share',{kind:k,data:d}),[kind,data]);
   await page.keyboard.press('Escape');await page.click('#send-peer');
   // Enter IP is a view of its own (the radar goes away, nothing moves); its error stays inside it and is gone with the sheet.
   assert.equal(await page.locator('.radar-info').count(),0,'no (i) on the radar');assert.equal(await page.locator('.radar-hint').count(),0,'no hint text on the radar');
   const noteBefore=await page.locator('#send-note').textContent();await page.click('#send-manual');assert.equal(await page.locator('#send-list').isHidden(),true);assert.equal(await page.locator('#send-ip-form').isVisible(),true);await page.fill('#send-ip','10.0.0.9');await page.press('#send-ip','Enter');
   await page.waitForFunction(()=>document.querySelector('#send-ip-error').textContent!=='');assert.equal(await page.locator('#send-note').textContent(),noteBefore,'the IP error is not on the tile');
   await page.click('#send-manual');assert.equal(await page.locator('#send-list').isVisible(),true,'Devices brings the radar back');
   assert.equal(await page.locator('#method-menu').isHidden(),true,'the menu opens on a click only');await page.click('#method-button');
   assert.deepEqual(await page.locator('#method-menu button').allTextContents(),['LocalSend','Quick Share','QR Code','Contact']);
   await page.click('#method-menu button[data-method=browser]');assert.equal(await page.locator('#method-name').textContent(),'QR Code');assert.equal(await page.locator('#method-menu').isHidden(),true,'picking closes the menu');
   assert.equal(await page.locator('#send-scan').isHidden(),true);assert.equal(await page.locator('#send-manual').isHidden(),true);
   const title=()=>page.locator('#send-sheet-title').textContent();assert.equal(await title(),'QR Transfer','the title follows the way while the sheet is open');await page.keyboard.press('Escape');await page.click('#send-peer');assert.equal(await title(),'QR Transfer','and when it opens');await page.keyboard.press('Escape');
   assert.equal(await page.locator('#send-via').textContent(),'QR Code');assert.equal(await page.locator('#send-go').isDisabled(),false,'no device needed');
   // Nothing picked: the QR still starts, as a page that only receives (phone to PC).
   await page.click('#send-source');await page.click('#send-all');if(await page.locator('#send-count').textContent()!=='0 selected')await page.click('#send-all');await page.click('#send-done');
   assert.equal(await page.locator('#send-go').isDisabled(),false,'QR needs no files');await page.click('#send-peer');assert.equal(await page.locator('.role-pill').count(),0,'no Sender / Receiver choice');await page.click('#send-done');await page.waitForFunction(()=>!document.querySelector('#send-share').hidden);await page.keyboard.press('Escape');
   assert.equal(await page.locator('#send-name').textContent(),'Receive from phone');assert.equal(await page.locator('#send-go').getAttribute('aria-label'),'Receive files');
   await page.click('#send-source');await page.click('#send-all');await page.click('#send-done');assert.equal(await page.locator('#send-go').isDisabled(),false,'Sender with files can start');
   await page.click('#send-go');await page.waitForFunction(()=>!document.querySelector('#send-share').hidden);
   assert.equal(await page.locator('#send-code').textContent(),'123 456');assert.match(await page.locator('#send-share-note').textContent(),/router blocks/,'says why the phone will warn');assert.deepEqual(await page.evaluate(()=>Object.keys(window.shared)),['paths'],'starting needs only the files: the PC decides about anything coming back');
   {const px=await page.evaluate(()=>{const c=document.querySelector('#send-qr'),g=c.getContext('2d'),m=+c.dataset.px,at=(x,y)=>[...g.getImageData(x*m+(m>>1),y*m+(m>>1),1,1).data.slice(0,3)].join();return {quiet:at(0,0),corner:at(4,4),px:m,w:c.width}});assert.equal(px.quiet,'255,255,255');assert.equal(px.corner,'0,0,0','the QR is black on white whatever the page CSS');assert.equal(px.w,px.px*29)}
   assert.equal(await page.locator('#send-sheet .sheet-head').isHidden(),true);assert.equal(await page.locator('#share-disconnect').isVisible(),true,'Disconnect is in the header');assert.equal(await page.evaluate(()=>getComputedStyle(document.querySelector('#send-sheet')).backgroundColor),'rgba(0, 0, 0, 0)','no box behind the QR view');assert.equal(await page.locator('#send-allow').count(),0,'receiving needs no switch');
   assert.equal(await page.locator('#share-devices .share-none').textContent(),'Nobody yet');
   await fire('connected',{devices:['iPhone','Pixel 8']});assert.deepEqual(await page.locator('.share-device b').allTextContents(),['iPhone','Pixel 8']);assert.equal(await page.locator('#share-reset').isVisible(),true);
   await fire('code',{info:{url:'https://x',code:'222333',width:21,modules:'1'.repeat(441),seconds:60,open:false}});assert.equal(await page.locator('#send-code').textContent(),'••• •••','the code is hidden once somebody is in');await page.click('#share-add');
   await fire('code',{info:{url:'https://x',code:'123456',width:21,modules:'1'.repeat(441),seconds:60,open:true}});assert.equal(await page.locator('#send-code').textContent(),'123 456');
   await fire('offer',{offer:{count:32,total:4400000,names:['a.jpg'],device:'iPhone'}});assert.equal(await page.locator('#send-share').getAttribute('data-state'),'offer');
   assert.equal(await page.locator('#offer-title').textContent(),'iPhone');assert.equal(await page.locator('#send-code').textContent(),'123 456','the code stays as the eye left it while a phone asks');assert.equal(await page.locator('#offer-detail').textContent(),'32 files · 4.2 MB');
   await page.locator('#send-share').screenshot({path:require('path').join(__dirname,'artifacts','send-share-offer.png')});
   await page.click('#offer-decline');await page.waitForFunction(()=>window.decided===false);assert.equal(await page.locator('#send-code').textContent(),'123 456','and back after the answer');assert.equal(await page.locator('#send-share').getAttribute('data-state'),'idle','Reject goes back to the code');
   await fire('offer',{offer:{count:32,total:4400000,names:['a.jpg'],device:'iPhone'}});await page.click('#offer-accept');await page.waitForFunction(()=>window.decided===true);
   assert.equal(await page.locator('#send-share').getAttribute('data-state'),'receive');await fire('progress',{done:23,total:100,name:'a.jpg'});
   assert.equal(await page.locator('#recv-pct').textContent(),'23%');assert.match(await page.locator('#recv-label').textContent(),/Receiving 32 files/);
   await page.locator('#send-share').screenshot({path:require('path').join(__dirname,'artifacts','send-share-receiving.png')});
   await fire('progress',{done:100,total:100,name:'a.jpg'});assert.equal(await page.locator('#recv-label').textContent(),'Received');
   assert.equal(await page.locator('#code-eye').count(),0,'no hide-code control');
   await fire('code',{info:{url:'https://x',code:'111222',width:21,modules:'1'.repeat(441),seconds:60}});assert.equal(await page.locator('#send-code').textContent(),'111 222','a new code replaces the old one at once');
   await fire('received',{});assert.equal(await page.locator('#send-share').getAttribute('data-state'),'idle');assert.match(await page.locator('#send-share-note').textContent(),/Received 32 files/);assert.equal(await page.locator('.share-device').count(),2,'the phones stay connected');
   await fire('rotated',{info:{url:'https://x',code:'654321',width:21,modules:'1'.repeat(441),seconds:900}});await page.waitForFunction(()=>document.querySelector('#send-code').textContent==='654 321');
   assert.equal(await page.locator('#send-share').getAttribute('data-state'),'idle');assert.equal(await page.locator('#share-devices .share-none').count(),1,'everybody is out after the code is replaced');assert.match(await page.locator('#send-share-note').textContent(),/New QR and code/);
   await page.locator('#send-share').screenshot({path:require('path').join(__dirname,'artifacts','send-share.png')});
   await fire('connected',{devices:['iPhone']});await page.click('.share-device');await page.waitForFunction(()=>window.opened==='iPhone');await page.click('#share-reset');await page.waitForFunction(()=>window.reset===true);
   await page.keyboard.press('Escape');await page.waitForFunction(()=>document.querySelector('#send-sheet').hidden);
   // The panel slept while the link changed: showing it again draws the QR and code that are valid now, and the arrow reopens that link.
   await page.evaluate(()=>{window.shareState={info:{url:'https://y',code:'999888',width:21,modules:'0'.repeat(441),seconds:60,trusted:false},devices:[],offer:null};window.send.shown()});
   await page.waitForFunction(()=>document.querySelector('#send-code').textContent==='999 888');
   const before=await page.evaluate(()=>window.starts);await page.click('#send-go');await page.waitForFunction(()=>!document.querySelector('#send-share').hidden);
   assert.equal(await page.evaluate(()=>window.starts),before,'a live link is reopened, not replaced');assert.equal(await page.locator('#send-code').textContent(),'999 888');
   // It ended while the panel slept: the arrow makes a new one instead of showing the dead QR.
   await page.keyboard.press('Escape');await page.evaluate(()=>{window.shareState=null;window.send.shown()});await page.waitForTimeout(50);
   await page.click('#send-go');await page.waitForFunction(n=>window.starts===n&&!document.querySelector('#send-share').hidden,before+1);assert.equal(await page.locator('#send-code').textContent(),'123 456');
   await page.click('#share-disconnect');await page.waitForFunction(()=>window.stopped===true&&document.querySelector('#send-sheet').hidden);
   // Sora Contact: its own full view. Off until turned on, add by code, compare the number, a plane for the transfer.
   {const view=page.locator('#contact-view'),shot=n=>page.locator('#notch').screenshot({path:path.join(__dirname,'artifacts','send-contact-'+n+'.png')});
     const peer=(kind,data)=>page.evaluate(([k,d])=>window.__fire('peer',{kind:k,data:d}),[kind,data]);
     const screen=async(name,height)=>{await page.waitForSelector('#contact-view[data-screen='+name+']');await page.waitForFunction(h=>document.querySelector('#notch').style.getPropertyValue('--sh-h')===h+'px'&&window.tallPx===h-234,height)};
     const usable=()=>page.evaluate(()=>[...document.querySelectorAll('#contact-view .pc-below')].filter(e=>getComputedStyle(e).visibility==='visible').map(e=>e.innerText.replace(/\s+/g,' ').trim()).join('|'));
     const flight=state=>page.waitForSelector('#contact-view .pc-flight[data-state='+state+']');
     const headline=state=>page.locator('#contact-view .pc-big[data-for='+state+'] b').textContent();
     const words=state=>page.locator('#contact-view .pc-big[data-for='+state+'] small').textContent();
     // Nothing of the view sticks out of the notch.
     const inside=async name=>assert.deepEqual(await page.evaluate(()=>{const n=document.querySelector('#contact-view').getBoundingClientRect();return [...document.querySelectorAll('#contact-view button,#contact-view input,#contact-view .pc-face,#contact-view .pc-name,#contact-view .pc-digits')].filter(e=>e.offsetParent&&getComputedStyle(e).visibility==='visible'&&!e.closest('.pc-grid')).filter(e=>{const r=e.getBoundingClientRect();return r.bottom>n.bottom+.5||r.right>n.right+.5||r.left<n.left-.5}).map(e=>e.className)}),[],name);
     await page.setViewportSize({width:720,height:420});
     await page.addStyleTag({content:'#notch{position:relative;width:720px;height:var(--sh-h,234px);margin:0;overflow:hidden;background:#050506}'});
     await page.evaluate(()=>{window.contacts=[{id:'pc',name:'Laptop Kantor'},{id:'mac',name:'MacBook Rina'}];window.send.enter()});
     await page.click('#send-peer');await page.click('#method-button');await page.click('#method-menu button[data-method=contact]');
     await screen('off',294);assert.equal(await page.locator('#notch .info-wrap').evaluate(e=>getComputedStyle(e).display),'none','no (i) with Contact picked');assert.deepEqual(await page.evaluate(()=>[getComputedStyle(document.querySelector('#send')).visibility,getComputedStyle(document.querySelector('#notch header')).visibility,Math.round(document.querySelector('#contact-view').getBoundingClientRect().width)]),['hidden','visible',674],'the tab row stays, Send is behind the card');assert.equal(await view.locator('.pc-middle .pc-pill').textContent(),'Turn on');assert.equal(await page.locator('#peer-off').isHidden(),true);assert.equal(await page.locator('#send-sheet').isHidden(),true,'its own view, not the sheet');await inside('off');await page.waitForTimeout(2300);await shot('off');
     // Off: the face sleeps.
     const dozing=()=>page.evaluate(()=>[document.querySelectorAll('#contact-view .pc-middle .pc-face.sleep').length,document.querySelectorAll('#contact-view .pc-middle .pc-zz span').length]);assert.deepEqual(await dozing(),[1,3]);
     await page.evaluate(()=>{window.slow=true});await view.locator('.pc-middle .pc-pill').click();assert.equal(await view.locator('.pc-middle .pc-pill').textContent(),'Turning on…');assert.equal(await view.locator('.pc-middle .pc-pill').isDisabled(),true,'no second click');assert.deepEqual(await dozing(),[0,0],'awake while turning on');
     await page.waitForTimeout(250);assert.equal(await view.getAttribute('data-screen'),'off','stays on Turning on until it is really on');
     await view.locator('.pc-middle .pc-pill').click({force:true});assert.equal(await page.evaluate(()=>window.enables),1);await page.evaluate(()=>{window.slow=false;window.release()});await screen('few',294);
     await page.waitForFunction(()=>document.querySelector('#contact-view .pc-tile[data-id=pc].online'));
     assert.equal(await view.locator('.pc-count,.pc-search,.pc-bar').count(),0,'no counter, no search');assert.deepEqual([await view.locator('.pc-title').textContent(),await view.locator('.pc-way-button').textContent(),await page.locator('#method-name').textContent()],['Direct Transfer','Contact','Contact']);
     assert.deepEqual(await page.evaluate(()=>[document.querySelector('#peer-off').hidden,getComputedStyle(document.querySelector('#notch .info-wrap')).display]),[false,'none'],'Turn off takes the place of (i)');
     assert.equal(await view.locator('.pc-head .pc-back').isHidden(),true);
     assert.deepEqual(await view.locator('.pc-nm').allTextContents(),['Add','Laptop Kantor','MacBook Rina'],'reachable first');await page.waitForTimeout(700);await inside('list');await shot('list');
     // Twelve more: the grid, scrolling.
     await page.evaluate(()=>{window.peer.contacts=window.contacts.concat(Array.from({length:12},(_,i)=>({id:'x'+i,name:'Studio '+i})))});await peer('state',null);await screen('list',382);
     assert.equal(await view.locator('.pc-tile').count(),15);await page.waitForTimeout(600);await inside('many');await shot('many');
     await page.evaluate(()=>{window.peer.contacts=window.contacts});await peer('state',null);await screen('few',294);
     // Nobody yet: a stack of faces and a plus, bare on the card, and either way in adds.
     await page.evaluate(()=>{window.peer.contacts=[]});await peer('state',null);await screen('empty',294);
     assert.equal(await view.locator('.pc-middle .pc-pill').count(),0,'the plus is the way to add');assert.equal(await view.locator('.pc-plus').evaluate(e=>getComputedStyle(e).animationName),'pc-beat');
     assert.deepEqual([await view.locator('.pc-stack .pc-face').count(),await view.locator('.pc-crowd .pc-plus').count(),await view.locator('.pc-crowd').evaluate(e=>[getComputedStyle(e).backgroundColor,getComputedStyle(e).borderTopWidth].join())],[4,1,'rgba(0, 0, 0, 0),0px']);
     await page.waitForTimeout(500);await inside('empty');await shot('empty');
     // As much room above the faces (under the head line) as under the words.
     const [over,under]=await page.evaluate(()=>{const r=q=>document.querySelector('#contact-view'+q).getBoundingClientRect();return [r(' .pc-crowd').top-r(' .pc-head').bottom,r('').bottom-r(' .pc-middle strong').bottom]});assert.ok(Math.abs(over-under)<=2&&over>=18,'balanced: '+[over,under]);
     const off=await page.evaluate(()=>{const mid=q=>{const r=document.querySelector('#contact-view'+q).getBoundingClientRect();return r.left+r.width/2};return [mid(' .pc-stack')-mid(''),mid(' .pc-middle strong')-mid('')]});assert.ok(off.every(d=>Math.abs(d)<=1),'the faces and the words are on the middle: '+off);
     await view.locator('.pc-way-button').click();assert.ok(await page.evaluate(()=>{const r=q=>document.querySelector('#contact-view'+q).getBoundingClientRect();return r(' .pc-menu').bottom<=r('').bottom-4}),'the way menu fits the short card');await view.locator('.pc-way-button').click();await view.locator('.pc-crowd').click();await screen('share',433);await view.locator('.pc-head .pc-back').click();await screen('empty',294);
     await page.evaluate(()=>{window.peer.contacts=window.contacts});await peer('state',null);await screen('few',294);
     // Add: the invite on one tab, theirs on the other.
     await view.locator('.pc-add').click();await screen('share',433);assert.equal(await view.locator('.pc-head .pc-back').isVisible(),true,'Back sits beside Done');
     await view.locator('.pc-head .pc-back').click();await screen('few',294);await view.locator('.pc-add').click();await screen('share',433);await page.waitForFunction(()=>document.querySelector('#contact-view .pc-code strong').textContent.startsWith('sora1.1021c1f2'));
     assert.match(await view.locator('.pc-code strong').textContent(),/^sora1\.1021c1f2 ••• 9af3$/);assert.match(await view.locator('.pc-left').textContent(),/^Works once · (10:00|9:5\d) left$/);await page.waitForTimeout(600);await inside('share');await shot('share');
     const popping=()=>view.locator('.pc-ticket').evaluate(e=>e.getAnimations().some(a=>a.playState==='running'&&a.currentTime<a.effect.getComputedTiming().endTime));
     await view.locator('.pc-copy').click();await page.waitForTimeout(60);assert.equal(await popping(),false,'Copy does not pop the ticket again');
     await page.waitForTimeout(2000);assert.equal(await popping(),false);
     const still=()=>page.evaluate(()=>['.pc-seg','.pc-steps'].map(q=>Math.round(document.querySelector('#contact-view '+q).getBoundingClientRect().top)));const onShare=await still();
     await view.locator('.pc-seg button[data-tab=enter]').click();await screen('enter',340);assert.equal((await still())[0],onShare[0],'the tab switch stays put');
     await view.locator('.pc-seg button[data-tab=share]').click();await screen('share',433);await page.waitForTimeout(30);assert.equal(await popping(),false,'the ticket pops only when Add opens');
     await view.locator('.pc-seg button[data-tab=enter]').click();await screen('enter',340);assert.equal(await view.locator('.pc-connect').isDisabled(),true);
     await view.locator('.pc-field').fill('sora1.xyz.123456');assert.equal(await view.locator('.pc-connect').isEnabled(),true);await inside('enter');await shot('enter');
     // A refusal is read between the field and the steps, on top of neither.
     // While it tries and after it is refused: the same face and field, in the same places, still typing in the field.
     await view.locator('.pc-field').focus();await page.keyboard.press('End');await page.waitForTimeout(500);
     const row=()=>page.evaluate(()=>{const f=document.querySelector('#contact-view .pc-field'),at=q=>{const r=document.querySelector('#contact-view '+q).getBoundingClientRect();return [Math.round(r.left),Math.round(r.top),Math.round(r.width)].join()};return {face:at('.pc-enter .pc-face'),field:at('.pc-field'),button:at('.pc-connect'),same:f.dataset.mark==='kept'&&document.querySelector('#contact-view .pc-enter .pc-face').dataset.mark==='kept',typing:document.activeElement===f}});
     await page.evaluate(()=>{for(const e of document.querySelectorAll('#contact-view .pc-field,#contact-view .pc-enter .pc-face'))e.dataset.mark='kept';window.addError=true;window.addSlow=true});
     const rowBefore=await row();await view.locator('.pc-connect').click();await page.waitForTimeout(150);
     assert.equal(await view.locator('.pc-connect').textContent(),'Connecting…');assert.deepEqual(await row(),rowBefore,'nothing moves while connecting');
     await view.locator('.pc-enter .pc-note').waitFor();await page.waitForTimeout(500);assert.deepEqual(await row(),rowBefore,'nothing moves or is made again on a refusal');await page.evaluate(()=>{window.addSlow=false});
     const gaps=await page.evaluate(()=>{const r=s=>document.querySelector('#contact-view '+s).getBoundingClientRect();return [r('.pc-enter .pc-note').top-r('.pc-field').bottom,r('.pc-steps').top-r('.pc-enter .pc-note').bottom]});
     assert.ok(gaps[0]>=6&&gaps[1]>=10,'the note does not run into the field or the steps: '+gaps);await screen('enter',340);await inside('enter-error');await shot('enter-error');
     // Hammering Connect: one try, a short rest, and the card never changes size while it happens.
     await page.evaluate(()=>{window.adds=0;window.sizes=new Set();window.sizing=setInterval(()=>window.sizes.add(document.querySelector('#notch').style.getPropertyValue('--sh-h')),5)});
     for(let i=0;i<12;i++){await view.locator('.pc-connect').click({force:true});await page.waitForTimeout(40)}
     assert.equal(await page.evaluate(()=>window.adds),0,'resting after a refusal');assert.equal(await view.locator('.pc-connect').isDisabled(),true);
     await page.waitForFunction(()=>!document.querySelector('#contact-view .pc-connect').disabled,null,{timeout:4000});
     for(let i=0;i<12;i++){await view.locator('.pc-connect').click({force:true});await page.waitForTimeout(40)}
     assert.deepEqual(await page.evaluate(()=>{clearInterval(window.sizing);return [window.adds,[...window.sizes]]}),[1,['340px']],'one more try, same size throughout');
     // Changing the code ends the rest at once.
     await page.evaluate(()=>{window.addError=false});await view.locator('.pc-field').fill('sora1.xyz.1234567');assert.equal(await view.locator('.pc-connect').isEnabled(),true);await view.locator('.pc-field').fill('sora1.xyz.123456');
     await view.locator('.pc-connect').click();await page.waitForFunction(()=>window.added==='sora1.xyz.123456');
     await peer('pair',{id:'q1',code:'519495',name:'Laptop Kantor'});await screen('pair',332);assert.equal(await view.locator('.pc-digits').textContent(),'519495');assert.match(await view.locator('.pc-ask').textContent(),/Laptop Kantor/);assert.equal(await view.locator('.pc-face').first().isVisible(),false,'no mascot while pairing');await page.waitForTimeout(900);await inside('pair');await shot('pair');
     await view.locator('.pc-actions .pc-pill.main').click();assert.deepEqual(await page.evaluate(()=>window.confirmed),{id:'q1',yes:true});await peer('paired',{ok:true,name:'Laptop Kantor'});
     await screen('few',294);await page.waitForFunction(()=>document.querySelector('#contact-view .pc-title').textContent==='Added Laptop Kantor');
     // Somebody offline: shown as such, nothing selected, the buttons only after the plane has come home.
     await page.waitForFunction(()=>document.querySelector('#contact-view .pc-tile[data-id=pc].online'));
     await view.locator('.pc-tile[data-id=mac] .pc-who').click();await screen('flight',350);await flight('offline');await page.waitForTimeout(400);assert.equal(await usable(),'');assert.equal(await view.locator('.pc-title').textContent(),'Not reachable');
     await page.waitForTimeout(1700);await shot('offline-flying');await page.waitForSelector('.pc-flight.still',{timeout:9000});await page.waitForTimeout(500);assert.equal(await usable(),'Back');assert.equal(await headline('offline'),'Offline');await inside('offline');await shot('offline');
     await view.locator('.pc-below[data-for=offline] button').click();await screen('few',294);
     // Picking somebody online goes back to Send's front.
     await view.locator('.pc-tile[data-id=pc] .pc-who').click();await page.waitForFunction(()=>document.querySelector('#contact-view').hidden&&!document.querySelector('#send-go').disabled);
     assert.equal(await page.evaluate(()=>document.querySelector('#notch').style.getPropertyValue('--sh-h')),'','the panel goes back to its height');
     // A transfer: waiting, moving, cancelled half way, sent again, done.
     await page.click('#send-go');await page.waitForFunction(()=>window.peerSent?.id==='pc');await screen('flight',350);await flight('send');
     assert.equal(await headline('send'),'Connecting');assert.equal(await usable(),'Cancel','Cancel is there at once');
     await peer('waiting',{name:'Laptop Kantor'});assert.equal(await headline('send'),'Waiting');assert.equal(await words('send'),'Laptop Kantor has to accept.');await page.waitForTimeout(1500);await shot('waiting');
     // The headline clips long words sideways only: the tail of a g or p stays whole.
     assert.deepEqual(await page.evaluate(()=>[...document.querySelectorAll('#contact-view .pc-big b')].filter(b=>{const r=document.createRange();r.selectNodeContents(b);return b.textContent&&r.getBoundingClientRect().bottom>b.getBoundingClientRect().bottom+.5}).map(b=>b.textContent)),[],'descenders are not cut');
     await peer('progress',{way:'out',name:'a.wav',sent:0,total:200*1048576});await page.waitForTimeout(500);await peer('progress',{way:'out',name:'a.wav',sent:84*1048576,total:200*1048576});
     assert.equal(await headline('send'),'42%');assert.match(await words('send'),/a\.wav · .+\/s · .+ left/);assert.match(await page.locator('#send-note').textContent(),/42% · .+\/s · .+ left/);await page.waitForTimeout(2600);await inside('sending');await shot('sending');
     await view.locator('.pc-below[data-for=send] button').click();assert.equal(await page.evaluate(()=>window.cancelled),true);
     await page.evaluate(()=>window.peerFail('Cancelled. Send again to continue from here.'));await flight('paused');assert.equal(await headline('paused'),'Stopped at 42%');await page.waitForTimeout(400);assert.equal(await usable(),'','no buttons while the plane falls');
     await page.waitForSelector('.pc-flight.still',{timeout:9000});await page.waitForTimeout(500);assert.equal(await usable(),'Back Send again');await inside('paused');await shot('paused');
     await page.evaluate(()=>{window.peerSent=null});await view.locator('.pc-below[data-for=paused] .pc-pill.main').click();await page.waitForFunction(()=>window.peerSent?.id==='pc');await flight('send');assert.equal(await headline('send'),'42%','carries on from where it was');
     await page.waitForTimeout(1200);await peer('progress',{way:'out',name:'a.wav',sent:200*1048576,total:200*1048576});await page.waitForTimeout(900);
     const before=await page.evaluate(()=>window.queue.length);await page.evaluate(()=>window.peerDone());await flight('done');await page.waitForTimeout(400);assert.equal(await usable(),'','OK waits for the animation');
     await page.waitForSelector('.pc-flight.still',{timeout:9000});await page.waitForTimeout(500);assert.equal(await usable(),'OK');assert.equal(await headline('done'),'Sent');assert.match(await words('done'),/^\d+ files? · .+ in \d+ s$/);await inside('done');await shot('done');
     assert.equal(await page.evaluate(()=>window.queue.length),before-await page.evaluate(()=>window.peerSent.paths.length),'the sent files left Send');
     await view.locator('.pc-below[data-for=done] button').click();await screen('few',294);await view.locator('.pc-done').click();await page.waitForFunction(()=>document.querySelector('#contact-view').hidden);
     // Declined, and cancelled before they answered.
     await page.evaluate(()=>window.send.add(['again.pdf']));await page.waitForFunction(()=>!document.querySelector('#send-go').disabled);
     await page.evaluate(()=>{window.peerSent=null});await page.click('#send-go');await page.waitForFunction(()=>window.peerSent);await page.waitForTimeout(1400);await page.evaluate(()=>window.peerFail('Laptop Kantor declined.'));await flight('offline');assert.equal(await headline('offline'),'Declined');
     await page.waitForSelector('.pc-flight.told');await page.waitForTimeout(500);assert.equal(await view.locator('.pc-zz').evaluate(e=>getComputedStyle(e).opacity),'0','awake: no zzz');await shot('declined');
     await view.locator('.pc-done').click();await page.waitForFunction(()=>document.querySelector('#contact-view').hidden);
     await page.evaluate(()=>{window.peerSent=null});await page.click('#send-go');await page.waitForFunction(()=>window.peerSent);await page.evaluate(()=>window.peerFail('Cancelled. Nothing was sent.'));await screen('few',294);
     // Another tab: the card goes, the panel's height is left to that tab.
     await view.locator('.pc-done').click();await page.waitForFunction(()=>document.querySelector('#contact-view').hidden);
     await page.click('#send-peer');await screen('few',294);const asked=await page.evaluate(()=>window.tallPx);await page.evaluate(()=>window.send.leave());
     assert.deepEqual(await page.evaluate(()=>[document.querySelector('#contact-view').hidden,document.querySelector('#notch').style.getPropertyValue('--sh-h'),window.tallPx]),[true,'',asked]);
     // Turn off, in the panel header.
     await page.click('#send-peer');await screen('few',294);await page.evaluate(()=>{window.slow=true});await page.click('#peer-off');await screen('off',294);
     assert.equal(await view.locator('.pc-middle .pc-pill').textContent(),'Turning off…','not a button that ignores the click');assert.equal(await view.locator('.pc-middle .pc-pill').isDisabled(),true);assert.deepEqual(await dozing(),[1,3]);
     await page.evaluate(()=>{window.slow=false;window.release()});await page.waitForFunction(()=>document.querySelector('#contact-view .pc-middle .pc-pill').textContent==='Turn on');assert.equal(await page.locator('#peer-off').isHidden(),true);
     await view.locator('.pc-middle .pc-pill').click();await screen('few',294);
     // The method can be changed from the view's own picker.
     await view.locator('.pc-way-button').click();await view.locator('.pc-menu button[data-method=localsend]').click();await page.waitForFunction(()=>document.querySelector('#contact-view').hidden&&!document.querySelector('#send-sheet').hidden);
     assert.equal(await page.locator('#send-sheet-title').textContent(),'Nearby devices');assert.deepEqual(await page.evaluate(()=>[document.querySelector('#notch').style.getPropertyValue('--sh-h'),window.tallPx]),['294px',60],'off and empty are this tall too');assert.notEqual(await page.locator('#notch .info-wrap').evaluate(e=>getComputedStyle(e).display),'none','(i) is back for the other ways');await page.keyboard.press('Escape');
   }
   assert.deepEqual(errors,[]);
   await airdrop(b,'http://127.0.0.1:'+server.address().port);
   console.log('PASS 80-file layout, select all, aggregate progress, partial approval, retry selection, sent files removed and Send to… from the Tray');
 }finally{if(b)await b.close();server.close()}
}
run().catch(e=>{console.error(e);process.exitCode=1});
