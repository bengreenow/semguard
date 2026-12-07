import '@ui-sdk/web/resizable';
import '@ui-sdk/web/tree';
import '@ui-sdk/web/segmented-control';
import '@ui-sdk/web/dialog';
import '@ui-sdk/web/command';
import '@ui-sdk/web/collapsible';
import '@ui-sdk/web/toast';
import { createToaster } from '@ui-sdk/web';

import {
  BUNDLE_FOR_LANG,
  type PlaygroundExample,
  type PlaygroundLanguage,
} from '../../public/playground-examples.js';
import { playgroundLanguages as PLAYGROUND_LANGUAGES } from '../field-rules.ts';
import { CodeEditor } from './editor.ts';
import { preloadBundles } from './wasm-bundles.ts';
import { diagnosticLanguage, filterDiagnosticLanguages, toggleDiagnosticLanguage } from './diagnostic-filter.ts';
import { highlightSnippet } from './highlight.ts';
import {
  detectFileLang,
  fetchRepoWithPly,
  parseRepoInput,
  synthesizeConfig,
  type FetchedRepo,
  type RepoProgress,
} from './repo.ts';

interface Violation {
  rule: string;
  severity: 'error' | 'warning';
  summary: string;
  help?: string;
  note?: string;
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

type WorkerResponse =
  | { id: number; ok: true; data: unknown }
  | { id: number; ok: false; error: string };

interface TreeNode {
  path: string;
  name: string;
  children?: TreeNode[];
}

const byId = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

const loadBar = byId<HTMLDivElement>('load-bar');
const workspaceEl = byId<HTMLElement & { layout?: number[] }>('workspace');
const filesPanel = byId<HTMLElement>('files-panel');
const treeToggle = byId<HTMLButtonElement>('tree-toggle');
const treeHost = byId<HTMLDivElement>('tree-host');
const addRuleBtn = byId<HTMLButtonElement>('add-rule-btn');
const addFileBtn = byId<HTMLButtonElement>('add-file-btn');
const breadcrumbEl = byId<HTMLDivElement>('breadcrumb');
const editorHeadMeta = byId<HTMLDivElement>('editor-head-meta');
const cmHost = byId<HTMLDivElement>('cm-host');
const langSelect = byId<HTMLSelectElement>('lang-select');
const langIcon = byId<HTMLImageElement>('lang-icon');
const exampleSelect = byId<HTMLSelectElement>('example-select');
const verdictEl = byId<HTMLDivElement>('verdict');
const statsEl = byId<HTMLDivElement>('stats');
const filterControl = byId<HTMLElement & { value?: string }>('filter-control');
const resultsEl = byId<HTMLDivElement>('results');
const shareBtn = byId<HTMLButtonElement>('share-btn');
const resetBtn = byId<HTMLButtonElement>('reset-btn');
const cmdDialog = byId<HTMLElement & { open: boolean }>('cmd-dialog');
const cmdRoot = byId<HTMLElement>('cmd-root');
const cmdList = byId<HTMLElement>('cmd-list');
const repoDialog = byId<HTMLElement & { open: boolean }>('repo-dialog');
const repoForm = byId<HTMLFormElement>('repo-form');
const repoInput = byId<HTMLInputElement>('repo-input');
const repoFormErr = byId<HTMLParagraphElement>('repo-form-err');
const repoPill = byId<HTMLDivElement>('repo-pill');
const repoPillLink = byId<HTMLAnchorElement>('repo-pill-link');
const repoPillClose = byId<HTMLButtonElement>('repo-pill-close');
const repoBanner = byId<HTMLDivElement>('repo-banner');
const toastRegion = byId<HTMLElement & { toaster: unknown }>('toast-region');

const toast = createToaster();
toastRegion.toaster = toast;

const packCatalog = new Map<string, PackInfo>();
let packsLoaded = false;
let packsPromise: Promise<void> | null = null;

class WasmWorkerClient {
  private worker: Worker | null = null;
  private nextId = 1;
  private pending = new Map<number, { resolve: (v: unknown) => void; reject: (e: Error) => void }>();
  private busyCount = 0;

  private ensureWorker(): Worker {
    if (!this.worker) {
      const w = new Worker('/wasm-worker.bundle.js', { type: 'module' });
      w.onmessage = (ev: MessageEvent<WorkerResponse>) => {
        const msg = ev.data;
        const slot = this.pending.get(msg.id);
        if (!slot) return;
        this.pending.delete(msg.id);
        if (msg.ok) slot.resolve(msg.data);
        else slot.reject(new Error(msg.error));
      };
      w.onerror = (ev) => {
        this.rejectAll(new Error(ev.message || 'WASM worker crashed'));
        this.worker = null;
        prefetchStarted = false;
      };
      this.worker = w;
    }
    return this.worker;
  }

  private rejectAll(err: Error) {
    for (const slot of this.pending.values()) slot.reject(err);
    this.pending.clear();
    this.busyCount = 0;
    delete loadBar.dataset.loading;
  }

