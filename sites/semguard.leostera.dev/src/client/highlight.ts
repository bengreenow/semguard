/**
 * Lightweight, fast syntax highlighter supporting all 32 semguard languages plus
 * Datalog (.dl), TOML, YAML, JSON, SQL, Protobuf, Spock, Lean, Prolog, Nix, etc.
 */

const COMMON_KW =
  'if|else|elif|elsif|then|match|case|switch|when|while|for|loop|in|do|break|continue|return|yield|try|catch|except|finally|rescue|raise|throw|throws|defer|with|as|is|not|and|or|xor|where|select|from|join|on|group|order|by|having|limit|offset|union|distinct|insert|into|values|update|set|delete|create|alter|drop|table|index|view|truncate|natural|inner|left|right|outer|cross|import|export|from|use|using|mod|module|package|namespace|open|include|require|pub|public|private|protected|internal|fileprivate|static|const|let|var|mut|val|final|readonly|fn|func|function|def|defp|defmodule|defn|proc|sub|method|struct|enum|class|interface|trait|impl|protocol|record|type|data|newtype|union|object|actor|sealed|abstract|override|async|await|spawn|go|chan|unsafe|extern|ref|move|dyn|where|self|Self|this|super|crate|new|delete|typeof|instanceof|sizeof|void|null|nil|none|None|Nothing|true|false|True|False|yes|no|theorem|lemma|axiom|sorry|admit|by|proof|model|action|init|next|invariants|message|syntax|optional|repeated|reserved|oneof|service|rpc|returns|end|begin|local|global|nonlocal|lambda|pass|assert|echo|panic|todo|unreachable|comptime|inline|errdefer|orelse|rec|inherit';

const TYPE_RE = /\b(?:i8|i16|i32|i64|i128|isize|u8|u16|u32|u64|u128|usize|f32|f64|bool|char|str|String|Option|Result|Vec|Box|Arc|Rc|Int|Int64|Nat|Float|Double|Bool|Number|Any|Unknown|Never|Void|Unit|Error|Exception|Throwable|Task|Promise|Set|Map|List|Maybe|Either|IO|Money|Order|State|Status|LineItem)\b/;

const KW_RE = new RegExp(`\\b(?:${COMMON_KW})\\b`);

function escHtml(s: string): string {
  return s.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');
}

type LangMode = 'datalog' | 'toml' | 'yaml' | 'json' | 'sql' | 'hash' | 'dash' | 'percent' | 'ml' | 'code';

export function detectMode(filename: string, langId: string): LangMode {
  const lower = filename.toLowerCase();
  if (lower.endsWith('.dl')) return 'datalog';
  if (lower.endsWith('.toml')) return 'toml';
  if (lower.endsWith('.yaml') || lower.endsWith('.yml')) return 'yaml';
  if (lower.endsWith('.json')) return 'json';
  if (lower.endsWith('.sql')) return 'sql';
  if (lower.endsWith('.py') || lower.endsWith('.rb') || lower.endsWith('.sh') || lower.endsWith('.zsh') || lower.endsWith('.jl') || lower.endsWith('.nix') || lower.endsWith('.ex') || lower.endsWith('.exs') || lower === 'gemfile') return 'hash';
  if (lower.endsWith('.hs') || lower.endsWith('.lean') || lower.endsWith('.lua')) return 'dash';
  if (lower.endsWith('.erl') || lower.endsWith('.pro') || lower.endsWith('.pl')) return 'percent';
  if (lower.endsWith('.ml') || lower.endsWith('.mli')) return 'ml';
  if (langId === 'datalog') return 'datalog';
  if (langId === 'sql') return 'sql';
  return 'code';
}

