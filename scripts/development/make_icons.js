// Draws the PIXEL icons as vectors and renders every size and variant with Chromium.
// Usage: node scripts/development/make_icons.js
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

const root = path.resolve(__dirname, '../..');
const out = path.join(root, 'shared/icons');
const web = path.join(root, 'web/img');

const grad = (id, a, b, x2 = 1, y2 = 1) =>
  `<linearGradient id="${id}" x1="0" y1="0" x2="${x2}" y2="${y2}"><stop offset="0" stop-color="${a}"/><stop offset="1" stop-color="${b}"/></linearGradient>`;

// Every glyph is drawn on a 1024 canvas and stays inside the central 620 area,
// so the same artwork works for Android's adaptive mask.
const ICONS = {
  // A brush laying down a curved stroke of paint.
  'pixel-draw': {
    bg: ['#ff9466', '#e8365d'],
    glyph: `
      <path d="M232 738c70-78 146-84 214-36 62 44 124 52 196 6" fill="none" stroke="#fff" stroke-opacity=".55" stroke-width="58" stroke-linecap="round"/>
      <g transform="rotate(45 540 440)">
        <rect x="490" y="96" width="100" height="360" rx="50" fill="#fff"/>
        <rect x="482" y="430" width="116" height="74" rx="14" fill="#ffd9d0"/>
        <path d="M482 520h116c22 74 8 132-58 190-66-58-80-116-58-190z" fill="#fff"/>
      </g>`,
  },
  // A centred waveform.
  'pixel-audio': {
    bg: ['#3fe0a5', '#0a8f7a'],
    glyph: [[232, 156], [330, 340], [428, 520], [526, 260], [624, 420], [722, 190]]
      .map(([x, h]) => `<rect x="${x}" y="${512 - h / 2}" width="70" height="${h}" rx="35" fill="#fff"/>`).join(''),
  },
  // A frame with a play mark, over the strip of a timeline.
  'pixel-video': {
    bg: ['#62a6ff', '#4a3fe0'],
    glyph: `
      <rect x="214" y="246" width="596" height="420" rx="84" fill="#fff"/>
      <path d="M446 374c0-24 26-39 47-27l150 88c21 12 21 42 0 54l-150 88c-21 12-47-3-47-27z" fill="url(#bg)"/>
      <rect x="214" y="722" width="250" height="56" rx="28" fill="#fff"/>
      <rect x="490" y="722" width="320" height="56" rx="28" fill="#fff" fill-opacity=".5"/>`,
  },
  // A stack of cards; the front one holds a picture.
  'pixel-assets': {
    bg: ['#ffd25a', '#f2751a'],
    glyph: `
      <rect x="312" y="212" width="400" height="90" rx="44" fill="#fff" fill-opacity=".4"/>
      <rect x="262" y="270" width="500" height="100" rx="48" fill="#fff" fill-opacity=".65"/>
      <rect x="212" y="340" width="600" height="456" rx="72" fill="#fff"/>
      <circle cx="366" cy="474" r="52" fill="url(#bg)"/>
      <path d="M268 724l150-150c14-14 36-14 50 0l66 66 100-112c15-17 40-17 55-1l67 76v121c0 24-20 44-44 44H312c-24 0-44-20-44-44z" fill="url(#bg)"/>`,
  },
  // Keyframes easing along a path.
  'pixel-motion': {
    bg: ['#c77dff', '#6a2fd6'],
    glyph: `
      <path d="M248 706C330 330 560 300 760 318" fill="none" stroke="#fff" stroke-opacity=".45" stroke-width="44" stroke-linecap="round"/>
      <circle cx="262" cy="690" r="62" fill="#fff" fill-opacity=".45"/>
      <circle cx="392" cy="448" r="84" fill="#fff" fill-opacity=".7"/>
      <circle cx="668" cy="344" r="138" fill="#fff"/>`,
  },
  // A cube seen from a corner.
  'pixel-3d': {
    bg: ['#4fdcf0', '#1668b8'],
    glyph: `
      <path d="M512 196l274 150-274 150-274-150z" fill="#fff" stroke="#fff" stroke-width="36" stroke-linejoin="round"/>
      <path d="M232 418l248 136v276L232 694z" fill="#fff" fill-opacity=".68" stroke="#fff" stroke-opacity=".3" stroke-width="30" stroke-linejoin="round"/>
      <path d="M792 418L544 554v276l248-136z" fill="#fff" fill-opacity=".42" stroke="#fff" stroke-opacity=".2" stroke-width="30" stroke-linejoin="round"/>`,
  },
  // A curve with its anchor points and handles.
  'pixel-vector': {
    bg: ['#ffb057', '#e85a1c'],
    glyph: `
      <path d="M262 718C262 420 420 306 762 306" fill="none" stroke="#fff" stroke-width="72" stroke-linecap="round"/>
      <path d="M352 306h316" stroke="#fff" stroke-opacity=".6" stroke-width="26"/>
      <circle cx="352" cy="306" r="44" fill="#fff" fill-opacity=".75"/>
      <circle cx="668" cy="306" r="44" fill="#fff" fill-opacity=".75"/>
      <rect x="458" y="252" width="108" height="108" rx="26" fill="#fff"/>
      <rect x="196" y="664" width="132" height="132" rx="32" fill="#fff"/>
      <rect x="710" y="252" width="108" height="108" rx="26" fill="#fff"/>`,
  },
  // A clock turned back.
  'pixel-recovery': {
    bg: ['#b6e56a', '#4f9b2f'],
    glyph: `
      <path d="M300 372a252 252 0 1 1-40 200" fill="none" stroke="#fff" stroke-width="72" stroke-linecap="round"/>
      <path d="M232 244l40 180 180-36z" fill="#fff"/>
      <path d="M512 372v150l104 66" fill="none" stroke="#fff" stroke-width="60" stroke-linecap="round" stroke-linejoin="round"/>`,
  },
  'pixel-notes': {
    bg: ['#ffd95a', '#e59a12'],
    glyph: `
      <path d="M318 236h296l120 120v432H318z" fill="#fff"/>
      <path d="M614 236v120h120z" fill="#e59a12" fill-opacity=".45"/>
      <path d="M394 456h264M394 552h264M394 648h170" stroke="#d98e0c" stroke-width="46" stroke-linecap="round"/>`,
  },
  'pixel-qr': {
    bg: ['#a996ff', '#5b41d6'],
    glyph: `
      <path fill="#fff" fill-rule="evenodd" d="M230 230h220v220H230zM286 286v108h108V286zM574 230h220v220H574zM630 286v108h108V286zM230 574h220v220H230zM286 630v108h108V630z"/>
      <path fill="#fff" d="M574 574h96v96h-96zM698 698h96v96h-96zM574 726h68v68h-68zM726 574h68v68h-68z"/>`,
  },
  'pixel-inspector': {
    bg: ['#55d3ee', '#1480a8'],
    glyph: `
      <circle cx="466" cy="466" r="190" fill="none" stroke="#fff" stroke-width="66"/>
      <path d="M606 606l170 170" stroke="#fff" stroke-width="84" stroke-linecap="round"/>
      <path d="M386 430h160M386 502h112" stroke="#fff" stroke-width="40" stroke-linecap="round"/>`,
  },
  'pixel-photo': {
    bg: ['#5ee0b4', '#14856a'],
    glyph: `
      <rect x="222" y="300" width="580" height="424" rx="56" fill="#fff"/>
      <path d="M386 300l38-64h176l38 64z" fill="#fff"/>
      <circle cx="512" cy="512" r="128" fill="#14856a"/>
      <circle cx="512" cy="512" r="70" fill="#5ee0b4"/>`,
  },
  'pixel-subtitles': {
    bg: ['#f58aae', '#b92f62'],
    glyph: `
      <rect x="212" y="262" width="600" height="452" rx="60" fill="#fff"/>
      <path d="M312 714l-20 90 120-90z" fill="#fff"/>
      <path d="M302 540h190M556 540h166M302 620h120M486 620h236" stroke="#b92f62" stroke-width="44" stroke-linecap="round"/>`,
  },
  'pixel-slides': {
    bg: ['#ffb95c', '#d96a0c'],
    glyph: `
      <rect x="212" y="262" width="600" height="390" rx="44" fill="#fff"/>
      <path d="M512 652v110M412 790h200" stroke="#fff" stroke-width="52" stroke-linecap="round"/>
      <path d="M322 560V470M436 560V382M550 560V432M664 560V350" stroke="#d96a0c" stroke-width="64" stroke-linecap="round"/>`,
  },
  'pixel-font': {
    bg: ['#c98af5', '#7d34b8'],
    glyph: `
      <path d="M330 760L512 264l182 496M394 590h236" fill="none" stroke="#fff" stroke-width="76" stroke-linecap="round" stroke-linejoin="round"/>
      <path fill="#fff" d="M188 724h92v92h-92zM744 724h92v92h-92z"/>`,
  },
  'pixel-publisher': {
    bg: ['#f07070', '#b02b35'],
    glyph: `
      <rect x="272" y="212" width="480" height="600" rx="40" fill="#fff"/>
      <path d="M352 318h320" stroke="#b02b35" stroke-width="72" stroke-linecap="round"/>
      <path fill="#f07070" d="M340 420h344v150H340z"/>
      <path d="M352 644h120M352 724h120M552 644h120M552 724h120" stroke="#b02b35" stroke-width="36" stroke-linecap="round"/>`,
  },
  'pixel-comic': {
    bg: ['#ffdc4a', '#e0a200'],
    glyph: `
      <path fill="#fff" d="M222 222h270v330H222zM532 222h270v190H532zM532 452h270v350H532zM222 592h270v210H222z"/>
      <path fill="#e0a200" d="M262 262h190v110H330l-40 50 8-50h-36z"/>`,
  },
  'pixel-code': {
    bg: ['#5ab0ff', '#1763b5'],
    glyph: `
      <rect x="212" y="262" width="600" height="500" rx="56" fill="#10263f"/>
      <path d="M380 412l-90 100 90 100M644 412l90 100-90 100" fill="none" stroke="#fff" stroke-width="56" stroke-linecap="round" stroke-linejoin="round"/>
      <path d="M560 392l-96 240" stroke="#7cc4ff" stroke-width="52" stroke-linecap="round"/>`,
  },
  'pixel-mockup': {
    bg: ['#9b7cff', '#5b35c9'],
    glyph: `
      <rect x="322" y="202" width="380" height="620" rx="64" fill="#fff"/>
      <rect x="372" y="292" width="280" height="190" rx="28" fill="#cdbfff"/>
      <path d="M392 552h240M392 622h160" stroke="#5b35c9" stroke-width="36" stroke-linecap="round"/>
      <rect x="372" y="676" width="280" height="80" rx="40" fill="#7d5af0"/>`,
  },
  'pixel-texture': {
    bg: ['#44d6ac', '#10805f'],
    glyph: `
      <rect x="232" y="232" width="560" height="560" rx="64" fill="#fff"/>
      <path fill="#28b48c" d="M282 282h220v120H282zM532 282h210v120H532zM282 432h100v120H282zM412 432h220v120H412zM662 432h80v120h-80zM282 582h220v160H282zM532 582h210v160H532z"/>`,
  },
  'pixel-cad': {
    bg: ['#6cc6e4', '#2a7590'],
    glyph: `
      <path d="M262 762V262l500 500z" fill="#fff"/>
      <path d="M372 652V520l132 132z" fill="#2a7590"/>
      <path d="M262 362h60M262 462h90M262 562h60M262 662h90" stroke="#2a7590" stroke-width="28" stroke-linecap="round"/>`,
  },
  'pixel-engine': {
    bg: ['#72dd72', '#2a8a3a'],
    glyph: `
      <rect x="212" y="322" width="600" height="380" rx="190" fill="#fff"/>
      <path d="M362 432v160M282 512h160" stroke="#2a8a3a" stroke-width="60" stroke-linecap="round"/>
      <circle cx="622" cy="552" r="42" fill="#2a8a3a"/><circle cx="702" cy="472" r="42" fill="#2a8a3a"/>`,
  },
  'pixel-recorder': {
    bg: ['#ff6478', '#b81f40'],
    glyph: `
      <circle cx="512" cy="512" r="270" fill="none" stroke="#fff" stroke-width="56"/>
      <circle cx="512" cy="512" r="150" fill="#fff"/>`,
  },
  'pixel-live': {
    bg: ['#bd78ff', '#7028b0'],
    glyph: `
      <circle cx="512" cy="512" r="80" fill="#fff"/>
      <path d="M382 382a184 184 0 0 0 0 260M642 382a184 184 0 0 1 0 260M302 302a296 296 0 0 0 0 420M722 302a296 296 0 0 1 0 420" fill="none" stroke="#fff" stroke-width="56" stroke-linecap="round"/>`,
  },
  // The applications in one place.
  'pixel-hub': {
    bg: ['#2b2e3d', '#0f1016'],
    extra: grad('a', '#ff9466', '#e8365d') + grad('b', '#3fe0a5', '#0a8f7a') + grad('c', '#62a6ff', '#4a3fe0') + grad('d', '#ffd25a', '#f2751a'),
    glyph: `
      <rect x="232" y="232" width="262" height="262" rx="76" fill="url(#a)"/>
      <rect x="530" y="232" width="262" height="262" rx="131" fill="url(#b)"/>
      <rect x="232" y="530" width="262" height="262" rx="131" fill="url(#c)"/>
      <rect x="530" y="530" width="262" height="262" rx="76" fill="url(#d)"/>`,
  },
  // Brand mark: a P built from a stem and a bowl, with one detached pixel.
  pixel: {
    bg: ['#2b2e3d', '#0f1016'],
    extra: grad('a', '#ff9466', '#e8365d'),
    glyph: `
      <path d="M300 232h228c134 0 232 92 232 214s-98 214-232 214h-92v-132h88c56 0 96-34 96-82s-40-82-96-82h-88v296c0 38-30 68-68 68s-68-30-68-68V300c0-38 30-68 68-68z" fill="#fff"/>
      <rect x="436" y="702" width="126" height="126" rx="34" fill="url(#a)"/>`,
  },
};

