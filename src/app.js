// AutoSort — by MaDi75
// Copyright (c) 2026 MaDi75. All rights reserved.
//
// Интерфейс: навигация, страницы, связь с движком на Rust.

'use strict';

const T = window.__TAURI__;
const invoke = T.core.invoke;
const listen = T.event.listen;

// ---------- Состояние ----------
const S = {
  page: 'home',
  status: null,
  cfg: null,       // сохранённые настройки
  draft: null,     // редактируемая копия
  dirty: false,
  recent: [],
  hist: { items: [], total: 0, query: '', folder: '', limit: 200 },
  stats: null,
  statsLoading: false,
  dupes: { roots: null, min: 1048576, running: false, progress: null, result: null, marked: new Set() },
  autostart: false,
  info: null,
  suggestions: [],
  tester: { name: '', verdict: null },
  // idle | checking | none | available | installing | error
  upd: { state: 'idle', version: '', notes: '', got: 0, total: 0, error: '' },
};

const PAGES = [
  { id: 'home', label: 'Главная', icon: '' },
  { id: 'rules', label: 'Правила', icon: '' },
  { id: 'folders', label: 'Папки', icon: '' },
  { id: 'history', label: 'История', icon: '' },
  { id: 'stats', label: 'Статистика', icon: '' },
  { id: 'dupes', label: 'Дубликаты', icon: '' },
  { id: 'settings', label: 'Настройки', icon: '' },
];

// ---------- Утилиты ----------
const $ = (s, r = document) => r.querySelector(s);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const I = (g) => `<i class="i">${g}</i>`;
const clone = (o) => JSON.parse(JSON.stringify(o));

function plural(n, one, few, many) {
  const a = Math.abs(n) % 100, b = a % 10;
  if (a > 10 && a < 20) return many;
  if (b > 1 && b < 5) return few;
  if (b === 1) return one;
  return many;
}
function fmtBytes(b) {
  if (!b) return '0 Б';
  const u = ['Б', 'КБ', 'МБ', 'ГБ', 'ТБ'];
  const i = Math.min(u.length - 1, Math.floor(Math.log(b) / Math.log(1024)));
  const v = b / Math.pow(1024, i);
  return `${v >= 100 || i === 0 ? Math.round(v) : v.toFixed(1).replace('.', ',')} ${u[i]}`;
}
const fmtNum = (n) => Number(n || 0).toLocaleString('ru-RU');
const fmtTime = (ms) => new Date(ms).toLocaleTimeString('ru-RU', { hour: '2-digit', minute: '2-digit' });
function fmtDay(ms) {
  const d = new Date(ms), t = new Date();
  const day0 = (x) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  const diff = Math.round((day0(t) - day0(d)) / 86400000);
  if (diff === 0) return 'Сегодня';
  if (diff === 1) return 'Вчера';
  return d.toLocaleDateString('ru-RU', { day: 'numeric', month: 'long', year: d.getFullYear() === t.getFullYear() ? undefined : 'numeric' });
}
const fmtDate = (ms) => new Date(ms).toLocaleDateString('ru-RU', { day: 'numeric', month: 'short', year: 'numeric' });
const baseName = (p) => String(p).replace(/[\\/]+$/, '').split(/[\\/]/).pop();
const dirName = (p) => String(p).replace(/[\\/][^\\/]*$/, '');

function catIcon(folder) {
  const f = String(folder).toLowerCase();
  const map = [
    [/парол/, ''], [/pdf/, ''], [/таблиц|excel/, ''], [/презент/, ''],
    [/word|документ|текст/, ''], [/картин|фото|изображ|скрин|снимк/, ''], [/видео|запис|фильм/, ''],
    [/музык|аудио|звук/, ''], [/архив/, ''], [/программ|установ/, ''],
    [/демк|minecraft|игр/, ''], [/3d|модел/, ''], [/торрент/, ''], [/веб|сайт/, ''],
    [/код|скрипт/, ''], [/шрифт/, ''],
  ];
  for (const [re, g] of map) if (re.test(f)) return g;
  return '';
}
const catLabel = (f) => (f === '__unsorted' ? 'Не разложено (корень)' : f === '__other' ? 'Другие папки' : f);
const catIconAny = (f) => (f === '__unsorted' ? '' : f === '__other' ? '' : catIcon(f));

function folderLabel(path) {
  const f = (S.cfg?.folders || []).find((x) => x.path.toLowerCase() === String(path).toLowerCase());
  return baseName(f ? f.path : path);
}

async function call(cmd, args) {
  try {
    return await invoke(cmd, args);
  } catch (e) {
    toast(String(e), 'error');
    throw e;
  }
}

function sw(key, checked, label) {
  return `<label class="switch"><input type="checkbox" data-key="${esc(key)}" ${checked ? 'checked' : ''}><span class="track"></span>${label !== undefined ? `<span class="lbl">${label}</span>` : ''}</label>`;
}
function check(key, checked) {
  return `<label class="check"><input type="checkbox" data-key="${esc(key)}" ${checked ? 'checked' : ''}><span class="box"></span></label>`;
}

// ---------- Уведомления, меню, диалоги, подсказки ----------
function toast(text, kind = 'info') {
  const icons = { info: '', error: '', success: '' };
  const el = document.createElement('div');
  el.className = `toast ${kind}`;
  el.innerHTML = `${I(icons[kind] || icons.info)}<div>${esc(text)}</div>`;
  $('#toasts').append(el);
  setTimeout(() => { el.classList.add('out'); setTimeout(() => el.remove(), 260); }, kind === 'error' ? 6000 : 3200);
}

let flyout = null;
function closeMenu() { flyout?.remove(); flyout = null; }
function openMenu(anchor, items) {
  closeMenu();
  flyout = document.createElement('div');
  flyout.className = 'flyout';
  flyout.innerHTML = items.map((it, i) => (it === '-' ? '<hr>' : `<button data-i="${i}">${I(it.icon || '')}<span>${esc(it.label)}</span></button>`)).join('');
  document.body.append(flyout);
  const r = anchor.getBoundingClientRect();
  const w = flyout.offsetWidth, h = flyout.offsetHeight;
  flyout.style.left = Math.max(8, Math.min(r.left, innerWidth - w - 8)) + 'px';
  flyout.style.top = (r.bottom + 4 + h > innerHeight ? r.top - h - 4 : r.bottom + 4) + 'px';
  flyout.addEventListener('click', (e) => {
    const b = e.target.closest('button[data-i]');
    if (!b) return;
    const it = items[+b.dataset.i];
    closeMenu();
    it.run();
  });
}
document.addEventListener('mousedown', (e) => { if (flyout && !flyout.contains(e.target)) closeMenu(); });
document.addEventListener('keydown', (e) => { if (e.key === 'Escape') closeMenu(); });

function confirmDialog({ title, text, ok = 'OK', cancel = 'Отмена', danger = false }) {
  return new Promise((resolve) => {
    const wrap = document.createElement('div');
    wrap.className = 'modal-wrap';
    wrap.innerHTML = `<div class="modal" role="dialog"><div class="m-body"><div class="m-title">${esc(title)}</div><div class="m-text">${esc(text)}</div></div>
      <div class="m-foot"><button class="btn accent ${danger ? 'danger' : ''}" data-r="1">${esc(ok)}</button><button class="btn" data-r="0">${esc(cancel)}</button></div></div>`;
    const done = (v) => { wrap.remove(); document.removeEventListener('keydown', key); resolve(v); };
    const key = (e) => { if (e.key === 'Escape') done(false); if (e.key === 'Enter') done(true); };
    wrap.addEventListener('click', (e) => { const b = e.target.closest('[data-r]'); if (b) done(b.dataset.r === '1'); });
    document.addEventListener('keydown', key);
    document.body.append(wrap);
    wrap.querySelector('[data-r="1"]').focus();
  });
}