  private call<T>(payload: Record<string, unknown>, silent = false): Promise<T> {
    const w = this.ensureWorker();
    const id = this.nextId++;
    if (!silent) {
      this.busyCount += 1;
      loadBar.dataset.loading = 'true';
    }
    return new Promise<T>((resolve, reject) => {
      this.pending.set(id, {
        resolve: (v: unknown) => {
          if (!silent) {
            this.busyCount = Math.max(0, this.busyCount - 1);
            if (this.busyCount === 0) delete loadBar.dataset.loading;
          }
          resolve(v as T);
        },
        reject: (e: Error) => {
          if (!silent) {
            this.busyCount = Math.max(0, this.busyCount - 1);
            if (this.busyCount === 0) delete loadBar.dataset.loading;
          }
          reject(e);
        },
      });
      w.postMessage({ id, ...payload });
    });
  }

  load(bundle: string): Promise<boolean> {
    return this.call<boolean>({ type: 'load', bundle });
  }

  prefetch(bundle: string): Promise<boolean> {
    return this.call<boolean>({ type: 'prefetch', bundle }, true);
  }

  check(bundle: string, files: Record<string, string>): Promise<CheckResult> {
    return this.call<CheckResult>({ type: 'check', bundle, files });
  }

  packs(bundle: string): Promise<PackInfo[]> {
    return this.call<PackInfo[]>({ type: 'packs', bundle }, true);
  }

