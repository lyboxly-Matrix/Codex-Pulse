const host=window.chrome.webview;
let device,buffers,slot=0,busy=false,paused=false,visible=false,dirty=false;
let timer,lastInput=0,lastFrame=0;
function failed(){
 clearTimeout(timer);
 host.postMessage('failed')
}
function schedule(){
 clearTimeout(timer);
 if(!visible||!buffers||busy||paused&&!dirty)return;
 const t=performance.now();
 const fps=t-lastInput<7600?24:15;
 timer=setTimeout(frame,dirty?0:max(0,1000/fps-(t-lastFrame)))
}
function frame(){
 try{
   const t=performance.now();
   let delta=dirty?0:min(.09,max(0,(t-lastFrame)*.001));lastFrame=t;
   while(delta>.000001){let h=min(.015,delta);advance(h);delta-=h}
   fish.forEach(pose);
   details();
   device.render(buffers[slot]);
   // Wait for the UI thread to accept this frame before drawing into the
   // alternate slot. This also limits work while the dashboard is busy.
   busy=true;dirty=false;slot^=1;
   host.postMessage('frame '+W+' '+H)
 }catch(e){failed()}
}
host.addEventListener('sharedbufferreceived',e=>{
 const memory=e.getBuffer(),size=memory.byteLength/2;
 buffers=[new Uint8Array(memory,0,size),new Uint8Array(memory,size,size)];
 schedule()
});
host.addEventListener('message',e=>{
 try{
   const [action,a,b,...rest]=e.data;
   if(action==='pointer'){pointer(a,b,...rest);return}
   if(action==='next')busy=false;
   if(action==='pause'){
     paused=a;cancelGesture();lastFrame=performance.now()
   }
   if(action==='resize'){
     cancelGesture();
     visible=a>0&&b>0;
     if(visible){
       fit(a,b);resizeFX();populate();device.resize();dirty=true
     }
   }
   schedule()
 }catch(e){failed()}
});
function preferences(){
 // Reuse the user's saved fish and water preferences from the earlier view.
 try{
   const p=JSON.parse(localStorage.getItem('spring-koi-controls-2'));
   if(!p)return;
   if(Number.isInteger(p.count))cfg.count=clamp(p.count,1,12);
   for(const [key,low,high] of [['scale',.30,1.05],['rate',.35,1.65],['flow',0,1]]){
     if(Number.isFinite(p[key]))cfg[key]=clamp(p[key],low,high)
   }
   if(['auto','dawn','day','dusk','night'].includes(p.mode))cfg.mode=p.mode;
   cfg.nature=p.nature!==false
 }catch{}
}
async function start(){
 const images=await Promise.all(assets.map(src=>new Promise((yes,no)=>{
   let img=new Image();img.onload=()=>yes(img);img.onerror=no;img.src=src
 })));
 preferences();updateLight();
 const gl=pool.getContext('webgl2',{alpha:false,antialias:false,powerPreference:'low-power',depth:false});
 if(gl)pool.addEventListener('webglcontextlost',failed);
 device=gl?gpu(gl,...images):software(...images);
 host.postMessage('ready')
}
start().catch(failed);
