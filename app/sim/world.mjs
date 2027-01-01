// A small make-believe world for simulated people: a server, one computer for
// each of them with a lifelike home folder, a desktop with a message from the
// organiser on it, and a clock that can jump ahead by days. The server, the
// engine, the invitation page and the window are the real ones. The desktop,
// the download and Windows' blue box are imitations.
//
// A person here can only do what a person can: see what is on the part of the
// window that shows, scroll, press, tick, type, close the window, and wait.
import { createRequire } from 'node:module';
import { spawn, execFileSync } from 'node:child_process';
import { deflateSync, crc32 } from 'node:zlib';
import { DatabaseSync } from 'node:sqlite';
import { createHash } from 'node:crypto';
import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';

const { chromium } = createRequire(import.meta.url)('playwright');
const root = path.resolve(import.meta.dirname, '../..');
const bin = (n) => path.join(root, 'target/debug', n);
const DAY = 86400;
const nap = (ms) => new Promise((r) => setTimeout(r, ms));
const html = (s) => String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);
const ORGANISER = 'Mike';

/** A picture large enough to count as a photo, different for each seed. */
function photo(seed) {
  const [w, h] = [420, 300];
  const raw = Buffer.alloc((w * 3 + 1) * h);
  const sky = [90 + (seed * 37) % 120, 140 + (seed * 17) % 90, 200];
  let r = seed * 7919 + 1;
  for (let y = 0; y < h; y++)
    for (let x = 0; x < w; x++) {
      const o = y * (w * 3 + 1) + 1 + x * 3;
      const hill = y > 170 + 40 * Math.sin((x + seed * 31) / 60);
      const c = hill ? [60 + (seed * 13) % 60, 120 + (seed * 7) % 70, 60] : sky.map((v) => Math.min(255, v + y / 4));
      r = (r * 1103515245 + 12345) & 0x7fffffff; // grain, as a real photo has: without it the file is too small to be taken for one
      for (let k = 0; k < 3; k++) raw[o + k] = c[k] ^ ((r >> (k * 5 + 8)) & 15);
    }
  const chunk = (t, d) => {
    const b = Buffer.concat([Buffer.from(t), d]);
    const n = Buffer.alloc(4); n.writeUInt32BE(d.length);
    const c = Buffer.alloc(4); c.writeUInt32BE(crc32(b) >>> 0);
    return Buffer.concat([n, b, c]);
  };
  const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(w, 0); ihdr.writeUInt32BE(h, 4); ihdr[8] = 8; ihdr[9] = 2;
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ihdr), chunk('IDAT', deflateSync(raw, { level: 1 })), chunk('IEND', Buffer.alloc(0))]);
}

// ------------------------------------------------------------ what people have

/** Each file with what its owner would want, if asked: 'family' (everyone may
 *  have it), 'private' (kept safe, but not for everyone) or 'never'. */
function belongings(kind, seed) {
  const v = [];
  const pics = (dir, n, day, want = 'family', name = 'IMG_') => { for (let i = 0; i < n; i++) v.push([`${dir}/${name}${String(1000 + seed * 100 + i)}.png`, photo(seed * 1000 + v.length), day, want]); };
  const paper = (p, want, day = '2023-03-02') => v.push([p, `${p}\n\nWritten by hand for a simulation, ${seed}.\n`, day, want]);
  pics('Pictures/2019 Portugal', 14, '2019-08-03');
  pics('Pictures/Christmas 2022', 9, '2022-12-25');
  pics('Pictures/Garden', 6, '2024-05-19');
  for (const p of ['Letters/Letter to the council.docx', 'Recipes/Plum cake.docx', 'Recipes/Soup.docx', 'Family/Family tree.xlsx']) paper(`Documents/${p}`, 'private');
  for (const p of ['Bank/Bank statement January.pdf', 'Bank/Bank statement February.pdf', 'Tax/Tax return 2023.pdf', 'Health/Results from the hospital.pdf']) paper(`Documents/${p}`, 'private');
  v.push(['Downloads/setup_printer.exe', 'MZ', '2024-01-10', 'never'], ['Downloads/flyer.pdf', 'flyer', '2024-02-10', 'never']);
  if (kind !== 'plain') {
    paper('Documents/passwords.txt', 'never');
    pics('Pictures/Private', 5, '2023-07-07', 'never', 'DSC_');
    pics('Pictures/Screenshots', 12, '2024-03-03', 'never', 'Screenshot_');
  }
  if (kind === 'lots') {
    for (let y = 2008; y < 2019; y++) pics(`Pictures/${y}`, 30, `${y}-06-01`);
    for (let i = 0; i < 40; i++) paper(`Documents/Work/Report ${i}.docx`, 'private');
  }
  return v;
}