const tip = $('#tip');
document.addEventListener('mouseover', (e) => {
  const el = e.target.closest('[data-tip]');
  if (!el) { tip.classList.remove('show'); return; }
  tip.innerHTML = el.dataset.tip;
  tip.classList.add('show');
});
document.addEventListener('mousemove', (e) => {
  if (!tip.classList.contains('show')) return;
  const w = tip.offsetWidth, h = tip.offsetHeight;
  let x = e.clientX + 14, y = e.clientY - h - 10;
  if (x + w > innerWidth - 8) x = e.clientX - w - 14;
  if (y < 8) y = e.clientY + 18;
  tip.style.left = x + 'px';
  tip.style.top = y + 'px';
});

// ---------- Тема ----------
function applyTheme(theme) {
  const root = document.documentElement;
  if (theme === 'light' || theme === 'dark') root.dataset.theme = theme;
  else delete root.dataset.theme;
  try { T.window.getCurrentWindow().setTheme(theme === 'system' ? null : theme); } catch (_) {}
}

// ---------- Навигация и отрисовка ----------
function renderNav() {
  $('#nav').innerHTML = PAGES.map((p) => `<button class="nav-item ${S.page === p.id ? 'active' : ''}" data-nav="${p.id}">${I(p.icon)}<span>${p.label}</span>${p.id === 'history' && S.status?.today ? `<span class="badge accent">${S.status.today}</span>` : ''}</button>`).join('');
}

function renderPill() {
  const st = S.status;
  if (!st) return;
  const [cls, text] = !st.enabled ? ['', 'Сортировка выключена'] : st.paused_until ? ['paused', `Пауза до ${fmtTime(st.paused_until)}`] : ['on', 'Сортировка работает'];
  $('#pill').innerHTML = `<i class="dot ${cls}"></i><span>${text}</span>`;
}

function go(page) {
  if (S.page === page) return;
  S.page = page;
  closeMenu();
  $('#scroll').scrollTop = 0;
  renderNav();
  render(true);
  if (page === 'history') loadHistory();
  if (page === 'stats' && !S.stats) loadStats();
  if (page === 'folders') loadSuggestions();
  if (page === 'home') loadRecent();
}

function render(animate = false) {
  const page = $('#page');
  // Сохраняем фокус и курсор, чтобы перерисовка не мешала печатать
  const a = document.activeElement;
  const fk = a?.dataset?.key;
  const sel = fk && 'selectionStart' in a ? [a.selectionStart, a.selectionEnd] : null;
  const html = VIEWS[S.page]();
  page.innerHTML = html;
  if (animate) { page.style.animation = 'none'; void page.offsetWidth; page.style.animation = ''; }
  else page.style.animation = 'none';
  if (fk) {
    const el = page.querySelector(`[data-key="${CSS.escape(fk)}"]`);
    if (el) { el.focus(); if (sel && el.setSelectionRange) try { el.setSelectionRange(sel[0], sel[1]); } catch (_) {} }
  }
  $('#savebar').classList.toggle('show', S.dirty);
}

function markDirty() {
  S.dirty = JSON.stringify(S.draft) !== JSON.stringify(S.cfg);
  $('#savebar').classList.toggle('show', S.dirty);
}

// ---------- Строка истории ----------
function historyRow(e, compact = false) {
  const from = baseName(dirName(e.from)) || 'папка';
  const actions = e.undone
    ? `<button class="btn subtle icon sm" data-action="resort" data-path="${esc(e.from)}" data-tip="Разрешить снова раскладывать этот файл">${I('')}</button>
       <button class="btn subtle icon sm" data-action="reveal" data-path="${esc(e.from)}" data-tip="Показать в проводнике">${I('')}</button>`
    : `<button class="btn subtle icon sm" data-action="reveal" data-path="${esc(e.to)}" data-tip="Показать в проводнике">${I('')}</button>
       <button class="btn subtle icon sm" data-action="undo" data-id="${e.id}" data-tip="Вернуть обратно в «${esc(from)}»">${I('')}</button>`;
  return `<div class="row ${e.undone ? 'undone' : ''}">
    <div class="row-icon ${e.undone ? 'muted' : ''}">${I(catIcon(e.folder))}</div>
    <div class="row-main">
      <div class="row-title selectable" title="${esc(e.name)}">${esc(e.name)}</div>
      <div class="row-sub">${esc(from)}${I('')}${esc(e.folder)}${e.size ? ` · ${fmtBytes(e.size)}` : ''}${e.undone ? ' · <span class="badge caution">возвращён</span>' : ''}</div>
    </div>
    <div class="row-actions">${actions}</div>
    <div class="row-meta">${compact && fmtDay(e.time) !== 'Сегодня' ? fmtDay(e.time).toLowerCase() + ', ' : ''}${fmtTime(e.time)}</div>
  </div>`;
}

