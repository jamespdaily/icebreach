// Paints what lies behind the cards, in layers that the game slides past each
// other. There are two sets: the cities below, and a place for each faction in
// the folder places. It needs Playwright, installed in the folder it is run
// from:
//
//   node scene.mjs [city/weyland factions/nbn ...]
//
// Everything is measured in pixels of a screen of 1920 by 1080, with room to
// spare on both sides for wider screens. The net runs across it at NET.
import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const require = createRequire(path.join(process.cwd(), 'x.js'));
const { chromium } = require('playwright');
const HERE = path.dirname(fileURLToPath(import.meta.url));
const OUT = path.join(HERE, '../assets/scene');
const mark = file => 'data:image/jpeg;base64,' + fs.readFileSync(path.join(HERE, file)).toString('base64');

/** What every painting uses. It runs in the browser. */
const TOOLS = String.raw`
const NET=548,SPARE=360,LEFT=-SPARE,RIGHT=1920+SPARE;
let seed=11;function R(){seed=(seed*1664525+1013904223)>>>0;return seed/4294967296}
const rr=(a,b)=>a+(b-a)*R(),pick=a=>a[Math.floor(R()*a.length)];
function lg(g,x0,y0,x1,y1,s){const l=g.createLinearGradient(x0,y0,x1,y1);s.forEach(([p,c])=>l.addColorStop(p,c));return l}
function glow(g,x,y,r,s,sy=1){g.save();g.translate(x,y);g.scale(1,sy);const l=g.createRadialGradient(0,0,0,0,0,r);s.forEach(([p,c])=>l.addColorStop(p,c));g.fillStyle=l;g.fillRect(-r,-r,2*r,2*r);g.restore()}
function poly(g,p,c){g.fillStyle=c;g.beginPath();p.forEach(([x,y],i)=>i?g.lineTo(x,y):g.moveTo(x,y));g.closePath();g.fill()}
function cloud(g,x,y,w,h,col,n){g.fillStyle=col;for(let i=0;i<n;i++){const t=R(),cx=x+(t-.5)*w,s=Math.sin(t*Math.PI);g.beginPath();g.ellipse(cx,y+rr(-.3,.3)*h*s,rr(.08,.2)*w,rr(.1,.3)*h*(.3+s),0,0,7);g.fill()}}
// a tower with a lit face and a shaded face; f = where the corner is
function tower(g,x,w,top,base,o){
 const f=o.f??rr(.3,.7),cx=x+w*f,d=w*.10;
 const L=lg(g,0,top,0,base,o.left),Q=lg(g,0,top,0,base,o.right);
 poly(g,[[x,top+d],[cx,top],[cx,base],[x,base]],L);poly(g,[[cx,top],[x+w,top+d],[x+w,base],[cx,base]],Q);
 if(o.edge){g.strokeStyle=o.edge;g.lineWidth=o.ew||1.4;g.beginPath();g.moveTo(x,top+d);g.lineTo(cx,top);g.lineTo(x+w,top+d);g.moveTo(cx,top);g.lineTo(cx,base);g.stroke()}
 const s=o.ws||4,kind=o.kind??Math.floor(R()*3);
 if(o.win)for(const [a,b,side] of [[x,cx,0],[cx,x+w,1]]){const fw=b-a,n=Math.floor((fw-s)/(s*1.8));if(n<1)continue;
  for(let y=top+d+s*2.2;y<base-s;y+=s*(kind==1?2.4:3)){const row=R();
   if(kind==1){if(row<o.lit*1.6){g.fillStyle=pick(o.win);g.globalAlpha=rr(.35,.95);const sk=side?d/fw:-d/fw;const q=rr(0,.5),e=rr(.5,1);poly(g,[[a+fw*q+2,y+(side?q:-q)*d],[a+fw*e-2,y+(side?e:-e)*d],[a+fw*e-2,y+(side?e:-e)*d+s*.6],[a+fw*q+2,y+(side?q:-q)*d+s*.6]],g.fillStyle)}}
   else for(let i=0;i<n;i++)if(R()<o.lit){g.fillStyle=pick(o.win);g.globalAlpha=rr(.45,1);const t=(i+.5)/n,xx=a+fw*t-s/2;g.fillRect(xx,y+(side?t:-t)*d,s*.9,kind==2?s*1.9:s*1.2)}}g.globalAlpha=1}
 const k=R();if(!o.plain){if(k<.35){g.fillStyle=o.left[0][1];g.fillRect(cx-w*.16,top-w*.12,w*.32,w*.2);g.fillRect(cx-.9,top-w*rr(.5,1.1),1.8,w)}
  else if(k<.5&&o.beacon){g.fillStyle=o.left[0][1];g.fillRect(cx-.9,top-w*.7,1.8,w*.75);glow(g,cx,top-w*.7,9,[[0,o.beacon],[1,'rgba(0,0,0,0)']])}}
}
function row(g,x0,x1,base,o){let x=x0;while(x<x1){const w=rr(...o.w),t=(x+w/2)/1920;const h=rr(...o.h)*(o.shape?o.shape(t):1);tower(g,x,w,base-h,base+20,o);x+=w+rr(...o.gap)}}
function mist(g,y0,y1,c0,c1){g.fillStyle=lg(g,0,y0,0,y1,[[0,c0],[1,c1]]);g.fillRect(LEFT,y0,RIGHT-LEFT,y1-y0)}
function grain(g,a){const c=document.createElement('canvas');c.width=c.height=256;const m=c.getContext('2d'),d=m.createImageData(256,256);for(let i=0;i<d.data.length;i+=4){d.data[i]=d.data[i+1]=d.data[i+2]=R()*255;d.data[i+3]=255}m.putImageData(d,0,0);g.save();g.globalAlpha=a;g.globalCompositeOperation='overlay';g.fillStyle=g.createPattern(c,'repeat');g.fillRect(LEFT,-40,RIGHT-LEFT,1200);g.restore()}

const across=(g,y0,y1,c)=>{g.fillStyle=c;g.fillRect(LEFT,y0,RIGHT-LEFT,y1-y0)};
`;

