/**
 * What semguard reads and ships, said once for the page and llms.txt: its languages, and how
 * many rules its packs have. A test counts the rules in `packs/<pack>/rules` and keeps the count true.
 */
export const LANGUAGES = [
  'Rust',
  'TypeScript',
  'Swift',
  'C#',
  'Python',
  'Go',
  'Java',
  'PHP',
  'Ruby',
  'Bash',
  'Kotlin',
  'OCaml',
  'Erlang',
  'Elixir',
  'Haskell',
  'Lean',
];

/** Every rule of every pack semguard ships. */
export const RULES = 425;

/** `Rust, TypeScript, Swift, C#, Python, Go and Java`, with `and` or `or` before the last. */
export function languageList(last: 'and' | 'or' = 'and'): string {
  return `${LANGUAGES.slice(0, -1).join(', ')} ${last} ${LANGUAGES.at(-1)}`;
}
