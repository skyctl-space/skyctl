// The host keeps files for hours under the same name, so a new page could be drawn with the old stylesheet.
// Every asset that changes in place is asked for as name?v=<hash of its content>.
import fs from 'node:fs';
import path from 'node:path';
import { createHash } from 'node:crypto';

// A root-relative (or, for the share card, absolute) address of an asset, with or without a ?v= already on it.
export const ASSET = /\/(site\.css|site\.js|imager\.css|favicon\.svg|apple-touch-icon\.png|og-image\.jpg|img\/[\w.-]+\.(?:avif|webp|jpg|png))(\?v=[0-9a-f]+)?(?=["' ,])/g;
export const hashOf = (file) => createHash('sha256').update(fs.readFileSync(file)).digest('hex').slice(0, 10);

// Pictures are only there after `./build.sh --images`; a preview build without them keeps the plain address.
export function versioner(dist) {
  const seen = new Map();
  const hash = (name) => {
    if (!seen.has(name)) { const f = path.join(dist, name); seen.set(name, fs.existsSync(f) ? hashOf(f) : ''); }
    return seen.get(name);
  };
  return (html) => html.replace(ASSET, (all, name) => (hash(name) ? `/${name}?v=${hash(name)}` : all));
}
