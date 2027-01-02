// The real window on the real engine and a real server, in a headless browser.
//   cargo build -p reliquary-server -p reliquary-devbridge && node app/tests/ui.mjs [wide|narrow] [folder for screenshots]
import { createRequire } from 'node:module';
import { spawn, execFileSync } from 'node:child_process';
import { deflateSync, crc32 } from 'node:zlib';
import { DatabaseSync } from 'node:sqlite';
import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';
import assert from 'node:assert/strict';

const { chromium } = createRequire(import.meta.url)('playwright');
const root = path.resolve(import.meta.dirname, '../..');
const bin = (n) => path.join(root, 'target/debug', n);
const wide = process.argv[2] !== 'narrow';
const shots = process.argv[3];
const base = wide ? 18460 : 18470;
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'reliquary-ui-'));
const data = path.join(tmp, 'server');
// RELIQUARY_WINE=1 runs the Windows engine instead, under Wine
const wine = !!process.env.RELIQUARY_WINE;
const local = (p) => (wine ? 'Z:' + p.replaceAll('/', '\\') : p);
const kids = [];

/** A colourful PNG large enough to count as a photo. */
function png(seed) {
  const [w, h] = [420, 300];
  const raw = Buffer.alloc((w * 3 + 1) * h);
  let r = seed * 7919 + 1;
  for (let y = 0; y < h; y++)
    for (let x = 0; x < w; x++) {
      r = (r * 1103515245 + 12345) & 0x7fffffff;
      const o = y * (w * 3 + 1) + 1 + x * 3;
      raw[o] = (seed * 40 + x / 3 + (r & 15)) & 255;
      raw[o + 1] = (seed * 90 + y / 2 + (r & 15)) & 255;
      raw[o + 2] = (seed * 20 + (x + y) / 4) & 255;
    }
  const chunk = (t, d) => {
    const b = Buffer.concat([Buffer.from(t), d]);
    const n = Buffer.alloc(4); n.writeUInt32BE(d.length);
    const c = Buffer.alloc(4); c.writeUInt32BE(crc32(b) >>> 0);
    return Buffer.concat([n, b, c]);
  };
  const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(w, 0); ihdr.writeUInt32BE(h, 4); ihdr[8] = 8; ihdr[9] = 2;
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ihdr), chunk('IDAT', deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]);
}
function put(file, body, day = '2020-06-14') {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, body);
  const t = new Date(`${day}T12:00:00Z`);
  fs.utimesSync(file, t, t);
}
const admin = (...a) => execFileSync(bin('reliquary'), ['--data', data, ...a], { encoding: 'utf8' });
const news = (said) => new DatabaseSync(path.join(data, 'catalogue.sqlite'), { readOnly: true }).prepare('SELECT text FROM news WHERE instr(text, ?)').get(said).text.split('\n')[0];
const invite = (...a) => admin('invite', ...a).match(/https?:\S+\/join\/[\w-]+/)[0];
async function up(url) {
  for (let i = 0; i < 600; i++) {
    try { await fetch(url); return; } catch { await new Promise((r) => setTimeout(r, 50)); }
  }
  throw new Error(`${url} did not start`);
}
function serve() {
  const k = spawn(bin('reliquary'), ['--data', data, 'serve'], { stdio: 'ignore' });
  kids.push(k);
  return k;
}
async function computer(name, port) {
  const home = path.join(tmp, name);
  for (const d of ['Pictures', 'Documents', 'Desktop', 'Videos', 'Downloads']) fs.mkdirSync(path.join(home, d), { recursive: true });
  const args = [local(path.join(home, 'app')), local(home), local(path.join(root, 'app/ui')), String(port)];
  const exe = path.join(root, 'target/x86_64-pc-windows-gnu/release/reliquary-devbridge.exe');
  kids.push(wine ? spawn('wine64', [exe, ...args], { stdio: ['ignore', 'inherit', 'ignore'], env: { HOME: process.env.HOME, PATH: '/usr/bin:/bin:/usr/lib/wine', DISPLAY: process.env.DISPLAY, WINEPREFIX: process.env.WINEPREFIX, WINEDEBUG: '-all' } }) : spawn(bin('reliquary-devbridge'), args, { stdio: 'inherit' }));
  await up(`http://127.0.0.1:${port}/`);
  return home;
}

