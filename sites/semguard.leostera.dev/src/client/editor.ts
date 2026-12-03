import { EditorState, Compartment, type Extension } from '@codemirror/state';
import {
  EditorView,
  keymap,
  lineNumbers,
  highlightActiveLineGutter,
  highlightActiveLine,
  drawSelection,
  rectangularSelection,
  crosshairCursor,
} from '@codemirror/view';
import { defaultKeymap, history, historyKeymap, indentWithTab } from '@codemirror/commands';
import {
  HighlightStyle,
  syntaxHighlighting,
  bracketMatching,
  indentOnInput,
  foldGutter,
  foldKeymap,
  StreamLanguage,
} from '@codemirror/language';
import { closeBrackets, closeBracketsKeymap } from '@codemirror/autocomplete';
import { searchKeymap, highlightSelectionMatches } from '@codemirror/search';
import { setDiagnostics, lintGutter, type Diagnostic } from '@codemirror/lint';
import { tags } from '@lezer/highlight';

import { rust } from '@codemirror/lang-rust';
import { javascript } from '@codemirror/lang-javascript';
import { python } from '@codemirror/lang-python';
import { go } from '@codemirror/lang-go';
import { java } from '@codemirror/lang-java';
import { php } from '@codemirror/lang-php';
import { sql } from '@codemirror/lang-sql';
import { json } from '@codemirror/lang-json';
import { yaml } from '@codemirror/lang-yaml';
import { cpp } from '@codemirror/lang-cpp';

import { swift } from '@codemirror/legacy-modes/mode/swift';
import { csharp, kotlin } from '@codemirror/legacy-modes/mode/clike';
import { ruby } from '@codemirror/legacy-modes/mode/ruby';
import { shell } from '@codemirror/legacy-modes/mode/shell';
import { lua } from '@codemirror/legacy-modes/mode/lua';
import { julia } from '@codemirror/legacy-modes/mode/julia';
import { haskell } from '@codemirror/legacy-modes/mode/haskell';
import { erlang } from '@codemirror/legacy-modes/mode/erlang';
import { oCaml } from '@codemirror/legacy-modes/mode/mllike';
import { protobuf } from '@codemirror/legacy-modes/mode/protobuf';
import { toml } from '@codemirror/legacy-modes/mode/toml';

export interface EditorViolation {
  rule: string;
  severity: 'error' | 'warning';
  summary: string;
  file: string;
  line: number;
}