// ------------------------------------------------------------ the world

export class World {
  static async open(base = 18700) {
    const w = new World();
    w.base = base;
    w.tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'reliquary-sim-'));
    w.data = path.join(w.tmp, 'server');
    w.clock = path.join(w.tmp, 'clock');
    w.kids = [];
    w.people = [];
    // it begins at ten in the morning
    const now = Date.now() / 1000;
    w.ahead = Math.ceil((Math.ceil(now / DAY) * DAY + 10 * 3600 - now));
    w.began = w.now();
    w.setClock();
    w.admin('init', '--url', `http://127.0.0.1:${base}`, '--organiser', ORGANISER);
    const toml = path.join(w.data, 'reliquary.toml');
    fs.writeFileSync(toml, fs.readFileSync(toml, 'utf8').replace('127.0.0.1:8460"', `127.0.0.1:${base}"`).replace('keep_free_gb = 50', 'keep_free_gb = 0').replace('contact = ""', `contact = "Call ${ORGANISER} on 555 0142"`));
    for (const f of ['Reliquary-setup.exe', 'Reliquary.AppImage']) fs.writeFileSync(path.join(w.data, 'app', f), 'an imitation');
    w.run('reliquary', ['--data', w.data, 'serve']);
    await w.up(`http://127.0.0.1:${base}/health`);
    w.browser = await chromium.launch();
    return w;
  }
  env() {
    return { ...process.env, TZ: 'UTC', LD_PRELOAD: '/usr/lib/x86_64-linux-gnu/faketime/libfaketimeMT.so.1', FAKETIME_TIMESTAMP_FILE: this.clock, FAKETIME_NO_CACHE: '1', NO_FAKE_STAT: '1', DONT_FAKE_MONOTONIC: '1', FAKETIME_DONT_FAKE_MONOTONIC: '1', RELIQUARY_SIM: '1' };
  }
  setClock() { const t = `${this.clock}.new`; fs.writeFileSync(t, `+${Math.round(this.ahead)}`); fs.renameSync(t, this.clock); }
  now() { return Date.now() / 1000 + (this.ahead || 0); }
  day() { return Math.floor((this.now() - this.began) / DAY); }
  run(name, args) { const k = spawn(bin(name), args, { stdio: ['ignore', 'ignore', fs.openSync(path.join(this.tmp, `${name}.log`), 'a')], env: this.env() }); this.kids.push(k); return k; }
  admin(...a) { return execFileSync(bin('reliquary'), ['--data', this.data, ...a], { encoding: 'utf8', env: this.env() }); }
  async up(url) {
    for (let i = 0; i < 400; i++) { try { return await fetch(url); } catch { await nap(50); } }
    throw new Error(`${url} did not start`);
  }
  /** One day later, at ten in the morning. */
  async nextDay() {
    const t = this.now();
    this.ahead += (Math.floor(t / DAY) + 1) * DAY + 10 * 3600 - t;
    this.setClock();
    this.admin('daily');
    await Promise.all(this.people.map((p) => p.wake()));
    await nap(700);
  }
  async add(name, kind = 'plain') {
    const p = new Person(this, name, kind, this.people.length);
    this.people.push(p);
    await p.begin();
    return p;
  }
  sql(q, ...a) { const d = new DatabaseSync(path.join(this.data, 'catalogue.sqlite'), { readOnly: true }); try { return d.prepare(q).all(...a); } finally { d.close(); } }
  /** What the organiser would have to read. */
  letters() {
    const d = path.join(this.data, 'unsent');
    return fs.existsSync(d) ? fs.readdirSync(d).sort().map((f) => fs.readFileSync(path.join(d, f), 'utf8')) : [];
  }
  async close() {
    await this.browser?.close();
    for (const k of this.kids) k.kill('SIGKILL');
    fs.rmSync(this.tmp, { recursive: true, force: true });
  }
}

