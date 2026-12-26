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
      thumb: (kind, id, side) => tauri.core.convertFileSrc(`${S.who || ''}${kind}/${id}/${side}`, 'thumb'),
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
      thumb: (kind, id, side) => `/thumb/${S.who || ''}${kind}/${id}/${side}`,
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
const seen = (l) => (l === 'family' ? 'These will be kept for the whole family.' : `Only ${two() ? esc(S.st.person) : 'you'} and ${org()} will be able to see these.`);
const img = (kind, id, side) => `<img alt="" loading="lazy" src="${esc(engine.thumb(kind, id, side))}">`;

// ------------------------------------------------------------ state

const S = { nav: 0, turn: 0, who: 0, all: [], later: new Set(), screen: 'loading', st: null, a: {}, more: null, sure: null, q: '', picks: [], err: null };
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
  const data = load ? await load(a) : null;
  if (turn !== S.nav) return; // the person has gone somewhere else meanwhile
  // what was said on the last screen has nothing to do with this one
  if (word && screen !== S.screen && word.turn !== S.turn) { word = null; showWord(); }
  Object.assign(S, { screen, a, d: data, more: null, sure: null });
  render();
  if (!keepScroll) window.scrollTo(0, 0);
}
const again = () => go(S.screen, S.a, true);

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
  places: () => engine.call('usual_places'),
  which: () => engine.call('phone'),
  level: async (a) => ({ level: await engine.call('suggest', { path: a.path }) }),
  report: (a) => engine.call('report', { id: a.id }),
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