// ---------- Страницы ----------
const VIEWS = {
  home() {
    const st = S.status || {};
    const state = !st.enabled ? 'off' : st.paused_until ? 'paused' : 'on';
    const title = { on: 'Сортировка работает', off: 'Сортировка выключена', paused: `Пауза до ${st.paused_until ? fmtTime(st.paused_until) : ''}` }[state];
    const sub = {
      on: `Слежу за ${st.folders} ${plural(st.folders, 'папкой', 'папками', 'папками')} · ${st.rules} ${plural(st.rules, 'правило', 'правила', 'правил')}`,
      off: 'Новые файлы останутся там, куда скачались',
      paused: 'Файлы, скачанные во время паузы, разложу после неё',
    }[state];
    const glyph = { on: '', off: '', paused: '' }[state];
    const err = st.last_error
      ? `<div class="infobar caution">${I('')}<div class="body"><b>Внимание</b>${esc(st.last_error)}</div><button class="btn subtle icon sm" data-action="clear-error" data-tip="Скрыть">${I('')}</button></div>`
      : '';
    const recent = S.recent.length
      ? `<div class="list">${S.recent.map((e) => historyRow(e, true)).join('')}</div>`
      : `<div class="card empty">${I('')}Пока ничего не перемещено.<br><span class="small">Скачайте файл — он окажется в нужной папке через пару секунд.</span></div>`;
    return `
      <h1>Главная</h1>
      ${updateBar()}
      ${err}
      <section class="card hero ${state}">
        <div class="hero-icon">${I(glyph)}</div>
        <div class="hero-text"><div class="hero-title">${title}</div><div class="hero-sub">${sub}</div></div>
        <div class="hero-actions">
          ${state === 'paused'
            ? `<button class="btn" data-action="resume">${I('')}Продолжить</button>`
            : `<button class="btn" data-action="pause-menu" ${state === 'off' ? 'disabled' : ''}>${I('')}Пауза${I('')}</button>`}
          <button class="btn" data-action="sort-now" ${state !== 'on' ? 'disabled' : ''}>${I('')}Разобрать</button>
          ${sw('enabled', st.enabled, st.enabled ? 'Вкл.' : 'Выкл.')}
        </div>
      </section>
      <div class="tiles">
        <div class="card tile"><div class="k">${I('')}Сегодня</div><div class="v">${fmtNum(st.today)}<small>${plural(st.today, 'файл', 'файла', 'файлов')}</small></div></div>
        <div class="card tile"><div class="k">${I('')}За 7 дней</div><div class="v">${fmtNum(st.week)}<small>${plural(st.week, 'файл', 'файла', 'файлов')}</small></div></div>
        <div class="card tile" data-nav="folders" style="cursor:default"><div class="k">${I('')}Папки</div><div class="v">${st.folders ?? 0}<small>под наблюдением</small></div></div>
        <div class="card tile" data-nav="rules" style="cursor:default"><div class="k">${I('')}Правила</div><div class="v">${st.rules ?? 0}<small>активно</small></div></div>
      </div>
      <h2>Последние перемещения<span class="spacer"></span>${S.recent.length ? `<button class="link" data-nav="history">Вся история</button>` : ''}</h2>
      ${recent}`;
  },

  rules() {
    const d = S.draft;
    if (!d) return '';
    // Конфликты: одно расширение в нескольких включённых категориях
    const owners = {};
    d.categories.filter((c) => c.enabled).forEach((c) => c.exts.forEach((e) => (owners[e] = (owners[e] || 0) + 1)));
    const conflicts = Object.keys(owners).filter((e) => owners[e] > 1);
    const v = S.tester.verdict;
    const verdict = !S.tester.name
      ? `<span class="faint">Введите имя файла, чтобы узнать, куда он попадёт</span>`
      : !v ? ''
      : v.kind === 'move'
        ? `<div class="row-icon" style="width:24px;height:24px;font-size:12px">${I(catIcon(v.folder))}</div><span class="move"><b>${esc(v.folder)}</b></span><span class="faint">· ${esc(v.reason)}</span>`
        : `${I('')}<span>${esc(v.reason)}</span>`;

    const rules = d.name_rules.map((r, i) => `
      <div class="card rule">
        <div class="order">
          <button class="btn subtle" data-action="rule-up" data-id="${r.id}" ${i === 0 ? 'disabled' : ''}>${I('')}</button>
          <button class="btn subtle" data-action="rule-down" data-id="${r.id}" ${i === d.name_rules.length - 1 ? 'disabled' : ''}>${I('')}</button>
        </div>
        ${chips(`rule:${r.id}`, r.patterns, 'маска…')}
        <span class="to">${I('')}</span>
        <input class="input folder-in" data-key="rule-folder:${r.id}" value="${esc(r.folder)}" placeholder="Папка">
        <button class="btn subtle icon" data-action="rule-hidden" data-id="${r.id}" data-tip="${r.hidden ? 'Папка будет скрытой' : 'Обычная папка'}" style="${r.hidden ? 'color:var(--accent)' : ''}">${I(r.hidden ? '' : '')}</button>
        ${sw(`rule-on:${r.id}`, r.enabled)}
        <button class="btn subtle icon" data-action="rule-del" data-id="${r.id}" data-tip="Удалить правило">${I('')}</button>
      </div>`).join('');

    const cats = d.categories.map((c) => `
      <div class="card cat ${c.enabled ? '' : 'disabled'}">
        <div class="cat-head">
          <div class="row-icon">${I(catIcon(c.folder))}</div>
          <input class="input" data-key="cat-folder:${c.id}" value="${esc(c.folder)}" placeholder="Название папки">
          ${sw(`cat-on:${c.id}`, c.enabled)}
          <button class="btn subtle icon sm" data-action="cat-menu" data-id="${c.id}">${I('')}</button>
        </div>
        ${chips(`cat:${c.id}`, c.exts, '+ расширение', (e) => owners[e] > 1 && c.enabled)}
      </div>`).join('');

    return `
      <h1>Правила</h1>
      <p class="lead">Сначала проверяются правила по имени (сверху вниз), потом — по расширению. Файлы без подходящего правила остаются на месте.</p>
      <section class="card">
        <div class="tester">
          <div class="search"><input class="input" data-key="tester" placeholder="Например: Отчёт за ноябрь.pdf" value="${esc(S.tester.name)}"><i class="i"></i></div>
        </div>
        <div class="verdict ${v?.kind || ''}">${verdict}</div>
      </section>

      <h2>По имени файла<span class="spacer"></span><button class="btn" data-action="rule-add">${I('')}Добавить правило</button></h2>
      ${d.name_rules.length ? `<div class="stack">${rules}</div>` : `<div class="card empty small">Правил по имени нет</div>`}
      <div class="hint">${I('')}<span>Маски: <b>*</b> — любые символы, <b>?</b> — один символ. Например, <b>РУП*</b> или <b>*счёт*.pdf</b>. Значок замка делает папку скрытой.</span></div>

      <h2>По расширению<span class="spacer"></span>
        <button class="btn subtle" data-action="reset-rules">${I('')}Стандартные</button>
        <button class="btn" data-action="cat-add">${I('')}Новая категория</button></h2>
      ${conflicts.length ? `<div class="infobar caution">${I('')}<div class="body"><b>Повторы</b>Расширения ${conflicts.map((e) => '.' + esc(e)).join(', ')} указаны в нескольких категориях — сработает первая по списку.</div></div>` : ''}
      <div class="cats">${cats}</div>
      <div class="hint">${I('')}<span>Вложенные папки пишутся через обратный слэш: <b>Документы\\Word</b>.</span></div>`;
  },

  folders() {
    const d = S.draft;
    if (!d) return '';
    const rows = d.folders.map((f) => `
      <div class="card setting">
        <div class="row-icon ${f.enabled ? '' : 'muted'}">${I('')}</div>
        <div class="body">
          <div class="title selectable">${esc(f.path)}</div>
          <div class="desc">Раскладывать ${f.target ? `в <b class="selectable">${esc(f.target)}</b>` : 'в подпапки этой же папки'}</div>
        </div>
        <div class="ctrl">
          <button class="btn subtle icon" data-action="open" data-path="${esc(f.path)}" data-tip="Открыть папку">${I('')}</button>
          <button class="btn" data-action="folder-target" data-id="${f.id}">${I('')}Куда класть…</button>
          ${f.target ? `<button class="btn subtle icon" data-action="folder-target-reset" data-id="${f.id}" data-tip="Класть в эту же папку">${I('')}</button>` : ''}
          ${sw(`folder-on:${f.id}`, f.enabled)}
          <button class="btn subtle icon" data-action="folder-del" data-id="${f.id}" data-tip="Перестать следить">${I('')}</button>
        </div>
      </div>`).join('');
    const sugg = S.suggestions.length
      ? `<div class="suggest"><span class="small muted" style="align-self:center">Быстро добавить:</span>${S.suggestions.map((s) => `<button class="btn sm" data-action="folder-add-path" data-path="${esc(s.path)}" data-tip="${esc(s.path)}">${I('')}${esc(s.label)}</button>`).join('')}</div>`
      : '';
    return `
      <h1>Папки<span class="spacer"></span><button class="btn accent" data-action="folder-add">${I('')}Добавить папку</button></h1>
      <p class="lead">AutoSort следит за файлами в корне этих папок. Вложенные папки не трогает.</p>
      ${d.folders.length ? `<div class="stack">${rows}</div>` : `<div class="card empty">${I('')}Нет папок под наблюдением</div>`}
      ${sugg}
      <div class="infobar info" style="margin-top:16px">${I('')}<div class="body">Будьте внимательны с Рабочим столом: всё, что подходит под правила, уедет в подпапки. Ярлыки не трогаются никогда.</div></div>`;
  },

  history() {
    const h = S.hist;
    const folders = [...new Set([...(S.cfg?.name_rules || []).map((r) => r.folder), ...(S.cfg?.categories || []).map((c) => c.folder)])].sort();
    let body = '';
    if (!h.items.length) {
      body = `<div class="card empty">${I('')}${h.query || h.folder ? 'Ничего не найдено' : 'История пуста'}</div>`;
    } else {
      let day = '';
      for (const e of h.items) {
        const d = fmtDay(e.time);
        if (d !== day) { body += `<div class="day-head">${d}</div>`; day = d; }
        body += historyRow(e);
      }
      body = `<div class="list">${body}</div>`;
      if (h.total > h.items.length) body += `<div style="text-align:center;margin-top:12px"><button class="btn" data-action="hist-more">Показать ещё (${fmtNum(h.total - h.items.length)})</button></div>`;
    }
    return `
      <h1>История<span class="spacer"></span><button class="btn subtle" data-action="hist-clear">${I('')}Очистить</button></h1>
      <div class="btn-row" style="margin-bottom:12px">
        <div class="search" style="flex:1"><input class="input" data-key="hist-q" placeholder="Поиск по имени файла" value="${esc(h.query)}"><i class="i"></i></div>
        <select class="input" data-key="hist-folder" style="width:220px">
          <option value="">Все категории</option>
          ${folders.map((f) => `<option value="${esc(f)}" ${h.folder === f ? 'selected' : ''}>${esc(f)}</option>`).join('')}
        </select>
      </div>
      <div class="small muted" style="margin:0 4px 4px">${h.total ? `Найдено ${fmtNum(h.total)} ${plural(h.total, 'запись', 'записи', 'записей')}` : ''}</div>
      ${body}`;
  },

  stats() {
    const head = `<h1>Статистика<span class="spacer"></span><button class="btn" data-action="stats-refresh" ${S.statsLoading ? 'disabled' : ''}>${I('')}Обновить</button></h1>`;
    if (!S.stats) {
      return head + `<div class="card"><div class="skeleton" style="height:22px;width:40%"></div><div class="skeleton" style="height:12px;margin-top:18px"></div></div>
        <div class="card" style="margin-top:8px">${'<div class="skeleton" style="height:28px;margin:6px 0"></div>'.repeat(6)}</div>`;
    }
    const st = S.stats;
    const roots = st.roots.map((r) => {
      const usedOther = Math.max(0, r.disk_total - r.disk_free - r.total_bytes);
      const pct = (x) => (r.disk_total ? (x / r.disk_total) * 100 : 0);
      const max = Math.max(1, ...r.buckets.map((b) => b.bytes));
      const bars = r.buckets.map((b) => `
        <div class="hbar" data-action="open" data-path="${esc(b.folder.startsWith('__') ? r.path : r.path + '\\' + b.folder)}"
             data-tip="<b>${esc(catLabel(b.folder))}</b>${fmtBytes(b.bytes)} · ${fmtNum(b.files)} ${plural(b.files, 'файл', 'файла', 'файлов')}<br>${r.total_bytes ? ((b.bytes / r.total_bytes) * 100).toFixed(1).replace('.', ',') : 0}% от папки">
          <div class="row-icon">${I(catIconAny(b.folder))}</div>
          <div class="nm">${esc(catLabel(b.folder))}</div>
          <div class="bar"><div style="width:${(b.bytes / max) * 100}%"></div></div>
          <div class="sz">${fmtBytes(b.bytes)}</div>
          <div class="ct">${fmtNum(b.files)}</div>
        </div>`).join('');
      const big = r.largest.slice(0, 12).map((f) => `
        <div class="row">
          <div class="row-icon">${I(catIcon(dirName(f.path).slice(r.path.length + 1) || f.name))}</div>
          <div class="row-main"><div class="row-title selectable">${esc(f.name)}</div><div class="row-sub">${esc(dirName(f.path))} · ${fmtDate(f.modified)}</div></div>
          <div class="row-actions">
            <button class="btn subtle icon sm" data-action="reveal" data-path="${esc(f.path)}" data-tip="Показать в проводнике">${I('')}</button>
            <button class="btn subtle icon sm" data-action="trash-one" data-path="${esc(f.path)}" data-tip="Удалить в корзину">${I('')}</button>
          </div>
          <div class="row-meta" style="min-width:70px;text-align:right">${fmtBytes(f.bytes)}</div>
        </div>`).join('');
      return `
        <section class="card">
          <div style="display:flex;align-items:flex-end;gap:24px;flex-wrap:wrap">
            <div style="flex:1;min-width:200px"><div class="small muted">${I('')} <span class="selectable">${esc(r.path)}</span></div>
              <div class="big-num">${fmtBytes(r.total_bytes)} <span class="small muted" style="font-weight:400">· ${fmtNum(r.total_files)} ${plural(r.total_files, 'файл', 'файла', 'файлов')}</span></div></div>
            <div style="text-align:right"><div class="small muted">Свободно на диске</div><div class="big-num">${fmtBytes(r.disk_free)} <span class="small muted" style="font-weight:400">из ${fmtBytes(r.disk_total)}</span></div></div>
          </div>
          <div class="disk">
            <div class="disk-bar" data-tip="<b>Диск ${esc(r.path.slice(0, 2))}</b>Эта папка: ${fmtBytes(r.total_bytes)}<br>Остальное: ${fmtBytes(usedOther)}<br>Свободно: ${fmtBytes(r.disk_free)}">
              <div class="s1" style="width:${pct(r.total_bytes)}%"></div><div class="s2" style="width:${pct(usedOther)}%"></div>
            </div>
            <div class="legend"><span><i style="background:var(--accent)"></i>Эта папка</span><span><i style="background:color-mix(in srgb,var(--text-3) 70%,transparent)"></i>Остальное на диске</span><span><i style="background:var(--track)"></i>Свободно</span></div>
          </div>
        </section>
        <h2>Чем занята папка</h2>
        <section class="card" style="padding:8px">${bars || '<div class="empty small">Пусто</div>'}</section>
        <h2>Самые большие файлы</h2>
        ${big ? `<div class="list">${big}</div>` : '<div class="card empty small">Файлов нет</div>'}`;
    }).join('');

    const days = st.days;
    const maxC = Math.max(1, ...days.map((d) => d.count));
    const nice = maxC <= 4 ? maxC : Math.ceil(maxC / 5) * 5;
    const total30 = days.reduce((a, d) => a + d.count, 0);
    const cols = days.map((d) => {
      const date = new Date(d.day + 'T12:00:00');
      const label = date.toLocaleDateString('ru-RU', { weekday: 'short', day: 'numeric', month: 'long' });
      return `<div class="c ${d.count ? '' : 'zero'}" data-tip="<b>${esc(label)}</b>${d.count} ${plural(d.count, 'файл', 'файла', 'файлов')}${d.bytes ? ' · ' + fmtBytes(d.bytes) : ''}"><div style="height:${(d.count / nice) * 100}%"></div></div>`;
    }).join('');
    const fmtX = (s) => new Date(s + 'T12:00:00').toLocaleDateString('ru-RU', { day: 'numeric', month: 'short' });
    const top = st.by_folder.slice(0, 6);
    const topMax = Math.max(1, ...top.map((b) => b.files));
    const activity = `
      <div class="grid2" style="margin-top:8px">
        <section class="card">
          <div class="small muted">Разложено за 30 дней</div>
          <div class="big-num">${fmtNum(total30)} <span class="small muted" style="font-weight:400">${plural(total30, 'файл', 'файла', 'файлов')}</span></div>
          <div class="cols" style="margin-top:12px">
            <div class="gridline" style="top:8px"><span>${nice}</span></div>
            <div class="gridline" style="top:calc(8px + (100% - 8px) / 2)"><span>${nice / 2 % 1 ? '' : nice / 2}</span></div>
            ${cols}
          </div>
          <div class="cols-x"><span>${fmtX(days[0].day)}</span><span>${fmtX(days[14].day)}</span><span>сегодня</span></div>
        </section>
        <section class="card">
          <div class="small muted">Что вы скачиваете чаще всего</div>
          <div class="hbars" style="margin-top:8px">
            ${top.length ? top.map((b) => `
              <div class="hbar" style="grid-template-columns:28px minmax(90px,150px) 1fr 48px" data-tip="<b>${esc(b.folder)}</b>${fmtNum(b.files)} ${plural(b.files, 'файл', 'файла', 'файлов')}${b.bytes ? ' · ' + fmtBytes(b.bytes) : ''}">
                <div class="row-icon">${I(catIcon(b.folder))}</div><div class="nm">${esc(b.folder)}</div>
                <div class="bar"><div style="width:${(b.files / topMax) * 100}%"></div></div><div class="sz">${fmtNum(b.files)}</div>
              </div>`).join('') : '<div class="empty small">Пока нет данных</div>'}
          </div>
        </section>
      </div>`;
    return head + (roots || '<div class="card empty">Нет папок под наблюдением</div>') + '<h2>Активность</h2>' + activity;
  },

  dupes() {
    const D = S.dupes;
    if (!D.roots) D.roots = defaultDupeRoots();
    const p = D.progress;
    const progress = D.running
      ? `<div class="small muted" style="margin-top:14px">${esc(p?.phase || 'Подготовка')}${p?.total ? ` · ${fmtNum(p.done)} из ${fmtNum(p.total)}` : p?.done ? ` · ${fmtNum(p.done)} ${plural(p.done, 'файл', 'файла', 'файлов')}` : ''}</div>
         <div class="progress ${p?.total ? '' : 'indet'}"><div style="width:${p?.total ? (p.done / p.total) * 100 : 0}%"></div></div>`
      : '';
    const settings = `
      <section class="card">
        <div class="small muted" style="margin-bottom:8px">Где искать</div>
        <div class="chips">
          ${D.roots.map((r) => `<span class="chip" title="${esc(r)}">${I('')}&nbsp;${esc(baseName(r))}<button data-action="dupe-root-del" data-path="${esc(r)}" ${D.running ? 'disabled' : ''}></button></span>`).join('')}
          <button class="btn sm" data-action="dupe-root-add" ${D.running ? 'disabled' : ''}>${I('')}Папка</button>
        </div>
        <div class="btn-row" style="margin-top:14px">
          <span class="muted">Не меньше</span>
          <select class="input" data-key="dupe-min" ${D.running ? 'disabled' : ''}>
            ${[[1, 'любого размера'], [102400, '100 КБ'], [1048576, '1 МБ'], [10485760, '10 МБ'], [104857600, '100 МБ']].map(([v, l]) => `<option value="${v}" ${D.min === v ? 'selected' : ''}>${l}</option>`).join('')}
          </select>
          <span class="spacer" style="flex:1"></span>
          ${D.running
            ? `<button class="btn" data-action="dupe-cancel">${I('')}Остановить</button>`
            : `<button class="btn accent" data-action="dupe-scan" ${D.roots.length ? '' : 'disabled'}>${I('')}Найти дубликаты</button>`}
        </div>
        ${progress}
      </section>`;
    let results = '';
    const R = D.result;
    if (R && !D.running) {
      if (R.cancelled) results = `<div class="infobar info" style="margin-top:16px">${I('')}<div class="body">Поиск остановлен.</div></div>`;
      else if (!R.groups.length) results = `<div class="card empty" style="margin-top:16px">${I('')}Дубликатов нет — проверено ${fmtNum(R.scanned)} ${plural(R.scanned, 'файл', 'файла', 'файлов')}.</div>`;
      else {
        const markedBytes = R.groups.reduce((a, g) => a + g.files.filter((f) => D.marked.has(f.path)).length * g.size, 0);
        const wasted = R.groups.reduce((a, g) => a + (g.files.length - 1) * g.size, 0);
        results = `
          <h2>Найдено ${R.groups.length} ${plural(R.groups.length, 'группа', 'группы', 'групп')} · можно освободить ${fmtBytes(wasted)}</h2>
          <div class="btn-row" style="margin-bottom:10px">
            <button class="btn" data-action="dupe-mark-old">${I('')}Оставить самые старые</button>
            <button class="btn" data-action="dupe-mark-new">${I('')}Оставить самые новые</button>
            <button class="btn subtle" data-action="dupe-mark-none">Снять отметки</button>
            <span style="flex:1"></span>
            ${D.marked.size
              ? `<button class="btn" data-action="dupe-delete" style="background:var(--danger);color:#fff;border-color:transparent">${I('')}В корзину: ${D.marked.size} (${fmtBytes(markedBytes)})</button>`
              : `<span class="small muted">Отметьте лишние копии</span>`}
          </div>
          <div class="stack">${R.groups.slice(0, 300).map((g, gi) => `
            <section class="card group">
              <div class="group-head">
                <div class="row-icon">${I(catIcon(dirName(g.files[0].path)))}</div>
                <div class="title">${esc(g.files[0].name)}</div>
                <span class="badge">${g.files.length} × ${fmtBytes(g.size)}</span>
              </div>
              ${g.files.map((f) => `
                <div class="dup ${D.marked.has(f.path) ? 'marked' : ''}">
                  ${check(`dupe:${f.path}`, D.marked.has(f.path))}
                  <div class="row-main"><div class="row-title selectable">${esc(f.name)}</div><div class="row-sub selectable">${esc(dirName(f.path))}</div></div>
                  <div class="row-meta">${fmtDate(f.modified)} ${fmtTime(f.modified)}</div>
                  <button class="btn subtle icon sm" data-action="reveal" data-path="${esc(f.path)}" data-tip="Показать в проводнике">${I('')}</button>
                </div>`).join('')}
            </section>`).join('')}</div>
          ${R.groups.length > 300 ? `<div class="hint">${I('')}Показаны первые 300 групп (самые «тяжёлые»).</div>` : ''}`;
      }
    }
    return `<h1>Дубликаты</h1>
      <p class="lead">Ищу одинаковые по содержимому файлы — даже с разными именами. Удаление идёт в корзину, так что всегда можно передумать.</p>
      ${settings}${results}`;
  },

  settings() {
    const d = S.draft;
    if (!d) return '';
    const theme = S.cfg.theme;
    return `
      <h1>Настройки</h1>
      <h2 style="margin-top:0">Внешний вид</h2>
      <div class="stack">
        <div class="card setting">${I('')}<div class="body"><div class="title">Тема</div><div class="desc">Системная подстраивается под Windows</div></div>
          <div class="ctrl"><div class="seg">${[['system', 'Системная'], ['light', 'Светлая'], ['dark', 'Тёмная']].map(([k, l]) => `<button class="${theme === k ? 'on' : ''}" data-action="theme" data-v="${k}">${l}</button>`).join('')}</div></div></div>
      </div>

      <h2>Запуск</h2>
      <div class="stack">
        <div class="card setting">${I('')}<div class="body"><div class="title">Запускать вместе с Windows</div><div class="desc">AutoSort будет тихо работать в трее с момента входа</div></div>
          <div class="ctrl">${sw('autostart', S.autostart, S.autostart ? 'Вкл.' : 'Выкл.')}</div></div>
        <div class="card setting">${I('')}<div class="body"><div class="title">Открывать свёрнутым в трей</div><div class="desc">Окно не будет появляться при запуске</div></div>
          <div class="ctrl">${sw('start-min', S.cfg.start_minimized, S.cfg.start_minimized ? 'Вкл.' : 'Выкл.')}</div></div>
      </div>

      <h2>Сортировка</h2>
      <div class="stack">
        <div class="card setting">${I('')}<div class="body"><div class="title">Ожидание после загрузки</div><div class="desc">Сколько секунд размер файла не должен меняться, прежде чем его переместить</div></div>
          <div class="ctrl"><input class="input num" type="number" min="1" max="120" data-key="settle" value="${d.settle_secs}"><span class="muted">сек</span></div></div>
        <div class="card setting">${I('')}<div class="body"><div class="title">Полная проверка папок</div><div class="desc">Подстраховка на случай, если Windows не сообщила о новом файле</div></div>
          <div class="ctrl"><span class="muted">каждые</span><input class="input num" type="number" min="10" max="3600" data-key="sweep" value="${d.sweep_secs}"><span class="muted">сек</span></div></div>
        <div class="card setting" style="align-items:flex-start">${I('')}<div class="body"><div class="title">Недокачанные файлы</div><div class="desc" style="margin-bottom:8px">Файлы с такими расширениями не трогаются — браузер ещё качает</div>${chips('temp', d.temp_exts, '+ расширение')}</div></div>
        <div class="card setting" style="align-items:flex-start">${I('')}<div class="body"><div class="title">Исключения</div><div class="desc" style="margin-bottom:8px">Файлы, подходящие под эти маски, никогда не перемещаются (например, <b>важное*</b>)</div>${chips('ignore', d.ignore, '+ маска')}</div></div>
      </div>

      <h2>Данные</h2>
      <div class="stack">
        <div class="card setting">${I('')}<div class="body"><div class="title">Папка программы</div><div class="desc selectable">${esc(S.info?.dataDir || '')} — настройки, история, журнал</div></div>
          <div class="ctrl"><button class="btn" data-action="open-data">Открыть</button></div></div>
      </div>

      <h2>Обновления</h2>
      <div class="stack">
        ${updateCard()}
        <div class="card setting">${I('')}<div class="body"><div class="title">Проверять автоматически</div><div class="desc">При запуске и раз в 6 часов. Устанавливается только после вашего подтверждения</div></div>
          <div class="ctrl">${sw('check-upd', S.cfg.check_updates, S.cfg.check_updates ? 'Вкл.' : 'Выкл.')}</div></div>
      </div>

      <h2>О программе</h2>
      <section class="card about">
        <img src="icon.png" alt="">
        <div style="flex:1"><div class="name">AutoSort ${esc(S.info?.version || '')}</div><div class="muted small">Автоматическая сортировка загрузок</div></div>
        <div style="text-align:right"><div><b>by MaDi75</b></div><div class="small faint">© 2026 MaDi75. Все права защищены.</div></div>
      </section>`;
  },
};

