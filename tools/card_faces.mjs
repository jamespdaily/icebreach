// Draws the pictures of cards that the desktop version shows: a small one for
// the table and a big one to read. What is printed on them comes from the
// engine's card data, their text from `tools/text`, and their art from
// `web/cards`.
//
//     node tools/card_faces.mjs fonts zahya_sadeghi_versatile_smuggler sprint
//
// With no names it draws every card that has art. `fonts` is a folder where
// `@fontsource/saira-condensed` and `@fontsource/barlow` were installed with
// npm. Needs Playwright.
import { createRequire } from 'module';
import fs from 'fs';
const { chromium } = createRequire(import.meta.url)('playwright');

const ROOT = new URL('..', import.meta.url).pathname;
const W = `${ROOT}web`, OUT = `${ROOT}crates/desktop/assets`;
const [F, ...names] = process.argv.slice(2);
const read = (path) => JSON.parse(fs.readFileSync(path, 'utf8'));

const FACTIONS = { weyland_consortium: 'weyland', haas_bioroid: 'hb', neutral_corp: 'neutral', neutral_runner: 'neutral' };
const KINDS = { runner_identity: 'Identity', corp_identity: 'Identity' };
// Subtypes are written as words, apart from these.
const SUBTYPES = { ai: 'AI', ap: 'AP', g_mod: 'G-mod' };
const words = (id) => id.split('_').map((word) => word[0].toUpperCase() + word.slice(1)).join(' ');
const CARDS = {};
for (const file of fs.readdirSync(`${ROOT}tools/text`)) {
  const texts = read(`${ROOT}tools/text/${file}`);
  for (const card of read(`${ROOT}crates/engine/data/${file}`)) {
    CARDS[card.id] = {
      ...card,
      type: KINDS[card.kind] ?? words(card.kind),
      faction: FACTIONS[card.faction] ?? card.faction,
      subtypes: (card.subtypes ?? []).map((id) => SUBTYPES[id] ?? words(id)).join(' - '),
      trash: card.trash_cost,
      text: texts[card.id].replace(/<ul>|<\/ul>|<\/li>/g, '').replaceAll('<li>', '\n• ').replaceAll('ʼ', '’').replaceAll('[trash]', '[trash_ability]').replaceAll('[recurring-credit]', '[recurring]'),
    };
  }
}