  /** Immediately cancel any running WASM check by terminating the worker. */
  terminateAndReset() {
    if (this.worker) {
      this.worker.terminate();
      this.worker = null;
    }
    prefetchStarted = false;
    this.rejectAll(new Error('Check cancelled'));
  }
}

const wasmClient = new WasmWorkerClient();

const DIAG_PAGE_SIZE = 100;
const TREE_LARGE_THRESHOLD = 250;

const state = {
  langId: 'rust',
  exampleId: 'order-cancellation',
  files: {} as Record<string, string>,
  activeFile: 'src/lib.rs',
  filter: 'all' as 'all' | 'error' | 'warning' | 'rules',
  lastResult: null as CheckResult | null,
  savedTreeWidth: 18,
  repo: null as FetchedRepo | null,
  repoOriginalFiles: null as Record<string, string> | null,
  diagLimit: DIAG_PAGE_SIZE,
  diagnosticLanguages: new Set<string>(),
  treeShowAll: false,
};

let checkTimer: ReturnType<typeof setTimeout> | null = null;
let checkSeq = 0;
let checkInFlight = false;
let checkPending = false;
let repoAbort: AbortController | null = null;

const editor = new CodeEditor(
  cmHost,
  (value) => {
    state.files[state.activeFile] = value;
    scheduleCheck(45);
  },
  () => scheduleCheck(0),
);

function getLang(id: string): PlaygroundLanguage {
  return PLAYGROUND_LANGUAGES.find((l) => l.id === id) ?? PLAYGROUND_LANGUAGES[0]!;
}

function getExample(lang: PlaygroundLanguage, id: string | null): PlaygroundExample {
  return lang.examples.find((e) => e.id === id) ?? lang.examples[0]!;
}

function escapeText(s: string): string {
  return s.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('"', '&quot;');
}

let prefetchStarted = false;

function startBackgroundPrefetch() {
  if (prefetchStarted) return;
  prefetchStarted = true;
  void preloadBundles(bundle => wasmClient.prefetch(bundle));
}

function ensurePacksInBackground(bundle: string) {
  if (!packsLoaded && !packsPromise) {
    packsPromise = wasmClient
      .packs(bundle)
      .then((packs) => {
        for (const pack of packs) packCatalog.set(pack.name, pack);
        packsLoaded = true;
        if (state.lastResult) renderResults();
      })
      .catch(() => {
        packsPromise = null;
      });
  }
  startBackgroundPrefetch();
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
    <ui-command-item value="action:open-repo"><span>Check a GitHub repository…</span></ui-command-item>
    <ui-command-item value="action:share"><span>Copy shareable link</span></ui-command-item>
    <ui-command-item value="action:toggle-tree"><span>Toggle file tree</span></ui-command-item>
    <ui-command-item value="action:new-rule"><span>New custom Datalog rule (.dl)</span></ui-command-item>
    <ui-command-item value="action:new-file"><span>New project file</span></ui-command-item>
    <ui-command-item value="action:reset"><span>Reset current workspace</span></ui-command-item>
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
        const kw = `${l.name} ${l.id} ${ex.title} ${group}`.replaceAll('"', '');
        parts.push(
          `<ui-command-item value="${val}" keywords="${kw}"><ui-command-item-icon><img src="/langs/${l.id}.svg" width="14" height="14" alt=""></ui-command-item-icon><span><strong>${escapeText(l.name)}</strong> <span class="cmd-sub">${escapeText(ex.title)}</span></span></ui-command-item>`,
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

function clearRepoMode() {
  if (repoAbort) {
    repoAbort.abort();
    repoAbort = null;
  }
  state.repo = null;
  state.repoOriginalFiles = null;
  state.diagnosticLanguages.clear();
  repoPill.hidden = true;
  repoBanner.hidden = true;
  repoBanner.innerHTML = '';
  exampleSelect.parentElement!.hidden = false;
}

function loadExample(langId: string, exampleId: string | null) {
  clearRepoMode();
  const lang = getLang(langId);
  const ex = getExample(lang, exampleId);
  state.langId = lang.id;
  state.exampleId = ex.id;
  state.files = { ...ex.files };
  state.activeFile = ex.entry in state.files ? ex.entry : Object.keys(state.files)[0]!;

  langSelect.value = lang.id;
  langIcon.src = `/langs/${lang.id}.svg`;
  langIcon.alt = lang.name;
  populateExamples(lang);
  exampleSelect.value = ex.id;

  openActiveFile();
  renderFileTree();
  scheduleCheck(0);
}

function openActiveFile() {
  const fileLang = state.repo ? (detectFileLang(state.activeFile) ?? state.langId) : state.langId;
  editor.openFile(state.activeFile, state.files[state.activeFile] ?? '', fileLang);
  if (state.lastResult) {
    editor.setViolations(state.lastResult.violations, state.activeFile);
  }
  renderEditorHeader();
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

function renderEditorHeader() {
  const segs = state.activeFile.split('/');
  breadcrumbEl.innerHTML = segs
    .map((s, i) =>
      i === segs.length - 1
        ? `<span class="crumb-file">${escapeText(s)}</span>`
        : `<span class="crumb-dir">${escapeText(s)}</span><span class="crumb-sep">/</span>`,
    )
    .join('');

  const c = fileCounts().get(state.activeFile);
  const bits: string[] = [];
  if (c && c.err > 0) bits.push(`<span class="fcount fcount-err">${c.err}</span>`);
  if (c && c.warn > 0) bits.push(`<span class="fcount fcount-warn">${c.warn}</span>`);
  editorHeadMeta.innerHTML = bits.join('');
}

function buildTree(paths: string[]): { nodes: TreeNode[]; dirs: string[] } {
  const root: TreeNode[] = [];
  const dirSet = new Set<string>();

  for (const raw of paths) {
    const parts = raw.split('/');
    let level = root;
    let prefix = '';
    for (let i = 0; i < parts.length; i++) {
      const part = parts[i]!;
      prefix = prefix ? `${prefix}/${part}` : part;
      const isDir = i < parts.length - 1;
      let node = level.find((n) => n.name === part && Boolean(n.children) === isDir);
      if (!node) {
        node = isDir ? { path: prefix, name: part, children: [] } : { path: prefix, name: part };
        level.push(node);
      }
      if (isDir) {
        dirSet.add(prefix);
        level = node.children!;
      }
    }
  }

  const sortNodes = (list: TreeNode[]) => {
    list.sort((a, b) => {
      const aDir = a.children ? 0 : 1;
      const bDir = b.children ? 0 : 1;
      if (aDir !== bDir) return aDir - bDir;
      return a.name.localeCompare(b.name);
    });
    for (const n of list) if (n.children) sortNodes(n.children);
  };
  sortNodes(root);
  return { nodes: root, dirs: [...dirSet] };
}

function ancestorDirsOf(path: string): string[] {
  const parts = path.split('/');
  const out: string[] = [];
  let prefix = '';
  for (let i = 0; i < parts.length - 1; i++) {
    prefix = prefix ? `${prefix}/${parts[i]}` : parts[i]!;
    out.push(prefix);
  }
  return out;
}

function selectTreePaths(allPaths: string[], counts: Map<string, { err: number; warn: number }>): { shown: string[]; truncated: boolean } {
  if (allPaths.length <= TREE_LARGE_THRESHOLD || state.treeShowAll) {
    return { shown: allPaths, truncated: false };
  }
  const priority: string[] = [];
  const seen = new Set<string>();
  const add = (p: string) => {
    if (!seen.has(p) && p in state.files) {
      seen.add(p);
      priority.push(p);
    }
  };
  add('semguard.toml');
  add(state.activeFile);
  for (const p of allPaths) {
    if (p.startsWith('.semguard/')) add(p);
  }
  const withIssues = [...counts.entries()]
    .sort((a, b) => (b[1].err - a[1].err) || (b[1].warn - a[1].warn) || a[0].localeCompare(b[0]))
    .map(([p]) => p);
  for (const p of withIssues) {
    if (priority.length >= TREE_LARGE_THRESHOLD) break;
    add(p);
  }
  for (const p of allPaths) {
    if (priority.length >= TREE_LARGE_THRESHOLD) break;
    add(p);
  }
  return { shown: priority, truncated: priority.length < allPaths.length };
}

function renderFileTree() {
  const counts = fileCounts();
  const allPaths = Object.keys(state.files);
  const { shown: paths, truncated } = selectTreePaths(allPaths, counts);
  const { nodes, dirs } = buildTree(paths);
  const canDelete = allPaths.length > 1;

  const renderNodes = (items: TreeNode[]): string =>
    items
      .map((item) => {
        if (item.children) {
          return `<ui-tree-item value="dir:${escapeText(item.path)}">
            <ui-tree-item-label>
              <ui-tree-item-indicator><span class="tchev" aria-hidden="true">▸</span></ui-tree-item-indicator>
              <span class="tname tdir">${escapeText(item.name)}</span>
            </ui-tree-item-label>
            <ui-tree-group>${renderNodes(item.children)}</ui-tree-group>
          </ui-tree-item>`;
        }
        const c = counts.get(item.path);
        const isRule = item.path.startsWith('.semguard/rules/');
        const badge = c?.err
          ? `<span class="fcount fcount-err">${c.err}</span>`
          : c?.warn
            ? `<span class="fcount fcount-warn">${c.warn}</span>`
            : '';
        const kind = isRule ? `<span class="tkind">dl</span>` : '';
        const del =
          canDelete && item.path !== 'semguard.toml'
            ? `<button type="button" class="tdel" data-del="${escapeText(item.path)}" title="Remove ${escapeText(item.path)}" aria-label="Remove ${escapeText(item.name)}">×</button>`
            : '';
        return `<ui-tree-item value="${escapeText(item.path)}">
          <ui-tree-item-label>
            <span class="tspacer" aria-hidden="true"></span>
            ${kind}
            <span class="tname">${escapeText(item.name)}</span>
            <span class="tmeta">${badge}${del}</span>
          </ui-tree-item-label>
        </ui-tree-item>`;
      })
      .join('');

  const expandedDirs = paths.length > 120 ? ancestorDirsOf(state.activeFile) : dirs;
  const expandedAttr = expandedDirs.map((d) => `dir:${d}`).join(',');
  const footer =
    truncated
      ? `<div class="tree-footer"><span>${paths.length.toLocaleString()} of ${allPaths.length.toLocaleString()} files</span><button type="button" class="mini-btn" id="tree-show-all">Show all</button></div>`
      : '';
  treeHost.innerHTML = `<ui-tree id="file-tree" aria-label="Project files" activation="automatic" default-expanded="${escapeText(expandedAttr)}" default-value="${escapeText(state.activeFile)}">${renderNodes(nodes)}</ui-tree>${footer}`;
  const showAllBtn = treeHost.querySelector<HTMLButtonElement>('#tree-show-all');
  showAllBtn?.addEventListener('click', () => {
    state.treeShowAll = true;
    renderFileTree();
  });

  const tree = treeHost.querySelector('ui-tree')!;
  const openSelected = (val: string | undefined) => {
    if (!val || val.startsWith('dir:') || !(val in state.files)) return;
    if (val === state.activeFile) return;
    state.activeFile = val;
    openActiveFile();
  };

  tree.addEventListener('valuechange', (ev) => {
    const val = (ev as CustomEvent<{ value: string }>).detail?.value;
    openSelected(val);
  });
  tree.addEventListener('action', (ev) => {
    const val = (ev as CustomEvent<{ value: string }>).detail?.value;
    openSelected(val);
  });

  treeHost.querySelectorAll<HTMLButtonElement>('.tdel').forEach((btn) => {
    btn.addEventListener('click', (ev) => {
      ev.stopPropagation();
      const target = btn.dataset.del;
      if (!target || !(target in state.files)) return;
      delete state.files[target];
      if (state.activeFile === target) {
        state.activeFile = Object.keys(state.files)[0]!;
        openActiveFile();
      }
      renderFileTree();
      scheduleCheck(0);
    });
  });
}

function toggleFileTree() {
  const layout = workspaceEl.layout ?? [18, 48, 34];
  const isCollapsed = filesPanel.hasAttribute('data-collapsed') || (layout[0] ?? 0) < 1;
  if (isCollapsed) {
    const w = Math.max(14, Math.min(30, state.savedTreeWidth));
    const ed = Math.max(28, (layout[1] ?? 50) - w);
    const res = Math.max(22, 100 - w - ed);
    workspaceEl.layout = [w, ed, res];
    treeToggle.setAttribute('aria-pressed', 'true');
  } else {
    state.savedTreeWidth = layout[0] ?? 18;
    const ed = (layout[1] ?? 48) + state.savedTreeWidth;
    const res = Math.max(22, 100 - ed);
    workspaceEl.layout = [0, ed, res];
    treeToggle.setAttribute('aria-pressed', 'false');
  }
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
  openActiveFile();
  renderFileTree();
  scheduleCheck(0);
}

function promptAddFile() {
  const raw = prompt('File path (e.g. src/helper.rs):', '');
  if (!raw) return;
  const clean = raw.trim().replace(/^\/+/, '');
  if (!clean) return;
  if (!(clean in state.files)) state.files[clean] = '';
  state.activeFile = clean;
  openActiveFile();
  renderFileTree();
  scheduleCheck(0);
}

function jumpTo(file: string, line: number) {
  if (file && file in state.files && file !== state.activeFile) {
    state.activeFile = file;
    openActiveFile();
    renderFileTree();
  }
  editor.jumpToLine(line || 1);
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
  btn.innerHTML = `<span class="chev" aria-hidden="true">▸</span><span>${escapeText(title)}</span>`;
  trig.appendChild(btn);

  const panel = document.createElement('ui-collapsible-panel');
  panel.setAttribute('hidden', '');

  let populated = false;
  const populate = () => {
    if (populated) return;
    populated = true;
    const inner = document.createElement('div');
    inner.className = 'rule-disclosure-body';

    if (help) {
      const p = document.createElement('p');
      p.className = 'diag-help';
      p.textContent = help;
      inner.appendChild(p);
    }

    if (source) {
      const pre = document.createElement('pre');
      pre.className = 'dl-code';
      pre.innerHTML = highlightSnippet(source.trim(), 'rule.dl', 'datalog');
      inner.appendChild(pre);
    }

    if (customizeName && source) {
      const editBtn = document.createElement('button');
      editBtn.type = 'button';
      editBtn.className = 'mini-btn';
      editBtn.textContent = 'Fork into .semguard/rules/';
      editBtn.addEventListener('click', () => {
        const path = `.semguard/rules/${customizeName}.dl`;
        state.files[path] = source.trim() + '\n';
        state.activeFile = path;
        openActiveFile();
        renderFileTree();
        scheduleCheck(0);
        toast(`Forked ${customizeName}.dl`, { description: 'Edit the Datalog rule live.' });
      });
      inner.appendChild(editBtn);
    }

    panel.appendChild(inner);
  };

  btn.addEventListener('click', populate, { once: true });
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
    statsEl.textContent = '';
    resultsEl.innerHTML = '';
    const banner = document.createElement('div');
    banner.className = 'err-banner';
    banner.textContent = res.error ?? 'Check failed';
    resultsEl.appendChild(banner);
    return;
  }

  renderLanguageFilters();
  const diagnostics = filterDiagnosticLanguages(res.violations, state.diagnosticLanguages);
  const errors = res.violations.filter((v) => v.severity === 'error');
  const warnings = res.violations.filter((v) => v.severity === 'warning');
  const activePacks = state.repo
    ? [...new Set(['structure', ...state.repo.detectedLanguages])]
    : [state.langId];
  const packRulesCount =
    activePacks.reduce((acc, p) => acc + (packCatalog.get(p)?.rules.length ?? 0), 0) || res.rules_count;

  updateSegmentCounts(diagnostics.length, diagnostics.filter(v => v.severity === 'error').length,
    diagnostics.filter(v => v.severity === 'warning').length, packRulesCount);

  if (res.violations.length === 0) {
    verdictEl.innerHTML = `<span class="vbadge vbadge-ok">✓ 0 issues</span>`;
  } else {
    const bits: string[] = [];
    if (errors.length) bits.push(`<span class="vbadge vbadge-err">${errors.length} err</span>`);
    if (warnings.length) bits.push(`<span class="vbadge vbadge-warn">${warnings.length} warn</span>`);
    verdictEl.innerHTML = bits.join('');
  }

  const timePart = res.elapsed_ms >= 0.5 ? `${Math.round(res.elapsed_ms)}ms · ` : '';
  const filteredCount = state.diagnosticLanguages.size ? `${diagnostics.length}/${res.violations.length} diagnostics · ` : '';
  statsEl.textContent = `${filteredCount}${timePart}${res.rules_count} rules · ${res.facts} facts`;
  statsEl.title = `${res.elapsed_ms} ms · ${res.rules_count} rules · ${res.symbols} symbols · ${res.facts} facts`;

  resultsEl.innerHTML = '';

  if (state.filter === 'rules') {
    renderPackRules();
    return;
  }

  const visible = diagnostics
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
      p.textContent = `${res.symbols} symbols · ${res.facts} facts`;
    } else {
      const kind = state.filter === 'all' ? 'diagnostics' : `${state.filter}s`;
      h.textContent = `No ${kind}${state.diagnosticLanguages.size ? ' for selected languages' : ''}`;
      p.textContent = state.diagnosticLanguages.size
        ? 'Choose All languages or another severity to inspect hidden diagnostics.'
        : 'Switch filter to inspect other diagnostics.';
    }
    empty.append(h, p);
    resultsEl.appendChild(empty);
    return;
  }

  const page = visible.slice(0, state.diagLimit);
  for (const v of page) {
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

    if (v.note) {
      const note = document.createElement('div');
      note.className = 'diag-note';
      note.textContent = v.note;
      row.appendChild(note);
    }

    const useful = (v.bindings ?? []).filter(([k]) => k !== 'File' && k !== 'Line');
    if (useful.length > 0) {
      const bw = document.createElement('div');
      bw.className = 'diag-bindings';
      for (const [k, val] of useful.slice(0, 4)) {
        const chip = document.createElement('span');
        chip.className = 'bchip';
        chip.innerHTML = `<span class="bk">${escapeText(k)}</span>${escapeText(val)}`;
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

  if (visible.length > page.length) {
    const moreWrap = document.createElement('div');
    moreWrap.className = 'diag-more';
    const moreBtn = document.createElement('button');
    moreBtn.type = 'button';
    moreBtn.className = 'mini-btn';
    const remaining = visible.length - page.length;
    moreBtn.textContent = `Show ${Math.min(DIAG_PAGE_SIZE, remaining)} more (${page.length.toLocaleString()} of ${visible.length.toLocaleString()})`;
    moreBtn.addEventListener('click', () => {
      state.diagLimit += DIAG_PAGE_SIZE;
      renderResults();
    });
    moreWrap.appendChild(moreBtn);
    resultsEl.appendChild(moreWrap);
  }
}

function renderPackRules() {
  const packNames = state.repo
    ? [...new Set(['structure', ...state.repo.detectedLanguages])]
    : [state.langId];
  for (const name of packNames) {
    const pack = packCatalog.get(name);
    if (!pack) continue;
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
}

function bundlesForCurrentWorkspace(): string[] {
  if (!state.repo) {
    return [BUNDLE_FOR_LANG[state.langId] ?? 'core'];
  }
  const seen: string[] = [];
  for (const lang of state.repo.detectedLanguages) {
    const b = BUNDLE_FOR_LANG[lang] ?? 'core';
    if (!seen.includes(b)) seen.push(b);
    if (seen.length >= 3) break;
  }
  return seen.length > 0 ? seen : ['core'];
}

function filesForBundle(bundle: string, includeStructure: boolean): Record<string, string> {
  if (!state.repo) return state.files;
  const bundleLangs = state.repo.detectedLanguages.filter(
    (lang) => (BUNDLE_FOR_LANG[lang] ?? 'core') === bundle,
  );
  // If the repo supplied its own semguard.toml and only uses one bundle, keep it verbatim.
  if (state.repo.hasOwnConfig && bundlesForCurrentWorkspace().length === 1) {
    return state.files;
  }
  const packs = bundleLangs;
  return {
    ...state.files,
    'semguard.toml': synthesizeConfig(packs, includeStructure),
  };
}

async function checkAcrossBundles(bundles: string[]): Promise<CheckResult> {
  const results: CheckResult[] = [];
  for (let idx = 0; idx < bundles.length; idx++) {
    const bundle = bundles[idx]!;
    const res = await wasmClient.check(bundle, filesForBundle(bundle, idx === 0));
    results.push(res);
  }
  return mergeCheckResults(results);
}

function mergeCheckResults(results: CheckResult[]): CheckResult {
  if (results.length === 1) return results[0]!;
  const failed = results.find((r) => !r.ok);
  if (failed && results.every((r) => !r.ok)) return failed;
  const okResults = results.filter((r) => r.ok);
  const seen = new Set<string>();
  const violations: Violation[] = [];
  for (const r of okResults) {
    for (const v of r.violations) {
      const key = `${v.rule}\0${v.file}\0${v.line}\0${v.summary}`;
      if (!seen.has(key)) {
        seen.add(key);
        violations.push(v);
      }
    }
  }
  return {
    ok: true,
    elapsed_ms: okResults.reduce((s, r) => s + r.elapsed_ms, 0),
    rules_count: Math.max(...okResults.map((r) => r.rules_count), 0),
    symbols: okResults.reduce((s, r) => s + r.symbols, 0),
    facts: okResults.reduce((s, r) => s + r.facts, 0),
    violations,
  };
}

function renderRepoProgress(p: RepoProgress) {
  verdictEl.innerHTML = `<span class="vbadge">loading</span>`;
  statsEl.textContent = '';
  resultsEl.innerHTML = '';
  const box = document.createElement('div');
  box.className = 'repo-progress';
  box.innerHTML = `<strong>${escapeText(p.message)}</strong>${p.detail ? `<p>${escapeText(p.detail)}</p>` : ''}`;
  const cancelBtn = document.createElement('button');
  cancelBtn.type = 'button';
  cancelBtn.className = 'mini-btn';
  cancelBtn.textContent = 'Cancel';
  cancelBtn.addEventListener('click', () => {
    if (repoAbort) repoAbort.abort();
    wasmClient.terminateAndReset();
  });
  box.appendChild(cancelBtn);
  resultsEl.appendChild(box);
}

function renderLanguageFilters() {
  const group = repoBanner.querySelector<HTMLElement>('.rbanner-langs');
  if (!state.repo || !group) return;
  const languages = new Set(state.repo.detectedLanguages);
  for (const button of group.querySelectorAll<HTMLButtonElement>('button[data-language]')) {
    if (button.dataset.language) languages.add(button.dataset.language);
  }
  for (const diagnostic of state.lastResult?.violations ?? []) {
    languages.add(diagnosticLanguage(diagnostic.file));
  }
  for (const language of ['', ...languages]) {
    let button = group.querySelector<HTMLButtonElement>(`button[data-language="${language}"]`);
    if (!button) {
      button = document.createElement('button');
      button.type = 'button';
      button.className = 'rlang';
      button.dataset.language = language;
      button.title = language ? `Toggle ${language} diagnostics; enabled rules are unchanged` : 'Show diagnostics from all languages';
      if (language && language !== 'other') {
        const icon = document.createElement('img');
        icon.src = `/langs/${language}.svg`;
        icon.width = 12;
        icon.height = 12;
        icon.alt = '';
        button.appendChild(icon);
      }
      button.appendChild(document.createTextNode(language === 'other' ? 'Other' : language || 'All'));
      button.addEventListener('click', () => {
        state.diagnosticLanguages = toggleDiagnosticLanguage(state.diagnosticLanguages, language);
        state.diagLimit = DIAG_PAGE_SIZE;
        renderLanguageFilters();
        renderResults();
      });
      group.insertBefore(button, group.querySelector('.rnote'));
    }
    const pressed = language ? state.diagnosticLanguages.has(language) : state.diagnosticLanguages.size === 0;
    button.setAttribute('aria-pressed', String(pressed));
  }
}

function renderRepoBanner(repo: FetchedRepo) {
  const shortSha = repo.commit.slice(0, 7);
  repoPillLink.href = repo.spec.webUrl;
  repoPillLink.textContent = `${repo.spec.displayName} @ ${shortSha}`;
  repoPill.hidden = false;

  const capNote =
    repo.skippedByCap > 0
      ? ` <span class="rnote">(${repo.fetchedFiles} of ${repo.totalSourceEntries} source files)</span>`
      : ` <span class="rnote">(${repo.fetchedFiles} files · ${repo.fetchMs}ms fetch)</span>`;

  repoBanner.innerHTML = `
    <div class="rbanner-top">
      <div class="rbanner-meta">
        <a class="rbanner-name" href="${escapeText(repo.spec.webUrl)}" target="_blank" rel="noopener noreferrer">${escapeText(repo.spec.displayName)}</a>
        <span class="rsha">${escapeText(shortSha)}</span>${capNote}
      </div>
      <button id="copy-local-cmd" type="button" class="mini-btn" title="Copy CLI command">npx semguard check</button>
    </div>
    <div class="rbanner-langs" role="group" aria-label="Filter diagnostics by language">${repo.hasOwnConfig ? '<span class="rnote">using repo semguard.toml</span>' : ''}</div>
  `;
  repoBanner.hidden = false;
  renderLanguageFilters();

  const copyBtn = repoBanner.querySelector<HTMLButtonElement>('#copy-local-cmd');
  copyBtn?.addEventListener('click', async () => {
    try {
      await navigator.clipboard.writeText('npx semguard check');
      toast('Copied CLI command', { description: 'Run npx semguard check in your local checkout.' });
    } catch {
      toast('Run locally', { description: 'npx semguard check' });
    }
  });
}

async function loadRepository(rawInput: string, updateUrl = true) {
  const spec = parseRepoInput(rawInput);
  if (!spec) {
    repoFormErr.textContent = 'Enter a GitHub, GitLab, or Codeberg URL, or owner/repo.';
    repoFormErr.hidden = false;
    return;
  }
  repoFormErr.hidden = true;
  repoDialog.open = false;

  if (repoAbort) repoAbort.abort();
  const controller = new AbortController();
  repoAbort = controller;
  loadBar.dataset.loading = 'true';

  try {
    const repo = await fetchRepoWithPly(spec, location.origin, renderRepoProgress, controller.signal);
    if (controller.signal.aborted) return;

    state.repo = repo;
    state.lastResult = null;
    state.diagnosticLanguages.clear();
    state.repoOriginalFiles = { ...repo.files };
    state.files = { ...repo.files };
    state.diagLimit = DIAG_PAGE_SIZE;
    state.treeShowAll = false;
    const primaryLang = repo.detectedLanguages[0] ?? 'rust';
    state.langId = primaryLang;

    const langObj = getLang(primaryLang);
    langSelect.value = langObj.id;
    langIcon.src = `/langs/${langObj.id}.svg`;
    langIcon.alt = langObj.name;
    populateExamples(langObj);
    exampleSelect.parentElement!.hidden = true;

    const fileKeys = Object.keys(state.files);
    state.activeFile =
      fileKeys.find((f) => f !== 'semguard.toml' && detectFileLang(f) === primaryLang) ??
      fileKeys[0] ??
      'semguard.toml';

    if (updateUrl) {
      history.replaceState(null, '', `/try?repo=${encodeURIComponent(spec.queryValue)}`);
    }

    renderRepoBanner(repo);
    openActiveFile();
    renderFileTree();

    const bundles = bundlesForCurrentWorkspace();
    renderRepoProgress({
      stage: 'wasm',
      message: `Loading semguard WASM (${bundles.join(', ')})…`,
      detail: `Checking ${repo.fetchedFiles} files`,
    });

    const seq = ++checkSeq;
    await Promise.all(bundles.map(bundle => wasmClient.load(bundle)));
    if (controller.signal.aborted || seq !== checkSeq) return;

    renderRepoProgress({
      stage: 'check',
      message: `Checking ${repo.fetchedFiles} files…`,
      detail: repo.detectedLanguages.join(', ') || 'structure',
    });

    const merged = await checkAcrossBundles(bundles);
    if (controller.signal.aborted || seq !== checkSeq) return;
    state.lastResult = merged;
    ensurePacksInBackground(bundles[0]!);

    // Jump straight to the first file with a violation so the user sees live squiggles immediately.
    const firstViolation = merged.violations.find((v) => v.file && v.file in state.files);
    if (firstViolation && firstViolation.file !== state.activeFile) {
      state.activeFile = firstViolation.file;
      openActiveFile();
      editor.jumpToLine(firstViolation.line || 1);
    } else {
      editor.setViolations(merged.violations, state.activeFile);
      renderEditorHeader();
    }
    renderFileTree();
    renderResults();
  } catch (err) {
    if (controller.signal.aborted) {
      renderResults();
      return;
    }
    state.lastResult = {
      ok: false,
      error: err instanceof Error ? err.message : String(err),
      elapsed_ms: 0,
      rules_count: 0,
      symbols: 0,
      facts: 0,
      violations: [],
    };
    renderResults();
    toast('Repository load failed', { description: state.lastResult.error });
  } finally {
    if (repoAbort === controller) repoAbort = null;
    delete loadBar.dataset.loading;
  }
}

function scheduleCheck(delayMs = 45) {
  if (checkTimer) clearTimeout(checkTimer);
  checkTimer = setTimeout(() => {
    checkTimer = null;
    if (checkInFlight) {
      checkPending = true;
      return;
    }
    void runCheck();
  }, delayMs);
}

async function runCheck() {
  const seq = ++checkSeq;
  checkInFlight = true;
  checkPending = false;
  const bundles = bundlesForCurrentWorkspace();
  if (!state.lastResult) {
    verdictEl.innerHTML = '<span class="vbadge">checking…</span>';
  }
  try {
    const res = await checkAcrossBundles(bundles);
    if (seq !== checkSeq) return;
    state.lastResult = res;
    editor.setViolations(res.violations, state.activeFile);
    renderEditorHeader();
    renderFileTree();
    renderResults();
    ensurePacksInBackground(bundles[0]!);
  } catch (err) {
    if (seq !== checkSeq) return;
    if (err instanceof Error && err.message === 'Check cancelled') return;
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
  } finally {
    checkInFlight = false;
    if (checkPending) {
      checkPending = false;
      void runCheck();
    }
  }
}

async function copyShareLink() {
  if (state.repo) {
    const url = `${location.origin}/try?repo=${encodeURIComponent(state.repo.spec.queryValue)}`;
    history.replaceState(null, '', url);
    try {
      await navigator.clipboard.writeText(url);
      toast('Repo link copied', { description: state.repo.spec.displayName });
    } catch {
      toast('Repo URL ready', { description: 'Copy from the address bar' });
    }
    return;
  }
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
    return null;
  }
  return null;
}

// ── Wire events ───────────────────────────────────────────────────────────
treeToggle.addEventListener('click', toggleFileTree);
addRuleBtn.addEventListener('click', promptAddRule);
addFileBtn.addEventListener('click', promptAddFile);

workspaceEl.addEventListener('layoutchange', (ev) => {
  const sizes = (ev as CustomEvent<{ value: number[] }>).detail?.value;
  if (sizes) {
    const collapsed = (sizes[0] ?? 0) < 1;
    treeToggle.setAttribute('aria-pressed', String(!collapsed));
    if (!collapsed && sizes[0] && sizes[0] >= 12) state.savedTreeWidth = sizes[0];
  }
});

window.addEventListener('keydown', (ev) => {
  if ((ev.metaKey || ev.ctrlKey) && ev.key.toLowerCase() === 'b') {
    ev.preventDefault();
    toggleFileTree();
  }
});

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

repoForm.addEventListener('submit', (ev) => {
  ev.preventDefault();
  void loadRepository(repoInput.value);
});

document.querySelectorAll<HTMLButtonElement>('[data-sample-repo]').forEach((btn) => {
  btn.addEventListener('click', () => {
    const sample = btn.dataset.sampleRepo ?? '';
    repoInput.value = sample;
    void loadRepository(sample);
  });
});

repoPillClose.addEventListener('click', () => {
  loadExample(state.langId, null);
  history.replaceState(null, '', `/try?lang=${encodeURIComponent(state.langId)}`);
});

cmdRoot.addEventListener('action', (ev) => {
  const val = (ev as CustomEvent<{ value: string }>).detail?.value;
  cmdDialog.open = false;
  if (!val) return;
  if (val === 'action:open-repo') {
    repoDialog.open = true;
    requestAnimationFrame(() => repoInput.focus());
  } else if (val === 'action:share') {
    void copyShareLink();
  } else if (val === 'action:toggle-tree') {
    toggleFileTree();
  } else if (val === 'action:new-rule') {
    promptAddRule();
  } else if (val === 'action:new-file') {
    promptAddFile();
  } else if (val === 'action:reset') {
    if (state.repo && state.repoOriginalFiles) {
      state.files = { ...state.repoOriginalFiles };
      openActiveFile();
      renderFileTree();
      scheduleCheck(0);
    } else {
      loadExample(state.langId, state.exampleId);
    }
  } else if (val.startsWith('ex:')) {
    const [, lId, exId] = val.split(':');
    if (lId) {
      loadExample(lId, exId ?? null);
      history.replaceState(null, '', `?lang=${encodeURIComponent(lId)}`);
    }
  }
});

resetBtn.addEventListener('click', () => {
  if (state.repo && state.repoOriginalFiles) {
    state.files = { ...state.repoOriginalFiles };
    openActiveFile();
    renderFileTree();
    scheduleCheck(0);
    toast('Repository reset');
  } else {
    loadExample(state.langId, state.exampleId);
    toast('Example reset');
  }
});

shareBtn.addEventListener('click', () => {
  void copyShareLink();
});

// ── Boot ──────────────────────────────────────────────────────────────────
populateSelectors();
populateCommandPalette();

const params = new URLSearchParams(location.search);
const repoParam = params.get('repo');
const shared = decodeSharedHash(location.hash);

// Start the selected engine and its complete rule catalog before speculative downloads.
// Repository acquisition overlaps all bundle fetches/compilation from page boot.
const initialLang = getLang(shared?.lang ?? params.get('lang') ?? 'rust');
ensurePacksInBackground(BUNDLE_FOR_LANG[initialLang.id] ?? 'core');

if (repoParam) {
  repoInput.value = repoParam;
  void loadRepository(repoParam, false);
} else if (shared) {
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
  openActiveFile();
  renderFileTree();
  scheduleCheck(0);
} else {
  loadExample(params.get('lang') ?? 'rust', params.get('example'));
}