// shape: 'icon' (rounded, with margin), 'square' (full bleed, iOS),
// 'foreground' / 'background' (Android adaptive layers).
function svg(name, shape) {
  const { bg, glyph, extra = '' } = ICONS[name];
  const defs = `<defs>${grad('bg', ...bg, 0.6, 1)}${extra}
    <radialGradient id="shine" cx=".25" cy="0" r="1"><stop offset="0" stop-color="#fff" stop-opacity=".28"/><stop offset=".6" stop-color="#fff" stop-opacity="0"/></radialGradient>
    <filter id="lift" x="-30%" y="-30%" width="160%" height="170%"><feDropShadow dx="0" dy="18" stdDeviation="22" flood-color="#000" flood-opacity=".28"/></filter></defs>`;
  const tile = (x, size, radius) =>
    `<rect x="${x}" y="${x}" width="${size}" height="${size}" rx="${radius}" fill="url(#bg)"/><rect x="${x}" y="${x}" width="${size}" height="${size}" rx="${radius}" fill="url(#shine)"/>`;
  const art = `<g filter="url(#lift)">${glyph}</g>`;
  let body;
  if (shape === 'icon') body = `${tile(40, 944, 216)}<rect x="42" y="42" width="940" height="940" rx="214" fill="none" stroke="#fff" stroke-opacity=".14" stroke-width="4"/>${art}`;
  else if (shape === 'square') body = tile(0, 1024, 0) + art;
  else if (shape === 'background') body = tile(0, 1024, 0);
  // Android shows the central two thirds of the adaptive canvas.
  else body = `<g transform="translate(512 512) scale(.72) translate(-512 -512)">${art}</g>`;
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">${defs}${body}</svg>\n`;
}

