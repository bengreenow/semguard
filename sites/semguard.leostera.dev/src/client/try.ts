import '@ui-sdk/web/resizable';
import '@ui-sdk/web/segmented-control';
import '@ui-sdk/web/dialog';
import '@ui-sdk/web/command';
import '@ui-sdk/web/collapsible';
import '@ui-sdk/web/toast';
import { createToaster } from '@ui-sdk/web';

import { loadSemguardWasm } from '../../public/wasi-vfs.js';
import { BUNDLE_FOR_LANG, PLAYGROUND_LANGUAGES, type PlaygroundExample, type PlaygroundLanguage } from '../../public/playground-examples.js';
import { highlightCode, highlightSnippet } from './highlight.ts';

interface Violation {
  rule: string;
  severity: 'error' | 'warning';
  summary: string;
  help?: string;
  file: string;
  line: number;
  bindings?: [string, string][];
}

interface CheckResult {
  ok: boolean;
  error?: string;
  elapsed_ms: number;
  rules_count: number;
  symbols: number;
  facts: number;
  violations: Violation[];
}

interface PackRule {
  name: string;
  severity: string;
  source: string;
}

interface PackInfo {
  name: string;
  summary: string;
  rules: PackRule[];
}

interface SemguardInstance {
  check(files: Record<string, string>): CheckResult;
  packs(): PackInfo[];
}

const byId = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

const loadBar = byId<HTMLDivElement>('load-bar');
const langSelect = byId<HTMLSelectElement>('lang-select');
const langIcon = byId<HTMLImageElement>('lang-icon');
const exampleSelect = byId<HTMLSelectElement>('example-select');
const filebar = byId<HTMLDivElement>('filebar');
const gutter = byId<HTMLDivElement>('gutter');
const highlightEl = byId<HTMLPreElement>('highlight');
const editor = byId<HTMLTextAreaElement>('editor');
const verdictEl = byId<HTMLDivElement>('verdict');
const statsEl = byId<HTMLDivElement>('stats');
const filterControl = byId<HTMLElement & { value?: string }>('filter-control');
const resultsEl = byId<HTMLDivElement>('results');
const shareBtn = byId<HTMLButtonElement>('share-btn');
const resetBtn = byId<HTMLButtonElement>('reset-btn');
const cmdDialog = byId<HTMLElement & { open: boolean }>('cmd-dialog');
const cmdRoot = byId<HTMLElement>('cmd-root');
const cmdList = byId<HTMLElement>('cmd-list');
const toastRegion = byId<HTMLElement & { toaster: unknown }>('toast-region');

const toast = createToaster();
toastRegion.toaster = toast;

const bundlePromises = new Map<string, Promise<SemguardInstance>>();
const packCatalog = new Map<string, PackInfo>();

const state = {
  langId: 'rust',
  exampleId: 'env-and-cycles',
  files: {} as Record<string, string>,
  activeFile: 'src/lib.rs',
  filter: 'all' as 'all' | 'error' | 'warning' | 'rules',
  lastResult: null as CheckResult | null,
  focusedLine: null as number | null,
};

let checkTimer: ReturnType<typeof setTimeout> | null = null;
let checkSeq = 0;

function getLang(id: string): PlaygroundLanguage {
  return PLAYGROUND_LANGUAGES.find((l) => l.id === id) ?? PLAYGROUND_LANGUAGES[0]!;
}

function getExample(lang: PlaygroundLanguage, id: string | null): PlaygroundExample {
  return lang.examples.find((e) => e.id === id) ?? lang.examples[0]!;
}

