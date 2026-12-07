import { detectFileLang } from './repo.ts';

export function diagnosticLanguage(file: string): string {
  return detectFileLang(file) ?? 'other';
}

/** No selected languages means all, not an empty diagnostic view. */
export function toggleDiagnosticLanguage(selected: ReadonlySet<string>, language: string): Set<string> {
  if (!language) return new Set();
  const next = new Set(selected);
  if (next.has(language)) next.delete(language);
  else next.add(language);
  return next;
}

export function filterDiagnosticLanguages<T extends { file: string }>(diagnostics: T[], selected: ReadonlySet<string>): T[] {
  return diagnostics.filter(diagnostic => selected.size === 0 || selected.has(diagnosticLanguage(diagnostic.file)));
}