/** The Corps' places are above the net. */
const CORPS = {
  weyland: { mark: 'weyland-mark.jpg', layers: [String.raw`
// Dawn over the city.
across(g,-40,NET+30,lg(g,0,0,0,NET+20,[[0,'#03293a'],[.3,'#07545c'],[.6,'#128a78'],[.85,'#6fd39b'],[1,'#fff0b0']]));
for(let i=0;i<170;i++){g.fillStyle='rgba(210,255,235,'+rr(.15,.7)+')';g.beginPath();g.arc(rr(LEFT,RIGHT),rr(-20,170),rr(.5,1.4),0,7);g.fill()}
const sx=1500,sy=400;glow(g,sx,sy,760,[[0,'rgba(255,246,190,.95)'],[.15,'rgba(255,226,140,.6)'],[.5,'rgba(160,240,170,.2)'],[1,'rgba(160,240,170,0)']]);
g.save();g.globalAlpha=.07;for(let i=0;i<14;i++){const a=-Math.PI*(i+.2)/14,b=a+.09;poly(g,[[sx,sy],[sx+1900*Math.cos(a),sy+1900*Math.sin(a)],[sx+1900*Math.cos(b),sy+1900*Math.sin(b)]],'#fffbd8')}g.restore();
g.fillStyle='#fffbe2';g.beginPath();g.arc(sx,sy,92,0,7);g.fill();
for(let i=0;i<20;i++)cloud(g,rr(LEFT,RIGHT),rr(60,360),rr(400,900),rr(14,40),pick(['rgba(200,255,220,.10)','rgba(2,60,70,.18)','rgba(255,240,180,.13)']),22);
grain(g,.09);
`,String.raw`
row(g,LEFT-20,RIGHT,NET,{w:[26,64],h:[150,330],gap:[0,14],shape:dome,left:[[0,'#3fae8e'],[1,'#b9ecae']],right:[[0,'#5fc79c'],[1,'#d6f5b4']],lit:0});
mist(g,300,NET,'rgba(190,245,180,0)','rgba(225,250,180,.55)');
`,String.raw`
// The space elevator. The game hangs its rings on it.
const ex=1712;g.fillStyle='#05454c';g.beginPath();g.moveTo(ex-44,NET);g.quadraticCurveTo(ex-9,330,ex-5,-40);g.lineTo(ex+5,-40);g.quadraticCurveTo(ex+9,330,ex+44,NET);g.fill();g.fillStyle='#ffdf8a';g.fillRect(ex+1,-40,2,370);
row(g,LEFT-20,RIGHT,NET,{w:[44,96],h:[120,300],gap:[4,26],shape:dome,left:[[0,'#0a5f5c'],[1,'#3aa583']],right:[[0,'#17907a'],[1,'#7bd49b']],edge:'rgba(255,240,170,.55)',win:['#fff0b0','#c8ffe0'],lit:.20,ws:3.4,beacon:'rgba(255,120,90,.9)'});
// Weyland's own tower.
const c=1400,o={f:.42,left:[[0,'#04474c'],[1,'#0f7f6c']],right:[[0,'#0f8272'],[1,'#58c493']],edge:'rgba(255,214,110,.95)',ew:2,win:['#ffe9a0','#fff7d0'],lit:.34,ws:3.6,plain:1,kind:1};
tower(g,c-92,184,268,NET,o);tower(g,c-68,136,196,300,o);tower(g,c-42,84,132,214,o);g.fillStyle='#ffd873';g.fillRect(c-9,40,3,96);glow(g,c-8,42,22,[[0,'rgba(255,235,160,1)'],[1,'rgba(255,220,120,0)']]);
for(const [y,w] of [[300,186],[214,138],[150,86]]){g.fillStyle='rgba(255,214,110,.9)';g.fillRect(c-w/2,y+w*.1,w*.42,3)}
glow(g,c+20,392,90,[[0,'rgba(120,255,190,.55)'],[1,'rgba(120,255,190,0)']]);
g.save();g.shadowColor='#7dffc4';g.shadowBlur=30;for(let i=0;i<4;i++)g.drawImage(WHITE,c-32,326,124,124);g.restore();
mist(g,380,NET,'rgba(120,235,180,0)','rgba(210,255,190,.75)');
`,String.raw`
row(g,LEFT-30,RIGHT,NET+4,{w:[70,150],h:[40,150],gap:[14,80],shape:t=>Math.min(1.5,.6+.9*Math.pow(Math.abs(t-.45)*2,2)),left:[[0,'#02303a'],[1,'#0a6a62']],right:[[0,'#07504f'],[1,'#1f9a7c']],edge:'rgba(255,214,110,.85)',win:['#ffd970','#fff0b8','#7dffd0'],lit:.38,ws:4,beacon:'rgba(255,120,90,.9)'});
`], shade: ['2,44,56', '1,24,34'], setup: String.raw`const dome=t=>.5+.75*Math.exp(-Math.pow((t-.79)*4.2,2))+.28*Math.exp(-Math.pow((t-.02)*9,2));` },
};

