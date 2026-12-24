// The glasshouse on the hill, at the hour when it stops being glass.
across(g,NET,1130,lg(g,0,NET,0,1080,[[0,'#fffbd0'],[.07,'#e8fa7a'],[.2,'#8cec7a'],[.38,'#2cc890'],[.6,'#0f8a92'],[1,'#0a5a78']]));
for(let i=0;i<14;i++)cloud(g,rr(LEFT,RIGHT),rr(570,700),rr(400,900),rr(14,40),pick(['rgba(200,255,220,.12)','rgba(20,150,130,.16)']),22);
grain0(.09);
layer(1);
const pal=[['#167a80','#0e5a68'],['#2470a0','#174f80'],['#4a5aa8','#34408a'],['#1a9478','#10705f'],['#7a4c9c','#553680'],['#c8587a','#94406c']],hill=(top,s0,dim,lit)=>{for(let q=0;q<12;q++)for(let x=LEFT;x<RIGHT;){const w=rr(34,66)*s0,h=rr(26,44)*s0,y=top(x)+q*26*s0+rr(-6,6),[a,b]=pick(pal);g.fillStyle=a;g.fillRect(x,y,w*.72,h+60);g.fillStyle=b;g.fillRect(x+w*.72,y,w*.28,h+60);g.fillStyle='rgba(150,255,210,.28)';g.fillRect(x,y,w,1.6);for(let i=0;i<Math.floor(w*.7/(12*s0));i++)if(R()<lit){const c=pick(['#ffd98a','#fff0c0','#ffb070','#a8ffd0']);g.fillStyle=c;g.fillRect(x+(5+i*12)*s0,y+9*s0,6*s0,8*s0)}
 if(R()<.26){for(const [c,n,z] of [['#1c8a5c',8,8],['#8cf07a',5,4]]){g.fillStyle=c;for(let i=0;i<n;i++){g.beginPath();g.arc(x+rr(2,w),y+rr(-8,2),rr(2,z)*s0,0,7);g.fill()}}}x+=w*rr(.86,1.1)}across(g,NET+100,1130,dim)};
hill(x=>880-170*Math.pow(Math.abs(x/1920-.4)*2,1.5)-60*Math.exp(-Math.pow((x-1370)/260,2)),.58,lg(g,0,700,0,960,[[0,'rgba(120,240,170,.28)'],[1,'rgba(30,150,140,.4)']]),.42);
layer(2);
hill(x=>948-200*Math.pow(Math.abs(x/1920-.45)*2,2.6)-46*Math.exp(-Math.pow((x-1370)/230,2)),1,lg(g,0,760,0,1010,[[0,'rgba(10,80,100,0)'],[1,'rgba(6,50,80,.7)']]),.46);
// The dome
const C=1370,B=896,rad=214;glow(g,C,B-90,430,[[0,'rgba(170,255,190,.62)'],[.45,'rgba(90,240,170,.2)'],[1,'rgba(90,240,170,0)']]);
g.save();g.beginPath();g.arc(C,B,rad,Math.PI,0);g.closePath();g.fillStyle=lg(g,0,B-rad,0,B,[[0,'rgba(20,150,110,.95)'],[.55,'rgba(110,236,110,.97)'],[1,'#f0ffd0']]);g.fill();g.clip();
for(let i=0;i<46;i++){const x=C+rr(-204,204),h=rr(30,140)*(1-Math.pow((x-C)/236,2));g.strokeStyle=pick(['#04483c','#075c44','#0a7450']);g.lineWidth=rr(1.6,4);g.beginPath();g.moveTo(x,B);const a=rr(-22,22);g.quadraticCurveTo(x,B-h*.6,x+a,B-h);g.stroke();g.fillStyle=g.strokeStyle;for(let k=0;k<6;k++){g.beginPath();g.ellipse(x+a*rr(.4,1.1)+rr(-9,9),B-h*rr(.55,1.02),rr(4,11),rr(2,4),rr(-1,1),0,7);g.fill()}}g.restore();
const N=6,pt=(i,j)=>{const la=i/N*Math.PI/2,n=9,lo=((j+(i%2)*.5)/n-.5)*Math.PI,k=Math.max(-1.571,Math.min(1.571,lo));return[C+Math.cos(la)*Math.sin(k)*rad,B-Math.sin(la)*rad]};
const pane=(t,free)=>{const cx=(t[0][0]+t[1][0]+t[2][0])/3,cy=(t[0][1]+t[1][1]+t[2][1])/3;let q=t;if(free){const f=rr(.15,1),dx=(cx-C)*.75*f+rr(-14,30),dy=-f*rr(40,150)-10,a=rr(-1,1)*f,s=1-.35*f,c=Math.cos(a)*s,d=Math.sin(a)*s;q=t.map(([x,y])=>[cx+dx+(x-cx)*c-(y-cy)*d,cy+dy+(x-cx)*d+(y-cy)*c]);glow(g,cx+dx,cy+dy,34,[[0,'rgba(190,255,200,.45)'],[1,'rgba(190,255,200,0)']])}
 const v=rr(0,1);poly(g,q,free?'rgba('+pick(['200,255,190','130,250,230','255,214,240'])+','+(.35+.5*v)+')':'rgba(225,255,225,'+(.04+.26*v*v)+')');line(g,[...q,q[0]],free?'rgba(245,255,240,.95)':'rgba(220,255,225,.8)',free?1.5:1.7)};
