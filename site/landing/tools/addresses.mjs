// node tools/addresses.mjs  (or ./build.sh --check-addresses): fetches every address that depends on the migration and says which answer now.
import fs from 'node:fs'; import path from 'node:path';
const root = path.resolve(path.dirname(decodeURIComponent(new URL(import.meta.url).pathname)), '..');
const cfg = JSON.parse(fs.readFileSync(path.join(root, 'site.config.json'), 'utf8'));
const urls = new Set();
for (const f of fs.readdirSync(path.join(root, 'dist'), { recursive: true }).filter((f) => f.endsWith('.html')))
  for (const m of fs.readFileSync(path.join(root, 'dist', f), 'utf8').matchAll(/href="(https:\/\/[^"]+)"/g)) if (m[1].startsWith(cfg.repo) || m[1].startsWith(cfg.projectBase)) urls.add(m[1]);
for (const u of [(cfg.aptBase || cfg.projectBase) + '/skyctl.gpg', (cfg.aptBase || cfg.projectBase) + '/dists/stable/InRelease', cfg.projectBase + '/manual/']) urls.add(u);
let ok = 0, bad = 0;
for (const u of [...urls].sort()) {
  let st; try { const r = await fetch(u, { redirect: 'follow', signal: AbortSignal.timeout(15000) }); st = r.status; } catch (e) { st = 'ERR ' + (e.cause?.code || e.message); }
  const good = st === 200; good ? ok++ : bad++; console.log(`${good ? 'ANSWERS' : 'NOT YET'}  ${String(st).padEnd(10)} ${u}`);
}
console.log(`\n${ok} answer, ${bad} do not. Safe to publish when every line says ANSWERS.`);