/** The Runners' places are below it. */
const RUNNERS = {
  anarch: { layers: [String.raw`
// Sunset over the sprawl.
across(g,NET,1130,lg(g,0,NET,0,1080,[[0,'#ffd08a'],[.07,'#ff8a55'],[.24,'#e6366c'],[.52,'#8a1b80'],[1,'#22083f']]));
for(let i=0;i<16;i++)cloud(g,rr(LEFT,RIGHT),rr(600,760),rr(400,900),rr(14,44),pick(['rgba(255,140,140,.14)','rgba(90,20,120,.20)','rgba(255,190,120,.12)']),22);
grain(g,.09);
`,String.raw`
row(g,LEFT-20,RIGHT,960,{w:[40,100],h:[180,330],gap:[0,40],shape:bowl(.7,.28,2),left:[[0,'#9c2478'],[1,'#5d1670']],right:[[0,'#d63a6e'],[1,'#7d1d78']],win:['#ffc26a'],lit:.06,ws:3.6});
mist(g,640,1130,'rgba(200,40,110,0)','rgba(60,10,80,.95)');
`,String.raw`
row(g,LEFT-30,RIGHT,1010,{w:[90,190],h:[110,250],gap:[10,80],shape:bowl(.55,1.25,2.2),left:[[0,'#3d0f5c'],[1,'#2a0a48']],right:[[0,'#7a1b74'],[1,'#3f1060']],edge:'rgba(255,150,90,.8)',win:['#ffbe55','#ff7fb4','#6fe9ff'],lit:.26,ws:4.6,beacon:'rgba(255,90,90,.95)'});
sign(26,742,34,128,'#42f5ff',5);sign(1868,716,32,140,'#ff4fa0',6);
`,String.raw`
// The roof we are standing on, lower in the middle where the grip is.
const edge=[[LEFT,930],[250,930],[250,962],[560,962],[560,990],[1370,990],[1370,955],[1640,955],[1640,922],[RIGHT,922]];
poly(g,[...edge,[RIGHT,1130],[LEFT,1130]],lg(g,0,930,0,1080,[[0,'#2b0a46'],[1,'#0f0220']]));
g.strokeStyle='#ff9250';g.lineWidth=2.5;g.beginPath();edge.forEach(([x,y],i)=>i?g.lineTo(x,y):g.moveTo(x,y));g.stroke();
g.fillStyle='#1c0634';for(const [x,y,h] of [[300,962,120],[1600,955,150],[1660,922,96]]){g.fillRect(x,y-h,4,h);for(let k=0;k<4;k++)g.fillRect(x-22+k*4,y-h+10+k*15,48-k*8,3)}
for(const [x0,y0,x1,y1,s] of [[302,846,960,930,70],[960,930,1602,808,80]]){const N=26,cy=Math.max(y0,y1)+s,q=t=>[x0+(x1-x0)*t,(1-t)*(1-t)*y0+2*t*(1-t)*cy+t*t*y1];g.strokeStyle='#1c0634';g.lineWidth=2;g.beginPath();g.moveTo(x0,y0);for(let i=1;i<=N;i++)g.lineTo(...q(i/N));g.stroke();for(let i=1;i<N;i+=2){const [x,y]=q(i/N);glow(g,x,y+4,13,[[0,'rgba(255,220,140,.95)'],[.25,'rgba(255,170,80,.5)'],[1,'rgba(255,140,60,0)']])}}
`], shade: ['50,6,70'], setup: String.raw`const bowl=(low,more,sharp)=>t=>low+more*Math.pow(Math.min(1.2,Math.abs(t-.5)*2),sharp);
function sign(x,y,w,h,c,bars){g.save();g.shadowColor=c;g.shadowBlur=22;g.strokeStyle=c;g.lineWidth=3;g.fillStyle='rgba(20,4,40,.75)';g.beginPath();g.roundRect(x,y,w,h,5);g.fill();g.stroke();g.fillStyle=c;for(let i=0;i<bars;i++){const yy=y+10+i*(h-16)/bars,tall=(h-16)/bars;g.fillRect(x+8,yy,w-16,3);if(i%2)g.fillRect(x+w/2-2,yy,4,tall*.7);else{g.fillRect(x+8,yy,3,tall*.6);g.fillRect(x+w-11,yy,3,tall*.6)}}g.restore()}` },
};

