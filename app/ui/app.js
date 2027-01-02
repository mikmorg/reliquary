// The window. It asks the engine and shows the answers; it decides nothing.

// ------------------------------------------------------------ the engine

const tauri = window.__TAURI__;
const engine = tauri
  ? {
      call: (what, args = {}) => tauri.core.invoke('call', { what, args: mine(args) }),
      page: (which) => tauri.core.invoke('open_page', { which }),
      hide: () => tauri.core.invoke('hide_window'),
      notice: () => tauri.core.invoke('notice'),
      pick: () => tauri.core.invoke('pick_folder'),
      open: (args) => tauri.core.invoke('open_item', { args: mine(args) }),
      thumb: (kind, id, side, who = S.who) => tauri.core.convertFileSrc(`${who || ''}${kind}/${id}/${side}`, 'thumb'),
    }
  : {
      async call(what, args = {}) {
        const r = await fetch('/call', { method: 'POST', body: JSON.stringify({ what, args: mine(args) }) });
        const v = await r.json();
        if (!r.ok) throw v;
        return v;
      },
      pick: async () => window.prompt('Folder'),
      open: async (args) => { window.opened = await engine.call('open', args); },
      page: async (which) => { window.opened = which; },
      hide: async () => {},
      notice: async () => null,
      thumb: (kind, id, side, who = S.who) => `/thumb/${who || ''}${kind}/${id}/${side}`,
    };
/** Nearly always one person uses a computer, and this adds nothing. */
function mine(args) { return S.who ? { who: S.who, ...args } : args; }

// ------------------------------------------------------------ small helpers

const $ = (id) => document.getElementById(id);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
const num = (n) => Number(n || 0).toLocaleString('en-US');
const items = (n) => (n === 1 ? '1 item' : `${num(n)} items`);
const is = (n) => (n === 1 ? 'is' : 'are');
function size(b) {
  const u = ['bytes', 'KB', 'MB', 'GB', 'TB'];
  let i = 0;
  while (b >= 1000 && i < 4) { b /= 1000; i++; }
  return i === 0 ? `${b} bytes` : `${b >= 10 ? Math.round(b) : b.toFixed(1)} ${u[i]}`;
}
function howLong(r) {
  const s = r.secs;
  const t = s < 90 ? 'about a minute' : s < 5400 ? `about ${Math.round(s / 60)} minutes` : s < 129600 ? `about ${Math.round(s / 3600)} hours` : `about ${Math.round(s / 86400)} days`;
  return r.measured ? `${t} on this connection` : `${t} at a typical home speed`;
}
/** Attributes for something that does something. */
const act = (what, args) => `data-do="${what}"${args === undefined ? '' : ` data-a="${esc(JSON.stringify(args))}"`}`;
const button = (cls, text, what, args, more = '') => `<button class="${cls}" ${act(what, args)} ${more}>${text}</button>`;
const back = (text, what, args) => button('back', `‹ ${esc(text)}`, what, args);
const bar = (done, total) => `<div class="track${total ? '' : ' idle'}"><i style="width:${total ? Math.round((100 * done) / total) : 30}%"></i></div>`;
const org = () => esc(S.st?.organiser || 'the family organiser');
const two = () => S.all.length > 1;
const onlyUs = () => `Only ${two() ? esc(S.st.person) : 'me'} and ${org()}`;
const claude = () => `Claude, a service on the internet, looks at small copies of the pictures, without your name. What it is unsure of, ${org()} looks at.`;
/** Who looks over a folder or file before the family sees it, and the way to change that.
 *  `how`: nothing, "" when it was chosen for this very thing, or the folder it was chosen for. */
const alone = (what, how, args) => {
  if (folder(args.id)?.level !== 'family') return '';
  if (how) return `<p class="soft small">Only ${org()} looks over this ${what}, never Claude. You chose that for the folder "${esc(how)}".</p>`;
  return how === ''
    ? `<p class="soft small">Only ${org()} looks over this ${what}, never Claude. ${button('link', 'Claude may help again', 'alone', { ...args, on: false })}</p>`
    : `<p class="soft small">${org()} ${folder(args.id).claude ? 'lets' : 'can let'} Claude, a service on the internet, help to look over pictures. ${button('link', `Only ${org()} may look over this ${what}`, 'alone', { ...args, on: true })}</p>`;
};
const seen = (l, c) => (l === 'family' ? `These will be kept for the whole family. They are looked over first, before anyone else can see them.${c ? ` ${claude()}` : ''}` : `Only ${two() ? esc(S.st.person) : 'you'} and ${org()} will be able to see these.`);
const img = (kind, id, side, who) => `<img alt="" loading="lazy" src="${esc(engine.thumb(kind, id, side, who))}">`;
/** Who will see it, as the small text of a yes button. */
const forWhom = (level) => (level === 'family' ? 'For the whole family' : `Only for ${two() ? esc(S.st.person) : 'me'} and ${org()}`);
/** How the organiser can be reached, if the organiser has said so. It ends in a full stop already. */
const contact = () => esc(S.all.map((s) => s.contact).find(Boolean) || '');
const stuck = () => (contact() ? `<p class="soft small"><b>Stuck?</b> ${contact()}</p>` : '');
const dayOf = (t) => new Date(t * 1000).toLocaleDateString('en-GB', { day: 'numeric', month: 'long' });
/** The first thing shown while the app starts. The same words stand in index.html, before any script. */
const STARTING = '<div class="grow"></div><h2 class="mid">Starting…</h2><p class="soft mid">Opening the family archive.</p><p class="soft mid late" id="late">Still starting. This can take a minute on a slower computer. Your files are not touched.</p><div class="grow"></div>';

// ------------------------------------------------------------ state

const S = {
  nav: 0, turn: 0, who: 0, all: [], later: new Set(), screen: 'loading', st: null, a: {}, more: null, sure: null, q: '', picks: [], err: null,
  // folders the person put off, or stopped: not led back to in this session
  notnow: new Set(),
  // the last yes, for as long as it is on its way: {who, id, name, n}
  sent: null,
  // what is on screen, and since when: buttons are held for a moment after it changes
  drawn: { key: '', at: 0 }, busy: false, downAt: 0,
  // the window is put away
  away: false, awaySince: 0,
  // whether what was just made safe has been seen
  seen: { upto: 0, drawn: false, input: false },
  // the cards of the main screen, chosen when it is entered
  cards: { offer: null, phone: null },
};
let word = null;
let wordTimer = 0;
function say(text, undo) {
  word = { text, undo, turn: S.turn };
  clearTimeout(wordTimer);
  wordTimer = setTimeout(() => { word = null; showWord(); }, undo ? 15000 : 6000);
  showWord();
}
function showWord() {
  const w = $('word');
  w.classList.toggle('off', !word);
  document.body.classList.toggle('wordy', !!word);
  w.innerHTML = word ? `<p>${esc(word.text)}</p>${word.undo ? button('', 'Undo', 'undo') : ''}` : '';
}
const folder = (id) => S.st.folders.find((f) => f.id === id);

/** Go to a screen, fetching what it shows first. */
async function go(screen, a = {}, keepScroll) {
  const load = LOAD[screen];
  const turn = ++S.nav;
  const was = S.screen;
  // leaving the main screen: what was seen there need not be shown again
  if (was === 'home' && screen !== 'home') await seenDone();
  const data = load ? await load(a) : null;
  if (turn !== S.nav) return; // the person has gone somewhere else meanwhile
  // what was said on the last screen has nothing to do with this one
  if (word && screen !== S.screen && word.turn !== S.turn) { word = null; showWord(); }
  Object.assign(S, { screen, a, d: data, more: null, sure: null });
  // a card appears when the main screen is entered, never while it is looked at
  if (screen === 'home' && was !== 'home') pickCards();
  render();
  if (!keepScroll) window.scrollTo(0, 0);
}
const again = () => go(S.screen, S.a, true);

/** What was just made safe has been seen, once it was drawn in an open window
 *  and the person then did something. Then it is not shown another time. */
async function seenDone() {
  const s = S.seen;
  S.seen = { upto: 0, drawn: false, input: false };
  if (!s.drawn || !s.input) return;
  await Promise.all(S.all.map((st, i) => ((st.done || []).some((d) => d.at <= s.upto) ? engine.call('seen_done', { who: i, upto: s.upto }).catch(() => null) : null)));
  for (const st of S.all) st.done = (st.done || []).filter((d) => d.at > s.upto);
}
/** The one card the main screen may show: the offer to add without asking, or
 *  else the phone as the next step. */
function pickCards() {
  const o = S.all.findIndex((s) => s.offer);
  S.cards.offer = o < 0 ? null : { who: o, id: S.all[o].offer.id };
  if (S.cards.offer) engine.call('offer_seen', S.cards.offer).catch(() => null);
  const p = o < 0 ? S.all.findIndex((s) => s.phone_next) : -1;
  S.cards.phone = p < 0 ? null : { who: p };
}
/** The next thing of this person that needs a yes, leaving out what was put off. */
const todoNext = (from) => (S.st.todo || []).find((t) => t.id !== from && !S.notnow.has(t.id));
/** On to it, or to the main screen when there is none. */
function onward(from) {
  const t = todoNext(from);
  return t ? go(t.screen, { id: t.id, chain: 1 }) : home();
}

/** What is inside a letter, a table or a zip file, once it is there. It may
 *  have to come from the archive, so the screen does not wait for it. */
async function peek(d, x, ask) {
  if (!x || d.p !== undefined) return;
  d.p = null;
  const key = JSON.stringify(ask);
  d.p = S.peeked?.key === key ? S.peeked.p : await engine.call('peek', ask).catch(() => ({ form: 'none' }));
  S.peeked = d.p.form === 'none' ? null : { key, p: d.p };
  if (S.d === d) render();
}

const LOAD = {
  findings: async () => {
    const v = await engine.call('findings');
    return { v, pick: v.map((f) => f.level), own: v.map(() => S.who) };
  },
  private: async (a) => { const d = await engine.call('report', { id: a.id }); return d.ask.length ? d : go('report', { id: a.id, chain: a.chain }); },
  places: () => engine.call('usual_places'),
  which: () => engine.call('phone'),
  level: async (a) => ({ level: await engine.call('suggest', { path: a.path }) }),
  report: (a) => engine.call('report', { id: a.id }),
  few: async (a) => {
    const d = await engine.call('few', { id: a.id, keep: a.keep || [] });
    // too many to show one by one, or nothing new any more: the report says it
    if (d.too_many) return go('report', { id: a.id, chain: a.chain });
    // what is unticked from here on stays in its place
    a.keep = [...new Set([...(a.keep || []), ...d.items.filter((x) => !x.known).map((x) => x.id)])];
    d.one = d.items.length === 1 && d.items[0].tick === 'go' && !d.items[0].known;
    if (d.one) {
      d.x = d.items[0];
      if (d.x.text) setTimeout(() => peek(d, d.x, { file: d.x.id }));
    }
    return d;
  },
  rules: (a) => engine.call('rules', { id: a.id }),
  inside: (a) => engine.call('inside', a),
  group: (a) => engine.call('group', { upto: 24, ...a }),
  look: async (a) => {
    const g = await engine.call('group', { ...a, upto: a.at + 2 });
    const x = g.items[a.at];
    const d = { g, x };
    if (x?.text) setTimeout(() => peek(d, x, { file: x.id }));
    return d;
  },
  back: () => engine.call('back_home'),
  bmissing: () => engine.call('back_missing'),
  bfolder: (a) => engine.call('back_folder', { id: a.id }),
  binside: (a) => engine.call('back_inside', a),
  bgroup: (a) => engine.call('back_group', { upto: 24, ...a }),
  bitem: async (a) => {
    const x = await engine.call('back_item', { sid: a.sid });
    const d = { x };
    if (x.text) setTimeout(() => peek(d, x, { sid: x.id }));
    return d;
  },
  bwhere: () => (S.picks.length ? engine.call('back_plan', { picks: S.picks }) : null),
  newpc: () => engine.call('new_computer'),
};

// ------------------------------------------------------------ pieces

const tick = (what, args, c) =>
  `<input type="checkbox" ${act(what, args)} ${c.held ? '' : 'checked'} ${c.locked ? 'disabled' : ''} ${c.held && c.held < c.free ? 'data-some' : ''}>`;

function card(c, id, title = c.title) {
  const strip = c.samples.length ? `<div class="strip" aria-hidden="true">${c.samples.map((s) => img('f', s, 128)).join('')}</div>` : '';
  return `<div class="card"><label class="txt">${tick('tick', { id, sel: c.sel }, c)}<span><b>${esc(title)}</b><span class="soft small"> · ${items(c.n)} · ${esc(c.kinds)}${c.held ? ` · ${num(c.held)} held back` : ''}${c.locked ? ' · all safe' : ''}</span></span></label>${strip}${button('mini', 'Open', 'go', ['group', { id, sel: c.sel, title }])}</div>`;
}

/** One item, large enough to decide about: a picture, the beginning of a letter
 *  or table, a list of contents, or at least what kind of thing it is. */
function viewer(kind, d) {
  const { x, p } = d;
  const over = x.tick === 'held' ? '<em>Held back</em>' : '';
  const none = `<b>${esc(x.name)}</b><br>No preview for this kind of file.`;
  const what = x.about ? `<p>${esc(x.about)}</p>` : '';
  if (p === null || (x.text && p === undefined)) return `<div class="view"><div class="none">Opening…</div>${over}</div>`;
  if (p?.locked) return `<div class="view"><div class="none"><b>${esc(x.name)}</b><br>This can only be opened with its own password, so its inside can't be shown. The archive keeps the file, not the password: make sure someone knows it.</div>${over}</div>`;
  if (!p) return `<div class="view${x.badge === 'PDF' ? ' page' : ''}"${x.badge === 'PDF' ? ` tabindex="0" role="region" aria-label="The first page of ${esc(x.name)}"` : ''}>${img(kind, x.id, 1200)}<div class="none" hidden>${none}</div>${over}</div>${what}`;
  const more = p.more ? '<p class="soft small">This is only the beginning.</p>' : '';
  const body = {
    text: () => `<pre>${esc(p.text)}</pre>${more}`,
    table: () => `<table>${p.rows.map((r) => `<tr>${r.map((c) => `<td>${esc(c)}</td>`).join('')}</tr>`).join('')}</table>${more}`,
    list: () => `<p><b>${p.of == null ? 'What is inside, the first part' : `${items(p.of)} inside`}</b></p><ul>${p.files.map((f) => `<li><span>${esc(f.name)}</span><span class="soft small">${size(f.size)}</span></li>`).join('')}</ul>${p.of > p.files.length ? `<p class="soft small">And ${num(p.of - p.files.length)} more.</p>` : ''}`,
    mail: () => `<p><b>${esc(p.subject || '(no subject)')}</b><br><span class="soft small">${esc([p.from && `From ${p.from}`, p.to && `to ${p.to}`, p.date].filter(Boolean).join(' · '))}</span></p><pre>${esc(p.text)}</pre>${more}${p.attached.length ? `<p class="soft small">Attached: ${esc(p.attached.join(', '))}</p>` : ''}`,
  }[p.form];
  return body ? `<div class="view paper" tabindex="0" role="region" aria-label="The beginning of ${esc(x.name)}">${body()}${over}</div>` : `<div class="view"><div class="none">${none}</div>${over}</div>${what}`;
}

