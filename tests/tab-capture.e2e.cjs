// A real browser records one tab through Sora's own page and server. Two tabs play different tones; only the picked
// tab's tone may reach the file. Needs cargo and Edge (or PW_CHANNEL=chrome):
//   node tests/tab-capture.e2e.cjs
const {chromium}=require('playwright'),assert=require('assert'),fs=require('fs'),os=require('os'),path=require('path'),http=require('http'),{spawn}=require('child_process');
const wait=ms=>new Promise(r=>setTimeout(r,ms));
const tone=(title,hz)=>`<!doctype html><title>${title}</title><body><script>const c=new AudioContext(),o=c.createOscillator(),g=c.createGain();o.frequency.value=${hz};g.gain.value=0.01;o.connect(g).connect(c.destination);o.start();c.resume()</script>`;
// The tones are real but very quiet (-40 dB): with the browser muted, tab capture hears nothing.
// Strength of one frequency in the left channel (Goertzel), as an amplitude.
function level(wav,hz){const n=(wav.length-44)/4,k=2*Math.cos(2*Math.PI*hz/48000);let a=0,b=0;for(let i=0;i<n;i++){const s=wav.readInt16LE(44+i*4)/32768+k*a-b;b=a;a=s}return 2*Math.sqrt(a*a+b*b-k*a*b)/n}
(async()=>{
  const dir=fs.mkdtempSync(path.join(os.tmpdir(),'sora-tab-'));
  const cargo=spawn('cargo',['test','--release','--locked','serves_a_real_browser','--','--ignored','--nocapture'],{cwd:path.join(__dirname,'..'),env:{...process.env,SORA_TAB_DIR:dir},stdio:['ignore','pipe','pipe']});
  let log='';cargo.stdout.on('data',d=>log+=d);cargo.stderr.on('data',d=>log+=d);
  const done=new Promise(r=>cargo.on('exit',r));
  const sites=http.createServer((q,s)=>{s.setHeader('Content-Type','text/html');s.end(q.url==='/meet'?tone('SoraMeetingTab',440):tone('OtherTab',1500))});
  await new Promise(r=>sites.listen(0,'127.0.0.1',r));
  let browser;
  try{
    while(!fs.existsSync(path.join(dir,'url.txt'))){if(cargo.exitCode!==null)throw new Error(log);await wait(500)}
    const url=fs.readFileSync(path.join(dir,'url.txt'),'utf8');
    browser=await chromium.launch({channel:process.env.PW_CHANNEL||'msedge',args:['--auto-select-tab-capture-source-by-title=SoraMeetingTab','--autoplay-policy=no-user-gesture-required'],ignoreDefaultArgs:['--mute-audio']});
    const context=await browser.newContext(),site=`http://127.0.0.1:${sites.address().port}`;
    for(const p of ['/meet','/other'])await(await context.newPage()).goto(site+p);
    const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(String(e)));page.on('console',m=>m.type()==='error'&&errors.push(m.text()));
    await page.goto(url);await page.click('#go');
    await page.waitForFunction(()=>document.getElementById('title').textContent==='Recording this tab',null,{timeout:20000}).catch(async e=>{throw new Error(await page.locator('#text').textContent()+' '+errors.join(' | '))});
    await wait(5000);
    // What "Stop sharing" in the browser does.
    await page.evaluate(()=>stop());
    await page.waitForFunction(()=>document.getElementById('title').textContent==='Recording ended');
    assert.equal(await done,0,log);
    const wav=fs.readFileSync(path.join(dir,'tab.wav')),seconds=(wav.length-44)/192000,meet=level(wav,440),other=level(wav,1500);
    console.log({seconds,meet,other,errors});
    assert.ok(seconds>3,'seconds of sound');assert.ok(meet>0.002,'the picked tab is heard');assert.ok(other<meet/100,'the other tab stays out');assert.deepEqual(errors,[]);
    console.log('tab-capture PASS');
  }finally{await browser?.close();sites.close();cargo.kill();fs.rmSync(dir,{recursive:true,force:true})}
})().catch(e=>{console.error(e);process.exit(1)});
