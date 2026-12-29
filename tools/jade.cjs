// Optional authoring tool. Run with Node and @napi-rs/canvas. No photographs are needed.
const {createCanvas}=require('@napi-rs/canvas'),fs=require('fs'),path=require('path');
const out=process.argv[2] || path.join(__dirname,'..','Materials');
const {PI,sin,cos,hypot,sqrt,exp,abs,max,min,round,floor,atan2,pow}=Math,TAU=PI*2;
const W=720,H=240,S=2;
let seed=2502,C,g;
const rnd=()=>((seed=(Math.imul(seed,1664525)+1013904223)>>>0)/4294967296);
const clamp=t=>min(1,max(0,t));

function mix(a,b,t){return a.map((s,i)=>s+(b[i]-s)*t)}

function G(grad,colors){colors.forEach((c,j)=>grad.addColorStop(j/(colors.length-1),c));return grad}
function L(x,y,u,v,...cs){return G(g.createLinearGradient(x,y,u,v),cs)}
function R(x,y,r,...cs){return G(g.createRadialGradient(x,y,0,x,y,r),cs)}
function rect(x,y,w,h,c,r=0){g.beginPath();g.roundRect(x,y,w,h,r);g.fillStyle=c;g.fill()}
function fill(c){rect(0,0,W,H,c)}
function disk(x,y,r,c,ry=r,t=0){g.beginPath();g.ellipse(x,y,r,ry,t,0,TAU);g.fillStyle=c;g.fill()}
function stroke(c,w){g.strokeStyle=c;g.lineWidth=w;g.stroke()}

function line(x,y,u,v,c,w=1){g.beginPath();g.moveTo(x,y);g.lineTo(u,v);stroke(c,w)}

function poly(p,c){g.beginPath();for(let j=0;j<p.length;j+=2)g.lineTo(p[j],p[j+1]);g.closePath();g.fillStyle=c;g.fill()}
function at(x,y,t,fn,s=1){g.save();g.translate(x,y);g.rotate(t);g.scale(s,s);fn();g.restore()}