/** One large line that answers "is everything all right?", with the button in
 *  it when there is something to do. The most pressing thing comes first. */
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
  const ready = find((s) => s.folders.find((f) => f.connected && ((f.phase === 2 && f.pending && !f.auto) || f.phase === 1)));
  const getting = find((s) => s.getting);
  const sending = find((s) => s.sending);
  const sound = !sending && !all.some((s) => s.folders.some((f) => f.unreadable || f.cloud || f.checking || !f.connected));
  const paused = find((s) => s.banners.find((b) => b.id === 'paused'));
  if (urgent) {
    const [i, b] = urgent;
    used.add(b.id);
    h = at(i, box(esc(b.title), esc(b.text), b.id === 'trouble' ? button('mini', 'All right', 'forget') : b.id === 'disconnected' ? button('mini', 'I have a new invitation', 'go', ['invite']) : '', true));
  } else if (lost) {
    const [i, f] = lost;
    h = at(i, box(`Can't find the folder "${esc(f.name)}".`, `Is it on a drive that is unplugged, or has it been moved or renamed? ${f.already ? 'Everything already sent from it is safe.' : ''}`,
      `<div class="row">${button('mini', 'Show me where it is now', 'relocate', f.id)}${button('mini', "It's on a drive I'll plug in later", 'later', f.id)}${button('mini', 'Stop watching it', 'stopask', f.id)}</div>`, true));
  } else if (ready) {
    const [i, f] = ready;
    const n = all.reduce((t, s) => t + s.folders.reduce((u, x) => u + (x.connected && x.phase === 2 && !x.auto ? x.pending : 0), 0), 0);
    h = at(i, f.phase === 1
      ? box(`${name(i)} The report on ${esc(f.name)} is ready.`.trim(), 'Nothing has been sent from it yet.', button('big', 'See the report', 'go', ['report', { id: f.id }]))
      : box(`${n === 1 ? '1 new item is' : `${num(n)} new items are`} waiting for your OK.`, sound ? 'Everything else is safe.' : '', button('big', 'Look at ' + (n === 1 ? 'it' : 'them'), 'go', ['report', { id: f.id }])));
  } else if (getting) {
    const g = getting[1];
    h = box(`Getting back ${num(g.done)} of ${num(g.total)}.`, g.stuck ? 'It starts by itself as soon as the archive can be reached.' : 'It carries on by itself.');
  } else if (paused) {
    used.add('paused');
    h = box(esc(paused[1].title), 'Nothing is being sent. Everything already sent is safe.', button('mini', 'Resume now', 'resume'));
  } else if (sending) {
    const [i, x] = sending;
    h = at(i, box(`Sending ${num(x.done)} of ${num(x.total)}`, `${bar(x.done, x.total)}`, `<p>${left(x)}</p>${button('mini', 'Stop sending', 'sure', { what: 'stopsend' })}
      ${S.sure?.what === 'stopsend' ? `<p>Stop? What has gone already stays in the archive. The rest waits until you say yes again.</p><div class="row">${button('mini', 'No, carry on', 'unsure')}${button('mini', 'Yes, stop', 'stopsend')}</div>` : ''}`));
  } else if (all.some((s) => s.folders.some((f) => f.phase === 0))) {
    h = box('Looking through your folders.', 'Nothing has been sent from them yet.');
  } else if (!all.some((s) => s.folders.length)) {
    h = box('Nothing is being watched yet.', 'Choose a folder, or let the app look for photos, videos and papers.', `<div class="row">${button('mini', 'Choose a folder', 'whose', 'places')}${button('mini', 'Look for things for me', 'find')}</div>`);
  } else {
    const sum = (k) => all.reduce((t, s) => t + s.folders.reduce((u, f) => u + f[k], 0), 0);
    const safe = sum('already');
    const but = [sum('unreadable') && `${items(sum('unreadable'))} could not be read`, sum('cloud') && `${items(sum('cloud'))} ${is(sum('cloud'))} still in iCloud or OneDrive`, ...all.flatMap((s) => s.folders.filter((f) => !f.connected).map((f) => `"${esc(f.name)}" is not connected`))].filter(Boolean);
    const when = all[0].checked_at ? ` Last checked ${clock(all[0].checked_at)}.` : '';
    const fresh = sum('fresh');
    // nothing is called safe that has not been looked at yet
    const news = fresh ? ` ${fresh === 1 ? '1 new item has' : `${num(fresh)} new items have`} just been found, and will be looked at in a few minutes.` : '';
    if (!safe) h = fresh ? box('Looking at your files.', news.trim()) : box('Nothing from your folders is in the family archive yet.', `${but.length ? `${but.join(', and ')}. ` : ''}New files are noticed by themselves.${when}`);
    else h = box(but.length ? '✓ Everything the app can reach is safe.' : fresh ? '✓ Everything the app has looked at is safe.' : '✓ Everything is safe.', `${items(safe)} from your folders ${is(safe)} in the family archive.${news}${but.length ? ` ${but.join(', and ')}.` : ''}${when}`);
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
  loading: () => '<div class="grow"></div>',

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
    <div class="note"><p><b>Your things are safe in the family archive.</b> You can close this window. A notice will tell you when you can have them back.</p></div><div class="grow"></div>`,

  welcome: () => `<div class="grow"></div><h2>Hello, ${esc(S.st.person)}. You're in.</h2><p>This is where our family keeps its photos, videos and papers safe, at ${org()}'s house.</p>
    <div class="note"><p><b>You choose who sees each folder:</b> the whole family, or only you and ${org()}. ${org()} looks after the archive and can see everything in it.</p></div><div class="grow"></div>${button('big', 'Continue', 'go', ['start'])}`,

  start: () => `<h2>How would you like to start?</h2><div class="grow"></div>${button('big', 'Look for my photos, videos and documents<small>The app finds them and you say yes or no to each</small>', 'find')}
    ${button('plain', "I'll choose the folders myself", 'byhand')}<div class="grow"></div><p class="soft small">Nothing is sent until you have said yes.</p>`,

  finding: () => `<div class="grow"></div><h2>Looking for photos, videos and documents on this computer</h2>${bar(0, 0)}
    <p class="soft">${S.st.finding ? `${num(S.st.finding)} found so far. ` : ''}Nothing has been sent.</p><div class="grow"></div>${S.st.started ? button('plain mid', 'Carry on without waiting', 'go', ['home']) : ''}`,

  findings: () => {
    const { v, pick, own } = S.d;
    const phone = v.some((f) => f.kind === 'icloud' || f.kind === 'phone' || f.kind === 'google') || S.all.some((s) => s.folders.some((f) => f.kind !== 'plain')) ? '' : `<div class="found other"><div><b>Photos on your phone</b><div class="soft small">Most family photos are on phones. They can be kept safe too.</div></div><div class="row">${button('mini', 'Set this up', 'whose', 'which')}</div></div>`;
    if (!v.length)
      return `<h2>Nothing ${S.st.folders.length ? 'new ' : ''}was found</h2><p>${S.st.folders.length ? 'Everything the app would suggest is being watched already.' : 'The usual places hold no collection of photos, videos or documents. You can still choose a folder yourself.'}</p>${phone}<div class="grow"></div>${button('big', 'Continue', 'byhand')}`;
    const n = pick.filter((p) => p !== 'no').length;
    const seg = (i, f, list, now, what) => `<div class="seg" role="group" aria-label="${esc(f.name)}">${list.map(([k, t]) => button(k === 'no' ? 'no' : '', t, what, [i, k], `aria-pressed="${now === k}"`)).join('')}</div>`;
    const us = (i) => (two() ? `Only ${esc(S.all[own[i]].person)} and ${org()}` : onlyUs());
    return `<h2>We found these on your computer</h2><p class="soft">For each one, choose who should see it, or leave it out.</p>
      ${v.map((f, i) => `<div class="found"><div><b>${esc(f.name)}</b>${f.kind === 'google' || f.kind === 'phone' ? '' : ` ${button('link', 'Show me', 'openfile', { found: f.path }, `aria-label="Show me ${esc(f.name)}"`)}`}<div class="soft small">${esc([f.place, f.what, f.years].filter(Boolean).join(' · '))}</div></div>
        ${two() ? seg(i, f, S.all.map((s, k) => [k, `${esc(s.person)}'s`]), own[i], 'owner') : ''}${seg(i, f, [['family', 'The whole family'], ['personal', us(i)], ['no', "Don't add"]], pick[i], 'choose')}</div>`).join('')}
      ${phone}<p class="soft small">${org()} looks after the archive and can see everything in it, also what is "${onlyUs()}".</p>
      ${n ? button('big', `Add ${n} ${n === 1 ? 'collection' : 'collections'}`, 'found') : button('big', 'Add none of these', 'found')}`;
  },

  ask: () => `<h2>Before anything is sent, should I show you what it is?</h2><div class="grow"></div>
    ${button('big', 'Yes, ask me first<small>You see a short report and press one button. The usual choice.</small>', 'answer', true)}
    ${button('plain', 'No, just add them<small>No questions. You get a short summary afterwards.</small>', 'answer', false)}<div class="grow"></div><p class="soft small">You can change this later for each folder.</p>`,

  home: () => {
    let h = `<div><h2>Our family archive</h2><p class="soft small">Kept at ${org()}'s house</p></div>${headline()}`;
    S.all.forEach((st, i) => {
      const w = (x) => `<div data-w="${i}">${x}</div>`;
      for (const v of st.vanished)
        h += w(`<div class="note"><p><b>The whole folder "${esc(v.name)}" is no longer on this computer.</b> All ${num(v.n)} items are safe in the family archive. If you deleted it on purpose, there is nothing to do.</p>
          <span class="row">${button('mini', 'Get it back', 'vanback', v)}${button('mini', 'I meant to do that', 'vanok', v)}</span></div>`);
      if (st.importing) h += w(`<div class="note"><p><b>${esc(st.importing.what)}.</b> ${st.importing.n ? `${items(st.importing.n)} so far.` : ''}</p></div>`);
      if (st.found) h += w(`<div class="note"><p><b>Found ${st.found === 1 ? '1 more collection' : `${st.found} more collections`} on this computer.</b></p>${button('mini', 'See what it is', 'go', ['findings'])}</div>`);
      if (st.summary) h += w(`<div class="note"><p>${esc(st.summary)}</p></div>`);
      if (two()) h += `<h3 class="sec">${esc(st.person)}</h3>`;
      if (st.state === 'waiting') h += `<div class="card"><span class="txt soft">Waiting for ${org()} to confirm that this is really ${esc(st.person)}.</span></div>`;
      else if (two() && st.returning) h += w(`<div class="card"><span class="txt">${esc(st.person)} has things in the archive already.</span>${button('mini', 'Put them on this computer', 'go', ['newpc'])}</div>`);
      else if (two() && !st.folders.length) h += w(`<div class="card"><span class="txt soft">Nothing of ${esc(st.person)}'s is being watched yet.</span>${button('mini', `Choose a folder for ${esc(st.person)}`, 'go', ['places'])}</div>`);
      h += st.folders.map((f) => w(folderCard(f, st))).join('');
    });
    h += `<div class="quiet">${button('plain', 'Watch another folder', 'whose', 'places')}${button('plain', 'Photos from your phone', 'whose', 'which')}${button('plain', 'Get something back', 'whose', 'back')}${button('plain', 'Help', 'go', ['help'])}</div>`;
    if (S.all.some((s) => s.finding != null)) h += '<p class="soft small">Looking for more on this computer…</p>';
    return `${h}<div class="grow"></div>${S.st.paused ? '' : `<p class="soft small">${button('link', 'Pause for an hour', 'pause', 'hour')} · ${button('link', 'Pause until tomorrow', 'pause', 'tomorrow')}</p>`}`;
  },

  help: () => `${back('Back', 'go', ['home'])}<h2>Help</h2>
    <details><summary>How can I tell that my things are safe?</summary><p>The first line of the main screen says so. "Safe" means that the archive at ${org()}'s house has confirmed that it holds them.</p></details>
    <details><summary>Who can see my things?</summary><p>For each folder you chose: the whole family, or only you and ${org()}. ${org()} looks after the archive and can see everything in it. There is no place yet where the family can look at what is kept for everyone.</p></details>
    <details><summary>I deleted something by mistake. Can I get it back?</summary><p>Yes, if it was safe already. Choose "Get something back" on the main screen. Deleting a file on your computer never removes it from the archive.</p></details>
    <details><summary>Does the app change my files?</summary><p>No. It only reads them. It never changes, moves or deletes anything on your computer. When you ask for something back, it is put beside what is there and never over it.</p></details>
    <details><summary>Someone else uses this computer too</summary><p>They can have their own folders here, apart from yours. ${org()} sends them an invitation of their own.</p>${button('mini', 'Use their invitation', 'go', ['invite', { from: 'help' }])}<p></p></details>
    <details><summary>If you want to stop</summary><p>Choose "More" and then "Stop watching" for each folder. What is in the archive already stays there. To have it removed, ask for that under "Get something back". You can then remove the app like any other program.</p></details>
    ${button('big', `Tell ${org()} something is wrong`, 'whosehelp')}
    <label class="line"><input type="checkbox" id="large" ${act('large')} ${S.all[0].large ? 'checked' : ''}> Larger text</label><p class="soft small">Reliquary, version ${esc(S.st.version)}</p>`,

  tell: () => `${back('Back', 'go', ['help'])}<h2>Tell ${org()} something is wrong</h2><form ${act('tell')} class="col"><label for="words">What happened? You can leave this empty.</label><textarea class="search" id="words" name="words" rows="4">${esc(S.a.words || '')}</textarea>
    <div class="note"><p>${org()} also gets a short report from the app: which folders are watched, how many items are safe or waiting, and any trouble it has had. No names of files.</p></div>${S.err ? `<div class="warn"><p>${esc(S.err)}</p></div>` : ''}<button class="big">Send to ${org()}</button></form>`,

  told: () => `<div class="grow"></div><div class="check" aria-hidden="true">✓</div><h2 class="mid">${org()} has been told</h2><p class="soft mid">${org()} will get in touch with you.</p><div class="grow"></div>${button('big', 'Done', 'go', ['home'])}`,

  closing: () => `<div class="grow"></div><h2>It keeps working in the background</h2><p>You can close this window. The family archive carries on looking after your folders.</p><p>To open it again, click its picture near the clock. It may be behind the small arrow.</p>
    <p class="soft small">Or find "Family archive" among your programs.</p><div class="grow"></div>${button('big', 'All right', 'hide')}`,

  // ---------------------------------------------------------- photos from a phone

  which: () => `${back('Back', 'phoneback')}<h2>Which phone do you have?</h2><div class="grow"></div>${button('big', 'An iPhone', 'go', [S.d.windows ? 'icloud' : 'cable'])}
    ${button('plain', 'Another phone<small>Samsung, Pixel, Motorola and others</small>', 'go', ['android'])}<div class="grow"></div><p class="soft small">An iPhone has an apple on its back.</p>`,

  icloud: () => `${back('Back', 'go', ['which'])}<h2>Are your iPhone's photos kept in iCloud?</h2><p>To check, on the iPhone: open <b>Settings</b>, tap <b>your name</b> at the top, then <b>iCloud</b>, then <b>Photos</b>.</p>
    <div class="pic">Sync this iPhone <span class="on" aria-hidden="true"><i></i></span></div><p>Is this switch green?</p><div class="grow"></div>${button('big', 'Yes, it is green', 'go', ['store'])}${button('plain', "No, or I can't tell<small>Then we use the charging cable instead</small>", 'go', ['cable'])}`,

  store: () => `${back('Back', 'go', ['icloud'])}<h2>Three steps, about ten minutes</h2><ol class="steps"><li><p>Get Apple's free program "iCloud".</p>${button('mini', 'Open the Microsoft Store for me', 'page', 'icloud')}</li>
    <li><p>Open it and sign in with the same Apple account as on your phone. The phone will show a code to type in.</p></li><li><p>Switch on <b>iCloud Photos</b>, and press <b>Apply</b> if there is such a button.</p></li></ol>
    <p class="soft small">Then come back here. The app notices by itself when your photos arrive.</p><div class="grow"></div>${button('big', "I've done that", 'go', ['arriving'])}${button('link', `Stuck? Tell ${org()}`, 'go', ['tell'])}`,

  arriving: () => `<div class="grow"></div><h2>Waiting for your iPhone photos to arrive</h2>${bar(0, 0)}<p class="soft">The first time, this can take an hour or more. You can close this window. The app offers them to you once they are here.</p><div class="grow"></div>${button('plain mid', 'Back to my folders', 'go', ['home'])}`,

  arrived: () => `<h2>Your iPhone photos are here</h2><p>Who should see them?</p><div class="grow"></div>${button('big', 'The whole family', 'addphotos', 'family')}${button('plain', onlyUs(), 'addphotos', 'personal')}${button('plain', 'Not now', 'go', ['home'])}<div class="grow"></div>
    <p class="soft small">Photos you take from now on arrive here by themselves and wait for your OK. ${org()} can always see everything in the archive.</p>`,

  cable: () => `${back('Back', 'go', ['which'])}<h2>Plug your phone into this computer</h2><ol class="steps"><li><p>Use the charging cable.</p></li><li><p>Unlock the phone.</p></li><li><p>If the phone asks, tap <b>Trust</b> or <b>Allow</b>.</p></li><li><p>On a phone that is not an iPhone, you may have to choose <b>File transfer</b> in the message about USB.</p></li></ol>
    ${bar(0, 0)}<p class="soft">Looking for a phone…</p><div class="grow"></div>${button('plain mid', 'Not now', 'go', ['home'])}`,

  plugged: () => `${back('Not now', 'go', ['home'])}<h2>Found ${esc(S.a.name)}</h2><p>Copy its photos and videos to this computer?</p><div class="note"><p>They get a folder of their own, <b>${esc(S.a.family.into)}</b>. Nothing on the phone is changed or removed. ${S.a.family.auto || S.a.personal.auto ? 'You said before that new photos from this phone are added without asking.' : 'Before anything is sent, you see a report.'}</p></div><div class="grow"></div>
    ${button('big', 'Copy them, to keep for the whole family', 'copyphone', 'family')}${button('plain', `Copy them, only for ${two() ? esc(S.st.person) : 'me'} and ${org()}`, 'copyphone', 'personal')}<p class="soft small">Only photos stored on the phone itself can be copied this way. To add newer ones later, plug the phone in again.</p>`,

  android: () => `${back('Back', 'go', ['which'])}<h2>Two ways to bring them in</h2><div class="grow"></div>${button('big', 'With the charging cable<small>Quick. Do it again whenever you want to add newer photos.</small>', 'go', ['cable'])}
    ${button('plain', "From Google Photos<small>Google sends a copy every two months. Setting it up takes a few steps on Google's website.</small>", 'go', ['google'])}<div class="grow"></div>`,

  google: () => `${back('Back', 'go', ['android'])}<h2>A copy from Google Photos</h2><ol class="steps"><li><p>Sign in on Google's page.</p>${button('mini', "Open Google's page for me", 'page', 'takeout')}</li><li><p>Make sure that only <b>Google Photos</b> is ticked, and press <b>Next step</b>.</p></li>
    <li><p>Choose <b>Export every 2 months for 1 year</b>, then <b>Create export</b>.</p></li><li><p>When Google's email arrives, press its <b>Download</b> button, on this computer.</p></li></ol>
    <p class="soft small">The app finds the download in your Downloads folder by itself. Google needs some hours to prepare it. In a year this has to be done again, and the app will remind you.</p><div class="grow"></div>${button('big', 'Done', 'googledone')}`,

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
    return `<div class="grow"></div><h2>Looking through ${esc(f?.name)}</h2>${bar(l?.done, l?.total)}
      <p class="soft">${off ? 'Waiting until the family archive can be reached, to see what it already has.' : l?.total ? `${num(l.done)} of ${num(l.total)} files checked against the family archive.` : 'Reading the folder.'} Nothing has been sent.</p><div class="grow"></div>${button('plain mid', 'Carry on without waiting', 'go', ['home'])}`;
  },

  report: () => {
    const r = S.d;
    const id = r.id;
    const first = r.phase < 2;
    const whom = r.level === 'family' ? 'for the whole family' : `for ${onlyUs().replace('Only me', 'only you').replace('Only ', 'only ')}`;
    let h = `${back('Not now', 'go', ['home'])}<h2>${r.add ? `${items(r.add)} from ${esc(r.name)} will be added, ${whom}.` : `Nothing new to add from ${esc(r.name)}.`}</h2>
      <div class="note"><p>${seen(r.level)} ${first ? 'Nothing has been sent yet.' : 'Nothing more is sent until you say so.'}</p></div><div class="rep">
      <section><div class="num">${num(r.already)}</div><h3>Already safe</h3><p class="d">${r.already ? `These are in the archive already${r.by ? ` (some were added by ${esc(r.by)})` : ''}. They will not be sent again.` : 'Nothing yet.'}</p></section>
      <section class="add"><div class="num">${num(r.add)}</div><h3>Will be added</h3><p class="d">${r.add ? `${size(r.add_bytes)} · ${howLong(r)}, in the background.${r.changed ? ` ${r.changed === r.add ? (r.add === 1 ? 'This is a newer version of a file that is' : 'These are newer versions of files that are') : `${num(r.changed)} of them ${r.changed === 1 ? 'is a newer version of a file that is' : 'are newer versions of files that are'}`} safe already. The earlier ${r.changed === 1 ? 'version is' : 'versions are'} kept too.` : ''}` : 'Nothing is waiting to be sent.'}${r.queued ? ` ${items(r.queued)} on the way now.` : ''}</p>`;
    if (r.add)
      h += S.a.open
        ? `${finder(id)}<ul>${r.subs.map((c) => `<li><label>${tick('tick', { id, sel: c.sel }, c)}<span>${esc(c.title)}</span></label><span class="c">${num(c.free - c.held)}</span>${button('mini', 'Look inside', 'go', ['inside', { id, sub: c.sel.sub }])}</li>`).join('')}</ul><p class="d">Untick a folder, or look inside, to hold things back.</p>`
        : `<p class="d">${button('link', 'Show the folders inside', 'go', ['report', { id, open: 1 }])}</p>`;
    h += `</section><section class="held"><div class="num">${num(r.held)}</div><h3>Held back by you</h3>`;
    if (!r.held) h += '<p class="d">Nothing. If there is something you would rather not send, untick it above. It stays on your computer and you can put it back at any time.</p>';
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
    return `${h}</div><p class="soft small">New files that appear in this folder later will ${r.auto ? 'be added by themselves.' : 'wait for your OK.'}</p>
      ${r.add ? button('big', `Add ${items(r.add)}`, 'accept', { id, as_of: r.as_of, n: r.add }) : first ? button('big', 'Keep watching this folder', 'accept', { id, as_of: r.as_of, n: 0 }) : button('big', 'Done', 'go', ['home'])}`;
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
    return `${back('Back to the report', 'go', ['report', { id, open: 1 }])}<h2>${esc(name)}</h2><p class="soft">${items(x.n)}. You do not have to look through them. Untick anything you would rather not send.</p>${finder(id, sub)}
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
    return `${h}<p class="soft small">${num(g.all.held)} held back here</p>`;
  },

  look: () => {
    const { g, x } = S.d;
    const a = S.a;
    if (!x) return `${back('Back', 'go', ['group', { ...a, at: undefined }])}<p class="soft">It is no longer there.</p>`;
    const to = (at) => ['look', { ...a, at }];
    return `${back(a.title || 'Back', 'go', ['group', { ...a, at: undefined, upto: Math.max(24, a.at + 1) }])}
      ${viewer('f', S.d)}
      <p class="soft small">${esc([x.name, x.dir.replaceAll('/', ' › '), x.day, size(x.size), `${num(a.at + 1)} of ${num(g.total)}`].filter(Boolean).join(' · '))}</p>
      <div class="row">${button('plain mid', '‹ Previous', 'swap', to(a.at - 1), a.at ? '' : 'disabled')}${button('plain mid', 'Next ›', 'swap', to(a.at + 1), a.at + 1 < g.total ? '' : 'disabled')}</div>
      ${x.tick === 'safe' ? '<div class="note"><p>This one is already safe.</p></div>' : button('big', x.tick === 'held' ? 'Put this one back' : 'Hold this one back', 'lookhold', { id: a.id, file: x.id, held: x.tick === 'held' })}
      ${button('link', 'Open it in its usual program', 'openfile', { file: x.id })}`;
  },

  sending: () => {
    const f = folder(S.a.id);
    const p = f?.sending;
    const s = S.st.sending;
    return `<div class="grow"></div><h2>${p ? `Sending ${num(Math.min(p.done + 1, p.total))} of ${num(p.total)}` : 'Getting ready to send'}</h2>${bar(p?.done, p?.total)}
      ${banners()}<p class="soft">${s ? left(s) : 'You can close this window. It will carry on by itself.'}</p><div class="grow"></div>
      ${S.sure?.what === 'stopsend' ? `<div class="note"><p><b>Stop?</b> What has gone already stays in the archive. The rest waits until you say yes again.</p><span class="row">${button('mini', 'No, carry on', 'unsure')}${button('mini', 'Yes, stop', 'stopsend')}</span></div>` : button('link', 'Stop, that was a mistake', 'sure', { what: 'stopsend' })}${button('plain mid', 'Back to my folders', 'go', ['home'])}`;
  },

  done: () => `<div class="grow"></div><div class="check" aria-hidden="true">✓</div><h2 class="mid">${items(S.a.n)} ${is(S.a.n)} safe in the family archive</h2>
    <p class="soft mid">${S.a.level === 'family' ? 'They are kept for the whole family.' : `Only ${two() ? esc(S.st.person) : 'you'} and ${org()} can see them.`}</p><div class="grow"></div>${button('big', 'Done', 'go', ['home'])}`,

  // ---------------------------------------------------------- getting back

  back: () => {
    const d = S.d;
    let h = `${back('Back', 'go', ['home'])}<h2>Get something back</h2>${cannot()}`;
    if (S.picks.length) h += `<div class="note"><p>${S.picks.length === 1 ? '1 thing' : `${S.picks.length} things`} chosen to get back.</p>${button('mini', 'Continue', 'go', ['bwhere'])}</div>`;
    if (!d.folders.length) return `${h}<p class="soft">Nothing is in the archive yet. Once you have added something, you can get it back here.</p>`;
    h += `<label for="q">What are you looking for?</label><input class="search" id="q" type="search" autocomplete="off" placeholder="A word from the name, a folder or a year" value="${esc(S.q)}"><div id="results"></div>`;
    if (d.missing) h += `<div class="card"><span class="txt"><b>Missing from this computer</b><span class="soft small"> · ${items(d.missing)} safe, but no longer here</span></span>${button('mini', 'See them', 'go', ['bmissing'])}</div>`;
    return `${h}<h3 class="sec">Or open a folder</h3>${d.folders
      .map((f) => `<div class="card"><span class="txt"><b>${esc(f.name)}</b><span class="soft small"> · ${items(f.n)} safe${f.place === 'stopped' ? ' · no longer watched' : f.place === 'elsewhere' ? ` · from ${esc(f.computer)}` : ''}</span></span>
        ${button('mini', 'Get all back', 'pickup', { folder: f.id, label: `Everything in "${f.name}"` })}${button('mini', 'Open', 'go', ['bfolder', { id: f.id }])}</div>`)
      .join('')}`;
  },

  bmissing: () => `${back('Get something back', 'go', ['back'])}<h2>Missing from this computer</h2>
    <p class="soft">These are safe in the family archive but are no longer where the app found them. If you deleted them on purpose, there is nothing to do.</p>${cannot()}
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
    t = `${num(f.already)} safe`;
    if (f.sending) t += ` · sending ${num(f.sending.done)} of ${num(f.sending.total)}`;
    if (f.pending && !f.auto) t += ` · ${num(f.pending)} waiting for your OK`;
    if (f.unreadable) t += ` · ${num(f.unreadable)} could not be read`;
  }
  if (f.asked_personal) t += ` · You asked ${org()} to make this personal again`;
  const ready = f.phase >= 1 && f.connected;
  let h = `<div class="card"><span class="fold" aria-hidden="true"></span><div class="txt"><b>${esc(f.name)}</b> <span class="who${f.level === 'family' ? '' : ' me'}">${f.level === 'family' ? 'For the whole family' : `Only ${two() ? esc(st.person) : 'me'} and ${org()}`}</span><div class="soft small">${t}</div></div>
    ${ready && f.pending ? button('mini', 'See the report', 'go', ['report', { id }]) : ''}${button('mini', 'More', 'more', id, `aria-expanded="${S.more === id}" aria-label="More about ${esc(f.name)}"`)}`;
  if (S.more === id) {
    const sure = S.sure?.id === id && S.sure.what;
    if (sure === 'stop') h += `<div class="acts"><div class="note">Stop watching ${esc(f.name)}? Everything already safe stays in the archive. Nothing on this computer changes.</div>${button('mini', 'Keep watching', 'unsure')}${button('mini', 'Stop watching', 'stop', id)}</div>`;
    else if (sure === 'open') h += `<div class="acts"><div class="note">Keep ${esc(f.name)} for the whole family? Taking it back later is a request to ${org()}.</div>${button('mini', 'Keep it personal', 'unsure')}${button('mini', 'Share with the whole family', 'openup', id)}</div>`;
    else if (sure === 'auto') h += `<div class="acts"><div class="note"><p>From now on, new files in ${esc(f.name)} would be added to the family archive <b>without asking you first</b>. You get a short summary each week.</p></div>${button('mini', 'No, keep asking me', 'unsure')}${button('mini', 'Yes, add without asking', 'auto', [id, true])}</div>`;
    else {
      const also = [f.held && `${num(f.held)} held back by you`, f.skipped && `${num(f.skipped)} skipped by the app`].filter(Boolean).join(' · ');
      h += `<div class="acts">${ready && !f.pending ? button('mini', 'See the report', 'go', ['report', { id }]) : ''}${ready ? button('mini', 'What the app skips', 'go', ['rules', { id }]) : ''}
        ${f.connected ? '' : button('mini', 'Show me where it is now', 'relocate', id)}${f.level === 'personal' ? button('mini', 'Share with the whole family', 'sure', { id, what: 'open' }) : f.asked_personal ? '' : button('mini', f.phase === 2 ? 'Ask to make it personal again' : 'Make it personal', 'askpersonal', id)}${button('mini', 'Stop watching', 'sure', { id, what: 'stop' })}
        <div class="soft small all">${also ? `${also}. ` : ''}${f.phase === 2 ? `New files here ${f.auto ? 'are added without asking' : 'wait for your OK'}. ${f.auto ? button('link', 'Ask me first from now on', 'auto', [id, false]) : button('link', 'Change', 'sure', { id, what: 'auto' })}` : ''}</div></div>`;
    }
  }
  return `${h}</div>`;
}