function tokenizeLine(line: string, mode: LangMode, inBlockComment: boolean): { html: string; inBlockComment: boolean } {
  let out = '';
  let i = 0;
  const n = line.length;

  if (inBlockComment) {
    const closeToken = mode === 'ml' ? '*)' : '*/';
    const end = line.indexOf(closeToken);
    if (end === -1) {
      return { html: `<span class="tok-cm">${escHtml(line)}</span>`, inBlockComment: true };
    }
    out += `<span class="tok-cm">${escHtml(line.slice(0, end + 2))}</span>`;
    i = end + 2;
    inBlockComment = false;
  }

  // TOML / YAML key-value fast path at start of line
  if (mode === 'toml' && i === 0) {
    const sec = line.match(/^(\s*)(\[+[^\]]+\]+)(.*)$/);
    if (sec) {
      return {
        html: `${escHtml(sec[1] ?? '')}<span class="tok-ty">${escHtml(sec[2] ?? '')}</span>${tokenizeLine(sec[3] ?? '', mode, false).html}`,
        inBlockComment: false,
      };
    }
  }
  if ((mode === 'toml' || mode === 'yaml') && i === 0) {
    const kv = line.match(/^(\s*)([A-Za-z0-9_.-]+)(\s*[=:])(.*)$/);
    if (kv && !line.trimStart().startsWith('#')) {
      return {
        html: `${escHtml(kv[1] ?? '')}<span class="tok-pr">${escHtml(kv[2] ?? '')}</span><span class="tok-op">${escHtml(kv[3] ?? '')}</span>${tokenizeLine(kv[4] ?? '', mode, false).html}`,
        inBlockComment: false,
      };
    }
  }

  while (i < n) {
    const ch = line[i]!;
    const next = line[i + 1] ?? '';

    // Line comments
    if (
      (ch === '/' && next === '/' && mode !== 'toml' && mode !== 'yaml' && mode !== 'json') ||
      (ch === '#' && (mode === 'hash' || mode === 'toml' || mode === 'yaml')) ||
      (ch === '-' && next === '-' && (mode === 'sql' || mode === 'dash')) ||
      (ch === '%' && (mode === 'datalog' || mode === 'percent'))
    ) {
      out += `<span class="tok-cm">${escHtml(line.slice(i))}</span>`;
      break;
    }

    // Block comments /* ... */ or (* ... *)
    if ((ch === '/' && next === '*') || (mode === 'ml' && ch === '(' && next === '*')) {
      const closeToken = mode === 'ml' ? '*)' : '*/';
      const end = line.indexOf(closeToken, i + 2);
      if (end === -1) {
        out += `<span class="tok-cm">${escHtml(line.slice(i))}</span>`;
        inBlockComment = true;
        break;
      }
      out += `<span class="tok-cm">${escHtml(line.slice(i, end + 2))}</span>`;
      i = end + 2;
      continue;
    }

    // Strings: "...", '...', `...`
    if (ch === '"' || ch === '`' || (ch === "'" && mode !== 'code' && mode !== 'ml')) {
      let j = i + 1;
      while (j < n) {
        if (line[j] === '\\') {
          j += 2;
          continue;
        }
        if (line[j] === ch) {
          j++;
          break;
        }
        j++;
      }
      const lit = line.slice(i, j);
      // JSON property keys: "key":
      if (mode === 'json' && ch === '"' && /^\s*:/.test(line.slice(j))) {
        out += `<span class="tok-pr">${escHtml(lit)}</span>`;
      } else {
        out += `<span class="tok-st">${escHtml(lit)}</span>`;
      }
      i = j;
      continue;
    }

    // Single-quoted strings in code when >1 char or closed cleanly (skip Rust lifetimes like 'static)
    if (ch === "'" && mode === 'code') {
      const m = line.slice(i).match(/^'(?:\\.|[^'\\])'/);
      if (m) {
        out += `<span class="tok-st">${escHtml(m[0])}</span>`;
        i += m[0].length;
        continue;
      }
      const life = line.slice(i).match(/^'[a-zA-Z_][a-zA-Z0-9_]*/);
      if (life) {
        out += `<span class="tok-at">${escHtml(life[0])}</span>`;
        i += life[0].length;
        continue;
      }
    }

    // Attributes / decorators / Zig builtins (@import, #[derive(...)])
    if (ch === '@' || (ch === '#' && next === '[')) {
      const m = ch === '@'
        ? line.slice(i).match(/^@[A-Za-z_][A-Za-z0-9_]*/)
        : line.slice(i).match(/^#\[[^\]]*\]/);
      if (m) {
        out += `<span class="tok-at">${escHtml(m[0])}</span>`;
        i += m[0].length;
        continue;
      }
    }

    // Numbers
    if (/[0-9]/.test(ch) && (i === 0 || !/[A-Za-z0-9_]/.test(line[i - 1]!))) {
      const m = line.slice(i).match(/^(?:0x[0-9a-fA-F_]+|0b[01_]+|\d[\d_]*(?:\.\d[\d_]*)?)/);
      if (m) {
        out += `<span class="tok-nu">${escHtml(m[0])}</span>`;
        i += m[0].length;
        continue;
      }
    }

    // Identifiers, keywords, types, Datalog predicates & variables
    if (/[A-Za-z_$]/.test(ch)) {
      let j = i + 1;
      while (j < n && /[A-Za-z0-9_$]/.test(line[j]!)) j++;
      const word = line.slice(i, j);
      const after = line.slice(j);

      if (mode === 'datalog') {
        if (after[0] === ':' && after[1] !== '-') {
          // Namespace prefix like rust: or ts: or sql:
          out += `<span class="tok-at">${escHtml(word)}</span>`;
        } else if (after[0] === '(') {
          out += `<span class="tok-fn">${escHtml(word)}</span>`;
        } else if (/^[A-Z_]/.test(word)) {
          out += `<span class="tok-ty">${escHtml(word)}</span>`;
        } else {
          out += `<span class="tok-kw">${escHtml(word)}</span>`;
        }
      } else if (mode === 'sql' && KW_RE.test(word.toLowerCase())) {
        out += `<span class="tok-kw">${escHtml(word)}</span>`;
      } else if (KW_RE.test(word)) {
        out += `<span class="tok-kw">${escHtml(word)}</span>`;
      } else if (TYPE_RE.test(word) || (/^[A-Z][A-Za-z0-9_]*$/.test(word) && after[0] !== '(')) {
        out += `<span class="tok-ty">${escHtml(word)}</span>`;
      } else if (after[0] === '(' || (after[0] === '!' && after[1] === '(')) {
        out += `<span class="tok-fn">${escHtml(word)}</span>`;
      } else {
        out += escHtml(word);
      }
      i = j;
      continue;
    }

    // Operators / punctuation
    if (':-!=>|<&+-*/~'.includes(ch)) {
      const op = line.slice(i).match(/^(?::-|=>|->|::|!=|==|<=|>=|\|\||&&|[!?:=<>+\-*/~])/)?.[0] ?? ch;
      out += `<span class="tok-op">${escHtml(op)}</span>`;
      i += op.length;
      continue;
    }

    out += escHtml(ch);
    i++;
  }

  return { html: out, inBlockComment };
}

export function highlightCode(
  source: string,
  filename: string,
  langId: string,
  sevByLine: Map<number, string>,
  focusedLine: number | null,
): string {
  const mode = detectMode(filename, langId);
  const lines = source.split('\n');
  let inBlock = false;
  const rendered: string[] = [];

  for (let idx = 0; idx < lines.length; idx++) {
    const lineNo = idx + 1;
    const res = tokenizeLine(lines[idx] ?? '', mode, inBlock);
    inBlock = res.inBlockComment;
    const sev = sevByLine.get(lineNo);
    const cls =
      'cline' +
      (sev === 'error' ? ' cline-err' : sev === 'warning' ? ' cline-warn' : '') +
      (focusedLine === lineNo ? ' cline-focus' : '');
    rendered.push(`<span class="${cls}">${res.html || ' '}</span>`);
  }

  return rendered.join('\n');
}

export function highlightSnippet(source: string, filename = 'rule.dl', langId = 'datalog'): string {
  return highlightCode(source, filename, langId, new Map(), null);
}