async function getBundle(langId: string): Promise<SemguardInstance> {
  const bundle = BUNDLE_FOR_LANG[langId] ?? 'core';
  if (!bundlePromises.has(bundle)) {
    loadBar.dataset.loading = 'true';
    const promise = (async () => {
      const resp = await fetch(`/wasm/${bundle}.wasm.gz`);
      if (!resp.ok) throw new Error(`HTTP ${resp.status} loading /wasm/${bundle}.wasm.gz`);
      const ds = new DecompressionStream('gzip');
      const raw = await new Response(resp.body!.pipeThrough(ds)).arrayBuffer();
      const sg = (await loadSemguardWasm(raw)) as SemguardInstance;
      if (packCatalog.size === 0) {
        for (const pack of sg.packs()) packCatalog.set(pack.name, pack);
      }
      return sg;
    })();
    bundlePromises.set(bundle, promise);
  }
  try {
    return await bundlePromises.get(bundle)!;
  } finally {
    delete loadBar.dataset.loading;
  }
}

function populateSelectors() {
  const groups = new Map<string, PlaygroundLanguage[]>();
  for (const lang of PLAYGROUND_LANGUAGES) {
    const arr = groups.get(lang.group) ?? [];
    arr.push(lang);
    groups.set(lang.group, arr);
  }
  langSelect.innerHTML = '';
  for (const [group, langs] of groups) {
    const og = document.createElement('optgroup');
    og.label = group;
    for (const l of langs) {
      const opt = document.createElement('option');
      opt.value = l.id;
      opt.textContent = l.name;
      og.appendChild(opt);
    }
    langSelect.appendChild(og);
  }
}

function populateCommandPalette() {
  const parts: string[] = [];

  parts.push(`<ui-command-group><ui-command-group-label>Actions</ui-command-group-label>
    <ui-command-item value="action:share"><span>Copy shareable link</span></ui-command-item>
    <ui-command-item value="action:new-rule"><span>New custom Datalog rule (.dl)</span></ui-command-item>
    <ui-command-item value="action:new-file"><span>New project file</span></ui-command-item>
    <ui-command-item value="action:reset"><span>Reset current example</span></ui-command-item>
  </ui-command-group>`);

  const groups = new Map<string, PlaygroundLanguage[]>();
  for (const lang of PLAYGROUND_LANGUAGES) {
    const arr = groups.get(lang.group) ?? [];
    arr.push(lang);
    groups.set(lang.group, arr);
  }

  for (const [group, langs] of groups) {
    parts.push(`<ui-command-separator></ui-command-separator><ui-command-group><ui-command-group-label>${group}</ui-command-group-label>`);
    for (const l of langs) {
      for (const ex of l.examples) {
        const val = `ex:${l.id}:${ex.id}`;
        const kw = `${l.name} ${l.id} ${ex.title} ${group}`;
        parts.push(
          `<ui-command-item value="${val}" keywords="${kw.replaceAll('"', '')}"><ui-command-item-icon><img src="/langs/${l.id}.svg" width="14" height="14" alt=""></ui-command-item-icon><span><strong>${l.name}</strong> <span class="cmd-sub">${ex.title}</span></span></ui-command-item>`,
        );
      }
    }
    parts.push(`</ui-command-group>`);
  }

  cmdList.innerHTML = parts.join('');
}

function populateExamples(lang: PlaygroundLanguage) {
  exampleSelect.innerHTML = '';
  for (const ex of lang.examples) {
    const opt = document.createElement('option');
    opt.value = ex.id;
    opt.textContent = ex.title;
    exampleSelect.appendChild(opt);
  }
}

function loadExample(langId: string, exampleId: string | null) {
  const lang = getLang(langId);
  const ex = getExample(lang, exampleId);
  state.langId = lang.id;
  state.exampleId = ex.id;
  state.files = { ...ex.files };
  state.activeFile = ex.entry in state.files ? ex.entry : Object.keys(state.files)[0]!;
  state.focusedLine = null;

  langSelect.value = lang.id;
  langIcon.src = `/langs/${lang.id}.svg`;
  langIcon.alt = lang.name;
  populateExamples(lang);
  exampleSelect.value = ex.id;

  syncEditor();
  renderFilebar();
  scheduleCheck(0);
}

function orderedFileNames(): string[] {
  const keys = Object.keys(state.files);
  const rank = (k: string) => {
    if (k.startsWith('.semguard/rules/')) return 2;
    if (k === 'semguard.toml') return 3;
    if (k === 'Cargo.toml' || k === 'package.json' || k === 'pyproject.toml' || k === 'go.mod') return 4;
    return 1;
  };
  return keys.sort((a, b) => rank(a) - rank(b) || a.localeCompare(b));
}