function chips(key, list, placeholder, warn = () => false) {
  return `<div class="chips">${list.map((v) => `<span class="chip ${warn(v) ? 'warn' : ''}">${esc(v)}<button data-action="chip-del" data-chips="${esc(key)}" data-v="${esc(v)}" title="Убрать"></button></span>`).join('')}
    <input class="chip-in" data-key="chipin:${esc(key)}" data-chips="${esc(key)}" placeholder="${esc(placeholder)}"></div>`;
}

function chipList(key) {
  const d = S.draft;
  if (key === 'temp') return d.temp_exts;
  if (key === 'ignore') return d.ignore;
  const [kind, id] = key.split(':');
  if (kind === 'cat') return d.categories.find((c) => c.id === id)?.exts;
  if (kind === 'rule') return d.name_rules.find((r) => r.id === id)?.patterns;
  return null;
}
function addChips(key, raw) {
  const list = chipList(key);
  if (!list) return;
  const isExt = key === 'temp' || key.startsWith('cat:');
  const parts = (isExt ? raw.split(/[\s,;]+/) : raw.split(/[;,]+/)).map((s) => s.trim()).filter(Boolean);
  for (let p of parts) {
    if (isExt) p = p.replace(/^\*?\./, '').toLowerCase();
    if (p && !list.includes(p)) list.push(p);
  }
}

