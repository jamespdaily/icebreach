// It is always a lovely evening on Channel One.
full(g,lg(g,0,-40,0,NET,[[0,'#e8641a'],[.25,'#ff9a1f'],[.55,'#ffc52e'],[.85,'#ffe45c'],[1,'#fff6b0']]));
glow(g,1514,470,980,[[0,'rgba(255,252,214,.95)'],[.4,'rgba(255,236,130,.45)'],[1,'rgba(255,210,80,0)']],.6);for(let i=0;i<14;i++)cloud(g,rr(LEFT,RIGHT),rr(120,400),rr(400,900),rr(10,30),pick(['rgba(255,250,200,.20)','rgba(236,110,40,.13)']),22);
// city
row(g,LEFT-20,RIGHT,NET,{w:[26,64],h:[90,240],gap:[0,10],left:[[0,'#e87a2a'],[1,'#ffd05a']],right:[[0,'#c8502a'],[1,'#f0a040']],edge:'rgba(255,240,190,.5)',win:['#fff2b0','#7af0ff'],lit:.2,ws:3.2});
mist(g,340,NET,'rgba(255,190,90,0)','rgba(255,206,110,.45)');
grain0(.08);
// The eye, printed in dots. The game moves it behind the towers' windows to
// follow the pointer, so it has a layer to itself, and what it is printed on
// is behind it.
const EX=1532,EY=248,print=(iris)=>{const E=document.createElement('canvas');E.width=1360;E.height=900;const e=E.getContext('2d');e.scale(2,2);e.fillStyle='#ffd21f';e.fillRect(0,0,680,450);
const M=document.createElement('canvas');M.width=680;M.height=450;const m=M.getContext('2d'),ex=332,ey=214;m.fillStyle='#ececec';m.fillRect(0,0,680,450);glow(m,ex,ey,420,[[.55,'rgba(0,0,0,0)'],[1,'rgba(0,0,0,.35)']]);
if(iris){{const l=m.createRadialGradient(ex,ey,40,ex,ey,206);[[0,'#f0f0f0'],[.45,'#d2d2d2'],[.82,'#8c8c8c'],[.93,'#181818'],[1,'#222222']].forEach(([p,c])=>l.addColorStop(p,c));m.fillStyle=l;m.beginPath();m.arc(ex,ey,206,0,7);m.fill()}
for(let i=0;i<620;i++){const a=rr(0,7),p=rr(54,112),q=rr(130,196),v=Math.floor(rr(20,255));line(m,[[ex+Math.cos(a)*p,ey+Math.sin(a)*p],[ex+Math.cos(a+rr(-.03,.03))*q,ey+Math.sin(a)*q]],'rgba('+v+','+v+','+v+','+rr(.15,.5)+')',rr(1,4))}
{const l=m.createRadialGradient(ex,ey,42,ex,ey,58);l.addColorStop(0,'rgba(0,0,0,1)');l.addColorStop(1,'rgba(0,0,0,0)');m.fillStyle=l;m.beginPath();m.arc(ex,ey,58,0,7);m.fill()}}
m.fillStyle=lg(m,0,0,0,150,[[0,'rgba(0,0,0,.8)'],[.4,'rgba(0,0,0,.35)'],[1,'rgba(0,0,0,0)']]);m.beginPath();m.moveTo(0,0);m.lineTo(680,0);m.lineTo(680,170);m.quadraticCurveTo(340,60,0,180);m.fill();
if(iris){glow(m,ex+66,ey-70,40,[[0,'rgba(255,255,255,1)'],[.6,'rgba(255,255,255,.95)'],[1,'rgba(255,255,255,0)']],.8);glow(m,ex-60,ey+74,20,[[0,'rgba(255,255,255,.7)'],[1,'rgba(255,255,255,0)']]);}
{const d=m.getImageData(0,0,680,450).data,st=4.6;let o=0;for(let y=0;y<452;y+=st*.5,o^=1)for(let x=o?st/2:0;x<680;x+=st){const v=1-d[(Math.min(449,Math.floor(y))*680+Math.min(679,Math.floor(x)))*4]/255,r=Math.sqrt(v)*st*.52,D=Math.hypot(x-ex,y-ey);if(r>.35){e.fillStyle=D<61?'#2a0a4a':D<200?(D<136?'#d01a7a':'#8a1f9a'):D<214?'#2a0a4a':'#c0408a';e.beginPath();e.arc(x,y,r,0,7);e.fill()}}}
return E};
const towers=[[1226,84,176,[[176,300],[310,402]]],[1730,92,106,[[106,268],[278,410]]],[1330,118,62,[[62,214],[222,424]]],[1616,96,60,[[60,186],[194,330],[338,428]]],[1466,132,40,[[40,152],[158,322],[330,440]]]],at=[EX-332,EY-214,680,450];
{const paper=print(false);for(const [x,w,,cuts] of towers)for(const [a,b] of cuts)inside(g,()=>g.rect(x-6,a-2,w+12,b-a+4),()=>{g.fillStyle='#ffd21f';g.fillRect(x-6,a-2,w+12,b-a+4);g.drawImage(paper,...at)})}
layer(1);
const E=print(true);inside(g,()=>g.arc(EX,EY,213,0,7),()=>g.drawImage(E,...at));
layer(2);
const screen=(x,y,w,h,ox,oy,dim)=>{g.save();g.shadowColor='rgba(255,220,80,.95)';g.shadowBlur=34;g.fillStyle='#ffd21f';g.fillRect(x,y,w,h);g.restore();inside(g,()=>g.rect(x,y,w,h),()=>{g.drawImage(E,(x-1200+ox)*2,(y-30+oy)*2,w*2,h*2,x,y,w,h);if(dim){g.fillStyle='rgba(80,10,80,'+dim+')';g.fillRect(x,y,w,h)}g.fillStyle='rgba(120,20,60,.10)';for(let i=0;i<h;i+=3)g.fillRect(x,y+i,w,1.1)})};
const D='#3a1470';
// The walls between them hide where the eye goes from one to the next.
for(const [a,b,y] of [[1310,1332,190],[1416,1462,33],[1594,1620,32],[1708,1734,92]]){g.fillStyle=lg(g,0,y,0,NET,[[0,'#4a1a80'],[1,'#2a0f5a']]);g.fillRect(a,y,b-a,NET-y+20)}
{g.fillStyle='#4a1a80';g.fillRect(1709,-40,6,NET+40);g.fillStyle='#ffe08a';g.fillRect(1711,-40,1.6,NET+40)}
const tower2=([x,w,top,cuts])=>{g.fillStyle=lg(g,x,0,x+w,0,[[0,'#7a2aa0'],[.5,'#3a1470'],[1,'#ff8a6a']]);g.fillRect(x-7,top-12,w+14,NET-top+30);g.fillStyle='#fff0b0';g.fillRect(x-7,top-12,w+14,2.4);g.fillStyle=D;g.fillRect(x+w*.4,top-44,3,34);hexlight(g,x+w*.4+1.5,top-45,11,'rgba(255,70,90,1)');for(const [a,b] of cuts){g.clearRect(x,a,w,b-a);g.fillStyle='rgba(120,20,60,.10)';for(let i=0;i<b-a;i+=3)g.fillRect(x,a+i,w,1.1);g.strokeStyle='#fff0a0';g.lineWidth=1.4;g.strokeRect(x,a,w,b-a)}
 for(let y=cuts[cuts.length-1][1]+10;y<NET-6;y+=8)for(let q=x;q<x+w-5;q+=8)if(R()<.5){g.fillStyle=pick(['#fff0a0','#ffc84a','#7af0ff']);g.fillRect(q,y,4,3.6)}};
