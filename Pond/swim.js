const $=id=>document.getElementById(id), pool=$('pool'), pi=Math.PI,tau=pi*2;
const {sin,cos,hypot,atan2,abs,min,max,sqrt,exp}=Math;
const clamp=(v,l,h)=>max(l,min(h,v)),mix=(a,b,t)=>a+(b-a)*t,angle=v=>atan2(sin(v),cos(v));
const defaults={count:6,scale:.60,rate:1,flow:.45,mode:'auto',nature:true};
const cfg={...defaults};
const random=(a,b)=>a+(b-a)*Math.random();
const light=new Float32Array([0,1,0,0]); // dawn, day, sunset, moon
const hours=[[0,3],[4.75,3],[6.5,0],[9,1],[15.75,1],[17.75,2],[20,3],[24,3]];
function getLight(mode,hour){
 const w=[0,0,0,0];
 if(mode!=='auto')w[['dawn','day','dusk','night'].indexOf(mode)]=1;
 else{
  const i=hours.findIndex(([t])=>t>hour);
  const [a,start]=hours[i-1],[b,end]=hours[i];
  const k=(hour-a)/(b-a),q=k*k*(3-2*k);
  w[start]=1-q;w[end]+=q;
 }
 return w;
}
let lastMinute=-1,lastMode,lightGoal;
function updateLight(dt){
 const minute=Math.floor(Date.now()/60000);
 if(cfg.mode!==lastMode||lastMinute!==minute){
   let d=new Date();lightGoal=getLight(cfg.mode,d.getHours()+d.getMinutes()/60);
   lastMinute=minute;lastMode=cfg.mode
 }
 if(dt===undefined)light.set(lightGoal);
 else for(let j=0;j<4;j++)light[j]=mix(light[j],lightGoal[j],1-exp(-dt*3.3))
}
let W=0,H=0,S=0,time=0,clock=0,fish=[],drops=[],bait=null;
const pellets=[];
let trail=null,pair=null,nextPair=9;
const sections=44;
// Coordinates refer to snout positions. Length is in units of the shorter dimension.
const layout=[
 [.443,.58,2.31,.505,0,.15],[.265,.293,.51,.402,2,.29],[.71,.265,2.8,.363,1,.18],
 [.308,.728,-.56,.375,3,.25],[.64,.541,2.78,.311,4,.32],[.812,.759,2.27,.335,5,.36],
 [.52,.75,-2.36,.282,6,.21],[.175,.55,1.1,.33,7,.45],[.398,.4,-1.03,.254,2,.17],
 [.122,.82,-2.87,.24,0,.14],[.64,.18,-.93,.23,1,.37],[.69,.67,-.74,.215,3,.54]
];
const portrait=[[.36,.53,2.23],[.5,.231,.63],[.68,.288,2.76],[.49,.764,-.52],[.614,.622,2.45],[.70,.834,2.25]];
function fit(){
 let ow=W,oh=H; W=innerWidth;H=innerHeight; S=min(W,H,sqrt(W*H)*.75);
 if(ow){
   for(const f of fish){f.x*=W/ow;f.y*=H/oh;f.morsel=null}
   bait=null;trail=null;drops.length=0;pellets.length=0
 }
}
function populate(){
 while(fish.length<cfg.count){
   let i=fish.length,[x,y,a,l,skin,d]=layout[i];
   if(W/H<.92&&portrait[i])[x,y,a]=portrait[i];
   let phase=i*1.73+.54;
   let spirit=[.68,.78,.47,.94,.38,.55][i]||random(.36,.92);
   fish.push({x:x*W,y:y*H,a,l:l*cfg.scale,base:l,skin,d,i,phase,spirit,turn:0,depth:d,v:.041,rate:.7+sin(i*8)*.16,
     next:time+random(1.2,3.8),drive:.8,effort:.8,drift:.10*sin(i*2),bank:0,dive:d,
     coast:0,escape:0,depart:0,until:0,fleeUntil:0,breath:phase,
     heading:Array.from({length:sections+1},(_,j)=>a+.92*sin(phase*3)*j/sections),bones:[]});
 }
 fish.length=cfg.count;
 for(const f of fish)f.l=f.base*cfg.scale;
 if(pair&&(!fish.includes(pair.leader)||!fish.includes(pair.follower)))pair=null;
 if(trail)trail.followers=trail.followers.filter(f=>fish.includes(f));
 for(let i=pellets.length-1;i>=0;i--)if(!fish.some(f=>f.morsel===pellets[i]))pellets.splice(i,1)
}
function wave(x,y,power=1){
 drops.unshift({x,y,t:clock,amp:power});drops.length=min(8,drops.length)
}
function feed(x,y,scatter=false){
 wave(x,y); splash();
 pellets.length=0;trail=null;pair=null;nextPair=time+random(10,18);
 const order=fish.slice().sort((f,g)=>hypot(f.x-x,f.y-y)-hypot(g.x-x,g.y-y));
 const n=min(order.length,scatter?4:Math.random()<.54?2:3),sectors=[];
 bait={x,y,t:time};
 for(let j=0;j<fish.length;j++){
  const f=order[j],theta=atan2(f.y-y,f.x-x);
  f.morsel=null;f.fleeUntil=0;
  const distance=hypot(f.x-x,f.y-y)/S;
  f.arrive=time+.025+j*random(.115,.24)+(j?random(0,.63)*(1-f.spirit):0);
  f.until=f.arrive+(j<n?min(12,4.7+distance*4.8):random(.85,1.85));
  f.depart=0;
  f.baitSpeed=random(.175,.21)+f.spirit*.055;
  f.ring=j<n?j*random(.032,.048)*sqrt(cfg.scale):max(.25,distance*.79);
  f.rank=j;f.eaten=false;
  let approach=theta;
  if(j<n){
   let best=Infinity;
   for(let k=-15;k<=15;k++){
    const a=theta+k*.12;
    const gap=sectors.reduce((v,s)=>min(v,abs(angle(s-a))),pi);
    const score=abs(a-theta)+max(0,1.52-gap)*2.1;
    if(score<best){approach=a;best=score}
   }
   sectors.push(approach);
  }
  f.targetAngle=approach;
  f.interest=j>=n;
  if(scatter&&j<n){
    // Distribute crumbs across a small fan; even a corner tap leaves all reachable.
    const r=S*random(.043,.085);
    const px=clamp(x,.114*S,W-.114*S)+r*cos(approach);
    const py=clamp(y,.114*S,H-.114*S)+r*sin(approach);
    f.morsel={x:px,y:py,t:clock,ttl:min(24,12/cfg.rate)};
    pellets.push(f.morsel);
    f.until=time+min(12,f.morsel.ttl*cfg.rate)
  }
 }
}
function scatterFood(x,y){feed(x,y,true)}
function followAt(x,y){
 // Keep the same curious individuals along a stroke, even when crossing
 // another fish's path. They lose interest if the hand goes still.
 if(bait&&time-bait.t<.75)return;
 if(!trail||clock>trail.last+1.55||clock>trail.end||!trail.followers.length){
   const curious=fish.filter(f=>f.fleeUntil<time&&(!bait||f.until<=time));
   const score=f=>hypot(f.x-x,f.y-y)*(1.27-.42*f.spirit);
   curious.sort((a,b)=>score(a)-score(b));
   if(!curious.length)return;
   const count=curious[1]&&score(curious[1])<S*.48&&Math.random()<.6?2:1;
   trail={followers:curious.slice(0,count),end:clock+random(5,9),x,y};
   pair=null;nextPair=time+random(7,14)
 }
 trail.x=x;trail.y=y;trail.last=clock
}
function startleAt(x,y,vx,vy){
 const mag=hypot(vx,vy);
 if(!mag)return;
 trail=null;
 for(const f of fish){
   const dx=f.x-x,dy=f.y-y,ux=cos(f.a),uy=sin(f.a);
   // Also sense a swipe near the tail, not just at the snout.
   const body=clamp(dx*ux+dy*uy,0,.82*f.l*S);
   const d=hypot(dx-ux*body,dy-uy*body)/S;
   if(d>.32||time<f.fleeUntil+.25&&f.fleeUntil>0)continue;
   const side=(vy*dx-vx*dy>=0?1:-1);
   const run=atan2(dy/S-side*vx/mag*.24,dx/S+side*vy/mag*.24);
   f.escapeYaw=run+random(-.23,.23);
   f.alarm=clamp((1-d/.38)*mag/(S*1.12),.3,1);
   f.fleeUntil=time+.61+f.alarm*.69;
   f.depart=0;f.until=0;
   if(pair&&(pair.leader===f||pair.follower===f))pair=null;
 }
}
function school(){
 if(pair&&time>=pair.until)pair=null;
 if(time<nextPair||trail||fish.length<2)return;
 const leader=fish[Math.floor(Math.random()*fish.length)];
 let closest=.68*S,follower;
 for(const f of fish){
   if(f===leader||f.until>time||f.fleeUntil>time)continue;
   const distance=hypot(f.x-leader.x,f.y-leader.y);
   if(distance<closest){closest=distance;follower=f}
 }
 if(!follower||leader.until>time||leader.fleeUntil>time){nextPair=time+random(2,4);return}
 const side=cos(leader.a)*(follower.y-leader.y)-sin(leader.a)*(follower.x-leader.x)>0?1:-1;
 pair={leader,follower,side,begin:time,until:time+random(6.7,12.4)};
 nextPair=pair.until+random(8,21)
}
function swim(f,dt){
 const L=f.l*S;
 const near=bait&&time>=f.arrive&&time<f.until;
 // Alternate a propulsive stroke with drift. Each fish keeps its own rhythm.
 if(time>f.next){
    const sail=f.drive>.5;
    const surge=!sail&&Math.random()<.13*f.spirit;
    f.drive=sail?random(.04,.33):surge?1.65:random(.68,1.04);
    f.next=time+(sail?random(.9,3.9):surge?random(.6,.95):random(1.2,3.45));
    if(sail&&Math.random()<.22){f.drive=0;f.next=time+random(2.4,4.8)}
    f.drift=random(-.29,.29)*(sail?.54:1);
    f.dive=clamp(f.d+random(-.23,.34),.065,.81);
 }
 const chasing=near&&!f.interest;
 let turn=f.drift+.103*sin(time*.78+f.i*3.37)+.067*cos(time*.46+f.i);
 let targetEffort=f.drive, speedBias=.81+.32*f.spirit;
 let v=(.007+.052*f.drive)*speedBias*(.81+.27*sqrt(cfg.scale))*(1-.18*light[3]);
 if(!f.drive){turn*=.24;v=.0018}
 const startled=time<f.fleeUntil;
 const follower=trail?trail.followers.indexOf(f):-1;
 if(pair&&pair.follower===f){
   const g=pair.leader,k=clamp(min(time-pair.begin,pair.until-time)/1.4,0,1);
   // Follow off the shoulder, not the tail. Ease out rather than orbiting.
   const wing=S*(g.l+f.l)*pair.side*.36;
   const offset=g.l*S*(.31+.25*cos(time*.72));
   const dx=g.x-offset*cos(g.a)-wing*sin(g.a)-f.x;
   const dy=g.y-offset*sin(g.a)+wing*cos(g.a)-f.y;
   const gap=hypot(dx,dy)/S;
   const align=angle(g.a-f.a),seek=angle(atan2(dy,dx)-f.a);
   const pursuit=mix(align,seek,clamp(gap/.124,0,1));
   turn=mix(turn,clamp(pursuit*1.21,-1.15,1.15),k);
   v=mix(v,clamp(g.v+gap*.39,.018,.112)*(.66+.34*cos(pursuit)),k);
   targetEffort=mix(targetEffort,clamp(v*11,.2,1.12),k)
 }
 if(follower>=0&&!near&&!startled){
   const dx=trail.x-f.x,dy=trail.y-f.y,dist=hypot(dx,dy)/S;
   const yaw=angle(atan2(dy,dx)-f.a);
   const k=clamp((trail.last+1.55-clock)/.88,0,1);
   turn=mix(turn,clamp(yaw*2.35,-1.76,1.76),k*clamp(dist/.07,0,1));
   v=mix(v,clamp((dist-.034-follower*.055)*.84,.008,.155)*(.65+.35*cos(yaw)),k);
   targetEffort=mix(targetEffort,clamp(v*9,.12,1.18),k)
 }
 if(f.depart>time){
   turn=f.escape;v=.085;targetEffort=1;
 }
 if(near){
   const radius=S*f.ring;
   let dx=(f.morsel?f.morsel.x:clamp(bait.x+radius*cos(f.targetAngle),.016*S,W-.016*S))-f.x;
   let dy=(f.morsel?f.morsel.y:clamp(bait.y+radius*sin(f.targetAngle),.016*S,H-.016*S))-f.y;
   let dist=hypot(dx,dy)/S;
   let da=angle(atan2(dy,dx)-f.a);
   if(f.interest){
     turn=clamp(da*.83,-.66,.66);
     v=mix(v,.046,.64);targetEffort=.59
   }else{
     turn=clamp(da*3.45,-2.74,2.74);
     v=clamp(dist*1.32,.014,f.baitSpeed)*(.19+.81*max(cos(da),0));
     targetEffort=clamp(v*7.7,.15,1.42);
     if(dist<(f.morsel?.012:.026)&&!f.eaten){
       if(f.morsel){
         const id=pellets.indexOf(f.morsel);
         if(id>=0)pellets.splice(id,1);
         f.morsel=null
       }
       f.eaten=true;f.until=time+random(.32,.85);
       f.depart=f.until+random(.95,1.82);
       f.escape=(f.turn<0?-1:1)*random(.63,1.23);
       wave(f.x,f.y,.35);sip()
     }
     if(f.eaten){turn=.16;v=.009;targetEffort=.1}
   }
 }
 if(startled){
   const yaw=angle(f.escapeYaw-f.a),push=clamp((f.fleeUntil-time)/.84,0,1);
   turn=clamp(yaw*4,-2.74,2.74);
   v=(.09+.19*f.alarm*push)*(.66+.34*cos(yaw));
   targetEffort=1.05+.6*push
 }
 // Avoid the bodies ahead. Surface feeding briefly reduces preferred separation.
 let ax=0,ay=0;
 for(const g of fish)if(f!==g){
  // Anticipate head-on crossings, slowing the trailing fish before contact.
  const rx=(g.x-f.x)/S,ry=(g.y-f.y)/S;
  const front=cos(f.a)*rx+sin(f.a)*ry,side=cos(f.a)*ry-sin(f.a)*rx;
  const breadth=(f.l+g.l)*(chasing?.079:.136);
  if(front>0&&front<breadth*2.3&&abs(side)<breadth&&abs(f.depth-g.depth)<.35){
    let caution=(1-abs(side)/breadth)*(1-front/(breadth*2.3));
    turn-=(side<0?-1:1)*caution*(chasing?.45:1.55);
    if(!startled)v*=1-caution*(chasing?.18:.56)
  }
  let dx=f.x+cos(f.a)*L*.095-(g.x-cos(g.a)*g.l*S*.32);
  let dy=f.y+sin(f.a)*L*.095-(g.y-sin(g.a)*g.l*S*.32);
  let D=hypot(dx,dy)+.01,margin=(g.l+f.l)*S*(chasing?.161:.335);
  if(D<margin){
    const k=(1-D/margin)*(chasing?.78:2.7);
    ax+=k*dx/D;ay+=k*dy/D;
  }
 }
 turn+=ay*cos(f.a)-ax*sin(f.a);
 const pad=max(24,S*.113+L*.308), edge=min(f.x,f.y,W-f.x,H-f.y);
 let bx=clamp((pad-f.x)/pad,0,1)-clamp((pad-W+f.x)/pad,0,1);
 let by=clamp((pad-f.y)/pad,0,1)-clamp((pad-H+f.y)/pad,0,1);
 if(bx||by){
   let avoid=angle(atan2(by,bx)-f.a);
   const k=clamp(hypot(bx,by)*(near?.76:2.1),0,1);
   if(abs(avoid)>2.85)avoid=abs(avoid)*(f.turn<0?-1:1);
   if(edge<S*.021||!chasing)turn=mix(turn,clamp(avoid*1.38,-1.62,1.62),edge<S*.021?1:k);
   if(abs(avoid)>1.43)v*=clamp(edge/(S*.105),.08,1)
 }
 f.turn=mix(f.turn,clamp(turn,-2.74,2.74),1-exp(-dt*(startled?9:chasing?6.7:3.4)));
 f.a+=f.turn*dt;
 f.v=mix(f.v,v,1-exp(-dt*(startled?8:chasing?5.4:v>f.v?2.16:1.19)));
 f.effort=mix(f.effort,targetEffort,1-exp(-dt*3.2));
 const thrust=f.v*S*dt;
 const pivot=f.turn*dt*L*(chasing?.045:.176);
 f.x=clamp(f.x+cos(f.a)*thrust-sin(f.a)*pivot,2,W-2);
 f.y=clamp(f.y+sin(f.a)*thrust+cos(f.a)*pivot,2,H-2);
 f.depth=mix(f.depth,startled?.74:chasing?.043:f.dive+.028*sin(time*.77+f.i),1-exp(-dt*(startled?2.3:chasing?1.56:.49)));
 f.breath+=dt*(2.84+f.spirit*.9+f.v*5.2+.22*sin(time*.63+f.i));
 f.phase+=dt*(1.15+f.v*10+abs(f.turn)*.56+f.rate+1.68*f.effort);
 // Constrained neck, flexible caudal joints. Pass yaw downstream with finite delay.
 let h=f.heading; h[0]=f.a;
 for(let j=1;j<=sections;j++){
   let s=j/sections;
   let lag=angle(h[j]-h[j-1])*exp(-dt*(s<.19?96:21+f.v*54+abs(f.turn)*3));
   h[j]=h[j-1]+clamp(lag,-.062,.062);
 }
}
function pose(f){
 let x=f.x,y=f.y,L=f.l*S*(1.032-f.depth*.174),prev=f.a;
 const roll=sin(f.phase*.74)*.075+f.turn*.116;
 const strength=clamp(.24+.78*f.effort+.16*abs(f.turn),.27,1.31);
 const rest=clamp(1-f.v/.074,0,1);
 f.fan=rest;
 f.gill=(.036+.052*rest)*sin(f.breath);
 for(let j=0;j<=sections;j++){
   let s=j/sections;
   let sw=(.029+.51*s*s+.12*s)*strength*sin(f.phase-s*5.27);
   let a=f.heading[j]+sw;
   if(j){let b=(a+prev)*.5;x-=L/sections*cos(b);y-=L/sections*sin(b)}
   f.bones[j]={x,y,a,s,roll:roll*(1-s),L,gill:f.gill*exp(-(((s-.151)*24)**2)),fin:exp(-(((s-.225)*12)**2))};prev=a
 }
}
function advance(dt){
 clock+=dt; time+=dt*cfg.rate;
 if(trail&&clock-trail.last>1.55)trail=null;
 for(let i=pellets.length-1;i>=0;i--){
   const p=pellets[i];
   if(clock-p.t>p.ttl){
     for(const f of fish)if(f.morsel===p){f.morsel=null;f.until=0}
     pellets.splice(i,1)
   }
 }
 school();
 for(let f of fish)swim(f,dt*cfg.rate);
 if(bait&&time-bait.t>14)bait=null;
 updateLight(dt);
 while(drops.length&&clock-drops[drops.length-1].t>2.65)drops.pop();
}
const skins=[[190,0,349],[518,350,663],[819,665,968],[1118,969,1254],
 [178,0,327],[491,328,637],[794,638,945],[1102,946,1254]];
function section(f,b,y){
 let {s,x,L,roll,a}=b,v=y-b.cy;
 let w=.074*(.68+.32*min(s*5,1))*(1-.79*clamp((s-.42)/.43,0,1));
 let n=clamp(v/w,-1,1);
 let z=w*sqrt(max(0,1-n*n));
 let edge=clamp((abs(v)-w*.76)/.056,0,1);
 let stroke=sin(f.phase*1.26+Math.sign(v)*.36+time*.71)+f.fan*.58*sin(f.breath-.64+Math.sign(v)*f.turn);
 let fin=b.fin*edge;
 let side=v*(1.095+b.gill+fin*(.13*stroke-.045)+.085*sin(f.phase-4)*max(0,(s-.78)*4.5))-z*roll;
 let along=fin*(stroke-.6)*.023;
 return [x+L*(along*cos(a)-side*sin(a)),b.y+L*(along*sin(a)+side*cos(a)),z+fin*.018*stroke,n,edge]
}
