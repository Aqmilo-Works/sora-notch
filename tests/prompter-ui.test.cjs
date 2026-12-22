// Teleprompter tab (real panel page, fake Tauri backend): scripts on the left, the editor and its tag buttons on the right in
// a tall panel; the Meeting tab stays as it was. Play reads the script in the overlay window under the camera and closes the notch panel. Also: speed up to 4x, Scroll or Lines, the
// overlay and keys only while reading, a solid (not see-through) idle pill, no voice follow, no classic controls.
// Screenshots: tests/artifacts/prompter-*.png.
const {chromium}=require('playwright');
const http=require('node:http'),fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict');
const artifacts=path.join(__dirname,'artifacts');fs.mkdirSync(artifacts,{recursive:true});
const root=path.resolve(__dirname,'../ui');
const type=n=>n.endsWith('.js')?'text/javascript':n.endsWith('.css')?'text/css':n.endsWith('.svg')?'image/svg+xml':n.endsWith('.woff2')?'font/woff2':n.endsWith('.png')?'image/png':'text/html';
const server=http.createServer((req,res)=>{const name=req.url.split('?')[0]==='/'?'index.html':req.url.split('?')[0].slice(1);const file=path.join(root,name);if(!file.startsWith(root)||!fs.existsSync(file)){res.writeHead(404).end();return}res.writeHead(200,{'content-type':type(name)}).end(fs.readFileSync(file))});
(async()=>{
  await new Promise(r=>server.listen(18781,'127.0.0.1',r));
  const browser=await chromium.launch({channel:process.env.PW_CHANNEL||'chrome',headless:true});
  const page=await browser.newPage({viewport:{width:760,height:330},deviceScaleFactor:2});const errors=[];page.on('pageerror',e=>errors.push(e.message));
  await page.addInitScript(()=>{
    const L={};window.__emit=(n,p)=>(L[n]||[]).forEach(f=>f({payload:p}));window.__calls=[];window.__events=[];
    const cands=[{pid:100,provider:'Zoom',title:'Zoom Meeting',exe:'zoom.exe',confidence:'high',score:5,reasons:[],isolated:true,browser:false}];
    window.__TAURI__={event:{listen:async(n,f)=>{(L[n]||=[]).push(f);return()=>{}},emit:async(n,p)=>{window.__events.push([n,p]);window.__emit(n,p)}},core:{invoke:async(name,a)=>{
      window.__calls.push([name,a]);
      if(name==='prompter_pick')return window.__pick??null;
      if(name==='prompter_import')return a.path.endsWith('.pdf')?Promise.reject('Windows could not open this PDF.'):a.path.endsWith('.md')?'# Intro\r\nHello there friends.\r\n# End\r\nBye now.':a.path.endsWith('.srt')?'1\n00:00:01,000 --> 00:00:02,000\nSpoken line':'# From Word\nImported words here.';
      if(name==='labs_state')return{agents:false,meeting:true,local_ai:false};
      if(name==='meeting_scan')return{candidates:cands,pick:100,build:26300,isolation:true,recording:false};
      if(name==='meeting_list')return{items:[],folder:'C:\\x',consent_seen:true};
      if(name==='meeting_state')return{state:'idle'};
      if(['monitors','shelf_list','board_list','history_list','app_marks'].includes(name))return[];
      if(name==='desktop_preferences')return{preferences:{},shortcut_active:true};return null}}};
  });
  await page.goto('http://127.0.0.1:18781/index.html?panel=1&scale=1&tab=home');await page.addStyleTag({content:'html,body{background:#000!important}'});
  await page.waitForSelector('#home.active');await page.evaluate(()=>window.__emit('panel-show'));await page.waitForTimeout(500);
  // the Meeting tab is its own, as before: the call on the left, the recordings on the right, no teleprompter
  await page.click('[data-tab=meeting]');await page.waitForSelector('#meeting.active .lb-call');
  assert.equal(await page.locator('#meeting .tp, #meeting .lb-callhost').count(),0,'no teleprompter in Meeting');assert.equal(await page.locator('#meeting .lb-side').count(),1,'the recordings list is back');
  await page.click('[data-tab=prompter]');await page.waitForSelector('#prompter.active .tp');await page.waitForTimeout(500);
  assert.equal(await page.evaluate(()=>window.__calls.filter(c=>c[0]==='panel_view').pop()[1].name),'prompter','the tall panel is asked for');

  // ---- nothing to read: Play only shakes the words, not the line and the pill
  await page.click('.tp-play');
  assert.deepEqual(await page.evaluate(()=>[document.querySelector('.tp-ed').classList.contains('shake'),document.querySelector('.tp-stage').classList.contains('shake'),document.querySelector('.tp').dataset.mode]),[true,false,'edit']);
  // ---- writing: the script is typed, counted and kept; idle pill is solid grey (no opacity) with no light
  assert.equal(await page.locator('.tp-hint').count(),0,'no hint line under the rail');
  const prompt=()=>page.evaluate(()=>getComputedStyle(document.querySelector('.tp-ed'),'::before').content);
  assert.equal(await prompt(),'"Type or paste your script"','the prompt to write shows while empty');
  await page.click('.tp-ed');await page.keyboard.type('abc');assert.equal(await prompt(),'none','no prompt while there is text');
  await page.keyboard.press('Control+A');await page.keyboard.press('Backspace');await page.waitForTimeout(80);assert.equal(await prompt(),'"Type or paste your script"','the prompt is back after everything is deleted, not only at the start');
  assert.equal(await page.locator('.tp-meta').textContent(),'','nothing written: no count');assert.equal(await page.locator('.tp-side, .tp-rail, .tp-sc, .tp-cue').count(),0,'no Scripts list and no Cues column');assert.equal(await page.locator('.tp-head, .tp-top b').count(),0,'no script title: the first line is not repeated above the editor');
  await page.click('.tp-ed');await page.keyboard.type('Good morning everyone. Thanks for joining. Today I will walk you through the plan for the release, the risks we see, and what we need from each team.');
  assert.match(await page.locator('.tp-meta').textContent(),/^28 words · 0:11$/,'words and how long it reads');
  assert.equal(await page.evaluate(()=>JSON.parse(localStorage.getItem('sora.prompter')).scripts[0].text.length>100),true,'the script is saved');
  await page.screenshot({path:path.join(artifacts,'prompter-writing.png')});
  await page.click('.tp-play',{trial:true});await page.click('.tp-meta');await page.waitForTimeout(500);
  const idle=await page.evaluate(()=>{const c=document.querySelector('.tp-caret'),s=getComputedStyle(c);return{opacity:s.opacity,bg:s.backgroundColor}});
  assert.equal(idle.opacity,'1','the idle pill is not made see-through');assert.match(idle.bg,/^rgb\(72, 72, 76\)$/,'a solid grey');assert.equal(await page.locator('.tp-caret u').count(),0,'no light');

  // ---- the buttons put a section title or a cue at the caret; scripts can be added, picked and deleted
  await page.click('.tp-ed');await page.keyboard.press('Control+Home');await page.keyboard.press('Enter');await page.keyboard.press('ArrowUp');
  await page.click('.tp-tag.tp-sec');await page.keyboard.type('Opening');await page.waitForTimeout(100);
  assert.match(await page.locator('.tp-ed').innerText(),/^# Opening\nGood morning/,'a section title at the start of a line');
  await page.click('.tp-ed');await page.keyboard.press('Control+End');await page.click('.tp-tag[data-insert=pause]');
  assert.match(await page.locator('.tp-ed').innerText(),/\[pause\]/,'a cue at the caret');
  assert.match(await page.locator('.tp-meta').textContent(),/^28 words/,'cues and titles are not counted');
  await page.click('.tp [aria-label=More]');await page.click('.fx-menu button:has-text("Clear the script")');
  assert.equal(await page.locator('.tp-ed').innerText(),'\n'.slice(1),'clear empties the script');
  await page.click('.tp-ed');await page.keyboard.type('Good morning everyone. Thanks for joining. Today I will walk you through the plan for the release, the risks we see, and what we need from each team.');await page.waitForTimeout(100);
  // ---- Word and PDF: read by the app; an error is shown, the script stays
  const before=await page.locator('.tp-ed').innerText();
  await page.evaluate(p=>{window.__pick=p},'C:/bad.pdf');await page.click('.tp-tag.tp-imp');await page.waitForTimeout(150);
  assert.match(await page.locator('.tp-meta').textContent(),/could not open this PDF/);assert.equal(await page.locator('.tp-ed').innerText(),before,'a failed import keeps the script');
  await page.evaluate(p=>{window.__pick=p},'C:/talk.docx');await page.click('.tp-tag.tp-imp');await page.waitForTimeout(150);
  assert.match(await page.locator('.tp-ed').innerText(),/^# From Word\nImported words here\./,'a Word file fills the script');
  assert.deepEqual(await page.evaluate(()=>window.__calls.filter(x=>x[0]==='prompter_import').map(x=>x[1].path)),['C:/bad.pdf','C:/talk.docx']);
  await page.evaluate(()=>window.__emit('prompter-drop','C:/sub.srt'));await page.waitForTimeout(100);
  assert.equal(await page.locator('.tp-ed').innerText(),'Spoken line','a dropped subtitle file keeps only what is said');
  await page.evaluate(p=>{window.__pick=p},null);await page.click('.tp-tag.tp-imp');await page.waitForTimeout(150);
  await page.click('.tp-ed');await page.keyboard.press('Control+A');await page.keyboard.type('Good morning everyone. Thanks for joining. Today I will walk you through the plan for the release, the risks we see, and what we need from each team.');await page.waitForTimeout(100);
  // ---- a selected word shows, and can be typed over or deleted; the light is on while typing
  assert.equal(await page.evaluate(()=>getComputedStyle(document.querySelector('.tp-glow')).opacity),'1','the light is on while typing');
  const dbl=async w=>{const p=await page.evaluate(w=>{const n=document.querySelector('.tp-ed').firstChild,i=n.textContent.indexOf(w),r=document.createRange();r.setStart(n,i);r.setEnd(n,i+w.length);const b=r.getBoundingClientRect();return[b.x+b.width/2,b.y+b.height/2]},w);await page.mouse.dblclick(p[0],p[1])};
  await dbl('morning');
  assert.equal(await page.evaluate(()=>getSelection().toString().trim()),'morning','a word is selected');
  assert.equal(await page.evaluate(()=>{const t=document.querySelector('.tp-ed');const r=getSelection().getRangeAt(0).getBoundingClientRect();return r.width>0}),true);
  await page.screenshot({path:path.join(artifacts,'prompter-selected.png')});
  await page.keyboard.type('evening');assert.match(await page.locator('.tp-ed').innerText(),/^Good evening/,'typing replaces the selection');
  await dbl('evening');await page.keyboard.press('Backspace');assert.doesNotMatch(await page.locator('.tp-ed').innerText(),/evening/,'delete removes it');
  await page.keyboard.type('morning ');
  await page.keyboard.press('Control+Home');await page.waitForTimeout(150);await page.screenshot({path:path.join(artifacts,'prompter-edge-start.png')});
  await page.keyboard.press('Control+End');await page.waitForTimeout(150);await page.screenshot({path:path.join(artifacts,'prompter-edge-end.png')});
  await page.screenshot({path:path.join(artifacts,'prompter-tab.png')});

  // ---- Play: the overlay and the keys come with it, the notch panel closes, and the panel does not read on its own
  const calls=n=>page.evaluate(n=>window.__calls.filter(c=>c[0]===n).map(c=>c[1]),n);
  const last=()=>page.evaluate(()=>window.__events.filter(e=>e[0]==='prompter-state').pop()[1]);
  const lastW=()=>last().then(p=>p.u); // no cues in this script: units are words
  assert.equal(await page.locator('.tp-reader, .tp-rtype, .tp-edit, [aria-label="Show on screen"]').count(),0,'only the editor here');
  await page.click('.tp-play');await page.waitForTimeout(400);
  assert.equal(await page.locator('.tp').getAttribute('data-mode'),'run');
  assert.deepEqual(await calls('prompter_overlay'),[{on:true,size:1}],'the overlay opens with the reading');
  assert.deepEqual(await calls('prompter_keys'),[{on:true}],'Ctrl+Alt keys only while reading');
  assert.equal((await calls('panel_close')).length,1,'the notch panel closes so the dock shows');
  assert.equal(await last().then(p=>p.on&&p.playing),true,'the overlay is told the state');
  assert.equal(await page.evaluate(()=>document.querySelector('.tp-ed').contentEditable),'false','not edited while it reads');
  await page.waitForTimeout(1200);assert.match(await page.locator('.tp-meta').textContent(),/^Reading · 0:0[1-2] \/ 0:11$/);
  await page.screenshot({path:path.join(artifacts,'prompter-reading.png')});

  // ---- Scroll or Lines goes to the overlay; pause stops the clock; arrows jump sentences, other apps move by a line
  await page.click('.tp-seg [data-m=lines]');assert.equal(await last().then(p=>p.mode),'lines');
  await page.click('.tp-play');assert.equal(await last().then(p=>p.playing),false,'paused');
  const t1=await page.locator('.tp-meta').textContent();await page.waitForTimeout(700);assert.equal(await page.locator('.tp-meta').textContent(),t1);
  assert.match(t1,/^Paused/);
  for(let i=0;i<4;i++)await page.evaluate(()=>window.__emit('prompter-cmd',{cmd:'prev'}));
  assert.equal(await lastW(),0);
  await page.keyboard.press('ArrowRight');assert.equal(await lastW(),3,'next sentence');
  await page.keyboard.press('ArrowRight');assert.equal(await lastW(),6);
  await page.keyboard.press('ArrowLeft');assert.equal(await lastW(),3);
  await page.evaluate(()=>window.__emit('prompter-cmd',{cmd:'forward'}));assert.equal(await lastW(),7,'a line on');

  // ---- no voice follow: the panel never asks for the microphone
  assert.equal(await page.locator('[aria-label="Follow my voice"], .tp-mic').count(),0,'no mic button');
  assert.equal(await page.evaluate(()=>window.__calls.filter(c=>c[0]==='prompter_voice').length),0);

  // ---- speed goes up to 4x; More: mirror and text size for the screen text
  const wpm=()=>page.locator('.tp-wpm em').textContent();
  assert.equal(await wpm(),'150','starts at a normal pace');
  await page.click('[aria-label=Faster]');assert.equal(await wpm(),'160','ten at a time');
  await page.click('[aria-label=Slower]');await page.click('[aria-label=Slower]');assert.equal(await wpm(),'140');
  await page.click('[aria-label="Speed presets"]');await page.click('.fx-menu button:has-text("Fast")');assert.equal(await wpm(),'180','a preset sets the number');
  for(let i=0;i<22;i++)await page.click('[aria-label=Faster]');assert.equal(await wpm(),'400');assert.equal(await page.locator('[aria-label=Faster]').isDisabled(),true,'plus stops at 400');
  for(let i=0;i<34;i++)await page.click('[aria-label=Slower]');assert.equal(await wpm(),'60');assert.equal(await page.locator('[aria-label=Slower]').isDisabled(),true,'minus stops at 60');
  await page.click('[aria-label="Speed presets"]');await page.click('.fx-menu button:has-text("Normal")');assert.equal(await wpm(),'150');
  await page.click('.tp [aria-label=More]');await page.click('.fx-menu button:has-text("Mirror: Off")');
  assert.equal(await last().then(p=>p.mirror),true);
  await page.click('.tp [aria-label=More]');await page.click('.fx-menu button:has-text("Text size: M")');
  assert.deepEqual((await calls('prompter_overlay')).pop(),{on:true,size:2},'the dock takes the new size');
  // ---- the dock's close (or Ctrl+Alt+H) stops reading: overlay and keys go, the script can be edited again
  await page.evaluate(()=>window.__emit('prompter-cmd',{cmd:'close'}));
  assert.deepEqual((await calls('prompter_overlay')).pop(),{on:false,size:2});
  assert.deepEqual((await calls('prompter_keys')).pop(),{on:false});
  assert.equal(await page.locator('.tp').getAttribute('data-mode'),'edit');
  assert.equal(await page.evaluate(()=>document.querySelector('.tp-ed').contentEditable),'plaintext-only');
  assert.equal(await page.locator('.tp-stop').isHidden(),true,'Stop only while reading');assert.equal(await page.locator('.tp-tags').isVisible(),true,'the tag buttons are back');
  await page.screenshot({path:path.join(artifacts,'prompter-editor.png')});

  // ---- a text file opens into the script; # lines are titles, not read
  await page.evaluate(p=>{window.__pick=p},'C:/talk.md');await page.click('.tp-tag.tp-imp');await page.waitForTimeout(150);
  await page.waitForTimeout(200);
  assert.match(await page.locator('.tp-meta').textContent(),/^5 words/);
  assert.match(await page.locator('.tp-ed').textContent(),/^# Intro/);

  // ---- [pause] holds the reading on its word, then it goes on
  await page.click('.tp-ed');await page.keyboard.press('Control+A');await page.keyboard.type('One [pause] two three.');
  await page.click('.tp-play');await page.waitForTimeout(1200);await page.click('.tp-play');
  const held=await last();assert.ok(held.u>1&&held.u<6.2,'still in the pause before "two": '+held.u);
  await page.click('.tp-stop');

  // ---- a file dragged over the tab shows where it goes
  await page.evaluate(()=>document.getElementById('notch').classList.add('dragging'));
  assert.match(await page.evaluate(()=>getComputedStyle(document.querySelector('.tp-stage'),'::after').content),/Drop a Word, PDF or text file/);
  await page.screenshot({path:path.join(artifacts,'prompter-drag.png')});
  await page.evaluate(()=>window.__emit('prompter-drop','C:/talk.docx'));await page.waitForTimeout(100);
  assert.equal(await page.evaluate(()=>document.getElementById('notch').classList.contains('dragging')),false,'the drop clears the mark');

  // ---- the typewriter: a letter strikes the T; a lamp for each third of the line, orange in the last eight characters
  await page.click('.tp-ed');await page.keyboard.press('Control+A');
  const lamp=()=>page.evaluate(()=>+document.querySelector('.tp-caret').dataset.lit);
  await page.keyboard.type('Hi');assert.equal(await lamp(),1,'safe at the start');
  assert.equal(await page.evaluate(()=>document.querySelector('.tp-caret').classList.contains('hit')),true);
  await page.keyboard.type(' there my friends and welcome all');assert.equal(await lamp(),2,'half way');
  await page.keyboard.type(' to our little show today');assert.equal(await lamp(),3,'near the end');
  await page.waitForTimeout(500);await page.screenshot({path:path.join(artifacts,'prompter-lamps.png')});
  const warn=()=>page.evaluate(()=>document.querySelector('.tp-caret').dataset.warn);assert.equal(await warn(),'false','green, not at the margin yet');
  await page.keyboard.type(', so please sit down');assert.equal(await warn(),'true','orange near the margin');
  await page.waitForTimeout(600);await page.screenshot({path:path.join(artifacts,'prompter-warn.png')});
  await page.keyboard.type(' and enjoy everybody welcome');assert.equal(await lamp(),1,'wrapped: one lamp again');assert.equal(await warn(),'false');

  // ---- the panel is drawn scaled on the desktop: the pill stays right at the typing point
  await page.click('.tp-ed');await page.keyboard.press('Control+A');
  await page.evaluate(()=>{const n=document.getElementById('notch');n.style.transform='scale(.8)';n.style.transformOrigin='top left'});
  await page.keyboard.type('The pill waits right where the next letter goes');await page.waitForTimeout(500);
  const off=await page.evaluate(()=>{const r=getSelection().getRangeAt(0).getClientRects()[0],c=document.querySelector('.tp-caret').getBoundingClientRect();return Math.abs(c.left+c.width/2-r.left)});
  assert.ok(off<2,'the pill is off the typing point by '+off+'px');
  await page.evaluate(()=>{const n=document.getElementById('notch');n.style.transform='';n.style.transformOrigin=''});

  // ---- titles and cues are painted differently, the text itself stays plain
  await page.click('.tp-ed');await page.keyboard.press('Control+A');
  await page.keyboard.type('# Opening');await page.keyboard.press('Enter');await page.keyboard.type('Hello [pause] there [smile].');await page.waitForTimeout(150);
  const painted=n=>page.evaluate(n=>[...CSS.highlights.get(n)].map(String),n);
  assert.deepEqual(await painted('tp-sec'),['# Opening']);assert.deepEqual(await painted('tp-cue'),['[pause]','[smile]']);
  assert.equal(await page.locator('.tp-ed span, .tp-ed em').count(),0);
  await page.screenshot({path:path.join(artifacts,'prompter-marks.png')});

  // ---- nothing classic
  for(const sel of ['select','input[type=checkbox]','input[type=range]','input[type=date]'])assert.equal(await page.locator('#prompter '+sel).count(),0,'no classic '+sel);
  assert.deepEqual(errors,[],'no page errors');
  await browser.close();server.close();console.log('prompter-ui PASS');
})().catch(e=>{console.error(e);process.exit(1)});