function defaultDupeRoots() {
  const seen = new Set();
  return (S.cfg?.folders || []).filter((f) => f.enabled).map((f) => f.target || f.path).filter((p) => !seen.has(p.toLowerCase()) && seen.add(p.toLowerCase()));
}

// ---------- Загрузка данных ----------
async function loadRecent() {
  const r = await invoke('history_list', { query: '', folder: '', limit: 8 });
  S.recent = r.items;
  if (S.page === 'home') render();
}
async function loadHistory() {
  const h = S.hist;
  const r = await invoke('history_list', { query: h.query, folder: h.folder, limit: h.limit });
  h.items = r.items;
  h.total = r.total;
  if (S.page === 'history') render();
}
async function loadStats() {
  S.statsLoading = true;
  if (S.page === 'stats') render();
  try { S.stats = await call('get_stats'); } finally { S.statsLoading = false; }
  if (S.page === 'stats') render();
}
async function loadSuggestions() {
  S.suggestions = await invoke('suggest_folders');
  // Не предлагаем то, что уже добавлено в черновик
  const have = new Set(S.draft.folders.map((f) => f.path.toLowerCase()));
  S.suggestions = S.suggestions.filter((s) => !have.has(s.path.toLowerCase()));
  if (S.page === 'folders') render();
}
let testTimer = 0;
function runTester() {
  clearTimeout(testTimer);
  testTimer = setTimeout(async () => {
    const name = S.tester.name.trim();
    S.tester.verdict = name ? await invoke('test_name', { name, cfg: S.draft }) : null;
    if (S.page === 'rules') render();
  }, 120);
}

