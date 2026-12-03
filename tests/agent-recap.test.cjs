// Weekly recap: the sheet in the Agents tab (numbers, and to their right the last eight months as an activity grid, weeks from Sunday) and
// the share picture it saves (tray face, prompts, 12-week activity grid, three numbers, SORA NOTCH).
// Screenshots: tests/artifacts/agent-recap.png, agent-recap-activity.png (the two pages), agent-recap-share.png.
const {chromium}=require('playwright');
const http=require('node:http'),fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict');
const artifacts=path.join(__dirname,'artifacts');fs.mkdirSync(artifacts,{recursive:true});
const root=path.resolve(__dirname,'../ui');
const type=n=>n.endsWith('.js')?'text/javascript':n.endsWith('.css')?'text/css':n.endsWith('.svg')?'image/svg+xml':n.endsWith('.woff2')?'font/woff2':'text/html';
const server=http.createServer((req,res)=>{const name=req.url.split('?')[0]==='/'?'index.html':req.url.split('?')[0].slice(1);const file=path.join(root,name);if(!file.startsWith(root)||!fs.existsSync(file)){res.writeHead(404).end();return}res.writeHead(200,{'content-type':type(name)}).end(fs.readFileSync(file))});
(async()=>{
  await new Promise(r=>server.listen(18783,'127.0.0.1',r));
  const browser=await chromium.launch({channel:process.env.PW_CHANNEL||'chrome',headless:true});
  const page=await browser.newPage({viewport:{width:900,height:420},deviceScaleFactor:2});const errors=[];page.on('pageerror',e=>errors.push(e.message));
  // A past week, so every day of its column has already happened.
  await page.addInitScript(()=>{
    const names=['Monday','Tuesday','Wednesday','Thursday','Friday','Saturday','Sunday'];
    const days=i=>Object.fromEntries(names.map((d,j)=>[d,(i*7+j*3)%11*6]).filter(([,n])=>n));
    const history=Object.fromEntries(Array.from({length:11},(_,i)=>[new Date(Date.UTC(2026,0,5)+(i+1)*7*864e5).toISOString().slice(0,10),days(i)]));
    // The newest week: Monday the most prompts of all, Tuesday none.
    history['2026-03-23']={Monday:100,Wednesday:2};
    window.__recap={week:'2026-03-23',on:true,fresh:false,history,data:{sessions:9,turns:473,minutes:83,files:90,added:2136,removed:24,commands:369,permissions:14,questions:119,longest_minutes:2,agents:{antigravity:9},projects:{billing:9},days:{Monday:100}}};
    window.__calls=[];const L={};window.__emit=(n,p)=>L[n]?.({payload:p});
    window.__TAURI__={event:{listen:async(n,f)=>{L[n]=f;return()=>{}}},core:{invoke:async(name,a)=>{
      window.__calls.push([name,a]);
      if(name==='labs_state')return{agents:true,meeting:false,local_ai:false};
      if(name==='agents_state')return window.__sessions||[];
      if(name==='agent_pending')return[];
      if(name==='agent_hooks')return{claude_code:true,codex:true,stale:[]};
      if(name==='agent_recap'){await new Promise(r=>setTimeout(r,window.__slow||0));return window.__recap}
      if(name==='agent_recap_save')return'C:\\Pictures\\Sora weekly recap.png';
      if(name==='app_marks'||name==='monitors'||name==='shelf_list'||name==='board_list'||name==='history_list')return[];
      if(name==='desktop_preferences')return{preferences:{},shortcut_active:true};return null}}};
  });
  await page.clock.setFixedTime(new Date('2026-03-30T12:00:00'));
  await page.goto('http://127.0.0.1:18783/index.html?panel=1&scale=0.85&tab=home');await page.addStyleTag({content:'html,body{background:#000!important}'});
  await page.waitForSelector('#home.active');await page.evaluate(()=>window.__emit('panel-show'));await page.waitForTimeout(400);
  // The header button is there on the Agents tab only, and opens the recap also while an agent is at work (no idle card, no text button then).
  await page.evaluate(()=>{window.__sessions=[{id:'s1',agent:'claude-code',project:'korus',state:'working',steps:[],plan:[],changes:[],count:1,at:Date.now(),started:Date.now(),prompt:'Fix it'}]});
  const button=page.locator('#recap-button');
  // The first opening, with a slow answer: the Agents tab redraws while the recap is still on its way, and the card must
  // show it when it comes.
  assert.ok(await button.isHidden(),'not on Home');
  await page.click('[data-tab=agents]');await page.waitForSelector('#agents.active .ai-card');await page.waitForTimeout(500);
  await page.evaluate(()=>{window.__slow=250});
  assert.equal(await button.getAttribute('aria-label'),'Weekly recap');assert.equal(await button.locator('svg').count(),1,'an icon only');
  await button.click();await page.evaluate(()=>window.__emit('agents-updated',window.__sessions));
  await page.waitForSelector('.ai-card[data-kind=recap]');await page.waitForTimeout(700);
  assert.equal(await button.getAttribute('aria-pressed'),'true');
  assert.equal(await page.locator('.ai-face').count(),0,'no face on the card in the notch');
  assert.equal(await page.locator('.ai-recap div').count(),6,'the numbers arrived on the card');
  await button.click();await page.waitForSelector('.ai-card[data-kind=overview]');
  assert.equal(await button.getAttribute('aria-pressed'),'false','pressed again, it closes');
  await page.screenshot({path:path.join(artifacts,'agent-recap-button.png')});
  await button.click();await page.waitForSelector('.ai-card[data-kind=recap]');
  await page.click('[data-tab=home]');await page.waitForSelector('#home.active');
  assert.ok(await button.isHidden(),'gone on another tab');
  // Back on the tab: the agent at work, not the recap that was open when it was left.
  await page.click('[data-tab=agents]');await page.waitForSelector('#agents.active .ai-card[data-kind=overview]');
  assert.equal(await button.getAttribute('aria-pressed'),'false');
  await button.click();await page.waitForSelector('.ai-card[data-kind=recap]');await page.waitForTimeout(700);
  assert.equal(await button.getAttribute('aria-pressed'),'true');
  await page.locator('#notch').screenshot({path:path.join(artifacts,'agent-recap.png')});
  const tab=()=>page.locator('.ai-recap-tab[aria-pressed=true]').textContent();
  // Nothing is cut off: the title and the buttons sit inside the card's column.
  const main=await page.locator('#ai-main').boundingBox();
  for(const part of ['.ai-recap-head','.ai-recap-foot']){const b=await page.locator(part).boundingBox();assert.ok(b.y>=main.y-1&&b.y+b.height<=main.y+main.height+1,part+' fits')}
  assert.equal(await tab(),'Numbers');
  // The recap has a taller panel; leaving it gives the normal one back.
  const height=()=>page.locator('#notch').evaluate(e=>e.offsetHeight);
  assert.equal(await height(),302,'a taller panel for the recap');
  assert.doesNotMatch(await page.locator('.ai-card[data-kind=recap]').textContent(),/billing|project/i,'no project name, no Hide project');
  const tile=()=>page.locator('.ai-recap div').first().evaluate(e=>e.offsetHeight);
  assert.equal(await tile(),63);
  // Text on the left of its tile, in the middle from top to bottom.
  const place2=await page.locator('.ai-recap div').evaluateAll(l=>l.map(t=>{const r=t.getBoundingClientRect(),a=t.firstChild.getBoundingClientRect(),z=t.lastChild.getBoundingClientRect();return[a.left-r.left,Math.abs((a.top-r.top)-(r.bottom-z.bottom))]}));
  assert.ok(place2.every(([left,off])=>left<20&&off<=1),'left and vertically centred: '+place2);
  const box=await page.locator('.ai-recap-pages').boundingBox();
  await page.mouse.move(box.x+box.width/2,box.y+box.height/2);await page.mouse.wheel(0,100);await page.waitForTimeout(1500);
  assert.equal(await tab(),'Activity','the wheel turns to the grid');
  assert.equal(await height(),302,'both pages share the panel');
  assert.ok(await page.locator('text=This week').isHidden(),'no week switch on the activity page');
  assert.ok(await page.evaluate(()=>{const b=document.querySelector('.ai-card[data-kind=recap] .ai-body');return b.scrollHeight<=b.clientHeight}),'nothing is clipped');
  const column=await page.locator('#ai-main').boundingBox();
  for(const part of ['.ai-recap-head','.ai-recap-foot','.ai-heat-key']){const b=await page.locator(part).boundingBox();assert.ok(b.y>=column.y-1&&b.y+b.height<=column.y+column.height+1,part+' fits on the activity page')}
  await page.locator('#notch').screenshot({path:path.join(artifacts,'agent-recap-activity.png')});
  const months=await page.locator('.ai-heat small').evaluateAll(l=>l.filter(e=>e.style.gridRowStart==='1').map(e=>e.textContent));
  assert.deepEqual(months,'Aug Sep Oct Nov Dec Jan Feb Mar'.split(' '),'the eight months up to the recap week, across the new year');
  assert.equal(await page.locator('.ai-heat i').count(),243,'one square for each day of Aug 2025 to Mar 2026');
  assert.equal(await page.locator('.ai-recap-line').textContent(),'Prompts per day · Aug 2025 – Mar 2026LessMore');
  // Month names, day names and squares as one block in the middle of the notch.
  const sides=await page.evaluate(()=>{const n=document.getElementById('notch').getBoundingClientRect(),all=[...document.querySelectorAll('.ai-heat-grid > *')].map(e=>{if(e.tagName==='I')return e.getBoundingClientRect();const r=document.createRange();r.selectNodeContents(e);return r.getBoundingClientRect()});return[Math.min(...all.map(r=>r.left))-n.left,n.right-Math.max(...all.map(r=>r.right))]});
  assert.ok(Math.abs(sides[0]-sides[1])<=1.5,'as far from the left edge as from the right: '+sides);
  // Weeks start on Sunday (row 2 of the grid): Jan 1 2026 is a Thursday, and Mar 23, the busiest day, a Monday.
  const place=e=>[e.style.gridColumnStart,e.style.gridRowStart].map(Number);
  assert.deepEqual(await page.locator('.ai-heat i').first().evaluate(place),[2,7]);
  assert.deepEqual(await page.locator('.ai-heat i[data-level="4"]').last().evaluate(place),[36,3]);
  assert.equal(await page.locator('.ai-heat small',{hasText:'Mon'}).evaluate(e=>e.style.gridRowStart),'3','Mon is the second row');
  // Even grid: every square the same size, the same step across and down.
  const grid=await page.evaluate(()=>{const r=[...document.querySelectorAll('.ai-heat i')].map(e=>e.getBoundingClientRect()),u=v=>[...new Set(v.map(n=>Math.round(n*10)/10))].sort((a,b)=>a-b),steps=v=>{const s=[...v].sort((a,b)=>a-b);return u(s.slice(1).map((x,i)=>x-s[i]).filter(d=>d>1))};return{size:u(r.flatMap(b=>[b.width,b.height])),x:steps(r.map(b=>b.x)),y:steps(r.map(b=>b.y))}});
  assert.deepEqual(grid,{size:[11.5],x:[14.5],y:[14.5]},'whole screen pixels at scale 0.85');
  assert.equal(await page.locator('.ai-heat-key span').count(),5,'the Less to More key');
  await page.click('#recap-button');await page.click('#recap-button');await page.waitForTimeout(700);
  assert.equal(await tab(),'Activity','reopened on the same page');
  assert.ok(await page.locator('text=This week').isHidden());
  assert.equal(await height(),302,'and the height');
  await page.click('text=Numbers');await page.waitForTimeout(900);
  assert.ok(await page.locator('text=This week').isVisible(),'the week switch is back');
  assert.equal(await page.locator('.ai-recap-pages').evaluate(e=>e.scrollLeft),0);
  assert.equal(await height(),302);
  assert.equal(await tile(),63,'the number tiles did not grow');
  await page.click('text=Close');await page.waitForTimeout(600);
  assert.equal(await height(),234,'closed, the panel is its normal height again');
  await page.click('#recap-button');await page.waitForSelector('.ai-card[data-kind=recap]');await page.waitForTimeout(700);
  const save=async()=>{
    await page.evaluate(()=>{window.__calls=[]});await page.click('text=Save image');
    await page.waitForFunction(()=>window.__calls.some(c=>c[0]==='agent_recap_save'));
    return page.evaluate(async()=>{
      const url=window.__calls.find(c=>c[0]==='agent_recap_save')[1].png,img=new Image();img.src=url;await img.decode();
      const c=document.createElement('canvas');c.width=img.width;c.height=img.height;const g=c.getContext('2d');g.drawImage(img,0,0);
      const hex=(x,y)=>'#'+[...g.getImageData(x,y,1,1).data.slice(0,3)].map(v=>v.toString(16).padStart(2,'0')).join('');
      // Centres of the cells: 12 columns from x 120, 7 rows from y 950, 76.4 apart.
      const cell=(col,row)=>hex(Math.round(120+col*76.4),Math.round(950+row*76.4));
      return{url,size:[img.width,img.height],face:hex(Math.round(150+(45.4-28.8)*1.5),Math.round(200+(24.8-26)*1.5)),monday:cell(11,0),tuesday:cell(11,1),wednesday:cell(11,2),sunday:cell(11,6)};
    });
  };
  const shot=await save();
  fs.writeFileSync(path.join(artifacts,'agent-recap-share.png'),Buffer.from(shot.url.split(',')[1],'base64'));
  assert.deepEqual(shot.size,[1080,1920]);
  assert.equal(shot.face,'#ffffff','the tray face is drawn');
  assert.equal(shot.monday,'#f5f5f7','the busiest day has the brightest square');
  assert.equal(shot.tuesday,'#141416','a day without prompts is an empty square');
  assert.equal(shot.wednesday,'#2b2b2f','a quiet day is the dimmest square');
  // A new month comes in whole and the oldest one goes, also while the numbers are still about last week.
  await page.clock.setFixedTime(new Date('2026-04-01T09:00:00'));
  await page.click('#recap-button');await page.click('#recap-button');await page.waitForTimeout(900);
  assert.deepEqual(await page.locator('.ai-heat small').evaluateAll(l=>l.filter(e=>e.style.gridRowStart==='1').map(e=>e.textContent)),'Sep Oct Nov Dec Jan Feb Mar Apr'.split(' '));
  assert.equal(await page.locator('.ai-heat i').count(),242,'Sep 2025 to the end of April 2026');
  await page.clock.setFixedTime(new Date('2026-12-01T12:00:00'));
  // No history at all (an older answer) still draws: an empty grid.
  await page.evaluate(()=>{delete window.__recap.history});
  await page.click('text=This week');await page.waitForTimeout(500);
  assert.equal((await save()).monday,'#141416');
  // A week that has not happened yet: its days are left out of the grid.
  await page.evaluate(()=>{window.__recap.week='2099-01-05'});
  await page.click('text=Last week');await page.waitForTimeout(500);
  assert.equal((await save()).sunday,'#000000','days to come have no square');
  assert.deepEqual(errors,[]);
  console.log('agent-recap PASS');
  await browser.close();server.close();
})().catch(e=>{console.error(e);process.exit(1)});
