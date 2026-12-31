// A damped 2-D wave equation in pond space. Fish disturb actual water cells
// at the nose and tail, so turning leaves the old wake in place.
function pondWaves(){
 const density=min(186,285/sqrt(W*H)*S)*(wallpaper?.77:1);
 const width=max(16,Math.ceil(W/S*density)),height=max(16,Math.ceil(H/S*density));
 const pixels=width*height,rg=new Uint8Array(2*pixels).fill(128);
 let current=new Float32Array(pixels),previous=new Float32Array(pixels),then=clock;
 function impulse(x,y,amplitude){
   const u=x*width/W,v=y*height/H;
   const i=Math.round(u),j=Math.round(v);
   if(i<3||j<3||i>=width-3||j>=height-3)return;
   for(let b=j-2;b<=j+2;b++)for(let a=i-2;a<=i+2;a++){
     const d=(a-u)*(a-u)+(b-v)*(b-v);
     previous[b*width+a]-=amplitude*max(0,1-d*.16)**2;
   }
 }
 function step(){
   for(const f of fish){
     const length=f.bones[0].L,tip=f.bones[sections-3];
     const power=(1-f.depth)**2*(.044+.65*f.v)*min(1.2,length/S*4.4);
     const side=.039*length;
     const dx=-sin(tip.a)*side,dy=cos(tip.a)*side;
     const stroke=power*f.effort*cos(f.phase-4.9);
     impulse(tip.x+dx,tip.y+dy,stroke);
     impulse(tip.x-dx,tip.y-dy,-stroke);
     impulse(f.x,f.y,-power*.6);
     impulse(f.x-cos(f.a)*side,f.y-sin(f.a)*side,power*.6);
   }
   for(let y=1;y<height-1;y++){
    let end=(y+1)*width-1;
    for(let i=y*width+1;i<end;i++){
      const c=current[i],dx=current[i+1]-current[i-1],dy=current[i+width]-current[i-width];
      const lap=current[i+1]+current[i-1]+current[i+width]+current[i-width]-4*c;
      previous[i]=c*.997+(c-previous[i])*.935+.197*lap;
      rg[2*i]=clamp(128.5+dx*113,0,255);rg[2*i+1]=clamp(128.5+dy*113,0,255);
    }
   }
   let swap=previous;previous=current;current=swap;
 }
 return {width,height,rg,impulse,update(){
   let dirty=false;
   while(clock-then>=1/45){step();then+=1/45;dirty=true}
   return dirty
 }}
}
// Isolated surface details are deliberately infrequent. Keep this layer
// transparent and skip drawing it when the pond is clear.
const fx=$('surface'),pen=fx.getContext('2d');
let bubbles=[],leaf=null,leafDue=random(42,72),bubbleDue=random(8,19),wasActive=false;
function resizeFX(){
 const r=min(1.5,devicePixelRatio||1);
 fx.width=Math.round(W*r);fx.height=Math.round(H*r);
 pen.setTransform(r,0,0,r,0,0);bubbles=[];leaf=null;
}
function drawLeaf(x,y,r,turn){
 const g=pen;
 g.save();g.translate(x,y);g.rotate(turn);g.scale(r,r);
 const gradient=g.createLinearGradient(0,-.32,0,.32);
 gradient.addColorStop(0,'#a89944');gradient.addColorStop(.54,'#b8872c');gradient.addColorStop(1,'#745117');
 g.beginPath();g.moveTo(-1,0);g.bezierCurveTo(-.71,-.46,.21,-.26,1,-.03);
 g.bezierCurveTo(.68,.02,-.52,.62,-1,0);g.closePath();
 g.shadowColor='#00232877';g.shadowBlur=r*.24;g.shadowOffsetY=r*.16;g.fillStyle=gradient;g.fill();
 g.shadowColor='transparent';g.lineWidth=.039;g.strokeStyle='#eeda89ab';g.beginPath();g.moveTo(-1.3,-.03);
 g.quadraticCurveTo(-.9,.05,.97,-.03);g.stroke();
 g.lineWidth=.018;g.beginPath();
 for(let i=-.85;i<.45;i+=.17){
  let extent=(1-i*i)*.19;
  g.moveTo(i+.21,-extent);g.lineTo(i,0);g.lineTo(i+.21,extent)
 }
 g.stroke();g.restore()
}
function details(){
 if(!cfg.nature){leaf=null;bubbles.length=0}
 else{
  if(clock>bubbleDue){
    let f=fish[Math.floor(Math.random()*fish.length)];
    for(let i=0;i<3;i++)bubbles.push({x:f.x+random(-4,4),y:f.y+random(-5,5),r:S*random(.0014,.0035),t:clock+.23*i});
    bubbleDue=clock+random(14,32)
  }
  if(clock>leafDue){
    leaf={t:clock,angle:random(-1,1),y:random(.21,.76)*H,duration:clamp(W/S*23,26,54)};
    leafDue=clock+leaf.duration+random(65,118)
  }
 }
 if(!leaf&&!bubbles.length&&!pellets.length&&!wasActive)return;
 pen.clearRect(0,0,W,H);wasActive=!!(leaf||bubbles.length||pellets.length);
 for(const p of pellets){
   const age=clock-p.t,phase=age*3+p.x;
   const r=clamp(.0043*S,2.4,4.2)*(.91+.14*sin(p.y));
   const spread=1-(1-min(age*3.8,1))**2;
   const x=mix(bait?.x??p.x,p.x,spread)+.42*r*sin(phase);
   const y=mix(bait?.y??p.y,p.y,spread)+.54*r*cos(phase)-sin(spread*pi)*r*3;
   pen.save();pen.globalAlpha=clamp((p.ttl-age)*1.6,0,1);
   pen.translate(x,y);pen.rotate(.27*sin(phase)+p.y);pen.scale(r,r);
   for(const [a,b,size,c] of [[.28,.6,1.15,'#031d21a6'],[0,0,1,'#91532c'],[-.1,-.12,.84,'#e7aa55'],[-.36,-.38,.36,'#ffe5ac']]){
    pen.beginPath();pen.ellipse(a,b,size*1.14,size*.93,0,0,tau);pen.fillStyle=c;pen.fill()
   }
   pen.restore()
 }
 if(leaf){
   const d=(clock-leaf.t)/leaf.duration;
   const x=(W+S*.09)*d-S*.045,y=leaf.y+S*(.045*sin(d*7)+.009*sin(d*18));
   drawLeaf(x,y,S*.017,leaf.angle+d*3+.4*sin(d*10));
   if(d>1)leaf=null
 }
 for(let j=bubbles.length-1;j>=0;j--){
   const b=bubbles[j],age=clock-b.t;
   if(age>2.65){bubbles.splice(j,1);continue}
   if(age<0)continue;
   const x=b.x+S*(age*.012+.004*sin(3*age)),y=b.y+S*(.002*cos(3*age)-.008*age);
   const r=b.r*(.68+age*.16);
   pen.globalAlpha=.7*min(1,age*3,(2.65-age)*3);
   pen.strokeStyle='#001a265e';pen.lineWidth=1;pen.beginPath();pen.arc(x,y,r,0,tau);pen.stroke();
   pen.strokeStyle='#f9ffffee';pen.beginPath();pen.arc(x,y,r,-2.64,-.91);pen.stroke();pen.globalAlpha=1
 }
}
