// Draws the symbols the table uses, for pack.py to turn into textures. It needs
// Playwright, installed in the folder it is run from.
import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const require = createRequire(path.join(process.cwd(), 'x.js'));
const { chromium } = require('playwright');
const HERE = path.dirname(fileURLToPath(import.meta.url));
const SYMBOLS = path.join(HERE, 'symbols');
const data=(f,t)=>`data:${t};base64,`+fs.readFileSync(f).toString('base64');
const b=await chromium.launch(),p=await b.newPage({viewport:{width:600,height:600},deviceScaleFactor:3});
// Symbols in white, to be coloured by the game.
const white=n=>`<i style="display:block;width:128px;height:128px;background:#fff;-webkit-mask:url(${data(`${SYMBOLS}/${n}.svg`,'image/svg+xml')}) center/contain no-repeat"></i>`;
fs.mkdirSync('symbols',{recursive:true});
for(const n of ['hq','rd','archives','core','virus','trash_ability','recurring']){await p.setContent(`<style>body{margin:0;background:transparent}</style>${white(n)}`);await (await p.$('i')).screenshot({path:`symbols/${n}.png`,omitBackground:true})}
await b.close();