/** Asking for more than one thing to be removed. */
const asking = (n, what) => (S.sure?.what === 'removeall'
  ? `<div class="note"><p><b>Ask for ${n} to be removed from the archive?</b><br>${org()} will be asked. The files on this computer are not touched. If someone else added the same files, theirs stay.</p><span class="row">${button('mini', 'Keep them', 'unsure')}${button('mini', 'Ask to remove them', 'removeall', what)}</span></div>`
  : button('link', 'Ask for all of these to be removed from the archive', 'sure', { what: 'removeall' }));

function cannot() {
  if (S.st.state === 'disconnected') return `<div class="warn"><p><b>This computer is no longer connected to the family archive.</b> Your things are still safe. Ask ${org()} for a new invitation.</p></div>`;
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
    : `<div class="note"><p><b>Nothing in the archive matches "${esc(S.q.trim())}".</b> Try one word, or part of a word. Things the app skipped, and folders it never watched, were not sent.</p></div>`;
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
  go: ([screen, a]) => { S.err = null; return go(screen, a); },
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
    try { await engine.call('tell', { words }); S.err = null; return go('told'); } catch (e) { S.err = `That could not be sent. ${e} You can also call ${S.st.organiser}.`; S.a = { words }; render(); }
  },
  async large(_, el) { await engine.call('set_large', { on: el.checked, who: 0 }); await refresh(); render(); },
  hide: async () => { await engine.hide(); await refresh(); return arrive(); },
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
    try { const n = await engine.call('relocate', { id, path }); say(`Found it. ${n} is being watched again.`); } catch (e) { say(String(e)); }
    await refresh();
    return home();
  },
  stopask(id) { S.more = id; S.sure = { id, what: 'stop' }; render(); },
  later(id) { S.later.add(id); render(); },
  async addphotos(level) { try { const id = await engine.call('add_folder', { path: S.a.path, level, by_hand: true }); await refresh(); return go('scan', { id }); } catch (e) { say(String(e)); return home(); } },
  async copyphone(level) { const to = await engine.call('copy_phone', { phone: S.a.phone, level }); await refresh(); say(`Copying to ${to}. You can keep using the phone, but leave it plugged in.`); return home(); },
  async googledone() { await engine.call('google_set'); await refresh(); return home(); },
  async removeall(what) { const n = await engine.call('ask_remove', what); say(`Asked ${S.st.organiser} to remove ${items(n)}.`); S.sure = null; render(); },
  async byhand() { await engine.call('started'); await refresh(); return S.st.folders.length ? home() : go('places'); },
  async find() { turnTo(0); await engine.call('find'); await refresh(); S.wasFinding = true; return go('finding'); },
  choose: ([i, k]) => { S.d.pick[i] = k; render(); },
  owner: ([i, k]) => { S.d.own[i] = k; render(); },
  async found() {
    S.answers = S.d.v.map((f, i) => ({ path: f.path, choice: S.d.pick[i], ...(two() ? { who: S.d.own[i] } : {}) }));
    if (S.st.ask_first === null && S.answers.some((a) => a.choice !== 'no')) return go('ask');
    await engine.call('answer', { answers: S.answers });
    await refresh();
    return home();
  },
  async answer(first) { await engine.call('answer', { answers: S.answers, ask_first: first }); await refresh(); return home(); },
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
      return go('scan', { id });
    } catch (e) { S.err = String(e); return go('places'); }
  },
  async accept({ id, as_of, n }) {
    const level = S.d.level;
    await engine.call('accept', { id, as_of });
    await refresh();
    return n ? go('sending', { id, n, level }) : home();
  },
  findin({ id, sub }, form) {
    const find = form.elements.q.value.trim();
    if (!find) return sub ? go('inside', { id, sub }) : go('report', { id, open: 1 });
    return go('group', { id, sel: { sub, find }, title: `Names with "${find}"` });
  },
  async tick({ id, sel }, el) { return held(await engine.call(el.checked ? 'put_back' : 'hold', { id, sel })); },
  async tickfile({ id, file }, el) { return held(await engine.call(el.checked ? 'put_back' : 'hold', { id, file })); },
  async lookhold({ id, file, held: h }) { return held(await engine.call(h ? 'put_back' : 'hold', { id, file })); },
  async putfile(a) { return held(await engine.call('put_back', a)); },
  async putsel(a) { return held(await engine.call('put_back', a)); },
  async undo() { await engine.call('undo'); word = null; showWord(); await refresh(); return again(); },
  async switch({ id, switch: s }, el) { await engine.call('set_switch', { id, switch: s, on: el.checked }); setTimeout(() => S.screen === 'rules' && again(), 1200); },
  async auto([id, on]) { await engine.call('set_auto', { id, on }); S.sure = null; await refresh(); render(); },
  more(id) { S.more = S.more === id ? null : id; S.sure = null; render(); },
  sure(x) { S.sure = x; render(); },
  unsure() { S.sure = null; render(); },
  async stop(id) { const n = folder(id).name; await engine.call('stop', { id }); say(`Stopped watching ${n}. What is in the archive already stays there.`); await refresh(); return home(); },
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
  app.innerHTML = SCREENS[S.screen]();
  audible(app);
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
  const none = e.target.parentElement.querySelector('.none');
  if (none) none.hidden = false;
  e.target.remove();
}, true);