function fileCounts(): Map<string, { err: number; warn: number }> {
  const counts = new Map<string, { err: number; warn: number }>();
  for (const v of state.lastResult?.violations ?? []) {
    const cur = counts.get(v.file) ?? { err: 0, warn: 0 };
    if (v.severity === 'error') cur.err += 1;
    else cur.warn += 1;
    counts.set(v.file, cur);
  }
  return counts;
}

function sevByLineForActive(): Map<number, string> {
  const map = new Map<number, string>();
  for (const v of state.lastResult?.violations ?? []) {
    if (v.file !== state.activeFile || !v.line) continue;
    const prev = map.get(v.line);
    if (v.severity === 'error' || !prev) map.set(v.line, v.severity);
  }
  return map;
}

function renderFilebar() {
  const counts = fileCounts();
  const names = orderedFileNames();
  filebar.innerHTML = '';

  for (const name of names) {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'ftab' + (name === state.activeFile ? ' active' : '');
    btn.title = name;

    const isRule = name.startsWith('.semguard/rules/');
    if (isRule) {
      const tag = document.createElement('span');
      tag.className = 'ftab-kind';
      tag.textContent = 'dl';
      btn.appendChild(tag);
    }

    const label = document.createElement('span');
    label.textContent = isRule ? name.slice('.semguard/rules/'.length) : name;
    btn.appendChild(label);

    const c = counts.get(name);
    if (c && c.err > 0) {
      const b = document.createElement('span');
      b.className = 'fcount fcount-err';
      b.textContent = String(c.err);
      btn.appendChild(b);
    } else if (c && c.warn > 0) {
      const b = document.createElement('span');
      b.className = 'fcount fcount-warn';
      b.textContent = String(c.warn);
      btn.appendChild(b);
    }

    if (names.length > 1 && name !== 'semguard.toml') {
      const x = document.createElement('span');
      x.className = 'close-tab';
      x.textContent = '×';
      x.title = `Remove ${name}`;
      x.addEventListener('click', (ev) => {
        ev.stopPropagation();
        delete state.files[name];
        if (state.activeFile === name) {
          state.activeFile = orderedFileNames()[0]!;
          syncEditor();
        }
        renderFilebar();
        scheduleCheck(0);
      });
      btn.appendChild(x);
    }

    btn.addEventListener('click', () => {
      state.activeFile = name;
      state.focusedLine = null;
      syncEditor();
      renderFilebar();
    });
    filebar.appendChild(btn);
  }

  const addRule = document.createElement('button');
  addRule.type = 'button';
  addRule.className = 'add-btn';
  addRule.textContent = '+ .dl';
  addRule.title = 'Add custom Datalog rule';
  addRule.addEventListener('click', promptAddRule);
  filebar.appendChild(addRule);

  const addFile = document.createElement('button');
  addFile.type = 'button';
  addFile.className = 'add-btn';
  addFile.textContent = '+ file';
  addFile.title = 'Add project file';
  addFile.addEventListener('click', promptAddFile);
  filebar.appendChild(addFile);
}

function promptAddRule() {
  const raw = prompt('Rule name:', 'custom-rule');
  if (!raw) return;
  const clean = raw.trim().replace(/[^a-zA-Z0-9_-]/g, '-');
  if (!clean) return;
  const path = `.semguard/rules/${clean}.dl`;
  if (!(path in state.files)) {
    state.files[path] = `% Describe why this rule exists.\n%\n% Every answer with File and Line is reported as an error.\ndefined_at(S, File, Line), symbol(S, _, Name), matchesRegex(Name, "debug")\n`;
  }
  state.activeFile = path;
  syncEditor();
  renderFilebar();
  scheduleCheck(0);
}

