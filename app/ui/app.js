// The window. It asks the engine and shows the answers; it decides nothing.

// ------------------------------------------------------------ the engine

const tauri = window.__TAURI__;
const engine = tauri
  ? {
      call: (what, args = {}) => tauri.core.invoke('call', { what, args }),
      pick: () => tauri.core.invoke('pick_folder'),
      open: (args) => tauri.core.invoke('open_item', { args }),
      thumb: (kind, id, side) => tauri.core.convertFileSrc(`${kind}/${id}/${side}`, 'thumb'),
    }
  : {
      async call(what, args = {}) {
        const r = await fetch('/call', { method: 'POST', body: JSON.stringify({ what, args }) });
        const v = await r.json();
        if (!r.ok) throw v;
        return v;
      },
      pick: async () => window.prompt('Folder'),
      open: async () => {},
      thumb: (kind, id, side) => `/thumb/${kind}/${id}/${side}`,
    };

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
const onlyUs = () => `Only me and ${org()}`;
const seen = (l) => (l === 'family' ? 'The whole family will be able to see these.' : `Only you and ${org()} will be able to see these.`);
const img = (kind, id, side) => `<img alt="" loading="lazy" src="${esc(engine.thumb(kind, id, side))}">`;

// ------------------------------------------------------------ state

const S = { nav: 0, screen: 'loading', st: null, a: {}, more: null, sure: null, q: '', picks: [], err: null };
let word = null;
let wordTimer = 0;
function say(text, undo) {
  word = { text, undo };
  clearTimeout(wordTimer);
  wordTimer = setTimeout(() => { word = null; showWord(); }, undo ? 15000 : 6000);
  showWord();
}
function showWord() {
  const w = $('word');
  w.hidden = !word;
  document.body.classList.toggle('wordy', !!word);
  w.innerHTML = word ? `<span>${esc(word.text)}</span>${word.undo ? button('', 'Undo', 'undo') : ''}` : '';
}
const folder = (id) => S.st.folders.find((f) => f.id === id);

/** Go to a screen, fetching what it shows first. */
async function go(screen, a = {}, keepScroll) {
  const load = LOAD[screen];
  const mine = ++S.nav;
  const data = load ? await load(a) : null;
  if (mine !== S.nav) return; // the person has gone somewhere else meanwhile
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
    return { v, pick: v.map((f) => f.level) };
  },
  places: () => engine.call('usual_places'),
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
  return `<div class="card"><label class="txt">${tick('tick', { id, sel: c.sel }, c)}<span><b>${esc(title)}</b><span class="soft small"> · ${items(c.n)} · ${esc(c.kinds)}${c.held ? ` · ${num(c.held)} held back` : ''}${c.locked ? ' · all safe at home' : ''}</span></span></label>${strip}${button('mini', 'Open', 'go', ['group', { id, sel: c.sel, title }])}</div>`;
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

function banners() {
  return S.st.banners
    .map((b) => {
      const more = b.id === 'paused' ? button('mini', 'Resume now', 'resume') : b.id === 'trouble' ? button('mini', 'All right', 'forget') : b.id === 'disconnected' ? button('mini', 'I have a new invitation', 'go', ['invite']) : '';
      return `<div class="${b.k}"><span><b>${esc(b.title)}</b> ${esc(b.text)}</span>${more}</div>`;
    })
    .join('');
}

// ------------------------------------------------------------ screens