const data=(f,t)=>`data:${t};base64,`+fs.readFileSync(f).toString('base64');
const font=(p,w,s='normal')=>`@font-face{font-family:${p.replace(/-/g,'')};font-weight:${w};font-style:${s};src:url(${data(`${F}/node_modules/@fontsource/${p}/files/${p}-latin-${w}-${s}.woff2`,'font/woff2')})}@font-face{font-family:${p.replace(/-/g,'')};font-weight:${w};font-style:${s};unicode-range:U+100-17F;src:url(${data(`${F}/node_modules/@fontsource/${p}/files/${p}-latin-ext-${w}-${s}.woff2`,'font/woff2')})}`;
const accents={anarch:'#ff6a35',criminal:'#4a9dff',shaper:'#4fd07a',weyland:'#5fb98a',hb:'#b285ff',jinteki:'#ff4a57',nbn:'#ffc93c',neutral:'#b9c7d6'};
const symUrl=n=>data(`${W}/symbols/${n}.svg`,'image/svg+xml');
const S=['credit','recurring','click','mu','subroutine','trash','trash_ability','agenda','advancement'];
const s=n=>`<i class="s ${n}"></i>`;
const text=t=>t.split('\n').map(l=>`<p${l.startsWith('[subroutine]')?' class=sub':''}>${l.replaceAll('&','&amp;').replaceAll(' [','\u00a0[').replace(/((?:[a-z]+\u00a0)?[\dX+]*)\[(credit|recurring|click|mu|subroutine|trash_ability)\]([.,:]?)/g,(_,before,n,after)=>`<span class=nb>${before}${s(n)}${after}</span>`)}</p>`).join('');
const glyph=f=>f==='neutral'||!f?'':`<img class="glyph ${['hb','jinteki'].includes(f)?'own':''}" src="${['hb','jinteki'].includes(f)?data(`${W}/symbols/${f}.png`,'image/png'):symUrl(f)}">`;
function face(n,big){const c=CARDS[n],ice=c.type==='Ice',ag=c.type==='Agenda',id=c.type==='Identity';
 const [main,sub]=id?c.title.split(/:\s*/):[c.title];
 const cost=ag?c.requirement:c.cost,A=accents[c.faction]??accents.neutral;
 const costBox=cost===undefined||cost===null?'':`<b class=cost>${cost}${ag?s('advancement'):''}</b>`;
 const title=`<div class=head>${ice?'':costBox}<div class=names><span class="title fit">${c.unique?'<em>◆</em> ':''}${main}</span>${sub?`<span class="subtitle fit">${sub}</span>`:''}</div>${ice?costBox:''}</div>`;
 const art=`<div class=art><img src="${data(`${W}/cards/${n}.jpg`,'image/jpeg')}">${c.memory?`<b class=mem>${c.memory}${s('mu')}</b>`:''}${ag?`<b class=pts>${c.points}${s('agenda')}</b>`:''}${ice&&big?`<b class=str>${c.strength}</b>`:''}</div>`;
 const kind=`<div class=kind><b>${c.type}</b>${c.subtypes?`<span class=fit>${c.subtypes}</span>`:''}${glyph(c.faction)}</div>`;
 const str=c.strength!==undefined&&c.strength!==null?`<b class=str>${c.strength}</b>`:'';
 const foot=`<div class=foot>${str}${c.trash!==undefined?`<b class=trashc>${c.trash}${s('trash')}</b>`:''}</div>`;
 const rules=big?`<div class=rules>${text(c.text)}</div>`:'';
 const credit=big?`<div class=by>Art: ${c.artist}</div>`:'';
 if(ice)return big?`<div class="c ice big" style="--a:${A}" data-n="${n}">${title}<div class=row>${art}<div class=side>${kind}${rules}<div class=bot>${credit}</div></div></div></div>`:`<div class="c ice small" style="--a:${A}" data-n="${n}">${art}${title}${str}${glyph(c.faction)}</div>`;
 return `<div class="c ${big?'big':'small'}${id?' id':''}${ag?' ag':''}" style="--a:${A}" data-n="${n}">${title}${art}${kind}${rules}${foot}${credit}</div>`}
