import rubrics from './rubrics.json';
import { esc } from './html.ts';

export function rubricSection() {
  const rows = rubrics.map(({label, desc, lang, id}) => `<tr>
    <th scope="row"><a href="/try?lang=${lang}&amp;example=${id}">${esc(label)}</a><span>${esc(desc)}</span></th>
    <td>✓</td><td>—</td>
  </tr>`);
  return `<section class="showcase" id="rubrics" aria-labelledby="rubric-title">
    <h2 id="rubric-title">Guardrails for anything</h2>
    <p>SemGuard complements your linters and type checkers by checking the rules specific to your project.</p>
    <table class="rubrics" aria-labelledby="rubric-title" aria-describedby="rubric-key">
      <thead><tr><th scope="col">Rubric</th><th scope="col">SemGuard</th><th scope="col">Your linter</th></tr></thead>
      <tbody>${rows.join('')}</tbody>
    </table>
    <p id="rubric-key" class="method">✓ Try the rule in the playground. — Not usually checked by default; linter rules and plugins vary. Design and readability checks flag code for review.</p>
  </section>`;
}
