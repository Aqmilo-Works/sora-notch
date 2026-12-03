// With long words everywhere: the right column (agents, plan usage) is never cut, and the card's buttons stay in view,
// under the choices. Long text on the card itself is shortened with "…" on purpose, so the panel does not grow huge.
// Screenshot: tests/artifacts/agent-fit.png.
const {chromium}=require('playwright');
const http=require('node:http'),fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict');
const artifacts=path.join(__dirname,'artifacts');fs.mkdirSync(artifacts,{recursive:true});
const root=path.resolve(__dirname,'../ui');
const type=n=>n.endsWith('.js')?'text/javascript':n.endsWith('.css')?'text/css':n.endsWith('.svg')?'image/svg+xml':n.endsWith('.woff2')?'font/woff2':'text/html';
const server=http.createServer((req,res)=>{const name=req.url.split('?')[0]==='/'?'index.html':req.url.split('?')[0].slice(1);const file=path.join(root,name);if(!file.startsWith(root)||!fs.existsSync(file)){res.writeHead(404).end();return}res.writeHead(200,{'content-type':type(name)});res.end(fs.readFileSync(file))});
const LONG='Change it for new receipts only, leaving the ones already printed and exported exactly as they are, then write down why';
(async()=>{
  await new Promise(r=>server.listen(18783,'127.0.0.1',r));
  const browser=await chromium.launch({channel:process.env.PW_CHANNEL||'chrome',headless:true});
  const page=await browser.newPage({viewport:{width:720,height:720},deviceScaleFactor:2});const errors=[];page.on('pageerror',e=>errors.push(e.message));
  await page.addInitScript(()=>{
    const L={},now=Date.now();window.__emit=(n,p)=>L[n]?.({payload:p});window.__pending=[];
    const s=(id,agent)=>({id,agent,project:'webshop',state:'working',steps:[],count:0,plan:[],action:'',last:'',error:'',changes:[],cwd:'C:\\w',at:now,started:now-80000,prompt:'Fix it'});
    const w=used=>({used,resets:now+9e7,mins:10080});
    window.__TAURI__={event:{listen:async(n,f)=>{L[n]=f;return()=>{}}},core:{invoke:async name=>{
      if(name==='labs_state')return{agents:true};if(name==='agents_state'&&window.__hooks)return[];if(name==='agents_state')return[s('a','claude-code'),s('b','codex'),s('c','gemini'),s('d','antigravity')];if(name==='agent_pending')return window.__pending;if(name==='agent_hooks')return window.__hooks||{claude_code:true};
      if(name==='agent_usage')return{claude:{five_hour:w(60),seven_day:w(30)},codex:{primary:w(95),secondary:w(100)},antigravity:{models:[{label:'Claude Opus 4.6 Thinking Extended',used:80,resets:now+9e8}]}};
      if(['monitors','shelf_list','board_list','history_list','app_marks'].includes(name))return[];if(name==='desktop_preferences')return{preferences:{},shortcut_active:true};return null}}};
  });
  await page.goto('http://127.0.0.1:18783/index.html?panel=1&scale=1&tab=home');await page.addStyleTag({content:'html,body{background:#000!important}'});
  await page.waitForSelector('#home.active');await page.evaluate(()=>window.__emit('panel-show'));await page.waitForTimeout(400);
  await page.click('[data-tab=agents]');await page.waitForTimeout(900);
  const ask=(id,multi,labels)=>page.evaluate(([id,multi,labels,LONG])=>{window.__pending=[{id,session:'a',agent:'claude-code',project:'webshop',tool:'AskUserQuestion',verb:'ask',detail:'',always:null,at:Date.now(),questions:[{question:LONG+'. '+LONG+'. Which one?',multiSelect:multi,options:labels.map(label=>({label,description:LONG+'. '+LONG}))},{question:'And then?',multiSelect:false,options:[{label:'Yes'},{label:'No'}]}]}];window.__emit('agents-pending',window.__pending)},[id,multi,labels,LONG]);
  // The column in full, nothing of it or of the buttons past the notch; the panel stays a sensible height.
  const check=async name=>{await page.waitForTimeout(900);
    const bad=await page.evaluate(()=>{const n=document.querySelector('#notch').getBoundingClientRect(),out=[];
      for(const e of document.querySelectorAll('#ai-side *,#ai-main .ai-actions button')){if(e.closest('[aria-hidden=true],svg')||!e.offsetParent)continue;const c=getComputedStyle(e),r=e.getBoundingClientRect(),what=(e.className||e.tagName)+' "'+e.textContent.trim().slice(0,30)+'"';
        if(c.overflowX!=='visible'&&e.scrollWidth>e.clientWidth+1)out.push('wide '+what);
        const scrolled=e.parentElement.closest('.ai-switch+.ai-usage');
        if((!scrolled&&r.bottom>n.bottom-4)||r.right>n.right+.5)out.push('past the notch '+what)}
      return{out,h:n.height}});
    assert.deepEqual(bad.out,[],name);assert.ok(bad.h<=580,name+' height '+bad.h)};
  const places=()=>page.evaluate(()=>{const low=Math.max(...[...document.querySelectorAll('#ai-main .ai-opt,#ai-main .ai-input')].map(e=>e.getBoundingClientRect().bottom)),b=[...document.querySelectorAll('#ai-main .ai-actions button')];return{text:b.map(e=>e.textContent),under:b.every(e=>e.getBoundingClientRect().top>=low),together:b.every((e,i)=>!i||e.getBoundingClientRect().left-b[i-1].getBoundingClientRect().right<=12)}});

  await ask('q1',true,['A label that is itself rather long, as some agents write them','Banker’s','Truncate','Round up']);await check('several answers, everything long');
  await page.screenshot({path:path.join(artifacts,'agent-fit.png')});
  assert.deepEqual(await places(),{text:['Answer in terminal','Send'],under:true,together:true},'several answers');
  assert.equal(await page.locator('#ai-main .ai-who .ai-link').count(),0,'one way to the terminal, not two');
  await page.locator('#ai-main .ai-other').click();await page.waitForTimeout(700);
  assert.deepEqual(await places(),{text:['Answer in terminal','Cancel','Add'],under:true,together:true},'typing for several answers');
  await page.fill('#ai-main .ai-input',(LONG+'. ').repeat(8));await check('typing, everything long');
  await page.locator('#ai-main .ai-actions .primary').click();await check('added');
  await page.locator('#ai-main .ai-actions .primary').click();await page.waitForTimeout(300);
  // The second question takes one answer: typing it ends with Send.
  await page.locator('#ai-main .ai-other').click();await page.waitForTimeout(700);
  assert.deepEqual(await places(),{text:['Answer in terminal','Cancel','Send'],under:true,together:true},'typing one answer');
  await page.evaluate(()=>{window.__pending=[{id:'p',session:'a',agent:'claude-code',project:'webshop',tool:'Bash',verb:'run a command',detail:Array.from({length:40},(_,i)=>'line '+i).join('\n'),questions:[],always:'Bash(node:*)',at:Date.now()}];window.__emit('agents-pending',window.__pending)});
  await check('a long command keeps Allow in view');

  // A new install with nothing connected: the welcome card alone, no column.
  await page.evaluate(()=>{window.__hooks={claude_code:false};window.__pending=[];window.__emit('agents-updated',[]);window.__emit('agents-pending',[])});
  await page.click('[data-tab=home]');await page.waitForTimeout(300);await page.click('[data-tab=agents]');await page.waitForTimeout(900);
  assert.equal(await page.locator('#ai-main .ai-empty').textContent(),'No agent connected');assert.equal(await page.locator('#ai-side').isHidden(),true,'no usage, no agents');
  assert.deepEqual(errors,[]);console.log('agent-fit PASS');
  await browser.close();server.close();
})().catch(e=>{console.error(e.message);process.exit(1)});