/** Calm behind the cards, on top of the nearest layer. */
const calm = (corp, [colour, top]) => corp ? `
across(g,-40,NET,lg(g,0,0,1500,0,[[0,'rgba(${colour},.62)'],[.72,'rgba(${colour},.42)'],[1,'rgba(${colour},0)']]));
across(g,-40,130,lg(g,0,0,0,130,[[0,'rgba(${top},.6)'],[1,'rgba(${top},0)']]));` : '';
const calmFar = (corp, [colour]) => corp ? '' : `
glow(g,960,745,900,[[0,'rgba(${colour},.55)'],[.6,'rgba(${colour},.38)'],[1,'rgba(${colour},0)']],.2);`;

const SCALE = 1.5;
const wanted = process.argv.slice(2);
for (const set of ['city', 'factions']) fs.mkdirSync(path.join(OUT, set), { recursive: true });
const browser = await chromium.launch();
const page = await browser.newPage();
for (const [corp, places] of [[true, CORPS], [false, RUNNERS]]) {
  // The Corp's pictures reach a little below the net, behind the Runner's.
  const [top, bottom] = corp ? [-40, 568] : [548, 1120];
  for (const [name, place] of Object.entries(places)) {
    if (wanted.length && !wanted.includes(`city/${name}`)) continue;
    for (const [number, paint] of place.layers.entries()) {
      const kind = number === 0 ? 'jpeg' : 'png';
      const shade = number === 3 ? calm(corp, place.shade) : number === 2 ? calmFar(corp, place.shade) : '';
      const url = await page.evaluate(`(async()=>{${TOOLS};seed=${11 + number * 7};
        const c=document.createElement('canvas');c.width=(RIGHT-LEFT)*${SCALE};c.height=${(bottom - top) * SCALE};
        const g=c.getContext('2d');g.scale(${SCALE},${SCALE});g.translate(-LEFT,${-top});
        const MARK=new Image();${place.mark ? `MARK.src=${JSON.stringify(mark(place.mark))};await MARK.decode();const WHITE=document.createElement('canvas');WHITE.width=WHITE.height=400;{const m=WHITE.getContext('2d');m.drawImage(MARK,0,0,400,400);const d=m.getImageData(0,0,400,400);for(let i=0;i<d.data.length;i+=4){d.data[i+3]=d.data[i];d.data[i]=d.data[i+1]=d.data[i+2]=255}m.putImageData(d,0,0)}` : ''}
        ${place.setup};{${paint}}{${shade}}return c.toDataURL('image/${kind}',.92)})()`);
      const file = path.join(OUT, `city/${name}-${number}.${number === 0 ? 'jpg' : 'png'}`);
      fs.writeFileSync(file, Buffer.from(url.split(',')[1], 'base64'));
    }
  }
}

