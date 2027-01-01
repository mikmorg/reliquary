// A crowd of simulated relatives with human habits: they skim, overlook,
// hesitate, lose patience, get frightened and come back days later. They choose
// from what they noticed on the screen, by size, by words and by chance. The
// same seed gives the same crowd (but not to the press: the engine has its own pace).
//   node app/sim/crowd.mjs [how many] [days] [seed]
// This finds dead ends, surprises and the cost in time. It cannot tell whether
// a sentence is understood; for that, see live.mjs.
import * as fs from 'node:fs';
import * as path from 'node:path';
import { World } from './world.mjs';

const [many = 12, days = 10, seed = 1] = process.argv.slice(2).map(Number);

function dice(s) { let a = s * 2654435761 >>> 0; return () => { a = (a + 0x6d2b79f5) >>> 0; let t = Math.imul(a ^ (a >>> 15), 1 | a); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; }; }

// reads: how much beside headings and large buttons is noticed. patience: seconds
// before giving up for the day. wary: how easily frightened. muddle: how often the
// second-best thing is pressed. answers: how often a notice is followed.
// looks: whether the folders inside are looked at before a yes.
const TYPES = {
  hurried: { reads: 0.15, patience: 150, wary: 0.1, muddle: 0.35, answers: 0.5, looks: 0.02, wpm: 320, kind: 'mixed' },
  careful: { reads: 0.95, patience: 1500, wary: 0.6, muddle: 0.15, answers: 0.9, looks: 0.6, wpm: 140, kind: 'plain' },
  ordinary: { reads: 0.5, patience: 500, wary: 0.3, muddle: 0.25, answers: 0.7, looks: 0.15, wpm: 220, kind: 'mixed' },
  unsure: { reads: 0.7, patience: 700, wary: 0.5, muddle: 0.7, answers: 0.6, looks: 0.1, wpm: 120, kind: 'lots' },
};
// words as people would look for them, not as this app happens to use them
const WANTS = {
  start: /join|click|http|get|open|install|run|more info|continue|next|ok|yes|add|look for|start|keep/i,
  new: /family archive|yes|add|ok|open|see|look/i,
  back: /back\b|restore|recover|deleted|undo|find|get|put|yes|family archive/i,
};
const AWAY = /^‹|cancel|not now|don't|no,|leave(?! (these|this)\b)|stop|pause|tell|later|another browser|linux|chrome|firefox|larger text/i;

class Mind {
  constructor(p, type, rnd) {
    Object.assign(this, { p, type, ...TYPES[type], rnd, told: false, mins: 0, sessions: 0, out: [], yesDay: null, scared: 0, stuck: [] });
    this.goal = 'start';
  }
  async session(goal) {
    const { p, rnd } = this;
    this.sessions++;
    let secs = 0;
    const tried = new Map();
    const read = new Set();
    const here = new Map(); // after a few presses in one place, people turn back
    let looked = rnd() < this.looks;
    let screen = '';
    let again = 0;
    let waited = 0;
    for (let step = 0; step < 60; step++) {
      const l = await p.look();
      const where = l.things.find((x) => x.kind === 'heading')?.text || p.view;
      screen = where;
      // while something is plainly going on, one waits a little
      if (/^Looking|^Waiting|^Getting|^Putting/.test(where) && waited < 25) { waited++; secs += 1; await new Promise((r) => setTimeout(r, 400)); continue; }
      const noticed = l.things.filter((x) => x.kind === 'heading' || x.big || again || rnd() < this.reads * (x.px < 16 ? 0.7 : 1) || (x.kind === 'button' && rnd() < 0.5 + this.reads / 2));
      for (const x of noticed) if (!read.has(x.text)) { read.add(x.text); secs += x.text.split(' ').length / this.wpm * 60; }
      const all = noticed.map((x) => x.text).join(' ');
      if (/may show a blue box/i.test(all)) this.told = true;
      // what frightens
      if (/protected your PC/.test(where) && p.view.startsWith('blue') && !tried.has('fear')) {
        tried.set('fear', 1);
        if (rnd() < this.wary * (this.told ? 0.3 : 1)) { this.scared++; await p.shut(); return this.end(secs, 'frightened by the blue box'); }
      }
      if (await this.done(goal, all, where)) { if (p.view === 'app') await this.leave(); return this.end(secs, 'done'); }
      if (secs > this.patience) { this.stuck.push(where); if (p.view !== 'desk') await this.leave(); return this.end(secs, `out of patience at "${where}"`); }
      // what to press
      const can = noticed.filter((x) => x.kind === 'button' && !x.off && !x.on);
      const worth = (x) => (x.text === 'Close this window' ? 3 : 0) + (x.big ? 2.2 : 0) + (WANTS[goal].test(x.text) ? 1.6 : 0) - (AWAY.test(x.text) ? 2.2 : 0) - 1.3 * (tried.get(`${where}|${x.text}`) || 0) + (x.text.startsWith('‹') ? Math.min(5, 0.8 * (here.get(where) || 0)) : 0) + (looked && /folders inside|look inside/i.test(x.text) ? 4 : 0);
      const best = can.map((x) => [worth(x) - Math.log(-Math.log(rnd() || 1e-9)) * this.muddle, x]).sort((a, b) => b[0] - a[0])[0];
      if ((!best || best[0] < 1.2) && l.below) { await p.scroll(); secs += 1.5; continue; }
      // nothing found at first glance: most look a second time, properly
      if ((!best || best[0] < -1.5) && !again && rnd() < 0.5 + this.reads / 2) { again = 1; secs += 3; for (let i = 0; i < 4; i++) await p.scroll(false); continue; }
      if (!best || best[0] < -1.5) { this.stuck.push(where); if (p.view !== 'desk') await this.leave(); return this.end(secs, `nothing sensible to press at "${where}"`); }
      const t = best[1];
      const k = `${where}|${t.text}`;
      tried.set(k, (tried.get(k) || 0) + 1);
      here.set(where, (here.get(where) || 0) + 1);
      if (/folders inside/i.test(t.text)) looked = false;
      if (/^Add \d+ item|^No, just add/.test(t.text) && this.yesDay === null) this.yesDay = p.world.day();
      secs += 2 + Math.log2(can.length + 1);
      again = 0;
      await p.press(t);
    }
    this.stuck.push(screen);
    if (p.view !== 'desk') await this.leave();
    return this.end(secs, `went round in circles, last at "${screen}"`);
  }
  async done(goal, all, where) {
    if (goal === 'back') return fs.readdirSync(this.p.home, { recursive: true }).some((f) => path.basename(f).startsWith(path.parse(this.lost).name)); // anywhere will do: the app may have put it in a folder of its own
    if (this.p.view !== 'app') return false;
    return /^Our family archive/.test(where) && /Everything you added is safe|being added|are on the way|Nothing is waiting/i.test(all) || /Nothing new/.test(where);
  }
  async leave() { for (let i = 0; i < 3 && this.p.view !== 'desk'; i++) await this.p.shut(); }
  end(secs, how) { this.mins += secs / 60; this.out.push(`day ${this.p.world.day()}: ${this.goal}, ${how} (${Math.round(secs)} s)`); return how; }
  /** One day in a life. */
  async day() {
    const { p, rnd } = this;
    const d = p.world.day();
    // whoever stopped half way may try again another day
    if (!p.installed || this.yesDay === null) { if (d === 0 || rnd() < 0.3) { this.goal = 'start'; await this.session('start'); } return; }
    if (d % 4 === 2) p.takePhotos(2 + Math.floor(rnd() * 6), `Pictures/Day ${d}`);
    if (d === 7 && p.truth().safe > 0) { this.lost = [...p.want.keys()].find((f) => /2019 Portugal/.test(f)); p.lose(this.lost); this.goal = 'back'; this.gotBack = (await this.session('back')) === 'done'; return; }
    if (p.toast && rnd() < this.answers) { this.goal = 'new'; await this.session('new'); }
  }
}