async function run(el, form) {
  // on the main screen, things stand under the person they belong to
  const w = el.closest('[data-w]');
  if (w) turnTo(+w.dataset.w);
  S.turn++;
  const what = el.dataset.do;
  const a = el.dataset.a === undefined ? undefined : JSON.parse(el.dataset.a);
  try { await DO[what](a, form || el); } catch (e) { say(typeof e === 'string' ? e : 'Something went wrong. Nothing was sent or changed.'); console.error(e); }
}
document.addEventListener('click', (e) => {
  const b = e.target.closest('button[data-do]');
  if (b && !b.disabled) run(b);
});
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
    if (f.phase >= 1 && !f.looking) return f.auto ? home() : go('report', { id: f.id });
  }
  if (s === 'sending') {
    const f = folder(S.a.id);
    if (!f) return home();
    if (!f.sending && f.phase === 2) return go('done', { n: S.a.n, level: S.a.level });
  }
  if (s === 'getting' && !st.getting && st.got?.done) return go('got');
  return null;
}
/** Waiting for photos to arrive, or for a phone to be plugged in. */
async function phone(s) {
  const p = await engine.call('phone');
  if (S.screen !== s) return null;
  if (s === 'arriving' && p.icloud) {
    if (p.icloud_watched) { say('Your iPhone photos are being watched already.'); return home(); }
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
  const id = t.about.replace(/^(waiting|finished)-/, '');
  if (t.about.startsWith('waiting-') && folder(id)?.pending) { await go('report', { id }); return true; }
  if (t.about === 'found' && S.st.found) { await go('findings'); return true; }
  if (t.about === 'google') { await go('google'); return true; }
  return false;
}
const LIVE = new Set(['arriving', 'cable', 'home', 'waiting', 'finding', 'scan', 'sending', 'getting']);

async function poll() {
  try {
    if (!document.hidden) {
      const was = shown;
      await refresh();
      if (!(await follow()) && shown !== was && LIVE.has(S.screen)) render();
    }
  } catch (e) { console.error(e); }
  setTimeout(poll, LIVE.has(S.screen) ? 600 : 2000);
}

tauri?.event.listen('look', () => DO.find());
tauri?.event.listen('joined', async () => { await refresh(); arrive(); });
tauri?.event.listen('shown', () => answerNotice());
tauri?.event.listen('closing', () => go('closing'));

(async () => {
  await refresh();
  if (!(await answerNotice())) await arrive();
  poll();
})();