function promptAddFile() {
  const raw = prompt('File path (e.g. src/helper.rs):', '');
  if (!raw) return;
  const clean = raw.trim().replace(/^\/+/, '');
  if (!clean) return;
  if (!(clean in state.files)) state.files[clean] = '';
  state.activeFile = clean;
  syncEditor();
  renderFilebar();
  scheduleCheck(0);
}

function renderCodeView() {
  const src = editor.value;
  const sevByLine = sevByLineForActive();
  const lines = src.split('\n').length;

  highlightEl.innerHTML = highlightCode(src, state.activeFile, state.langId, sevByLine, state.focusedLine) + '\n';

  const frag = document.createDocumentFragment();
  for (let i = 1; i <= lines; i++) {
    const div = document.createElement('div');
    const sev = sevByLine.get(i);
    div.className =
      'gline' +
      (sev === 'error' ? ' has-err' : sev === 'warning' ? ' has-warn' : '') +
      (state.focusedLine === i ? ' focused' : '');
    if (sev) {
      const dot = document.createElement('span');
      dot.className = 'gdot';
      div.appendChild(dot);
    }
    const num = document.createElement('span');
    num.textContent = String(i);
    div.appendChild(num);
    frag.appendChild(div);
  }
  gutter.innerHTML = '';
  gutter.appendChild(frag);
  syncScroll();
}

function syncScroll() {
  gutter.scrollTop = editor.scrollTop;
  highlightEl.scrollTop = editor.scrollTop;
  highlightEl.scrollLeft = editor.scrollLeft;
}

function syncEditor() {
  editor.value = state.files[state.activeFile] ?? '';
  renderCodeView();
}

function jumpTo(file: string, line: number) {
  if (file && file in state.files && file !== state.activeFile) {
    state.activeFile = file;
    editor.value = state.files[state.activeFile] ?? '';
    renderFilebar();
  }
  state.focusedLine = line || 1;
  renderCodeView();

  const text = editor.value;
  let offset = 0;
  let cur = 1;
  while (cur < state.focusedLine && offset < text.length) {
    const nl = text.indexOf('\n', offset);
    if (nl === -1) break;
    offset = nl + 1;
    cur++;
  }
  const endNl = text.indexOf('\n', offset);
  editor.focus();
  editor.setSelectionRange(offset, endNl === -1 ? text.length : endNl);
  const lineH = parseFloat(getComputedStyle(editor).lineHeight) || 20.8;
  editor.scrollTop = Math.max(0, (state.focusedLine - 6) * lineH);
  syncScroll();
}

function findRuleSource(ruleId: string): string | null {
  const slash = ruleId.indexOf('/');
  if (slash !== -1) {
    const pack = packCatalog.get(ruleId.slice(0, slash));
    const rname = ruleId.slice(slash + 1);
    const found = pack?.rules?.find((r) => r.name === rname);
    if (found) return found.source;
  }
  return state.files[`.semguard/rules/${ruleId}.dl`] ?? null;
}

function makeCollapsibleSource(title: string, source: string, help?: string, customizeName?: string): HTMLElement {
  const root = document.createElement('ui-collapsible');
  root.className = 'rule-disclosure';

  const trig = document.createElement('ui-collapsible-trigger');
  const btn = document.createElement('button');
  btn.type = 'button';
  btn.setAttribute('aria-expanded', 'false');
  btn.innerHTML = `<span class="chev" aria-hidden="true">▸</span><span>${title}</span>`;
  trig.appendChild(btn);

  const panel = document.createElement('ui-collapsible-panel');
  panel.setAttribute('hidden', '');

  const inner = document.createElement('div');
  inner.className = 'rule-disclosure-body';

  if (help) {
    const p = document.createElement('p');
    p.className = 'diag-help';
    p.textContent = help;
    inner.appendChild(p);
  }

  const pre = document.createElement('pre');
  pre.className = 'dl-code';
  pre.innerHTML = highlightSnippet(source.trim(), 'rule.dl', 'datalog');
  inner.appendChild(pre);

  if (customizeName) {
    const editBtn = document.createElement('button');
    editBtn.type = 'button';
    editBtn.className = 'mini-btn';
    editBtn.textContent = 'Fork into .semguard/rules/';
    editBtn.addEventListener('click', () => {
      const path = `.semguard/rules/${customizeName}.dl`;
      state.files[path] = source.trim() + '\n';
      state.activeFile = path;
      syncEditor();
      renderFilebar();
      scheduleCheck(0);
      toast(`Forked ${customizeName}.dl`, { description: 'Edit the Datalog rule live.' });
    });
    inner.appendChild(editBtn);
  }

  panel.appendChild(inner);
  root.append(trig, panel);
  return root;
}