// Each faction's place is one painting, cut into layers where it says so.
const read = file => fs.readFileSync(path.join(HERE, file));
const paintPlace = async ([name, corp]) => {
  const [top, bottom] = corp ? [-40, 568] : [548, 1120];
  const file = ['svg', 'png'].map(kind => `glyphs/${name}.${kind}`).find(file => fs.existsSync(path.join(HERE, file)));
  const kind = file.endsWith('svg') ? 'svg+xml' : 'png';
  const glyph = `data:image/${kind};base64,${read(file).toString('base64')}`;
  const page = await browser.newPage();
  const urls = await page.evaluate(`(async()=>{${TOOLS};${read('places/tools.js')};seed=17;
    const LOGO=new Image();LOGO.src=${JSON.stringify(glyph)};await LOGO.decode();
    const sheets=[0,1,2,3].map(()=>{const c=document.createElement('canvas');c.width=(RIGHT-LEFT)*${SCALE};c.height=${(bottom - top) * SCALE};
      const g=c.getContext('2d');g.scale(${SCALE},${SCALE});g.translate(-LEFT,${-top});return g});
    let g=sheets[0];const layer=n=>{g=sheets[n]},grain0=a=>grain(sheets[0],a);
    {${read(`places/${name}.js`)}}
    return sheets.map(({canvas},n)=>canvas.toDataURL(n?'image/png':'image/jpeg',.92))})()`);
  for (const [number, url] of urls.entries()) {
    const file = path.join(OUT, `factions/${name}-${number}.${number === 0 ? 'jpg' : 'png'}`);
    fs.writeFileSync(file, Buffer.from(url.split(',')[1], 'base64'));
  }
};
const PLACES = {
  weyland: true, hb: true, jinteki: true, nbn: true,
  anarch: false, criminal: false, shaper: false,
};
const places = Object.entries(PLACES).filter(([name]) => !wanted.length || wanted.includes(`factions/${name}`));
await Promise.all(places.map(paintPlace));
await browser.close();
