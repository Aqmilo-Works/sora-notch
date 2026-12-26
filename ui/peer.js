// Send > Sora Contact (src/peer.rs): its own card over the Send view, under the panel's tab row. Contacts are other Soras, paired once with an
// invite code and a number both sides compare. Nothing is queued: a contact that is not online simply cannot be sent to.
// A transfer is drawn as a paper plane (peer-flight.js).
import {createFlight} from './peer-flight.js';

const el=(tag,cls,text)=>{const e=document.createElement(tag);if(cls)e.className=cls;if(text!==undefined)e.textContent=text;return e};
const button=(cls,text,click)=>{const b=el('button',cls,text);b.type='button';b.onclick=click;return b};
const face=()=>{const f=el('div','pc-face');f.append(el('i'),el('i'));return f};
const initials=name=>{const w=name.split(/[\s_-]+/).filter(Boolean);return(w.length>1?w[0][0]+w[1][0]:(w[0]||'?').slice(0,2)).toUpperCase()};
import {MACHINE} from './logic.js';
const METHODS=[...(MACHINE==='Mac'?[['airdrop','AirDrop']]:[]),['localsend','LocalSend'],['quickshare','Quick Share'],['browser','QR Code'],['contact','Contact']];
// How tall the notch is for each screen (notch px). Off and empty match the sheet of the other ways (send.js).
const HEIGHT={off:294,empty:294,few:294,list:382,share:433,enter:340,pair:332,flight:350};
const ARC='<svg class="pc-ring" viewBox="0 0 84 84" aria-hidden="true"><circle cx="42" cy="42" r="40"/><circle class="pc-ring-lit" cx="42" cy="42" r="40" pathLength="100" stroke-dasharray="100" stroke-dashoffset="100"/></svg>';

