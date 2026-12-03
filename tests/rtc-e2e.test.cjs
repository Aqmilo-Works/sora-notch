// Send > QR Code over WebRTC, end to end: the Rust side (rtc_share.rs, run as an ignored test) and the phone page
// (share-service/public/s) in a real browser. NODE_PATH=../test-env/node_modules node tests/rtc-e2e.test.cjs
const assert=require('assert'),http=require('http'),fs=require('fs'),path=require('path'),{spawn}=require('child_process'),{chromium}=require('playwright');
const root=path.join(__dirname,'..','share-service','public');
const CSP="default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; connect-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
const server=http.createServer((req,res)=>{let p=decodeURIComponent(new URL(req.url,'http://x').pathname);if(p.endsWith('/'))p+='index.html';const f=path.join(root,p);if(!f.startsWith(root)||!fs.existsSync(f)){res.statusCode=404;return res.end()}
  res.setHeader('Content-Security-Policy',CSP);res.setHeader('Content-Type',{'.html':'text/html','.js':'text/javascript','.css':'text/css','.svg':'image/svg+xml'}[path.extname(f)]||'application/octet-stream');res.end(fs.readFileSync(f))});
(async()=>{
  await new Promise(r=>server.listen(0,'127.0.0.1',r));const base='http://127.0.0.1:'+server.address().port+'/s/';
  const rust=spawn('cargo',['test','--release','--quiet','serves_a_browser','--','--ignored','--nocapture'],{cwd:path.join(__dirname,'..'),env:{...process.env,E2E_SECONDS:'120'}});
  const lines=[];let buf='';rust.stdout.on('data',d=>{buf+=d;let i;while((i=buf.indexOf('\n'))>=0){lines.push(buf.slice(0,i).trim());buf=buf.slice(i+1)}});rust.stderr.on('data',()=>{});
  const until=async(test,ms=60000)=>{const t=Date.now();while(Date.now()-t<ms){const l=lines.find(test);if(l)return l;await new Promise(r=>setTimeout(r,100))}throw new Error('waited for a line; got:\n'+lines.join('\n'))};
  const latest=()=>{const l=[...lines].reverse().find(x=>x.startsWith('LINK '));const [,url,code]=l.split(' ');return {url:url.replace('PAGE/',base),code}};
  let b;
  try{
    await until(l=>l.startsWith('LINK '),300000);const inbox=(await until(l=>l.startsWith('INBOX '))).slice(6);
    b=await chromium.launch({channel:process.env.PW_CHANNEL||'chrome'});const ctx=await b.newContext({acceptDownloads:true});
    // 1. Download: wrong code first, then the right one, then the file; the phone stays connected afterwards.
    const first=latest();let page=await ctx.newPage();const errors=[];page.on('pageerror',e=>errors.push(String(e)));page.on('console',m=>{if(m.type()==='error')errors.push(m.text())});
    await page.goto(first.url);await page.waitForSelector('#unlock:not([hidden])',{timeout:20000});
    assert.equal(await page.evaluate(()=>location.hash),'','the secret leaves the address bar');
    assert.match(await page.textContent('#shown-on'),/TEST-PC/);
    await page.fill('#code','000000');await page.waitForFunction(()=>document.querySelector('#code-err').textContent.includes('not right'));
    await page.fill('#code',latest().code);await page.waitForSelector('#list:not([hidden])');
    assert.equal(await page.textContent('#list-title'),'TEST-PC');assert.equal(await page.locator('#rows .f').count(),1);assert.match(await page.textContent('#who-name'),/./);
    await until(l=>l.startsWith('EVENT connected'));
    const td=Date.now();const [dl]=await Promise.all([page.waitForEvent('download',{timeout:120000}),page.click('#rows .f')]);
    assert.equal(dl.suggestedFilename(),'hello.txt');const got=fs.readFileSync(await dl.path());
    if(process.env.E2E_DOWN_MB){assert.equal(got.length,process.env.E2E_DOWN_MB*1048576);console.log('download took',Date.now()-td,'ms for',got.length,'bytes')}else assert.equal(got.toString(),'hello from the PC');
    await until(l=>l.startsWith('EVENT downloaded'));
    assert.equal(await page.isVisible('#list'),true,'still connected after the only file');assert.equal(latest().url,first.url,'the link stays');
    const [again]=await Promise.all([page.waitForEvent('download',{timeout:120000}),page.click('#rows .f')]);assert.equal(again.suggestedFilename(),'hello.txt','the same file again');
    // 2. The code let one device in: a second visitor is turned away and does not disturb the first; the first then uploads.
    const other=await ctx.newPage();await other.goto(first.url);await other.waitForSelector('#unlock:not([hidden])',{timeout:20000});await other.fill('#code',latest().code);await other.waitForFunction(()=>document.querySelector('#code-err').textContent.includes('not right'));
    assert.equal(await page.isVisible('#list'),true,'the first phone is still in');
    // 3. The PC's own page for that phone: a file added there shows up on the phone, and only the PC can reach it.
    const pc=await (await b.newContext()).newPage();const pcErrors=[];pc.on('pageerror',e=>pcErrors.push(String(e)));pc.on('console',m=>{if(m.type()==='error')pcErrors.push(m.text())});
    const pcUrl=(await until(l=>l.startsWith('PC '))).slice(3);assert.match(pcUrl,/^http:\/\/127\.0\.0\.1:/);
    await pc.goto(pcUrl);await pc.waitForFunction(()=>document.querySelector('#sub').textContent.startsWith('Connected'));
    // Declined first: it never reaches the list. Then accepted: it is saved at once.
    await pc.setInputFiles('#pick',{name:'no-thanks.txt',mimeType:'text/plain',buffer:Buffer.from('x')});assert.equal(await page.isVisible('#ask'),false);await pc.waitForTimeout(1500);assert.equal(await page.isVisible('#ask'),false,'nothing is sent before Send');await pc.click('#go');
    await page.waitForSelector('#ask:not([hidden])',{timeout:20000});await page.click('#ask-no');
    await pc.waitForFunction(()=>document.querySelector('#done').textContent.includes('Declined on the phone'));
    assert.equal(await page.textContent('#list-title'),'TEST-PC');assert.equal(await page.locator('#rows .f').count(),1);
    await pc.setInputFiles('#pick',{name:'from-pc.txt',mimeType:'text/plain',buffer:Buffer.from('sent from the laptop')});await pc.click('#go');
    await page.waitForSelector('#ask:not([hidden])',{timeout:20000});assert.equal(await page.textContent('#ask-title'),'from-pc.txt');
    await page.setViewportSize({width:390,height:760});await page.waitForTimeout(600);await page.screenshot({path:path.join(__dirname,'artifacts','send-phone-ask.png')});
    const [back]=await Promise.all([page.waitForEvent('download',{timeout:60000}),page.click('#ask-yes')]);
    assert.equal(back.suggestedFilename(),'from-pc.txt');assert.equal(fs.readFileSync(await back.path()).toString(),'sent from the laptop');
    await pc.waitForFunction(()=>document.querySelector('#done').textContent.includes('Saved on the phone'));
    await pc.screenshot({path:path.join(__dirname,'artifacts','send-pc-page.png')});
    assert.deepEqual(pcErrors,[],'no errors on the PC page: '+pcErrors.join(' / '));
    const big=Buffer.alloc((+process.env.E2E_MB||3)*1024*1024+123,7);const t0=Date.now();
    await page.setInputFiles('#pick',process.env.E2E_FILE?[process.env.E2E_FILE]:[{name:'photo.jpg',mimeType:'image/jpeg',buffer:big},{name:'note.txt',mimeType:'text/plain',buffer:Buffer.from('hi')}]);
    await page.click('#send');
    // The PC sends while the phone is still sending: both go through.
    await pc.setInputFiles('#pick',{name:'meanwhile.txt',mimeType:'text/plain',buffer:Buffer.from('at the same time')});await pc.click('#go');
    await page.waitForSelector('#ask:not([hidden])',{timeout:20000});
    const [meanwhile]=await Promise.all([page.waitForEvent('download',{timeout:60000}),page.click('#ask-yes')]);assert.equal(fs.readFileSync(await meanwhile.path()).toString(),'at the same time');
    await until(l=>l.startsWith('EVENT offer'));await page.waitForFunction(()=>document.querySelector('#wait-title').textContent==='Sent'||document.querySelector('#xinfo').textContent==='Sent to the PC',{timeout:60000});
    await page.waitForTimeout(1500);await page.screenshot({path:path.join(__dirname,'artifacts','send-phone-page.png'),fullPage:true});await pc.screenshot({path:path.join(__dirname,'artifacts','send-pc-page.png')});
    // Nothing finished is left under "In progress": it is all under "History".
    for (const p of [page, pc]) assert.deepEqual([await p.isVisible('#progress'), await p.isVisible('#history')], [false, true]);
    // The history is a pile until it is clicked.
    for (const p of [page, pc]) { const h = p.locator('#history h2 button'); assert.equal(await h.getAttribute('aria-expanded'), 'false'); await p.locator('#stack').click({position:{x:40,y:20}}); assert.equal(await h.getAttribute('aria-expanded'), 'true'); }
    // The phone leaves by itself: the PC's page sees it go.
    await page.click('#leave');await page.waitForFunction(()=>document.querySelector('#wait-title').textContent==='Disconnected');
    await pc.waitForFunction(()=>document.querySelector('#sub').textContent.startsWith('Disconnected'),null,{timeout:10000});
    fs.writeFileSync(path.join(inbox,'stop.txt'),'');await until(l=>l==='DONE');console.log('upload took',Date.now()-t0,'ms for',process.env.E2E_FILE?fs.statSync(process.env.E2E_FILE).size:big.length+2,'bytes');
    if(!process.env.E2E_FILE)assert(lines.includes('GOT photo.jpg '+big.length),'the photo arrived whole: '+lines.filter(l=>l.startsWith('GOT')).join(', '));if(!process.env.E2E_FILE)assert(lines.includes('GOT note.txt 2'));
    assert.deepEqual(errors,[],'no page errors: '+errors.join(' / '));
    console.log('PASS WebRTC: code (wrong, right), download twice, second phone refused, approved upload of 2 files (3 MB)');
  }finally{if(b)await b.close();rust.kill();server.close()}
})().catch(e=>{console.error(e);process.exitCode=1});
