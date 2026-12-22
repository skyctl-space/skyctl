import { createRequire } from 'node:module'; import fs from 'node:fs'; import path from 'node:path';
const root = path.resolve(path.dirname(decodeURIComponent(new URL(import.meta.url).pathname)), '..');
const sharp = createRequire(path.join(root, 'tools/package.json'))('sharp');
const [name, h] = [process.argv[2], parseInt(process.argv[3] || '1600')];
const f = path.join(root, process.env.SHOTS || 'shots', name + '.png'); const m = await sharp(f).metadata();
fs.mkdirSync(path.join(root, (process.env.SHOTS || 'shots') + '/slices'), { recursive: true });
let i = 0; for (let y = 0; y < m.height; y += h, i++) await sharp(f).extract({ left: 0, top: y, width: m.width, height: Math.min(h, m.height - y) }).toFile(path.join(root, (process.env.SHOTS || 'shots') + '/slices', `${name}-${i}.png`));
console.log(i);