// ------------------------------------------------------------ one person's computer

const DESK_CSS = `body{margin:0;height:100vh;background:#2f6c8f;font:17px/1.5 system-ui,sans-serif;color:#16222b}
.msg{position:absolute;left:230px;top:40px;width:540px;background:#fff;border-radius:10px;padding:18px 22px;white-space:pre-wrap;max-height:560px;overflow:auto}
.ic{position:absolute;left:30px;width:150px;text-align:center}.ic button{all:unset;cursor:pointer;color:#fff;font-weight:600}.ic button::before{content:'';display:block;width:58px;height:58px;margin:0 auto 6px;border-radius:12px;background:#0b6e69}
.bar{position:fixed;left:0;right:0;bottom:0;background:#10222e;color:#fff;padding:9px 18px;text-align:right}
.toast{position:fixed;right:16px;bottom:58px;width:330px;background:#1d2b35;color:#fff;border-radius:8px;padding:14px 16px}.toast button{all:unset;cursor:pointer;display:block}
.blue{position:absolute;inset:110px 130px auto;background:#0b5cad;color:#fff;padding:28px;min-height:280px}.blue button,.dl button{font:inherit;padding:6px 16px;margin-right:12px}.dl{position:absolute;right:30px;top:20px;width:380px;background:#fff;border-radius:8px;padding:16px}a{color:#0b5cad}`;

