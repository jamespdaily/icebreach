// The card backs: our own designs, in the colours players expect of each side.
// They have to be told apart on a dark table when a card is an inch high, so
// each is one strong colour, a pale edge and one big mark.
const { chromium } = require('playwright');

const CORP = { light: '#2f7bff', dark: '#0f3fb4', line: '#dff0ff' };
const RUNNER = { light: '#ff4a3d', dark: '#b3121f', line: '#ffe9dc' };

const hexagon = r => [0, 1, 2, 3, 4, 5]
  .map(i => [Math.sin(i * Math.PI / 3) * r, -Math.cos(i * Math.PI / 3) * r].map(v => v.toFixed(1)))
  .join(' ');

// A closed block for the Corp, a command prompt for the Runner.
const block = `<polygon points="${hexagon(74)}" /><path d="M0 0V74M0 0L-64 -37M0 0L64 -37" />`;
const prompt = '<path d="M-62 -52L-6 0L-62 52M10 54H66" />';

function back({ light, dark, line }, mark, width, height) {
  const [x, y] = [width / 2, height / 2];
  return `<svg id="x" width="${width}" height="${height}">
    <defs><radialGradient id="g" gradientUnits="userSpaceOnUse" cx="${x}" cy="${y}" r="${Math.max(x, y)}">
      <stop stop-color="${light}"/><stop offset="1" stop-color="${dark}"/></radialGradient></defs>
    <rect width="${width}" height="${height}" rx="12" fill="${line}"/>
    <rect x="10" y="10" width="${width - 20}" height="${height - 20}" rx="7" fill="url(#g)"/>
    <rect x="22" y="22" width="${width - 44}" height="${height - 44}" rx="4" fill="none" stroke="${line}" stroke-width="2" opacity=".45"/>
    <g transform="translate(${x} ${y})" fill="none" stroke="${line}" stroke-width="17" stroke-linejoin="round" stroke-linecap="round">${mark}</g>
  </svg>`;
}

(async () => {
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 700, height: 500 }, deviceScaleFactor: 3 });
  const backs = {
    corp: back(CORP, block, 262, 366),
    ice: back(CORP, block, 586, 310),
    run: back(RUNNER, prompt, 262, 366),
  };
  for (const [name, svg] of Object.entries(backs)) {
    await page.setContent(`<body style="margin:0;background:transparent">${svg}`);
    await (await page.$('#x')).screenshot({ path: `tex/back-${name}.png`, omitBackground: true });
  }
  await browser.close();
})();
