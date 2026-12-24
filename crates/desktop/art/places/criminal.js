// The harbour at night. Everything above the waterline is painted twice: once as
// it is, and once upside down in the water, broken by ripples.
const SH=858,water=1130-SH;
let sheet,h;
const paint=()=>{sheet=document.createElement('canvas');sheet.width=(RIGHT-LEFT)*2;sheet.height=1100;h=sheet.getContext('2d');h.scale(2,2);h.translate(-LEFT,-340)};
const lay=(tint)=>{const wide=RIGHT-LEFT;g.drawImage(sheet,0,(NET-340)*2,wide*2,(SH-NET)*2,LEFT,NET,wide,SH-NET);
 if(tint){g.fillStyle='#0a1048';g.fillRect(LEFT,SH,wide,water)}
 for(let y=0;y<water;y+=2){const q=Math.min(1,y/(1080-SH)),from=(SH-340)*2-y*2.5-4,dx=Math.sin(y*.55+Math.sin(y*.13)*3)*(1.5+q*9);if(from<0)break;g.globalAlpha=.82-.45*q;g.drawImage(sheet,0,from,wide*2,3,LEFT+dx-12,SH+y,wide+24,2.4)}g.globalAlpha=1};
paint();
h.fillStyle=lg(h,0,NET,0,SH,[[0,'#e8fffb'],[.05,'#66e4f4'],[.24,'#22a0ee'],[.6,'#2a5ae0'],[1,'#5a48d8']]);h.fillRect(LEFT,NET,RIGHT-LEFT,SH-NET);
for(let i=0;i<12;i++)cloud(h,rr(LEFT,RIGHT),rr(596,720),rr(400,900),rr(14,40),pick(['rgba(150,240,255,.13)','rgba(10,20,90,.24)']),22);
h.save();h.globalCompositeOperation='lighter';for(const [x,a,b] of [[250,-.5,.10],[1500,-.35,.09],[1690,.28,.10],[560,.35,.07]]){const L=360;poly(h,[[x,SH],[x+Math.sin(a-b)*L,SH-L],[x+Math.sin(a+b)*L,SH-L]],lg(h,0,SH,0,SH-L*.85,[[0,'rgba(120,225,255,.42)'],[1,'rgba(120,225,255,0)']]))}h.restore();
row(h,LEFT-20,RIGHT,SH,{w:[34,86],h:[90,210],gap:[0,30],shape:t=>.7+.7*Math.pow(Math.abs(t-.5)*2,2),left:[[0,'#1f4fae'],[1,'#2b61c0']],right:[[0,'#2f78d0'],[1,'#4a8fdc']],win:['#c8f6ff'],lit:.1,ws:3.4});
mist(h,680,SH,'rgba(60,150,230,0)','rgba(90,190,240,.4)');
{const X=1610,Y=690;glow(h,X,Y,330,[[0,'rgba(190,236,255,.75)'],[.4,'rgba(110,190,240,.28)'],[1,'rgba(90,170,240,0)']]);h.fillStyle=lg(h,0,Y-112,0,Y+112,[[0,'#f2fdff'],[1,'#9fd0ea']]);h.beginPath();h.arc(X,Y,112,0,7);h.fill();for(let i=0;i<14;i++){h.fillStyle='rgba(80,140,190,'+rr(.08,.2)+')';h.beginPath();h.ellipse(X+rr(-70,70),Y+rr(-70,70),rr(8,32),rr(6,20),rr(0,3),0,7);h.fill()}for(let i=0;i<5;i++)cloud(h,X+rr(-80,80),rr(650,770),rr(260,460),rr(10,22),'rgba(16,44,104,.42)',20)}
lay(true);
g.fillStyle=lg(g,0,SH,0,1080,[[0,'rgba(8,14,66,.05)'],[1,'rgba(10,14,90,.6)']]);g.fillRect(LEFT,SH,RIGHT-LEFT,water);
layer(1);
paint();
// the bridge
h.strokeStyle='#0a1a52';h.lineWidth=5;h.beginPath();h.moveTo(420,822);h.lineTo(1500,822);h.stroke();for(const x of [700,1220]){h.fillStyle='#0a1a52';h.fillRect(x-9,690,6,170);h.fillRect(x+5,690,6,170);for(const y of [700,744,788])h.fillRect(x-9,y,20,5);glow(h,x+1,688,16,[[0,'rgba(255,110,140,1)'],[1,'rgba(255,60,120,0)']])}
h.lineWidth=2;const cab=(x0,y0,x1,y1,s)=>{const f=t=>[(x0+(x1-x0)*t),y0+(y1-y0)*t+s*4*t*(1-t)];h.beginPath();h.moveTo(x0,y0);for(let i=1;i<=40;i++){const [x,y]=f(i/40);h.lineTo(x,y)}h.stroke();for(let i=1;i<40;i+=1){const [x,y]=f(i/40);h.globalAlpha=.6;h.fillStyle='#0a1a52';h.fillRect(x,y,1,820-y);h.globalAlpha=1;if(i%2)glow(h,x,y,5,[[0,'rgba(210,250,255,1)'],[1,'rgba(120,220,255,0)']])}};cab(700,694,1220,694,104);cab(420,816,700,694,14);cab(1220,694,1500,816,14);
for(let i=0;i<70;i++){const x=rr(430,1490);h.fillStyle=pick(['#fff2c8','#ff6a7e']);h.fillRect(x,817,rr(3,8),2.4)}
lay();
layer(2);
paint();
row(h,LEFT-30,470,SH+6,{w:[74,120],h:[90,205],gap:[4,20],left:[[0,'#0b1650'],[1,'#16246c']],right:[[0,'#1d3b94'],[1,'#2a53b4']],edge:'rgba(110,235,255,.85)',win:['#8af4ff','#ffd27a','#ff77b6'],lit:.34,ws:4.4,beacon:'rgba(255,90,130,.95)'});
row(h,1440,RIGHT,SH+6,{w:[74,120],h:[100,215],gap:[4,20],left:[[0,'#0b1650'],[1,'#16246c']],right:[[0,'#1d3b94'],[1,'#2a53b4']],edge:'rgba(110,235,255,.85)',win:['#8af4ff','#ffd27a','#ff77b6'],lit:.34,ws:4.4,beacon:'rgba(255,90,130,.95)'});
{const T=(x,w,t,c)=>{h.fillStyle=lg(h,x,0,x+w,0,[[0,'#101c66'],[.6,'#0b1450'],[1,'#22409c']]);h.fillRect(x,t,w,SH-t);for(let y=t+14;y<SH-6;y+=10)for(let q=x+12;q<x+w-14;q+=10)if(R()<.32){h.fillStyle=pick(['#ffd98a','#9fe6ff','#ff8ac0']);h.globalAlpha=rr(.5,1);h.fillRect(q,y,5,5)}h.globalAlpha=1;h.save();h.shadowColor=c;h.shadowBlur=24;for(const q of [x,x+w])line(h,[[q,SH],[q,t]],c,3.4);line(h,[[x,t],[x+w,t]],c,3.4);h.restore();line(h,[[x,SH],[x,t],[x+w,t],[x+w,SH]],'rgba(255,255,255,.7)',1)};
T(1340,190,588,'#ff4fb0');T(1540,96,650,'#ffa53a');
h.fillStyle='#0a1048';h.fillRect(1352,604,166,142);h.save();h.shadowColor='#36e6ff';h.shadowBlur=22;h.strokeStyle='#36e6ff';h.lineWidth=3;h.strokeRect(1352,604,166,142);h.restore();logo(h,1435,675,112,'#5cf0ff','rgba(80,220,255,1)',20)}
lay();
layer(3);
// Light on the water.
g.save();g.globalCompositeOperation='lighter';for(let i=0;i<170;i++){const y=SH+Math.pow(R(),1.4)*210,l=rr(10,70)*(1+(y-SH)/160);g.strokeStyle='rgba('+pick(['120,230,255','255,120,190','190,240,255'])+','+rr(.05,.32)+')';g.lineWidth=rr(.8,2);const x=rr(LEFT,RIGHT);g.beginPath();g.moveTo(x,y);g.lineTo(x+l,y);g.stroke()}
glow(g,960,SH,1200,[[0,'rgba(120,220,255,.35)'],[1,'rgba(120,220,255,0)']],.012);g.restore();
