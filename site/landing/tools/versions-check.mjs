// Every stylesheet, script, icon and picture a built page asks for exists and carries ?v=<hash of that file>.
// Run after a full build (./build.sh --images), before publishing: node tools/versions-check.mjs
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { ASSET, hashOf } from '../src/lib/version.mjs';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const dist = path.resolve(root, process.env.SITE_OUT || 'dist');
const walk = (d) => fs.readdirSync(d, { withFileTypes: true }).flatMap((e) => (e.name === '.git' ? [] : e.isDirectory() ? walk(path.join(d, e.name)) : [path.join(d, e.name)]));
const htmls = walk(dist).filter((f) => f.endsWith('.html'));
const bad = new Set(); let n = 0;
for (const f of htmls) {
  for (const [, name, v] of fs.readFileSync(f, 'utf8').matchAll(ASSET)) {
    n++;
    const file = path.join(dist, name);
    const want = fs.existsSync(file) ? `?v=${hashOf(file)}` : null;
    if (!want) bad.add(`${path.relative(dist, f)}: /${name} is missing`);
    else if (v !== want) bad.add(`${path.relative(dist, f)}: /${name}${v || ''} should end in ${want}`);
  }
}
if (!n) bad.add(`no asset address found under ${dist}`);
console.log(`checked ${n} asset addresses in ${htmls.length} pages: ${bad.size} problems`);
bad.forEach((b) => console.log('  ' + b));
process.exit(bad.size ? 1 : 0);
