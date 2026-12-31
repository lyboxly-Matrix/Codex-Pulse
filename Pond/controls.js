const icons={
 mute:'<path d="M3 9h4l6-5v16l-6-5H3zM17 9l6 6m0-6-6 6"/>',
 sound:'<path d="M2 9h4l6-5v16l-6-5H2zM16 8a6 6 0 0 1 0 8m3-11a10 10 0 0 1 0 14"/>',
 pause:'<path stroke-width="2.7" d="M7.5 5v14m9-14v14"/>',
 play:'<path d="M6 4l13 8-13 8z"/>',
 prefs:'<path d="M2 5h10m5 0h5M2 12h4m5 0h11M2 19h11m5 0h4"/><circle cx="14.5" cy="5" r="2"/><circle cx="8.5" cy="12" r="2"/><circle cx="15.5" cy="19" r="2"/>',
 full:'<path d="M8 3H3v5m13-5h5v5M3 16v5h5m8 0h5v-5"/>',
 exit:'<path d="M3 8h5V3m8 0v5h5M3 16h5v5m8 0v-5h5"/>'
};
const nav=document.querySelector('nav'), panel=$('panel');
let nextFrame=0,lastInput=0;
let paused=!wallpaper&&matchMedia('(prefers-reduced-motion: reduce)').matches, sound=false, idleTimer,device,raf,lastFrame,ctx,master,drips;
function icon(id,key,label){
 let b=$(id);b.title=label;b.setAttribute('aria-label',label);
 b.innerHTML='<svg aria-hidden="true" viewBox="0 0 24 24">'+icons[key]+'</svg>'
}
function toolbar(){
 icon('sound',sound?'sound':'mute',sound?'关闭水声 (M)':'打开水声 (M)');
 icon('pause',paused?'play':'pause',paused?'继续游动 (空格)':'暂停 (空格)');
 icon('prefs','prefs','调节鱼群和水面');
 const full=document.fullscreenElement;
 icon('full',full?'exit':'full',full?'退出全屏 (F)':'全屏 (F)');
}
function wake(){
 if(wallpaper)return;
 lastInput=performance.now();
 clearTimeout(idleTimer);document.body.classList.remove('idle');
 idleTimer=setTimeout(()=>{
   if(panel.hidden&&!paused&&!nav.querySelector(':focus-visible'))document.body.classList.add('idle')
 },3400)
}
function menu(open){
 cancelGesture();panel.hidden=!open;$('prefs').setAttribute('aria-expanded',String(open));wake()
}
function draw(){if(device){fish.forEach(pose);device.render();details()}}
function frame(t){
 if(paused||document.hidden)return;
 const interval=1000/(wallpaper?24:t-lastInput<7600?60:30);
 if(t+.85<nextFrame){raf=requestAnimationFrame(frame);return}
 nextFrame=max(t+interval*.5,min(t+interval,nextFrame+interval));
 let delta=min(.09,max(0,(t-lastFrame)*.001));lastFrame=t;
 while(delta>.000001){let h=min(.015,delta);advance(h);delta-=h}
 draw();
 if(!paused)raf=requestAnimationFrame(frame)
}
function resume(){
 cancelAnimationFrame(raf);lastFrame=nextFrame=performance.now();
 if(document.hidden)return;
 if(!paused)raf=requestAnimationFrame(frame);else draw()
}
function toggle(){if(!pending?.fed)cancelGesture();paused=!paused;toolbar();wake();resume();volume()}
const settingKey='spring-koi-controls-2',modes=Array.from(panel.querySelectorAll('[data-mode]'));
function setPanel(values){
 for(const key of ['count','scale','rate','flow'])$(key).value=Math.round(values[key]*(key==='count'?1:100));
 $('nature').checked=values.nature!==false;
 cfg.mode=modes.some(m=>m.dataset.mode===values.mode)?values.mode:'auto';
 adjust(false);
}
function adjust(remember=true){
 cfg.count=+$('count').value;cfg.scale=+$('scale').value/100;cfg.rate=+$('rate').value/100;cfg.flow=+$('flow').value/100;
 cfg.nature=$('nature').checked;
 $('num').value=cfg.count+' 尾';$('speed').value=+cfg.rate.toFixed(2)+' ×';$('strength').value=$('flow').value+'%';
 $('sizeVal').value=$('scale').value+'%';
 for(const m of modes)m.setAttribute('aria-pressed',String(m.dataset.mode===cfg.mode));
 if(remember!==false)try{localStorage.setItem(settingKey,JSON.stringify(cfg))}catch{}
 if(paused||remember===false)updateLight();
 populate();draw()
}
function fullscreen(){
 const req=document.fullscreenElement?document.exitFullscreen():document.documentElement.requestFullscreen?.();
 if(req)req.catch(()=>{document.body.classList.toggle('idle')})
}
// Quiet water made of band-limited noise and individually enveloped air bubbles.
function volume(){
 if(master)master.gain.setTargetAtTime(sound&&!paused&&!document.hidden?.25:0,ctx.currentTime,.12)
}
function bubble(gain,delay){
 const st=ctx.currentTime+delay,s=ctx.createOscillator(),v=ctx.createGain(),p=ctx.createStereoPanner();
 s.type='sine';let freq=360+Math.random()*1110;
 s.frequency.value=freq;s.frequency.exponentialRampToValueAtTime(freq*1.6,st+.045);
 p.pan.value=Math.random()*1.5-.75;
 v.gain.setValueAtTime(.0001,st);v.gain.exponentialRampToValueAtTime(gain,st+.005);
 v.gain.exponentialRampToValueAtTime(.0001,st+.093);
 s.connect(v).connect(p).connect(master);s.start(st);s.stop(st+.1)
}
function sip(){if(sound)bubble(.027,0)}
function splash(){if(sound)for(let i=0;i<6;i++)bubble(.048/(i+1),i*.033)}
function audio(){
 if(!ctx){
   ctx=new AudioContext();master=ctx.createGain();master.gain.value=0;master.connect(ctx.destination);
   const length=ctx.sampleRate*8,buf=ctx.createBuffer(2,length,ctx.sampleRate);
   for(let c=0;c<2;c++){
    const v=buf.getChannelData(c);let smooth=0;
    for(let i=0;i<v.length;i++){
     smooth=smooth*.944+.056*(2*Math.random()-1);v[i]=smooth*(.35+.07*cos(i/length*tau*3+c))
    }
   }
   let noise=ctx.createBufferSource(),hp=ctx.createBiquadFilter();noise.buffer=buf;noise.loop=true;
   hp.type='highpass';hp.frequency.value=170;noise.connect(hp).connect(master);noise.start();
   drips=setInterval(()=>{if(sound&&!paused&&!document.hidden&&Math.random()<.54)bubble(.002+Math.random()*.009,Math.random()*.23)},185)
 }
 sound=!sound;ctx.resume();volume();if(sound)splash();toolbar();wake()
}
// A tap is committed on release. Holding or moving owns the gesture instead.
let pending=null, sample=null, holdTimer, lastTrail=-1e4, lastFright=-1e4, lastSplash=-1e4, lastWave=-1e4;
function cancelGesture(){
 clearTimeout(holdTimer);pending=null;sample=null
}
function touch(x,y,food=false){
 if(!panel.hidden){menu(false);return}
 if(paused)toggle();
 if(food)scatterFood(x,y);else feed(x,y);
 wake()
}
function point(e){return {x:clamp(e.clientX,0,W),y:clamp(e.clientY,0,H),t:e.timeStamp}}
function pointerDown(e){
 if(!e.isPrimary){cancelGesture();return}
 if(e.button!==0)return;
 cancelGesture();
 if(!panel.hidden){menu(false);return}
 const p=sample=point(e);
 pending={...p,id:e.pointerId,slop:e.pointerType==='touch'?12:7,moved:false,fed:false};
 if(e.isTrusted)pool.setPointerCapture(e.pointerId);
 holdTimer=setTimeout(()=>{
   if(!pending||pending.moved||document.hidden)return;
   pending.fed=true;touch(p.x,p.y,true)
 },580)
}
function pointerMove(e){
 if(!e.isPrimary||!panel.hidden||pending&&pending.id!==e.pointerId)return;
 const p=point(e),{x,y,t}=p;
 if(pending&&!pending.moved){
   if(pending.fed||hypot(pending.x-x,pending.y-y)<=pending.slop)return;
   pending.moved=true;clearTimeout(holdTimer)
 }
 if(!pending&&(e.pointerType!=='mouse'||e.buttons!==0))return;
 if(paused||!sample||t-sample.t>220){sample=p;return}
 const dx=x-sample.x,dy=y-sample.y,dist=hypot(dx,dy),ms=max(5,t-sample.t);
 if(dist<2.5||ms<24&&dist<19)return;
 sample=p;
 const speed=1000*dist/ms;
 if(speed>max(690,S*1.08)&&dist>8){
   if(t-lastFright>=64||dist>S*.09){
     // Test the stroke between sparse touch events, including its midpoint.
     const n=min(6,Math.ceil(dist/(.14*S)));
     for(let i=1;i<=n;i++)startleAt(x-dx*(1-i/n),y-dy*(1-i/n),1000*dx/ms,1000*dy/ms);
     if(t-lastWave>110){wave(x,y,.28);lastWave=t}
     device.stir?.(x,y,.29);
     lastFright=t;
     if(t-lastSplash>690){sip();lastSplash=t}
   }
 }else if(t-lastFright>340&&t-lastTrail>47){
   followAt(x,y);lastTrail=t;
   if(device.stir)device.stir(x,y,min(.16,speed*.00065));
   else if(!drops.length||clock-drops[0].t>.25)wave(x,y,.13)
 }
}
function pointerUp(e){
 if(!pending||e.pointerId!==pending.id)return;
 const {x,y,moved,fed,slop}=pending;
 cancelGesture();
 if(!moved&&!fed&&hypot(e.clientX-x,e.clientY-y)<=slop)touch(x,y)
}
function controls(){
 document.addEventListener('visibilitychange',()=>{cancelGesture();volume();resume()});
 window.addEventListener('resize',()=>{cancelGesture();fit();resizeFX();device.resize();draw()});
 if(wallpaper){
   nav.hidden=true;pool.tabIndex=-1;pool.style.cursor='none';return
 }
 window.addEventListener('blur',cancelGesture);
 pool.addEventListener('contextmenu',e=>e.preventDefault());
 pool.addEventListener('pointerdown',pointerDown);
 pool.addEventListener('pointermove',pointerMove);
 pool.addEventListener('pointerup',pointerUp);
 pool.addEventListener('pointerleave',()=>{if(!pending)sample=null});
 for(const type of ['pointercancel','lostpointercapture'])pool.addEventListener(type,e=>{
   if(pending?.id===e.pointerId)cancelGesture()
 });
 $('sound').onclick=audio;$('pause').onclick=toggle;
 $('prefs').onclick=()=>menu(panel.hidden);$('full').onclick=fullscreen;
 if(!document.fullscreenEnabled)$('full').hidden=true;
 $('reset').onclick=()=>{try{localStorage.removeItem(settingKey)}catch{}setPanel(defaults)};
 for(const id of ['count','scale','rate','flow','nature'])$(id).oninput=adjust;
 for(const m of modes)m.onclick=()=>{cfg.mode=m.dataset.mode;adjust()};
 document.addEventListener('pointermove',wake,{passive:true});
 document.addEventListener('pointerdown',wake,{passive:true});
 nav.addEventListener('focusin',wake);
 document.addEventListener('keydown',e=>{
   wake();if(e.repeat||e.altKey||e.ctrlKey||e.metaKey)return;
   if(e.key==='Escape'){menu(false);return}
   if(e.target.matches('input,button')&&(e.code==='Space'||e.code==='Enter'))return;
   if(e.code==='Space'){e.preventDefault();toggle()}
   if(e.code==='KeyM')audio();
   if(e.code==='KeyF')fullscreen();
   if(e.code==='Enter')touch(W*.5,H*.5,e.shiftKey);
 });
 document.addEventListener('fullscreenchange',toolbar);
 toolbar();wake()
}
async function start(){
 const [bed,atlas,silk,trees]=await Promise.all(assets.map(src=>new Promise((yes,no)=>{
   let img=new Image();img.onload=()=>yes(img);img.onerror=no;img.src=src
 })));
 fit();resizeFX();
 const gl=pool.getContext('webgl2',{alpha:false,antialias:false,powerPreference:'low-power',depth:false});
 if(gl){
  pool.addEventListener('webglcontextlost',e=>{e.preventDefault();cancelAnimationFrame(raf)});
  pool.addEventListener('webglcontextrestored',()=>{device=gpu(gl,bed,atlas,silk,trees);device.resize();resume()});
 }
 device=gl?gpu(gl,bed,atlas,silk,trees):software(bed,atlas,silk,trees);
 device.resize();controls();
 let stored={};
 try{stored=JSON.parse(localStorage.getItem(settingKey))||{}}catch{}
 setPanel({...defaults,...stored});resume();
}
@@PULSEJS@@
start().catch(e=>{console.error(e);$('error').textContent='画面加载失败，请用新版 Edge 或 Chrome 打开。'});