function updateSegmentCounts(total: number, errCount: number, warnCount: number, rulesCount: number) {
  const setLabel = (val: string, text: string) => {
    const item = filterControl.querySelector(`ui-segmented-control-item[value="${val}"]`);
    if (item) item.textContent = text;
  };
  setLabel('all', `All ${total}`);
  setLabel('error', `Err ${errCount}`);
  setLabel('warning', `Warn ${warnCount}`);
  setLabel('rules', `Rules ${rulesCount}`);
}

function renderResults() {
  const res = state.lastResult;
  if (!res) return;

  if (!res.ok) {
    verdictEl.innerHTML = `<span class="vbadge vbadge-err">error</span>`;
    statsEl.textContent = `${res.elapsed_ms ?? 0}ms`;
    resultsEl.innerHTML = '';
    const banner = document.createElement('div');
    banner.className = 'err-banner';
    banner.textContent = res.error ?? 'Check failed';
    resultsEl.appendChild(banner);
    return;
  }

  const errors = res.violations.filter((v) => v.severity === 'error');
  const warnings = res.violations.filter((v) => v.severity === 'warning');
  const packRulesCount = packCatalog.get(state.langId)?.rules.length ?? res.rules_count;

  updateSegmentCounts(res.violations.length, errors.length, warnings.length, packRulesCount);

  if (res.violations.length === 0) {
    verdictEl.innerHTML = `<span class="vbadge vbadge-ok">✓ 0 issues</span>`;
  } else {
    const bits: string[] = [];
    if (errors.length) bits.push(`<span class="vbadge vbadge-err">${errors.length} err</span>`);
    if (warnings.length) bits.push(`<span class="vbadge vbadge-warn">${warnings.length} warn</span>`);
    verdictEl.innerHTML = bits.join('');
  }

  const timePart = res.elapsed_ms >= 0.5 ? `${Math.round(res.elapsed_ms)}ms · ` : '';
  statsEl.textContent = `${timePart}${res.rules_count} rules · ${res.facts} facts`;
  statsEl.title = `${res.elapsed_ms} ms · ${res.rules_count} rules · ${res.symbols} symbols · ${res.facts} facts`;

  resultsEl.innerHTML = '';

  if (state.filter === 'rules') {
    renderPackRules();
    return;
  }

  const visible = res.violations
    .filter((v) => state.filter === 'all' || v.severity === state.filter)
    .sort((a, b) => {
      if (a.severity !== b.severity) return a.severity === 'error' ? -1 : 1;
      if (a.file !== b.file) return a.file.localeCompare(b.file);
      return a.line - b.line;
    });

  if (visible.length === 0) {
    const empty = document.createElement('div');
    empty.className = 'empty-state' + (res.violations.length === 0 ? ' ok' : '');
    const h = document.createElement('strong');
    const p = document.createElement('p');
    if (res.violations.length === 0) {
      h.textContent = `0 violations across ${res.rules_count} rules`;
      p.textContent = `${res.symbols} symbols · ${res.facts} facts · ${res.elapsed_ms} ms`;
    } else {
      h.textContent = `No ${state.filter}s`;
      p.textContent = 'Switch filter to inspect other diagnostics.';
    }
    empty.append(h, p);
    resultsEl.appendChild(empty);
    return;
  }

  for (const v of visible) {
    const row = document.createElement('article');
    row.className = `diag ${v.severity}`;

    const top = document.createElement('div');
    top.className = 'diag-top';

    const left = document.createElement('div');
    left.className = 'diag-id';
    const dot = document.createElement('span');
    dot.className = `sdot sdot-${v.severity}`;
    const rname = document.createElement('span');
    rname.className = 'diag-rule';
    rname.textContent = v.rule;
    left.append(dot, rname);
    top.appendChild(left);

    if (v.file) {
      const loc = document.createElement('button');
      loc.type = 'button';
      loc.className = 'loc-btn';
      loc.textContent = v.line ? `${v.file}:${v.line}` : v.file;
      loc.addEventListener('click', () => jumpTo(v.file, v.line));
      top.appendChild(loc);
    }

    const msg = document.createElement('div');
    msg.className = 'diag-msg';
    msg.textContent = v.summary;
    row.append(top, msg);

    const useful = (v.bindings ?? []).filter(([k]) => k !== 'File' && k !== 'Line');
    if (useful.length > 0) {
      const bw = document.createElement('div');
      bw.className = 'diag-bindings';
      for (const [k, val] of useful.slice(0, 4)) {
        const chip = document.createElement('span');
        chip.className = 'bchip';
        chip.innerHTML = `<span class="bk">${k}</span>${escapeText(val)}`;
        bw.appendChild(chip);
      }
      row.appendChild(bw);
    }

    const ruleSource = findRuleSource(v.rule);
    if (ruleSource || v.help) {
      const forkName = v.rule.includes('/') ? v.rule.split('/')[1] : undefined;
      row.appendChild(
        makeCollapsibleSource(
          ruleSource ? 'Datalog rule' : 'Details',
          ruleSource ?? '',
          v.help,
          forkName,
        ),
      );
    }

    resultsEl.appendChild(row);
  }
}

