// The desktop app itself (not a browser): starts it on a virtual screen, joins
// through the invitation in the name it was started under, sends, shows a
// preview, closes its window and stays running.
//   xvfb-run -a dbus-run-session node app/tests/app.mjs [screenshot folder]
// Needs WebKitWebDriver (package webkit2gtk-driver).
import { spawn, execFileSync } from 'node:child_process';
import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';
import assert from 'node:assert/strict';

const root = path.resolve(import.meta.dirname, '../..');
const bin = (n) => path.join(root, 'target/debug', n);
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'reliquary-app-'));
const data = path.join(tmp, 'server');
const home = path.join(tmp, 'home');
const port = 18490;
const kids = [];
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const admin = (...a) => execFileSync(bin('reliquary'), ['--data', data, ...a], { encoding: 'utf8' });
async function until(what, f) {
  let last;
  for (let i = 0; i < 200; i++) {
    try { last = await f(); if (last) return last; } catch (e) { last = e.message; }
    await wait(100);
  }
  throw new Error(`waited for ${what}; last: ${last}`);
}
async function wd(method, url, body) {
  const r = await fetch(`http://127.0.0.1:${port + 1}${url}`, { method, body: body && JSON.stringify(body) });
  const v = (await r.json()).value;
  if (!r.ok) throw new Error(`${url}: ${JSON.stringify(v).slice(0, 300)}`);
  return v;
}
try {
  admin('init', '--url', `http://127.0.0.1:${port}`, '--organiser', 'Mike');
  const toml = path.join(data, 'reliquary.toml');
  fs.writeFileSync(toml, fs.readFileSync(toml, 'utf8').replace('127.0.0.1:8460"', `127.0.0.1:${port}"`).replace('keep_free_gb = 50', 'keep_free_gb = 0'));
  kids.push(spawn(bin('reliquary'), ['--data', data, 'serve'], { stdio: 'ignore' }));
  await until('the server', () => fetch(`http://127.0.0.1:${port}/health`));
  for (const d of ['Pictures', 'Documents', 'Desktop']) fs.mkdirSync(path.join(home, d), { recursive: true });
  // the app's own icon makes a fine photo
  const old = new Date('2020-05-05');
  for (let i = 0; i < 3; i++) {
    const p = path.join(home, 'Pictures', `photo ${i}.png`);
    fs.writeFileSync(p, Buffer.concat([fs.readFileSync(path.join(root, 'app/src-tauri/icons/icon.png')), Buffer.from(`${i}`)]));
    fs.utimesSync(p, old, old);
  }
  const code = admin('invite', 'Maria').match(/\/join\/([\w-]+)/)[1];
  const env = {
    ...process.env, HOME: home, XDG_CONFIG_HOME: path.join(home, '.config'), XDG_DATA_HOME: path.join(home, '.local/share'), XDG_CACHE_HOME: path.join(home, '.cache'),
    RELIQUARY_APP_DATA: path.join(tmp, 'app'), APPIMAGE: `/x/Family archive setup (${code} at 127.0.0.1=${port}).AppImage`, TAURI_WEBVIEW_AUTOMATION: 'true', GDK_BACKEND: 'x11', WEBKIT_DISABLE_COMPOSITING_MODE: '1',
  };
  kids.push(spawn('WebKitWebDriver', [`--port=${port + 1}`], { env, stdio: 'ignore' }));
  await until('the driver', () => fetch(`http://127.0.0.1:${port + 1}/status`));
  const { sessionId } = await wd('POST', '/session', { capabilities: { alwaysMatch: { 'webkitgtk:browserOptions': { binary: bin('reliquary-app'), args: [] } } } });
  const s = `/session/${sessionId}`;
  const js = (script, ...args) => wd('POST', `${s}/execute/sync`, { script, args });
  const text = () => js('return document.body.innerText');
  const has = (t) => until(`"${t}"`, async () => (await text()).includes(t)).catch(async (e) => { throw new Error(`${e.message}\n--- window:\n${await text()}\n${await js('return location.href')}`); });
  const press = (t) => until(`the button "${t}"`, () => js('const b=[...document.querySelectorAll("button")].find(b=>b.innerText.includes(arguments[0])&&!b.disabled); if(b) b.click(); return !!b', t));
  const shot = async (n) => { if (process.argv[2]) fs.writeFileSync(path.join(process.argv[2], `app-${n}.png`), Buffer.from(await wd('GET', `${s}/screenshot`), 'base64')); };

  await has("Hello, Maria. You're in."); // nobody typed or pasted anything
  await shot('welcome');
  await press('Continue');
  await press("I'll choose the folders myself");
  await press('Pictures');
  await has('Who should see what is in Pictures?');
  await press('The whole family');
  await has('3 items from Pictures will be added');
  await press('Show the folders inside');
  await press('Look inside');
  await press('Open');
  await until('previews', () => js('const i=[...document.querySelectorAll(".tile img")]; return i.length===3 && i.every(x=>x.naturalWidth>0)'));
  await shot('previews');
  await press('Back');
  await press('Back to the report');
  await press('Add 3 items');
  await has('3 items from Pictures are safe in the family archive');
  await shot('done');
  assert.match(admin('status'), /Maria: 3 items safe/);
  // the page is shut in: no outside addresses, no other commands
  assert.equal(await js('return fetch("https://example.org").then(()=>"open",()=>"shut")'), 'shut');
  assert.equal(await js('return window.__TAURI__.core.invoke("plugin:opener|open_path",{path:"/etc"}).then(()=>"open",()=>"shut")'), 'shut');
  console.log('app: joined from its own name, sent, previewed, shut in');
} catch (e) {
  console.error('FAILED', e.message);
  process.exitCode = 1;
} finally {
  for (const k of kids) k.kill('SIGKILL');
  try { execFileSync('pkill', ['-f', `${bin('reliquary-app')}`]); } catch { /* gone already */ }
  fs.rmSync(tmp, { recursive: true, force: true });
}