const SCREENS = {
  loading: () => '<div class="grow"></div>',

  invite: () => `<h2>Welcome</h2><p>To begin, paste the link from the message you were sent.</p>
    <form ${act('join')}><input class="search" name="link" autocomplete="off" aria-label="Invitation link" placeholder="https://…/join/…" value="${esc(S.a.link || '')}">
    <p class="grow"></p><button class="big" style="margin-top:16px">Join the family archive</button></form>
    ${S.err ? `<div class="warn"><span>${esc(S.err)}</span></div>` : ''}<div class="grow"></div><p class="soft small">No link? Ask the person in your family who looks after the archive.</p>`,

  waiting: () => `<div class="grow"></div><h2>Hello, ${esc(S.st.person)}. Nearly there.</h2><p>This computer is new to the family archive, so ${org()} has been asked to confirm that it is yours.</p>
    <div class="note"><span><b>Your things are safe at home.</b> You can close this window. A notice will tell you when you can have them back.</span></div><div class="grow"></div>`,

  welcome: () => `<div class="grow"></div><h2>Hello, ${esc(S.st.person)}. You're in.</h2><p>This is where our family keeps its photos, videos and papers safe.</p>
    <div class="note"><span><b>You choose who sees each folder:</b> the whole family, or only you and ${org()}.</span></div><div class="grow"></div>${button('big', 'Continue', 'go', ['start'])}`,

  start: () => `<h2>How would you like to start?</h2><div class="grow"></div>${button('big', 'Look for my photos, videos and documents<small>The app finds them and you say yes or no to each</small>', 'find')}
    ${button('plain', "I'll choose the folders myself", 'byhand')}<div class="grow"></div><p class="soft small">Nothing is sent until you have said yes.</p>`,

  finding: () => `<div class="grow"></div><h2>Looking for photos, videos and documents on this computer</h2>${bar(0, 0)}
    <p class="soft">${S.st.finding ? `${num(S.st.finding)} found so far. ` : ''}Nothing has been sent.</p><div class="grow"></div>${S.st.started ? button('plain mid', 'Carry on without waiting', 'go', ['home']) : ''}`,

  findings: () => {
    const { v, pick } = S.d;
    if (!v.length)
      return `<h2>Nothing ${S.st.folders.length ? 'new ' : ''}was found</h2><p>${S.st.folders.length ? 'Everything the app would suggest is being watched already.' : 'The usual places hold no collection of photos, videos or documents. You can still choose a folder yourself.'}</p><div class="grow"></div>${button('big', 'Continue', 'byhand')}`;
    const n = pick.filter((p) => p !== 'no').length;
    return `<h2>We found these on your computer</h2><p class="soft">For each one, choose who should see it, or leave it out.</p>
      ${v.map((f, i) => `<div class="found"><div><b>${esc(f.name)}</b><div class="soft small">${esc([f.place, f.what, f.years].filter(Boolean).join(' · '))}</div></div>
        <div class="seg" role="group" aria-label="${esc(f.name)}">${[['family', 'The whole family'], ['personal', onlyUs()], ['no', "Don't add"]].map(([k, t]) => button(k === 'no' ? 'no' : '', t, 'choose', [i, k], `aria-pressed="${pick[i] === k}"`)).join('')}</div></div>`).join('')}
      ${n ? button('big', `Add ${n} ${n === 1 ? 'collection' : 'collections'}`, 'found') : button('big', 'Add none of these', 'found')}`;
  },

  ask: () => `<h2>Before anything is sent, should I show you what it is?</h2><div class="grow"></div>
    ${button('big', 'Yes, ask me first<small>You see a short report and press one button. The usual choice.</small>', 'answer', true)}
    ${button('plain', 'No, just add them<small>No questions. You get a short summary afterwards.</small>', 'answer', false)}<div class="grow"></div><p class="soft small">You can change this later for each folder.</p>`,

  home: () => {
    const st = S.st;
    let h = `<h2>Family archive</h2>${banners()}`;
    for (const v of st.vanished)
      h += `<div class="note"><span><b>The whole folder "${esc(v.name)}" is no longer on this computer.</b> All ${num(v.n)} items are safe at home. If you deleted it on purpose, there is nothing to do.</span>
        <span class="row">${button('mini', 'Get it back', 'vanback', v)}${button('mini', 'I meant to do that', 'vanok', v)}</span></div>`;
    if (st.getting) h += `<div class="note"><span><b>Getting back ${num(st.getting.done)} of ${num(st.getting.total)}.</b> ${st.getting.stuck ? 'It starts by itself as soon as the archive can be reached.' : 'It carries on by itself.'}</span></div>`;
    if (st.importing) h += `<div class="note"><span><b>${esc(st.importing.what)}.</b> ${st.importing.n ? `${items(st.importing.n)} so far.` : ''}</span></div>`;
    if (st.found) h += `<div class="note"><span><b>Found ${st.found === 1 ? '1 more collection' : `${st.found} more collections`} on this computer.</b></span>${button('mini', 'See what it is', 'go', ['findings'])}</div>`;
    if (st.summary) h += `<div class="note"><span>${esc(st.summary)}</span></div>`;
    if (!st.folders.length && !st.importing) h += '<p class="soft">No folders are being watched yet.</p>';
    for (const f of st.folders) h += folderCard(f);
    h += button('big', st.folders.length ? 'Watch another folder' : 'Choose a folder to add', 'go', ['places']);
    h += st.finding != null ? `<p class="soft small">Looking for more on this computer…</p>` : button('plain', 'Look for things to add for me', 'find');
    return `${h}<div class="grow"></div>${button('plain', 'Get something back<small>Find anything you have added, or ask for it to be removed</small>', 'go', ['back'])}`;
  },

  places: () => `${back('Cancel', 'go', ['home'])}<h2>Which folder?</h2>${S.err ? `<div class="warn"><span>${esc(S.err)}</span></div>` : ''}
    ${S.d.map((p) => button('plain', esc(p.name), 'chosen', p)).join('')}${button('plain', 'Another folder…', 'pick')}`,

  level: () => {
    const l = S.d.level;
    const t = { family: 'The whole family', personal: onlyUs() };
    const o = l === 'family' ? 'personal' : 'family';
    return `${back('Back', 'go', ['places'])}<h2>Who should see what is in ${esc(S.a.name)}?</h2><div class="grow"></div>
      ${button('big', `${t[l]}<small>Suggested for ${l === 'family' ? 'photos and videos' : 'documents'}</small>`, 'add', l)}${button('plain', t[o], 'add', o)}
      <div class="grow"></div><p class="soft small">This is about who can see it, not a lock: ${org()} can always see it. You can open a folder up to the whole family later. Taking it back is a request to ${org()}.</p>`;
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
    let h = `${back('Not now', 'go', ['home'])}<h2>${esc(r.name)}: here is what would happen</h2>
      <div class="note"><span>${seen(r.level)} ${first ? 'Nothing has been sent yet.' : 'Nothing more is sent until you say so.'}</span></div><div class="rep">
      <section><div class="num">${num(r.already)}</div><h3>Already safe at home</h3><p class="d">${r.already ? `These are in the archive already${r.by ? ` (some were added by ${esc(r.by)})` : ''}. They will not be sent again.` : 'Nothing yet.'}</p></section>
      <section class="add"><div class="num">${num(r.add)}</div><h3>Will be added</h3><p class="d">${r.add ? `${size(r.add_bytes)} · ${howLong(r)}, in the background.${r.changed ? ` ${r.changed === r.add ? (r.add === 1 ? 'This is a newer version of a file that is' : 'These are newer versions of files that are') : `${num(r.changed)} of them ${r.changed === 1 ? 'is a newer version of a file that is' : 'are newer versions of files that are'}`} at home already. The earlier ${r.changed === 1 ? 'version is' : 'versions are'} kept too.` : ''}` : 'Nothing is waiting to be sent.'}${r.queued ? ` ${items(r.queued)} on the way now.` : ''}</p>`;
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
    if (r.cloud) h += `<section><div class="num">${num(r.cloud)}</div><h3>Not on this computer yet</h3><p class="d">Still in iCloud or OneDrive. To keep them safe too, right-click the folder in File Explorer and choose "Always keep on this device".</p></section>`;
    if (r.checking) h += `<section><div class="num">${num(r.checking)}</div><h3>Still being looked at</h3><p class="d">New or changing files. They will be in the next report.</p></section>`;
    if (r.often.length) h += `<section><div class="num">${num(r.often.length)}</div><h3>Changing all the time</h3><ul>${r.often.slice(0, 5).map((n) => `<li><span class="nm">${esc(n)}</span></li>`).join('')}</ul><p class="d">${r.often.length === 1 ? 'This file is large and keeps' : 'These files are large and keep'} changing. An earlier version is safe at home, and a newer one is looked at about once a week.</p></section>`;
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
    const row = (x, i) => `<div class="frow${x.tick === 'held' ? ' off' : ''}"><label class="tk">${t(x)}</label><span class="kb">${esc(x.badge)}</span><span class="fn">${button('link', esc(x.name), 'go', ['look', { ...a, at: i }])}<span class="soft small">${esc([x.dir && !g.dirs.length ? x.dir.split('/').slice(a.sel.sub ? 1 : 0).join(' › ') : '', x.day, size(x.size), x.tick === 'held' ? 'Held back' : x.tick === 'safe' ? 'Safe at home' : x.changed ? 'Newer version' : ''].filter(Boolean).join(' · '))}</span></span></div>`;
    if (g.grid) {
      let last = null;
      g.items.forEach((x, i) => {
        if (x.day !== last) {
          h += `${last ? '</div>' : ''}${line(g.days.find((d) => d.title === x.day), x.day)}<div class="tiles">`;
          last = x.day;
        }
        h += `<div class="tile${x.tick === 'held' ? ' off' : ''}">${img('f', x.id, 320)}<button class="pic" ${act('go', ['look', { ...a, at: i }])} aria-label="Look at ${esc(x.name)}"></button><label>${t(x)}</label><span>${x.tick === 'held' ? 'Held back' : x.tick === 'safe' ? 'Safe at home' : `${x.video ? '▶ ' : ''}${esc(x.name)}`}</span></div>`;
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
      ${x.tick === 'safe' ? '<div class="note"><span>This one is already safe at home.</span></div>' : button('big', x.tick === 'held' ? 'Put this one back' : 'Hold this one back', 'lookhold', { id: a.id, file: x.id, held: x.tick === 'held' })}
      ${button('link', 'Open it in its usual program', 'openfile', { file: x.id })}`;
  },

  sending: () => {
    const f = folder(S.a.id);
    const p = f?.sending;
    const s = S.st.sending;
    return `<div class="grow"></div><h2>${p ? `Sending ${num(Math.min(p.done + 1, p.total))} of ${num(p.total)}` : 'Getting ready to send'}</h2>${bar(p?.done, p?.total)}
      ${banners()}<p class="soft">${s?.stuck && !S.st.banners.length ? "The archive can't be reached right now. It starts by itself as soon as it can." : 'You can close this window. It will carry on by itself.'}</p><div class="grow"></div>${button('plain mid', 'Back to my folders', 'go', ['home'])}`;
  },

  done: () => `<div class="grow"></div><div class="check" aria-hidden="true">✓</div><h2 class="mid">${items(S.a.n)} ${is(S.a.n)} safe at home</h2>
    <p class="soft mid">${S.a.level === 'family' ? 'The whole family can see them now.' : `Only you and ${org()} can see them.`}</p><div class="grow"></div>${button('big', 'Done', 'go', ['home'])}`,

  // ---------------------------------------------------------- getting back

  back: () => {
    const d = S.d;
    let h = `${back('Back', 'go', ['home'])}<h2>Get something back</h2>${cannot()}`;
    if (S.picks.length) h += `<div class="note"><span>${S.picks.length === 1 ? '1 thing' : `${S.picks.length} things`} chosen to get back.</span>${button('mini', 'Continue', 'go', ['bwhere'])}</div>`;
    if (!d.folders.length) return `${h}<p class="soft">Nothing is safe at home yet. Once you have added something, you can get it back here.</p>`;
    h += `<label for="q">What are you looking for?</label><input class="search" id="q" type="search" autocomplete="off" placeholder="A word from the name, a folder or a year" value="${esc(S.q)}"><div id="results"></div>`;
    if (d.missing) h += `<div class="card"><span class="txt"><b>Missing from this computer</b><span class="soft small"> · ${items(d.missing)} safe at home but no longer here</span></span>${button('mini', 'See them', 'go', ['bmissing'])}</div>`;
    return `${h}<h3 class="sec">Or open a folder</h3>${d.folders
      .map((f) => `<div class="card"><span class="txt"><b>${esc(f.name)}</b><span class="soft small"> · ${items(f.n)} safe at home${f.place === 'stopped' ? ' · no longer watched' : f.place === 'elsewhere' ? ` · from ${esc(f.computer)}` : ''}</span></span>
        ${button('mini', 'Get all back', 'pickup', { folder: f.id, label: `Everything in "${f.name}"` })}${button('mini', 'Open', 'go', ['bfolder', { id: f.id }])}</div>`)
      .join('')}`;
  },

  bmissing: () => `${back('Get something back', 'go', ['back'])}<h2>Missing from this computer</h2>
    <p class="soft">These are safe at home but are no longer where the app found them. If you deleted them on purpose, there is nothing to do.</p>${cannot()}
    ${S.d.slice(0, 50).map((x) => `<div class="card">${x.whole ? '<span class="ic"></span>' : `<span class="kb">${esc(x.badge || 'FILE')}</span>`}<span class="txt"><b>${esc(x.label)}</b><span class="soft small"> · ${x.whole ? `${items(x.n)} · ` : ''}was in ${esc(x.where)}</span></span>${button('mini', 'Get back', 'pickup', x.pick)}</div>`).join('')}
    ${S.d.length > 50 ? `<p class="soft small">And ${num(S.d.length - 50)} more. Search by name to find a particular one.</p>` : ''}
    ${S.d.length ? `<div class="grow"></div>${button('big', `Get all ${num(S.d.reduce((n, x) => n + x.n, 0))} back`, 'pickall')}` : '<div class="note"><span>Nothing is missing. Everything safe at home is also on this computer.</span></div>'}`,

  bfolder: () => {
    const d = S.d;
    return `${back('Get something back', 'go', ['back'])}<h2>${esc(d.name)}</h2><p class="soft">${items(d.n)} safe at home. ${d.level === 'family' ? 'Shared with the whole family.' : `Only you and ${org()} can see these.`}</p>${cannot()}
      ${d.subs.map((c) => backCard(c, d.id, ['binside', { id: d.id, sub: c.sel.sub, name: c.title, of: d.name }])).join('')}<div class="grow"></div>${button('big', `Get all of ${esc(d.name)} back`, 'pickup', { folder: d.id, label: `Everything in "${d.name}"` })}`;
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
    return `${h}<div class="grow"></div>${button('big', `Get all ${num(g.total)} back`, 'pickup', { folder: a.id, sel: a.sel, label: `"${a.title}" in "${a.name}"` })}`;
  },

  bitem: () => {
    const { x } = S.d;
    let h = `${back('Back', 'go', S.a.back || ['back'])}${cannot()}${viewer('o', S.d)}
      <p><b>${esc(x.name)}</b><br><span class="soft small">${esc([x.where, x.day, size(x.size), x.missing ? 'not on this computer' : 'still on this computer'].join(' · '))}</span></p>`;
    if (S.sure) return `${h}<div class="note"><span><b>Ask for this to be removed from the archive?</b><br>${org()} will be asked. The file on this computer is not touched. If someone else added the same file, theirs stays.</span></div>
      <div class="row">${button('plain mid', 'Keep it', 'unsure')}${button('plain mid', 'Ask to remove', 'remove', x.id)}</div>`;
    h += button('big', x.missing ? 'Get this back' : 'Get a copy', 'pickup', { sid: x.id });
    if (x.versions.length) h += `<h3 class="sec">Earlier versions</h3>${x.versions.map((v) => `<div class="card"><span class="txt">As it was on <b>${esc(v.day)}</b></span>${button('mini', 'Get this version', 'pickup', { sid: v.sid, version: true })}</div>`).join('')}`;
    return h + (x.asked ? `<div class="note"><span>You have asked for this to be removed. It stays here until ${org()} has decided.</span></div>` : button('link', 'Ask for this to be removed from the archive', 'sure', 'remove'));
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
    h += `<h2>Where should ${one ? 'it' : 'they'} go?</h2>${cannot()}${p.labels.map((l, i) => `<div class="card"><span class="txt"><b>${esc(l.label)}</b><span class="soft small"> · ${l.version ? 'earlier version' : items(l.n)}</span></span>${button('mini', 'Take off', 'drop', i, `aria-label="Take ${esc(l.label)} off the list"`)}</div>`).join('')}`;
    if (!orig && p.there) h += `<div class="note"><span><b>${one ? 'This is' : 'These are'} still on this computer,</b> where ${was} when the app sent ${it}. You can have a separate copy if you want one.</span></div>`;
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
    return `${h}<p class="soft small">Needs about ${size(p.bytes)}. This computer has ${size(p.free)} free.</p>${p.room_desk ? '' : '<div class="warn"><span><b>There is not enough room on this computer.</b> Make some room, or choose less.</span></div>'}`;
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
    return `<div class="grow"></div>${g.n ? '<div class="check" aria-hidden="true">✓</div>' : ''}<h2 class="mid">${items(g.n || 0)} ${is(g.n)} back</h2><p class="soft mid">${t.join(' ')} Still safe at home as well.</p>
      ${g.failed ? `<div class="warn"><span><b>${items(g.failed)} could not be brought back:</b> ${esc(g.names.join(', '))}. Tell ${org()}.</span></div>` : ''}<div class="grow"></div>${button('big', 'Open the folder', 'openplace')}${button('plain mid', 'Done', 'go', ['home'])}`;
  },

  newpc: () => {
    const { folders, total } = S.d;
    return `<h2>Welcome back, ${esc(S.st.person)}.</h2><p>This is a new computer, and your things are safe at home. Would you like them on this one?</p>
      ${folders.map((f) => `<div class="card"><span class="txt"><b>${esc(f.name)}</b><span class="soft small"> · ${items(f.n)}${f.cloud ? ' · comes to this computer by itself once iCloud is set up' : f.same ? '' : ` · was in ${esc(f.old)}, will go in ${f.into}`}</span></span></div>`).join('')}
      ${total ? button('big', `Put my things on this computer<small>${items(total)}, in the same folders as on your old computer</small>`, 'allback') : ''}${button('plain', 'Let me choose', 'newpcgo', 'back')}${button('plain', 'Not now<small>They stay safe at home, and you can do this at any time</small>', 'newpcgo', 'home')}`;
  },
};

function folderCard(f) {
  const id = f.id;
  let st;
  if (!f.connected) st = 'Not connected. Plug the drive back in and it carries on.';
  else if (f.phase === 0) st = f.looking?.total ? `Looking through it: ${num(f.looking.done)} of ${num(f.looking.total)}.` : 'Looking through it.';
  else if (f.phase === 1) st = 'The report is ready. Nothing has been sent.';
  else {
    st = `Watching · ${num(f.already)} safe at home`;
    if (f.sending) st += ` · sending ${num(f.sending.done)} of ${num(f.sending.total)}`;
    if (f.pending && !f.auto) st += ` · ${num(f.pending)} waiting for your OK`;
    if (f.unreadable) st += ` · ${num(f.unreadable)} could not be read`;
    if (f.skipped) st += ` · ${num(f.skipped)} skipped`;
  }
  if (f.held) st += ` · ${num(f.held)} held back`;
  if (f.asked_personal) st += ` · You asked ${org()} to make this personal again`;
  const ready = f.phase >= 1 && f.connected;
  let h = `<div class="card"><span class="ic"></span><div class="txt"><b>${esc(f.name)}</b> <span class="who${f.level === 'family' ? '' : ' me'}">${f.level === 'family' ? 'For the whole family' : onlyUs()}</span><div class="soft small">${st}</div>
    ${f.phase === 2 ? `<label class="line"><input type="checkbox" ${act('auto', id)} ${f.auto ? 'checked' : ''}> Add new items without asking me</label>` : ''}</div>
    ${ready && f.pending ? button('mini', 'See the report', 'go', ['report', { id }]) : ''}${button('mini', 'More', 'more', id, `aria-expanded="${S.more === id}"`)}`;
  if (S.more === id) {
    const sure = S.sure?.id === id && S.sure.what;
    if (sure === 'stop') h += `<div class="acts"><div class="note">Stop watching ${esc(f.name)}? Everything already safe at home stays there. Nothing on this computer changes.</div>${button('mini', 'Keep watching', 'unsure')}${button('mini', 'Stop watching', 'stop', id)}</div>`;
    else if (sure === 'open') h += `<div class="acts"><div class="note">Let the whole family see ${esc(f.name)}? Taking it back later is a request to ${org()}.</div>${button('mini', 'Keep it personal', 'unsure')}${button('mini', 'Share with the whole family', 'openup', id)}</div>`;
    else
      h += `<div class="acts">${ready && !f.pending ? button('mini', 'See the report', 'go', ['report', { id }]) : ''}${ready ? button('mini', 'What the app skips', 'go', ['rules', { id }]) : ''}
        ${f.level === 'personal' ? button('mini', 'Share with the whole family', 'sure', { id, what: 'open' }) : f.asked_personal ? '' : button('mini', f.phase === 2 ? 'Ask to make it personal again' : 'Make it personal', 'askpersonal', id)}${button('mini', 'Stop watching', 'sure', { id, what: 'stop' })}</div>`;
  }
  return `${h}</div>`;
}

function cannot() {
  if (S.st.state === 'disconnected') return `<div class="warn"><span><b>This computer is no longer connected to the family archive.</b> Your things are still safe at home. Ask ${org()} for a new invitation.</span></div>`;
  if (S.st.banners.some((b) => b.id === 'offline')) return `<div class="warn"><span><b>Can't reach the family archive right now.</b> Nothing is lost. You can still choose what you want, and it will come back as soon as the archive can be reached.</span></div>`;
  return '';
}
const backCard = (c, id, to, label = `The folder "${c.title}"`) =>
  `<div class="card"><span class="txt"><b>${esc(c.title)}</b><span class="soft small"> · ${items(c.n)} · ${esc(c.kinds)}${c.missing ? ` · ${c.missing === c.n ? 'none of it' : `${num(c.missing)} not`} on this computer` : ''}</span></span>${button('mini', 'Get all back', 'pickup', { folder: id, sel: c.sel, label })}${button('mini', 'Open', 'go', to)}</div>`;
function backRow(x, from) {
  const note = { gone: 'Not on this computer', here: 'Still on this computer', held: 'Held back by you, so never sent. It is only on this computer.', unsent: 'Not sent yet. It is only on this computer.', sending: 'On its way home now.' }[x.status];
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
  $('results').innerHTML = r.total
    ? `<p class="soft small">${items(r.total)} found${r.gone_first ? ', the ones missing from this computer first' : ''}.</p>${r.items.map((x) => backRow(x, ['back', {}])).join('')}${r.total > r.items.length ? `<p class="soft small">Showing ${r.items.length}. Add another word, such as a year, to narrow it down.</p>` : ''}`
    : `<div class="note"><span><b>Nothing at home matches "${esc(S.q.trim())}".</b> Try one word, or part of a word. Things the app skipped, and folders it never watched, were not sent.</span></div>`;
}

// ------------------------------------------------------------ what buttons do

const home = () => go('home');
const DO = {
  go: ([screen, a]) => { S.err = null; return go(screen, a); },
  swap: ([screen, a]) => go(screen, a, true),
  async join(_, form) {
    const link = form.elements.link.value;
    try {
      await engine.call('join', { link });
      S.err = null;
      await refresh();
      await arrive();
    } catch (e) {
      S.err = String(e);
      S.a = { link };
      render();
    }
  },
  async byhand() { await engine.call('started'); await refresh(); return S.st.folders.length ? home() : go('places'); },
  async find() { await engine.call('find'); await refresh(); S.wasFinding = true; return go('finding'); },
  choose: ([i, k]) => { S.d.pick[i] = k; render(); },
  async found() {
    S.answers = S.d.v.map((f, i) => ({ path: f.path, choice: S.d.pick[i] }));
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
  async auto(id, el) { await engine.call('set_auto', { id, on: el.checked }); await refresh(); render(); },
  more(id) { S.more = S.more === id ? null : id; S.sure = null; render(); },
  sure(x) { S.sure = x; render(); },
  unsure() { S.sure = null; render(); },
  async stop(id) { const n = folder(id).name; await engine.call('stop', { id }); say(`Stopped watching ${n}. Everything already safe at home stays there.`); await refresh(); return home(); },
  async openup(id) { const n = folder(id).name; await engine.call('open_up', { id }); say(`${n} is now shared with the whole family.`); await refresh(); return home(); },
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
  openfile: (a) => engine.open(a),
  openplace: () => engine.open({}),
  async allback() { await engine.call('put_all_back'); await refresh(); return go('getting'); },
  async newpcgo(to) { await engine.call('started'); await refresh(); return go(to); },
};
async function held(text) { say(text, text.startsWith('Held back')); await refresh(); return again(); }

// ------------------------------------------------------------ drawing

function render() {
  const app = $('app');
  const f = document.activeElement;
  const key = f && app.contains(f) ? [f.id, f.dataset.do, f.dataset.a].join('|') : null;
  const pos = f?.selectionStart;
  const typed = f?.closest?.('.find') && f.value;
  app.innerHTML = SCREENS[S.screen]();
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
  S.st = await engine.call('status');
  shown = JSON.stringify(S.st);
}

/** Where to be when the app opens, or after joining. */
function arrive() {
  const st = S.st;
  if (st.state === 'new') return go('invite');
  if (st.state === 'waiting') return go('waiting');
  if (st.returning) return go('newpc');
  if (!st.started && !st.folders.length) return go('welcome');
  return go('home');
}

/** Screens that move on by themselves. */
function follow() {
  const st = S.st;
  const s = S.screen;
  if (s === 'waiting' && st.state !== 'waiting') return arrive();
  // the list of what is at home may arrive a moment after joining
  if ((s === 'welcome' || s === 'start') && st.returning) return go('newpc');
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
const LIVE = new Set(['home', 'waiting', 'finding', 'scan', 'sending', 'getting']);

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

(async () => {
  await refresh();
  await arrive();
  poll();
})();