const names = Object.keys(TYPES);
const minds = [];
// a world for each, so that nobody waits for the slowest; some at a time
let next = 0;
await Promise.all([...Array(Math.min(many, 10)).keys()].map(async () => {
  while (next < many) {
    const i = next++;
    const type = names[i % names.length];
    const w = await World.open(19000 + i * 3);
    w.haste = 5;
    try {
      const m = new Mind(await w.add(`${type} ${i + 1}`, TYPES[type].kind), type, dice(seed * 1000 + i));
      for (let d = 0; d <= days; d++) {
        await m.day().catch((e) => { m.out.push(`day ${d}: THE SIMULATION FAILED: ${e.message.split('\n')[0]}`); });
        if (d < days) await w.nextDay();
      }
      Object.assign(m, { truth: m.p.truth(), installed: m.p.installed, letters: w.letters() });
      minds.push(m);
    } finally { await w.close(); }
  }
}));
minds.sort((a, b) => a.p.name.localeCompare(b.p.name));

const pct = (a, b) => (b ? `${Math.round((100 * a) / b)} %` : '–');
const mid = (v) => { const s = v.filter((x) => x != null).sort((a, b) => a - b); return s.length ? s[s.length >> 1] : null; };
console.log(`${many} people, ${days} days, seed ${seed}\n`);
console.log('type      joined  said yes  safe of what they want  sent unwanted  shown to all unwanted  got it back  minutes  presses');
for (const t of names) {
  const g = minds.filter((m) => m.type === t);
  const s = (f) => g.reduce((n, m) => n + f(m), 0);
  const tried = g.filter((m) => m.gotBack !== undefined);
  console.log([t.padEnd(9), `${s((m) => +m.installed)}/${g.length}`.padEnd(7), `${s((m) => +(m.yesDay !== null))}/${g.length}`.padEnd(9), pct(s((m) => m.truth.safe), s((m) => m.truth.wanted)).padEnd(23), `${s((m) => +(m.truth.unwanted.length > 0))}/${g.length}`.padEnd(14), `${s((m) => +(m.truth.shownToAll.length > 0))}/${g.length}`.padEnd(22), `${tried.filter((m) => m.gotBack).length}/${tried.length}`.padEnd(12), String(Math.round(mid(g.map((m) => m.mins)) * 10) / 10).padEnd(8), mid(g.map((m) => m.p.presses))].join(' '));
}
const where = {};
for (const m of minds) for (const x of m.stuck) where[x.replace(/\d+/g, 'N')] = (where[x.replace(/\d+/g, 'N')] || 0) + 1;
console.log('\nWhere they gave up:');
for (const [k, n] of Object.entries(where).sort((a, b) => b[1] - a[1]).slice(0, 12)) console.log(`  ${n} × ${k}`);
const harmed = minds.filter((m) => m.truth.harmed.length);
console.log(`\nFiles changed or removed by the app: ${harmed.length ? harmed.map((m) => `${m.p.name}: ${m.truth.harmed.join(', ')}`).join('; ') : 'none'}`);
if (process.env.SIM_LOG) fs.writeFileSync(process.env.SIM_LOG, JSON.stringify(minds.map((m) => ({ name: m.p.name, out: m.out, truth: m.truth, log: m.p.log })), null, 1));
const broken = minds.flatMap((m) => m.out.filter((x) => x.includes('SIMULATION FAILED')).map((x) => `${m.p.name}, ${x}`));
if (broken.length) console.log(`\n${broken.join('\n')}`);
process.exit(harmed.length || broken.length ? 1 : 0);
