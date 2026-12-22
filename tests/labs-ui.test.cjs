// Labs tabs (Agents, Meeting) in the panel page with a fake Tauri backend: tabs stay hidden until their module is
// on, an approval needs a click on its card (never a timeout), a browser meeting and "All PC audio" ask first,
// and no classic control is used. Screenshots: tests/artifacts/labs-*.png.
const {chromium}=require('playwright');
const http=require('node:http'),fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict');
const artifacts=path.join(__dirname,'artifacts');fs.mkdirSync(artifacts,{recursive:true});
const root=path.resolve(__dirname,'../ui');
const type=n=>n.endsWith('.js')?'text/javascript':n.endsWith('.css')?'text/css':n.endsWith('.svg')?'image/svg+xml':n.endsWith('.woff2')?'font/woff2':'text/html';
const server=http.createServer((req,res)=>{const name=req.url.split('?')[0]==='/'?'index.html':req.url.split('?')[0].slice(1);const file=path.join(root,name);if(!file.startsWith(root)||!fs.existsSync(file)){res.writeHead(404).end();return}res.writeHead(200,{'content-type':type(name)}).end(fs.readFileSync(file))});
(async()=>{
  await new Promise(r=>server.listen(18779,'127.0.0.1',r));
  const browser=await chromium.launch({channel:process.env.PW_CHANNEL||'chrome',headless:true});
  const page=await browser.newPage({viewport:{width:760,height:430},deviceScaleFactor:2});const errors=[];page.on('pageerror',e=>errors.push(e.message));
  const now=Date.now();
  await page.addInitScript(now=>{
    const L={};window.__emit=(n,p)=>L[n]?.({payload:p});window.__calls=[];
    window.__labs={agents:false,meeting:false,local_ai:false};
    const sessions=[{id:'s1',agent:'claude-code',project:'korus',state:'working',steps:['Edits · billing.ts +12 −3','Runs · npm test'],count:2,at:now,cwd:'C:\\w\\korus',prompt:'Fix the billing chart',plan:[{id:'1',text:'Fix chart',status:'completed'},{id:'2',text:'Run tests',status:'in_progress'}],action:'Runs · npm test',started:now-80000,last:'',error:'',
      changes:[{path:'C:\\w\\korus\\billing.ts',file:'billing.ts',added:12,removed:3,preview:['-const x = 1;','+const x = 2;'],hidden:false,at:now},{path:'C:\\w\\korus\\.env',file:'.env',added:1,removed:0,preview:[],hidden:true,at:now}]}];
    const pending=[{id:'p1',session:'s1',agent:'claude-code',project:'korus',tool:'Bash',verb:'run a command',detail:'rm -rf build && npm run build',questions:[],always:null,at:now}];
    const cands=[{pid:100,provider:'Zoom',title:'Zoom Meeting',exe:'zoom.exe',confidence:'high',score:5,reasons:['App is running','Call window: Zoom Meeting','Playing sound now'],isolated:true,browser:false},
      {pid:200,provider:'Chrome',title:'Meet - Weekly sync',exe:'chrome.exe',confidence:'medium',score:3,reasons:['App is running','Call window: Meet - Weekly sync'],isolated:false,browser:true}];
    const items=[{meta:{id:'2026-11-12 10-00 Zoom',title:'Zoom Meeting',provider:'Zoom',started:now-3600000,duration_s:1830,mode:'app',isolated:true,mic:false,recovered:false,note:''},encrypted:true,size:350e6,mic:false,transcript:true,summary:true}];
    const transcript={id:'2026-11-12 10-00 Zoom',model:'whisper-base',language:'id',created:now,audio_s:1830,processing_s:400,edited:false,segments:[{id:'seg-1',start:0,end:4,text:'Selamat pagi semua.',speaker:'p1'},{id:'seg-2',start:5,end:9,text:'Budi kirim laporan hari Jumat.',speaker:'p2'},{id:'seg-3',start:10,end:14,text:'Kita sepakat rilis versi dua.',speaker:'me'},{id:'seg-4',start:15,end:18,text:'Oke.'}]};
    const summary={summary:{overview:'Rapat mingguan.',topics:[{title:'Rilis',supportingSegmentIds:['seg-3']}],decisions:[{text:'Rilis versi dua',supportingSegmentIds:['seg-3'],confidence:'medium'}],actionItems:[{task:'Kirim laporan',owner:'Budi',deadline:'Jumat',supportingSegmentIds:['seg-2']}],openQuestions:[],warnings:['AI summary may contain mistakes; verify with the transcript.']}};
    window.__TAURI__={event:{listen:async(n,f)=>{L[n]=f;return()=>{}}},core:{invoke:async(name,a)=>{
      window.__calls.push([name,a]);
      if(name==='labs_state')return window.__labs;
      if(name==='agents_state')return sessions;
      if(name==='agent_pending')return pending;
      if(name==='meeting_scan')return{candidates:cands,pick:100,build:26300,isolation:true,recording:false};
      if(name==='meeting_list')return{items,folder:'C:\\Users\\x\\Documents\\Sora Recordings',consent_seen:false};
      if(name==='meeting_tab_open'){window.__wait=true;return{state:'waiting',provider:'Chrome'}}
      if(name==='meeting_tab_cancel'){window.__wait=false;return{state:'idle'}}
      if(name==='meeting_state')return window.__rec?{...window.__rec,seconds:(window.__rec.seconds+=0.15),level:Math.random()*0.5}:window.__wait?{state:'waiting',provider:'Chrome'}:{state:'idle'};
      if(name==='meeting_share_drag')return window.__dropAt?{accepted:false,at:window.__dropAt.map(v=>v/2*devicePixelRatio)}:{accepted:true,at:null};
      if(name==='meeting_share')return{files:a.password?[{name:'Zoom Meeting.zip',size:12e6}]:[{name:'Zoom Meeting.m4a',size:12e6},{name:'Zoom Meeting summary.pdf',size:4e3}]};
      if(name==='meeting_start'){window.__rec={state:'recording',meta:{provider:a.req.provider,isolated:a.req.mode==='app',mic:a.req.mic},seconds:3,level:0.3,mic_level:0,warning:''};return window.__rec}
      if(name==='ai_transcript')return{transcript,summary};
      if(name==='ai_speaker_name')return null;
      if(name==='ai_export_summary')return 'C:\\x\\m summary.md';
      if(name==='ai_copy_summary')return null;
      // 20 s of silence as a 16 kHz WAV; this recording has no microphone track.
      if(name==='meeting_audio'){if(a.mic)throw'No microphone track.';const n=16000*20,b=new ArrayBuffer(44+n*2),v=new DataView(b),w=(o,t)=>[...t].forEach((c,i)=>v.setUint8(o+i,c.charCodeAt(0)));w(0,'RIFF');v.setUint32(4,36+n*2,true);w(8,'WAVEfmt ');v.setUint32(16,16,true);v.setUint16(20,1,true);v.setUint16(22,1,true);v.setUint32(24,16000,true);v.setUint32(28,32000,true);v.setUint16(32,2,true);v.setUint16(34,16,true);w(36,'data');v.setUint32(40,n*2,true);return b}
      if(name==='ai_status')return{on:true,parts:[{part:{id:'whisper-engine',group:'transcript',kind:'engine'},installed:true},{part:{id:'whisper-base',group:'transcript',kind:'model'},installed:true}],recommend:{transcript:'whisper-base',summary:null},job:null,cloud:{on:true,ready:true,label:'Claude',provider:'claude'}};
      if(name==='cloud_ai_summarize')return null;
      if(name==='monitors'||name==='shelf_list'||name==='board_list'||name==='history_list'||name==='app_marks')return[];
      if(name==='desktop_preferences')return{preferences:{},shortcut_active:true};return null}}};
  },now);
  await page.goto('http://127.0.0.1:18779/index.html?panel=1&scale=1&tab=home');await page.addStyleTag({content:'html,body{background:#000!important}'});
  await page.waitForSelector('#home.active');await page.evaluate(()=>window.__emit('panel-show'));await page.waitForTimeout(500);
  const classic=sel=>page.locator(sel+' select, '+sel+' input[type=checkbox], '+sel+' input[type=range], '+sel+' input[type=date]').count();

  // ---- off by default: no tab
  for(const t of ['agents','meeting'])assert.equal(await page.locator(`nav [data-tab=${t}]`).isVisible(),false,t+' hidden while off');
  await page.evaluate(()=>window.__emit('labs-changed',{agents:true,meeting:true,local_ai:true}));await page.waitForTimeout(200);
  for(const t of ['agents','meeting'])assert.equal(await page.locator(`nav [data-tab=${t}]`).isVisible(),true,t+' shown once on');

  // ---- Agents: the approval card; Allow is a click on it, nothing goes out on its own
  await page.click('[data-tab=agents]');await page.waitForSelector('#agents.active');await page.waitForTimeout(900);
  assert.match(await page.locator('#ai-main').textContent(),/wants to run a command/);
  assert.match(await page.locator('#ai-main .ai-code').textContent(),/rm -rf build/);
  assert.ok(await page.evaluate(()=>window.__calls.some(c=>c[0]==='agent_ack'&&c[1].id==='p1')),'the card says it is on screen');
  await page.waitForTimeout(1500);
  assert.ok(!(await page.evaluate(()=>window.__calls.some(c=>c[0]==='agent_decide'))),'no decision without a click');
  assert.doesNotMatch(await page.locator('#ai-side').textContent(),/files? changed/,'the right column shows usage, not changed files');
  assert.equal(await page.evaluate(()=>window.__calls.filter(c=>c[0]==='panel_view').pop()[1].name),'agents','normal panel height');
  await page.screenshot({path:path.join(artifacts,'labs-agents.png')});
  await page.click('#ai-main button:has-text("Allow")');
  const d=await page.evaluate(()=>window.__calls.find(c=>c[0]==='agent_decide'));
  assert.deepEqual(d[1],{id:'p1',decision:'allow'},'the exact request is answered');
  assert.equal(await classic('#agents'),0);

  // ---- Meeting: one sure meeting is picked; a browser meeting asks first; normal height until a recording is opened
  await page.click('[data-tab=meeting]');await page.waitForSelector('#meeting.active');await page.waitForTimeout(700);
  assert.equal(await page.locator('.lb-chip.on').textContent(),'Zoom','the sure meeting is picked by itself');
  assert.equal(await page.locator('#meeting [aria-label^="Microphone"]').getAttribute('aria-pressed'),'false','mic off by default');
  assert.match(await page.locator('#meeting').textContent(),/Only the call sound/);
  assert.equal(await page.evaluate(()=>document.getElementById('notch').dataset.view),'meeting');
  await page.screenshot({path:path.join(artifacts,'labs-meeting.png')});
  // The first press only shows the reminder in the card's top; the Record button stays where it is.
  await page.click('.lb-chip:has-text("Chrome")');
  const recAt=await page.locator('#meeting .lb-rec').boundingBox();
  await page.click('#meeting .lb-rec');await page.mouse.move(700,20);await page.waitForTimeout(250);
  assert.match(await page.locator('#meeting .lb-say').textContent(),/Before you recordLet everyone know/);
  assert.deepEqual(await page.locator('#meeting .lb-rec').boundingBox(),recAt,'the button does not move');
  await page.click('#meeting .lb-rec');
  assert.equal(await page.locator('#meeting .lb-say').count(),1,'a quick double press does not go on');
  await page.screenshot({path:path.join(artifacts,'labs-meeting-remind.png')});
  await page.waitForTimeout(550);await page.click('#meeting .lb-rec');
  assert.match(await page.locator('#meeting').textContent(),/All tabs records everything/,'a browser is never called isolated');
  assert.ok(!(await page.evaluate(()=>window.__calls.some(c=>c[0]==='meeting_start'))),'nothing starts before the confirmation');
  await page.screenshot({path:path.join(artifacts,'labs-meeting-browser.png')});
  await page.click('#meeting button:has-text("One tab")');await page.waitForTimeout(300);
  const tab=await page.evaluate(()=>window.__calls.find(c=>c[0]==='meeting_tab_open'));
  assert.deepEqual([tab[1].pid,tab[1].mic],[200,false]);
  assert.match(await page.locator('#meeting').textContent(),/Waiting for your tab/,'idle until the page has a tab');
  assert.equal(await page.locator('#meeting .lb-wave').count(),0);
  await page.screenshot({path:path.join(artifacts,'labs-meeting-waiting.png')});
  await page.click('#meeting button:has-text("Cancel")');await page.waitForTimeout(300);
  assert.ok(await page.evaluate(()=>window.__calls.some(c=>c[0]==='meeting_tab_cancel')));
  assert.ok(!(await page.evaluate(()=>window.__calls.some(c=>c[0]==='meeting_start'))),'one tab never widens to the whole browser');
  await page.click('#meeting [aria-label="More"]');await page.click('text=Record all PC audio');await page.waitForTimeout(500);
  assert.match(await page.locator('#meeting .lb-call.pc').textContent(),/Records everything this PC playsMusicVideosAlertsetc\./);
  assert.ok(await page.locator('#meeting .lb-call.pc').evaluate(c=>c.scrollHeight<=c.clientHeight),'the card fits');
  await page.screenshot({path:path.join(artifacts,'labs-meeting-pc.png')});
  await page.click('#meeting button:has-text("Cancel")');
  await page.click('.lb-chip:has-text("Zoom")');await page.click('#meeting .lb-rec');await page.waitForTimeout(600);
  assert.ok(!(await page.evaluate(()=>window.__calls.some(c=>c[0]==='meeting_start'))),'the first press never records');
  await page.click('#meeting .lb-rec');await page.waitForTimeout(300);
  const st=await page.evaluate(()=>window.__calls.find(c=>c[0]==='meeting_start'));
  assert.deepEqual([st[1].req.mode,st[1].req.mic,st[1].req.broad_ok,st[1].req.pid],['app',false,false,100]);
  assert.equal(await page.locator('#meeting .lb-wave i').count()>20,true,'a live waveform while recording');assert.equal(await page.locator('#meeting [aria-label="Stop recording"]').count(),1);await page.waitForTimeout(700);
  {const stop=await page.locator('#meeting .lb-stop').boundingBox(),wav=await page.locator('#meeting .lb-wave').boundingBox();assert.ok(stop.x<wav.x&&Math.round(stop.width)===48,'Stop sits where Record was');const pause=await page.locator('#meeting [aria-label="Pause"]').boundingBox();assert.ok(pause.x>wav.x,'Pause sits across from Stop');}
  await page.evaluate(()=>window.__emit('meeting-state',window.__rec));await page.waitForTimeout(80);
  assert.equal(await page.locator('nav [data-tab=meeting].recording').count(),1,'the Meeting tab shows that it records');
  await page.screenshot({path:path.join(artifacts,'labs-meeting-recording.png')});
  await page.click('.lb-item');await page.waitForTimeout(500);
  assert.equal(await page.evaluate(()=>document.getElementById('notch').dataset.view),'meeting-detail','reading opens the tall panel');
  assert.equal(await page.evaluate(()=>window.__calls.filter(c=>c[0]==='panel_view').pop()[1].name),'meeting-detail');
  assert.match(await page.locator('.lb-sum').textContent(),/Made by AI on this PC/);
  assert.deepEqual(await page.locator('.lb-sec.todo .lb-pill').allTextContents(),['Budi','Jumat'],'who and when show as their own pills');
  assert.deepEqual(await page.locator('.lb-sec-head > span:not(.lb-glyph):not(.lb-count)').allTextContents(),['Decisions','To do','Topics'],'one section per kind of point, in one column');
  assert.equal(await page.locator('#meeting .lb-enc').textContent(),'Encrypted');
  await page.screenshot({path:path.join(artifacts,'labs-meeting-detail.png')});
  // Play: the button becomes Pause, a bar shows the position, and Play carries on from there.
  await page.click('#meeting [aria-label="Play"]');await page.waitForSelector('#meeting [aria-label="Pause"]');await page.waitForTimeout(900);
  assert.equal(await page.locator('#meeting .lb-prog').isVisible(),true,'a progress bar while playing');
  assert.ok(await page.locator('#meeting .lb-track i').evaluate(i=>parseFloat(i.style.width)>0),'the bar moves');
  await page.screenshot({path:path.join(artifacts,'labs-meeting-player.png')});
  await page.click('#meeting [aria-label="Pause"]');await page.waitForSelector('#meeting [aria-label="Play"]');
  {const at=Number(await page.locator('#meeting .lb-track').getAttribute('aria-valuenow'));await page.locator('#meeting .lb-track').click();const mid=Number(await page.locator('#meeting .lb-track').getAttribute('aria-valuenow'));assert.ok(mid>at,'a click on the bar seeks');await page.click('#meeting [aria-label="Play"]');await page.waitForTimeout(300);assert.ok(Number(await page.locator('#meeting .lb-track').getAttribute('aria-valuenow'))>=mid,'Play carries on, not from the start');}
  // Share: a plain copy, or one ZIP with a password of 8 characters or more.
  await page.click('#meeting button:has-text("Share")');await page.waitForTimeout(150);
  assert.deepEqual(await page.locator('.lb-kind').evaluateAll(b=>b.map(x=>x.getAttribute('aria-checked'))),['true','true','false'],'sound and summary picked first');
  await page.screenshot({path:path.join(artifacts,'labs-meeting-share.png')});
  // The cards keep their height whether something is picked or not.
  {const tall=async()=>Math.round((await page.locator('#meeting .lb-share-pick').boundingBox()).height),parts=['Audio','Summary'];const some=await tall();for(const n of parts)await page.click(`.lb-kind:has-text("${n}")`);assert.equal(await tall(),some,'same height with nothing picked');for(const n of parts)await page.click(`.lb-kind:has-text("${n}")`);await page.waitForTimeout(350);}
  // Spamming a part leaves exactly the cards that are picked, nothing half gone.
  for(let i=0;i<9;i++){await page.click('.lb-kind:has-text("Summary")');await page.waitForTimeout(25)}
  await page.waitForTimeout(400);
  assert.equal(await page.locator('#meeting .lb-doc').count(),1,'one card for one part');
  assert.equal(await page.locator('#meeting .lb-doc.out').count(),0,'no leftovers');
  await page.click('.lb-kind:has-text("Summary")');await page.waitForTimeout(400);
  assert.deepEqual(await page.locator('#meeting .lb-doc').allTextContents(),['M4A','PDF']);
  // A password locks every file, a single PDF too.
  await page.click('.lb-kind:has-text("Audio")');await page.click('.lb-switch-btn');await page.waitForTimeout(350);
  assert.equal(await page.locator('#meeting .lb-doc .lb-doc-lock').count(),1,'a protected PDF shows its lock');
  assert.match(await page.locator('#meeting .lb-tile b').textContent(),/.zip$/,'one protected file is a ZIP, as Sora saves it');
  await page.click('.lb-switch-btn');await page.click('.lb-kind:has-text("Audio")');await page.waitForTimeout(350);
  await page.click('.lb-switch-btn');
  assert.ok(await page.locator('.lb-save').isDisabled(),'no copy without a password');
  await page.fill('.lb-pass input','short');assert.ok(await page.locator('.lb-save').isDisabled(),'a short password is refused');
  await page.fill('.lb-pass input','correct horse');assert.ok(!(await page.locator('.lb-save').isDisabled()));
  assert.equal(await page.locator('.lb-pass input').getAttribute('type'),'password');
  const[field,peek]=[await page.locator('.lb-pass').boundingBox(),await page.locator('.lb-peek').boundingBox()];assert.ok(peek.x>=field.x&&peek.y>=field.y-1&&peek.x+peek.width<=field.x+field.width+1&&peek.y+peek.height<=field.y+field.height+1,'the eye sits inside the password field');
  await page.click('.lb-peek');assert.equal(await page.locator('.lb-pass input').getAttribute('type'),'text');
  assert.equal(await page.locator('#meeting .lb-tile b').textContent(),'Zoom Meeting.zip');
  await page.click('.lb-save');await page.waitForTimeout(200);
  assert.deepEqual(await page.evaluate(()=>window.__calls.filter(c=>c[0]==='meeting_share').map(c=>c[1])),[{id:'2026-11-12 10-00 Zoom',parts:['audio','summary'],password:'correct horse'}]);
  await page.screenshot({path:path.join(artifacts,'labs-meeting-shared.png')});
  {const b=await page.locator('#meeting .lb-tile').boundingBox();await page.mouse.move(b.x+b.width/2,b.y+30);await page.mouse.down();await page.mouse.move(b.x+b.width/2+40,b.y+60,{steps:5});await page.mouse.up();await page.waitForTimeout(150);
   assert.deepEqual(await page.evaluate(()=>window.__calls.filter(c=>c[0]==='meeting_share_drag').map(c=>c[1])),[{names:['Zoom Meeting.zip']}],'the saved copy drags out by its name');}
  await page.screenshot({path:path.join(artifacts,'labs-meeting-shared.png')});
  await page.screenshot({path:path.join(artifacts,'labs-meeting-shared.png')});
  // Let go over the Send tab: the copies go to Send, by name.
  {const send=await page.locator('nav [data-tab=send]').boundingBox();await page.evaluate(p=>{window.__dropAt=p},[(send.x+send.width/2)*2,(send.y+send.height/2)*2]);
   const b=await page.locator('#meeting .lb-tile').boundingBox();await page.mouse.move(b.x+b.width/2,b.y+30);await page.mouse.down();await page.mouse.move(b.x+b.width/2+40,b.y+60,{steps:5});await page.mouse.up();await page.waitForTimeout(200);
   assert.deepEqual(await page.evaluate(()=>window.__calls.filter(c=>c[0]==='meeting_share_to').map(c=>c[1])),[{names:['Zoom Meeting.zip'],to:'send'}]);}
  await page.click('#meeting button:has-text("Show in folder")');await page.waitForTimeout(100);
  assert.deepEqual(await page.evaluate(()=>window.__calls.filter(c=>c[0]==='meeting_share_show').map(c=>c[1])),[{name:'Zoom Meeting.zip'}],'only a name goes to Sora');
  assert.equal(await classic('#meeting'),0,'no classic controls');
  await page.click('#meeting [aria-label="Back"]');await page.waitForTimeout(150);
  await page.click('.lb-switch .fx-seg:has-text("Transcript")');
  assert.deepEqual(await page.locator('.lb-spk').allTextContents(),['Person 1','Person 2','You'],'the speaker shows when it changes; the call side by voice');
  // A speaker's name renames everywhere in the transcript; You stays You.
  await page.click('.lb-spk:has-text("Person 1")');await page.keyboard.type('Budi');await page.keyboard.press('Enter');await page.waitForTimeout(200);
  assert.deepEqual(await page.evaluate(()=>window.__calls.filter(c=>c[0]==='ai_speaker_name').map(c=>c[1])),[{id:'2026-11-12 10-00 Zoom',speaker:'p1',name:'Budi'}],'the new name is saved');
  assert.deepEqual(await page.locator('.lb-spk').allTextContents(),['Budi','Person 2','You'],'the name shows on its lines');
  assert.equal(await page.locator('.lb-turn[data-who="me"] .lb-spk[role=button]').count(),0,'You is not renamed');
  assert.equal(await page.locator('.lb-turn').count(),4,'the lines are grouped by turn');
  await page.screenshot({path:path.join(artifacts,'labs-meeting-speakers.png')});
  // A line's time plays the recording from there; the lit line follows the sound; a second click pauses.
  await page.evaluate(()=>{window.__calls=window.__calls.filter(c=>c[0]!=='meeting_audio')});await page.click('.lb-seg[data-id="seg-2"] .lb-ts');await page.waitForTimeout(600);
  assert.deepEqual(await page.locator('.lb-seg.playing').evaluateAll(r=>r.map(x=>x.dataset.id)),['seg-2'],'the line being heard is lit');
  await page.screenshot({path:path.join(artifacts,'labs-meeting-playing.png')});
  assert.deepEqual(await page.evaluate(()=>window.__calls.filter(c=>c[0]==='meeting_audio').map(c=>c[1].mic)).then(m=>m.sort()),[false,true],'both tracks asked for once');
  await page.waitForTimeout(5200);
  assert.deepEqual(await page.locator('.lb-seg.playing').evaluateAll(r=>r.map(x=>x.dataset.id)),['seg-3'],'the lit line follows the sound');
  await page.click('.lb-seg[data-id="seg-3"] .lb-ts');await page.waitForTimeout(200);
  assert.equal(await page.locator('.lb-seg.playing').count(),0,'a second click pauses');
  await page.fill('.lb-search','you');await page.waitForTimeout(100);
  assert.equal(await page.locator('.lb-seg:visible').count(),0,'search reads what was said, not the names');
  await page.fill('.lb-search','laporan');await page.waitForTimeout(100);
  assert.equal(await page.locator('.lb-seg:visible').count(),1,'search finds the line');
  await page.click('#meeting [aria-label="More"]');
  assert.deepEqual(await page.locator('.fx-menu button').allTextContents(),['Copy transcript','Copy for an AI chat','Save as Markdown','Transcribe again','Delete'],'the menu follows the Transcript tab');
  await page.keyboard.press('Escape');
  await page.click('.lb-switch .fx-seg:has-text("Summary")');await page.waitForTimeout(200);
  await page.click('#meeting [aria-label="More"]');
  assert.deepEqual(await page.locator('.fx-menu button').allTextContents(),['Copy summary','Copy for an AI chat','Save as Markdown','Summarize again with Claude','Delete'],'the menu follows the Summary tab');
  await page.click('.fx-menu button:has-text("Copy summary")');await page.waitForTimeout(150);
  assert.ok(await page.evaluate(()=>window.__calls.some(c=>c[0]==='ai_copy_summary')),'the summary copies');
  await page.click('#meeting [aria-label="More"]');
  await page.click('.fx-menu button:has-text("Save as Markdown")');await page.waitForTimeout(200);
  assert.deepEqual(await page.evaluate(()=>window.__calls.filter(c=>c[0]==='ai_export_summary').map(c=>c[1])),[{id:'2026-11-12 10-00 Zoom',format:'md'}],'the summary saves as a file');
  await page.click('#meeting [aria-label="More"]');
  await page.click('.fx-menu button:has-text("Summarize again with Claude")');await page.waitForTimeout(300);
  assert.deepEqual(await page.evaluate(()=>window.__calls.filter(c=>c[0]==='cloud_ai_summarize').map(c=>c[1])),[{id:'2026-11-12 10-00 Zoom'}],'the cloud summary is one click, named by its service');
  await page.click('#meeting [aria-label="More"]');
  await page.keyboard.press('Escape');
  await page.click('#meeting [aria-label="Back"]');await page.waitForTimeout(200);
  assert.equal(await page.evaluate(()=>document.getElementById('notch').dataset.view),'meeting','back to the normal height');
  assert.equal(await classic('#meeting'),0);

  assert.deepEqual(errors,[],'no page errors');
  // A panel that opens straight on Meeting reads the live level too; your mic alone moves the wave.
  await page.goto('http://127.0.0.1:18779/index.html?panel=1&scale=1&tab=meeting');await page.evaluate(()=>{window.__rec={state:'recording',meta:{provider:'Zoom'},seconds:1,level:0,mic_level:0.5,warning:''};window.__emit('meeting-state',window.__rec)});
  await page.evaluate(()=>{const t=window.__TAURI__.core,old=t.invoke;t.invoke=async(n,a)=>n==='meeting_state'?{...window.__rec,level:0}:old(n,a)});await page.waitForTimeout(900);
  assert.ok(await page.locator('#meeting .lb-wave i').last().evaluate(i=>parseFloat(i.style.height)>50),'the wave follows the mic after opening on Meeting');
  console.log('labs-ui PASS');
  await browser.close();server.close();
})().catch(e=>{console.error(e);process.exit(1)});
