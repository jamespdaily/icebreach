// What the factions' places are painted with, besides the tools in scene.mjs.
// `layer(n)` goes on to the next layer: 0 is the sky and 3 is nearest.
function line(g,p,c,w){g.strokeStyle=c;g.lineWidth=w;g.lineCap='round';g.lineJoin='round';g.beginPath();p.forEach(([x,y],i)=>i?g.lineTo(x,y):g.moveTo(x,y));g.stroke()}
// a truss between two points, t thick
function truss(g,x0,y0,x1,y1,t,c,w){const L=Math.hypot(x1-x0,y1-y0),ux=(x1-x0)/L,uy=(y1-y0)/L,n=Math.max(2,Math.round(L/t)),P=(d,s)=>[x0+ux*d-uy*s*t/2,y0+uy*d+ux*s*t/2];
 line(g,[P(0,-1),P(L,-1)],c,w);line(g,[P(0,1),P(L,1)],c,w);const z=[];for(let i=0;i<=n;i++)z.push(P(L*i/n,i%2?1:-1));line(g,z,c,w*.6)}
// a tower crane: mast at x from base up to y; jib reaches a one way and b the other
function crane(g,x,base,y,a,b,k,c,lamp){const d=Math.sign(a);
 truss(g,x,base,x,y,16*k,c,2.6*k);truss(g,x-d*b,y,x+a,y,13*k,c,2.4*k);
 line(g,[[x,y],[x,y-44*k]],c,5*k);line(g,[[x-d*b*.9,y-6*k],[x,y-44*k],[x+a*.62,y-6*k]],c,1.6*k);
 g.fillStyle=c;g.fillRect(x-d*b-(d>0?0:26*k),y,26*k,24*k);g.fillRect(x+(d>0?4:-22)*k,y+7*k,18*k,18*k);
 if(lamp)for(const [px,py] of [[x,y-46*k],[x+a,y-7*k]])glow(g,px,py,10*k,[[0,lamp],[.2,lamp],[1,'rgba(255,90,60,0)']])}
const FONT={P:[[[.02,1],[0,0],[.6,.08],[.62,.42],[.02,.55]]],D:[[[0,0],[0,1],[.55,.9],[.75,.5],[.5,.08],[0,0]]],E:[[[.7,0],[0,.02],[.03,1],[.72,.97]],[[0,.5],[.55,.47]]],R:[[[0,1],[0,0],[.6,.08],[.62,.4],[.02,.52],[.72,1]]],Z:[[[0,.03],[.7,0],[.02,.98],[.74,.95]]],V:[[[0,0],[.35,1],[.72,0]]],Y:[[[0,0],[.36,.5]],[[.74,0],[.2,1]]],T:[[[0,.04],[.78,0]],[[.38,0],[.36,1]]],H:[[[0,0],[.02,1]],[[.68,0],[.66,1]],[[0,.53],[.68,.47]]],I:[[[.2,0],[.22,1]]],N:[[[0,1],[.02,0],[.64,1],[.68,0]]],G:[[[.7,.12],[.35,0],[0,.45],[.25,.98],[.68,.9],[.68,.52],[.4,.54]]],U:[[[0,0],[.06,.85],[.36,1],[.64,.85],[.7,0]]],K:[[[0,0],[.02,1]],[[.68,0],[.02,.55],[.72,1]]],O:[[[.35,0],[.02,.4],[.2,.95],[.6,.92],[.72,.4],[.35,0]]],A:[[[0,1],[.36,0],[.72,1]],[[.1,.64],[.64,.6]]],S:[[[.68,.1],[.3,0],[.05,.25],[.65,.68],[.4,1],[0,.9]]],W:[[[0,0],[.2,1],[.4,.35],[.6,1],[.85,0]]],F:[[[.7,0],[0,.02],[.03,1]],[[0,.5],[.55,.47]]],L:[[[0,0],[.02,1],[.68,.96]]],B:[[[0,0],[0,1],[.6,.9],[.62,.6],[.05,.48],[.55,.35],[.5,.06],[0,0]]]};
// spray paint: soft edge, solid core, drips
function spray(g,strokes,c,w){for(const s of strokes){g.save();g.shadowColor=c;g.shadowBlur=w*1.4;g.globalAlpha=.92;line(g,s,c,w);g.restore();
 for(let i=0;i<w;i++){const p=pick(s);g.fillStyle=c;g.globalAlpha=.5;g.beginPath();g.arc(p[0]+rr(-1,1)*w*1.8,p[1]+rr(-1,1)*w*1.8,rr(.4,1.4),0,7);g.fill()}g.globalAlpha=1;
 if(R()<.6){const p=s.reduce((a,b)=>b[1]>a[1]?b:a);line(g,[p,[p[0]+rr(-1,1),p[1]+rr(2,6)*w]],c,w*.32)}}}