const datalogMode = StreamLanguage.define({
  token(stream) {
    if (stream.eatSpace()) return null;
    if (stream.peek() === '%') {
      stream.skipToEnd();
      return 'comment';
    }
    if (stream.match(/^"(?:\\.|[^"\\])*"/)) return 'string';
    if (stream.match(/^:-|^!=|^<=|^>=|^[!,.;()=<>+\-*/]/)) return 'operator';
    if (stream.match(/^\d+(?:\.\d+)?/)) return 'number';
    if (stream.match(/^[a-z][a-zA-Z0-9_]*(?=:[^-])/)) return 'meta';
    if (stream.match(/^[a-z][a-zA-Z0-9_]*(?=\()/)) return 'function';
    if (stream.match(/^[A-Z_][A-Za-z0-9_]*/)) return 'typeName';
    if (stream.match(/^[a-z_][a-zA-Z0-9_]*/)) return 'keyword';
    stream.next();
    return null;
  },
});

const spockMode = StreamLanguage.define({
  token(stream) {
    if (stream.eatSpace()) return null;
    if (stream.match(/^\/\/.*/)) return 'comment';
    if (stream.match(/^"(?:\\.|[^"\\])*"/)) return 'string';
    if (stream.match(/^\b(?:struct|enum|impl|fn|action|model|let|if|else|match|for|in|return|require|init|next|invariants|true|false|self)\b/)) return 'keyword';
    if (stream.match(/^\b(?:Int|Bool|Set|Map|Seq|Option|State)\b/)) return 'typeName';
    if (stream.match(/^\d+/)) return 'number';
    if (stream.match(/^[A-Za-z_][A-Za-z0-9_]*(?=\()/)) return 'function';
    if (stream.match(/^[A-Z][A-Za-z0-9_]*/)) return 'typeName';
    stream.next();
    return null;
  },
});

const nixMode = StreamLanguage.define({
  token(stream) {
    if (stream.eatSpace()) return null;
    if (stream.peek() === '#') {
      stream.skipToEnd();
      return 'comment';
    }
    if (stream.match(/^"(?:\\.|[^"\\])*"/)) return 'string';
    if (stream.match(/^<[^>]+>/)) return 'meta';
    if (stream.match(/^\b(?:let|in|with|rec|inherit|if|then|else|import|abort|throw|builtins|true|false|null)\b/)) return 'keyword';
    if (stream.match(/^\d+/)) return 'number';
    if (stream.match(/^[a-zA-Z_][a-zA-Z0-9_-]*(?=\s*=)/)) return 'propertyName';
    stream.next();
    return null;
  },
});

const verseMode = StreamLanguage.define({
  token(stream) {
    if (stream.eatSpace()) return null;
    if (stream.match(/^<#.*?#>/)) return 'comment';
    if (stream.peek() === '#') {
      stream.skipToEnd();
      return 'comment';
    }
    if (stream.match(/^"(?:\\.|[^"\\])*"/)) return 'string';
    if (stream.match(/^<(?:public|private|internal|protected|decides|transacts|suspends|computes|reads|writes|allocates|converges|varies|override|final|concrete|unique|persistable|editable)>/)) return 'meta';
    if (stream.match(/^\b(?:using|module|class|struct|interface|enum|var|set|if|then|else|for|loop|case|block|sync|race|rush|branch|spawn|defer|return|break|not|and|or|true|false|option|logic|int|float|string|char|void|any|tuple)\b/)) return 'keyword';
    if (stream.match(/^\d+(?:\.\d+)?/)) return 'number';
    if (stream.match(/^[A-Za-z_][A-Za-z0-9_]*(?=[(\[])/)) return 'function';
    stream.next();
    return null;
  },
});

function languageFor(filename: string, langId: string): Extension {
  const lower = filename.toLowerCase();
  if (lower.endsWith('.dl') || lower.endsWith('.pro') || lower.endsWith('.pl')) return datalogMode;
  if (lower.endsWith('.spock')) return spockMode;
  if (lower.endsWith('.toml')) return StreamLanguage.define(toml);
  if (lower.endsWith('.json')) return json();
  if (lower.endsWith('.yaml') || lower.endsWith('.yml')) return yaml();
  if (lower.endsWith('.sql')) return sql();
  if (lower.endsWith('.rs')) return rust();
  if (lower.endsWith('.ts') || lower.endsWith('.tsx')) return javascript({ typescript: true, jsx: true });
  if (lower.endsWith('.js') || lower.endsWith('.jsx') || lower.endsWith('.mjs')) return javascript({ jsx: true });
  if (lower.endsWith('.py') || lower.endsWith('.gd') || lower.endsWith('.mojo')) return python();
  if (lower.endsWith('.verse')) return verseMode;
  if (lower.endsWith('.c') || lower.endsWith('.h') || lower.endsWith('.cpp') || lower.endsWith('.cc') || lower.endsWith('.cxx') || lower.endsWith('.hpp') || lower.endsWith('.m') || lower.endsWith('.mm') || lower.endsWith('.d') || lower.endsWith('.dart') || lower.endsWith('.carbon')) return cpp();
  if (lower.endsWith('.cr') || lower.endsWith('.pl') || lower.endsWith('.pm')) return StreamLanguage.define(ruby);
  if (lower.endsWith('.fs') || lower.endsWith('.fsx')) return StreamLanguage.define(oCaml);
  if (lower.endsWith('.mk') || lower === 'makefile' || lower === 'gnumakefile') return StreamLanguage.define(shell);
  if (lower.endsWith('.clj') || lower.endsWith('.cljs') || lower.endsWith('.wat') || lower.endsWith('.wast')) return datalogMode;
  if (lower.endsWith('.pony') || lower.endsWith('.s') || lower.endsWith('.asm') || lower.endsWith('.f90') || lower.endsWith('.f95')) return rust();
  if (lower.endsWith('.go')) return go();
  if (lower.endsWith('.java')) return java();
  if (lower.endsWith('.php')) return php();
  if (lower.endsWith('.swift')) return StreamLanguage.define(swift);
  if (lower.endsWith('.cs')) return StreamLanguage.define(csharp);
  if (lower.endsWith('.kt') || lower.endsWith('.kts')) return StreamLanguage.define(kotlin);
  if (lower.endsWith('.rb') || lower === 'gemfile') return StreamLanguage.define(ruby);
  if (lower.endsWith('.sh') || lower.endsWith('.zsh')) return StreamLanguage.define(shell);
  if (lower.endsWith('.lua')) return StreamLanguage.define(lua);
  if (lower.endsWith('.jl')) return StreamLanguage.define(julia);
  if (lower.endsWith('.hs') || lower.endsWith('.lean')) return StreamLanguage.define(haskell);
  if (lower.endsWith('.erl') || lower.endsWith('.hrl')) return StreamLanguage.define(erlang);
  if (lower.endsWith('.ml') || lower.endsWith('.mli') || lower.endsWith('.res')) return StreamLanguage.define(oCaml);
  if (lower.endsWith('.proto')) return StreamLanguage.define(protobuf);
  if (lower.endsWith('.nix')) return nixMode;
  if (lower.endsWith('.ex') || lower.endsWith('.exs')) return StreamLanguage.define(ruby);
  if (lower.endsWith('.zig') || lower.endsWith('.odin') || lower.endsWith('.gleam')) return rust();

  if (langId === 'rust') return rust();
  if (langId === 'typescript') return javascript({ typescript: true });
  if (langId === 'python') return python();
  if (langId === 'datalog' || langId === 'prolog') return datalogMode;
  if (langId === 'verse') return verseMode;
  if (langId === 'gdscript') return python();
  return cpp();
}

const semguardHighlight = HighlightStyle.define([
  { tag: [tags.keyword, tags.controlKeyword, tags.operatorKeyword, tags.definitionKeyword, tags.moduleKeyword], color: 'var(--tok-kw)', fontWeight: '500' },
  { tag: [tags.function(tags.variableName), tags.function(tags.propertyName)], color: 'var(--tok-fn)' },
  { tag: [tags.typeName, tags.className, tags.namespace, tags.macroName], color: 'var(--tok-ty)' },
  { tag: [tags.string, tags.special(tags.string), tags.regexp], color: 'var(--tok-st)' },
  { tag: [tags.comment, tags.lineComment, tags.blockComment, tags.docComment], color: 'var(--tok-cm)', fontStyle: 'italic' },
  { tag: [tags.number, tags.integer, tags.float, tags.bool, tags.null, tags.atom], color: 'var(--tok-nu)' },
  { tag: [tags.meta, tags.attributeName, tags.annotation], color: 'var(--tok-at)' },
  { tag: [tags.propertyName, tags.labelName], color: 'var(--tok-pr)' },
  { tag: [tags.operator, tags.punctuation], color: 'var(--tok-op)' },
]);

const semguardTheme = EditorView.theme({
  '&': {
    height: '100%',
    backgroundColor: 'var(--card)',
    color: 'var(--ink)',
    fontFamily: 'var(--mono)',
    fontSize: '13px',
  },
  '.cm-scroller': {
    fontFamily: 'var(--mono)',
    lineHeight: '1.6',
    overflow: 'auto',
  },
  '.cm-content': {
    padding: '10px 0 24px',
    caretColor: 'var(--ember)',
  },
  '.cm-line': {
    padding: '0 14px 0 8px',
  },
  '.cm-gutters': {
    backgroundColor: 'var(--paper)',
    color: 'var(--ink-3)',
    borderRight: '1px solid var(--hair)',
    fontSize: '11.5px',
  },
  '.cm-activeLineGutter': {
    backgroundColor: 'var(--paper-2)',
    color: 'var(--ink)',
  },
  '.cm-activeLine': {
    backgroundColor: 'color-mix(in srgb, var(--paper-2) 65%, transparent)',
  },
  '&.cm-focused .cm-cursor': {
    borderLeftColor: 'var(--ember)',
    borderLeftWidth: '2px',
  },
  '&.cm-focused .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection': {
    backgroundColor: 'color-mix(in srgb, var(--ember) 22%, transparent)',
  },
  '.cm-matchingBracket': {
    backgroundColor: 'color-mix(in srgb, var(--ember) 18%, transparent)',
    outline: '1px solid color-mix(in srgb, var(--ember) 40%, transparent)',
  },
  '.cm-lintRange-error': {
    backgroundImage: 'none',
    textDecoration: 'underline wavy var(--err)',
    textUnderlineOffset: '3px',
  },
  '.cm-lintRange-warning': {
    backgroundImage: 'none',
    textDecoration: 'underline wavy var(--warn)',
    textUnderlineOffset: '3px',
  },
  '.cm-gutter-lint': {
    width: '14px',
  },
  '.cm-lint-marker': {
    width: '7px',
    height: '7px',
    borderRadius: '50%',
    marginTop: '6px',
    marginLeft: '3px',
  },
  '.cm-lint-marker-error': {
    content: '""',
    backgroundColor: 'var(--err)',
  },
  '.cm-lint-marker-warning': {
    content: '""',
    backgroundColor: 'var(--warn)',
  },
  '.cm-tooltip': {
    backgroundColor: 'var(--card)',
    color: 'var(--ink)',
    border: '1px solid var(--hair-strong)',
    borderRadius: '7px',
    boxShadow: '0 8px 24px rgba(0,0,0,0.16)',
    fontFamily: 'ui-sans-serif, -apple-system, sans-serif',
    fontSize: '12px',
  },
  '.cm-tooltip-lint': {
    padding: '4px 6px',
  },
  '.cm-diagnostic': {
    padding: '3px 6px',
    borderLeftWidth: '0px',
  },
  '.cm-diagnosticSource': {
    fontFamily: 'var(--mono)',
    fontWeight: '700',
    fontSize: '11px',
    opacity: '0.75',
    marginTop: '2px',
  },
  '.cm-panels': {
    backgroundColor: 'var(--paper-2)',
    color: 'var(--ink)',
    borderTop: '1px solid var(--hair)',
    borderBottom: '1px solid var(--hair)',
  },
  '.cm-search input, .cm-search button': {
    fontFamily: 'var(--mono)',
    fontSize: '12px',
  },
});

export class CodeEditor {
  private view: EditorView;
  private langCompartment = new Compartment();
  private suppressChange = false;

  constructor(
    parent: HTMLElement,
    onChange: (value: string) => void,
    onCheckNow: () => void,
  ) {
    const state = EditorState.create({
      doc: '',
      extensions: [
        lineNumbers(),
        highlightActiveLineGutter(),
        lintGutter(),
        foldGutter(),
        history(),
        drawSelection(),
        rectangularSelection(),
        crosshairCursor(),
        indentOnInput(),
        bracketMatching(),
        closeBrackets(),
        highlightActiveLine(),
        highlightSelectionMatches(),
        syntaxHighlighting(semguardHighlight, { fallback: true }),
        semguardTheme,
        this.langCompartment.of(rust()),
        keymap.of([
          {
            key: 'Mod-Enter',
            run: () => {
              onCheckNow();
              return true;
            },
          },
          ...closeBracketsKeymap,
          ...defaultKeymap,
          ...searchKeymap,
          ...historyKeymap,
          ...foldKeymap,
          indentWithTab,
        ]),
        EditorView.updateListener.of((update) => {
          if (update.docChanged && !this.suppressChange) {
            onChange(update.state.doc.toString());
          }
        }),
      ],
    });

    this.view = new EditorView({ state, parent });
  }

  openFile(filename: string, content: string, langId: string) {
    this.suppressChange = true;
    try {
      this.view.dispatch({
        changes: { from: 0, to: this.view.state.doc.length, insert: content },
        effects: this.langCompartment.reconfigure(languageFor(filename, langId)),
      });
    } finally {
      this.suppressChange = false;
    }
  }

  setViolations(violations: EditorViolation[], activeFile: string) {
    const doc = this.view.state.doc;
    const diags: Diagnostic[] = [];
    for (const v of violations) {
      if (v.file !== activeFile || !v.line) continue;
      const lineNo = Math.min(Math.max(1, v.line), doc.lines);
      const line = doc.line(lineNo);
      const trimmed = line.text.trimStart();
      const lead = line.text.length - trimmed.length;
      const from = line.from + (trimmed.length > 0 ? lead : 0);
      const to = Math.max(from + 1, line.to);
      diags.push({
        from: Math.min(from, doc.length),
        to: Math.min(to, doc.length),
        severity: v.severity === 'error' ? 'error' : 'warning',
        source: v.rule,
        message: v.summary,
      });
    }
    this.view.dispatch(setDiagnostics(this.view.state, diags));
  }

  jumpToLine(lineNo: number) {
    const doc = this.view.state.doc;
    const clamped = Math.min(Math.max(1, lineNo), doc.lines);
    const line = doc.line(clamped);
    this.view.dispatch({
      selection: { anchor: line.from, head: line.to },
      effects: EditorView.scrollIntoView(line.from, { y: 'center' }),
    });
    this.view.focus();
  }
}