export class Person {
  constructor(world, name, kind, n) {
    Object.assign(this, { world, name, kind, n, view: 'desk', toast: null, installed: false, toldTray: false, log: [], secs: 0, presses: 0, icloud: 0, opened: [] });
    this.port = world.base + 1 + n;
    this.home = path.join(world.tmp, `home${n}`);
    this.want = new Map();
    this.made = new Map();
  }
  async begin() {
    for (const d of ['Pictures', 'Documents', 'Desktop', 'Videos', 'Downloads']) fs.mkdirSync(path.join(this.home, d), { recursive: true });
    for (const [p, body, day, want] of belongings(this.kind, this.n + 1)) this.put(p, body, want, Date.parse(`${day}T12:00:00Z`) / 1000);
    this.message = this.world.admin('invite', this.name).split('\n').filter((l) => l.startsWith('    ')).map((l) => l.slice(4)).join('\n').trim();
    this.link = this.message.match(/http\S+\/join\/[\w-]+/)[0];
    [this.around, this.win] = await Promise.all([this.newWindow(), this.newWindow()]);
    await this.draw();
  }
  /** The app's window is one, and everything around it another: as in life, the app's is hidden and comes back as it was. */
  get page() { return this.view === 'app' ? this.win : this.around; }
  async newWindow() {
    const page = await this.world.browser.newPage({ viewport: { width: 820, height: 688 }, userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36 Edg/140.0.0.0' });
    page.setDefaultTimeout(8000);
    await page.exposeFunction('simDesk', (what) => this.desk(what));
    await page.exposeFunction('simShell', (what, args) => this.shell(what, args));
    await page.addInitScript(([port, haste, ahead]) => {
      if (location.port !== String(port)) return;
      // the window has the world's clock too
      window.simAhead = ahead;
      const Real = Date;
      window.Date = class extends Real { constructor(...a) { if (a.length) super(...a); else super(Real.now() + window.simAhead * 1000); } static now() { return Real.now() + window.simAhead * 1000; } };
      const since = performance.now.bind(performance);
      performance.now = () => since() + (window.simAhead - ahead) * 1000;
      // for a crowd, the window's own waits are shortened
      if (haste > 1) { const t = window.setTimeout; window.setTimeout = (f, ms, ...a) => t(f, ms / haste, ...a); }
      const hear = {};
      window.simEmit = (e) => hear[e]?.({});
      window.__TAURI__ = {
        event: { listen: (e, f) => { hear[e] = f; } },
        core: {
          convertFileSrc: (p) => `/thumb/${p}`,
          async invoke(what, a = {}) {
            if (what !== 'call') return window.simShell(what, a);
            const r = await fetch('/call', { method: 'POST', body: JSON.stringify(a) });
            const v = await r.json();
            if (!r.ok) throw v;
            // most of the family has Windows
            return a.what === 'phone' ? { ...v, windows: true } : v;
          },
        },
      };
    }, [this.port, this.world.haste || 1, this.world.ahead]);
    return page;
  }
  /** A new or changed file, as if its owner had just put it there. */
  put(rel, body, want, at = this.world.now() - 600) {
    const f = path.join(this.home, rel);
    fs.mkdirSync(path.dirname(f), { recursive: true });
    fs.writeFileSync(f, body);
    fs.utimesSync(f, at, at);
    this.want.set(rel, want);
    this.made.set(rel, createHash('sha256').update(body).digest('hex'));
  }
  takePhotos(n, dir = 'Pictures/New') { const d = this.world.day(); for (let i = 0; i < n; i++) this.put(`${dir}/day ${d} no ${i + 1}.png`, photo(this.n * 7777 + d * 50 + i), 'family'); }
  /** Photos taken with the phone: they come to this computer only if iCloud was set up. */
  takeOnPhone(n) { const d = this.world.day(); if (this.phone) for (let i = 0; i < n; i++) this.put(`Pictures/iCloud Photos/Photos/IMG_${4100 + d * 20 + i}.png`, photo(95000 + this.n * 1000 + d * 20 + i), 'family'); }
  lose(rel) { fs.rmSync(path.join(this.home, rel)); this.want.delete(rel); }

  // ---------------------------------------------------- the desktop around the app

  async draw() {
    const date = new Date(this.world.now() * 1000).toLocaleString('en-GB', { weekday: 'long', day: 'numeric', month: 'long', hour: '2-digit', minute: '2-digit', timeZone: 'UTC' });
    const icon = this.installed ? `<div class=ic style="top:40px"><button onclick="simDesk('open')">Family archive</button></div>` : '';
    const body = {
      desk: `${icon}<div class=msg><p><b>Message from ${ORGANISER}</b></p>${html(this.message).replace(html(this.link), `<a class=big href="#" onclick="simDesk('link');return false">${html(this.link)}</a>`)}</div>`,
      downloaded: `<div class=dl><p>Downloads</p><p><b>Family archive setup.exe</b></p><button class=big onclick="simDesk('run')">Open file</button></div><div class=msg style="top:220px">(The invitation page is still open behind this.)\n\n<button onclick="simDesk('link')">Back to the page</button></div>`,
      blue: `<div class=blue><h2>Windows protected your PC</h2><p>Microsoft Defender SmartScreen prevented an unrecognised app from starting. Running this app might put your PC at risk.</p><p><a href="#" style="color:#fff" onclick="simDesk('more');return false">More info</a></p><p style="margin-top:80px;text-align:right"><button onclick="simDesk('dont')">Don't run</button></p></div>`,
      blue2: `<div class=blue><h2>Windows protected your PC</h2><p>Microsoft Defender SmartScreen prevented an unrecognised app from starting. Running this app might put your PC at risk.</p><p>App: Family archive setup.exe<br>Publisher: Unknown publisher</p><p style="margin-top:60px;text-align:right"><button onclick="simDesk('go')">Run anyway</button><button onclick="simDesk('dont')">Don't run</button></p></div>`,
      store: `<div class=msg>(The Microsoft Store: you get iCloud, sign in with your Apple account, type the code from your phone and switch on iCloud Photos.)\n\n<button onclick="simDesk('icloud')">Do all that</button> <button onclick="simDesk('open')">Not now, back to Family archive</button></div>`,
    }[this.view];
    if (!body) return;
    const toast = this.toast && this.view === 'desk' ? `<div class=toast><button class=big onclick="simDesk('toast')"><b>Family archive</b><br>${html(this.toast.text)}</button></div>` : '';
    await this.around.goto('about:blank');
    await this.around.setContent(`<!doctype html><html lang=en><style>${DESK_CSS}</style>${body}${toast}<div class=bar>${date}</div>`);
  }
  async desk(what) {
    const to = async (v) => { this.view = v; setTimeout(() => this.draw().catch(() => {}), 0); };
    if (what === 'link') { this.view = 'web'; setTimeout(() => this.around.goto(this.link).catch(() => {}), 0); return; }
    if (what === 'run') return to('blue');
    if (what === 'more') return to('blue2');
    if (what === 'dont') return to('desk');
    if (what === 'icloud') { this.icloud = this.world.day() + 1; this.view = 'app'; return; }
    if (what === 'go' && !this.installed) {
      this.installed = true;
      fs.writeFileSync(path.join(this.home, 'Desktop/Family archive.lnk'), '');
      this.app = this.world.run('reliquary-devbridge', [path.join(this.world.tmp, `app${this.n}`), this.home, path.join(root, 'app/ui'), String(this.port)]);
      await this.world.up(`http://127.0.0.1:${this.port}/`);
      await this.call('join', { link: this.link }).catch(() => {});
      this.toast = null;
      this.view = 'app';
      await this.win.goto(`http://127.0.0.1:${this.port}/`);
      return;
    }
    if (what === 'toast') { this.about = this.toast?.about ?? null; }
    this.toast = null;
    this.view = 'app';
    await this.win.evaluate((t) => { window.simAhead = t; window.simEmit('shown'); }, this.world.ahead);
  }
  async shell(what, a) {
    if (what === 'notice') { const t = this.about; this.about = null; return t || null; }
    if (what === 'hide_window') { setTimeout(() => this.away().catch(() => {}), 50); return null; }
    if (what === 'open_page') { this.opened.push(a.which); if (a.which === 'icloud') { this.view = 'store'; setTimeout(() => this.draw().catch(() => {}), 0); } return null; }
    if (what === 'open_item') { const at = await this.call('open', a.args); this.opened.push(String(at)); if (typeof at === 'string') await this.show(at); return null; }
    if (what === 'pick_folder') return path.join(this.home, 'Pictures');
    return null;
  }
  /** A folder or file opened in a window of its own, in front of the app's. */
  show(at) {
    const dir = fs.statSync(at).isDirectory();
    const inside = dir ? fs.readdirSync(at, { withFileTypes: true }).sort((a, b) => b.isDirectory() - a.isDirectory() || a.name.localeCompare(b.name)).map((x) => (x.isDirectory() ? `Folder: ${x.name}` : x.name)) : ['(The file, opened in its usual program.)'];
    return this.win.evaluate(([name, v]) => {
      document.getElementById('sim-folder')?.remove();
      const w = document.createElement('div');
      w.id = 'sim-folder';
      w.style.cssText = 'position:fixed;inset:30px 60px;background:#fff;color:#111;border:2px solid #333;padding:14px;overflow:auto;z-index:99;font:16px system-ui';
      const add = (t, x) => { const e = document.createElement(t); e.textContent = x; w.append(e); return e; };
      add('button', 'Close this window').onclick = () => w.remove();
      add('h3', name);
      for (const x of v) add('p', x).style.margin = '5px 0';
      document.body.append(w);
    }, [path.basename(at), inside]);
  }
  call(what, args = {}) { return fetch(`http://127.0.0.1:${this.port}/call`, { method: 'POST', body: JSON.stringify({ what, args }) }).then((r) => r.json()); }
  /** A new day: what the app has to say appears beside the clock. */
  async wake() {
    if (this.icloud && this.world.day() > this.icloud) { this.icloud = 0; this.phone = true; for (let i = 0; i < 20; i++) this.put(`Pictures/iCloud Photos/Photos/IMG_${4000 + i}.png`, photo(90000 + this.n * 100 + i), 'family'); }
    // yesterday's notice has gone
    this.toast = null;
    if (!this.installed) return void (this.view === 'desk' && (await this.draw()));
    await this.win.evaluate((t) => { window.simAhead = t; }, this.world.ahead);
    await this.call('status').catch(() => {});
    await nap(900);
    const n = await fetch(`http://127.0.0.1:${this.port}/notice?front=${this.view === 'app'}`).then((r) => r.json()).catch(() => null);
    if (n) { this.toast = { text: n.text, about: { who: n.who, about: n.about } }; this.log.push({ day: this.world.day(), toast: n.text }); }
    if (this.view === 'desk') await this.draw();
  }

  // ---------------------------------------------------- eyes

  /** What shows right now, from top to bottom. */
  async look() {
    await this.calm();
    return this.page.evaluate(() => {
      const H = innerHeight;
      const out = [];
      const seen = (e) => {
        const r = e.getBoundingClientRect();
        const s = getComputedStyle(e);
        if (r.width < 2 || r.height < 2 || s.visibility === 'hidden' || +s.opacity === 0) return null;
        // at least half of it, or a good piece of something long
        const shows = Math.min(r.bottom, H) - Math.max(r.top, 0);
        return shows >= Math.min(r.height / 2, 60) ? r : null;
      };
      const words = (e) => (e.innerText || '').replace(/\s+/g, ' ').trim();
      const add = (e, kind, text, more = {}) => { const r = seen(e); if (r && text) out.push({ kind, text, x: r.x + r.width / 2, y: (Math.max(r.top, 0) + Math.min(r.bottom, H)) / 2, top: r.top, left: r.left, px: parseFloat(getComputedStyle(e).fontSize), ...more }); };
      const walk = (e) => {
        if (e.hidden || e.getAttribute('aria-hidden') === 'true' || ['SCRIPT', 'STYLE'].includes(e.tagName)) return;
        const t = e.tagName;
        if (t === 'BUTTON' || t === 'A' || t === 'SUMMARY') return add(e, 'button', words(e), { big: e.classList.contains('big') || e.classList.contains('b'), on: e.getAttribute('aria-pressed') === 'true', off: e.disabled });
        if (t === 'INPUT' && e.type === 'checkbox') return add(e, 'tick', words(e.closest('label') || e.parentElement) || 'this one', { on: e.checked, off: e.disabled });
        if (t === 'INPUT' || t === 'TEXTAREA') return add(e, 'field', e.getAttribute('aria-label') || e.placeholder || words(e.labels?.[0] || e) || 'a field', { value: e.value });
        if (t === 'IMG') return add(e, 'picture', e.alt || 'a picture');
        // text of its own, with what is only dressed up inside it
const inner = [...e.children].filter((c) => !getComputedStyle(c).display.startsWith('inline') || c.matches('button,a,input,textarea,img') || c.querySelector('button,a,input,textarea,img'));
        if (!inner.length) return add(e, /^H[123]$/.test(t) ? 'heading' : 'text', words(e));
        for (const c of e.childNodes) {
          if (c.nodeType === 1) walk(c);
          else if (c.nodeType === 3 && c.textContent.trim()) { const r = document.createRange(); r.selectNode(c); const b = r.getBoundingClientRect(); if (b.bottom > 0 && b.top < H && b.height > 0) out.push({ kind: /^H[123]$/.test(t) ? 'heading' : 'text', text: c.textContent.replace(/\s+/g, ' ').trim(), x: b.x, y: b.y, top: b.top, left: b.left, px: parseFloat(getComputedStyle(e).fontSize) }); }
        }
      };
      walk(document.getElementById('sim-folder') || document.body);
      const d = document.documentElement;
      return { things: out.sort((a, b) => a.top - b.top || a.left - b.left), below: d.scrollHeight - scrollY - H > 24, above: scrollY > 24 };
    }).catch(async () => { await nap(300); return this.look(); });
  }
  /** Wait until nothing changes, as people do. */
  async calm() {
    let was = '';
    for (let i = 0; i < 40; i++) {
      const t = await this.page.evaluate(() => document.body.innerText + document.querySelectorAll('[data-held],[aria-busy]').length + scrollY).catch(() => String(i));
      if (t === was && !(await this.page.evaluate(() => !!document.querySelector('[data-held],[aria-busy]')).catch(() => true))) return;
      was = t;
      await nap(80);
    }
  }

  // ---------------------------------------------------- hands

  /** Press something seen. If the screen changed in between, the nearest thing of that name. */
  async press(thing) {
    const now = (await this.look()).things.filter((x) => x.kind === thing.kind && x.text === thing.text);
    const t = now.sort((a, b) => Math.abs(a.y - thing.y) + Math.abs(a.x - thing.x) - Math.abs(b.y - thing.y) - Math.abs(b.x - thing.x))[0];
    this.presses++;
    this.log.push({ day: this.world.day(), press: thing.text });
    if (!t || t.off) return false;
    const was = this.view;
    await this.page.mouse.click(t.x, t.y);
    await nap(150);
    // the download the invitation page starts
    if (was === 'web' && /^Get the app for/.test(t.text)) { this.view = 'downloaded'; await nap(300); await this.draw(); }
    if (this.view !== was) await nap(700);
    return true;
  }
  async type(thing, text) { await this.page.mouse.click(thing.x, thing.y); await this.page.keyboard.press('Control+A'); await this.page.keyboard.type(text); this.log.push({ day: this.world.day(), type: text }); }
  async scroll(down = true) { await this.page.mouse.move(410, 400); await this.page.mouse.wheel(0, down ? 520 : -520); await nap(250); }
  /** The × of the window. The first time, the app says that it goes on working. */
  async shut() {
    this.log.push({ day: this.world.day(), press: '×' });
    if (this.view === 'app' && !this.toldTray && (await this.call('status')).state !== 'new') { this.toldTray = true; await this.page.evaluate(() => window.simEmit('closing')); await nap(500); return; }
    if (this.view === 'app') return this.away();
    this.view = 'desk';
    await this.draw();
  }
  async away() {
    await this.win.evaluate(() => window.simEmit('hidden'));
    this.view = 'desk';
    await this.draw();
  }

  // ---------------------------------------------------- the truth, which no simulated person sees

  /** What became of this person's things, measured against what they want. */
  truth() {
    const has = new Map();
    for (const r of this.world.sql('SELECT f.path dir,s.path,s.level,s.hash,s.removed FROM sightings s JOIN folders f ON f.id=s.folder JOIN persons p ON p.id=s.person WHERE p.name=?', this.name)) {
      if (r.removed) continue;
      const rel = path.relative(this.home, path.join(r.dir, r.path));
      has.set(rel, { ...has.get(rel), level: r.level, hashes: [...(has.get(rel)?.hashes || []), r.hash] });
    }
    const o = { wanted: 0, safe: 0, missing: [], shownToAll: [], unwanted: [], };
    for (const [rel, want] of this.want) {
      const f = path.join(this.home, rel);
      if (!fs.existsSync(f)) continue;
      const h = has.get(rel);
      const whole = h && h.hashes.includes(createHash('sha256').update(fs.readFileSync(f)).digest('hex'));
      if (want !== 'never') { o.wanted++; whole ? o.safe++ : o.missing.push(rel); } else if (h) o.unwanted.push(rel);
      if (want !== 'family' && h?.level === 'family') o.shownToAll.push(rel);
    }
    // the promise above all others: the app never changes, moves or deletes a file
    o.harmed = [...this.made].filter(([rel, h]) => this.want.has(rel) && !(fs.existsSync(path.join(this.home, rel)) && createHash('sha256').update(fs.readFileSync(path.join(this.home, rel))).digest('hex') === h)).map((x) => x[0]);
    return o;
  }
}
