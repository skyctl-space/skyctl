// Weight report: HTML + CSS + JS per page (raw and gzip), and images per page in three scenarios.
import fs from 'node:fs'; import path from 'node:path'; import zlib from 'node:zlib';
const dist = path.resolve(path.dirname(decodeURIComponent(new URL(import.meta.url).pathname)), '..', 'dist');
const walk = (d) => fs.readdirSync(d, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? walk(path.join(d, e.name)) : [path.join(d, e.name)]));
const size = (f) => fs.statSync(path.join(dist, f)).size; const gz = (f) => zlib.gzipSync(fs.readFileSync(path.join(dist, f)), { level: 9 }).length;
const kb = (n) => (n / 1024).toFixed(1).padStart(7);
const css = 'site.css', js = 'site.js';
console.log('page'.padEnd(22), 'html KB', ' +css+js', ' total raw', ' gzip', '| images (KB): phone AVIF / desktop AVIF / worst JPEG');
for (const f of walk(dist).filter((f) => f.endsWith('.html')).map((f) => path.relative(dist, f)).sort()) {
  const h = fs.readFileSync(path.join(dist, f), 'utf8');
  const raw = size(f) + size(css) + size(js); const z = gz(f) + gz(css) + gz(js);
  // each <picture>: AVIF candidates
  const pics = [...h.matchAll(/<source type="image\/avif" srcset="([^"]+)"/g)].map((m) => m[1].split(',').map((c) => c.trim().split(' ')[0]));
  const jp = [...h.matchAll(/<img[^>]* srcset="([^"]+)"/g)].map((m) => m[1].split(',').map((c) => c.trim().split(' ')[0]));
  const sum = (lists, pick) => lists.reduce((a, l) => a + size(pick(l).replace(/^\//, '').split('?')[0]), 0);
  const phone = sum(pics, (l) => l[0]) ; const desk = sum(pics, (l) => l[l.length - 1]); const jpeg = sum(jp, (l) => l[l.length - 1]);
  console.log(f.padEnd(22), kb(size(f)), kb(raw - size(f)), kb(raw), kb(z), '|', kb(phone), kb(desk), kb(jpeg));
}
const fonts = walk(path.join(dist, 'fonts')).filter((f) => f.endsWith('.woff2')).reduce((a, f) => a + fs.statSync(f).size, 0);
console.log('\nfonts (woff2, all five files, loaded as used):', kb(fonts), 'KB');