const finder = (id, sub, q = '') =>
  `<form class="find" ${act('findin', { id, sub })}><input class="search" name="q" type="search" autocomplete="off" aria-label="Find by name" placeholder="Find by name: tax, letters, 2019" value="${esc(q)}">${'<button class="mini">Find</button>'}</form>`;

const VIEWS = [['folder', 'By folder'], ['date', 'By date'], ['kind', 'By kind of file']];
const views = (screen, a, now) =>
  `<div class="seg" role="group" aria-label="Arrange">${VIEWS.map(([k, t]) => button('', t, 'swap', [screen, { ...a, view: k }], `aria-pressed="${k === now}"`)).join('')}</div>`;

function banner(b) {
  const more = b.id === 'paused' ? button('mini', 'Resume now', 'resume') : b.id === 'trouble' ? button('mini', 'All right', 'forget') : b.id === 'disconnected' ? button('mini', 'I have a new invitation', 'go', ['invite']) : '';
  return `<div class="${b.k}"><p><b>${esc(b.title)}</b> ${esc(b.text)}</p>${more}</div>`;
}
const banners = () => S.st.banners.map(banner).join('');

/** When what was agreed to will go, in one sentence. */
function whenItGoes(n, st = S.st) {
  const [They, wait] = n === 1 ? ['It', 'waits'] : ['They', 'wait'];
  return {
    disconnected: `${They} will be sent once this computer is connected to the family archive again.`,
    unconfirmed: `${They} will be sent once ${org()} has confirmed this computer.`,
    full: `${They} ${wait} on this computer until the family archive has room. ${org()} has been told.`,
    paused: `${They} will be sent when the pause is over.`,
    battery: `${They} will be sent when the computer is plugged in.`,
    metered: `${They} will be sent when you are back on an ordinary connection.`,
    offline: `${They} will be sent as soon as the family archive can be reached.`,
  }[st.held_up] || `${They} ${n === 1 ? 'is' : 'are'} being sent in the background.`;
}
/** Above a yes button: why it would not go right now, and that a yes is still welcome. */
function heldNote(n) {
  const these = n === 1 ? 'this waits' : 'these wait';
  const t = {
    disconnected: `This computer is no longer connected to the family archive. You can still say yes: ${these} on this computer until it is connected again.`,
    unconfirmed: `${org()} has not confirmed this computer yet. You can still say yes: ${these} on this computer until then.`,
    full: `The family archive is full, and ${org()} has been told. You can still say yes: ${these} on this computer until there is room.`,
    paused: 'Sending is paused. What you add now is sent when the pause is over.',
    battery: 'Sending is paused to save the battery. What you add is sent when the computer is plugged in.',
    metered: 'Sending is paused because this connection may cost money. What you add is sent on an ordinary connection.',
    offline: "The family archive can't be reached right now. What you add is sent as soon as it can be.",
  }[S.st.held_up];
  return t ? `<div class="note"><p>${t}</p></div>` : '';
}
/** The last yes, for as long as it is on its way, with a way to take it back. */
function sentNote() {
  const s = S.sent;
  if (!s) return '';
  const st = S.all[s.who];
  if (!st?.folders.find((f) => f.id === s.id)?.sending) { S.sent = null; return ''; }
  const home = S.screen === 'home';
  if (!home && (s.who !== S.who || s.id === S.a.id)) return '';
  const name = esc(s.name);
  const h = S.sure?.what === 'stopsent'
    ? `<div class="note"><p>Stop sending the ${items(s.n)} from ${name}? What has gone already stays in the archive. The rest waits until you say yes again.</p><span class="row">${button('mini', 'No, carry on', 'unsure')}${button('mini', `Yes, stop ${name}`, 'stopsent')}</span></div>`
    : `<div class="note"><p>You said yes to ${items(s.n)} from ${name}. ${whenItGoes(s.n, st)}</p>${button('link', `Stop sending ${name}`, 'sure', { what: 'stopsent' })}</div>`;
  return home ? `<div data-w="${s.who}">${h}</div>` : h;
}
/** The folders a yes takes along, by name: a number alone tells nobody what is in it. */
function inside(r) {
  const v = r.subs.filter((c) => c.sel.sub !== '.').map((c) => `<b>${esc(c.title)}</b>`);
  if (!v.length) return '';
  const some = v.length > 8 ? [...v.slice(0, 7), `${v.length - 7} more folders`] : v;
  return `In it: ${some.length > 1 ? `${some.slice(0, -1).join(', ')} and ${some.at(-1)}` : some[0]}.`;
}
/** What else waits for a yes after this one. */
function moreLine(id) {
  const now = (S.st.todo || []).find((t) => t.id === id);
  const rest = (S.st.todo || []).filter((t) => t.id !== id && !S.notnow.has(t.id));
  if (!rest.length) return '';
  const n = rest.reduce((t, x) => t + x.n, 0);
  const first = now ? now.first : !(folder(id)?.phase === 2);
  if (first || !n) return `<p class="soft small">${rest.length === 1 ? '1 more folder' : `${num(rest.length)} more folders`} after this one.</p>`;
  const some = rest.filter((x) => x.n);
  return `<p class="soft small">${num(n)} more in ${some.length === 1 ? esc(folder(some[0].id)?.name) : `${num(some.length)} other folders`} after this.</p>`;
}
/** What the server has just confirmed: said, and where it can be, shown. */
function doneBox(d, i) {
  const one = d.n === 1;
  const st = S.all[i];
  const who = d.level === 'family' ? `${one ? 'It is' : 'They are'} kept for the whole family.` : `Only ${two() ? esc(st.person) : 'you'} and ${esc(st.organiser)} can see ${one ? 'it' : 'them'}.`;
  const short = d.short ? `<p>${d.short === 1 ? '1 other changed or was taken away meanwhile and did not go. If it is still there, it will wait for your OK again.' : `${num(d.short)} others changed or were taken away meanwhile and did not go. If they are still there, they will wait for your OK again.`}</p>` : '';
  const names = d.names.map(esc);
  const among = !names.length ? '' : one ? names[0] : `Among them: ${d.more_names ? `${names.join(', ')} and ${num(d.more_names)} more` : names.length > 1 ? `${names.slice(0, -1).join(', ')} and ${names.at(-1)}` : names[0]}.`;
  const strip = d.ids.length ? `<div class="strip pics" aria-hidden="true">${d.ids.slice(0, 6).map((id) => img('f', id, 128, i)).join('')}</div>` : '';
  return `<div class="done"><p><span aria-hidden="true">✓ </span><b>${items(d.n)} from ${esc(d.name)} ${is(d.n)} safe in the family archive.</b> ${who}</p>${short}${strip}${among ? `<p class="soft small"${strip ? ' hidden' : ''}>${among}</p>` : ''}</div>`;
}
function doneBoxes() {
  const all = S.all.flatMap((st, i) => (st.done || []).map((d) => [i, d])).sort((a, b) => b[1].at - a[1].at);
  if (!all.length) return '';
  const more = all.length - 3;
  // seen only in a window that is open
  if (!S.away && !document.hidden) Object.assign(S.seen, { drawn: true, upto: Math.max(S.seen.upto, ...all.slice(0, 3).map((x) => x[1].at)) });
  return all.slice(0, 3).map(([i, d]) => `<div data-w="${i}">${doneBox(d, i)}</div>`).join('') + (more > 0 ? `<p class="soft small">And ${more === 1 ? '1 more folder' : `${more} more folders`}.</p>` : '');
}
/** What "add without asking" would mean for this folder, before it is agreed to. */
function autoText(f, st, waiting) {
  const you = two() ? esc(st.person) : 'you';
  return `From now on, new files in ${esc(f.name)} would be added to the family archive${f.level === 'family' ? ', for the whole family,' : ''} <b>without asking ${you} first</b>.${f.level === 'family' ? '' : ` Only ${you} and ${org()} can see them.`} You can switch back at any time under "More". What has gone in by then can only be taken out by asking ${org()}.${waiting ? ` The ${items(waiting)} waiting now will be added too.` : ''}`;
}
/** The offer to add without asking, made once it is earned, and the phone as the next step. */
function cards() {
  let h = '';
  const o = S.cards.offer;
  const of = o && S.all[o.who]?.offer;
  if (of && of.id === o.id) {
    const st = S.all[o.who];
    const you = two() ? esc(st.person) : 'you';
    const no = button('mini', `No, keep asking ${two() ? esc(st.person) : 'me'}`, 'offerno', o.id);
    h += `<div data-w="${o.who}"><div class="step">${S.sure?.what === 'offer'
      ? `<p>${autoText(of, st, 0)}</p><div class="row">${no}${button('mini', 'Yes, add without asking', 'offeryes', o.id)}</div>`
      : `<p><b>${two() ? `${esc(st.person)} has` : 'You have'} said yes to everything new in ${esc(of.name)} ${num(of.times)} times in a row.</b> Should the app add new files there by itself from now on, without asking ${you} first? Asking first is just as good: choose what suits you.</p><div class="row">${no}${button('mini', 'Add without asking…', 'sure', { what: 'offer' })}</div>`}</div></div>`;
  } else S.cards.offer = null;
  const p = S.cards.phone;
  if (p && !h && S.all[p.who]?.phone_next) {
    h += `<div data-w="${p.who}"><div class="step"><h3>Next: the photos on ${two() ? `${esc(S.all[p.who].person)}'s` : 'your'} phone</h3><p>Most family photos are on phones. They can be kept safe here too. The app shows you how, one step at a time.</p>${button('big', 'Set it up', 'phonego')}${button('link', 'Not now', 'phonelater')}</div></div>`;
  } else if (p && !S.all[p.who]?.phone_next) S.cards.phone = null;
  return h;
}

/** One large line that answers "is everything all right?", with the button in
 *  it when there is something to do. The most pressing thing comes first. */
