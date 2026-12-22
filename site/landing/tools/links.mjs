// Internal link checker: every root-relative href/src/srcset in dist/ must resolve to a file, and every #fragment to an id on its page. External links are listed.
import fs from 'node:fs'; import path from 'node:path';
const dist = path.resolve(path.dirname(decodeURIComponent(new URL(import.meta.url).pathname)), '..', 'dist');
const walk = (d) => fs.readdirSync(d, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? walk(path.join(d, e.name)) : [path.join(d, e.name)]));
const htmls = walk(dist).filter((f) => f.endsWith('.html'));
const ids = {}; for (const f of htmls) ids[f] = new Set([...fs.readFileSync(f, 'utf8').matchAll(/\sid="([^"]+)"/g)].map((m) => m[1]));
const bad = []; const ext = new Map(); let n = 0;
const resolve = (u) => { let p = u.split('#')[0].split('?')[0]; let f = path.join(dist, p); if (p.endsWith('/')) f = path.join(f, 'index.html'); return f; };
for (const f of htmls) {
  const s = fs.readFileSync(f, 'utf8');
  const refs = [...s.matchAll(/\s(?:href|src|content)="([^"]+)"/g)].map((m) => m[1]).filter((u) => !/^#[0-9A-Fa-f]{6}$/.test(u));
  for (const m of s.matchAll(/srcset="([^"]+)"/g)) m[1].split(',').forEach((c) => refs.push(c.trim().split(/\s+/)[0]));
  for (const u of refs) {
    if (/^(mailto:|data:)/.test(u)) continue;
    if (/^https?:\/\//.test(u)) { if (!u.startsWith('http://www.w3.org') ) { ext.set(u, (ext.get(u) || 0) + 1); } continue; }
    if (u.startsWith('#')) { n++; if (!ids[f].has(u.slice(1))) bad.push(`${path.relative(dist, f)}: ${u}`); continue; }
    if (!u.startsWith('/')) { if (/^[a-z-]+$/.test(u) || u.includes(' ') || u.includes('.')===false) continue; bad.push(`${path.relative(dist, f)}: relative ${u}`); continue; }
    n++; const t = resolve(u);
    if (!fs.existsSync(t)) { bad.push(`${path.relative(dist, f)}: ${u} -> missing`); continue; }
    const h = u.split('#')[1]; if (h && t.endsWith('.html') && !ids[t].has(h)) bad.push(`${path.relative(dist, f)}: ${u} -> no id #${h}`);
  }
}
console.log(`checked ${n} internal references in ${htmls.length} pages: ${bad.length} problems`); bad.forEach((b) => console.log('  ' + b));
console.log('\nexternal links (not fetched):'); [...ext.keys()].sort().forEach((u) => console.log('  ' + u));
const orphan = walk(dist).filter((f) => /\.(woff2|jpg|avif|webp)$/.test(f)).map((f) => '/' + path.relative(dist, f)).filter((u) => !htmls.concat([path.join(dist, 'site.css')]).some((h) => fs.readFileSync(h, 'utf8').includes(u)));
console.log('\nunreferenced assets:', orphan.length ? orphan.join(' ') : 'none');
