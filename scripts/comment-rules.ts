// Stamps the comment rules every language pack has into a new language's pack, from the
// Swift pack's, with the relation prefix replaced (RFD0016). Commented-out code is
// written per language: its patterns are the language's own.
//
//   node scripts/comment-rules.ts <pack> <prefix>     e.g. go go
import { readdirSync, readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { join } from "node:path";

const [pack, prefix] = process.argv.slice(2);
if (!pack || !prefix) throw new Error("usage: node scripts/comment-rules.ts <pack> <prefix>");
const from = join("packs", "swift", "rules");
const to = join("packs", pack, "rules");
mkdirSync(to, { recursive: true });
const shared = readdirSync(from).filter((f) => f.startsWith("comment-") && f !== "comment-commented-out-code.dl");
for (const file of shared) {
  const rule = readFileSync(join(from, file), "utf8").replaceAll("swift:", `${prefix}:`);
  writeFileSync(join(to, file), rule);
}
console.log(`${shared.length} comment rules in ${to}`);
