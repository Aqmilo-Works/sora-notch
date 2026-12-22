// The Microsoft Store edition (labs_state.store): the same features as the GitHub edition (Meeting and Chat included),
// only without the update button (the Store updates it). The full edition: settings-ui and ui tests.
const {chromium}=require('playwright');
const http=require('node:http'),fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict');
const root=path.resolve(__dirname,'../ui');
const types={'.html':'text/html','.js':'text/javascript','.css':'text/css','.svg':'image/svg+xml','.png':'image/png','.woff2':'font/woff2'};
const server=http.createServer((req,res)=>{const u=req.url.split('?')[0];const file=path.join(root,u==='/'?'index.html':u.slice(1));if(!file.startsWith(root)||!fs.existsSync(file)){res.writeHead(404);return res.end()}res.setHeader('Content-Type',types[path.extname(file)]||'application/octet-stream');res.end(fs.readFileSync(file))});
(async()=>{
  await new Promise(r=>server.listen(18768,'127.0.0.1',r));
  const browser=await chromium.launch({channel:process.env.PW_CHANNEL||'chrome',headless:true});
  const page=await browser.newPage({viewport:{width:900,height:700}});const errors=[];page.on('pageerror',e=>errors.push(e.message));
  await page.addInitScript(()=>{
    const desk={shortcut:'Ctrl+Alt+Space',hide_maximized:false,game_mode:'off',edge_handle:true,notch_position:'center',notch_display:'primary',notch_size:100,feature_agents:false,feature_meeting:false,feature_local_ai:false,feature_whatsapp:false,hide_chat_text:false,meeting_language:'auto',meeting_words:''};
    window.__TAURI__={event:{listen:async()=>()=>{}},core:{invoke:async(name)=>{
      if(name==='labs_state')return{agents:false,meeting:false,local_ai:false,whatsapp:false,store:true};
      if(name==='desktop_preferences')return{preferences:desk,maximized:false,fullscreen:false};
      if(name==='app_version')return'2.0.0';if(name==='startup_enabled')return false;if(name==='notch_displays')return[];
      if(name==='check_update')return{configured:false,available:false,current:'2.0.0',latest:'',size:0};
      if(name==='meeting_list')return{folder:'Documents/Sora Recordings',items:[],consent_seen:true};
      if(name==='meeting_scan')return{isolation:true,build:26100,candidates:[]};
      return null}}};
  });
  await page.goto('http://127.0.0.1:18768/settings.html');await page.evaluate(()=>document.fonts.ready);
  await page.waitForFunction(()=>!document.getElementById('updates-group'),null,{timeout:3000});
  assert.equal(await page.locator('.tab[data-section=meeting]').count(),1,'Meeting tab');
  assert.equal(await page.locator('.tab[data-section=chats]').count(),1,'Chat tab');
  await page.goto('http://127.0.0.1:18768/index.html');
  await page.waitForTimeout(1000);
  assert.notEqual(await page.evaluate(()=>document.getElementById('history-button').style.display),'none','chat history button');
  assert.deepEqual(errors,[]);await browser.close();server.close();console.log('store-ui PASS');
})().catch(e=>{console.error(e);process.exit(1)});