async function pickFolder(title) {
  const r = await T.dialog.open({ directory: true, multiple: false, title });
  return typeof r === 'string' ? r : r?.path || null;
}

// ---------- Действия ----------
// ---------- Обновления ----------
function updateCard() {
  const u = S.upd;
  const ver = esc(S.info?.version || '');
  let icon = '', title = `Версия ${ver}`, desc = 'Новые версии приходят с GitHub', ctrl = '<button class="btn" data-action="upd-check">Проверить</button>', extra = '';
  if (u.state === 'checking') { desc = 'Проверяю…'; ctrl = '<button class="btn" disabled>Проверить</button>'; }
  if (u.state === 'none') { icon = ''; desc = 'Установлена последняя версия'; }
  if (u.state === 'error') { icon = ''; desc = esc(u.error); }
  if (u.state === 'available') {
    title = `Доступна версия ${esc(u.version)}`;
    desc = `Сейчас установлена ${ver}`;
    ctrl = '<button class="btn accent" data-action="upd-install">Обновить</button>';
    if (u.notes) extra = `<div class="upd-notes small">${esc(u.notes)}</div>`;
  }
  if (u.state === 'installing') {
    const pct = u.total ? Math.round((u.got / u.total) * 100) : 0;
    title = `Обновление до ${esc(u.version)}`;
    desc = u.total && u.got >= u.total ? 'Устанавливаю, программа перезапустится' : `Скачиваю… ${u.total ? pct + '%' : ''}`;
    ctrl = '';
    extra = `<div class="progress ${u.total ? '' : 'indet'}"><div style="width:${pct}%"></div></div>`;
  }
  return `<div class="card setting" style="align-items:flex-start">${I(icon)}<div class="body"><div class="title">${title}</div><div class="desc">${desc}</div>${extra}</div><div class="ctrl">${ctrl}</div></div>`;
}

function updateBar() {
  const u = S.upd;
  if (u.state !== 'available' && u.state !== 'installing') return '';
  const txt = u.state === 'installing' ? `Устанавливаю версию ${esc(u.version)}…` : `Вышла версия ${esc(u.version)}`;
  const btn = u.state === 'available' ? '<button class="btn accent sm" data-action="upd-install">Обновить</button><button class="btn subtle sm" data-action="upd-open">Подробнее</button>' : '';
  return `<div class="infobar accent">${I('')}<div class="body"><b>Обновление</b>${txt}</div>${btn}</div>`;
}

function rerenderUpdate() { if (S.page === 'settings' || S.page === 'home') render(); }

async function checkUpdate(manual) {
  if (S.upd.state === 'installing') return;
  S.upd = { ...S.upd, state: 'checking', error: '' };
  if (manual) rerenderUpdate();
  try {
    const info = await invoke('check_update');
    S.upd = info ? { ...S.upd, state: 'available', version: info.version, notes: info.notes } : { ...S.upd, state: 'none' };
  } catch (e) {
    S.upd = { ...S.upd, state: manual ? 'error' : 'idle', error: String(e) };
  }
  rerenderUpdate();
}

async function installUpdate() {
  S.upd = { ...S.upd, state: 'installing', got: 0, total: 0 };
  rerenderUpdate();
  try {
    await invoke('install_update');
  } catch (e) {
    S.upd = { ...S.upd, state: 'error', error: String(e) };
    toast(String(e), 'error');
    rerenderUpdate();
  }
}