let browser;
const errors = [];
/** Asks the engine directly, as the window does. */
const call = (port, what, args = {}) => fetch(`http://127.0.0.1:${port}/call`, { method: 'POST', body: JSON.stringify({ what, args }) }).then((r) => r.json());
async function until(what, f) {
  for (let i = 0; i < 400; i++) {
    const v = await f();
    if (v) return v;
    await new Promise((r) => setTimeout(r, 50));
  }
  throw new Error(`waited in vain for ${what}`);
}
/** `slow` holds every answer of the engine back by that many milliseconds. */
async function windowOf(port, slow = 0) {
  const page = await browser.newPage({ viewport: wide ? { width: 820, height: 900 } : { width: 390, height: 844 } });
  page.setDefaultTimeout(15000);
  page.on('pageerror', (e) => errors.push(e.message));
  page.on('console', (m) => { if (m.type() === 'error' && !/40[04]/.test(m.text())) errors.push(m.text()); });
  if (slow) await page.route('**/call', async (r) => { await new Promise((x) => setTimeout(x, slow)); await r.continue().catch(() => {}); });
  await page.goto(`http://127.0.0.1:${port}/`);
  const u = {
    page,
    h: (t) => page.locator('h2', { hasText: t }).waitFor(),
    b: (t) => page.getByRole('button', { name: t }).first().click(),
    text: () => page.locator('#app').innerText(),
    has: (t) => page.locator('#app').getByText(t).first().waitFor(),
    word: (t) => page.locator('#word', { hasText: t }).waitFor(),
    first: (t) => page.waitForFunction((t) => document.querySelector('.state h3')?.innerText === t, t),
    /** The four numbers of the report, once they are these. */
    async nums(want) {
      for (let i = 0; ; i++) {
        const got = (await page.locator('.rep .num').allInnerTexts()).slice(0, 4).join('/');
        if (got === want) return;
        if (i > 100) assert.equal(got, want);
        await page.waitForTimeout(50);
      }
    },
    async shot(n) {
      assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth), false, `${n} scrolls sideways`);
      if (shots) await page.screenshot({ path: path.join(shots, `${wide ? 'wide' : 'narrow'}-${n}.png`), fullPage: true });
    },
  };
  return u;
}