function escapeText(s: string): string {
  return s.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');
}

function renderPackRules() {
  const pack = packCatalog.get(state.langId);
  if (!pack) return;
  for (const r of pack.rules) {
    const item = document.createElement('div');
    item.className = 'pack-rule-item';
    const header = `${pack.name}/${r.name}`;
    const coll = makeCollapsibleSource(header, r.source, undefined, r.name);
    const sev = document.createElement('span');
    sev.className = `rsev rsev-${r.severity === 'error' ? 'error' : 'warning'}`;
    sev.textContent = r.severity === 'error' ? 'err' : 'warn';
    coll.querySelector('button')?.appendChild(sev);
    item.appendChild(coll);
    resultsEl.appendChild(item);
  }
}

function scheduleCheck(delayMs = 45) {
  if (checkTimer) clearTimeout(checkTimer);
  checkTimer = setTimeout(runCheck, delayMs);
}

async function runCheck() {
  const seq = ++checkSeq;
  try {
    const sg = await getBundle(state.langId);
    if (seq !== checkSeq) return;
    const res = sg.check(state.files);
    if (seq !== checkSeq) return;
    state.lastResult = res;
    renderFilebar();
    renderCodeView();
    renderResults();
  } catch (err) {
    if (seq !== checkSeq) return;
    state.lastResult = {
      ok: false,
      error: String(err),
      elapsed_ms: 0,
      rules_count: 0,
      symbols: 0,
      facts: 0,
      violations: [],
    };
    renderResults();
  }
}

async function copyShareLink() {
  const payload = JSON.stringify({
    lang: state.langId,
    example: state.exampleId,
    active: state.activeFile,
    files: state.files,
  });
  const bytes = new TextEncoder().encode(payload);
  let bin = '';
  for (const b of bytes) bin += String.fromCharCode(b);
  const encoded = btoa(bin).replaceAll('+', '-').replaceAll('/', '_').replace(/=+$/, '');
  const url = `${location.origin}/try?lang=${encodeURIComponent(state.langId)}#s=${encoded}`;
  history.replaceState(null, '', url);
  try {
    await navigator.clipboard.writeText(url);
    toast('Share link copied', { description: `${Object.keys(state.files).length} files encoded in URL` });
  } catch {
    toast('Share URL ready', { description: 'Copy from the address bar' });
  }
}