const css=`${font('saira-condensed',500)}${font('saira-condensed',600)}${font('barlow',500)}${font('barlow',600)}${font('barlow',400,'italic')}
body{margin:0;background:#141a26;display:flex;flex-wrap:wrap;gap:12px;width:1900px;align-items:flex-start}*{box-sizing:border-box}
.c{position:relative;width:262px;height:366px;background:linear-gradient(#36425a,#222b3d);color:#f3f6fb;border-radius:12px;overflow:hidden;font:500 13.5px/17.5px barlow;display:flex;flex-direction:column;flex:none}
.c::after{content:'';position:absolute;inset:0;border:3px solid var(--a);border-radius:12px;pointer-events:none}
.head{display:flex;height:46px;flex:none;align-items:stretch;background:#1d2536;position:relative;z-index:1}
.cost{min-width:50px;padding:0 9px;background:var(--a);color:#0a0d14;font:600 38px/46px sairacondensed;text-align:center;display:flex;align-items:center;justify-content:center;gap:2px}.cost .s{width:16px;height:16px;background:#0a0d14}
.names{flex:1;min-width:0;padding:0 12px 0 11px;display:flex;flex-direction:column;justify-content:center}.id .names{padding-left:14px}
.title{font:600 27px/28px sairacondensed;letter-spacing:.1px;white-space:nowrap;display:block;width:max-content}.title em{font-style:normal;color:var(--a);font-size:.72em;vertical-align:.12em}
.id .head{height:56px}.subtitle{font:500 17px/18px sairacondensed;color:var(--a);white-space:nowrap;display:block;width:max-content}
.art{position:relative;width:262px;height:164px;flex:none;border-top:2px solid var(--a);border-bottom:2px solid var(--a)}.art img{width:100%;height:100%;object-fit:cover;display:block}
.mem,.pts{position:absolute;left:0;top:0;background:#0b0f18ee;color:#f3f6fb;font:600 21px/28px sairacondensed;padding:0 9px 0 12px;border-radius:0 0 9px 0;display:flex;align-items:center;gap:5px}.pts{top:auto;bottom:0;border-radius:0 9px 0 0;font-size:30px;line-height:38px}
.s{display:inline-block;width:1em;height:1em;background:currentColor;vertical-align:-.14em;-webkit-mask:var(--m) center/contain no-repeat}${S.map(n=>`.s.${n}{--m:url(${symUrl(n)})}`).join('')}
.kind{display:flex;align-items:center;gap:8px;height:30px;padding:0 12px;flex:none;color:#cfd9e6;font:500 16px/30px sairacondensed;white-space:nowrap;overflow:hidden}.kind b{color:var(--a);font-weight:600;font-size:17px}.glyph{height:20px;margin-left:auto;filter:brightness(0) invert(1);opacity:.9}
.nb{white-space:nowrap}.s.credit{width:.72em}.rules{padding:3px 13px 0;flex:1}.rules p{margin:0 0 5px}.rules.tight p{margin:0 0 2px}.rules strong{font-weight:600}.rules em{font-weight:400;color:#b8c4d3}.rules .sub{padding-left:17px;text-indent:-17px}
.foot{position:absolute;left:0;right:0;bottom:0;pointer-events:none}.str{position:absolute;left:0;bottom:0;background:var(--a);color:#0a0d14;font:600 30px/36px sairacondensed;padding:0 13px 2px 14px;border-radius:0 11px 0 0}.trashc{position:absolute;right:0;bottom:0;background:#e9eef5;color:#0a0d14;font:600 25px/34px sairacondensed;padding:0 13px 2px 11px;border-radius:11px 0 0 0;display:flex;align-items:center;gap:5px}
.by{position:absolute;bottom:8px;left:0;right:0;text-align:center;font:500 11px/14px barlow;color:#b4c1d2}
.small .head{height:60px}.small .cost{font-size:50px;line-height:60px;min-width:60px}.small .title{font-size:34px;line-height:36px}.small.id .head{height:72px}.small .subtitle{font-size:24px;line-height:26px}.small .kind{height:44px;font-size:25px;line-height:44px}.small .kind b{font-size:27px}.small .kind .glyph{display:none}.small .kind span{display:none}.small .str{font-size:58px;line-height:66px;padding:0 20px 4px}.small .trashc{font-size:46px;line-height:60px;padding:0 18px 4px}.small .mem{font-size:32px;line-height:40px}.small .pts{font-size:52px;line-height:60px}.small.c::after{border-width:5px}.small .names{padding-top:3px}

.c:not(.ice) .cost{position:absolute;left:0;top:0;height:74px;border-radius:0 0 12px 0;width:54px;min-width:0;padding:0 0 0 2px;z-index:3;font-size:44px}.c:not(.ice) .cost+.names{padding-left:64px}.c:not(.ice) .cost:has(.s){flex-direction:column;font-size:36px;line-height:34px;gap:2px}
.small:not(.ice) .cost{height:92px;width:64px;font-size:58px}.small:not(.ice) .cost+.names{padding-left:73px}
.c.ag .cost{left:auto;right:0;border-radius:0 0 0 12px}.c.big.ag .cost+.names{padding:0 62px 0 14px}.c.small.ag .cost+.names{padding:0 72px 0 14px}
.big:not(.ice) .mem{top:28px}.small:not(.ice) .mem{top:32px}
.small .kind{height:auto;padding-top:9px;flex-direction:column;align-items:flex-start;gap:0;line-height:32px}.small .kind span{display:block;font-size:25px}
.small .str~.x{}.glyph.own{filter:none!important}
.ice.small .kind{display:none}
.ice{width:586px;height:310px}.ice.small .art{position:absolute;inset:0;width:586px;height:310px;border:0}.ice.small .head{height:58px;background:none;justify-content:space-between}.ice.small .names{flex:none;max-width:480px;background:#141b2aee;border-radius:0 0 14px 0;padding:0 20px 0 18px}.ice.small .art img{object-position:50% 0}.ice.small .title{font-size:44px;line-height:46px}.ice.small .cost{font-size:58px;min-width:84px;height:72px;line-height:72px;border-radius:0 0 0 14px}.ice.small .str{font-size:86px;line-height:92px;padding:0 26px 4px}.ice.small .glyph{position:absolute;right:20px;bottom:18px;height:52px;margin:0;filter:brightness(0) invert(1) drop-shadow(0 0 6px #000)}
.ice.big .head{height:46px}.ice.big .row{display:flex;flex:1}.ice.big .art{width:300px;height:264px;border-bottom:0;border-right:2px solid var(--a)}.ice.big .side{flex:1;position:relative;border-top:2px solid var(--a)}.ice.big .str{left:0;bottom:0}.ice.big .bot{position:absolute;inset:auto 0 0 0;height:36px}.ice.big .by{bottom:8px}.ice.big .str{font-size:44px;line-height:52px;padding:0 18px 2px}`;
const drawn = names.length ? names : Object.keys(CARDS).filter((name) => fs.existsSync(`${W}/cards/${name}.jpg`));
const b=await chromium.launch(),p=await b.newPage({viewport:{width:1900,height:1200},deviceScaleFactor:3});
await p.setContent(`<style>${css}</style>`+drawn.map(n=>face(n,true)+face(n,false)).join(''));await p.evaluate(()=>document.fonts.ready);
// Names never wrap: a long one shrinks, then narrows, to fit its line.
const squeezed=await p.evaluate(()=>{const out=[];for(const e of document.querySelectorAll('.title,.subtitle')){const box=e.parentElement,st=getComputedStyle(box),room=box.clientWidth-parseFloat(st.paddingLeft)-parseFloat(st.paddingRight),w=e.offsetWidth;if(w>room){const k=room/w,size=parseFloat(getComputedStyle(e).fontSize);const f=Math.max(k,.62);e.style.fontSize=size*f+'px';if(e.offsetWidth>room){e.style.transform=`scaleX(${room/e.offsetWidth})`;e.style.transformOrigin='0 50%'}out.push([e.textContent,e.closest('.c').className,+(k).toFixed(2)])}}for(const r of document.querySelectorAll('.rules')){const c=r.closest('.c');let fs=13.5;const lim=()=>{const last=r.lastElementChild?.getBoundingClientRect().bottom??0;return last>c.getBoundingClientRect().bottom-(c.querySelector('.str,.trashc')?40:26)};while(lim()&&fs>9.5){fs-=.25;if(fs<11.5)r.classList.add('tight');r.style.fontSize=fs+'px';r.style.lineHeight=fs*1.28+'px'}if(fs<13.5)out.push([c.dataset.n,'rules',fs])}return out});
for (const line of squeezed) console.log('squeezed', ...line);
for (const card of await p.$$('.c')) {
  const [name, size] = await card.evaluate((e) => [e.dataset.n, e.classList.contains('big') ? 'big' : 'small']);
  await card.screenshot({ path: `${OUT}/cards/${name}-${size}.jpg`, type: 'jpeg', quality: 90 });
}
// The big holograms over ice use its art alone.
for (const name of drawn.filter((name) => CARDS[name].type === 'Ice')) fs.copyFileSync(`${W}/cards/${name}.jpg`, `${OUT}/art/${name}.jpg`);
await b.close();
