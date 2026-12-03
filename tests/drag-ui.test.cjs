// The real panel page with a mocked backend: picking several Tray files, dragging them onto Send, the tab that opens
// while files are held over Send (and goes back), and a folder in Send. No OS input: drags are the events the app gets.
const fs=require('node:fs'),path=require('node:path'),http=require('node:http'),assert=require('node:assert/strict');
const {chromium}=require('playwright'),ui=path.resolve(__dirname,'../ui'),artifacts=path.join(__dirname,'artifacts');
async function run(){
 fs.mkdirSync(artifacts,{recursive:true});
 const server=http.createServer((req,res)=>{const u=req.url.split('?')[0],f=path.join(ui,u==='/'?'index.html':u);if(!f.startsWith(ui)||!fs.existsSync(f)){res.writeHead(404).end();return}res.setHeader('Content-Type',f.endsWith('.js')?'text/javascript':f.endsWith('.css')?'text/css':f.endsWith('.html')?'text/html':'application/octet-stream');res.end(fs.readFileSync(f))});
 await new Promise(r=>server.listen(0,'127.0.0.1',r));let browser;
 try{
  browser=await chromium.launch({channel:'chrome',headless:true});
  const page=await browser.newPage({viewport:{width:744,height:420}});const errors=[];page.on('pageerror',e=>errors.push(e.message));
  await page.addInitScript(()=>{
   const listeners={};window.__fire=(n,p)=>listeners[n]?.({payload:p});window.__calls=[];
   const shelf=['a.pdf','b.png','c.txt'].map(name=>({path:'C:/t/'+name,name,size:1200,directory:false,available:true,count:0}));
   shelf.push({path:'C:/t/Trip',name:'Trip',size:5*1048576,directory:true,available:true,count:3});
   let queue=[];
   window.__TAURI__={event:{listen:async(n,f)=>{listeners[n]=f;return()=>{}}},core:{invoke:async(n,a)=>{
    window.__calls.push({n,a});
    if(n==='shelf_list')return shelf;if(n==='monitors')return[];if(n==='send_list')return queue;
    if(n==='shelf_drag')return window.__end||{accepted:false,at:null};
    if(n==='send_add'){for(const p of a.paths)if(!queue.some(f=>f.path===p))queue.push(shelf.find(f=>f.path===p));return queue}
    return null;
   }}};
  });
  await page.goto('http://127.0.0.1:'+server.address().port+'/?panel=1&scale=1');await page.waitForTimeout(800);
  await page.evaluate(()=>{document.body.classList.add('ready');const n=document.getElementById('notch');n.classList.remove('compact');document.getElementById('expanded').inert=false;n.style.setProperty('background','#050506','important')});
  const view=()=>page.evaluate(()=>document.getElementById('notch').dataset.view);
  const centre=async sel=>{const b=await page.locator(sel).boundingBox();return [b.x+b.width/2,b.y+b.height/2]};
  const called=n=>page.evaluate(k=>window.__calls.filter(c=>c.n===k).map(c=>c.a),n);

  // Pick two with the round mark and Ctrl; the count says so.
  await page.click('header .nav[data-tab=shelf]');await page.waitForSelector('#files .file');
  const item=i=>page.locator('#files .file').nth(i);
  await item(0).hover();await item(0).locator('.file-pick').click();await item(3).locator('.file-open').click({modifiers:['Control']});
  assert.equal(await page.locator('#files .file.picked').count(),2);assert.match(await page.locator('#file-count').textContent(),/^2 selected/);
  assert.deepEqual(await called('shelf_open'),[],'picking does not open');
  await item(1).locator('.file-open').click();await item(1).locator('.file-open').dblclick();
  assert.deepEqual(await called('shelf_open'),[],'a plain click opens nothing: Open is in the right-click menu');
  await page.locator('#notch').screenshot({path:path.join(artifacts,'drag-tray-picked.png')});
  // Shift picks the range, Escape clears.
  await item(1).locator('.file-pick').click();await item(2).locator('.file-open').click({modifiers:['Shift']});assert.equal(await page.locator('#files .file.picked').count(),4);
  // A picked card has one border, the blue one: its focused inner button adds no second ring.
  await page.keyboard.press('Shift');await item(2).locator('.file-open').focus();
  assert.deepEqual(await item(2).locator('.file-open').evaluate(e=>[e.matches(':focus-visible'),getComputedStyle(e).outlineStyle]),[true,'none']);
  await page.keyboard.press('Escape');assert.equal(await page.locator('#files .file.picked').count(),0);
  await item(0).hover();await item(0).locator('.file-pick').click();await item(3).locator('.file-pick').click();

  // Dragging one of them drags both; let go over the Send icon, they are in Send.
  const at=await centre('header .nav[data-tab=send]');await page.evaluate(([x,y])=>{window.__end={accepted:false,at:[x*devicePixelRatio,y*devicePixelRatio]}},at);
  const [x,y]=await centre('#files .file:nth-child(1) .file-open');await page.mouse.move(x,y);await page.mouse.down();await page.mouse.move(x+1,y+14,{steps:4});await page.mouse.up();
  await page.waitForFunction(()=>document.getElementById('notch').dataset.view==='send');
  assert.deepEqual(await called('shelf_drag'),[{paths:['C:/t/a.pdf','C:/t/Trip']}]);assert.deepEqual(await called('send_add'),[{paths:['C:/t/a.pdf','C:/t/Trip']}]);
  await page.waitForFunction(()=>document.getElementById('send-name').textContent==='2 items');
  // The folder is one card, with what is inside.
  await page.click('#send-source');await page.waitForSelector('#send-list .file-card');
  assert.match(await page.locator('#send-list .file-card').nth(1).textContent(),/Trip3 files · 5 MB/);await page.waitForTimeout(700);await page.locator('#notch').screenshot({path:path.join(artifacts,'drag-send-folder.png')});
  await page.click('#send-done');

  // Held over the Tray, then over Send: Send opens. Moved off it without letting go: back to the Tray.
  const dragTo=async p=>page.evaluate(([x,y])=>window.__fire('drag-position',[x*devicePixelRatio,y*devicePixelRatio]),p);
  await page.click('header .nav[data-tab=home]');await page.evaluate(()=>window.__fire('shelf-hover',true));assert.equal(await view(),'shelf');
  const send=await centre('header .nav[data-tab=send]');await dragTo(send);await page.waitForTimeout(350);assert.equal(await view(),'send','resting on Send opens it');
  const inside=await centre('#send');await dragTo(inside);await page.waitForTimeout(500);assert.equal(await view(),'send','stays while the files are over Send');
  await dragTo([300,20]);await page.waitForTimeout(150);await dragTo(inside);await page.waitForTimeout(400);assert.equal(await view(),'send','passing over the header does not lose it');
  await dragTo([300,20]);await page.waitForTimeout(550);assert.equal(await view(),'shelf','off Send: back where it came from');
  // The same when the files leave the notch altogether.
  await dragTo(send);await page.waitForTimeout(350);assert.equal(await view(),'send');await page.evaluate(()=>window.__fire('shelf-hover',false));assert.equal(await view(),'shelf');
  // Let go on Send: it stays.
  await page.evaluate(()=>window.__fire('shelf-hover',true));await dragTo(send);await page.waitForTimeout(350);await page.evaluate(()=>window.__fire('send-updated',[]));await dragTo([300,20]);await page.waitForTimeout(550);assert.equal(await view(),'send');
  assert.deepEqual(errors,[]);
  console.log('PASS several Tray files picked and dragged into Send, folder card, Send opens under held files and goes back');
 }finally{if(browser)await browser.close();server.close()}
}
run().catch(e=>{console.error(e);process.exitCode=1});
