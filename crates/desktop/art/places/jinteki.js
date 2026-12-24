function ridge(g,y,amp,f,p,c0,c1,b){g.fillStyle=lg(g,0,y-amp*1.6,0,b,[[0,c0],[1,c1]]);g.beginPath();g.moveTo(LEFT-5,b);for(let x=LEFT-5;x<=RIGHT+5;x+=6){const v=Math.sin(x*f+p)*.55+Math.sin(x*f*2.3+p*2)*.28+Math.abs(Math.sin(x*f*4.7+p))*.2;g.lineTo(x,y-amp*v)}g.lineTo(RIGHT+5,b);g.fill()}
// one cloud of leaves on the great tree
function pad(g,x,y,w,h){for(const [dy,c,n,s] of [[h*.28,'#5a0a26',26,1],[0,'#a3142f',34,.95],[-h*.2,'#dd2f3d',30,.8],[-h*.36,'#ff6a55',20,.58],[-h*.46,'#ffb08a',9,.4]]){g.fillStyle=c;for(let i=0;i<n;i++){const t=rr(-1,1),k=Math.sqrt(1-t*t);g.beginPath();g.ellipse(x+t*w*.5*s,y+dy+rr(-.32,.18)*h*k,rr(.05,.11)*w,rr(.10,.19)*h,rr(-.3,.3),0,7);g.fill()}}}
function limb(g,p,w0,w1,c){const [a,b,d,e]=p,N=160;for(let i=0;i<=N;i++){const t=i/N,u=1-t,x=u*u*u*a[0]+3*u*u*t*b[0]+3*u*t*t*d[0]+t*t*t*e[0],y=u*u*u*a[1]+3*u*u*t*b[1]+3*u*t*t*d[1]+t*t*t*e[1],w=w0+(w1-w0)*t;g.fillStyle=c[0];g.beginPath();g.arc(x,y,w,0,7);g.fill()}
 for(let i=0;i<=N;i++){const t=i/N,u=1-t,x=u*u*u*a[0]+3*u*u*t*b[0]+3*u*t*t*d[0]+t*t*t*e[0],y=u*u*u*a[1]+3*u*u*t*b[1]+3*u*t*t*d[1]+t*t*t*e[1],w=w0+(w1-w0)*t;g.fillStyle=c[1];g.beginPath();g.arc(x+w*.34,y-w*.1,w*.5,0,7);g.fill()}}
function mast(g,c,c2){const x=1712;g.fillStyle=c;g.beginPath();g.moveTo(x-20,NET);g.quadraticCurveTo(x-5,420,x-4,-40);g.lineTo(x+4,-40);g.quadraticCurveTo(x+5,420,x+20,NET);g.fill();g.fillStyle=c2;g.fillRect(x+1,-40,1.6,560)}
// Towers grown rather than built: seed pods of glass, with something in them.
const pod=function(g,cx,base,w,tiers,th,o){const h=tiers*th*1.22,q=t=>w*.62*Math.pow(Math.sin(Math.PI*Math.min(1,.2+.8*t)),.8)*(1-.35*t);g.beginPath();g.moveTo(cx-q(0),base);for(let i=0;i<=30;i++)g.lineTo(cx-q(i/30),base-h*i/30);g.lineTo(cx,base-h*1.16);for(let i=30;i>=0;i--)g.lineTo(cx+q(i/30),base-h*i/30);g.closePath();g.fillStyle=lg(g,cx-w*.6,0,cx+w*.6,0,[[0,o.dark],[.5,o.mid],[1,o.lit]]);g.fill();
 g.save();g.clip();for(let y=base-6;y>base-h;y-=9){for(let x=cx-w*.55;x<cx+w*.55;x+=8)if(R()<o.on*.8){const v=R()<.4;g.fillStyle=v?'#a8ffb8':pick(o.win);g.globalAlpha=rr(.4,.95);g.beginPath();g.ellipse(x,y,2.4,3.4,0,0,7);g.fill()}g.globalAlpha=1}
 g.strokeStyle=o.edge;g.lineWidth=1.3;for(const k of [-.55,0,.55]){g.beginPath();for(let i=0;i<=30;i++){const x=cx+k*q(i/30),y=base-h*i/30;i?g.lineTo(x,y):g.moveTo(x,y)}g.lineTo(cx,base-h*1.16);g.stroke()}g.restore();g.strokeStyle=o.edge;g.lineWidth=1.5;g.beginPath();g.moveTo(cx+q(0),base);for(let i=0;i<=30;i++)g.lineTo(cx+q(i/30),base-h*i/30);g.lineTo(cx,base-h*1.16);g.stroke()};
