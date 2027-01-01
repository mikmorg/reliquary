// Lets someone outside, a person at a keyboard or a language model, be one of
// the relatives. They see what the window shows and can do what hands can do.
//   node app/sim/live.mjs begin <who> [port]     keeps running; <who> from people.mjs
//   node app/sim/live.mjs do <port> look
//   node app/sim/live.mjs do <port> press 3 | type 4 some words | down | up | close | wait 5
//   node app/sim/live.mjs do <port> truth | end  (for whoever runs the simulation)
import * as http from 'node:http';
import * as path from 'node:path';
import { World } from './world.mjs';
import { PEOPLE } from './people.mjs';

const [cmd, a, b, ...rest] = process.argv.slice(2);

if (cmd === 'do') {
  const r = await fetch(`http://127.0.0.1:${a}/`, { method: 'POST', body: JSON.stringify([b, ...rest]) });
  console.log(await r.text());
} else if (cmd === 'begin' && PEOPLE[a]) {
  const who = PEOPLE[a];
  const port = Number(b || 18690);
  const w = await World.open(port + 1);
  const p = await w.add(who.name, who.kind);
  const pictures = process.env.SIM_PICTURES || w.tmp;
  let last = [];
  let n = 0;
  const waiting = new Set(Object.keys(who.life).map(Number));

  async function look() {
    const l = await p.look();
    last = l.things;
    const pic = path.join(pictures, `${port}-${String(++n).padStart(3, '0')}.png`);
    await p.page.screenshot({ path: pic });
    const say = { heading: '# ', text: '', button: 'BUTTON ', tick: 'TICK BOX ', field: 'TEXT FIELD ', picture: 'PICTURE ' };
    return [`Day ${w.day()}. A picture of the screen: ${pic}`, l.above ? '(there is more above)' : '',
      ...last.map((x, i) => (x.kind === 'heading' || x.kind === 'text' ? `    ${say[x.kind]}${x.text}` : `[${i}] ${say[x.kind]}${x.big ? '(large) ' : ''}"${x.text}"${x.kind === 'tick' ? (x.on ? ' ticked' : ' not ticked') : x.on ? ' (chosen)' : ''}${x.off ? ' (greyed out)' : ''}${x.value ? ` contains "${x.value}"` : ''}`)),
      l.below ? '(there is more below)' : ''].filter(Boolean).join('\n');
  }
  async function act([what, arg, ...more]) {
    if (what === 'look') return look();
    if (what === 'press') {
      const t = last[Number(arg)];
      if (!t) return 'There is nothing with that number on the screen. Look again.';
      const ok = await p.press(t);
      return `${ok ? '' : 'Nothing happened: it had gone or was greyed out.\n'}${await look()}`;
    }
    if (what === 'type') { const t = last[Number(arg)]; if (!t) return 'There is no such field.'; await p.type(t, more.join(' ')); return look(); }
    if (what === 'down' || what === 'up') { await p.scroll(what === 'down'); return look(); }
    if (what === 'close') { if (p.view === 'desk') return 'There is no window open.'; await p.shut(); return look(); }
    if (what === 'wait') {
      if (p.view !== 'desk') { await p.shut(); if (p.view !== 'desk') return `You press the × of the window first, and it shows this:\n${await look()}`; }
      const days = Math.max(1, Math.min(60, Number(arg) || 1));
      const news = [];
      for (let i = 0; i < days; i++) {
        await w.nextDay();
        const d = w.day();
        if (waiting.delete(d)) news.push(`In your life, day ${d}: ${await who.life[d](p)}`);
        if (p.toast || news.length) break;
      }
      return `${news.join('\n')}\n${await look()}`.trim();
    }
    if (what === 'truth') return JSON.stringify({ ...p.truth(), presses: p.presses, log: p.log, letters: w.letters() }, null, 1);
    if (what === 'end') { setTimeout(async () => { await w.close(); process.exit(0); }, 50); return 'Ended.'; }
    return 'You can: look, press <number>, type <number> <words>, down, up, close, wait <days>.';
  }
  let turn = Promise.resolve();
  http.createServer((q, r) => {
    let t = '';
    q.on('data', (x) => { t += x; });
    q.on('end', () => { turn = turn.then(() => act(JSON.parse(t))).catch((e) => `The simulation itself failed: ${e.message}`).then((x) => r.end(x)); });
  }).listen(port, '127.0.0.1', () => console.log(`${who.name} is at the computer, port ${port}`));
} else console.log(`begin <${Object.keys(PEOPLE).join('|')}> [port], or do <port> <what>`);