function decodeSharedHash(hash: string): { lang: string; example?: string; active?: string; files: Record<string, string> } | null {
  if (!hash.startsWith('#s=')) return null;
  try {
    let b64 = hash.slice(3).replaceAll('-', '+').replaceAll('_', '/');
    while (b64.length % 4) b64 += '=';
    const bin = atob(b64);
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
    const text = new TextDecoder().decode(bytes);
    const parsed = JSON.parse(text);
    if (parsed && typeof parsed.lang === 'string' && parsed.files && typeof parsed.files === 'object') {
      return parsed;
    }
  } catch {
    // Support legacy base64 share links from earlier snapshots.
    try {
      const parsed = JSON.parse(decodeURIComponent(escape(atob(hash.slice(3)))));
      if (parsed && parsed.lang && parsed.files) return parsed;
    } catch {
      return null;
    }
  }
  return null;
}

// ── Wire events ───────────────────────────────────────────────────────────
langSelect.addEventListener('change', () => {
  loadExample(langSelect.value, null);
  history.replaceState(null, '', `?lang=${encodeURIComponent(state.langId)}`);
});

exampleSelect.addEventListener('change', () => {
  loadExample(state.langId, exampleSelect.value);
});

filterControl.addEventListener('valuechange', (ev) => {
  const val = (ev as CustomEvent<{ value: string }>).detail?.value;
  if (val === 'all' || val === 'error' || val === 'warning' || val === 'rules') {
    state.filter = val;
    renderResults();
  }
});

cmdRoot.addEventListener('action', (ev) => {
  const val = (ev as CustomEvent<{ value: string }>).detail?.value;
  cmdDialog.open = false;
  if (!val) return;
  if (val === 'action:share') {
    void copyShareLink();
  } else if (val === 'action:new-rule') {
    promptAddRule();
  } else if (val === 'action:new-file') {
    promptAddFile();
  } else if (val === 'action:reset') {
    loadExample(state.langId, state.exampleId);
  } else if (val.startsWith('ex:')) {
    const [, lId, exId] = val.split(':');
    if (lId) {
      loadExample(lId, exId ?? null);
      history.replaceState(null, '', `?lang=${encodeURIComponent(lId)}`);
    }
  }
});

editor.addEventListener('input', () => {
  state.files[state.activeFile] = editor.value;
  state.focusedLine = null;
  renderCodeView();
  scheduleCheck(45);
});

editor.addEventListener('scroll', syncScroll);

editor.addEventListener('keydown', (ev) => {
  if (ev.key === 'Tab') {
    ev.preventDefault();
    const s = editor.selectionStart;
    const e = editor.selectionEnd;
    editor.value = editor.value.slice(0, s) + '  ' + editor.value.slice(e);
    editor.selectionStart = editor.selectionEnd = s + 2;
    state.files[state.activeFile] = editor.value;
    renderCodeView();
    scheduleCheck(45);
  } else if ((ev.metaKey || ev.ctrlKey) && ev.key === 'Enter') {
    ev.preventDefault();
    scheduleCheck(0);
  }
});

resetBtn.addEventListener('click', () => {
  loadExample(state.langId, state.exampleId);
  toast('Example reset');
});

shareBtn.addEventListener('click', () => {
  void copyShareLink();
});

// ── Boot ──────────────────────────────────────────────────────────────────
populateSelectors();
populateCommandPalette();

const shared = decodeSharedHash(location.hash);
if (shared) {
  const lang = getLang(shared.lang);
  state.langId = lang.id;
  state.exampleId = shared.example ?? lang.examples[0]!.id;
  state.files = { ...shared.files };
  state.activeFile = shared.active && shared.active in state.files ? shared.active : Object.keys(state.files)[0]!;
  langSelect.value = lang.id;
  langIcon.src = `/langs/${lang.id}.svg`;
  langIcon.alt = lang.name;
  populateExamples(lang);
  exampleSelect.value = state.exampleId;
  syncEditor();
  renderFilebar();
  scheduleCheck(0);
} else {
  const params = new URLSearchParams(location.search);
  loadExample(params.get('lang') ?? 'rust', params.get('example'));
}