towers.forEach(tower2);
const lo=(x0,x1,a,b)=>{for(let x=x0;x<x1;){const w=rr(80,126),h=rr(a,b);g.fillStyle=lg(g,x,0,x+w,0,[[0,'#8a2f9a'],[1,'#4a1a7a']]);g.fillRect(x,NET-h,w,h+20);g.fillStyle='rgba(255,226,150,.8)';g.fillRect(x,NET-h,w,2);if(R()<.5&&h>110)screen(x+9,NET-h+12,w-18,rr(40,62),1050-x+rr(120,420),30-(NET-h)+rr(70,200),.12);for(let y=NET-h+(h>110?84:12);y<NET;y+=9)for(let q=x+8;q<x+w-8;q+=9)if(R()<.34){g.fillStyle=pick(['#ffe08a','#ffb04a','#7af0ff']);g.fillRect(q,y,4,4)}x+=w+rr(4,26)}};
lo(LEFT,1190,100,210);lo(1840,RIGHT,70,150);
{const x=1532,y=492;g.save();g.shadowColor='rgba(255,220,80,.9)';g.shadowBlur=24;g.fillStyle='#24104a';g.beginPath();g.roundRect(x-53,y-38,106,76,6);g.fill();g.restore();g.strokeStyle='#ffd21f';g.lineWidth=4;g.beginPath();g.roundRect(x-53,y-38,106,76,6);g.stroke();logo(g,x,y,56,null,null)}
layer(3);
g.fillStyle=lg(g,0,450,0,NET+20,[[0,'rgba(90,20,110,0)'],[1,'rgba(90,20,110,.6)']]);g.fillRect(LEFT,450,RIGHT-LEFT,120);