across(g,-40,NET+30,lg(g,0,0,0,NET+20,[[0,'#a01648'],[.3,'#e23a5c'],[.6,'#ff7f7a'],[.85,'#ffc09a'],[1,'#fff0cc']]));
// A garden city under the moon.
const mx=1540,my=232,mr=196;glow(g,mx,my,640,[[0,'rgba(255,214,190,.8)'],[.3,'rgba(255,170,150,.42)'],[1,'rgba(255,120,110,0)']]);
g.fillStyle=lg(g,0,my-mr,0,my+mr,[[0,'#fff6ea'],[1,'#ffc9ae']]);g.beginPath();g.arc(mx,my,mr,0,7);g.fill();
g.save();g.beginPath();g.arc(mx,my,mr,0,7);g.clip();for(let i=0;i<16;i++){g.fillStyle='rgba(240,150,130,'+rr(.08,.2)+')';g.beginPath();g.ellipse(mx+rr(-150,150),my+rr(-150,150),rr(12,56),rr(8,36),rr(0,3),0,7);g.fill()}g.restore();
g.strokeStyle='#3a0820';g.lineWidth=16;g.beginPath();g.arc(mx,my,mr+8,0,7);g.stroke();g.strokeStyle='#f0b93a';g.lineWidth=5;g.beginPath();g.arc(mx,my,mr+10,0,7);g.stroke();
for(let i=0;i<16;i++)cloud(g,rr(LEFT,RIGHT),rr(90,400),rr(400,900),rr(12,36),pick(['rgba(255,190,170,.13)','rgba(190,20,70,.16)','rgba(255,140,120,.13)']),22);
ridge(g,400,66,.0042,1.1,'#a92a48','#ff9d7c',NET);mist(g,340,NET,'rgba(255,170,140,0)','rgba(255,190,150,.5)');
ridge(g,452,58,.0061,4.0,'#7d1839','#e2604f',NET);mist(g,400,NET,'rgba(255,150,120,0)','rgba(255,190,150,.5)');
grain0(.08);
layer(1);
const far={dark:'#8c1f3f',mid:'#b13a4c',lit:'#e2735f',roof:'#6d1433',roof2:'#a33046',edge:'rgba(255,214,170,.6)',on:.25,win:['#ffe3b0']};
for(const [x,w,t,h] of [[60,44,6,27],[262,34,5,22],[480,40,5,25],[668,30,4,21],[868,46,6,27],[1062,36,5,24],[1176,48,7,29],[1330,42,6,27],[1880,46,7,29],[2040,38,6,25],[2200,46,7,28],[-60,40,6,25],[-190,46,6,29],[-310,36,5,24]])pod(g,x,NET,w,t,h,far);
mist(g,410,NET,'rgba(255,160,130,0)','rgba(255,205,160,.62)');
// domes where the clones are grown
for(const [x,r] of [[1130,64],[1662,78],[420,50]]){g.fillStyle='rgba(120,20,50,.75)';g.beginPath();g.arc(x,NET,r,Math.PI,0);g.fill();glow(g,x,NET-10,r*.95,[[0,'rgba(170,255,190,.7)'],[.6,'rgba(110,220,150,.25)'],[1,'rgba(110,220,150,0)']],.8);g.strokeStyle='rgba(255,226,190,.7)';g.lineWidth=1.3;for(const k of [1,.66,.3]){g.beginPath();g.ellipse(x,NET,r*k,r,0,Math.PI,0);g.stroke()}for(const k of [.35,.68]){g.beginPath();g.moveTo(x-r*Math.sqrt(1-k*k),NET-r*k);g.lineTo(x+r*Math.sqrt(1-k*k),NET-r*k);g.stroke()}}
layer(2);
const near={dark:'#5a0c38',mid:'#8c1a44',lit:'#d8485a',roof:'#1c0419',roof2:'#5e1230',edge:'rgba(255,196,120,.95)',on:.42,win:['#ffd98a','#ffedc4','#ff9c6a']};
for(const [x,w,t,h] of [[10,70,4,28],[176,58,3,24],[640,62,3,22],[846,72,4,25],[1010,54,3,22],[1250,66,5,27],[1800,84,6,33],[2010,60,4,25],[2160,74,5,28],[-110,64,4,26],[-270,78,5,30]])pod(g,x,NET+4,w,t,h,near);
g.save();g.translate(145,0);
// the great tree, Jinteki's own mark grown to the size of a tower
const T=['#3a0a22','#b9564c'];{const P=(y,s)=>{const t=(y-318)/(NET+6-318);return 1404-8*t+s*Math.sin((y-318)*.0405+.5)*(13+24*t)};for(const s of [-1,1]){for(let y=318;y<=NET+6;y+=1.5){const t=(y-318)/236,z=Math.cos((y-318)*.0405+.5)*s;if(z>0)continue;g.fillStyle='#4a0d28';g.beginPath();g.arc(P(y,s),y,6+6*t,0,7);g.fill()}}
for(let y=326;y<NET;y+=11){const a=P(y,-1),b=P(y,1);if(Math.abs(a-b)>14){line(g,[[a,y],[b,y]],'#ffc9ae',4);line(g,[[a,y],[(a+b)/2,y]],'#9dffb4',4)}}
for(const s of [-1,1])for(let y=318;y<=NET+6;y+=1.5){const t=(y-318)/236,z=Math.cos((y-318)*.0405+.5)*s;if(z<=0)continue;g.fillStyle='#3a0a22';g.beginPath();g.arc(P(y,s),y,7+7*t,0,7);g.fill();g.fillStyle='#d9705c';g.beginPath();g.arc(P(y,s)+2.6,y,3+3*t,0,7);g.fill()}}limb(g,[[1390,440],[1330,400],[1290,392],[1250,350]],12,5,T);limb(g,[[1414,400],[1480,380],[1500,340],[1548,318]],12,5,T);limb(g,[[1404,330],[1390,270],[1350,240],[1330,214]],11,4,T);limb(g,[[1408,330],[1440,280],[1450,240],[1462,206]],10,4,T);
for(const s of [-1,1])limb(g,[[1392,NET-20],[1392+s*30,NET-6],[1392+s*60,NET-4],[1392+s*96,NET+6]],13,4,T);
pad(g,1244,338,170,62);pad(g,1556,304,184,66);pad(g,1322,214,176,64);pad(g,1474,196,190,70);pad(g,1398,136,170,62);
for(let i=0;i<40;i++){const x=rr(1230,1570),y=rr(130,340);glow(g,x,y,rr(3,8),[[0,'rgba(255,240,190,.8)'],[1,'rgba(255,190,120,0)']])}
g.restore();
mast(g,'#7a1238','#ffe0b0');
layer(3);
for(let i=0;i<24;i++)pad(g,rr(LEFT,RIGHT),NET-rr(2,16),rr(50,110),rr(22,36));
{const x=1424,y=NET-44;g.save();g.translate(x,y);g.scale(.8,.8);g.translate(-x,-y);glow(g,x,y,110,[[0,'rgba(255,240,190,.7)'],[1,'rgba(255,220,150,0)']]);circ(g,x,y,58,'#5a0c38');circ(g,x,y,54,'#f0b93a');circ(g,x,y,48,'#fff4dc');logo(g,x,y,84,null,null);pad(g,x-46,NET+2,80,30);pad(g,x+50,NET+4,84,28);g.restore()}
