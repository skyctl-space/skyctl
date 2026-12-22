// node tools/features-check.mjs [path to the project checkout]
// Every "docs" entry of src/data/features.json must be a file of the project, and every #anchor a heading of that page
// (slugged as the manual does). Read-only. Without a checkout it says so and exits 0; with one, a miss exits 1.
import fs from 'node:fs'; import path from 'node:path';
const root = path.resolve(path.dirname(decodeURIComponent(new URL(import.meta.url).pathname)), '..');
const repo = process.argv[2] || process.env.SKYCTL_REPO || path.resolve(root, '..', '..');
const data = JSON.parse(fs.readFileSync(path.join(root, 'src/data/features.json'), 'utf8'));
if (!fs.existsSync(path.join(repo, 'mkdocs.yml'))) { console.log(`no project checkout at ${repo}: nothing checked`); process.exit(0); }
const slug = (h) => h.trim().toLowerCase().replace(/[`*_]/g, '').replace(/[^\w\s-]/g, '').trim().replace(/[\s-]+/g, '-');
const heads = {}; const bad = []; let n = 0;
for (const f of data.features) for (const d of f.docs) {
  n++; const [p, a] = d.split('#'); const file = path.join(repo, p);
  if (!fs.existsSync(file)) { bad.push(`${f.id}: ${p} does not exist`); continue; }
  if (!a) continue;
  heads[p] ??= new Set(fs.readFileSync(file, 'utf8').split('\n').filter((l) => /^#{1,6}\s/.test(l)).map((l) => slug(l.replace(/^#+\s+/, ''))));
  if (!heads[p].has(a)) bad.push(`${f.id}: ${p} has no heading #${a}`);
}
const ids = new Set(data.groups.map((g) => g.id));
for (const f of data.features) if (!ids.has(f.group)) bad.push(`${f.id}: unknown group ${f.group}`);
console.log(`${data.features.length} features, ${data.features.filter((f) => f.star).length} starred, ${data.groups.length} groups; ${n} document references checked against ${repo}: ${bad.length} problems`);
bad.forEach((b) => console.log('  ' + b)); process.exit(bad.length ? 1 : 0);