function ico(images) {
  const head = Buffer.alloc(6 + 16 * images.length);
  head.writeUInt16LE(1, 2);
  head.writeUInt16LE(images.length, 4);
  let offset = head.length;
  images.forEach(([size, png], i) => {
    const e = 6 + 16 * i;
    head.writeUInt8(size % 256, e);
    head.writeUInt8(size % 256, e + 1);
    head.writeUInt16LE(1, e + 4);
    head.writeUInt16LE(32, e + 6);
    head.writeUInt32LE(png.length, e + 8);
    head.writeUInt32LE(offset, e + 12);
    offset += png.length;
  });
  return Buffer.concat([head, ...images.map(([, png]) => png)]);
}

(async () => {
  const browser = await chromium.launch();
  const page = await browser.newPage();
  async function render(name, shape, size) {
    await page.setViewportSize({ width: size, height: size });
    const data = Buffer.from(svg(name, shape)).toString('base64');
    await page.setContent(`<body style="margin:0"><img width="${size}" height="${size}" src="data:image/svg+xml;base64,${data}">`);
    await page.locator('img').evaluate((i) => i.decode());
    return page.screenshot({ omitBackground: true });
  }
  for (const name of Object.keys(ICONS)) {
    fs.writeFileSync(path.join(out, `${name}.svg`), svg(name, 'icon'));
    fs.writeFileSync(path.join(web, `${name}.svg`), svg(name, 'icon'));
    fs.writeFileSync(path.join(out, `${name}.png`), await render(name, 'icon', 256));
    fs.writeFileSync(path.join(out, `${name}-1024.png`), await render(name, 'icon', 1024));
    fs.writeFileSync(path.join(out, `${name}-square.png`), await render(name, 'square', 1024));
    fs.writeFileSync(path.join(out, `${name}-foreground.png`), await render(name, 'foreground', 432));
    fs.writeFileSync(path.join(out, `${name}-background.png`), await render(name, 'background', 432));
    const sizes = [];
    for (const size of [16, 32, 48, 64, 256]) sizes.push([size, await render(name, 'icon', size)]);
    fs.writeFileSync(path.join(out, `${name}.ico`), ico(sizes));
  }
  await browser.close();
})();
