// The works. Every bay is the same, apart from the one that is open.
full(g,lg(g,0,-40,0,NET,[[0,'#6a5ae0'],[.3,'#a08cf4'],[.62,'#dccaff'],[1,'#fff6ff']]));
glow(g,1000,NET,1100,[[0,'rgba(255,255,255,.8)'],[1,'rgba(230,214,255,0)']],.55);
for(let i=0;i<16;i++)cloud(g,rr(LEFT,RIGHT),rr(60,400),rr(400,900),rr(12,34),pick(['rgba(255,255,255,.18)','rgba(110,90,220,.10)']),22);
const block=(x,w,top,sw,sh,c,bay,bw,bh,skip)=>{const [a,b,d,e]=c;poly(g,[[x+w,top],[x+w+sw,top+sh],[x+w+sw,NET+20],[x+w,NET+20]],lg(g,0,top,0,NET,[[0,d],[1,e]]));g.fillStyle=lg(g,0,top,0,NET,[[0,a],[1,b]]);g.fillRect(x,top,w,NET-top+20);g.fillStyle='rgba(255,255,255,.9)';g.fillRect(x,top,w,2);line(g,[[x+w,top],[x+w+sw,top+sh]],'rgba(255,255,255,.7)',1.6);
 const nx=Math.floor((w-bw*.5)/bw),ox=x+(w-nx*bw)/2;for(let y=top+skip;y<NET+4;y+=bh)for(let i=0;i<nx;i++){const q=ox+i*bw+bw*.12,z=bw*.76,hh=bh*.76,k=R()<.12;g.fillStyle=k?bay[2]:lg(g,0,y,0,y+hh,[[0,bay[0]],[1,bay[1]]]);g.beginPath();g.roundRect(q,y,z,hh,[z/2,z/2,1,1]);g.fill()}
 for(let y=top+skip;y<NET+20;y+=bh)for(let i=0;i<Math.floor(sw/(bw*.8));i++){const q=x+w+bw*.2+i*bw*.8,o=sh*(q-x-w)/sw*(1-(y-top)/(NET-top+40));poly(g,[[q,y+o],[q+bw*.5,y+o+1],[q+bw*.5,y+o+bh*.74],[q,y+o+bh*.74]],bay[3])}};
// as far as anyone can see
for(let x=LEFT;x<RIGHT;x+=132)block(x,86,330-40*((x/132*7|0)%3),22,12,['#c0b0f8','#efe6ff','#a898ee','#dccfff'],['#ffffff','#ffffff','#cabcf8','rgba(255,255,255,.3)'],14,21,14);
mist(g,300,NET,'rgba(250,244,255,0)','rgba(255,250,255,.6)');grain0(.07);
layer(1);
for(let x=LEFT-60,i=0;x<RIGHT;x+=236,i++){if(x>1010&&x<1640)continue;block(x,150,[300,350,262,330][i%4],44,20,['#7c68e0','#b8a6f6','#5e4cc4','#9c8aec'],['#efe8ff','#ffffff','#6654cc','rgba(236,228,255,.4)'],21,32,20)}
mist(g,430,NET,'rgba(250,240,255,0)','rgba(255,248,255,.5)');
// bridges between them, at the same height, always
for(const [y,h] of [[392,12],[470,12]]){g.fillStyle=lg(g,0,y,0,y+h,[[0,'#5e4cc4'],[1,'#8a76e6']]);g.fillRect(LEFT,y,1260-LEFT,h);g.fillStyle='#7ae8ff';g.fillRect(LEFT,y+h*.4,1260-LEFT,2.4);g.fillStyle='rgba(255,255,255,.85)';g.fillRect(LEFT,y,1260-LEFT,1.4)}
layer(2);
// the main building
{const X=1250,W=430,T=-30;g.save();g.shadowColor='rgba(50,30,150,.5)';g.shadowBlur=60;poly(g,[[X,T],[X+W,T],[X+W+104,T+50],[X+W+104,NET+20],[X,NET+20]],'#3a28a4');g.restore();
block(X,W,T,104,50,['#3a28a4','#6a56d4','#24167c','#4a38b4'],['#d8ccff','#ffffff','#2c1c8c','rgba(214,200,255,.5)'],42,60,252);
const q=X+(W-9*42)/2+6*42+5,y=T+252+60;glow(g,q+16,y+23,80,[[0,'rgba(255,170,60,.95)'],[.35,'rgba(255,140,50,.4)'],[1,'rgba(255,130,40,0)']]);g.fillStyle=lg(g,0,y,0,y+46,[[0,'#ff8a1f'],[1,'#ffe08a']]);g.beginPath();g.roundRect(q,y,32,46,[16,16,1,1]);g.fill();
g.fillStyle='#2c1c8c';g.fillRect(X,T+226,W,8);g.fillStyle='#ff9a32';g.fillRect(X,T+226,W,2.4);{const tr=(p,c)=>{g.save();g.shadowColor=c;g.shadowBlur=14;line(g,p,c,2.6);g.restore();line(g,p,'rgba(255,255,255,.75)',.9);const [x,y]=p[p.length-1];circ(g,x,y,5,c);circ(g,x,y,2.2,'#fff')},m=X+W/2,c1='#7ae8ff',c2='#ffa23a';
for(let i=0;i<6;i++){const y=86+i*11,o=(i-2.5);for(const s of [-1,1]){const k=rr(20,46),e=s<0?X+14+rr(0,40):X+W-14-rr(0,40);tr([[m+s*70,y],[m+s*(90+k),y],[m+s*(90+k+Math.abs(o)*9),y+o*9],[e,y+o*9]],R()<.22?c2:c1)}}
for(let i=0;i<5;i++)tr([[m-60+i*30,64],[m-60+i*30,40-Math.abs(i-2)*6],[m-60+i*30+(i-2)*14,26-Math.abs(i-2)*6],[m-60+i*30+(i-2)*14,-40]],i==2?c2:c1);
for(const [i,l] of [[0,90],[2,190],[5,60],[7,150],[9,250]]){const x=X+(W-378)/2+i*42;tr([[x,T+234],[x,T+240+l]],i==7?c2:c1)}
}
glow(g,X+W/2,118,200,[[0,'rgba(200,180,255,.55)'],[1,'rgba(180,160,255,0)']]);logo(g,X+W/2,112,150,null,'rgba(220,200,255,.8)',12)}
{g.fillStyle='#4a38b4';g.fillRect(1708,-40,8,NET+40);g.fillStyle='#fff';g.fillRect(1712,-40,1.6,NET+40)}
layer(3);
mist(g,490,NET,'rgba(250,240,255,0)','rgba(255,248,255,.45)');
