// Draws the symbols the table uses, for pack.py to turn into textures. It needs
// Playwright, installed in the folder it is run from.
import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const require = createRequire(path.join(process.cwd(), 'x.js'));
const { chromium } = require('playwright');
const HERE = path.dirname(fileURLToPath(import.meta.url));
const W = path.join(HERE, '../../../web');
const SYMBOLS = path.join(HERE, 'symbols');
const data=(f,t)=>`data:${t};base64,`+fs.readFileSync(f).toString('base64');
const symUrl=n=>data(`${W}/symbols/${n}.svg`,'image/svg+xml');
const b=await chromium.launch(),p=await b.newPage({viewport:{width:600,height:600},deviceScaleFactor:3});
// Symbols in white, to be coloured by the game, and the face of a tag.
const white=(n,folder=SYMBOLS)=>`<i style="display:block;width:128px;height:128px;background:#fff;-webkit-mask:url(${data(`${folder}/${n}.svg`,'image/svg+xml')}) center/contain no-repeat"></i>`;
fs.mkdirSync('symbols',{recursive:true});
for(const n of ['hq','rd','archives','core','virus']){await p.setContent(`<style>body{margin:0;background:transparent}</style>${white(n)}`);await (await p.$('i')).screenshot({path:`symbols/${n}.png`,omitBackground:true})}
for(const n of ['trash_ability','recurring']){await p.setContent(`<style>body{margin:0;background:transparent}</style>${white(n,`${W}/symbols`)}`);await (await p.$('i')).screenshot({path:`symbols/${n}.png`,omitBackground:true})}
// Faction marks, large, for the table.
for(const n of ['anarch','weyland']){await p.setContent(`<style>body{margin:0;background:transparent}</style><img src="${symUrl(n)}" style="display:block;width:340px;height:340px">`);await p.evaluate(()=>document.querySelector('img').decode());await (await p.$('img')).screenshot({path:`symbols/${n}.png`,omitBackground:true})}
await p.setContent(`<style>body{margin:0}</style><div style="width:108px;height:184px;background:#f3bd1f;display:flex;justify-content:center"><i style="margin-top:12px;width:88px;height:88px;background:#2a1a00;-webkit-mask:url(${data(`${SYMBOLS}/tag.svg`,'image/svg+xml')}) center/contain no-repeat"></i></div>`);
await (await p.$('div')).screenshot({path:'symbols/tag.png'});
await b.close();