try {
  admin('init', '--url', `http://127.0.0.1:${base}`, '--organiser', 'Mike');
  const toml = path.join(data, 'reliquary.toml');
  fs.writeFileSync(toml, fs.readFileSync(toml, 'utf8').replace('127.0.0.1:8460"', `127.0.0.1:${base}"`).replace('keep_free_gb = 50', 'keep_free_gb = 0').replace('contact = ""', 'contact = "Call Mike on 555 0142"'));
  let server = serve();
  await up(`http://127.0.0.1:${base}/health`);
  browser = await chromium.launch();

  const maria = await computer('maria', base + 1);
  for (let i = 0; i < 9; i++) put(path.join(maria, 'Pictures/2019 Beach', `IMG_${2041 + i}.png`), png(i), i < 5 ? '2019-07-14' : '2019-07-15');
  for (let i = 0; i < 6; i++) put(path.join(maria, 'Pictures/Christmas/Eve', `eve ${i}.png`), png(20 + i), '2020-12-24');
  put(path.join(maria, 'Pictures/Screenshot 2020.png'), png(50));
  put(path.join(maria, 'Pictures/Thumbs.db'), 'x');
  const papers = ['Tax return 2019.pdf', 'Bank statement.pdf', 'Recipes.docx', 'Family tree.xlsx'];
  for (let i = 0; i < 14; i++) put(path.join(maria, 'Documents', i < 7 ? 'Letters' : 'Bills', `${i} ${papers[i % 4]}`), `paper ${i}`);

  // words are there before any script has run, and stay until the engine answers
  assert.ok((await (await fetch(`http://127.0.0.1:${base + 1}/`)).text()).includes('<h2 class="mid">Starting…</h2>'));
  const slow = await windowOf(base + 1, 1500);
  await slow.h('Starting…');
  await slow.has('Opening the family archive.');
  await slow.shot('00-starting');
  await slow.h('Welcome');
  await slow.page.close();
  // relatives read "add" and "look after"
  assert.ok(!/watch/i.test(fs.readFileSync(path.join(root, 'app/ui/app.js'), 'utf8').replaceAll('p.icloud_watched', '')), 'no "watch" in the words of the window');

  const m = await windowOf(base + 1);
  const status = () => call(base + 1, 'status');
  const fold = async (name, who = 0) => { const s = await status(); return (s.people ? s.people[who] : s).folders.find((f) => f.name === name); };
  // joining: a slip first, then the link inside a whole message
  await m.h('Welcome');
  await m.page.fill('input[name=link]', 'hello');
  await m.b('Join the family archive');
  await m.has('does not look like an invitation');
  // typed, as somebody would who has it on their phone
  const words = invite('Maria').split('/join/')[1].replaceAll('-', ' ');
  await m.page.fill('input[name=link]', `127.0.0.1:${base} ${words[0].toUpperCase()}${words.slice(1)}`);
  await m.b('Join the family archive');
  await m.h("Hello, Maria. You're in.");
  await m.has('Mike looks after the archive and can see everything in it');
  await m.b('Continue');
  await m.shot('01-start');
  await m.b('Look for my photos');
  await m.h('We found these on your computer');
  await m.shot('02-findings');
  assert.deepEqual(await m.page.locator('.found b').allInnerTexts(), ['Pictures', 'Documents', 'Photos on your phone']);
  await m.b('Show me Pictures');
  await m.page.waitForFunction(() => String(window.opened).replaceAll('\\', '/').endsWith('/Pictures'));
  assert.deepEqual(await m.page.locator('.found button[aria-pressed=true]').allInnerTexts(), ['The whole family', 'Only me and Mike']);
  await m.b('Add 2 collections');
  await m.h('should I show you what it is');
  await m.shot('03-ask');
  await m.b('Yes, ask me first');
  // no main screen in between: straight to the report of the smaller folder
  await m.h('14 items from Documents will be added, for only you and Mike.');
  await m.has('1 more folder after this one.');
  await m.has('Only you and Mike will be able to see these. Nothing has been sent yet.');
  await m.page.getByRole('button', { name: 'Add 14 items' }).getByText('Only for me and Mike').waitFor();
  await m.shot('04a-first');

  // documents come as a list, with their pointers
  await m.b('Show the folders inside');
  await m.page.locator('li', { hasText: 'Letters' }).getByRole('button', { name: 'Look inside' }).click();
  await m.has('Names that suggest something personal');
  await m.page.locator('.card', { hasText: 'Names that suggest' }).getByRole('button', { name: 'Open' }).click();
  await m.page.locator('.frow').first().waitFor();
  assert.equal(await m.page.locator('.frow').count(), 4);
  await m.shot('10-list');
  await m.b('‹ Back');
  await m.b('Back to the report');
  // a yes is for what was shown: one of them changes meanwhile, and nothing goes
  await m.nums('0/14/0/0');
  // (Wine does not pass on a removal made from outside it. Windows itself does: tried by hand on 2026-12-28.)
  if (!wine) {
    fs.rmSync(path.join(maria, 'Documents/Bills/9 Bank statement.pdf'));
    await until('the change to be noticed', async () => (await fold('Documents')).pending === 13);
    await m.b('Add 14 items');
    await m.word('Something changed while you were looking. Here it is again.');
    await m.h('13 items from Documents will be added');
    await m.shot('04b-changed');
    assert.equal((await fold('Documents')).phase, 1, 'nothing was agreed to');
    put(path.join(maria, 'Documents/Bills/9 Bank statement.pdf'), 'paper 9');
    await until('it to be back', async () => (await fold('Documents')).pending === 14);
  }
  await m.b('See why, or change it');
  await m.b('‹ Back');
  await m.h('14 items from Documents will be added');
  // a double click agrees to one folder only, however long the answer takes
  const held = async (r) => { if (r.request().postData().includes('"accept"')) await new Promise((x) => setTimeout(x, 1500)); await r.continue(); };
  await m.page.route('**/call', held);
  const yes = m.page.getByRole('button', { name: 'Add 14 items' });
  await yes.waitFor();
  await m.page.waitForFunction(() => !document.querySelector('button.big').disabled);
  await yes.dblclick();
  await m.page.locator('button.big[aria-busy]', { hasText: 'One moment…' }).waitFor();
  await m.h('15 items from Pictures will be added, for the whole family.');
  // for a moment the new screen takes no press at all
  assert.equal(await m.page.getByRole('button', { name: 'Add 15 items' }).isDisabled(), true, 'held for a moment');
  await m.page.getByRole('button', { name: 'Add 15 items' }).click({ force: true });
  await m.page.unroute('**/call', held);
  await m.has('You said yes to 14 items from Documents.');
  await m.has('Stop sending Documents');
  await m.page.waitForTimeout(1200);
  assert.equal((await fold('Pictures')).phase, 1, 'the second click agreed to nothing');
  assert.equal((await fold('Documents')).phase, 2);
  await m.shot('04c-next');

  // the review
  await m.nums('0/15/0/2');
  await m.b('Show the folders inside');
  await m.page.locator('li', { hasText: 'Christmas' }).locator('input').click();
  await m.page.waitForFunction(() => document.querySelectorAll('.rep .num')[2].innerText === '6');
  await m.b('Undo');
  await m.page.waitForFunction(() => document.querySelectorAll('.rep .num')[2].innerText === '0');
  await m.page.locator('li', { hasText: '2019 Beach' }).getByRole('button', { name: 'Look inside' }).click();
  await m.h('2019 Beach');
  await m.b('By kind of file');
  await m.has('Pictures');
  await m.shot('05-inside');
  await m.page.locator('.card', { hasText: 'Pictures' }).getByRole('button', { name: 'Open' }).click();
  await m.has('Showing 9 of 9');
  assert.equal(await m.page.locator('label.line').count(), 3, 'everything, and two days');
  await m.page.waitForFunction(() => [...document.querySelectorAll('.tile img')].filter((i) => i.naturalWidth > 0).length === 9);
  await m.page.locator('.tile input').nth(2).click();
  await m.page.locator('.tile.off').waitFor();
  assert.equal(await m.page.locator('label.line input').first().evaluate((e) => e.indeterminate), true, 'a dash for partly held');
  await m.shot('06-group');
  await m.page.locator('.tile .pic').nth(3).click();
  await m.page.waitForFunction(() => document.querySelector('.view img')?.naturalWidth > 0);
  await m.b('Hold this one back');
  await m.has('Put this one back');
  await m.shot('07-look');
  await m.b('Put this one back');
  await m.has('Hold this one back');
  await m.b('Only Mike may look over this file');
  await m.has('Only Mike looks over this file, never Claude.');
  await m.shot('07b-alone');
  await m.b('Claude may help again');
  await m.b('Only Mike may look over this file');
  await m.b('‹ Pictures');
  await m.b('‹ Back');
  await m.b('Back to the report');
  await m.nums('0/14/1/2');
  await m.has('IMG_2043.png in "2019 Beach"');
  await m.shot('08-report');
  await m.b('See why, or change it');
  await m.page.locator('label', { hasText: 'Screenshots' }).locator('input').click();
  await m.page.waitForTimeout(2200);
  await m.b('‹ Back');
  await m.nums('0/15/1/1');
  await m.b('Add 15 items');

  // the main screen: what was made safe is said and shown, with nothing to press
  await m.h('Our family archive');
  await m.has('15 items from Pictures are safe in the family archive');
  await m.has('They are kept for the whole family');
  await m.has('14 items from Documents are safe in the family archive');
  await m.has('Only you and Mike can see them');
  await m.page.waitForFunction(() => [...document.querySelectorAll('.done .strip img')].some((i) => i.naturalWidth > 0));
  await m.has(wine ? 'and 11 more.' : 'Bank statement.pdf and 11 more.'); // which three are named depends on what was put back above
  await m.shot('09-done');
  // and the phone is the next step, once
  await m.has('Next: the photos on your phone');
  await m.shot('09a-phone');
  await m.b('Not now');
  await m.word('Whenever you like');
  await m.page.locator('.step').waitFor({ state: 'hidden' });
  assert.equal(await m.page.locator('.card').count(), 2);
  await m.shot('04-home');

  // papers of every kind: headings by folder, finding by name, and a look inside
  const sample = (n) => fs.readFileSync(path.join(root, 'crates/client/tests/samples', n));
  for (const n of ['letter.docx', 'letter.pdf', 'locked.pdf', 'people.xlsx']) put(path.join(maria, 'Documents/Family/Papers', n), sample(n));
  put(path.join(maria, 'Documents/Family/Mail/lunch.eml'), 'From: Jo <jo@example.org>\nTo: maria@example.org\nSubject: Lunch\nDate: Mon, 1 Jan 2018 10:00:00 +0000\n\nSee you at noon.\n');
  put(path.join(maria, 'Documents/Family/Mail/archive.pst'), 'mail');
  put(path.join(maria, 'Documents/Letters/2 Recipes.docx'), 'a better recipe', '2021-01-01');
  await m.page.locator('.card', { hasText: 'Documents' }).getByText('7 waiting for your OK').waitFor();
  await m.page.locator('.card', { hasText: 'Documents' }).getByRole('button', { name: 'See the report' }).click();
  await m.has('1 of them is a newer version of a file that is safe already');
  await m.b('Show the folders inside');
  await m.shot('10a-report');
  await m.page.locator('li', { hasText: 'Family' }).getByRole('button', { name: 'Look inside' }).click();
  await m.b('By kind of file');
  await m.page.locator('.card b', { hasText: 'Mailboxes' }).waitFor();
  await m.page.fill('.find input', 'family PAPERS');
  await m.b('Find');
  await m.h('Names with "family PAPERS"');
  assert.deepEqual(await m.page.locator('.frow .fn .link').allInnerTexts(), ['letter.docx', 'letter.pdf', 'locked.pdf', 'people.xlsx']);
  await m.b('letter.docx');
  await m.has('Dear Grandma,');
  await m.shot('10b-letter');
  await m.b('Next ›');
  await m.page.waitForFunction(() => document.querySelector('.view img')?.naturalWidth > 400);
  await m.shot('10c-pdf');
  await m.b('Next ›');
  await m.has('can only be opened with its own password');
  await m.shot('10d-locked');
  await m.b('Next ›');
  await m.page.locator('.paper td', { hasText: '12 April 1931' }).waitFor();
  await m.shot('10e-table');
  await m.b('Hold this one back');
  await m.has('Put this one back');
  await m.b('Put this one back');
  await m.b('‹ Names with');
  await m.page.fill('.find input', 'family');
  await m.b('Find');
  await m.page.locator('label.line', { hasText: 'Papers' }).waitFor();
  assert.equal(await m.page.locator('label.line').count(), 3, 'everything, and two folders');
  await m.shot('10g-headings');
  await m.page.fill('.find input', 'no such thing');
  await m.b('Find');
  await m.has('No name here matches that');
  await m.page.fill('.find input', 'mail');
  await m.b('Find');
  await m.b('archive.pst');
  await m.has('An Outlook mailbox');
  await m.b('Next ›');
  await m.has('See you at noon.');
  await m.shot('10f-mail');
  await m.b('‹ Names with');
  await m.page.fill('.find input', '');
  await m.b('Find');
  await m.page.locator('.card', { hasText: 'Not in a folder' }).waitFor({ state: 'hidden' });
  await m.b('Back to the report');
  await m.b('Add 7 items');
  await m.has('7 items from Documents are safe in the family archive');

  // something new waits; something lost is pointed out and comes back
  put(path.join(maria, 'Pictures/new one.png'), png(70));
  await m.has('1 waiting for your OK');
  const sum = fs.readFileSync(path.join(maria, 'Pictures/Christmas/Eve/eve 3.png'));
  fs.rmSync(path.join(maria, 'Pictures/Christmas'), { recursive: true });
  await m.has('The whole folder "Christmas" is no longer on this computer');
  await m.shot('11-vanished');
  await m.b('Get it back');
  await m.h('Where should they go?');
  await m.shot('12-where');
  await m.b('Put them back where they were');
  await m.h('6 items are back');
  await m.shot('13-got');
  assert.deepEqual(fs.readFileSync(path.join(maria, 'Pictures/Christmas/Eve/eve 3.png')), sum);
  await m.b('Done');

  // finding by name, also what never left
  await m.b('Get something back');
  await m.page.locator('#q').pressSequentially('tax ret', { delay: 25 });
  await m.page.waitForFunction(() => document.querySelectorAll('#results .frow').length > 2);
  assert.equal(await m.page.evaluate(() => document.activeElement.id), 'q', 'typing is not interrupted');
  await m.shot('14-search');
  await m.page.fill('#q', 'IMG_2043');
  await m.has('Held back by you, so never sent');
  await m.page.fill('#q', 'nothing like this');
  await m.has('Nothing in the archive matches');
  await m.page.fill('#q', 'IMG_2044');
  await m.page.locator('#results .link').click();
  await m.page.waitForFunction(() => document.querySelector('.view img')?.naturalWidth > 0);
  await m.b('Ask for this to be removed');
  await m.b('Ask to remove');
  await m.has('You have asked for this to be removed');
  await m.shot('15-item');
  for (let i = 0; !admin('todo').includes('IMG_2044'); i++) { assert.ok(i < 100, 'the request arrives'); await m.page.waitForTimeout(50); }
  admin('no', '1', 'It is a lovely picture');

  // the archive cannot be reached
  server.kill();
  await m.page.goto(`http://127.0.0.1:${base + 1}/`);
  await m.has("Can't reach the family archive since");
  await m.shot('16-offline');
  // meanwhile the organiser lets Claude look over one folder: her app says so
  admin('review', 'auto', 'Maria', 'Pictures');
  server = serve();
  await m.page.waitForFunction(() => !document.body.innerText.includes("Can't reach"));
  await m.has('pictures looked over by Claude');
  // and she can say no: to a folder inside, and to all of it
  const card = m.page.locator('.card', { hasText: 'pictures looked over by Claude' });
  await card.getByRole('button', { name: 'More' }).click();
  await m.has('Mike lets Claude, a service on the internet, help to look over pictures.');
  await m.shot('16b-claude');
  await m.b('Only Mike may look over this folder');
  await m.has('only Mike looks it over');
  await m.word('From now on only Mike looks over Pictures, never Claude. What Claude has seen already cannot be taken back.');
  for (let i = 0; !admin('review').includes('its owner asked that only you look at it'); i++) { assert.ok(i < 100, 'the organiser is told'); await m.page.waitForTimeout(50); }
  await m.b('Claude may help again');
  await m.has('pictures looked over by Claude');

  // help, larger text, and telling the organiser
  await m.page.goto(`http://127.0.0.1:${base + 1}/`);
  await m.b('Help');
  await m.page.locator('summary', { hasText: 'If you want to stop' }).click();
  await m.has('You can then remove the app like any other program');
  await m.has('Choose "More" and then "Stop looking after this folder" for each folder.');
  await m.has('Call Mike on 555 0142');
  await m.page.locator('summary', { hasText: 'Who can see my things?' }).click();
  await m.has('Mike can also see how many items on this computer are safe, waiting or held back, and how long the oldest has been waiting, but never the names of things you have not sent.');
  await m.has('For Pictures: Claude, a service on the internet, looks at small copies of the pictures, without your name. What it is unsure of, Mike looks at.');
  await m.shot('17a-help');
  await m.page.locator('#large').click();
  await m.page.waitForFunction(() => document.documentElement.classList.contains('large'));
  await m.shot('17b-large');
  await m.page.locator('#large').click();
  await m.page.waitForFunction(() => !document.documentElement.classList.contains('large'));
  await m.b('Tell Mike something is wrong');
  await m.page.fill('#words', 'It has gone quiet');
  await m.b('Send to Mike');
  await m.h('Mike has been told');
  await m.b('Done');

  // closing the window: where to find the app again, by what is really there
  await m.h('Our family archive');
  await m.page.evaluate(() => window.closing());
  await m.h('It keeps working in the background');
  await m.has('To open it again, click its picture near the clock.');
  await m.shot('17h-closing');
  await m.b('All right');
  await m.h('Our family archive');
  put(path.join(maria, 'Desktop/Family archive.lnk'), 'a shortcut');
  await until('the icon on the desktop to be seen', async () => (await status()).desktop_icon);
  // the window asks for the state every so often, and not at once
  await m.page.waitForFunction(() => { window.closing(); return document.body.innerText.includes('double-click Family archive'); }, null, { polling: 300 });
  await m.has('To open it again, double-click Family archive on your desktop.');
  await m.has('Its small picture near the clock opens it too.');
  await m.shot('17i-closing');
  await m.b('All right');
  await m.h('Our family archive');

  // photos from a phone: the iCloud way and the cable
  await m.b('Photos from your phone');
  await m.h('Which phone do you have?');
  await m.shot('17c-phone');
  await m.b('An iPhone');
  if (wine) {
    await m.h("Are your iPhone's photos kept in iCloud?");
    await m.shot('17d-icloud');
    await m.b('Yes, it is green');
    await m.b("I've done that");
    await m.h('Waiting for your iPhone photos to arrive');
    put(path.join(maria, 'Pictures/iCloud Photos/Photos/IMG_9001.png'), png(90));
    await m.h('Your iPhone photos are here');
    await m.b('Not now');
    fs.rmSync(path.join(maria, 'Pictures/iCloud Photos'), { recursive: true });
  } else {
    await m.h('Plug your phone into this computer');
    await m.b('‹ Back');
    await m.b('Another phone');
    await m.b('From Google Photos');
    await m.b("Open Google's page for me");
    assert.equal(await m.page.evaluate(() => window.opened), 'takeout');
    await m.shot('17d-google');
    await m.b('Done');
  }

  // a folder that was renamed
  await m.h('Our family archive');
  fs.renameSync(path.join(maria, 'Documents'), path.join(maria, 'My papers'));
  await m.has(`Can't find the folder "Documents"`);
  await m.shot('17e-lost');
  m.page.once('dialog', (d) => d.accept(local(path.join(maria, 'My papers'))));
  await m.b('Show me where it is now');
  await m.word('Found it. My papers is being looked after again.');
  await m.page.waitForFunction(() => !document.body.innerText.includes("Can't find"));

  // adding without asking is a decision, not a stray click
  await m.b('More about My papers');
  await m.b('Change');
  await m.has('without asking you first');
  await m.has('You can switch back at any time under "More". What has gone in by then can only be taken out by asking Mike.');
  await m.shot('17-more');
  await m.b('Yes, add without asking');
  await m.has('New files here are added without asking');
  put(path.join(maria, 'My papers/Letters/by itself.txt'), 'by itself');
  // and it goes by itself
  for (let i = 0; !admin('status').includes('Maria: 37 items safe'); i++) { assert.ok(i < 400, admin('status')); await m.page.waitForTimeout(50); }
  await m.b('Ask me first from now on');
  await m.has('New files here wait for your OK');
  put(path.join(maria, 'My papers/Letters/asked again.txt'), 'asked again');

  // agreed to while paused: that is not a fault of the connection
  put(path.join(maria, 'Pictures/while paused.png'), Buffer.concat([fs.readFileSync(path.join(root, 'app/src-tauri/icons/icon.png')), Buffer.from('paused')]));
  await m.first('3 new items are waiting for your OK.');
  await m.b('Pause for an hour');
  // a few new things are shown themselves, not counted in a report
  await m.b('Look at them');
  await m.h('2 new items in Pictures');
  await m.has('1 more in My papers after this.');
  await m.has('Sending is paused. What you add now is sent when the pause is over.');
  await m.page.waitForFunction(() => [...document.querySelectorAll('.ft img')].filter((i) => i.naturalWidth > 0).length === 2);
  await m.page.locator('.ft input').first().click();
  await m.page.getByRole('button', { name: 'Add this one' }).waitFor();
  await m.page.locator('.ft.off').getByText('Held back').waitFor();
  await m.shot('21-few-held');
  await m.page.locator('.ft input').first().click();
  await m.page.getByRole('button', { name: 'Add these 2' }).waitFor();
  await m.shot('21-few');
  // a look at one of them, and back to the same place
  await m.page.locator('.ft .pic').first().click();
  await m.page.waitForFunction(() => document.querySelector('.view img')?.naturalWidth > 0);
  await m.b('‹ Back');
  await m.h('2 new items in Pictures');
  await m.b('Add these 2');
  // one alone is shown large, and the yes before it is still in sight
  await m.h('1 new item in My papers');
  await m.has('You said yes to 2 items from Pictures. They will be sent when the pause is over.');
  await m.has('asked again.txt');
  await m.page.locator('.view pre', { hasText: 'asked again' }).waitFor();
  await m.shot('22-few-one');
  await m.b('Add this one');
  await m.h('Our family archive');
  await m.has('Nothing is being sent. 3 items will go when the pause is over.');
  await m.has('Stop sending My papers');
  assert.ok(!(await m.page.locator('#app').innerText()).includes("can't be reached"));
  await m.shot('23-paused');
  await m.b('Resume now');
  await m.has('safe in the family archive');
  await m.first('✓ Everything you added is safe.');

  // adding without asking is offered once it has been earned: two yeses here, five in the app
  put(path.join(maria, 'Pictures/one more.png'), png(71));
  await m.first('1 new item is waiting for your OK.');
  await m.b('Look at it');
  await m.h('1 new item in Pictures');
  await m.page.waitForFunction(() => document.querySelector('.view img')?.naturalWidth > 0);
  await m.shot('24-few-picture');
  await m.b('Add this one');
  await m.has('1 item from Pictures is safe in the family archive');
  await m.first('✓ Everything you added is safe.');
  assert.equal(await m.page.locator('.step').count(), 0, 'no card appears while the screen is looked at');
  await m.b('Help');
  await m.b('‹ Back');
  await m.has('You have said yes to everything new in Pictures 2 times in a row');
  await m.shot('25-offer');
  await m.b('Add without asking');
  await m.has('without asking you first');
  await m.has('for the whole family');
  await m.shot('25a-offer-sure');
  await m.b('No, keep asking me');
  await m.word('The app keeps asking you first about Pictures.');
  await m.page.locator('.step').waitFor({ state: 'hidden' });
  assert.equal((await fold('Pictures')).auto, false);

  // a yes taken back from the note about it: the rest goes on, and the app does not lead back there
  put(path.join(maria, 'Pictures/second thoughts.png'), png(72));
  put(path.join(maria, 'My papers/Letters/one.txt'), 'one letter');
  put(path.join(maria, 'My papers/Letters/two.txt'), 'another letter');
  await m.first('3 new items are waiting for your OK.');
  await m.b('Pause for an hour');
  await m.b('Look at them');
  await m.h('1 new item in Pictures');
  await m.has('2 more in My papers after this.');
  await m.b('Add this one');
  await m.h('2 new items in My papers');
  assert.equal(await m.page.locator('.frow').count(), 2, 'papers come as a list');
  await m.shot('26-few-list');
  await m.b('Stop sending Pictures');
  await m.has('Stop sending the 1 item from Pictures? What has gone already stays in the archive. The rest waits until you say yes again.');
  await m.shot('26a-stop');
  await m.b('Yes, stop Pictures');
  await m.word('Stopped. What had not gone yet waits for your OK.');
  await m.h('2 new items in My papers');
  await m.page.waitForFunction(() => !document.querySelector('#app').innerText.includes('You said yes'));
  assert.ok(!(await m.text()).includes('more in Pictures'), 'not led back to what was stopped');
  await m.b('Add these 2');
  await m.h('Our family archive');
  await m.has('You said yes to 2 items from My papers. They will be sent when the pause is over.');
  await m.b('Resume now');
  await m.has('2 items from My papers are safe in the family archive');
  await m.first('1 new item is waiting for your OK.');
  await m.b('Look at it');
  await m.h('1 new item in Pictures');
  await m.b('Add this one');
  await m.first('✓ Everything you added is safe.');

  // names that suggest something private are asked about before they go
  for (let i = 0; i < 24; i++) put(path.join(maria, 'Pictures', i < 20 ? 'Garden' : 'Private', `p${i}.png`), png(100 + i));
  await until('all 24 to wait', async () => (await fold('Pictures')).pending === 24);
  await m.b('Look at them');
  await m.h('24 items from Pictures will be added');
  await m.has('In it: Garden and Private.');
  await m.b('Add 24 items');
  await m.h('Should these go too?');
  await m.has('Private');
  await m.shot('27-private');
  assert.equal((await fold('Pictures')).pending, 24, 'nothing went yet');
  await m.b('Leave these out');
  await m.first('✓ Everything you added is safe.');
  await m.has('5 items held back');
  assert.equal((await fold('Pictures')).held, 5, 'and one from before');
  await m.shot('27a-safe');
  // the organiser looks them over on a page of their own, which writes the command
  const garden = admin('review').match(/^ +(\d+)  Maria, Pictures\/Garden/m)[1];
  const look = path.join(data, 'look');
  admin('review', 'look', garden, '--to', look);
  const around = await browser.newContext({ viewport: m.page.viewportSize() });
  const o = await around.newPage();
  const asked = [];
  o.on('request', (r) => asked.push(r.url()));
  o.on('pageerror', (e) => asked.push(`failed: ${e}`));
  o.on('console', (e) => e.type() === 'error' && asked.push(`failed: ${e.text()}`));
  await o.goto(`file://${look}/index.html`);
  const boxes = await o.locator('li input').count();
  assert.ok(boxes > 3);
  await o.waitForFunction(() => document.querySelector('li img')?.naturalWidth > 0);
  const written = () => o.locator('#do').innerText();
  assert.equal(await written(), `reliquary review show ${garden}`);
  for (const i of [0, 1, 3]) await o.locator('li label').nth(i).click();
  assert.equal(await written(), `reliquary review keep ${garden} --only 1-2,4\nreliquary review show ${garden}`);
  if (shots) await o.screenshot({ path: path.join(shots, `${wide ? 'wide' : 'narrow'}-27b-look.png`) });
  assert.deepEqual(asked.filter((u) => !u.startsWith(`file://${look}/`)), [], 'the page asks nobody for anything');
  // leaving the page and coming back: the ticks and the command still agree
  await o.goto(`file://${look}/small/1.jpg`);
  await o.goBack();
  const ticked = await o.locator('li input:checked').count();
  assert.ok((await written()).startsWith(ticked ? `reliquary review keep ${garden} --only 1-2,4` : `reliquary review show ${garden}`), `${ticked} ticked: ${await written()}`);
  // a page with a part of the batch says so in what it writes
  admin('review', 'look', garden, '--to', `${look}2`, '--only', '2-4', '--small');
  await o.goto(`file://${look}2/index.html`);
  await o.locator('li label').first().click();
  assert.equal(await written(), `reliquary review keep ${garden} --only 2\nreliquary review show ${garden} --only 3-4 --undecided`);
  await around.close();
  const [one, two] = [`keep ${garden} --only 1-2,4`, `show ${garden}`].map((c) => admin('review', ...c.split(' ')));
  assert.match(one, /Only Maria and you can see 3 items/);
  assert.match(two, new RegExp(`may see ${boxes - 3} items`));
  assert.match(admin('review', 'kept'), /Maria, Pictures\/Garden: 3 items/);

  // a drive that is put off for later: the first line still does not say that
  // everything is safe, and says so again when it goes missing another time
  const first = m.first;
  const [here, gone] = [path.join(maria, 'My papers'), path.join(maria, 'unplugged')];
  fs.renameSync(here, gone);
  await first('Can\'t find the folder "My papers".');
  await m.b("It's on a drive I'll plug in later");
  await first('✓ Everything the app can reach is safe.');
  await m.has('"My papers" is not connected');
  fs.renameSync(gone, here);
  await first('✓ Everything you added is safe.');
  fs.renameSync(here, gone);
  await first('Can\'t find the folder "My papers".');
  fs.renameSync(gone, here);
  await first('✓ Everything you added is safe.');

  // a second person on this computer
  await m.b('Help');
  await m.page.locator('summary', { hasText: 'Someone else uses this computer too' }).click();
  await m.b('Use their invitation');
  await m.page.fill('input[name=link]', invite('José'));
  await m.b('Continue');
  await m.h("This computer already keeps Maria's things.");
  await m.shot('17f-second');
  await m.b('Yes, add José');
  await m.h("Hello, José. You're in.");
  await m.b('Continue');
  await m.has("No folder of José's has been added yet");
  const downloads = async () => {
    await m.b('Add another folder');
    await m.h('Whose folder will this be?');
    await m.b("José's");
    await m.b('Downloads');
    await m.h('Who should see what is in Downloads?');
    await m.b('Only José and Mike');
    await m.h('Nothing new to add from Downloads');
  };
  await downloads();
  // put off: the main screen still says that it waits
  await m.b('‹ Not now');
  await m.first('José: The report on Downloads is ready.');
  await m.has('Nothing is sent until you say yes.');
  await m.shot('17j-notnow');
  await m.b('See the report');
  await m.h('Nothing new to add from Downloads');
  // left out after all, and added again
  await m.b('Leave this folder out after all');
  await m.has('Leave Downloads out? Nothing from it will be sent. You can add it again at any time.');
  await m.shot('17k-leave');
  await m.b('No, back to the report');
  await m.b('Leave this folder out after all');
  await m.b('Yes, leave it out');
  await m.word('Downloads was left out. Nothing from it was sent.');
  await m.has("No folder of José's has been added yet");
  await downloads();
  await m.page.getByRole('button', { name: 'Look after this folder' }).getByText('Only for José and Mike').waitFor();
  await m.b('Look after this folder');
  await m.word('Downloads is being looked after from now on.');
  await m.page.locator('.card', { hasText: 'Downloads' }).getByText('Only José and Mike').waitFor();
  assert.deepEqual(await m.page.locator('h3.sec').allInnerTexts().then((t) => t.map((x) => x.toLowerCase())), ['maria', 'josé']);
  await m.shot('17g-two');
  await m.b('Get something back');
  await m.h('Whose things?');
  await m.b("Maria's");
  await m.page.locator('.card', { hasText: 'My papers' }).getByRole('button', { name: 'Get all back' }).click();
  await m.b('Choose something else as well');
  await m.has('1 thing chosen to get back');
  await m.b('‹ Back');
  // what she chose is nothing to him
  await m.b('Get something back');
  await m.b("José's");
  await m.h('Get something back');
  assert.ok(!(await m.page.locator('#app').innerText()).includes('chosen to get back'));
  await m.b('‹ Back');
  // the app was used for José last, but it is Maria who asks for help
  await m.b('Help');
  await m.b('Tell Mike something is wrong');
  await m.h('Who is asking?');
  await m.b('Maria');
  await m.page.fill('#words', 'Two of us now');
  await m.b('Send to Mike');
  await m.h('Mike has been told');
  await m.b('Done');
  assert.equal(news('Two of us now'), 'Maria says something is wrong');

  // more, and no longer looking after a folder
  await m.b('More about My papers');
  await m.b('Stop looking after this folder');
  await m.has('Stop looking after My papers? New files in it will no longer be added.');
  await m.page.locator('.acts').getByRole('button', { name: 'Stop looking after it' }).click();
  await m.word('Stopped looking after My papers. What is in the archive already stays there.');
  await m.page.waitForFunction(() => !document.body.innerText.includes('My papers') || document.querySelectorAll('.card').length === 2);

  // a new computer
  const link = invite('Maria', '--new-computer');
  await computer('maria2', base + 2);
  const n = await windowOf(base + 2);
  await n.page.fill('input[name=link]', link);
  await n.b('Join the family archive');
  await n.h('Hello, Maria. Nearly there.');
  await n.shot('18-waiting');
  admin('yes', admin('todo').match(/(\d+)\s+Maria has a new computer/)[1]);
  await n.h('Welcome back, Maria.');
  await n.shot('19-newpc');
  await n.b('Put my things on this computer');
  await n.h('are back');
  await n.b('Done');
  assert.equal(fs.readdirSync(path.join(tmp, 'maria2/Pictures/2019 Beach')).length, 8);
  await n.shot('20-newhome');

  assert.deepEqual(errors, []);
  console.log(`${wide ? 'wide' : 'narrow'}: all of it works`);
} catch (e) {
  console.error('FAILED', e.message, (e.stack.match(/ui\.mjs:\d+/g) || []).join(' '));
  if (errors.length) console.error('page errors:', errors);
  if (browser) for (const c of browser.contexts()) for (const p of c.pages()) console.error('--- window:\n' + (await p.locator('body').innerText().catch(() => '')).slice(0, 1500));
  process.exitCode = 1;
} finally {
  await browser?.close();
  for (const k of kids) k.kill('SIGKILL');
  fs.rmSync(tmp, { recursive: true, force: true });
}
