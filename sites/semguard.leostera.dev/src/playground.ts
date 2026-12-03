/**
 * Server-rendered HTML shell for the live in-browser WASM playground at `/try`,
 * built with CodeMirror 6, @ui-sdk/web behaviors, and transitions.dev motion tokens.
 */
import { RULES } from './languages.ts';

export function playground(): string {
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="theme-color" content="#fbf8f4" media="(prefers-color-scheme: light)">
<meta name="theme-color" content="#161211" media="(prefers-color-scheme: dark)">
<meta name="description" content="Interactive semguard playground across 50 languages and ${RULES} built-in rules plus custom Datalog.">
<meta property="og:title" content="semguard playground">
<meta property="og:description" content="Edit code and custom Datalog rules across 50 languages with live diagnostics.">
<meta property="og:image" content="https://semguard.leostera.dev/semguard.png">
<link rel="icon" type="image/png" href="/favicon.png">
<link rel="stylesheet" href="/try.css">
<script type="module" src="/try.bundle.js"></script>
<title>semguard · playground</title>
</head>
<body>
<div id="load-bar" class="load-bar" aria-hidden="true"></div>
<div class="app">
  <header class="topbar">
    <a class="brand" href="/" aria-label="semguard home">
      <img src="/semguard.png" width="22" height="22" alt="">
      <span>semguard</span>
    </a>

    <button id="tree-toggle" class="icon-btn" type="button" aria-label="Toggle file tree" aria-pressed="true" title="Toggle files (⌘B)">
      <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
        <rect x="1.5" y="2" width="13" height="12" rx="2"/>
        <path d="M5.5 2v12"/>
      </svg>
    </button>

    <div class="controls">
      <div class="picker">
        <img id="lang-icon" src="/langs/rust.svg" width="15" height="15" alt="Rust">
        <select id="lang-select" aria-label="Language"></select>
      </div>
      <div class="picker picker-example">
        <select id="example-select" aria-label="Example"></select>
      </div>

      <ui-dialog id="cmd-dialog">
        <ui-dialog-trigger shortcut="mod+k">
          <button type="button" class="cmd-trigger" aria-label="Jump to language, example, or action">
            <span>Jump…</span>
            <ui-dialog-shortcut></ui-dialog-shortcut>
          </button>
        </ui-dialog-trigger>
        <ui-dialog-backdrop hidden></ui-dialog-backdrop>
        <ui-dialog-content hidden class="cmd-modal">
          <ui-dialog-title class="sr-only">Jump to language, example, or action</ui-dialog-title>
          <ui-command id="cmd-root">
            <div class="cmd-input-row">
              <ui-command-input>
                <input aria-label="Search languages, examples, and actions" placeholder="Switch language, example, or action…" />
              </ui-command-input>
            </div>
            <ui-command-empty>No matches</ui-command-empty>
            <ui-command-list id="cmd-list"></ui-command-list>
          </ui-command>
        </ui-dialog-content>
      </ui-dialog>
    </div>

    <div class="actions">
      <button id="reset-btn" class="btn" type="button">Reset</button>
      <button id="share-btn" class="btn" type="button">Share</button>
      <a class="btn btn-accent" href="/">Install</a>
    </div>
  </header>

  <ui-resizable id="workspace" class="workspace">
    <ui-resizable-panel id="files-panel" default-size="18" min-size="12" collapsible class="pane pane-files">
      <div class="pane-head">
        <span class="pane-title">Files</span>
        <div class="pane-head-actions">
          <button id="add-rule-btn" class="tiny-btn" type="button" title="Add custom Datalog rule">+ .dl</button>
          <button id="add-file-btn" class="tiny-btn" type="button" title="Add project file">+ file</button>
        </div>
      </div>
      <div id="tree-host" class="tree-scroll"></div>
    </ui-resizable-panel>

    <ui-resizable-handle class="split-handle" aria-label="Resize file tree"></ui-resizable-handle>

    <ui-resizable-panel id="editor-panel" default-size="48" min-size="28" class="pane pane-editor">
      <div class="pane-head editor-head">
        <div id="breadcrumb" class="breadcrumb"></div>
        <div id="editor-head-meta" class="editor-head-meta"></div>
      </div>
      <div id="cm-host" class="cm-host"></div>
    </ui-resizable-panel>

    <ui-resizable-handle class="split-handle" aria-label="Resize diagnostics"></ui-resizable-handle>

    <ui-resizable-panel id="results-panel" default-size="34" min-size="22" class="pane pane-results">
      <div class="results-head">
        <div class="results-meta">
          <div id="verdict" class="verdict"></div>
          <div id="stats" class="stats"></div>
        </div>
        <ui-segmented-control id="filter-control" aria-label="Filter diagnostics" default-value="all">
          <ui-segmented-control-indicator></ui-segmented-control-indicator>
          <ui-segmented-control-item value="all">All</ui-segmented-control-item>
          <ui-segmented-control-item value="error">Err</ui-segmented-control-item>
          <ui-segmented-control-item value="warning">Warn</ui-segmented-control-item>
          <ui-segmented-control-item value="rules">Rules</ui-segmented-control-item>
        </ui-segmented-control>
      </div>
      <div id="results" class="results-list" aria-live="polite"></div>
    </ui-resizable-panel>
  </ui-resizable>
</div>

<ui-toast-region id="toast-region" aria-label="Notifications">
  <template>
    <ui-toast>
      <div class="toast-body">
        <ui-toast-title></ui-toast-title>
        <ui-toast-description></ui-toast-description>
      </div>
    </ui-toast>
  </template>
</ui-toast-region>
</body>
</html>`;
}