/** What "everything you added" does not mean, so that nobody takes it for more. */
function leftOut(all) {
  const sum = (k) => all.reduce((t, s) => t + s.folders.reduce((u, f) => u + f[k], 0), 0);
  const v = [sum('held') && `${items(sum('held'))} held back`, sum('skipped') && `${items(sum('skipped'))} skipped by the app`, !all.some((s) => s.phone) && 'the photos on your phone', 'anything outside your folders here'].filter(Boolean);
  return `<p class="soft small">Not in it: ${v.length > 1 ? `${v.slice(0, -1).join(', ')} and ${v.at(-1)}` : v[0]}.</p>`;
}
function headline() {
  const box = (title, text = '', more = '', care = false) => `<div class="state${care ? ' care' : ''}"><h3>${title}</h3>${text ? `<p>${text}</p>` : ''}${more}</div>`;
  const all = S.all;
  const at = (i, html) => `<div data-w="${i}">${html}</div>`;
  const find = (f) => { for (let i = 0; i < all.length; i++) { const x = f(all[i]); if (x) return [i, x]; } return null; };
  const name = (i) => (two() ? ` ${esc(all[i].person)}:` : '');
  const used = new Set();
  let h = '';
  const urgent = find((s) => s.banners.find((b) => ['disconnected', 'offline', 'full', 'trouble'].includes(b.id)));
  const lost = find((s) => s.folders.find((f) => !f.connected && !S.later.has(f.id)));
  // what waits for a yes: a look that is still going on is not it, and what was put off comes last
  const ready = find((s) => { const v = (s.todo || []).filter((t) => t.screen !== 'scan'); return v.find((t) => !S.notnow.has(t.id)) || v[0]; });
  const queued = all.reduce((t, s) => t + s.folders.reduce((u, f) => u + (f.sending ? f.sending.total - f.sending.done : 0), 0), 0);
  const getting = find((s) => s.getting);
  const sending = find((s) => s.sending);
  const sound = !sending && !all.some((s) => s.folders.some((f) => f.unreadable || f.cloud || f.checking || !f.connected));
  const paused = find((s) => s.banners.find((b) => b.id === 'paused'));
  if (urgent) {
    const [i, b] = urgent;
    used.add(b.id);
    const also = b.id === 'full' && queued ? ` ${queued === 1 ? '1 item waits' : `${num(queued)} items wait`} on this computer until there is room.` : b.id === 'disconnected' && contact() ? ` ${contact()}` : '';
    h = at(i, box(esc(b.title), esc(b.text) + also, b.id === 'trouble' ? button('mini', 'All right', 'forget') : b.id === 'disconnected' ? button('mini', 'I have a new invitation', 'go', ['invite']) : '', true));
  } else if (lost) {
    const [i, f] = lost;
    h = at(i, box(`Can't find the folder "${esc(f.name)}".`, `Is it on a drive that is unplugged, or has it been moved or renamed? ${f.already ? 'Everything already sent from it is safe.' : ''}`,
      `<div class="row">${button('mini', 'Show me where it is now', 'relocate', f.id)}${button('mini', "It's on a drive I'll plug in later", 'later', f.id)}${button('mini', 'Stop looking after it', 'stopask', f.id)}</div>`, true));
  } else if (ready) {
    const [i, t] = ready;
    // this person's only
    const wait = all[i].folders.filter((x) => x.connected && x.phase === 2 && !x.auto && x.pending);
    const n = wait.reduce((u, x) => u + x.pending, 0);
    const since = Math.min(...wait.map((x) => x.waiting_since || Infinity));
    const old = since < Date.now() / 1000 - 7 * 86400 ? `${n === 1 ? 'It has' : 'The oldest has'} been waiting since ${dayOf(since)}. ` : '';
    h = at(i, t.first
      ? box(`${name(i)} The report on ${esc(all[i].folders.find((x) => x.id === t.id)?.name)} is ready.`.trim(), 'Nothing is sent until you say yes.', button('big', 'See the report', 'go', [t.screen, { id: t.id }]))
      : box(`${name(i)} ${n === 1 ? '1 new item is' : `${num(n)} new items are`} waiting for your OK.`.trim(), `${old}${sound ? 'Everything else is safe.' : ''}`.trim(), button('big', 'Look at ' + (n === 1 ? 'it' : 'them'), 'go', [t.screen, { id: t.id }])));
  } else if (getting) {
    const g = getting[1];
    h = box(`Getting back ${num(g.done)} of ${num(g.total)}.`, g.stuck ? 'It starts by itself as soon as the archive can be reached.' : 'It carries on by itself.');
  } else if (paused) {
    used.add('paused');
    h = box(esc(paused[1].title), `Nothing is being sent. ${queued ? `${queued === 1 ? '1 item' : `${num(queued)} items`} will go when the pause is over. ` : ''}Everything already sent is safe.`, button('mini', 'Resume now', 'resume'));
  } else if (sending) {
    const [i, x] = sending;
    h = at(i, box(`Sending ${num(Math.min(x.done + 1, x.total))} of ${num(x.total)}`, `${bar(x.done, x.total)}`, `<p>${left(x)}</p>${button('mini', 'Stop sending', 'sure', { what: 'stopsend' })}
      ${S.sure?.what === 'stopsend' ? `<p>Stop? What has gone already stays in the archive. The rest waits until you say yes again.</p><div class="row">${button('mini', 'No, carry on', 'unsure')}${button('mini', 'Yes, stop', 'stopsend')}</div>` : ''}`));
  } else if (all.some((s) => s.folders.some((f) => f.phase === 0))) {
    const off = all.some((s) => s.held_up === 'offline' && s.folders.some((f) => f.phase === 0));
    h = box('Looking through your folders.', off ? 'Waiting until the family archive can be reached. Nothing has been sent, and nothing is lost.' : 'Nothing has been sent from them yet.');
  } else if (!all.some((s) => s.folders.length)) {
    h = box('No folder has been added yet.', 'Choose a folder, or let the app look for photos, videos and papers.', `<div class="row">${button('mini', 'Choose a folder', 'whose', 'places')}${button('mini', 'Look for things for me', 'find')}</div>`);
  } else {
    const sum = (k) => all.reduce((t, s) => t + s.folders.reduce((u, f) => u + f[k], 0), 0);
    // what was deleted here is still in the archive, and still counts
    const gone = sum('gone');
    const safe = sum('already') + gone;
    const but = [sum('unreadable') && `${items(sum('unreadable'))} could not be read`, sum('cloud') && `${items(sum('cloud'))} ${is(sum('cloud'))} still in iCloud or OneDrive`, ...all.flatMap((s) => s.folders.filter((f) => !f.connected).map((f) => `"${esc(f.name)}" is not connected`))].filter(Boolean);
    const when = all[0].checked_at ? ` Last checked ${clock(all[0].checked_at)}.` : '';
    const fresh = sum('fresh');
    // nothing is called safe that has not been looked at yet
    const news = fresh ? ` ${fresh === 1 ? '1 new item has' : `${num(fresh)} new items have`} just been found, and will be looked at in a few minutes.` : '';
    if (!safe) h = fresh ? box('Looking at your files.', news.trim()) : box('Nothing from your folders is in the family archive yet.', `${but.length ? `${but.join(', and ')}. ` : ''}New files are noticed by themselves.${when}`);
    else h = box(but.length ? '✓ Everything the app can reach is safe.' : fresh ? '✓ Everything the app has looked at is safe.' : '✓ Everything you added is safe.', `${items(safe)} from your folders ${is(safe)} in the family archive.${gone ? ` ${gone === safe ? (gone === 1 ? 'It is' : 'All are') : `${num(gone)} of them ${is(gone)}`} no longer on this computer.` : ''}${news}${but.length ? ` ${but.join(', and ')}.` : ''}${when}`, leftOut(all));
  }
  // what the headline did not say
  const rest = all.map((s, i) => s.banners.filter((b) => !used.has(b.id)).map((b) => at(i, banner(b))).join('')).join('');
  return h + rest;
}
function clock(t) {
  const d = new Date(t * 1000);
  const hm = d.toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' });
  return d.toDateString() === new Date().toDateString() ? `today at ${hm}` : `on ${d.toLocaleDateString('en-GB', { weekday: 'long', day: 'numeric', month: 'long' })}`;
}
/** How much longer, and that the computer may be switched off. */
function left(x) {
  if (x.offline) return "The archive can't be reached right now. It starts by itself as soon as it can.";
  if (x.stuck) return 'Nothing is being sent at the moment. It carries on by itself.';
  const s = x.secs;
  const t = s < 90 ? 'About a minute left.' : s < 5400 ? `About ${Math.round(s / 60)} minutes left.` : s < 129600 ? `About ${Math.round(s / 3600)} hours left.` : `About ${Math.round(s / 86400)} days left.`;
  return `<b>${t}</b> It works whenever this computer is on and connected. You can use the computer as usual and switch it off at night. It carries on by itself.`;
}

// ------------------------------------------------------------ screens