function tag(g,t,x,y,h,c,w,tilt=0){g.save();g.translate(x,y);g.rotate(tilt);let at=0;for(const l of t){if(l==' '){at+=h*.45;continue}const k=rr(.9,1.12),up=rr(-.07,.07)*h;spray(g,FONT[l].map(s=>s.map(([a,b])=>[at+a*h*.8*k,up+b*h*k])),c,w);at+=h*(l=='I'?.42:l=='W'?.86:.76)}g.restore()}
function dots(g,y0,y1,step,c,size){g.fillStyle=c;let odd=0;for(let y=y0;y<y1;y+=step*.5,odd^=1)for(let x=LEFT+(odd?step/2:0);x<RIGHT;x+=step){const r=size(x,y)*step*.5;if(r>.4){g.beginPath();g.arc(x,y,r,0,7);g.fill()}}}
function smoke(g,x,y,h,lean,w,cols){for(let i=0;i<150;i++){const t=i/150,px=x+lean*t*t*h+rr(-1,1)*w*(.15+t),py=y-h*t,r=w*(.25+t*.9)*rr(.5,1);{const c=pick(cols);glow(g,px,py,r,[[0,c],[1,c.replace(/[\d.]+\)$/,'0)')]])}}}
function fire(g,x,y,k){glow(g,x,y-14*k,90*k,[[0,'rgba(255,190,80,.75)'],[.3,'rgba(255,110,40,.35)'],[1,'rgba(255,60,40,0)']]);
 for(const [c,s] of [['#ff4a2e',1],['#ff9a2e',.7],['#fff0a0',.38]])for(let i=-2;i<3;i++){const h=(48-Math.abs(i)*11+rr(-6,8))*k*s,q=x+i*8*k*s,b=8*k*s;g.fillStyle=c;g.beginPath();g.moveTo(q-b,y);g.quadraticCurveTo(q-b*1.4,y-h*.45,q+rr(-5,5)*k,y-h);g.quadraticCurveTo(q+b*1.5,y-h*.4,q+b,y);g.fill()}}
function logo(g,x,y,h,c,glowc,blur=26){const w=h*(LOGO.naturalWidth/LOGO.naturalHeight||1);const k=document.createElement('canvas');k.width=w*3;k.height=h*3;const m=k.getContext('2d');m.drawImage(LOGO,0,0,k.width,k.height);if(c){m.globalCompositeOperation='source-in';m.fillStyle=c;m.fillRect(0,0,k.width,k.height)}g.save();if(glowc){g.shadowColor=glowc;g.shadowBlur=blur*1.5;g.drawImage(k,x-w/2,y-h/2,w,h)}g.drawImage(k,x-w/2,y-h/2,w,h);g.restore()}
function ring(g,x,y,rx,ry,c,w){g.strokeStyle=c;g.lineWidth=w;g.beginPath();g.ellipse(x,y,rx,ry,0,0,7);g.stroke()}
const full=(g,c)=>{g.fillStyle=c;g.fillRect(LEFT,-60,RIGHT-LEFT,1240)};
const circ=(g,x,y,r,c)=>{g.fillStyle=c;g.beginPath();g.arc(x,y,r,0,7);g.fill()};
const inside=(g,path,draw)=>{g.save();g.beginPath();path();g.clip();draw();g.restore()};
// flat paper with a soft shadow under it
const blob=(g,x,y,r,c,n=14,j=.35)=>{const p=[];for(let i=0;i<n;i++){const a=i/n*6.283,q=r*rr(1-j,1+j);p.push([x+Math.cos(a)*q,y+Math.sin(a)*q])}g.fillStyle=c;g.beginPath();for(let i=0;i<n;i++){const a=p[i],b=p[(i+1)%n],m=[(a[0]+b[0])/2,(a[1]+b[1])/2];i?g.quadraticCurveTo(a[0],a[1],m[0],m[1]):g.moveTo((p[n-1][0]+a[0])/2,(p[n-1][1]+a[1])/2);if(!i)g.quadraticCurveTo(a[0],a[1],m[0],m[1])}g.closePath();g.fill()};
const splat=(g,x,y,r,c)=>{blob(g,x,y,r*.82,c,26,.2);
 // spikes that thin out as they fly
 for(let i=0;i<34;i++){const a=i/34*6.283+rr(-.1,.1),d=r*(R()<.3?rr(1.3,2.1):rr(.9,1.25)),w=rr(.05,.13),k=r*rr(.012,.05),X=x+Math.cos(a)*d,Y=y+Math.sin(a)*d;poly(g,[[x+Math.cos(a-w)*r*.7,y+Math.sin(a-w)*r*.7],[X-Math.sin(a)*k*.5,Y+Math.cos(a)*k*.5],[X+Math.sin(a)*k*.5,Y-Math.cos(a)*k*.5],[x+Math.cos(a+w)*r*.7,y+Math.sin(a+w)*r*.7]],c);circ(g,X,Y,k,c)}
 for(let i=0;i<70;i++){const a=rr(0,6.3),d=r*(1+2.0*R()*R());circ(g,x+Math.cos(a)*d,y+Math.sin(a)*d,r*rr(.006,.04),c)}
 // wet light on top, and brush hair through it
 g.save();g.globalAlpha=.28;for(let i=0;i<16;i++){const q=rr(-.55,.55)*r,l=rr(.2,.5)*r;line(g,[[x+q-l,y+q*.4+rr(-.4,.4)*r],[x+q+l*.4,y+q*.4+rr(-.4,.4)*r]],i%3?'#ffffff':'#2a0a6a',rr(1,3.5))}g.restore();
 for(let i=0;i<3;i++){const X=x+rr(-.5,.5)*r,w=r*rr(.05,.1),h=r*rr(.7,1.5);g.fillStyle=c;g.beginPath();g.roundRect(X,y,w,h,w/2);g.fill()}};
// crayon: back and forth inside a shape
const hexlight=(g,x,y,r,c)=>glow(g,x,y,r,[[0,c],[.18,c],[1,c.replace(/[\d.]+\)$/,'0)')]]);
