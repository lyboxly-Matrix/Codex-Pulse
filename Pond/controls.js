// The dashboard owns input and focus. Only points in the client area that
// the host forwards as water gestures reach this state machine.
let pending=null,sample=null,holdTimer,lastTrail=-1e4,lastFright=-1e4,lastWave=-1e4;
function cancelGesture(){
 clearTimeout(holdTimer);pending=null;sample=null
}
function pointer(type,px,py,width,height){
 if(!visible||paused||!W)return;
 const x=clamp(px/width*W,0,W),y=clamp(py/height*H,0,H);
 const t=lastInput=performance.now(),p={x,y,t};
 if(type===1){
   cancelGesture();sample=p;
   pending={...p,moved:false,fed:false};
   holdTimer=setTimeout(()=>{
     if(!pending||pending.moved)return;
     pending.fed=true;scatterFood(x,y)
   },580);
   return
 }
 if(type===2){
   const tap=pending&&!pending.moved&&!pending.fed&&hypot(x-pending.x,y-pending.y)<=7;
   cancelGesture();
   if(tap)feed(x,y);
   return
 }
 if(type!==0){cancelGesture();return}
 if(pending&&!pending.moved){
   if(pending.fed||hypot(pending.x-x,pending.y-y)<=7)return;
   pending.moved=true;clearTimeout(holdTimer)
 }
 if(!sample||t-sample.t>220){sample=p;return}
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
     lastFright=t
   }
 }else if(t-lastFright>340&&t-lastTrail>47){
   followAt(x,y);lastTrail=t;
   if(device.stir)device.stir(x,y,min(.16,speed*.00065));
   else if(!drops.length||clock-drops[0].t>.25)wave(x,y,.13)
 }
}