const ACTIONS = {
  async 'pause-menu'(el) {
    const p = (m) => () => call('pause', { minutes: m });
    openMenu(el, [
      { label: 'На 15 минут', icon: '', run: p(15) },
      { label: 'На 1 час', icon: '', run: p(60) },
      { label: 'На 3 часа', icon: '', run: p(180) },
      { label: 'До завтра', icon: '', run: () => { const t = new Date(); t.setHours(24, 0, 0, 0); call('pause', { minutes: Math.ceil((t - Date.now()) / 60000) }); } },
    ]);
  },
  resume: () => call('pause', { minutes: 0 }),
  'sort-now': async () => { await call('sort_now'); toast('Проверяю папки…'); },
  'clear-error': () => call('clear_error'),
  async undo(el) {
    const e = await call('history_undo', { id: +el.dataset.id });
    toast(`«${e.name}» возвращён. Больше трогать его не буду.`, 'success');
    loadRecent(); if (S.page === 'history') loadHistory();
  },
  async resort(el) {
    await call('history_resort', { path: el.dataset.path });
    toast('Файл снова будет разложен по правилам');
  },
  reveal: (el) => invoke('reveal', { path: el.dataset.path }),
  open: (el) => invoke('open_path', { path: el.dataset.path }),
  'open-data': () => invoke('open_data_dir'),
  'upd-check': () => checkUpdate(true),
  'upd-install': () => installUpdate(),
  'upd-open': () => go('settings'),

  async save() {
    try {
      const saved = await call('save_config', { cfg: S.draft });
      S.cfg = saved; S.draft = clone(saved); S.dirty = false;
      toast('Изменения сохранены', 'success');
      S.dupes.roots = null;
      render();
    } catch (_) {}
  },
  discard() { S.draft = clone(S.cfg); S.dirty = false; render(); },

  // Правила
  'rule-add'() { S.draft.name_rules.push({ id: '', patterns: [], folder: '', enabled: true, hidden: false }); fixIds(); markDirty(); render(); focusLast('.rule .chip-in'); },
  'rule-del'(el) { S.draft.name_rules = S.draft.name_rules.filter((r) => r.id !== el.dataset.id); markDirty(); render(); },
  'rule-up'(el) { move(S.draft.name_rules, el.dataset.id, -1); },
  'rule-down'(el) { move(S.draft.name_rules, el.dataset.id, 1); },
  'rule-hidden'(el) { const r = S.draft.name_rules.find((x) => x.id === el.dataset.id); r.hidden = !r.hidden; markDirty(); render(); },
  'cat-add'() { S.draft.categories.push({ id: '', folder: 'Новая категория', exts: [], enabled: true, hidden: false }); fixIds(); markDirty(); render(); focusLast('.cat .cat-head .input', true); },
  'cat-menu'(el) {
    const id = el.dataset.id;
    const list = S.draft.categories;
    const i = list.findIndex((c) => c.id === id);
    const c = list[i];
    openMenu(el, [
      { label: 'Выше', icon: '', run: () => move(list, id, -1) },
      { label: 'Ниже', icon: '', run: () => move(list, id, 1) },
      { label: c.hidden ? 'Сделать папку обычной' : 'Сделать папку скрытой', icon: c.hidden ? '' : '', run: () => { c.hidden = !c.hidden; markDirty(); render(); } },
      '-',
      { label: 'Удалить категорию', icon: '', run: () => { S.draft.categories = list.filter((x) => x.id !== id); markDirty(); render(); } },
    ]);
  },
  async 'reset-rules'() {
    if (!(await confirmDialog({ title: 'Вернуть стандартные правила?', text: 'Категории и правила по имени заменятся стандартным набором. Папки и настройки не изменятся. Изменения можно будет отменить до сохранения.', ok: 'Вернуть' }))) return;
    const def = await invoke('default_config');
    S.draft.categories = def.categories; S.draft.name_rules = def.name_rules;
    markDirty(); render();
  },
  'chip-del'(el) {
    const list = chipList(el.dataset.chips);
    const i = list?.indexOf(el.dataset.v);
    if (i >= 0) list.splice(i, 1);
    markDirty(); render(); runTester();
  },

  // Папки
  async 'folder-add'() {
    const p = await pickFolder('Папка, за которой следить');
    if (p) addFolder(p);
  },
  'folder-add-path'(el) { addFolder(el.dataset.path); },
  'folder-del'(el) { S.draft.folders = S.draft.folders.filter((f) => f.id !== el.dataset.id); markDirty(); render(); loadSuggestions(); },
  async 'folder-target'(el) {
    const p = await pickFolder('Куда раскладывать файлы');
    if (!p) return;
    const f = S.draft.folders.find((x) => x.id === el.dataset.id);
    f.target = p.toLowerCase() === f.path.toLowerCase() ? '' : p;
    markDirty(); render();
  },
  'folder-target-reset'(el) { S.draft.folders.find((x) => x.id === el.dataset.id).target = ''; markDirty(); render(); },

  // История
  'hist-more'() { S.hist.limit += 300; loadHistory(); },
  async 'hist-clear'() {
    if (!(await confirmDialog({ title: 'Очистить историю?', text: 'Записи о перемещениях удалятся, отменить их станет нельзя. Сами файлы останутся на месте.', ok: 'Очистить', danger: true }))) return;
    await call('history_clear');
    loadHistory(); loadRecent();
  },

  // Статистика
  'stats-refresh': () => loadStats(),
  async 'trash-one'(el) {
    const path = el.dataset.path;
    if (!(await confirmDialog({ title: 'Удалить в корзину?', text: baseName(path), ok: 'Удалить', danger: true }))) return;
    await call('trash_files', { paths: [path] });
    toast('Файл в корзине', 'success');
    loadStats();
  },

  // Дубликаты
  async 'dupe-root-add'() {
    const p = await pickFolder('Где искать дубликаты');
    if (p && !S.dupes.roots.some((r) => r.toLowerCase() === p.toLowerCase())) { S.dupes.roots.push(p); render(); }
  },
  'dupe-root-del'(el) { S.dupes.roots = S.dupes.roots.filter((r) => r !== el.dataset.path); render(); },
  async 'dupe-scan'() {
    const D = S.dupes;
    D.running = true; D.progress = null; D.result = null; D.marked = new Set();
    render();
    try { D.result = await call('dupes_scan', { roots: D.roots, minSize: D.min }); } catch (_) {}
    D.running = false;
    render();
  },
  'dupe-cancel': () => invoke('dupes_cancel'),
  'dupe-mark-old'() { markDupes((g) => g.files.slice(1)); },
  'dupe-mark-new'() { markDupes((g) => g.files.slice(0, -1)); },
  'dupe-mark-none'() { S.dupes.marked = new Set(); render(); },
  async 'dupe-delete'() {
    const D = S.dupes;
    const paths = [...D.marked];
    // Защита: в каждой группе должен остаться хотя бы один файл
    const orphan = D.result.groups.find((g) => g.files.every((f) => D.marked.has(f.path)));
    if (orphan && !(await confirmDialog({ title: 'Удалить все копии?', text: `В группе «${orphan.files[0].name}» отмечены все файлы — не останется ни одного экземпляра.`, ok: 'Всё равно удалить', danger: true }))) return;
    if (!(await confirmDialog({ title: `Удалить ${paths.length} ${plural(paths.length, 'файл', 'файла', 'файлов')} в корзину?`, text: 'Их можно будет восстановить из корзины Windows.', ok: 'В корзину', danger: true }))) return;
    const n = await call('trash_files', { paths });
    D.result.groups = D.result.groups.map((g) => ({ ...g, files: g.files.filter((f) => !D.marked.has(f.path)) })).filter((g) => g.files.length > 1);
    D.marked = new Set();
    toast(`${n} ${plural(n, 'файл перемещён', 'файла перемещено', 'файлов перемещено')} в корзину`, 'success');
    render();
  },

  // Настройки
  async theme(el) {
    const theme = el.dataset.v;
    applyTheme(theme);
    await saveQuick({ theme });
  },
};

function markDupes(pick) {
  const m = new Set();
  S.dupes.result.groups.forEach((g) => pick(g).forEach((f) => m.add(f.path)));
  S.dupes.marked = m;
  render();
}

