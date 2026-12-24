// Draws the icons: node app/icons.mjs (needs Playwright's browser)
import { createRequire } from 'node:module';
import * as fs from 'node:fs';
const { chromium } = createRequire(import.meta.url)('playwright');
const dir = new URL('./src-tauri/icons/', import.meta.url).pathname;
// a small casket with an arched lid
const casket = (bg, fg) => `<rect x="16" y="16" width="480" height="480" rx="112" fill="${bg}"/>
  <path d="M112 236a144 116 0 0 1 288 0z" fill="${fg}"/><path d="M112 262h110v26a34 34 0 0 0 68 0v-26h110v112a26 26 0 0 1-26 26H138a26 26 0 0 1-26-26z" fill="${fg}"/><circle cx="256" cy="284" r="16" fill="${fg}"/>`;
const badge = (c, mark) => `<circle cx="376" cy="376" r="124" fill="${c}" stroke="#fff" stroke-width="22"/>${mark}`;
const W = 'stroke="#fff" stroke-width="40" stroke-linecap="round" stroke-linejoin="round" fill="none"';
const T = '#0B6E69';
const icons = {
  app: casket(T, '#fff'),
  calm: casket(T, '#fff'),
  moving: casket(T, '#fff') + badge('#1B6FB8', `<path d="M376 436V320M324 368l52-52 52 52" ${W}/>`),
  wait: casket(T, '#fff') + badge('#C96A00', '<circle cx="376" cy="376" r="40" fill="#fff"/>'),
  warning: casket(T, '#fff') + badge('#B3261E', `<path d="M376 312v76" ${W}/><circle cx="376" cy="442" r="24" fill="#fff"/>`),
  paused: casket('#6B7A85', '#fff') + badge('#6B7A85', `<path d="M348 326v100M404 326v100" ${W}/>`),
};
const b = await chromium.launch();
for (const [n, s] of Object.entries(icons)) {
  const size = n === 'app' ? 1024 : 64;
  const p = await b.newPage({ viewport: { width: size, height: size } });
  await p.setContent(`<body style="margin:0"><svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 512 512" style="display:block">${s}</svg>`);
  fs.writeFileSync(`${dir}${n === 'app' ? 'source' : `tray-${n}`}.png`, await p.screenshot({ omitBackground: true }));
}
await b.close();