function pix(fn){
 const w=C.width,h=C.height,im=g.getImageData(0,0,w,h),p=im.data;
 for(let j=0;j<h;j++)for(let i=0;i<w;i++)fn(p,(j*w+i)*4,i/S,j/S);
 g.putImageData(im,0,0)
}
function grain(n,horizontal=0){
 let row=0;pix((p,i,x,y)=>{if(x===0)row=(rnd()-.5)*horizontal;let t=(rnd()+rnd()-1)*n+row;for(let j=0;j<3;j++)p[i+j]+=t})
}
let fdata=new Float32Array(65536);for(let i=0;i<fdata.length;i++)fdata[i]=rnd()*2-1;
function vnoise(x,y){
 let i=floor(x),j=floor(y),u=x-i,v=y-j;u*=u*(3-2*u);v*=v*(3-2*v);
 let o=j*256+i;
 return (fdata[o&65535]*(1-u)+fdata[(o+1)&65535]*u)*(1-v)+(fdata[(o+256)&65535]*(1-u)+fdata[(o+257)&65535]*u)*v
}
function fbm(x,y){let sum=0,f=.54;for(let j=0;j<6;j++){sum+=f*vnoise(x,y);[x,y]=[x*1.88+y*.85,y*1.88-x*.85];f*=.57}return sum}
function forest(x,y,h,c){
 at(x,y,0,()=>{poly([-1,0,0,-42,1,0],c);for(let i=0;i<17;i++){let z=-40+i*2.25;for(let s of [-1,1]){
 const m=(1+i*.52)*(.35+rnd()*.86)*s;
 poly([0,z-2,.33*m,z,.47*m,z-1,.7*m,z+2,m,z+rnd()*4+1,.5*m,z+3,.6*m,z+4,0,z+4],c)
 }}},h/42)
}
function peaks(n,col,fn,pines=0){
 let vals=[];for(let x=0;x<=W;x+=.5)vals.push(fn(x)+n*fbm(x*.037,n*56));
 g.beginPath();g.moveTo(0,H);vals.forEach((h,j)=>g.lineTo(j*.5,h));g.lineTo(W,H);g.fillStyle=col;g.fill();
 if(pines)for(let x=130;x<W;x+=rnd()*pines*.1+.32)forest(x,vals[floor(x*2)]+.9,pines*(rnd()**2+.12),col)
}
function pagoda(x,y,s,c){
 at(x,y,0,()=>{
  line(0,-66,0,-49,c,1);disk(0,-62,.95,c);
  for(let j=0;j<7;j++){
   let v=-52+j*7.45,h=4.7+j*.77;
   poly([-h,v,h,v,h+.55,v+8,-h-.55,v+8],c);
   poly([-h-4,v-2,-h-2,v-1,-h+2,v-2.2,0,v-(j?4:8),h-2,v-2.2,h+2,v-1,h+4,v-2,h+1,v+1,-h-1,v+1],c);
   for(let off of [-.64,0,.64])rect(h*off-.75,v+1.5,1.5,2.65,'#F8E9C2C0');
   line(-h-2,v+4.2,h+2,v+4.2,c,.8)
  }
 },s)
}
function jade(){
 fill(L(0,0,0,196,'#76A895','#D4E7D4','#FEF3CE','#C5DAC3'));
 fill(R(488,105,159,'#FFFAE6','#FEFFE025','#F9FCEC00'));
 disk(494,85,19,R(494,85,19,'#FFFEF0','#FFF9D5','#FFEAC2'));
 for(let i=0;i<68;i++){let y=rnd()*92;disk(200+rnd()*560,y,rnd()*88,rnd()<.7?'#FFFFFF12':'#436E5C04',rnd()*1.15)}
 peaks(18,'#B9CDB1',x=>117-34*cos(x*.022-1)+12*cos(.032*x));
 peaks(11,'#9AB8A2',x=>109+28*sin(x*.029)+11*cos(x*.051)-max(0,x-588)*.45);
 fill(L(0,71,0,141,'#FEFBE300','#FCF9E1CF'));
 peaks(12,'#729D87',x=>130+23*sin(x*.032-2)+6*cos(x*.059)-max(0,x-563)*.52,4.5);
 fill(L(0,102,0,146,'#DEEACB00','#DBEBD3BB'));
 peaks(9,'#547F69',x=>148-14*cos(x*.037+1)+8*sin(x*.05)-max(0,x-590)*.67,8);
 fill(L(0,111,0,155,'#BFD8B800','#F4F1CEBF'));
 peaks(6,'#305B49',x=>165+9*sin(x*.05)-16*exp(-((x-551)**2)/950)-max(0,x-610)*.81,5);
 pagoda(551,150,.65,'#2B4E3E');
 fill(L(0,136,0,164,'#E5EFCC00','#E4EFD059'));
 peaks(4,'#1F4939',x=>173+11*sin(x*.034)-max(0,x-623)*.86,13);
 rect(0,165,720,75,L(0,165,0,240,'#C1D8BE','#86B39F','#2F6253'));
 for(let i=0;i<3000;i++){
  let x=rnd()*720,y=rnd()*74,lit=abs(x-495)<(42+y)*rnd();
  let w=rnd()*(4+y*.36);line(x,165+y,x+w,165+y,lit?'#FFF6C868':rnd()>.36?'#EBF6CE39':'#0B423322',.12+rnd()*.69)
 }
 for(let [x,y,s] of [[465,100,.7],[476,93,.48],[468,88,.35],[604,50,.82],[618,45,.57],[626,37,.42]]){
   at(x,y,-.25,()=>{g.beginPath();g.moveTo(-9,-4);g.quadraticCurveTo(-1,-3,0,0);g.quadraticCurveTo(3,-4,8,-2);stroke('#1C473C',1.1)},s)
 }

 poly([484,175,504,175,500,177,488,177],'#203C2E');
 poly([494,154,494,174,485,173],'#FCF7D9');line(495,154,495,175,'#385847',.8);
 peaks(8,'#123B30',x=>275-max(0,x-583)*.95+5*cos(x*.052),25);
 peaks(4,'#224F40',x=>246+10*cos(.055*x)+max(0,x-359)*.43-max(0,384-x)*.47,11);
 fill(L(0,0,410,0,'#E5EFE3','#E6F1E5','#E6F1E5','#E6F1E57B','#E3EFE300'));
 grain(7);
}

function write(name){fs.writeFileSync(path.join(out,name+'.jpg'),C.toBuffer('image/jpeg',95))}
C=createCanvas(W*S,H*S);g=C.getContext('2d');g.scale(S,S);jade();write('jade');
// A flat piece of translucent nephrite, with soft veining and inclusions.
C=createCanvas(460,230);g=C.getContext('2d');
pix((p,i,x,y)=>{
 const u=x*.023,v=y*.036;
 const a=fbm(u*.78,v*.84),b=fbm(u+.65*a,v+1.45*a),c=fbm(u*2.4+b,v*3.6+a);
 const strand=fbm(u*5+1.8*b,v*9+3*a);
 const d=.55+.27*a+.39*b+.15*c+.07*strand+.028*fbm(u*30,v*29)+.13*cos(x*.028+y*.041-.34);
 const rgb=d<.5?mix([14,75,60],[135,190,156],clamp(2*d)):mix([135,190,156],[249,251,226],clamp(2*d-1));
 for(let j=0;j<3;j++)p[i+j]=rgb[j];p[i+3]=255;
});
grain(6);write('jade-tile');