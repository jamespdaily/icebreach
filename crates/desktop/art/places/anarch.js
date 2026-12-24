const bowl=(low,more,sharp)=>t=>low+more*Math.pow(Math.min(1.2,Math.abs(t-.5)*2),sharp);
function sign(x,y,w,h,c,bars){g.save();g.shadowColor=c;g.shadowBlur=22;g.strokeStyle=c;g.lineWidth=3;g.fillStyle='rgba(20,4,40,.75)';g.beginPath();g.roundRect(x,y,w,h,5);g.fill();g.stroke();g.fillStyle=c;for(let i=0;i<bars;i++){const yy=y+10+i*(h-16)/bars,tall=(h-16)/bars;g.fillRect(x+8,yy,w-16,3);if(i%2)g.fillRect(x+w/2-2,yy,4,tall*.7);else{g.fillRect(x+8,yy,3,tall*.6);g.fillRect(x+w-11,yy,3,tall*.6)}}g.restore()}
{seed=11;
// Sunset through smoke, printed like a gig poster.
across(g,NET,1130,lg(g,0,NET,0,1080,[[0,'#ffd06a'],[.08,'#ff8a4a'],[.24,'#ff3f7a'],[.5,'#c026b8'],[1,'#4a1690']]));
glow(g,1370,640,620,[[0,'rgba(255,190,90,.7)'],[.4,'rgba(255,110,60,.25)'],[1,'rgba(255,80,60,0)']],.6);
for(let i=0;i<20;i++)cloud(g,rr(LEFT,RIGHT),rr(570,760),rr(400,900),rr(20,60),pick(['rgba(150,20,150,.20)','rgba(110,20,160,.16)','rgba(255,190,110,.18)']),24);
dots(g,560,860,11,'rgba(150,10,130,.34)',(x,y)=>Math.max(0,.15+.75*(y-560)/300+.25*Math.sin(x/170+y/60)));
grain0(.1);}
layer(1);
{seed=18;
// Slums that lean on each other, some of them burning.
for(let x=LEFT-20;x<RIGHT;){const w=rr(50,120),h=rr(150,300)*(.75+.5*Math.abs(x/1920-.5));g.save();g.translate(x+w/2,960);g.rotate(rr(-.07,.07));tower(g,-w/2,w,-h,40,{left:[[0,'#a5259a'],[1,'#6a1ea0']],right:[[0,'#f0407a'],[1,'#9a2ab0']],win:['#ffb04a'],lit:.07,ws:3.8});
 for(let i=0;i<3;i++){g.fillStyle=pick(['#5a1a90','#d02f86','#28b8c8']);const pw=rr(16,40);g.fillRect(rr(-w/2-10,w/2-20),-h*rr(.3,1)-12,pw,rr(12,26))}g.restore();x+=w*rr(.75,1.15)}
for(const [x,y,h,l,w] of [[330,800,260,.8,36],[1050,790,270,.7,40],[1720,800,280,.6,44]]){glow(g,x,y,110,[[0,'rgba(255,160,60,.9)'],[1,'rgba(255,80,40,0)']])}
mist(g,660,1130,'rgba(220,50,160,0)','rgba(90,24,150,.9)');}
layer(2);
{seed=25;
for(let x=LEFT-30;x<RIGHT;){const w=rr(90,180),t=Math.abs(x/1920-.5)*2,h=rr(80,170)*(.6+.9*t*t);g.save();g.translate(x+w/2,1010);g.rotate(rr(-.035,.035));tower(g,-w/2,w,-h,60,{plain:1,left:[[0,'#4c1280'],[1,'#34106a']],right:[[0,'#8e2090'],[1,'#541a88']],edge:'rgba(255,130,70,.75)',win:['#ffbe55','#ff5f6a','#d8ff3a'],lit:.17,ws:5});
 // shacks and tarpaulins on top
 for(let i=0;i<2;i++){const q=rr(-w/2,w/2-40),sw=rr(30,56),sh=rr(16,34);poly(g,[[q,-h+16],[q,-h-sh],[q+sw,-h-sh+rr(-8,8)],[q+sw,-h+16]],pick(['#3a1070','#7a1c8a','#b82a6c']));line(g,[[q-4,-h-sh],[q+sw+5,-h-sh+3]],'#ff8a4a',2)}g.restore();x+=w*rr(.9,1.35)}}
{seed=32;
// The hijacked billboard.
const X=1150,Y=628,W=430,H=206,I='#1a0428';
g.save();g.translate(X+W/2,Y+H);g.rotate(-.028);g.translate(-W/2,-H);
for(const k of [26,150,280,404]){line(g,[[k,H-8],[k,H+170]],I,8);line(g,[[k,H+10],[k+62,H+170]],I,4)}
g.fillStyle=I;g.fillRect(-10,-10,W+20,H+20);
g.fillStyle=lg(g,0,0,W,H,[[0,'#2a0d78'],[1,'#4a1290']]);g.fillRect(0,0,W,H);
inside(g,()=>g.rect(0,0,W,H),()=>{splat(g,104,100,92,'#ff2f8e');splat(g,366,176,44,'#18d8e8');splat(g,300,20,30,'#ff9a2a')});
logo(g,104,103,176,'#eaff2e','rgba(228,255,46,.4)',5);for(const [x,y,l] of [[84,178,30],[120,184,22],[60,150,16]])line(g,[[x,y],[x,y+l]],'#e4ff2e',3);
tag(g,'DEREZ',204,30,62,'#36f0ff',9,-.03);tag(g,'EVERYTHING',196,122,30,'#ffffff',4.5,.02);
g.strokeStyle='#ff9250';g.lineWidth=2.5;g.strokeRect(-10,-10,W+20,H+20);
for(const k of [40,215,390]){line(g,[[k,-10],[k,-30],[k+14,-36]],I,4);glow(g,k+12,-26,k==215?6:46,[[0,'rgba(255,230,170,.75)'],[1,'rgba(255,190,90,0)']])}
g.restore();
fire(g,1580,632,.6);fire(g,1556,634,.42);fire(g,1534,635,.3);
// A water tower.
{const x=1690,y=700;for(const k of [-34,0,34])line(g,[[x+k,y+70],[x+k*1.25,1010]],I,6);line(g,[[x-36,y+140],[x+40,y+86]],I,3);line(g,[[x+36,y+140],[x-40,y+86]],I,3);g.fillStyle=lg(g,x-50,0,x+50,0,[[0,'#8c1f50'],[.4,'#4a0d48'],[1,'#26063a']]);g.fillRect(x-48,y,96,74);poly(g,[[x-56,y],[x,y-34],[x+56,y]],'#2a0838');line(g,[[x-56,y],[x,y-34]],'#ff9250',2.5);g.fillStyle='#ff9250';g.fillRect(x-48,y+18,96,2);g.fillRect(x-48,y+58,96,2);tag(g,'RUN',x-34,y+22,30,'#42f5ff',5,-.08)}
const neon=(x,y,w,h,c,p)=>{g.save();g.fillStyle='rgba(20,4,40,.8)';g.beginPath();g.roundRect(x,y,w,h,7);g.fill();g.shadowColor=c;g.shadowBlur=20;g.strokeStyle=c;g.lineWidth=2.5;g.stroke();for(const s of p)line(g,s.map(([a,b])=>[x+a*w,y+b*h]),c,4);g.shadowBlur=0;g.globalAlpha=.7;for(const s of p)line(g,s.map(([a,b])=>[x+a*w,y+b*h]),'#fff',1.3);g.restore()};
neon(20,742,46,96,'#42f5ff',[[[.62,.12],[.25,.54],[.5,.54],[.36,.88],[.76,.42],[.5,.42],[.62,.12]]]);
layer(3);
// The roof we live on: brick, a parapet with bites out of it.
const edge=[[LEFT,926],[60,926],[66,934],[262,934],[262,966],[420,966],[428,974],[560,974],[560,994],[1366,994],[1372,962],[1470,962],[1480,954],[1640,954],[1640,924],[1770,924],[1778,930],[RIGHT,930]];
poly(g,[...edge,[RIGHT,1130],[LEFT,1130]],lg(g,0,930,0,1080,[[0,'#4a1470'],[1,'#200a48']]));
g.save();g.beginPath();[...edge,[RIGHT,1130],[LEFT,1130]].forEach(([x,y],i)=>i?g.lineTo(x,y):g.moveTo(x,y));g.clip();let o=0;for(let y=930;y<1130;y+=13,o^=1)for(let x=LEFT+(o?17:0);x<RIGHT;x+=34)if(R()<.72){g.fillStyle=pick(['rgba(150,34,70,.30)','rgba(100,20,80,.30)','rgba(200,60,60,.20)','rgba(20,0,30,.35)']);g.fillRect(x+1,y+1,32,11)}
// posters, pasted over each other
tag(g,'WAKE',1392,984,38,'#e4ff2e',6,-.05);tag(g,'UP',1500,1024,38,'#e4ff2e',6,-.05);
g.restore();
g.strokeStyle='#ff7a42';g.lineWidth=3;g.beginPath();edge.forEach(([x,y],i)=>i?g.lineTo(x,y):g.moveTo(x,y));g.stroke();
// Pirate radio: a dish and a thicket of aerials, tied together with cable.
g.save();g.translate(470,914);g.rotate(-.5);g.fillStyle=lg(g,-46,0,46,0,[[0,'#a02a56'],[1,'#30083c']]);g.beginPath();g.ellipse(0,0,52,20,0,0,7);g.fill();g.strokeStyle='#ff9250';g.lineWidth=2.5;g.stroke();line(g,[[-30,-8],[0,-48],[30,-8]],I,3);glow(g,0,-48,14,[[0,'rgba(66,245,255,1)'],[1,'rgba(66,245,255,0)']]);g.restore();line(g,[[476,922],[486,974]],I,8);line(g,[[486,974],[450,974]],I,5);
for(const [x,y,h,k] of [[290,966,150,5],[322,966,96,3],[1606,954,176,6],[1650,924,92,3],[1590,954,96,2]]){line(g,[[x,y],[x+rr(-5,5),y-h]],I,4.5);for(let i=0;i<k;i++)line(g,[[x-24+i*3,y-h+8+i*13],[x+24-i*3,y-h+5+i*13]],I,3)}
for(const [a,b,c,d,s] of [[290,822,486,920,40],[1606,786,1650,840,30]]){g.strokeStyle=I;g.lineWidth=2.2;g.beginPath();g.moveTo(a,b);g.quadraticCurveTo((a+c)/2,Math.max(b,d)+s,c,d);g.stroke()}
// Bulbs strung over the roof.
for(const [x0,y0,x1,y1,s] of [[486,930,960,950,30],[960,950,1602,808,80]]){const N=22,cy=Math.max(y0,y1)+s,q=t=>[x0+(x1-x0)*t,(1-t)*(1-t)*y0+2*t*(1-t)*cy+t*t*y1];g.strokeStyle=I;g.lineWidth=2;g.beginPath();g.moveTo(x0,y0);for(let i=1;i<=N;i++)g.lineTo(...q(i/N));g.stroke();for(let i=1;i<N;i+=2){const [x,y]=q(i/N);glow(g,x,y+4,12,[[0,'rgba(255,220,140,.95)'],[.25,'rgba(255,170,80,.5)'],[1,'rgba(255,140,60,0)']])}}
// An oil drum, burning.
fire(g,1428,922,.95);g.fillStyle=lg(g,1406,0,1450,0,[[0,'#a8313c'],[.5,'#4a0d3a'],[1,'#200428']]);g.fillRect(1407,918,42,46);g.fillStyle='rgba(0,0,0,.4)';g.fillRect(1407,932,42,3);g.fillRect(1407,948,42,3);g.fillStyle='#ffb84a';for(let i=0;i<4;i++)g.fillRect(1412+i*9,938,4,5);}