const loose=[];for(let i=0;i<N;i++)for(let j=0;j<9;j++){const o=i%2,a=pt(i,j),b=pt(i,j+1),c=pt(i+1,j+(o?1:0)),d=pt(i+1,j+1+(o?1:0));for(const t of [[a,b,c],[b,c,d]]){const ar=Math.abs((t[1][0]-t[0][0])*(t[2][1]-t[0][1])-(t[2][0]-t[0][0])*(t[1][1]-t[0][1]));if(ar<60)continue;const up=i/N;(up>.32&&R()<up*.85)?loose.push(t):pane(t,0)}}for(const t of loose){pane(t,1);if(R()<.7)pane(t,1)}
for(let i=0;i<90;i++){const f=Math.pow(R(),1.5);glow(g,C+rr(-1,1)*(90+160*f),B-rad*.9-f*170,rr(2,5),[[0,'rgba(240,255,220,1)'],[1,'rgba(180,255,190,0)']])}
poly(g,[[C-236,B-3],[C+236,B-3],[C+214,B+92],[C-214,B+92]],lg(g,0,B,0,B+92,[[0,'#0a5058'],[1,'#06304a']]));line(g,[[C-236,B-3],[C+236,B-3]],'#f0ffd0',4);logo(g,C,B+45,76,'#d8ff5a','rgba(210,255,110,.8)',10);
layer(3);
const edge=Array.from({length:90},(_,i)=>{const x=LEFT+i*(RIGHT-LEFT)/89;return[x,1036-50*Math.pow(Math.abs(x/1920-.5)*2,2.2)]});poly(g,[...edge,[RIGHT,1130],[LEFT,1130]],lg(g,0,930,0,1080,[[0,'#0a4a5e'],[1,'#062c48']]));line(g,edge,'rgba(170,255,190,.75)',2);
const leaf=(x,y,k)=>{for(let i=0;i<13;i++){const a=-Math.PI/2+rr(-1.25,1.25),l=rr(24,56)*k;g.strokeStyle=pick(['#0a5a50','#128060','#3cc070']);g.lineWidth=5*k;g.lineCap='round';g.beginPath();g.moveTo(x,y);g.quadraticCurveTo(x+Math.cos(a)*l*.5,y+Math.sin(a)*l*1.1,x+Math.cos(a)*l,y+Math.sin(a)*l*.7);g.stroke()}};
for(const [x,y,k] of [[300,1026,1.2],[20,996,1.8],[1610,1022,1.2],[1890,998,1.8],[-200,980,1.7],[2100,985,1.6]])leaf(x,y,k);
