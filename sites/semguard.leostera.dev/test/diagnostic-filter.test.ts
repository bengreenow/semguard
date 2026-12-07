import { expect, test } from 'bun:test';
import { diagnosticLanguage, filterDiagnosticLanguages, toggleDiagnosticLanguage } from '../src/client/diagnostic-filter.ts';

const diagnostics = [
  {file: 'src/lib.rs', severity: 'error', rule: 'structure/layer-order'},
  {file: 'web/app.tsx', severity: 'warning', rule: 'typescript/no-any'},
  {file: 'tools/run.py', severity: 'error', rule: 'python/unsafe-deserialization'},
  {file: 'wrangler.jsonc', severity: 'warning', rule: 'project/preview'},
  {file: 'AGENTS.md', severity: 'error', rule: 'project/guide'},
  {file: '', severity: 'warning', rule: 'project/global'},
];

test('language selection is multi-select, with All and last-toggle resets', () => {
  let selected = new Set<string>();
  selected = toggleDiagnosticLanguage(selected, 'rust');
  expect([...selected]).toEqual(['rust']);
  selected = toggleDiagnosticLanguage(selected, 'python');
  expect([...selected]).toEqual(['rust', 'python']);
  selected = toggleDiagnosticLanguage(selected, 'rust');
  expect([...selected]).toEqual(['python']);
  expect(toggleDiagnosticLanguage(selected, 'python').size).toBe(0);
  expect(toggleDiagnosticLanguage(selected, '').size).toBe(0);
});

test('diagnostics filter by source language, not their rule pack', () => {
  expect(filterDiagnosticLanguages(diagnostics, new Set(['rust']))).toEqual([diagnostics[0]!]);
  expect(filterDiagnosticLanguages(diagnostics, new Set(['rust', 'python']))).toEqual([diagnostics[0]!, diagnostics[2]!]);
  expect(filterDiagnosticLanguages(diagnostics, new Set(['lua']))).toEqual([]);
});

test('All keeps every diagnostic and unknown or project-wide sites have an Other filter', () => {
  expect(filterDiagnosticLanguages(diagnostics, new Set<string>())).toEqual(diagnostics);
  expect(filterDiagnosticLanguages(diagnostics, new Set(['other']))).toEqual(diagnostics.slice(4));
  expect(diagnosticLanguage('wrangler.jsonc')).toBe('json');
});

test('language and severity filters compose without mutating the original findings', () => {
  const before = JSON.stringify(diagnostics);
  const selected = filterDiagnosticLanguages(diagnostics, new Set(['rust', 'typescript']));
  expect(selected.filter(d => d.severity === 'warning')).toEqual([diagnostics[1]!]);
  expect(JSON.stringify(diagnostics)).toBe(before);
});