/** hooks: changed(), picked(), height(px), close(), method(name), retry(), cancel() */
export function createContacts(invoke,hooks){
  let state={on:false,contacts:[],pair:null},view='main',tab='share',error='',message='',busy='',removing='',fresh=true,height=0,pairWait=false;
  // After a refused code Connect rests a moment, so hammering it neither dials again and again nor moves anything.
  let restUntil=0;const REST=2000;
  let invite={code:'',until:0},clock=0,typed='',flashTimer=0;
  // The transfer on screen: who, how far, how it ended.
  let job={name:'',kind:'send',phase:'',sent:0,total:0,line:'',title:'',text:'',at:0,from:0},told=false,still=false;
  let selected=(()=>{try{return localStorage.getItem('send-contact')||''}catch{return ''}})();
  const online=new Map(),checking=new Set();
  const current=()=>{const c=(state.contacts||[]).find(c=>c.id===selected);return c?{...c,online:online.get(c.id)}:null};
  const select=id=>{selected=id;try{localStorage.setItem('send-contact',id)}catch{}};

  // ----- the view and its frame -----
  let root=null,body,title,back,wayButton,menu,flightBox,canvas,flight,parts={};
  // Turn off is an icon in the panel's own header, where the (i) usually is.
  const offButton=document.getElementById('peer-off');
  if(offButton)offButton.onclick=()=>run('off',async()=>{await invoke('peer_enable',{on:false});online.clear();view='main';await refresh()});
  function paintOff(){
    const on=!!root&&!root.hidden&&state.on;
    document.getElementById('notch')?.classList.toggle('contact-on',on);
    if(offButton){offButton.hidden=!on;offButton.disabled=!!busy;offButton.setAttribute('aria-label',busy==='off'?'Turning off…':'Turn off Direct Transfer')}
  }
  function build(){
    if(root)return;
    root=el('div');root.id='contact-view';root.hidden=true;
    const head=el('div','pc-head');title=el('b','pc-title');
    const way=el('div','pc-way');
    wayButton=button('pc-pill pc-way-button','Contact',()=>{menu.hidden=!menu.hidden;wayButton.setAttribute('aria-expanded',String(!menu.hidden))});
    wayButton.append(el('i'));wayButton.setAttribute('aria-haspopup','listbox');wayButton.setAttribute('aria-expanded','false');
    menu=el('div','pc-menu');menu.hidden=true;menu.setAttribute('role','listbox');
    for(const [id,label] of METHODS){const b=button('',label,()=>{menu.hidden=true;if(id!=='contact')hooks.method(id)});b.dataset.method=id;b.setAttribute('aria-selected',String(id==='contact'));menu.append(b)}
    way.append(wayButton,menu);
    back=button('pc-pill pc-back','Back',()=>{view='main';error='';fresh=true;draw()});back.hidden=true;
    const end=el('div','pc-end');end.append(back,button('pc-pill main pc-done','Done',()=>hooks.close()));
    head.append(title,way,end);
    body=el('div','pc-body');
    flightBox=el('div','pc-flight');flightBox.hidden=true;
    canvas=el('canvas','pc-sky');canvas.setAttribute('aria-hidden','true');canvas.hidden=true;
    buildFlight();
    root.append(head,body,flightBox,canvas);
    root.addEventListener('pointerdown',e=>{if(!menu.hidden&&!e.target.closest('.pc-way'))menu.hidden=true});
    (document.getElementById('expanded')||document.getElementById('notch')||document.body).append(root);
    flight=createFlight(canvas,{
      faces:()=>[parts.mine,parts.theirs],
      visible:()=>{const n=document.getElementById('notch');return !root.hidden&&!document.hidden&&!n?.classList.contains('compact')&&(!n?.dataset.view||n.dataset.view.startsWith('send'))},
      shake:y=>{root.style.translate=y?`0 ${y}px`:''},
      say:()=>{told=true;paintFlight()},still:()=>{still=true;paintFlight()},
    });
  }
  function buildFlight(){
    const person=(cls,node,name)=>{const at=el('div','pc-at '+cls);at.append(node,el('span','pc-name',name));return at};
    parts.mine=face();parts.theirs=face();
    const them=person('them',parts.theirs,'');them.insertAdjacentHTML('afterbegin',ARC);
    parts.name=them.querySelector('.pc-name');parts.ring=them.querySelector('.pc-ring-lit');
    const zz=el('div','pc-zz');zz.setAttribute('aria-hidden','true');zz.append(el('span','','z'),el('span','','z'),el('span','','z'));
    flightBox.append(person('me',parts.mine,'You'),them,zz);
    for(const kind of ['send','paused','done','offline']){
      const big=el('div','pc-big');big.dataset.for=kind;big.setAttribute('role','status');
      parts['big-'+kind]=big.appendChild(el('b'));parts['small-'+kind]=big.appendChild(el('small'));flightBox.append(big);
      const below=el('div','pc-below');below.dataset.for=kind;
      if(kind==='send')below.append(button('pc-pill','Cancel',()=>hooks.cancel()));
      else if(kind==='done')below.append(button('pc-pill main','OK',home));
      else{below.append(button('pc-pill','Back',home));if(kind==='paused')below.append(button('pc-pill main','Send again',()=>hooks.retry()))}
      flightBox.append(below);
    }
  }
  const home=()=>{view='main';flight?.go('');fresh=true;draw()};

  function paintFlight(){
    if(view!=='flight')return;
    const k=job.kind,percent=job.total?Math.floor(job.sent/job.total*100):0;
    flightBox.dataset.state=k;flightBox.classList.toggle('asleep',k==='offline'&&job.title==='Offline');flightBox.classList.toggle('told',told);flightBox.classList.toggle('still',still);
    title.textContent=k==='send'?(job.phase==='moving'?'Sending':'Waiting'):k==='paused'?'Not finished':k==='done'?'Sent':job.title==='Offline'?'Not reachable':job.title;
    parts.name.textContent=job.name;
    const big=parts['big-send'],small=parts['small-send'],moving=job.phase==='moving';
    big.className=moving?'':'word';
    big.textContent=moving?percent+'%':job.phase==='waiting'?'Waiting':'Connecting';
    small.textContent=moving?job.line:job.phase==='waiting'?job.name+' has to accept.':'Reaching '+job.name+'…';
    parts.ring.style.strokeDashoffset=String(100-percent);
    parts['big-paused'].className=parts['big-done'].className=parts['big-offline'].className='word';
    if(k==='paused'){parts['big-paused'].textContent='Stopped at '+Math.floor(job.at*100)+'%';parts['small-paused'].textContent=job.text}
    if(k==='done'){parts['big-done'].textContent='Sent';parts['small-done'].textContent=job.text}
    if(k==='offline'){parts['big-offline'].textContent=job.title;parts['small-offline'].textContent=job.text}
    for(const n of ['big-send','big-paused','big-done','big-offline'])parts[n].parentElement.title=parts[n.replace('big','small')].textContent;
    // Only the words and buttons of this state can be reached.
    for(const node of flightBox.querySelectorAll('[data-for]'))node.setAttribute('aria-hidden',String(node.dataset.for!==k));
  }
  function showFlight(kind,options){
    build();job.kind=kind;told=kind==='send';still=false;view='flight';draw();
    flight.go(kind,options);paintFlight();
  }

  // ----- contacts, adding, pairing -----
  const screen=()=>view==='flight'?'flight':state.pair||pairWait?'pair':!state.on||busy==='on'||busy==='off'?'off':view==='add'?tab:!state.contacts.length?'empty':state.contacts.length<=6?'few':'list';
  // The screen is rebuilt on every change; its entrance must not play again each time. A negative delay carries the
  // animation on from when the screen opened, so once that is over nothing moves.
  let onScreen='',opened=0;
  const carryOn=(node,delay=0)=>{node.style.animationDelay=(delay-(performance.now()-opened)/1000)+'s'};
  function draw(){
    if(!root||root.hidden)return;
    const now=screen(),inFlight=now==='flight';
    root.dataset.screen=now;{const stage=now==='enter'?'share':now;if(stage!==onScreen){onScreen=stage;opened=performance.now()}}
    flightBox.hidden=canvas.hidden=!inFlight;body.hidden=inFlight;
    const h=HEIGHT[now];if(h!==height){height=h;hooks.height(h)}
    back.hidden=now!=='share'&&now!=='enter';paintOff();
    if(inFlight){body.replaceChildren();paintFlight();return}
    const adding=now==='pair'||now==='share'||now==='enter';
    // What just happened ("Added …", an error) takes the title's place for a moment.
    title.textContent=adding?'Add contact':message||(now!=='off'&&error)||'Direct Transfer';title.title=title.textContent;
    if(now==='off')middle('Direct Transfer is off',busy==='on'?'Turning on…':busy==='off'?'Turning off…':'Turn on',()=>run('on',async()=>{await invoke('peer_enable',{on:true});await refresh();checkAll()}),error,!!busy);
    else if(now==='pair')drawPair();
    else if(now==='share'||now==='enter')drawAdd(now);
    else if(now==='empty'){const box=el('div','pc-middle');box.append(crowd(),el('strong','','No contacts yet'));body.replaceChildren(box)}
    else drawList();
    fresh=false;
  }
  function middle(text,action,click,note,waiting){
    const box=el('div','pc-middle'),go=button('pc-pill main',action,click);go.disabled=!!waiting;box.append(busy==='on'?face():dozing(),el('strong','',text),go);
    if(note)box.append(el('small','pc-note',note));
    body.replaceChildren(box);
  }
  // Off: asleep.
  function dozing(){
    const bed=el('div','pc-dozing'),one=face(),zz=el('div','pc-zz');one.classList.add('sleep');zz.setAttribute('aria-hidden','true');
    zz.append(el('span','','z'),el('span','','z'),el('span','','z'));bed.append(one,zz);return bed;
  }
  // Nobody yet: a stack of faces and a plus, which adds.
  function crowd(){
    const all=button('pc-crowd','',openAdd),stack=el('span','pc-stack');all.setAttribute('aria-label','Add contact');
    for(const tone of ['tan','blue','white','dim']){const one=face();one.classList.add(tone);stack.append(one)}
    all.append(stack,el('span','pc-plus'));return all;
  }
  function drawList(){
    const all=state.contacts,few=all.length<=6;
    let grid=body.querySelector('.pc-grid');
    if(!grid){grid=el('div','pc-grid');body.replaceChildren(grid)}
    grid.classList.toggle('few',few);grid.classList.toggle('many',few&&all.length>4);
    // Reachable first, then by name: the people you can send to are never below the fold.
    const rank=c=>online.get(c.id)===true?0:online.has(c.id)?2:1;
    const list=[...all].sort((a,b)=>rank(a)-rank(b)||a.name.localeCompare(b.name));
    const keep=grid.scrollTop,nodes=[];
    {const tile=el('div','pc-tile');const add=button('pc-who pc-add','',openAdd);add.append(el('span','pc-av'),el('span','pc-nm','Add'),el('small','',' '));tile.append(add);nodes.push(tile)}
    for(const c of list){
      const is=online.get(c.id),picked=c.id===selected&&is!==false;
      const tile=el('div','pc-tile'+(is===true?' online':is===undefined?' checking':'')+(picked?' picked':''));tile.dataset.id=c.id;
      const who=button('pc-who','',()=>{
        if(online.get(c.id)===false){job={...job,name:c.name,title:'Offline',text:'Nothing was sent. Try again when both are ready.',sent:0,total:0};showFlight('offline',{sleeping:true});check(c.id);return}
        select(c.id);draw();hooks.changed();check(c.id);hooks.picked();
      });
      who.title=c.name;who.setAttribute('aria-pressed',String(picked));
      who.append(el('span','pc-av',initials(c.name)),el('span','pc-nm',c.name),el('small','',picked?'Selected':is===true?'Online':is===false?'Offline':'Checking…'));
      const sure=removing===c.id;
      const drop=button('pc-x'+(sure?' sure':''),sure?'Remove?':'×',()=>{if(removing!==c.id){removing=c.id;draw();return}removing='';run('remove',async()=>{await invoke('peer_remove',{id:c.id});online.delete(c.id);await refresh()})});
      drop.setAttribute('aria-label','Remove '+c.name);
      tile.append(who,drop);nodes.push(tile);
    }
    nodes.forEach((n,i)=>{if(fresh)n.style.animationDelay=Math.min(i,11)*.025+'s';else n.style.animation='none'});
    grid.replaceChildren(...nodes);grid.scrollTop=fresh?0:keep;
  }

  function openAdd(){view='add';tab='share';error='';typed='';message='';draw();if(invite.until<Date.now())newInvite()}
  function newInvite(){
    invite={code:'',until:0};error='';
    invoke('peer_invite').then(r=>{invite={code:r?.code||'',until:Date.now()+(r?.seconds||600)*1000,life:(r?.seconds||600)*1000}}).catch(e=>{error=String(e)}).finally(draw);
  }
  function drawAdd(now){
    // Enter a code is being typed into: it is updated where it stands. Making it again moved the field and the face
    // and lost the cursor on every try.
    const open=body.querySelector('.pc-adding');
    if(now==='enter'&&open?.dataset.tab==='enter')return open.querySelector('.pc-enter').update();
    const box=el('div','pc-adding');box.dataset.tab=now;
    const seg=el('div','pc-seg');
    for(const [id,label] of [['share','Share my code'],['enter','Enter a code']]){const b=button('',label,()=>{tab=id;error='';draw();if(id==='share'&&invite.until<Date.now())newInvite()});b.setAttribute('aria-pressed',String(now===id));b.dataset.tab=id;seg.append(b)}
    const steps=el('div','pc-steps');
    const at=now==='enter'?1:invite.copied?1:0;
    ['Share a code','Paste it','Match 6 digits'].forEach((label,i)=>{if(i)steps.append(el('i'));const s=el('span',i===at?'now':'');s.append(el('b','',String(i+1)),document.createTextNode(label));steps.append(s)});
    box.append(seg,now==='share'?sharePane():enterPane(),steps);
    body.replaceChildren(box);
    if(now==='enter')box.querySelector('.pc-field').focus();
    tick();
  }
  function sharePane(){
    const pane=el('div','pc-pane'),ticket=el('div','pc-ticket');
    const code=el('div','pc-code'),strong=el('strong');
    if(invite.code){const t=el('b');t.style.font='inherit';t.append(document.createTextNode(invite.code.slice(0,14)),el('span','',' ••• '),document.createTextNode(invite.code.slice(-4)));strong.append(t)}
    else strong.textContent=error?'No code':'Making a code…';
    code.append(el('small','',error||'Your invite code'),strong);
    const renew=button('pc-renew','',()=>{newInvite();draw()});renew.title=renew.ariaLabel='New code';
    renew.insertAdjacentHTML('afterbegin','<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M20 12a8 8 0 1 1-2.5-5.8"/><path d="M20 4v5h-5"/></svg>');if(invite.code)strong.append(renew);
    const foot=el('div','pc-foot');
    foot.insertAdjacentHTML('afterbegin','<svg class="pc-clock" viewBox="0 0 22 22" aria-hidden="true"><circle cx="11" cy="11" r="9"/><circle class="pc-clock-lit" cx="11" cy="11" r="9" pathLength="100" stroke-dasharray="100"/></svg>');
    const copy=button('pc-pill main pc-copy','Copy code',async()=>{
      if(invite.until<Date.now()){newInvite();draw();return}
      try{await navigator.clipboard.writeText(invite.code);invite.copied=true;draw();const b=root.querySelector('.pc-copy');if(b){b.textContent='Copied ✓';setTimeout(()=>{if(b.isConnected)b.textContent='Copy code'},1800)}}
      catch{error='Could not copy.';draw()}
    });
    foot.append(el('span','pc-left'),copy);
    ticket.append(face(),code,el('i','pc-tear'),el('i','pc-bite'),el('i','pc-bite'),foot);carryOn(ticket);
    pane.append(ticket);return pane;
  }
  function enterPane(){
    const pane=el('div','pc-pane pc-enter');
    const field=el('input','pc-field');field.type='text';field.placeholder='Paste your friend’s code';field.setAttribute('aria-label','Their invite code');field.autocomplete='off';field.spellcheck=false;field.value=typed;
    const good=()=>typed.trim().startsWith('sora1.')&&typed.trim().length>12;
    const blocked=()=>!good()||busy==='add'||performance.now()<restUntil;
    const connect=button('pc-pill main pc-connect','Connect',()=>{if(blocked())return;run('add',async()=>{
      try{await invoke('peer_add',{code:typed.trim()})}catch(e){restUntil=performance.now()+REST;setTimeout(draw,REST+30);throw e}
      error='';typed='';pairWait=false;view='main';fresh=true;await refresh();checkAll()})});
    // Another code may be tried at once.
    field.oninput=()=>{typed=field.value;restUntil=0;connect.disabled=blocked()};
    field.onkeydown=e=>{if(e.key==='Enter')connect.click()};
    pane.append(face(),field,connect);
    // A press beside the field (the button too) leaves the cursor where it is.
    pane.onmousedown=e=>{if(e.target!==field)e.preventDefault()};
    pane.update=()=>{
      connect.textContent=busy==='add'?'Connecting…':'Connect';connect.disabled=blocked();
      let note=pane.querySelector('.pc-note');
      if(!error)return note?.remove();
      if(!note)pane.append(note=el('small','pc-note'));
      note.textContent=error;
    };
    pane.update();
    return pane;
  }
  // The invite's countdown, only while it is on screen.
  function tick(){
    clearTimeout(clock);
    const left=root?.querySelector('.pc-left');if(!left||root.hidden)return;
    const seconds=Math.max(0,Math.ceil((invite.until-Date.now())/1000));
    left.textContent=!invite.code?'':seconds?'Works once · '+Math.floor(seconds/60)+':'+String(seconds%60).padStart(2,'0')+' left':'Code expired';
    root.querySelector('.pc-clock-lit').style.strokeDashoffset=String(invite.code?100-Math.min(100,seconds*1000/invite.life*100):100);
    if(invite.code&&!seconds){newInvite();draw();return}
    clock=setTimeout(tick,1000);
  }
  function drawPair(){
    const box=el('div','pc-pairing');
    if(pairWait){box.append(el('strong','pc-wait','Waiting for the other side…'));body.replaceChildren(box);return}
    const code=state.pair.code||'',digits=el('div','pc-digits');digits.setAttribute('aria-label',code.slice(0,3)+' '+code.slice(3));
    [...code].forEach((d,i)=>{const s=el('span','',d);carryOn(s,.05+i*.06);digits.append(s)});
    const row=el('div','pc-actions');
    row.append(button('pc-pill','Cancel',()=>answer(false)),button('pc-pill main','Match',()=>answer(true)));
    box.append(digits,el('small','pc-ask','Same number on '+state.pair.name+'’s screen?'),row);
    body.replaceChildren(box);
  }
  const answer=yes=>{const p=state.pair;if(!p)return;invoke('peer_confirm',{id:p.id,yes}).catch(()=>{});state.pair=null;invite.until=0;pairWait=yes;view='main';fresh=true;draw()};
  const run=async(what,fn)=>{if(busy)return;busy=what;if(what!=='add')error='';message='';draw();try{await fn()}catch(e){error=String(e);pairWait=false}busy='';draw();hooks.changed()};
  const flash=text=>{message=text;clearTimeout(flashTimer);flashTimer=setTimeout(()=>{message='';draw()},5000)};

  async function refresh(){
    try{state=await invoke('peer_state')||{on:false,contacts:[],pair:null}}catch{state={on:false,contacts:[],pair:null}}
    if(!state.contacts.some(c=>c.id===selected))select(state.contacts.length===1?state.contacts[0].id:'');
    draw();hooks.changed();
  }
  async function check(id){
    if(!state.on||!id||checking.has(id))return;checking.add(id);
    try{online.set(id,await invoke('peer_online',{id})===true)}catch{online.set(id,false)}
    checking.delete(id);if(view==='main')draw();hooks.changed();
  }
  // A few at a time: thirty contacts must not mean thirty connections at once.
  const checkAll=()=>{const queue=(state.contacts||[]).map(c=>c.id);const next=async()=>{while(queue.length)await check(queue.shift())};for(let i=0;i<4;i++)next()};

  return {
    current,refresh,check,checkAll,
    pairing:()=>!!state.pair,
    on:()=>state.on,
    isOpen:()=>!!root&&!root.hidden,
    open(){
      build();if(!root.hidden)return draw();
      root.hidden=false;fresh=true;height=0;removing='';
      document.getElementById('notch')?.classList.add('contact-open');
      draw();
    },
    close(){
      if(!root||root.hidden)return;
      root.hidden=true;menu.hidden=true;clearTimeout(clock);onScreen='';
      document.getElementById('notch')?.classList.remove('contact-open');paintOff();
      // A running transfer is still there when the view is opened again; everything else starts over.
      if(view!=='flight'||job.kind!=='send'){view='main';flight.go('')}
    },
    // ----- the transfer, as send.js hears of it -----
    start(name){
      const resume=view==='flight'&&job.kind==='paused'&&job.name===name;
      job={...job,kind:'send',name,phase:'connecting',line:'',sent:resume?job.sent:0,total:resume?job.total:0,from:Date.now()};
      showFlight('send');
      if(resume){job.phase='moving';job.line='Continuing…';flight.setProgress(job.at);paintFlight()}
    },
    waiting(){if(job.kind!=='send')return;if(job.phase!=='moving'){job.phase='waiting';paintFlight()}},
    progress(sent,total,line){
      if(job.kind!=='send'||!total)return;
      job.phase='moving';job.sent=sent;job.total=total;job.line=line;flight?.setProgress(sent/total);paintFlight();
    },
    done(text){job.sent=job.total;job.text=text;showFlight('done')},
    fail(reason){
      if(job.kind!=='send')return;
      const at=job.total?job.sent/job.total:0;
      if(reason.startsWith('Cancelled')&&!at){home();return}
      if(at){job.at=at;job.text=reason.includes('Send again')||reason.startsWith('Cancelled')?'Send again to continue from here.':reason;showFlight('paused',{at});return}
      const declined=reason.endsWith(' declined.'),other=reason.includes('receiving something else'),offline=reason.startsWith('Offline');
      job.title=offline?'Offline':declined?'Declined':other?'Busy':'Not sent';
      job.text=offline?'Nothing was sent. Try again when both are ready.':declined?job.name+' said no. Nothing was sent.':reason;
      showFlight('offline',{sleeping:offline});
    },
    leaveFlight:home,
    event(kind,data){
      if(kind==='pair'){state.pair=data;pairWait=false;view='main';draw()}
      else if(kind==='paired'){state.pair=null;pairWait=false;view='main';fresh=true;flash(data.ok?'Added '+data.name:'Not added');refresh().then(checkAll)}
      else if(kind==='state')refresh();
    }
  };
}