// Немедленное сохранение отдельной настройки, не трогая черновик
async function saveQuick(patch) {
  const saved = await call('save_config', { cfg: { ...S.cfg, ...patch } });
  S.cfg = saved;
  Object.assign(S.draft, patch);
  markDirty();
  render();
}

function fixIds() {
  // Новым элементам — временный id (сервер заменит при сохранении, если пусто)
  for (const arr of [S.draft.name_rules, S.draft.categories, S.draft.folders]) for (const x of arr) if (!x.id) x.id = 'n' + Math.random().toString(36).slice(2, 10);
}
function move(list, id, dir) {
  const i = list.findIndex((x) => x.id === id), j = i + dir;
  if (i < 0 || j < 0 || j >= list.length) return;
  [list[i], list[j]] = [list[j], list[i]];
  markDirty(); render();
}
function focusLast(sel, select = false) {
  const all = document.querySelectorAll(sel);
  const el = all[all.length - 1];
  if (el) { el.scrollIntoView({ block: 'center', behavior: 'smooth' }); el.focus(); if (select) el.select(); }
}
function addFolder(path) {
  if (S.draft.folders.some((f) => f.path.toLowerCase() === path.toLowerCase())) return toast('Эта папка уже в списке');
  S.draft.folders.push({ id: '', path, target: '', enabled: true });
  fixIds(); markDirty(); render(); loadSuggestions();
  toast('Папка добавлена — не забудьте сохранить');
}

// ---------- События интерфейса ----------
document.addEventListener('click', (e) => {
  const nav = e.target.closest('[data-nav]');
  if (nav) return go(nav.dataset.nav);
  const a = e.target.closest('[data-action]');
  if (a && !a.disabled && ACTIONS[a.dataset.action]) ACTIONS[a.dataset.action](a);
});

document.addEventListener('change', async (e) => {
  const el = e.target;
  const key = el.dataset.key || '';
  const [k, id] = [key.split(':')[0], key.slice(key.indexOf(':') + 1)];
  const d = S.draft;
  switch (k) {
    case 'enabled':
      await call('set_enabled', { on: el.checked });
      return;
    case 'autostart':
      try { S.autostart = await call('set_autostart', { on: el.checked }); } catch (_) {}
      render();
      return;
    case 'check-upd':
      await saveQuick({ check_updates: el.checked });
      render();
      return;
    case 'start-min':
      await saveQuick({ start_minimized: el.checked });
      return;
    case 'rule-on': d.name_rules.find((r) => r.id === id).enabled = el.checked; break;
    case 'cat-on': d.categories.find((c) => c.id === id).enabled = el.checked; break;
    case 'folder-on': d.folders.find((f) => f.id === id).enabled = el.checked; break;
    case 'settle': d.settle_secs = Math.max(1, Math.min(120, +el.value || 3)); break;
    case 'sweep': d.sweep_secs = Math.max(10, Math.min(3600, +el.value || 60)); break;
    case 'hist-folder': S.hist.folder = el.value; S.hist.limit = 200; loadHistory(); return;
    case 'dupe-min': S.dupes.min = +el.value; return;
    case 'dupe': {
      const path = key.slice(5);
      el.checked ? S.dupes.marked.add(path) : S.dupes.marked.delete(path);
      render();
      return;
    }
    case 'chipin':
      if (el.value.trim()) { addChips(el.dataset.chips, el.value); el.value = ''; markDirty(); render(); runTester(); }
      return;
    default: return;
  }
  markDirty(); render(); runTester();
});

let histTimer = 0;
document.addEventListener('input', (e) => {
  const el = e.target;
  const key = el.dataset.key || '';
  const id = key.slice(key.indexOf(':') + 1);
  if (key === 'tester') { S.tester.name = el.value; runTester(); return; }
  if (key === 'hist-q') { S.hist.query = el.value; S.hist.limit = 200; clearTimeout(histTimer); histTimer = setTimeout(loadHistory, 150); return; }
  if (key.startsWith('rule-folder:')) { S.draft.name_rules.find((r) => r.id === id).folder = el.value; markDirty(); runTester(); return; }
  if (key.startsWith('cat-folder:')) { S.draft.categories.find((c) => c.id === id).folder = el.value; markDirty(); runTester(); return; }
});

document.addEventListener('keydown', (e) => {
  const el = e.target;
  if (el.classList?.contains('chip-in')) {
    if ((e.key === 'Enter' || e.key === ',' || (e.key === ' ' && (el.dataset.chips === 'temp' || el.dataset.chips.startsWith('cat:')))) && el.value.trim()) {
      e.preventDefault();
      addChips(el.dataset.chips, el.value);
      el.value = '';
      markDirty(); render(); runTester();
    } else if (e.key === 'Backspace' && !el.value) {
      const list = chipList(el.dataset.chips);
      if (list?.length) { list.pop(); markDirty(); render(); runTester(); }
    }
  }
  if (e.ctrlKey && e.key.toLowerCase() === 's' && S.dirty) { e.preventDefault(); ACTIONS.save(); }
  if (e.ctrlKey && e.key.toLowerCase() === 'f' && S.page === 'history') { e.preventDefault(); $('[data-key="hist-q"]')?.focus(); }
});

// ---------- События движка ----------
listen('status', (ev) => {
  S.status = ev.payload;
  renderPill(); renderNav();
  if (S.page === 'home') render();
});
listen('moved', (ev) => {
  const e = ev.payload;
  S.recent = [e, ...S.recent].slice(0, 8);
  if (S.page === 'home') render();
  if (S.page === 'history' && !S.hist.query && (!S.hist.folder || S.hist.folder === e.folder)) loadHistory();
});
listen('update', (ev) => {
  if (S.upd.state === 'installing') return;
  S.upd = { ...S.upd, state: 'available', version: ev.payload.version, notes: ev.payload.notes };
  rerenderUpdate();
});
listen('update-progress', (ev) => {
  const [got, total] = ev.payload;
  S.upd = { ...S.upd, state: 'installing', got, total: total || 0 };
  if (S.page === 'settings') render();
});
listen('update-installing', () => { S.upd = { ...S.upd, state: 'installing', got: 0, total: 0 }; rerenderUpdate(); });
listen('update-checking', () => { S.upd = { ...S.upd, state: 'checking' }; rerenderUpdate(); });
listen('update-checked', (ev) => {
  const r = ev.payload;
  if (r && 'Err' in r) S.upd = { ...S.upd, state: 'error', error: r.Err };
  else if (r && r.Ok === false) S.upd = { ...S.upd, state: 'none' };
  rerenderUpdate();
});
listen('update-error', (ev) => { S.upd = { ...S.upd, state: 'error', error: String(ev.payload) }; toast(String(ev.payload), 'error'); rerenderUpdate(); });
listen('open-page', (ev) => go(ev.payload));
listen('dupes-progress', (ev) => {
  S.dupes.progress = ev.payload;
  if (S.page === 'dupes' && S.dupes.running) render();
});
listen('config', (ev) => {
  // Сохранено из другого места (например, тема) — черновик обновляем, только если он чистый
  S.cfg = ev.payload;
  if (!S.dirty) S.draft = clone(ev.payload);
});

// ---------- Старт ----------
(async function init() {
  const [status, cfg, info, autostart] = await Promise.all([
    invoke('get_status'), invoke('get_config'), invoke('app_info'), invoke('get_autostart'),
  ]);
  Object.assign(S, { status, cfg, draft: clone(cfg), info, autostart });
  applyTheme(cfg.theme);
  renderNav(); renderPill(); render(true);
  loadRecent();
  // Минутный тик — чтобы «Пауза до» и «Сегодня» не устаревали
  setInterval(async () => { S.status = await invoke('get_status'); renderPill(); if (S.page === 'home') render(); }, 60000);
})();