const SCREENS = {
  loading: () => STARTING,

  invite: () => `${S.a.from ? back('Back', 'go', [S.a.from]) : ''}<h2>${S.a.from ? 'Another person on this computer' : 'Welcome'}</h2><p>${S.a.from ? 'Type or paste their invitation, not yours.' : 'To begin, use your invitation.'} Paste the link from the message, or type the address and then the four words.</p>
    <form ${act('join')}><input class="search" name="link" autocomplete="off" autocapitalize="none" spellcheck="false" aria-label="Invitation" placeholder="archive.example.org four little words here" value="${esc(S.a.link || '')}">
    <p class="grow"></p><button class="big" style="margin-top:16px">${S.a.from ? 'Continue' : 'Join the family archive'}</button></form>
    ${S.err ? `<div class="warn"><p>${esc(S.err)}</p></div>` : ''}<div class="grow"></div><p class="soft small">No invitation? Ask the person in your family who looks after the archive.</p>`,

  second: () => `<div class="grow"></div><h2>This computer already keeps ${esc(S.a.here)}'s things.</h2><p>Does ${esc(S.a.name)} use this computer too?</p>${S.err ? `<div class="warn"><p>${esc(S.err)}</p></div>` : ''}<div class="grow"></div>
    ${button('big', `Yes, add ${esc(S.a.name)}`, 'addsecond', S.a)}${button('plain', 'No, this is a mistake<small>Nothing is changed, and the invitation is not used up</small>', 'notsecond', S.a)}`,

  both: () => `<div class="grow"></div><h2>Hello, ${esc(S.a.name)}. You're in.</h2><p>You and ${esc(S.a.here)} share this computer.</p>
    <div class="note"><p>Anyone who uses this computer can see both ${esc(S.a.here)}'s and your things in this app, just as you can open each other's folders.${S.a.waiting ? ` <b>${org()} has been asked to confirm that it is really you.</b> Until then nothing of yours is sent or shown here.` : ''}</p></div><div class="grow"></div>${button('big', 'Continue', 'go', ['home'])}`,

  whose: () => `${back('Cancel', 'go', ['home'])}<h2>${S.a.next === 'back' ? 'Whose things?' : S.a.next === 'which' ? 'Whose phone?' : S.a.next === 'tell' ? 'Who is asking?' : 'Whose folder will this be?'}</h2><div class="grow"></div>${S.all.map((s, i) => button('plain', S.a.next === 'tell' ? esc(s.person) : `${esc(s.person)}'s`, 'person', [i, S.a.next])).join('')}<div class="grow"></div>${S.a.next === 'places' ? '<p class="soft small">Each folder belongs to one of you.</p>' : ''}`,

  waiting: () => `<div class="grow"></div><h2>Hello, ${esc(S.st.person)}. Nearly there.</h2><p>This computer is new to the family archive, so ${org()} has been asked to confirm that it is yours.</p>
    <div class="note"><p><b>Your things are safe in the family archive.</b> You can close this window. A notice will tell you when you can have them back.</p></div><div class="grow"></div>${stuck()}`,

  welcome: () => `<div class="grow"></div><h2>Hello, ${esc(S.st.person)}. You're in.</h2><p>This is where our family keeps its photos, videos and papers safe, at ${org()}'s house.</p>
    <div class="note"><p><b>You choose who sees each folder:</b> the whole family, or only you and ${org()}. ${org()} looks after the archive and can see everything in it.</p><p><b>It is a second copy.</b> Please keep your own as well.</p></div><div class="grow"></div>${button('big', 'Continue', 'go', ['start'])}`,

  start: () => `<h2>How would you like to start?</h2><div class="grow"></div>${button('big', 'Look for my photos, videos and documents<small>The app finds them and you say yes or no to each</small>', 'find')}
    ${button('plain', "I'll choose the folders myself", 'byhand')}<div class="grow"></div><p class="soft small">Nothing is sent until you have said yes.</p>`,

  finding: () => `<div class="grow"></div><h2>Looking for photos, videos and documents on this computer</h2>${bar(0, 0)}
    <p class="soft">${S.st.finding ? `${num(S.st.finding)} found so far. ` : ''}Nothing has been sent.</p><div class="grow"></div>${S.st.started ? button('plain mid', 'Carry on without waiting', 'go', ['home']) : ''}`,

  findings: () => {
    const { v, pick, own } = S.d;
    const phone = v.some((f) => f.kind === 'icloud' || f.kind === 'phone' || f.kind === 'google') || S.all.some((s) => s.folders.some((f) => f.kind !== 'plain')) ? '' : `<div class="found other"><div><b>Photos on your phone</b><div class="soft small">Most family photos are on phones. They can be kept safe too.</div></div><div class="row">${button('mini', 'Set this up', 'whose', 'which')}</div></div>`;
    if (!v.length)
      return `<h2>Nothing ${S.st.folders.length ? 'new ' : ''}was found</h2><p>${S.st.folders.length ? 'Everything the app would suggest has been added already.' : 'The usual places hold no collection of photos, videos or documents. You can still choose a folder yourself.'}</p>${phone}<div class="grow"></div>${button('big', 'Continue', 'byhand')}`;
    const n = pick.filter((p) => p !== 'no').length;
    const seg = (i, f, list, now, what) => `<div class="seg" role="group" aria-label="${esc(f.name)}">${list.map(([k, t]) => button(k === 'no' ? 'no' : '', t, what, [i, k], `aria-pressed="${now === k}"`)).join('')}</div>`;
    const us = (i) => (two() ? `Only ${esc(S.all[own[i]].person)} and ${org()}` : onlyUs());
    return `<h2>We found these on your computer</h2><p class="soft">For each one, choose who should see it, or leave it out.</p>
      ${v.map((f, i) => `<div class="found"><div><b>${esc(f.name)}</b>${f.kind === 'google' || f.kind === 'phone' ? '' : ` ${button('link', 'Show me', 'openfile', { found: f.path }, `aria-label="Show me ${esc(f.name)}"`)}`}<div class="soft small">${esc([f.place, f.what, f.years].filter(Boolean).join(' · '))}</div></div>
        ${two() ? seg(i, f, S.all.map((s, k) => [k, `${esc(s.person)}'s`]), own[i], 'owner') : ''}${seg(i, f, [['family', 'The whole family'], ['personal', us(i)], ['no', "Don't add"]], pick[i], 'choose')}</div>`).join('')}
      ${phone}<p class="soft small">${org()} looks after the archive and can see everything in it, also what is "${onlyUs()}". What is for the whole family is looked over before the others can see it.</p>
      ${n ? button('big', `Add ${n} ${n === 1 ? 'collection' : 'collections'}`, 'found') : button('big', 'Add none of these', 'found')}`;
  },

  ask: () => `<h2>Before anything is sent, should I show you what it is?</h2><div class="grow"></div>
    ${button('big', 'Yes, ask me first<small>You see a short report and press one button. The usual choice.</small>', 'answer', true)}
    ${button('plain', 'No, just add them<small>No questions. You get a short summary afterwards.</small>', 'answer', false)}<div class="grow"></div><p class="soft small">You can change this later for each folder.</p>`,

  home: () => {
    let h = `<div><h2>Our family archive</h2><p class="soft small">A second copy, kept at ${org()}'s house</p></div>${headline()}${sentNote()}${doneBoxes()}${cards()}`;
    S.all.forEach((st, i) => {
      const w = (x) => `<div data-w="${i}">${x}</div>`;
      for (const v of st.vanished)
        h += w(`<div class="note"><p><b>The whole folder "${esc(v.name)}" is no longer on this computer.</b> All ${num(v.n)} items are safe in the family archive. If you deleted it on purpose: the archive may now hold the only copy.</p>
          <span class="row">${button('mini', 'Get it back', 'vanback', v)}${button('mini', 'I meant to do that', 'vanok', v)}</span></div>`);
      if (st.importing) h += w(`<div class="note"><p><b>${esc(st.importing.what)}.</b> ${st.importing.n ? `${items(st.importing.n)} so far.` : ''}</p></div>`);
      if (st.found) h += w(`<div class="note"><p><b>Found ${st.found === 1 ? '1 more collection' : `${st.found} more collections`} on this computer.</b></p>${button('mini', 'See what it is', 'go', ['findings'])}</div>`);
      if (st.summary) h += w(`<div class="note"><p>${esc(st.summary)}</p></div>`);
      if (two()) h += `<h3 class="sec">${esc(st.person)}</h3>`;
      if (st.state === 'waiting') h += `<div class="card"><span class="txt soft">Waiting for ${org()} to confirm that this is really ${esc(st.person)}.</span></div>`;
      else if (two() && st.returning) h += w(`<div class="card"><span class="txt">${esc(st.person)} has things in the archive already.</span>${button('mini', 'Put them on this computer', 'go', ['newpc'])}</div>`);
      else if (two() && !st.folders.length) h += w(`<div class="card"><span class="txt soft">No folder of ${esc(st.person)}'s has been added yet.</span>${button('mini', `Choose a folder for ${esc(st.person)}`, 'go', ['places'])}</div>`);
      h += st.folders.map((f) => w(folderCard(f, st))).join('');
    });
    h += `<div class="quiet">${button('plain', 'Add another folder', 'whose', 'places')}${button('plain', 'Photos from your phone', 'whose', 'which')}${button('plain', 'Get something back', 'whose', 'back')}${button('plain', 'Help', 'go', ['help'])}</div>`;
    if (S.all.some((s) => s.finding != null)) h += '<p class="soft small">Looking for more on this computer…</p>';
    return `${h}<div class="grow"></div>${S.st.paused ? '' : `<p class="soft small">${button('link', 'Pause for an hour', 'pause', 'hour')} · ${button('link', 'Pause until tomorrow', 'pause', 'tomorrow')}</p>`}`;
  },

  help: () => `${back('Back', 'go', ['home'])}<h2>Help</h2>${contact() ? `<div class="note"><p><b>Stuck?</b> ${contact()}</p></div>` : ''}
    <details><summary>How can I tell that my things are safe?</summary><p>The first line of the main screen says so. "Safe" means that the archive at ${org()}'s house has confirmed that it holds them.</p></details>
    <details><summary>Who can see my things?</summary><p>For each folder you chose: the whole family, or only you and ${org()}. ${org()} looks after the archive and can see everything in it. What is for the whole family is looked over first, in case something private went along. It is safe from the start. There is no place yet where the family can look at it.</p>${S.st.folders.some((f) => f.claude) ? `<p>For ${S.st.folders.filter((f) => f.claude).map((f) => esc(f.name)).join(' and ')}: ${claude()} If you would rather only ${org()} looked, choose "More" beside the folder, or open a folder or picture inside it and choose it there.</p>` : ''}<p>${org()} can also see how many items on this computer are safe, waiting or held back, and how long the oldest has been waiting, but never the names of things you have not sent.</p></details>
    <details><summary>I deleted something by mistake. Can I get it back?</summary><p>Yes, if it was safe already. Choose "Get something back" on the main screen. Deleting a file on your computer never removes it from the archive.</p></details>
    <details><summary>Can I delete things here to make room?</summary><p>Better not, unless you have another copy. The archive is meant as a second copy. Once yours is gone, the one at ${org()}'s house may be the only one.</p></details>
    <details><summary>Does the app change my files?</summary><p>No. It only reads them. It never changes, moves or deletes anything on your computer. When you ask for something back, it is put beside what is there and never over it.</p></details>
    <details><summary>Someone else uses this computer too</summary><p>They can have their own folders here, apart from yours. ${org()} sends them an invitation of their own.</p>${button('mini', 'Use their invitation', 'go', ['invite', { from: 'help' }])}<p></p></details>
    <details><summary>If you want to stop</summary><p>Choose "More" and then "Stop looking after this folder" for each folder. What is in the archive already stays there. To have it removed, ask for that under "Get something back". You can then remove the app like any other program.</p></details>
    ${button('big', `Tell ${org()} something is wrong`, 'whosehelp')}
    <label class="line"><input type="checkbox" id="large" ${act('large')} ${S.all[0].large ? 'checked' : ''}> Larger text</label><p class="soft small">Reliquary, version ${esc(S.st.version)}</p>`,

  tell: () => `${back('Back', 'go', ['help'])}<h2>Tell ${org()} something is wrong</h2><form ${act('tell')} class="col"><label for="words">What happened? You can leave this empty.</label><textarea class="search" id="words" name="words" rows="4">${esc(S.a.words || '')}</textarea>
    <div class="note"><p>${org()} also gets a short report from the app: which folders the app looks after, how many items are safe or waiting, and any trouble it has had. No names of files.</p></div>${S.err ? `<div class="warn"><p>${esc(S.err)}</p></div>` : ''}<button class="big">Send to ${org()}</button></form>`,

  told: () => `<div class="grow"></div><div class="check" aria-hidden="true">✓</div><h2 class="mid">${org()} has been told</h2><p class="soft mid">${org()} will get in touch with you.</p><div class="grow"></div>${button('big', 'Done', 'go', ['home'])}`,

  closing: () => `<div class="grow"></div><h2>It keeps working in the background</h2><p>You can close this window. The family archive carries on looking after your folders.</p>${S.all.some((s) => s.desktop_icon)
    ? '<p>To open it again, double-click <b>Family archive</b> on your desktop.</p><p class="soft small">Its small picture near the clock opens it too. It may be behind the small arrow.</p>'
    : '<p>To open it again, click its picture near the clock. It may be behind the small arrow.</p><p class="soft small">Or find "Family archive" among your programs.</p>'}<div class="grow"></div>${button('big', 'All right', 'hide')}`,

  // ---------------------------------------------------------- photos from a phone

  which: () => `${back('Back', 'phoneback')}<h2>Which phone do you have?</h2><div class="grow"></div>${button('big', 'An iPhone', 'go', [S.d.windows ? 'icloud' : 'cable'])}
    ${button('plain', 'Another phone<small>Samsung, Pixel, Motorola and others</small>', 'go', ['android'])}<div class="grow"></div><p class="soft small">An iPhone has an apple on its back.</p>`,

  icloud: () => `${back('Back', 'go', ['which'])}<h2>Are your iPhone's photos kept in iCloud?</h2><p>To check, on the iPhone: open <b>Settings</b>, tap <b>your name</b> at the top, then <b>iCloud</b>, then <b>Photos</b>.</p>
    <div class="pic">Sync this iPhone <span class="on" aria-hidden="true"><i></i></span></div><p>Is this switch green?</p><div class="grow"></div>${button('big', 'Yes, it is green', 'go', ['store'])}${button('plain', "No, or I can't tell<small>Then we use the charging cable instead</small>", 'go', ['cable'])}`,

  store: () => `${back('Back', 'go', ['icloud'])}<h2>Three steps, about ten minutes</h2><ol class="steps"><li><p>Get Apple's free program "iCloud".</p>${button('mini', 'Open the Microsoft Store for me', 'page', 'icloud')}</li>
    <li><p>Open it and sign in with the same Apple account as on your phone. The phone will show a code to type in.</p></li><li><p>Switch on <b>iCloud Photos</b>, and press <b>Apply</b> if there is such a button.</p></li></ol>
    <p class="soft small">Then come back here. The app notices by itself when your photos arrive.</p>${stuck()}<div class="grow"></div>${button('big', "I've done that", 'icloudwait')}${button('link', contact() ? `Or tell ${org()} in writing` : `Stuck? Tell ${org()}`, 'go', ['tell'])}`,

  arriving: () => `<div class="grow"></div><h2>Waiting for your iPhone photos to arrive</h2>${bar(0, 0)}<p class="soft">The first time, this can take an hour or more. You can close this window. The app offers them to you once they are here.</p><div class="grow"></div>${button('plain mid', 'Back to my folders', 'go', ['home'])}`,

  arrived: () => `<h2>Your iPhone photos are here</h2><p>Who should see them?</p><div class="grow"></div>${button('big', 'The whole family', 'addphotos', 'family')}${button('plain', onlyUs(), 'addphotos', 'personal')}${button('plain', 'Not now', 'photoslater')}<div class="grow"></div>
    <p class="soft small">Photos you take from now on arrive here by themselves and wait for your OK. ${org()} can always see everything in the archive.</p>`,

  cable: () => `${back('Back', 'go', ['which'])}<h2>Plug your phone into this computer</h2><ol class="steps"><li><p>Use the charging cable.</p></li><li><p>Unlock the phone.</p></li><li><p>If the phone asks, tap <b>Trust</b> or <b>Allow</b>.</p></li><li><p>On a phone that is not an iPhone, you may have to choose <b>File transfer</b> in the message about USB.</p></li></ol>
    ${stuck()}${bar(0, 0)}<p class="soft">Looking for a phone…</p><div class="grow"></div>${button('plain mid', 'Not now', 'go', ['home'])}`,

  plugged: () => `${back('Not now', 'go', ['home'])}<h2>Found ${esc(S.a.name)}</h2><p>Copy its photos and videos to this computer?</p><div class="note"><p>They get a folder of their own, <b>${esc(S.a.family.into)}</b>. Nothing on the phone is changed or removed. ${S.a.family.auto || S.a.personal.auto ? 'You said before that new photos from this phone are added without asking.' : 'Before anything is sent, you see a report.'}</p></div><div class="grow"></div>
    ${button('big', 'Copy them, to keep for the whole family', 'copyphone', 'family')}${button('plain', `Copy them, only for ${two() ? esc(S.st.person) : 'me'} and ${org()}`, 'copyphone', 'personal')}<p class="soft small">Only photos stored on the phone itself can be copied this way. To add newer ones later, plug the phone in again.</p>`,

  android: () => `${back('Back', 'go', ['which'])}<h2>Two ways to bring them in</h2><div class="grow"></div>${button('big', 'With the charging cable<small>Quick. Do it again whenever you want to add newer photos.</small>', 'go', ['cable'])}
    ${button('plain', "From Google Photos<small>Google sends a copy every two months. Setting it up takes a few steps on Google's website.</small>", 'go', ['google'])}<div class="grow"></div>`,

  google: () => `${back('Back', 'go', ['android'])}<h2>A copy from Google Photos</h2><ol class="steps"><li><p>Sign in on Google's page.</p>${button('mini', "Open Google's page for me", 'page', 'takeout')}</li><li><p>Make sure that only <b>Google Photos</b> is ticked, and press <b>Next step</b>.</p></li>
    <li><p>Choose <b>Export every 2 months for 1 year</b>, then <b>Create export</b>.</p></li><li><p>When Google's email arrives, press its <b>Download</b> button, on this computer.</p></li></ol>
    <p class="soft small">The app finds the download in your Downloads folder by itself. Google needs some hours to prepare it. In a year this has to be done again, and the app will remind you.</p>${stuck()}<div class="grow"></div>${button('big', 'Done', 'googledone')}`,

  places: () => `${back('Cancel', 'go', ['home'])}<h2>Which folder?</h2>${S.err ? `<div class="warn"><p>${esc(S.err)}</p></div>` : ''}
    ${S.d.map((p) => button('plain', esc(p.name), 'chosen', p)).join('')}${button('plain', 'Another folder…', 'pick')}${button('link', 'Look for things to add for me', 'find')}`,

  level: () => {
    const l = S.d.level;
    const t = { family: 'The whole family', personal: onlyUs() };
    const o = l === 'family' ? 'personal' : 'family';
    return `${back('Back', 'go', ['places'])}<h2>Who should see what is in ${esc(S.a.name)}?</h2><div class="grow"></div>
      ${button('big', `${t[l]}<small>Suggested for ${l === 'family' ? 'photos and videos' : 'documents'}</small>`, 'add', l)}${button('plain', t[o], 'add', o)}
      <div class="grow"></div><p class="soft small">This is about who may see it, not a lock: ${org()} can always see it. You can open a folder up to the whole family later. Taking it back is a request to ${org()}.</p>`;
  },

  scan: () => {
    const f = folder(S.a.id);
    const l = f?.looking;
    const off = S.st.banners.some((b) => b.id === 'offline');
    return `${S.a.chain ? sentNote() : ''}<div class="grow"></div><h2>Looking through ${esc(f?.name)}</h2>${S.a.chain ? moreLine(S.a.id) : ''}${bar(l?.done, l?.total)}
      <p class="soft">${off ? 'Waiting until the family archive can be reached, to see what it already has.' : l?.total ? `${num(l.done)} of ${num(l.total)} files checked against the family archive.` : 'Reading the folder.'} Nothing has been sent.</p><div class="grow"></div>${button('plain mid', 'Carry on without waiting', 'go', ['home'])}`;
  },

  report: () => {
    const r = S.d;
    const id = r.id;
    const first = r.phase < 2;
    const whom = r.level === 'family' ? 'for the whole family' : `for ${onlyUs().replace('Only me', 'only you').replace('Only ', 'only ')}`;
    let h = `${back('Not now', 'notnow', id)}${sentNote()}<h2>${r.add ? `${items(r.add)} from ${esc(r.name)} will be added, ${whom}.` : `Nothing new to add from ${esc(r.name)}.`}</h2>${moreLine(id)}
      <div class="note"><p>${seen(r.level, r.claude)} ${r.already || r.queued ? 'Nothing new is sent until you say so.' : 'Nothing has been sent yet.'}</p>${r.add && inside(r) ? `<p>${inside(r)}</p>` : ''}${r.claude || r.alone ? alone('folder', r.alone ? '' : null, { id, dir: '' }) : ''}</div><div class="rep">
      <section><div class="num">${num(r.already)}</div><h3>Already safe</h3><p class="d">${r.already ? `These are in the archive already${r.by ? ` (some were added by ${esc(r.by)})` : ''}. They will not be sent again.` : 'Nothing yet.'}</p></section>
      <section class="add"><div class="num">${num(r.add)}</div><h3>Will be added</h3><p class="d">${r.add ? `${size(r.add_bytes)} · ${howLong(r)}, in the background.${r.changed ? ` ${r.changed === r.add ? (r.add === 1 ? 'This is a newer version of a file that is' : 'These are newer versions of files that are') : `${num(r.changed)} of them ${r.changed === 1 ? 'is a newer version of a file that is' : 'are newer versions of files that are'}`} safe already. The earlier ${r.changed === 1 ? 'version is' : 'versions are'} kept too.` : ''}` : 'Nothing is waiting to be sent.'}${r.queued ? ` ${items(r.queued)} on the way now.` : ''}</p>`;
    if (r.add)
      h += S.a.open
        ? `${finder(id)}<ul>${r.subs.map((c) => `<li><label>${tick('tick', { id, sel: c.sel }, c)}<span>${esc(c.title)}</span></label><span class="c">${num(c.free - c.held)}</span>${button('mini', 'Look inside', 'go', ['inside', { id, sub: c.sel.sub }])}</li>`).join('')}</ul><p class="d">Untick a folder, or look inside, to hold things back.</p>`
        : `<p class="d">${button('link', 'Show the folders inside', 'go', ['report', { id, open: 1 }])}</p>`;
    h += `</section><section class="held"><div class="num">${num(r.held)}</div><h3>Held back by you</h3>`;
    if (!r.held) h += `<p class="d">Nothing. If there is something you would rather not send, ${S.a.open ? 'untick it above' : 'choose "Show the folders inside" and untick it'}. It stays on your computer and you can put it back at any time.</p>`;
    else
      h += `<p class="d">These stay on your computer and are not sent. You will not be asked about them again.</p><ul>${r.held_list
        .map((x) =>
          x.items.length
            ? x.items.map((i) => `<li><span class="nm">${esc(i.name)}${x.sub === '.' ? '' : ` in "${esc(x.title)}"`}</span>${button('mini', 'Put back', 'putfile', { id, file: i.id })}</li>`).join('')
            : `<li><span class="nm">${x.whole ? `The folder "${esc(x.title)}"` : `${items(x.n)} in "${esc(x.title)}"`}</span><span class="c">${num(x.n)}</span>${button('mini', 'Show them', 'go', ['group', { id, sel: { sub: x.sub, held: true }, title: `Held back in ${x.title}` }])}${button('mini', x.whole ? 'Put back' : 'Put all back', 'putsel', { id, sel: { sub: x.sub } })}</li>`)
        .join('')}</ul>`;
    h += `</section><section><div class="num">${num(r.skipped)}</div><h3>Skipped by the app</h3><p class="d">${r.skipped ? esc(r.skipped_why.map((w, i) => (i ? w[0].toLowerCase() + w.slice(1) : w)).join(', ')) + '.' : 'Nothing is skipped.'} ${button('link', 'See why, or change it', 'go', ['rules', { id, from: S.a }])}</p></section>`;
    if (r.unreadable) h += `<section><div class="num">${num(r.unreadable)}</div><h3>Could not be read</h3><ul>${r.unread_list.map((u) => `<li><span class="nm">${esc(u.name)}: ${esc(u.why || '')}</span></li>`).join('')}</ul><p class="d">The app tries these again by itself.</p></section>`;
    if (r.cloud) h += `<section><div class="num">${num(r.cloud)}</div><h3>Not on this computer yet</h3><p class="d">Still in iCloud or OneDrive. To keep them safe too: open the folder, right-click inside it, and choose "Always keep on this device". ${button('mini', 'Open the folder for me', 'openfile', { folder: id })}</p></section>`;
    if (r.checking) h += `<section><div class="num">${num(r.checking)}</div><h3>Still being looked at</h3><p class="d">New or changing files. They will be in the next report.</p></section>`;
    if (r.often.length) h += `<section><div class="num">${num(r.often.length)}</div><h3>Changing all the time</h3><ul>${r.often.slice(0, 5).map((n) => `<li><span class="nm">${esc(n)}</span></li>`).join('')}</ul><p class="d">${r.often.length === 1 ? 'This file is large and keeps' : 'These files are large and keep'} changing. An earlier version is safe, and a newer one is looked at about once a week.</p></section>`;
    const yes = { id, as_of: r.as_of, expect: r.add };
    const small = `<small>${forWhom(r.level)}</small>`;
    const out = !first ? '' : S.sure?.what === 'leaveout'
      ? `<div class="note"><p>Leave ${esc(r.name)} out? ${r.already ? 'Nothing new from it will be sent. What is in the archive already stays there.' : 'Nothing from it will be sent.'} You can add it again at any time.</p><span class="row">${button('mini', 'No, back to the report', 'unsure')}${button('mini', 'Yes, leave it out', 'leaveout', id)}</span></div>`
      : button('link', 'Leave this folder out after all', 'sure', { what: 'leaveout' });
    return `${h}</div><p class="soft small">New files that appear in this folder later will ${r.auto ? 'be added by themselves.' : 'wait for your OK.'}</p>
      ${r.add || first ? heldNote(r.add) : ''}${r.add ? button('big', `Add ${items(r.add)}${small}`, 'accept', yes) : first ? button('big', `Look after this folder${small}`, 'accept', yes) : button('big', 'Done', 'go', ['home'])}${out}`;
  },

  // a few new things: the things themselves, not a report about them
  private: () => {
    const { ask, name, level } = S.d;
    const n = ask.reduce((t, x) => t + x.n, 0);
    const these = n === 1 ? 'this' : 'these';
    return `${back('Back to the report', 'go', ['report', { id: S.a.id, chain: S.a.chain }])}<h2>Should ${these} go too?</h2><p>${n === 1 ? 'The name suggests' : 'The names suggest'} something private. ${level === 'family' ? `If you add ${n === 1 ? 'it, it is' : 'them, they are'} kept for <b>the whole family</b>.` : `If you add ${n === 1 ? 'it' : 'them'}, <b>${org()} can see ${n === 1 ? 'it' : 'them'}</b>.`}</p>
      <div class="rep"><section class="one"><ul>${ask.slice(0, 8).map((x) => `<li><span class="nm">${x.dir ? `The folder "${esc(x.name)}"` : esc(x.name)}</span>${x.dir ? `<span class="c">${items(x.n)}</span>` : ''}</li>`).join('')}</ul>${ask.length > 8 ? `<p class="d">And ${num(ask.length - 8)} more.</p>` : ''}</section></div>
      <p class="soft small">What you leave out stays on your computer and is not sent. Everything else from ${esc(name)} is added.</p><div class="grow"></div>
      ${button('big', `Leave ${these} out`, 'withoutprivate', S.a)}${button('plain', `Add ${these} too`, 'withprivate', S.a)}${button('link', 'Choose one by one', 'go', ['report', { id: S.a.id, open: 1, chain: S.a.chain }])}`;
  },

  few: () => {
    const d = S.d;
    const a = S.a;
    const id = d.id;
    const fresh = d.items.filter((x) => !x.known);
    const one = fresh.length === 1;
    const ids = d.items.map((x) => x.id);
    const look = (i) => act('go', ['look', { id, sel: { ids }, at: i, title: 'Back', back: ['few', { id, keep: a.keep, chain: a.chain }] }]);
    const mark = (x) => (x.known ? 'Already in the archive' : x.tick === 'held' ? 'Held back' : '');
    const t = (x) => (x.known ? '' : tick('tickfile', { id, file: x.id }, { held: x.tick === 'held' ? 1 : 0, free: 1 }).replace('<input', `<input aria-label="${esc(x.name)}, add this one"`));
    const tile = (x, i) => `<div class="ft${x.tick === 'held' ? ' off' : ''}"><div class="tile${x.tick === 'held' ? ' off' : ''}">${img('f', x.id, 320)}<button class="pic" ${look(i)} aria-label="Look at ${esc(x.name)}"></button>${x.known ? '' : `<label>${t(x)}</label>`}</div><p class="small">${x.video ? '▶ ' : ''}${esc(x.name)}${x.changed ? ' · newer version' : ''}${mark(x) ? `<br><b>${mark(x)}</b>` : ''}</p></div>`;
    const frow = (x, i) => `<div class="frow${x.tick === 'held' ? ' off' : ''}"><label class="tk">${t(x)}</label><span class="kb">${esc(x.badge)}</span><span class="fn">${button('link', esc(x.name), 'go', ['look', { id, sel: { ids }, at: i, title: 'Back', back: ['few', { id, keep: a.keep, chain: a.chain }] }])}<span class="soft small">${esc([x.day, size(x.size), x.changed ? 'newer version' : '', mark(x)].filter(Boolean).join(' · '))}</span></span></div>`;
    const us = `Only ${two() ? esc(S.st.person) : 'you'} and ${org()}`;
    let h = `${back('Not now', 'notnow', id)}${sentNote()}${two() ? `<p class="soft small">${esc(S.st.person)}'s folder</p>` : ''}<h2>${one ? '1 new item' : `${num(fresh.length)} new items`} in ${esc(d.name)}</h2>${moreLine(id)}
      <div class="note"><p>${d.level === 'family' ? `${one ? 'This' : 'These'} will be kept for the whole family.` : `${us} will be able to see ${one ? 'this' : 'these'}.`} Nothing is sent until you say so.</p></div>`;
    if (d.one) {
      const x = d.x;
      h += `${viewer('f', d)}<p><b>${x.video ? '▶ ' : ''}${esc(x.name)}</b><br><span class="soft small">${esc([x.day, size(x.size)].join(' · '))}</span></p>`;
    } else {
      h += d.grid ? `<div class="tiles few${d.items.length > 4 ? ' many' : ''}">${d.items.map(tile).join('')}</div>` : `<div>${d.items.map(frow).join('')}</div>`;
      h += '<p class="soft small">A tick means it will be added. Untick anything you would rather not send: it stays on your computer, and you will not be asked about it again.</p>';
    }
    if (d.n && d.secs >= 90) h += `<p class="soft small">${size(d.bytes)} · ${howLong(d)}, in the background.</p>`;
    if (d.changed) h += `<p class="soft small">${d.one ? 'This is a newer version of a file that is' : d.changed === 1 ? '1 of these is a newer version of a file that is' : `${num(d.changed)} of these are newer versions of files that are`} safe already. The earlier ${d.changed === 1 ? 'version is' : 'versions are'} kept too.</p>`;
    if (d.known) {
      const by = [...new Set(d.items.filter((x) => x.known).map((x) => x.by))];
      const who = by.length === 1 && by[0] ? ` (added by ${esc(by[0])})` : '';
      h += `<p class="soft small">${d.known === 1 ? `1 of these is in the family archive already${who}, so it is not sent again. Saying yes keeps it` : `${num(d.known)} of these are in the family archive already${who}, so they are not sent again. Saying yes keeps them`} under your name too.</p>`;
    }
    if (d.checking) h += `<p class="soft small">${d.checking === 1 ? '1 more is still being looked at. It' : `${num(d.checking)} more are still being looked at. They`} will wait for your OK another time.</p>`;
    if (d.n) {
      h += `${heldNote(d.n)}${button('big', `${d.n === 1 ? 'Add this one' : `Add these ${num(d.n)}`}<small>${forWhom(d.level)}</small>`, 'acceptfew', { id, as_of: d.as_of })}`;
      if (d.one) h += button('plain', 'Hold this one back<small>It stays on your computer and is not sent. You can put it back at any time.</small>', 'fewhold', { id, file: d.x.id });
    } else h += `<div class="note"><p>Nothing will be added. What you unticked stays on your computer, and you will not be asked about it again. To change your mind, tick it again.</p></div>${button('big', 'Back to my folders', 'go', ['home'])}`;
    return `${h}${button('link', 'See the full report', 'go', ['report', { id, chain: a.chain }])}`;
  },

  rules: () => {
    const from = S.a.from ? ['report', S.a.from] : ['home'];
    return `${back('Back', 'go', from)}<h2>What the app skips in ${esc(S.d.name)}</h2><div class="rep"><section class="one"><ul>${S.d.list
      .map((x) => `<li><label><input type="checkbox" ${x.switch ? `${x.on ? 'checked' : ''} ${act('switch', { id: S.a.id, switch: x.switch })}` : 'checked disabled'}><span>Skip: ${esc(x.reason)}${x.layer === 'organiser' ? ` <span class="soft small">· set by ${org()}</span>` : ''}</span></label><span class="c">${num(x.n)}</span></li>`)
      .join('')}</ul></section></div><p class="soft small">Untick a line to include those files. Things you held back yourself are listed in the report, where you can put them back.</p>`;
  },

  inside: () => {
    const x = S.d;
    const { id, sub } = S.a;
    const name = sub === '.' ? x.name : sub;
    return `${back('Back to the report', 'go', ['report', { id, open: 1 }])}<h2>${esc(name)}</h2><p class="soft">${items(x.n)}. You do not have to look through them. Untick anything you would rather not send.</p>${finder(id, sub)}${sub === '.' ? '' : alone('folder', x.alone, { id, dir: sub })}
      ${x.look.length ? `<h3 class="sec">Worth a look</h3>${x.look.map((c) => card(c, id)).join('')}` : ''}<h3 class="sec">Everything, arranged</h3>${views('inside', { id, sub }, x.view)}
      ${x.groups.map((c) => card(c, id)).join('')}<p class="soft small">${num(x.held)} held back in this folder · ${num(x.go)} will be added</p><div class="grow"></div>${button('big', 'Back to the report', 'go', ['report', { id, open: 1 }])}`;
  },

  group: () => {
    const g = S.d;
    const a = S.a;
    const up = !a.sel.sub || (a.sel.held && !a.sel.key && !a.sel.special) ? ['report', { id: a.id, open: 1 }] : ['inside', { id: a.id, sub: a.sel.sub, view: a.sel.view }];
    const n = g.items.length;
    const line = (c, t) => `<label class="line">${tick('tick', { id: a.id, sel: c.sel }, c)}<b>${esc(t)}</b><span class="soft small">· ${items(c.n)}</span></label>`;
    let h = `${back('Back', 'go', up)}<h2>${esc(a.title || g.title)}</h2>`;
    if (a.sel.find) h += finder(a.id, a.sel.sub, a.sel.find);
    if (!g.total) return `${h}<p class="soft">${a.sel.find ? 'No name here matches that. Try part of a word.' : 'Nothing is here any more.'}</p>`;
    h += `<p class="soft">Showing ${num(n)} of ${num(g.total)}. A tick means it will be added. Click ${g.grid ? 'a picture' : 'a name'} to look at it.</p>${line(g.all, 'Everything here')}`;
    const t = (x) => tick('tickfile', { id: a.id, file: x.id }, { held: x.tick === 'held' ? 1 : 0, free: 1, locked: x.tick === 'safe' }).replace('<input', `<input aria-label="${esc(x.name)}, add this one"`);
    const row = (x, i) => `<div class="frow${x.tick === 'held' ? ' off' : ''}"><label class="tk">${t(x)}</label><span class="kb">${esc(x.badge)}</span><span class="fn">${button('link', esc(x.name), 'go', ['look', { ...a, at: i }])}<span class="soft small">${esc([x.dir && !g.dirs.length ? x.dir.split('/').slice(a.sel.sub ? 1 : 0).join(' › ') : '', x.day, size(x.size), x.tick === 'held' ? 'Held back' : x.tick === 'safe' ? 'Safe' : x.changed ? 'Newer version' : ''].filter(Boolean).join(' · '))}</span></span></div>`;
    if (g.grid) {
      let last = null;
      g.items.forEach((x, i) => {
        if (x.day !== last) {
          h += `${last ? '</div>' : ''}${line(g.days.find((d) => d.title === x.day), x.day)}<div class="tiles">`;
          last = x.day;
        }
        h += `<div class="tile${x.tick === 'held' ? ' off' : ''}">${img('f', x.id, 320)}<button class="pic" ${act('go', ['look', { ...a, at: i }])} aria-label="Look at ${esc(x.name)}"></button><label>${t(x)}</label><span>${x.tick === 'held' ? 'Held back' : x.tick === 'safe' ? 'Safe' : `${x.video ? '▶ ' : ''}${esc(x.name)}`}</span></div>`;
      });
      h += '</div>';
    } else {
      let last = null;
      h += g.items
        .map((x, i) => {
          const d = x.dir !== last && g.dirs.find((d) => d.dir === x.dir);
          last = x.dir;
          return `${d ? line(d, d.title) : ''}${row(x, i)}`;
        })
        .join('');
    }
    if (n < g.total) h += button('plain mid', `Show ${num(Math.min(24, g.total - n))} more`, 'swap', ['group', { ...a, upto: n + 24 }]);
    return `${h}<p class="soft small">${num(g.all.held)} held back here</p>${g.dir ? alone('folder', g.alone, { id: a.id, dir: g.dir }) : ''}`;
  },

  look: () => {
    const { g, x } = S.d;
    const a = S.a;
    if (!x) return `${back('Back', 'go', a.back || ['group', { ...a, at: undefined }])}<p class="soft">It is no longer there.</p>`;
    const to = (at) => ['look', { ...a, at }];
    return `${back(a.title || 'Back', 'go', a.back || ['group', { ...a, at: undefined, upto: Math.max(24, a.at + 1) }])}
      ${viewer('f', S.d)}
      <p class="soft small">${esc([x.name, x.dir.replaceAll('/', ' › '), x.day, size(x.size), `${num(a.at + 1)} of ${num(g.total)}`].filter(Boolean).join(' · '))}</p>
      <div class="row">${button('plain mid', '‹ Previous', 'swap', to(a.at - 1), a.at ? '' : 'disabled')}${button('plain mid', 'Next ›', 'swap', to(a.at + 1), a.at + 1 < g.total ? '' : 'disabled')}</div>
      ${x.tick === 'safe' ? '<div class="note"><p>This one is already safe.</p></div>' : button('big', x.tick === 'held' ? 'Put this one back' : 'Hold this one back', 'lookhold', { id: a.id, file: x.id, held: x.tick === 'held' })}
      ${x.tick === 'held' ? '' : alone('file', x.alone, { id: a.id, file: x.id })}${button('link', 'Open it in its usual program', 'openfile', { file: x.id })}`;
  },

  // ---------------------------------------------------------- getting back

  back: () => {
    const d = S.d;
    let h = `${back('Back', 'go', ['home'])}<h2>Get something back</h2>${cannot()}`;
    if (S.picks.length) h += `<div class="note"><p>${S.picks.length === 1 ? '1 thing' : `${S.picks.length} things`} chosen to get back.</p>${button('mini', 'Continue', 'go', ['bwhere'])}</div>`;
    if (!d.folders.length) return `${h}<p class="soft">Nothing is in the archive yet. Once you have added something, you can get it back here.</p>`;
    h += `<label for="q">What are you looking for?</label><input class="search" id="q" type="search" autocomplete="off" placeholder="A word from the name, a folder or a year" value="${esc(S.q)}"><div id="results"></div>`;
    if (d.missing) h += `<div class="card"><span class="txt"><b>Missing from this computer</b><span class="soft small"> · ${items(d.missing)} safe, but no longer here</span></span>${button('mini', 'See them', 'go', ['bmissing'])}</div>`;
    return `${h}<h3 class="sec">Or open a folder</h3>${d.folders
      .map((f) => `<div class="card"><span class="txt"><b>${esc(f.name)}</b><span class="soft small"> · ${items(f.n)} safe${f.place === 'stopped' ? ' · no longer looked after' : f.place === 'elsewhere' ? ` · from ${esc(f.computer)}` : ''}</span></span>
        ${button('mini', 'Get all back', 'pickup', { folder: f.id, label: `Everything in "${f.name}"` })}${button('mini', 'Open', 'go', ['bfolder', { id: f.id }])}</div>`)
      .join('')}`;
  },

  bmissing: () => `${back('Get something back', 'go', ['back'])}<h2>Missing from this computer</h2>
    <p class="soft">These are safe in the family archive but are no longer where the app found them. If you deleted them on purpose: the archive may now hold the only copy.</p>${cannot()}
    ${S.d.slice(0, 50).map((x) => `<div class="card">${x.whole ? '<span class="fold" aria-hidden="true"></span>' : `<span class="kb">${esc(x.badge || 'FILE')}</span>`}<span class="txt"><b>${esc(x.label)}</b><span class="soft small"> · ${x.whole ? `${items(x.n)} · ` : ''}was in ${esc(x.where)}</span></span>${button('mini', 'Get back', 'pickup', x.pick)}</div>`).join('')}
    ${S.d.length > 50 ? `<p class="soft small">And ${num(S.d.length - 50)} more. Search by name to find a particular one.</p>` : ''}
    ${S.d.length ? `<div class="grow"></div>${button('big', `Get all ${num(S.d.reduce((n, x) => n + x.n, 0))} back`, 'pickall')}` : '<div class="note"><p>Nothing is missing. Everything in the archive is also on this computer.</p></div>'}`,

  bfolder: () => {
    const d = S.d;
    return `${back('Get something back', 'go', ['back'])}<h2>${esc(d.name)}</h2><p class="soft">${items(d.n)} safe. ${d.level === 'family' ? 'Kept for the whole family.' : `Only you and ${org()} can see these.`}</p>${cannot()}
      ${d.subs.map((c) => backCard(c, d.id, ['binside', { id: d.id, sub: c.sel.sub, name: c.title, of: d.name }])).join('')}${asking(items(d.n), { id: d.id })}<div class="grow"></div>${button('big', `Get all of ${esc(d.name)} back`, 'pickup', { folder: d.id, label: `Everything in "${d.name}"` })}`;
  },

  binside: () => {
    const { id, sub, name, of } = S.a;
    return `${back(of, 'go', ['bfolder', { id }])}<h2>${esc(name)}</h2>${views('binside', { id, sub, name, of }, S.d.view)}
      ${S.d.groups.map((c) => backCard(c, id, ['bgroup', { id, sel: c.sel, title: c.title, name, of }], `"${c.title}" in "${name}"`)).join('')}`;
  },

  bgroup: () => {
    const g = S.d;
    const a = S.a;
    const n = g.items.length;
    const open = (x) => act('go', ['bitem', { sid: x.id, back: ['bgroup', a] }]);
    let h = `${back(a.name, 'go', ['binside', { id: a.id, sub: a.sel.sub, name: a.name, of: a.of, view: a.sel.view }])}<h2>${esc(a.title)}</h2><p class="soft">Showing ${num(n)} of ${num(g.total)}. Click one to look at it.</p>${cannot()}`;
    h += g.grid
      ? `<div class="tiles">${g.items.map((x) => `<div class="tile">${img('o', x.id, 320)}<button class="pic" ${open(x)} aria-label="Look at ${esc(x.name)}"></button><span>${x.missing ? 'Not on this computer' : esc(x.name)}</span></div>`).join('')}</div>`
      : g.items.map((x) => backRow({ ...x, status: x.missing ? 'gone' : 'here' }, ['bgroup', a])).join('');
    if (n < g.total) h += button('plain mid', `Show ${num(Math.min(24, g.total - n))} more`, 'swap', ['bgroup', { ...a, upto: n + 24 }]);
    return `${h}${asking(items(g.total), { id: a.id, sel: a.sel })}<div class="grow"></div>${button('big', `Get all ${num(g.total)} back`, 'pickup', { folder: a.id, sel: a.sel, label: `"${a.title}" in "${a.name}"` })}`;
  },

  bitem: () => {
    const { x } = S.d;
    let h = `${back('Back', 'go', S.a.back || ['back'])}${cannot()}${viewer('o', S.d)}
      <p><b>${esc(x.name)}</b><br><span class="soft small">${esc([x.where, x.day, size(x.size), x.missing ? 'not on this computer' : 'still on this computer'].join(' · '))}</span></p>`;
    if (S.sure) return `${h}<div class="note"><p><b>Ask for this to be removed from the archive?</b><br>${org()} will be asked. The file on this computer is not touched. If someone else added the same file, theirs stays.</p></div>
      <div class="row">${button('plain mid', 'Keep it', 'unsure')}${button('plain mid', 'Ask to remove', 'remove', x.id)}</div>`;
    h += button('big', x.missing ? 'Get this back' : 'Get a copy', 'pickup', { sid: x.id });
    if (x.versions.length) h += `<h3 class="sec">Earlier versions</h3>${x.versions.map((v) => `<div class="card"><span class="txt">As it was on <b>${esc(v.day)}</b></span>${button('mini', 'Get this version', 'pickup', { sid: v.sid, version: true })}</div>`).join('')}`;
    return h + (x.asked ? `<div class="note"><p>You have asked for this to be removed. It stays here until ${org()} has decided.</p></div>` : button('link', 'Ask for this to be removed from the archive', 'sure', 'remove'));
  },

  bwhere: () => {
    const p = S.d;
    let h = back('Choose something else as well', 'go', ['back']);
    if (!p) return `${h}<h2>Nothing chosen</h2>`;
    const one = p.n === 1;
    const [it, was] = one ? ['it', 'it was'] : ['them', 'they were'];
    const orig = p.miss + p.versions;
    const main = orig > 0 && p.no_place <= orig;
    const dead = S.st.state === 'disconnected' ? 'disabled' : '';
    h += `<h2>Where should ${one ? 'it' : 'they'} go?</h2>${cannot()}${p.labels.map((l, i) => `<div class="card"><span class="txt"><b>${esc(l.label)}</b><span class="soft small"> · ${l.version ? 'earlier version' : items(l.n)}</span></span>${button('mini', 'Remove from this list', 'drop', i, `aria-label="Take ${esc(l.label)} off the list"`)}</div>`).join('')}`;
    if (!orig && p.there) h += `<div class="note"><p><b>${one ? 'This is' : 'These are'} still on this computer,</b> where ${was} when the app sent ${it}. You can have a separate copy if you want one.</p></div>`;
    if (p.no_place) h += `<p class="soft">${p.no_place === p.n ? (one ? 'It' : 'They') : items(p.no_place)} cannot go back where ${p.no_place === 1 ? 'it was' : 'they were'}, because ${p.cloud ? 'that folder belongs to iCloud, and copies put there would go to the phone as well' : p.drive ? 'that drive is not connected' : 'it was on a different computer'}.</p>`;
    let o = '';
    if (orig) {
      const t = p.versions === p.n
        ? [`Put ${it} beside the newer version`, `The newer one is kept. This one has its date in the name.`]
        : [p.no_place ? `Put ${num(orig)} back where ${orig === 1 ? 'it was' : 'they were'} and ${num(p.no_place)} on the desktop` : `Put ${it} back where ${was}`, p.there ? `${num(orig)} will be put back. ${num(p.there)} still there and will not be touched.` : 'Nothing already on this computer is replaced.'];
      o = button(main ? 'big' : 'plain', `${t[0]}<small>${t[1]}</small>`, 'fetch', true, p.room_back ? dead : 'disabled');
    }
    const d = button(main ? 'plain' : 'big', `Put ${p.there && !orig ? 'a copy' : it} in a new folder on the desktop<small>Called "${esc(p.desk)}"</small>`, 'fetch', false, p.room_desk ? dead : 'disabled');
    h += main ? o + d : d + o;
    return `${h}<p class="soft small">Needs about ${size(p.bytes)}. This computer has ${size(p.free)} free.</p>${p.room_desk ? '' : '<div class="warn"><p><b>There is not enough room on this computer.</b> Make some room, or choose less.</p></div>'}`;
  },

  getting: () => {
    const g = S.st.getting;
    return `<div class="grow"></div><h2>Getting back${g ? ` ${num(Math.min(g.done + 1, g.total))} of ${num(g.total)}` : ''}</h2>${bar(g?.done, g?.total)}
      <p class="soft">${g?.stuck ? "The archive can't be reached right now. It starts by itself as soon as it can." : 'You can close this window. It will carry on by itself.'}</p><div class="grow"></div>${button('plain mid', 'Back to my folders', 'go', ['home'])}`;
  },

  got: () => {
    const g = S.st.got || {};
    const t = [];
    const good = g.n - (g.desk || 0) - (g.versions || 0);
    if (g.back && good > 0) t.push(`${g.desk || g.versions ? items(good) : g.n === 1 ? 'It is' : 'They are'}${g.desk || g.versions ? ` ${is(good)}` : ''} back in ${g.n === 1 ? 'its' : 'their'} own place.`);
    if (g.versions) t.push(`${g.versions === 1 ? 'The earlier version is' : 'The earlier versions are'} beside the newer one, with the date in the name.`);
    if (g.desk) t.push(`${g.back || g.versions ? items(g.desk) : g.n === 1 ? 'It' : 'They'} ${is(g.desk)} in "${esc(g.name)}" on the desktop.`);
    return `<div class="grow"></div>${g.n ? '<div class="check" aria-hidden="true">✓</div>' : ''}<h2 class="mid">${items(g.n || 0)} ${is(g.n)} back</h2><p class="soft mid">${t.join(' ')} Still safe in the family archive as well.</p>
      ${g.failed ? `<div class="warn"><p><b>${items(g.failed)} could not be brought back:</b> ${esc(g.names.join(', '))}. Tell ${org()}.</p></div>` : ''}<div class="grow"></div>${button('big', 'Open the folder', 'openplace')}${button('plain mid', 'Done', 'go', ['home'])}`;
  },

  newpc: () => {
    const { folders, total } = S.d;
    return `<h2>Welcome back, ${esc(S.st.person)}.</h2><p>This is a new computer, and your things are safe in the family archive. Would you like them on this one?</p>
      ${folders.map((f) => `<div class="card"><span class="txt"><b>${esc(f.name)}</b><span class="soft small"> · ${items(f.n)}${f.cloud ? ' · comes to this computer by itself once iCloud is set up' : f.same ? '' : ` · was in ${esc(f.old)}, will go in ${f.into}`}</span></span></div>`).join('')}
      ${total ? button('big', `Put my things on this computer<small>${items(total)}, in the same folders as on your other computer</small>`, 'allback') : ''}${button('plain', 'Let me choose', 'newpcgo', 'back')}${button('plain', 'Not now<small>They stay safe in the archive, and you can do this at any time</small>', 'newpcgo', 'home')}`;
  },
};

function folderCard(f, st) {
  const id = f.id;
  let t;
  if (!f.connected) t = `Can't be found right now.${f.already ? ` ${items(f.already)} from it ${is(f.already)} safe.` : ''}`;
  else if (f.phase === 0) t = f.looking?.total ? `Looking through it: ${num(f.looking.done)} of ${num(f.looking.total)}.` : 'Looking through it.';
  else if (f.phase === 1) t = 'The report is ready. Nothing has been sent.';
  else {
    t = `${num(f.already + f.gone)} safe`;
    if (f.gone) t += ` · ${num(f.gone)} no longer on this computer`;
    if (f.sending) t += ` · sending ${num(f.sending.done)} of ${num(f.sending.total)}`;
    if (f.pending && !f.auto) t += ` · ${num(f.pending)} waiting for your OK`;
    if (f.unreadable) t += ` · ${num(f.unreadable)} could not be read`;
  }
  if (f.alone && f.level === 'family') t += ` · only ${org()} looks it over`;
  if (f.claude) t += ' · pictures looked over by Claude';
  if (f.asked_personal) t += ` · You asked ${org()} to make this personal again`;
  const ready = f.phase >= 1 && f.connected;
  let h = `<div class="card"><span class="fold" aria-hidden="true"></span><div class="txt"><b>${esc(f.name)}</b> <span class="who${f.level === 'family' ? '' : ' me'}">${f.level === 'family' ? 'For the whole family' : `Only ${two() ? esc(st.person) : 'me'} and ${org()}`}</span><div class="soft small">${t}</div></div>
    ${ready && f.pending ? button('mini', 'See the report', 'go', ['report', { id }]) : ''}${button('mini', 'More', 'more', id, `aria-expanded="${S.more === id}" aria-label="More about ${esc(f.name)}"`)}`;
  if (S.more === id) {
    const sure = S.sure?.id === id && S.sure.what;
    if (sure === 'stop') h += `<div class="acts"><div class="note">Stop looking after ${esc(f.name)}? New files in it will no longer be added. Everything already safe stays in the archive, and nothing on this computer changes.</div>${button('mini', 'Keep looking after it', 'unsure')}${button('mini', 'Stop looking after it', 'stop', id)}</div>`;
    else if (sure === 'open') h += `<div class="acts"><div class="note">Keep ${esc(f.name)} for the whole family? Taking it back later is a request to ${org()}.</div>${button('mini', 'Keep it personal', 'unsure')}${button('mini', 'Share with the whole family', 'openup', id)}</div>`;
    else if (sure === 'auto') h += `<div class="acts"><div class="note"><p>${autoText(f, st, f.pending)}</p></div>${button('mini', 'No, keep asking me', 'unsure')}${button('mini', 'Yes, add without asking', 'auto', [id, true])}</div>`;
    else {
      const also = [f.held && `${num(f.held)} held back by you`, f.skipped && `${num(f.skipped)} skipped by the app`].filter(Boolean).join(' · ');
      h += `<div class="acts">${ready && !f.pending ? button('mini', 'See the report', 'go', ['report', { id }]) : ''}${ready ? button('mini', 'What the app skips', 'go', ['rules', { id }]) : ''}
        ${f.connected ? '' : button('mini', 'Show me where it is now', 'relocate', id)}${f.level === 'personal' ? button('mini', 'Share with the whole family', 'sure', { id, what: 'open' }) : f.asked_personal ? '' : button('mini', f.phase === 2 ? 'Ask to make it personal again' : 'Make it personal', 'askpersonal', id)}${button('mini', 'Stop looking after this folder', 'sure', { id, what: 'stop' })}
        <div class="soft small all">${also ? `${also}. ` : ''}${f.phase === 2 ? `New files here ${f.auto ? 'are added without asking' : 'wait for your OK'}. ${f.auto ? button('link', 'Ask me first from now on', 'auto', [id, false]) : button('link', 'Change', 'sure', { id, what: 'auto' })}` : ''}</div><div class="all">${alone('folder', f.alone ? '' : null, { id, dir: '' })}</div></div>`;
    }
  }
  return `${h}</div>`;
}

/** Asking for more than one thing to be removed. */
const asking = (n, what) => (S.sure?.what === 'removeall'
  ? `<div class="note"><p><b>Ask for ${n} to be removed from the archive?</b><br>${org()} will be asked. The files on this computer are not touched. If someone else added the same files, theirs stay.</p><span class="row">${button('mini', 'Keep them', 'unsure')}${button('mini', 'Ask to remove them', 'removeall', what)}</span></div>`
  : button('link', 'Ask for all of these to be removed from the archive', 'sure', { what: 'removeall' }));

function cannot() {
  if (S.st.state === 'disconnected') return `<div class="warn"><p><b>This computer is no longer connected to the family archive.</b> Your things are still safe. Ask ${org()} for a new invitation.${contact() ? ` ${contact()}` : ''}</p></div>`;
  if (S.st.banners.some((b) => b.id === 'offline')) return `<div class="warn"><p><b>Can't reach the family archive right now.</b> Nothing is lost. You can still choose what you want, and it will come back as soon as the archive can be reached.</p></div>`;
  return '';
}
const backCard = (c, id, to, label = `The folder "${c.title}"`) =>
  `<div class="card"><span class="txt"><b>${esc(c.title)}</b><span class="soft small"> · ${items(c.n)} · ${esc(c.kinds)}${c.missing ? ` · ${c.missing === c.n ? 'none of it' : `${num(c.missing)} not`} on this computer` : ''}</span></span>${button('mini', 'Get all back', 'pickup', { folder: id, sel: c.sel, label })}${button('mini', 'Open', 'go', to)}</div>`;
function backRow(x, from) {
  const note = { gone: 'Not on this computer', here: 'Still on this computer', held: 'Held back by you, so never sent. It is only on this computer.', unsent: 'Not sent yet. It is only on this computer.', sending: 'On its way to the archive now.' }[x.status];
  const home = x.status === 'gone' || x.status === 'here';
  return `<div class="frow"><span class="kb">${esc(x.badge)}</span><span class="fn">${home ? button('link', esc(x.name), 'go', ['bitem', { sid: x.id, back: from }]) : `<span>${esc(x.name)}</span>`}<span class="soft small">${esc([x.where, x.day, size(x.size), note, x.versions ? `${x.versions} earlier ${x.versions === 1 ? 'version' : 'versions'}` : ''].filter(Boolean).join(' · '))}</span></span>
    ${home ? button('mini', x.status === 'gone' ? 'Get back' : 'Get a copy', 'pickup', { sid: x.id }) : ''}</div>`;
}

let asked = 0;
async function search() {
  const mine = ++asked;
  const el = $('results');
  if (!el) return;
  if (S.q.trim().length < 2) { el.innerHTML = ''; return; }
  const r = await engine.call('back_search', { q: S.q });
  if (mine !== asked || !$('results')) return;
  const box = $('results');
  setTimeout(() => audible(box));
  box.innerHTML = r.total
    ? `<p class="soft small">${items(r.total)} found${r.gone_first ? ', the ones missing from this computer first' : ''}.</p>${r.items.map((x) => backRow(x, ['back', {}])).join('')}${r.total > r.items.length ? `<p class="soft small">Showing ${r.items.length}. Add another word, such as a year, to narrow it down.</p>` : ''}`
    : `<div class="note"><p><b>Nothing in the archive matches "${esc(S.q.trim())}".</b> Try one word, or part of a word. Things the app skipped, and folders it never looked after, were not sent.</p></div>`;
}

// ------------------------------------------------------------ what buttons do

const home = () => go('home');
/** From now on it is about this person. What was chosen or looked at for the
 *  other one means nothing here. */
function turnTo(i) {
  if (i !== S.who) Object.assign(S, { picks: [], q: '', peeked: null });
  S.who = i;
  S.st = S.all[i] || S.all[0];
}
const DO = {
  go: ([screen, a]) => {
    S.err = null;
    // asked for by hand: it may be led back to again
    if ((screen === 'report' || screen === 'few') && a?.id) S.notnow.delete(a.id);
    return go(screen, a);
  },
  swap: ([screen, a]) => go(screen, a, true),
  async join(_, form) {
    const link = form.elements.link.value;
    const from = S.a.from;
    try {
      const x = await engine.call('join', { link });
      S.err = null;
      await refresh();
      if (x?.second) return go('second', x.second);
      await arrive();
    } catch (e) {
      S.err = String(e);
      S.a = { link, from };
      render();
    }
  },
  async addsecond(a) {
    try {
      const x = await engine.call('join', { link: a.link, second: true });
      S.err = null;
      await refresh();
      return go('both', { ...a, waiting: x.waiting });
    } catch (e) { S.err = String(e); render(); }
  },
  async notsecond(a) { S.err = null; await engine.call('not_here', { link: a.link }); say(`Nothing was changed. ${a.name}'s invitation still works on another computer.`); return home(); },
  /** With one person here, straight on; with two, first whose it is. */
  whose(next) { return two() ? go('whose', { next }) : DO.person([0, next]); },
  person([i, next]) { S.err = null; turnTo(i); if (next === 'which') S.cameFrom = S.screen; return go(next); },
  phoneback() { return S.cameFrom === 'findings' ? go('findings') : home(); },
  whosehelp() { S.err = null; return two() ? go('whose', { next: 'tell' }) : go('tell'); },
  async tell(_, form) {
    const words = form.elements.words.value;
    try { await engine.call('tell', { words }); S.err = null; return go('told'); } catch (e) { S.err = `That could not be sent. ${e} ${S.all.map((s) => s.contact).find(Boolean) || `You can also call ${S.st.organiser}.`}`; S.a = { words }; render(); }
  },
  async large(_, el) { await engine.call('set_large', { on: el.checked, who: 0 }); await refresh(); render(); },
  hide: async () => { await seenDone(); await engine.hide(); await refresh(); return arrive(); },
  page: (which) => engine.page(which),
  async pause(until) { await engine.call('pause', { until }); await refresh(); render(); },
  async stopsend() {
    for (const f of S.st.folders.filter((x) => x.sending)) await engine.call('stop_sending', { id: f.id });
    say('Stopped. What had not gone yet waits for your OK.');
    await refresh();
    return home();
  },
  async relocate(id) {
    const path = await engine.pick();
    if (!path) return;
    try { const n = await engine.call('relocate', { id, path }); say(`Found it. ${n} is being looked after again.`); } catch (e) { say(String(e)); }
    await refresh();
    return home();
  },
  stopask(id) { S.more = id; S.sure = { id, what: 'stop' }; render(); },
  later(id) { S.later.add(id); render(); },
  async addphotos(level) { await engine.call('icloud_wanted', { on: false }); try { const id = await engine.call('add_folder', { path: S.a.path, level, by_hand: true }); await refresh(); return go('scan', { id }); } catch (e) { say(String(e)); return home(); } },
  async copyphone(level) { const to = await engine.call('copy_phone', { phone: S.a.phone, level }); await refresh(); say(`Copying to ${to}. You can keep using the phone, but leave it plugged in.`); return home(); },
  async googledone() { await engine.call('google_set'); await refresh(); return home(); },
  async removeall(what) { const n = await engine.call('ask_remove', what); say(`Asked ${S.st.organiser} to remove ${items(n)}.`); S.sure = null; render(); },
  async byhand() { await engine.call('started'); await refresh(); return S.st.folders.length ? home() : go('places'); },
  async find() { turnTo(0); await engine.call('find'); await refresh(); S.wasFinding = true; return go('finding'); },
  choose: ([i, k]) => { S.d.pick[i] = k; render(); },
  owner: ([i, k]) => { S.d.own[i] = k; render(); },
  async found() {
    S.answers = S.d.v.map((f, i) => ({ path: f.path, choice: S.d.pick[i], ...(two() ? { who: S.d.own[i] } : {}) }));
    const some = S.answers.some((a) => a.choice !== 'no');
    if (S.st.ask_first === null && some) return go('ask');
    await engine.call('answer', { answers: S.answers });
    await refresh();
    // straight to the first report, or to the folder being read for it
    return some ? onward(null) : home();
  },
  async answer(first) { await engine.call('answer', { answers: S.answers, ask_first: first }); await refresh(); return onward(null); },
  async pick() {
    const p = await engine.pick();
    if (p) return DO.chosen({ path: p, name: p.replace(/[\\/]+$/, '').split(/[\\/]/).pop() });
  },
  async chosen(p) {
    try {
      await engine.call('check_folder', { path: p.path });
      S.err = null;
      return go('level', p);
    } catch (e) { S.err = String(e); render(); }
  },
  async add(level) {
    try {
      const id = await engine.call('add_folder', { path: S.a.path, level, by_hand: true });
      await refresh();
      return go('scan', { id, chain: 1 });
    } catch (e) { S.err = String(e); return go('places'); }
  },
  /** A yes to what the report showed, and on to the next thing that needs one. */
  accept: (a) => agree(a, {}),
  withprivate: (a) => agree(a, { asked: true }),
  async withoutprivate(a) {
    const n = await engine.call('hold_doubtful', { id: a.id });
    return agree({ ...a, expect: a.expect - n }, { asked: true });
  },
  /** A yes to the few items on screen that are ticked. */
  acceptfew({ id, as_of }) {
    const v = S.d.items;
    return agree({ id, as_of, expect: v.filter((x) => x.tick === 'go' && !x.known).length }, { only: v.filter((x) => x.tick === 'go' || x.known).map((x) => x.id) });
  },
  async fewhold({ id, file }) { say(await engine.call('hold', { id, file }), true); await refresh(); return onward(id); },
  /** Not led back to in this session, and not reminded of for a week. */
  async notnow(id) { S.notnow.add(id); await engine.call('not_now').catch(() => null); return home(); },
  async leaveout(id) {
    const some = S.d.already;
    const n = folder(id)?.name || S.d.name;
    await engine.call('stop', { id });
    say(`${n} was left out. ${some ? 'Nothing new from it was sent.' : 'Nothing from it was sent.'}`);
    await refresh();
    return onward(id);
  },
  /** "Stop sending", from the note about the last yes. */
  async stopsent() {
    const s = S.sent;
    if (!s) return render();
    const n = await engine.call('stop_sending', { who: s.who, id: s.id });
    say(n ? 'Stopped. What had not gone yet waits for your OK.' : `Everything from ${s.name} had gone already.`);
    S.notnow.add(s.id);
    S.sent = null;
    S.sure = null;
    await refresh();
    return S.screen === 'report' || S.screen === 'few' ? again() : render();
  },
  offerno: (id) => offer(id, false),
  offeryes: (id) => offer(id, true),
  async phonego() { await engine.call('phone_answer'); S.cards.phone = null; return DO.person([S.who, 'which']); },
  async phonelater() { await engine.call('phone_answer'); S.cards.phone = null; say('All right. Whenever you like, choose "Photos from your phone" on this screen.'); await refresh(); render(); },
  async icloudwait() { await engine.call('icloud_wanted', { on: true }); return go('arriving'); },
  async photoslater() { await engine.call('icloud_wanted', { on: false }); return home(); },
  findin({ id, sub }, form) {
    const find = form.elements.q.value.trim();
    if (!find) return sub ? go('inside', { id, sub }) : go('report', { id, open: 1 });
    return go('group', { id, sel: { sub, find }, title: `Names with "${find}"` });
  },
  async tick({ id, sel }, el) { return held(await engine.call(el.checked ? 'put_back' : 'hold', { id, sel })); },
  async tickfile({ id, file }, el) { return held(await engine.call(el.checked ? 'put_back' : 'hold', { id, file })); },
  async lookhold({ id, file, held: h }) { return held(await engine.call(h ? 'put_back' : 'hold', { id, file })); },
  async alone(a) { say(await engine.call('alone', a)); await refresh(); return S.screen === 'home' ? render() : again(); },
  async putfile(a) { return held(await engine.call('put_back', a)); },
  async putsel(a) { return held(await engine.call('put_back', a)); },
  async undo() { await engine.call('undo'); word = null; showWord(); await refresh(); return again(); },
  async switch({ id, switch: s }, el) { await engine.call('set_switch', { id, switch: s, on: el.checked }); setTimeout(() => S.screen === 'rules' && again(), 1200); },
  async auto([id, on]) { await engine.call('set_auto', { id, on }); S.sure = null; await refresh(); render(); },
  more(id) { S.more = S.more === id ? null : id; S.sure = null; render(); },
  sure(x) { S.sure = x; render(); },
  unsure() { S.sure = null; render(); },
  async stop(id) { const n = folder(id).name; await engine.call('stop', { id }); say(`Stopped looking after ${n}. What is in the archive already stays there.`); await refresh(); return home(); },
  async openup(id) { const n = folder(id).name; await engine.call('open_up', { id }); say(`${n} is now kept for the whole family.`); await refresh(); return home(); },
  async askpersonal(id) { const f = folder(id); await engine.call('ask_personal', { id }); say(f.phase === 2 ? `Asked ${S.st.organiser} to make ${f.name} personal again.` : `${f.name} is personal now.`); await refresh(); return home(); },
  async resume() { await engine.call('resume'); await refresh(); render(); },
  async forget() { await engine.call('forget_trouble'); await refresh(); render(); },
  async vanok(v) { await engine.call('vanished_ok', v); await refresh(); render(); },
  async vanback(v) { await engine.call('vanished_ok', v); S.picks = [{ folder: v.folder, dir: v.dir, label: `The folder "${v.name}"` }]; return go('bwhere'); },
  pickup(p) { if (!S.picks.some((x) => JSON.stringify(x) === JSON.stringify(p))) S.picks.push(p); return go('bwhere'); },
  pickall() { S.picks = S.d.map((x) => x.pick); return go('bwhere'); },
  drop(i) { S.picks.splice(i, 1); return go('bwhere'); },
  async fetch(orig) {
    try { await engine.call('back_start', { picks: S.picks, orig }); } catch (e) { return say(String(e)); }
    S.picks = [];
    await refresh();
    return go('getting');
  },
  async remove(sid) { await engine.call('ask_remove', { sid }); S.sure = null; return again(); },
  openfile: (a) => engine.open(a).catch((e) => say(String(e))),
  openplace: () => engine.open({}),
  async allback() { await engine.call('put_all_back'); await refresh(); return go('getting'); },
  async newpcgo(to) { await engine.call('started'); await refresh(); return go(to); },
};
async function held(text) { say(text, text.startsWith('Held back')); await refresh(); return again(); }
async function agree(a, more) {
  const f = folder(a.id);
  const [who, name, first] = [S.who, f?.name || S.d.name, !f || f.phase < 2];
  let r;
  try { r = await engine.call('accept', { id: a.id, as_of: a.as_of, expect: a.expect, ...more }); } catch (e) {
    if (!String(e).startsWith('Something changed while you were looking')) throw e;
    // nothing was sent: what is there now is shown, and asked about again
    say(String(e));
    await refresh();
    return again();
  }
  // some of it has a name that suggests otherwise: one question first
  if (r.ask) return go('private', { ...a, chain: S.a.chain });
  await refresh();
  if (r.added > 0) S.sent = { who, id: a.id, name, n: r.added };
  else if (first) say(`${name} is being looked after from now on.`);
  return onward(a.id);
}
async function offer(id, yes) {
  const name = S.st.offer?.name || folder(id)?.name;
  try {
    await engine.call('auto_answer', { id, yes });
    say(yes ? `New files in ${name} are now added without asking. You get a short summary each week. To change it, choose "More".` : `All right. The app keeps asking ${two() ? S.st.person : 'you'} first about ${name}.`);
  } catch (e) { say(String(e)); }
  S.cards.offer = null;
  S.sure = null;
  await refresh();
  render();
}

// ------------------------------------------------------------ drawing

/** On Linux, screen readers are told nothing of a <span> that is laid out as a
 *  block. Calling it a paragraph makes it heard. */
function audible(root) {
  root.querySelectorAll('span:not([role]):not([aria-hidden])').forEach((e) => {
    if (e.textContent && !e.closest('button, label') && getComputedStyle(e).display !== 'inline') e.setAttribute('role', 'paragraph');
  });
}

function render() {
  const app = $('app');
  const f = document.activeElement;
  const key = f && app.contains(f) ? [f.id, f.dataset.do, f.dataset.a].join('|') : null;
  const pos = f?.selectionStart;
  const typed = f?.closest?.('.find') && f.value;
  // a new screen, another folder or a new question: for a moment nothing can
  // be pressed, so that a second click meant for the last one does no harm
  const now = [S.screen, S.a?.id, JSON.stringify(S.sure)].join('|');
  // drawn first: a screen that cannot be drawn must not count as a new one
  const html = SCREENS[S.screen]();
  if (now !== S.drawn.key) S.drawn = { key: now, at: performance.now(), focus: null };
  if (key) S.drawn.focus = key;
  app.innerHTML = html;
  audible(app);
  const rest = 1000 - (performance.now() - S.drawn.at);
  clearTimeout(S.heldTimer);
  if (rest > 0) {
    app.querySelectorAll('button:not(:disabled), input[type=checkbox]:not(:disabled)').forEach((e) => { e.disabled = true; e.dataset.held = ''; });
    S.heldTimer = setTimeout(() => {
      if (S.drawn.key !== now) return;
      app.querySelectorAll('[data-held]').forEach((e) => { e.disabled = false; delete e.dataset.held; });
      const want = S.drawn.focus;
      if (want && (document.activeElement === document.body || !document.activeElement)) [...app.querySelectorAll('button,input')].find((e) => [e.id, e.dataset.do, e.dataset.a].join('|') === want)?.focus({ preventScroll: true });
    }, rest);
  }
  app.querySelectorAll('[data-some]').forEach((e) => { e.indeterminate = true; });
  if (key) {
    const n = [...app.querySelectorAll('button,input')].find((e) => [e.id, e.dataset.do, e.dataset.a].join('|') === key);
    n?.focus({ preventScroll: true });
    if (typed && n) n.value = typed;
    if (pos != null && n?.type === 'search') n.setSelectionRange(pos, pos);
  }
  if (S.screen === 'back' && S.q) search();
}
// previews that cannot be made leave a plain tile
document.addEventListener('error', (e) => {
  if (e.target.tagName !== 'IMG') return;
  // a PDF that can't be drawn may be locked with a password
  const { x } = S.d || {};
  if (e.target.closest('.view') && x?.badge === 'PDF') return void peek(S.d, x, S.screen === 'look' ? { file: x.id } : { sid: x.id });
  const box = e.target.parentElement;
  const none = box.querySelector('.none');
  if (none) none.hidden = false;
  e.target.remove();
  // no picture of what was made safe can be shown: then their names are
  if (box.matches('.strip.pics') && !box.children.length) { if (box.nextElementSibling) box.nextElementSibling.hidden = false; box.remove(); }
}, true);

async function run(el, form) {
  // one thing at a time: a tick box goes back to what it was
  if (S.busy) { if (el.type === 'checkbox') el.checked = !el.checked; return; }
  S.busy = true;
  const b = form ? form.querySelector('button') : el.tagName === 'BUTTON' ? el : null;
  const was = b?.innerHTML;
  if (b) { b.disabled = true; b.setAttribute('aria-busy', 'true'); }
  const slow = setTimeout(() => { if (b?.isConnected) b.textContent = 'One moment…'; }, 800);
  try {
    // on the main screen, things stand under the person they belong to
    const w = el.closest('[data-w]');
    if (w) turnTo(+w.dataset.w);
    S.turn++;
    const what = el.dataset.do;
    const a = el.dataset.a === undefined ? undefined : JSON.parse(el.dataset.a);
    await DO[what](a, form || el);
  } catch (e) { say(typeof e === 'string' ? e : 'Something went wrong. Nothing was sent or changed.'); console.error(e); } finally {
    clearTimeout(slow);
    S.busy = false;
    if (b?.isConnected) { b.innerHTML = was; b.removeAttribute('aria-busy'); if (!('held' in b.dataset)) b.disabled = false; }
  }
}
// a press that began before the screen was drawn was meant for the one before
document.addEventListener('pointerdown', () => { S.downAt = performance.now(); noticed(); }, true);
document.addEventListener('keydown', () => { S.downAt = 0; noticed(); }, true);
document.addEventListener('pointermove', () => noticed(), true);
/** The person is here and doing something: what the main screen shows has been seen. */
function noticed() { if (S.screen === 'home' && S.seen.drawn) S.seen.input = true; }
document.addEventListener('click', (e) => {
  const early = S.downAt && S.downAt < S.drawn.at;
  S.downAt = 0;
  if (early && e.target.closest('button, label, input')) return void e.preventDefault();
  const b = e.target.closest('button[data-do]');
  if (b && !b.disabled) run(b);
}, true);
document.addEventListener('change', (e) => { if (e.target.matches('input[type=checkbox][data-do]')) run(e.target); });
document.addEventListener('submit', (e) => { e.preventDefault(); run(e.target, e.target); });
document.addEventListener('input', (e) => { if (e.target.id === 'q') { S.q = e.target.value; clearTimeout(S.qt); S.qt = setTimeout(search, 120); } });

// ------------------------------------------------------------ keeping up

let shown = '';
async function refresh() {
  const s = await engine.call('status');
  S.all = s.people || [s];
  S.st = S.all[S.who] || S.all[0];
  document.documentElement.classList.toggle('large', !!S.all[0].large);
  // back again: if it goes missing another time, that is said again
  for (const f of S.all.flatMap((x) => x.folders)) if (f.connected) S.later.delete(f.id);
  shown = JSON.stringify(S.all);
}

/** Where to be when the app opens, or after joining. */
function arrive() {
  const st = S.st;
  if (st.state === 'new') return go('invite');
  if (st.state === 'waiting' && !two()) return go('waiting');
  if (st.returning && !two()) return go('newpc');
  if (!st.started && !st.folders.length) return go('welcome');
  return go('home');
}

/** Screens that move on by themselves. */
function follow() {
  const st = S.st;
  const s = S.screen;
  if (s === 'waiting' && st.state !== 'waiting') return arrive();
  // the list of what is in the archive may arrive a moment after joining
  if ((s === 'welcome' || s === 'start') && st.returning) return go('newpc');
  if (s === 'arriving' || s === 'cable') return phone(s);
  if (s === 'finding' && st.finding == null) return go('findings');
  if (s === 'scan') {
    const f = folder(S.a.id);
    if (!f) return home();
    // looked through: its report, or, where nothing needs a yes, whatever does
    if (f.phase >= 1 && !f.looking) return f.phase === 2 ? onward(f.id) : go('report', { id: f.id, chain: S.a.chain });
    // another folder's report is ready first
    const t = S.a.chain && (st.todo || []).find((x) => x.screen !== 'scan' && x.id !== f.id && !S.notnow.has(x.id));
    if (t) return go(t.screen, { id: t.id, chain: 1 });
  }
  if (s === 'getting' && !st.getting && st.got?.done) return go('got');
  return null;
}
/** Waiting for photos to arrive, or for a phone to be plugged in. */
async function phone(s) {
  const p = await engine.call('phone');
  if (S.screen !== s) return null;
  if (s === 'arriving' && p.icloud) {
    if (p.icloud_watched) { say('Your iPhone photos are being looked after already.'); return home(); }
    return go('arrived', { path: p.icloud });
  }
  if (s === 'cable' && p.phones.length) return go('plugged', p.phones[0]);
  return null;
}
/** Opened because of a notice: straight to what it was about. */
async function answerNotice() {
  const t = await engine.notice();
  if (!t) return false;
  await refresh();
  if (t.about === 'second') { await go('second', t.second); return true; }
  if (S.all[0].state !== 'ok' || (S.screen !== 'home' && S.screen !== 'loading')) return false;
  turnTo(t.who || 0);
  // one notice speaks for everything of this person that waits: the first of it
  const x = t.about.startsWith('waiting-') && (S.st.todo || []).find((y) => y.screen !== 'scan');
  if (x) { S.notnow.delete(x.id); await go(x.screen, { id: x.id, chain: 1 }); return true; }
  if (t.about === 'found' && S.st.found) { await go('findings'); return true; }
  if (t.about === 'google') { await go('google'); return true; }
  return false;
}
const LIVE = new Set(['arriving', 'cable', 'home', 'waiting', 'finding', 'scan', 'getting']);

async function poll() {
  try {
    if (!document.hidden && !S.away) {
      const was = shown;
      await refresh();
      if (!(await follow()) && shown !== was && LIVE.has(S.screen)) render();
    }
  } catch (e) { console.error(e); }
  setTimeout(poll, LIVE.has(S.screen) ? 600 : 2000);
}

tauri?.event.listen('look', () => DO.find());
tauri?.event.listen('joined', async () => { await refresh(); arrive(); });
tauri?.event.listen('hidden', () => { S.away = true; S.awaySince = performance.now(); seenDone(); });
tauri?.event.listen('shown', async () => {
  const long = S.away && performance.now() - S.awaySince > 60000;
  S.away = false;
  // what is on the main screen has to be seen afresh
  S.seen = { upto: 0, drawn: false, input: false };
  // opened again while it never got going: begin afresh, as the screen says
  if (S.screen === 'loading') { if (performance.now() > 60000) location.reload(); return; }
  await refresh();
  if (long && !['invite', 'second', 'both', 'tell'].includes(S.screen)) await arrive();
  if (await answerNotice()) return;
  if (S.screen === 'few') return again();
  if (S.screen === 'home') { pickCards(); render(); }
});
tauri?.event.listen('closing', () => go('closing'));
document.addEventListener('visibilitychange', () => {
  if (document.hidden) seenDone();
  // looked at again: what is still there has to be seen afresh
  else if (S.screen === 'home') render();
});
// in a browser there is no window to close: this shows what closing it would say
if (!tauri) window.closing = () => go('closing');

(async () => {
  // a slow computer may need a while before the engine answers at all
  setTimeout(() => { const l = $('late'); if (l && S.screen === 'loading') l.textContent = 'Still starting. Nothing is lost. If this is still here in a few minutes, close this window and open Family archive again.'; }, 180000);
  for (;;) {
    // an engine that does not answer at all is asked again, like one that says no
    try { await Promise.race([refresh(), new Promise((_, no) => setTimeout(no, 20000))]); break; } catch { await new Promise((r) => setTimeout(r, 2000)); }
  }
  try {
    if (!(await answerNotice())) await arrive();
  } catch {
    if (S.screen === 'loading') go('home');
  }
  poll();
})();
