// The head office, and the Beanstalk it built. Morning, and all of it is theirs.
full(g,lg(g,0,-40,0,NET,[[0,'#0c7a68'],[.3,'#2fb07c'],[.6,'#a4dc7c'],[.84,'#ffe68a'],[1,'#fff8cc']]));
glow(g,1530,470,900,[[0,'rgba(255,252,214,.95)'],[.35,'rgba(255,238,150,.5)'],[1,'rgba(255,230,120,0)']],.62);
for(let i=0;i<16;i++)cloud(g,rr(LEFT,RIGHT),rr(60,340),rr(400,900),rr(10,32),pick(['rgba(240,255,210,.20)','rgba(10,110,96,.12)','rgba(255,246,190,.20)']),22);
row(g,LEFT-20,RIGHT,NET,{w:[24,58],h:[90,230],gap:[0,14],left:[[0,'#6cc48c'],[1,'#d8ec9c']],right:[[0,'#8cd696'],[1,'#f4f6b0']],lit:0,plain:1});
mist(g,320,NET,'rgba(255,250,190,0)','rgba(255,248,196,.6)');grain0(.09);
layer(1);
row(g,LEFT-20,1370,NET,{w:[44,96],h:[80,200],gap:[4,24],left:[[0,'#1f8a74'],[1,'#5cc08a']],right:[[0,'#38a880'],[1,'#a8dc90']],edge:'rgba(255,250,190,.7)',win:['#fff6b8','#ffffff'],lit:.22,ws:3.6});
row(g,1760,RIGHT,NET,{w:[44,96],h:[80,190],gap:[4,24],left:[[0,'#1f8a74'],[1,'#5cc08a']],right:[[0,'#38a880'],[1,'#a8dc90']],edge:'rgba(255,250,190,.7)',win:['#fff6b8','#ffffff'],lit:.22,ws:3.6});
mist(g,440,NET,'rgba(255,244,170,0)','rgba(255,246,180,.55)');
layer(2);
// The Beanstalk
{const x=1712,H=y=>7+60*Math.pow(Math.max(0,(y-180)/(NET-180)),3.2),L=[],Q=[];for(let y=-40;y<=NET+10;y+=8){L.push([x-H(y),y]);Q.unshift([x+H(y),y])}
glow(g,x,240,150,[[0,'rgba(255,252,210,.7)'],[1,'rgba(255,246,170,0)']],3);poly(g,[...L,...Q],lg(g,x-40,0,x+40,0,[[0,'#0c5a52'],[.5,'#1c8a70'],[1,'#e8d878']]));
for(const s of [-.5,0,.5])line(g,L.map(([a,y])=>[x+s*2*H(y)*.8,y]),s?'rgba(255,240,160,.55)':'#fffbe0',s?1.4:3.6);
for(const s of [-1,1])for(const k of [1,1.7])line(g,Array.from({length:26},(_,i)=>{const t=i/25;return[x+s*(7+k*78*Math.pow(t,2.4)),200+t*(NET-190)]}),'#0c5a52',2.6)}
// Head office. Wider at the top than at the bottom, and one shade darker than everything it looks down on.
{const C=1530,T=-20,wt=172,wb=112,X=(s,y)=>C+s*(wt+(wb-wt)*(y-T)/(NET-T)),P=(a,b,y0,y1)=>[[X(a,y0),y0],[X(b,y0),y0],[X(b,y1),y1],[X(a,y1),y1]];
g.save();g.shadowColor='rgba(6,70,60,.55)';g.shadowBlur=60;poly(g,P(-1,1,T,NET+10),'#07423f');g.restore();
poly(g,P(-1,.42,T,NET+10),lg(g,0,T,0,NET,[[0,'#07423f'],[1,'#137060']]));poly(g,P(.42,1,T,NET+10),lg(g,0,T,0,NET,[[0,'#1c8068'],[1,'#c8d47c']]));
for(let y=T+20;y<NET;y+=17){if(y>62&&y<292)continue;for(let i=0;i<17;i++){const a=-1+.05+i*.083;if(R()<.62)poly(g,P(a,a+.058,y,y+9),pick(['#ffe48a','#fff6c4','#ffd060']))}for(let i=0;i<7;i++){const a=.46+i*.075;poly(g,P(a,a+.052,y,y+9),R()<.5?'#fff8c8':'rgba(6,70,62,.5)')}}
poly(g,P(-1.03,1.03,58,64),'#ffd860');poly(g,P(-1.03,1.03,290,296),'#ffd860');
line(g,[[X(.42,T),T],[X(.42,NET),NET]],'#fff0a0',2.6);line(g,[[X(1,T),T],[X(1,NET),NET]],'#fffbd8',2.4);
glow(g,X(-.29,178),178,150,[[0,'rgba(255,240,160,.5)'],[1,'rgba(255,230,130,0)']]);logo(g,X(-.29,178),178,168,null,'rgba(255,240,170,.8)',8)}
layer(3);
row(g,LEFT-30,1430,NET+4,{w:[60,130],h:[26,84],gap:[6,40],left:[[0,'#0c5a54'],[1,'#177a66']],right:[[0,'#178068'],[1,'#48b080']],edge:'rgba(255,240,150,.8)',win:['#ffe68a','#fff8c8'],lit:.3,ws:3.6});
row(g,1620,RIGHT,NET+4,{w:[60,130],h:[26,74],gap:[6,40],left:[[0,'#0c5a54'],[1,'#177a66']],right:[[0,'#178068'],[1,'#48b080']],edge:'rgba(255,240,150,.8)',win:['#ffe68a','#fff8c8'],lit:.3,ws:3.6});
