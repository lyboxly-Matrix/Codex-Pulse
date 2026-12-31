// The pond floor, projected shadows and articulated koi share one underwater
// pass. Surface normals then refract that image, including click waves.
function gpu(gl,bed,atlas,silk,trees){
 const vertex=screen=>`#version 300 es
 out vec2 uv;
 void main(){
  uv=vec2(float((gl_VertexID<<1)&2),float(gl_VertexID&2));
  gl_Position=vec4(uv*vec2(2.,${screen?"2.":"-2."})+vec2(-1.,${screen?"-1.":"1."}),0.,1.);
 }`;
 const frag=`#version 300 es
 precision highp float;
 in vec2 uv;
 uniform sampler2D img;
 uniform vec2 size;
 uniform float t;
 uniform vec4 sky;
 out vec4 col;
 `;
 const stones=frag+`
 uniform float flow;
 // Separate the narrow, bright bands from the low-frequency stone color.
 // Refract the bands independently so the rock grain remains anchored.
 float glint(vec3 c,vec2 q){
   vec3 luma=vec3(.29,.57,.14);
   float high=dot(c-textureLod(img,q,4.).rgb,luma);
   return max(0.,high-.027)*smoothstep(.41,.78,dot(c,luma));
 }
 void main(){
   float a=size.x/size.y/1.777;
   vec2 q=(uv-.5)*min(vec2(1.),vec2(a,1./a))+.5;
   vec3 c=texture(img,q).rgb;
   float light=sin(q.x*35.+sin(24.*q.y+t*.81)+t*.5)+sin(q.y*32.-t*.7);
   vec2 shift=vec2(sin(q.y*30.+t*.73+light*.54),cos(q.x*24.-t*.52+.6*light));
   vec2 drift=q+shift*vec2(.014,.023)*flow;
   float peak=glint(c,q);
   float moving=glint(texture(img,drift).rgb,drift);
   float daytime=dot(sky,vec4(.74,1.,.75,.12));
   float band=moving*(.82+.13*light)*daytime-peak*.86;
   c+=vec3(1.,.97,.78)*band;
   float sun=.946+daytime*(.023*light+.04*sin(12.*q.x-7.*q.y+sin(q.y*4.+t*.42)));
   float under=sin(10.*q.y+sin(q.x*8.+t*.26)-t*.41);
   float shadow=1.-.128*smoothstep(.15,.95,under)*smoothstep(.2,.52,length(q-.5));
   col=vec4(mix(c,c.ggg,.096)*sun*shadow,1.);
 }`;
 const skin=`#version 300 es
 precision highp float;
 layout(location=0) in vec4 mesh;
 layout(location=1) in vec4 data;
 layout(location=2) in vec4 shape;
 uniform vec2 size;
 uniform float shadow;
 uniform vec4 sky;
 out vec2 uv;out vec4 props;out vec4 form;
 // Soft relief for the large stones in the cropped pond-floor texture.
 float stone(vec2 q,float x,float y,float a,float b,float tilt){
   vec2 d=q-vec2(x,y);
   d.y+=d.x*tilt;
   d/=vec2(a,b);
   return 1.-smoothstep(.08,1.3,dot(d,d));
 }
 float relief(vec2 q){
   float h=stone(q,.322,.088,.155,.16,.09);
   h=max(h,stone(q,.569,.154,.103,.155,.6));
   h=max(h,stone(q,.146,.327,.102,.136,-.5));
   h=max(h,stone(q,.025,.648,.135,.116,.37));
   h=max(h,stone(q,.938,.57,.156,.286,-.28));
   h=max(h,stone(q,.083,.977,.144,.192,.15));
   h=max(h,stone(q,.439,.976,.123,.163,-.18));
   return max(h,stone(q,.734,.923,.168,.233,-.26));
 }
 void main(){
  uv=mesh.zw;props=data;form=shape;
  vec2 direction=vec2(dot(sky,vec4(.163,-.071,-.188,-.081)),.144);
  vec2 p=mesh.xy;
  if(shadow>.5){
    float a=size.x/size.y/1.777;
    vec2 q=(p/size-.5)*min(vec2(1.),vec2(a,1./a))+.5;
    float h=relief(q);
    p+=direction*shape.w*(1.38-data.w*1.41)*(1.-h*.51);
    props.w+=h*.20;
  }
  p.y-=data.x*shape.w*.12*(1.-shadow);
  gl_Position=vec4(p/size*vec2(2.,-2.)+vec2(-1.,1.),0.,1.);
 }`;
 const scales=frag+`
 uniform float shadow;
 uniform sampler2D silk;
 in vec4 props;in vec4 form;
 vec4 sampleKoi(vec2 q){
   return uv.y>1.5?texture(silk,q):texture(img,q);
 }
 void main(){
   float z=props.x,n=props.y,fin=props.z,deep=props.w;
   vec2 st=vec2(uv.x,uv.y>1.5?uv.y-2.:uv.y);
   if(shadow>.5){
     vec2 o=vec2(.018,.014)*(1.26-deep);
     float mask=sampleKoi(st).a*2.;
     for(int i=0;i<8;i++){
        float a=float(i)*.785398;
        mask+=sampleKoi(st+vec2(cos(a),sin(a))*o).a;
     }
     col=vec4(.008,.065,.060,mask*(.037+.021*deep)*(1.-.55*fin)*(1.-sky.w*.26));return;
   }
   vec4 c=sampleKoi(st);
   if(c.a<.025)discard;
   float s=form.x;
   float facing=(form.y*dot(sky,vec4(.58,-.53,-.68,-.46))+form.z*.84);
   float key=clamp(.97-n*.17*facing+z*1.52-abs(n)*.1,.68,1.22);
   float edge=1.-smoothstep(.72,.96,s);
   float crest=pow(max(0.,1.-abs(n+.24*facing)),6.)*.115;
   float wave=sin(gl_FragCoord.x*.037+sin(gl_FragCoord.y*.044+t)+t*.55);
   vec3 rgb=c.rgb*key*(.969+.045*wave)+crest*vec3(.86,1.,1.)*edge;
   rgb=mix(rgb,vec3(.064,.31,.3),.018+deep*deep*.45+fin*.082);
   rgb+=vec3(.05,.022,.005)*z*3.;
   col=vec4(rgb,c.a*(1.-.37*fin)*(.68+.32*edge)*(1.-deep*.065));
 }`;
 const surface=frag+`
 uniform vec4 ripple[8];
 uniform sampler2D wake,canopy,effects;
 uniform bool showEffects;
 uniform float flow,unit,nature;
 vec3 waterLight(vec3 c,vec2 v,vec2 n){
   vec3 tint=sky.x*vec3(.87,.968,1.025)+sky.y*vec3(1.)+sky.z*vec3(1.12,.876,.74)+sky.w*vec3(.59,.757,.92);
   vec2 d=uv-.5;
   float hot=exp(-4.6*dot(d,d));
   float silver=pow(max(0.,1.-abs(.52+d.y*.24-uv.x+.011*n.x+.006*n.y)),8.);
   float azimuth=uv.x*.75+.23*uv.y;
   float sparkle=pow(clamp(.46*n.y+.37*n.x,0.,1.),5.);
   vec3 moon=vec3(.27,.53,.73)*(.113*hot+.083*silver+sparkle*silver*.53*flow);
   vec3 dusk=vec3(1.,.51,.15)*(.23+.17*sparkle)*pow(azimuth,2.);
   vec3 dawn=vec3(.83,.88,1.)*.079*(1.-azimuth);
   float vignette=1.-dot(d,d)*(.14+.41*sky.w);
   float lum=dot(c,vec3(.24,.62,.14));
   c=c*tint+sky.w*moon+sky.z*dusk+sky.x*dawn;
   // A narrow moonlit reflection on the scales, leaving dark stones blue.
   c+=sky.w*vec3(.092,.086,.055)*smoothstep(.5,.96,lum);
   return c*vignette;
 }
 void main(){
   vec2 p=uv*size;
   vec2 v=p/unit*7.;
   float x=v.x,y=v.y;
   float w=sin(x*1.7+sin(y*2.6+t*.67)+t*.88);
   float b=sin(y*3.-t*.9+sin(x*2.24-t*.48));
   vec2 n=vec2(w+.43*sin(y*5.+t+b*1.45),b+.52*sin(x*5.7-t*.85+w));
   vec2 tail=(texture(wake,uv).rg*255.-128.)/113.;
   vec2 refr=n*flow*.0036+tail*.0055*flow;
   float shine=dot(tail,vec2(-.14,.20))*flow;
   for(int i=0;i<8;i++){
     vec4 wave=ripple[i];
     if(wave.w<=0.)break;
     vec2 delta=(p-wave.xy)/unit;
     float d=length(delta);
     float age=wave.z;
     float front=.012+age*.217;
     float q=(d-front)/(.024+age*.021);
     float k=wave.w*(1.-smoothstep(0.,2.65,age))*smoothstep(-2.2,-.12,q)*(1.-smoothstep(.03,.54,q));
     float val=sin(q*10.)*k;
     refr+=delta/max(.001,d)*val*.009;
     shine+=k*(.19*pow(max(0.,cos(q*10.)),6.)-.057);
   }
   vec2 coord=uv+refr*unit/size;
   vec3 base=texture(img,vec2(coord.x,1.-coord.y)).rgb;
   vec2 r=v+vec2(sin(y*1.15+t*.76),cos(x*1.37+t*.57))*.162+.065*n;
   float net=sin(r.x*4.74+r.y*1.54+t*.57)+.91*sin(r.y*5.13-r.x*1.27-t*.41)
              +.43*cos(dot(r,vec2(-4.81,5.76))+t*.46);
   float ray=pow(max(0.,1.-abs(net)*1.13),5.);
   float bright=pow(clamp(dot(n,vec2(.346,.336)),0.,1.),18.);
   float amount=flow*(1.-.84*sky.w);
   float caustic=amount*ray*(.125+.069*w);
   vec3 c=base*(1.+caustic)+vec3(.83,.98,1.)*(shine+bright*.68*amount+caustic*.33);
   // Only the shaded corner reflects the trees. Wakes move their outline
   // further than the bed seen through the surface.
   vec2 corner=uv*size/min(size.y,size.x*.92);
   float reflection=nature*(1.-smoothstep(.18,.79,length(corner*vec2(.98,1.22))));
   if(reflection>.001){
     vec2 st=(corner+refr*3.4+vec2(.03,.055))*vec2(.62,1.03);
     vec3 foliage=textureLod(canopy,st,0.65).rgb;
     float glimmer=smoothstep(.55,.99,foliage.g);
     float shade=mix(.35,.15,sky.w)*reflection;
     c=mix(c,foliage*1.18,shade)+glimmer*reflection*vec3(.51,.42,.29)*(1.-sky.w);
   }
   c=waterLight(c,v,n);
   if(showEffects){
     vec4 detail=texture(effects,uv);
     c=mix(c,detail.rgb,detail.a);
   }
   col=vec4(c.bgr,1.);
 }`;
 function program(vs,fs){
   const prog=gl.createProgram();
   for(const [type,src] of [[gl.VERTEX_SHADER,vs],[gl.FRAGMENT_SHADER,fs]]){
    const sh=gl.createShader(type);gl.shaderSource(sh,src);gl.compileShader(sh);
    if(!gl.getShaderParameter(sh,gl.COMPILE_STATUS))throw Error(gl.getShaderInfoLog(sh));
    gl.attachShader(prog,sh)
   }
   gl.linkProgram(prog);
   if(!gl.getProgramParameter(prog,gl.LINK_STATUS))throw Error(gl.getProgramInfoLog(prog));
   const u={};for(const key of ['size','t','shadow','unit','ripple[0]','flow','sky','wake','silk','canopy','nature','effects','showEffects'])u[key]=gl.getUniformLocation(prog,key);
   return {prog,u}
 }
 // Render the last pass upside down with red and blue swapped. readPixels
 // then returns top-down BGRA for both Windows hosts with no CPU conversion.
 const bottom=program(vertex(false),stones),koi=program(skin,scales),top=program(vertex(true),surface);
 const T=gl.TEXTURE_2D;
 function texture(pic){
   let tex=gl.createTexture();gl.bindTexture(T,tex);
   gl.texParameteri(T,gl.TEXTURE_WRAP_S,gl.CLAMP_TO_EDGE);gl.texParameteri(T,gl.TEXTURE_WRAP_T,gl.CLAMP_TO_EDGE);
   gl.texParameteri(T,gl.TEXTURE_MAG_FILTER,gl.LINEAR);gl.texParameteri(T,gl.TEXTURE_MIN_FILTER,pic?gl.LINEAR_MIPMAP_LINEAR:gl.LINEAR);
   if(pic){
    gl.texImage2D(T,0,gl.RGBA,gl.RGBA,gl.UNSIGNED_BYTE,pic);gl.generateMipmap(T);
   }
   return tex
 }
 const bedMap=texture(bed),color=texture(atlas),scene=texture();
 let waves;
 gl.activeTexture(gl.TEXTURE1);
 const patterns=texture(silk);
 gl.activeTexture(gl.TEXTURE2);
 const currentMap=texture();
 gl.activeTexture(gl.TEXTURE3);
 texture(trees);
 gl.activeTexture(gl.TEXTURE4);
 texture();
 gl.texImage2D(T,0,gl.RGBA,1,1,0,gl.RGBA,gl.UNSIGNED_BYTE,null);
 gl.activeTexture(gl.TEXTURE0);
 const fb=gl.createFramebuffer(),grid=gl.createVertexArray();
 gl.bindVertexArray(grid);
 const M=16, stride=12,verts=new Float32Array(12*(M+1)*(sections+1)*stride),waveInfo=new Float32Array(32);
 const buf=gl.createBuffer();gl.bindBuffer(gl.ARRAY_BUFFER,buf);
 gl.bufferData(gl.ARRAY_BUFFER,verts.byteLength,gl.DYNAMIC_DRAW);
 for(let i=0;i<3;i++){gl.enableVertexAttribArray(i);gl.vertexAttribPointer(i,4,gl.FLOAT,false,48,i*16)}
 const ids=[];
 for(let i=0;i<12;i++)for(let j=0;j<sections;j++)for(let k=0;k<M;k++){
   let a=(i*(sections+1)+j)*(M+1)+k,b=a+M+1;ids.push(a,a+1,b,b,a+1,b+1);
 }
 gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER,gl.createBuffer());
 gl.bufferData(gl.ELEMENT_ARRAY_BUFFER,new Uint16Array(ids),gl.STATIC_DRAW);
 gl.bindVertexArray(null);
 function use({prog,u},tex){
   gl.useProgram(prog);gl.bindTexture(T,tex);gl.uniform2f(u.size,W,H);
   gl.uniform1f(u.t,clock);gl.uniform4fv(u.sky,light);return u
 }
 function resize(){
  waves=pondWaves();
  gl.activeTexture(gl.TEXTURE2);gl.bindTexture(T,currentMap);
  gl.pixelStorei(gl.UNPACK_ALIGNMENT,1);
  gl.texImage2D(T,0,gl.RG8,waves.width,waves.height,0,gl.RG,gl.UNSIGNED_BYTE,waves.rg);
  gl.activeTexture(gl.TEXTURE0);
  pool.width=W;pool.height=H;
  gl.viewport(0,0,pool.width,pool.height);gl.bindTexture(T,scene);
  gl.texImage2D(T,0,gl.RGBA,pool.width,pool.height,0,gl.RGBA,gl.UNSIGNED_BYTE,null);
  gl.bindFramebuffer(gl.FRAMEBUFFER,fb);gl.framebufferTexture2D(gl.FRAMEBUFFER,gl.COLOR_ATTACHMENT0,T,scene,0)
 }
 function render(target){
  if(waves.update()){
    gl.activeTexture(gl.TEXTURE2);gl.bindTexture(T,currentMap);
    gl.texSubImage2D(T,0,0,0,waves.width,waves.height,gl.RG,gl.UNSIGNED_BYTE,waves.rg);
    gl.activeTexture(gl.TEXTURE0)
  }
  gl.bindFramebuffer(gl.FRAMEBUFFER,fb);gl.disable(gl.BLEND);
  gl.uniform1f(use(bottom,bedMap).flow,cfg.flow);gl.drawArrays(gl.TRIANGLES,0,3);
  gl.enable(gl.BLEND);gl.blendFunc(gl.SRC_ALPHA,gl.ONE_MINUS_SRC_ALPHA);
  let u=use(koi,color),idx=0;
  gl.uniform1i(u.silk,1);
  gl.bindVertexArray(grid);gl.bindBuffer(gl.ARRAY_BUFFER,buf);
  for(const f of fish.slice().sort((a,b)=>b.depth-a.depth)){
   let [center,lo,hi]=skins[f.skin];
   for(let b of f.bones){
    b.cy=center/1232;
    for(let k=0;k<=M;k++){
      let row=mix(lo+.5,hi-.5,k/M);
      let [x,y,z,n,edge]=section(f,b,row/1232);
      verts[idx++]=x;verts[idx++]=y;verts[idx++]=(1248-1244*b.s)/1254;verts[idx++]=row/1254+(f.skin>=4?2:0);
      verts[idx++]=z;verts[idx++]=n;verts[idx++]=edge;verts[idx++]=f.depth;
      verts[idx++]=b.s;verts[idx++]=sin(b.a);verts[idx++]=cos(b.a);verts[idx++]=b.L;
    }
   }
  }
  gl.bufferSubData(gl.ARRAY_BUFFER,0,verts,0,idx);
  for(let mode=1;mode>=0;mode--){
   gl.uniform1f(u.shadow,mode);gl.drawElements(gl.TRIANGLES,fish.length*M*sections*6,gl.UNSIGNED_SHORT,0)
  }
  gl.bindVertexArray(null);gl.bindFramebuffer(gl.FRAMEBUFFER,null);gl.disable(gl.BLEND);
  if(wasActive){
   gl.activeTexture(gl.TEXTURE4);
   gl.texImage2D(T,0,gl.RGBA,gl.RGBA,gl.UNSIGNED_BYTE,fx);
   gl.activeTexture(gl.TEXTURE0)
  }
  u=use(top,scene);gl.uniform1i(u.wake,2);gl.uniform1f(u.flow,cfg.flow);gl.uniform1f(u.unit,S);
  gl.uniform1i(u.effects,4);gl.uniform1i(u.showEffects,wasActive?1:0);
  gl.uniform1i(u.canopy,3);gl.uniform1f(u.nature,cfg.nature?1:0);
  waveInfo.fill(0);drops.forEach((v,i)=>waveInfo.set([v.x,v.y,clock-v.t,v.amp],4*i));
  gl.uniform4fv(u['ripple[0]'],waveInfo);
  gl.drawArrays(gl.TRIANGLES,0,3);
  gl.readPixels(0,0,W,H,gl.RGBA,gl.UNSIGNED_BYTE,target)
 }
 return {resize,render,stir(x,y,force){waves.impulse(x,y,force)}}
}
// Fallback for environments where the browser has disabled hardware graphics.
function software(bed,atlas,silk){
 let g=pool.getContext('2d',{alpha:false,willReadFrequently:true});
 // Tint each shadow atlas once. A canvas filter on every articulated slice
 // would process the high-resolution image hundreds of times per frame.
 function shadowMap(pic){
   const pane=document.createElement('canvas');
   pane.width=pic.width;pane.height=pic.height;
   const p=pane.getContext('2d',{willReadFrequently:true});
   p.drawImage(pic,0,0);
   p.globalCompositeOperation='source-atop';
   p.fillStyle='rgba(0,0,0,.9)';
   p.fillRect(0,0,pane.width,pane.height);
   return pane
 }
 const maps=[[atlas,shadowMap(atlas)],[silk,shadowMap(silk)]];
 function resize(){pool.width=W;pool.height=H}
 function render(target){
   const f=max(W/bed.width,H/bed.height),w=bed.width*f,h=bed.height*f;
   g.drawImage(bed,(W-w)*.5,(H-h)*.5,w,h);
   for(let fishy of fish.slice().sort((a,b)=>b.depth-a.depth)){
    let [center,lo,hi]=skins[fishy.skin];
    let L=fishy.bones[0].L,scale=L/1244;
    for(let shadow=1;shadow>=0;shadow--){
     const map=maps[fishy.skin>=4?1:0][shadow];
     g.globalAlpha=shadow?.23:.95-fishy.depth*.11;
     for(let i=sections-1;i>=0;i--){
      let b=fishy.bones[i],a=fishy.bones[i+1];
      g.setTransform(cos(b.a),sin(b.a),-sin(b.a),cos(b.a),b.x-shadow*.079*L*(1.24-fishy.depth),b.y+shadow*.142*L*(1.24-fishy.depth));
      g.drawImage(map,1248-1244*a.s,lo,1244/sections,hi-lo,-L/sections-.75,(lo-center)*scale,L/sections+1.25,(hi-lo)*scale)
     }
    }
   }
   g.resetTransform();g.globalAlpha=1;
   for(const [color,factor] of [['#8ec9e8',.13*light[0]],['#f58837',.17*light[2]],['#032747',.36*light[3]]]){
     if(factor>0){g.globalAlpha=factor;g.fillStyle=color;g.fillRect(0,0,W,H)}
   }
   g.globalAlpha=1;
   for(let d of drops){
    let t=clock-d.t;
    for(let j=0;j<3;j++){
     g.beginPath();g.arc(d.x,d.y,max(0,S*(.015+.21*t-j*.021)),0,tau);
     g.strokeStyle='rgba(233,255,255,'+.44*d.amp*(1-t/2.65)+')';g.stroke()
    }
   }
   if(wasActive)g.drawImage(fx,0,0);
   const rgba=new Uint32Array(g.getImageData(0,0,W,H).data.buffer);
   const bgra=new Uint32Array(target.buffer,target.byteOffset,rgba.length);
   for(let i=0;i<rgba.length;i++){
     const c=rgba[i];
     bgra[i]=(c&0xff00ff00)|((c&255)<<16)|((c>>>16)&255)
   }
 }
 return {resize,render}
}
