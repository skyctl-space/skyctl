// Screenshots at 390 and 1280, horizontal overflow check, axe-core, third-party request check.
import { createRequire } from 'node:module'; import fs from 'node:fs'; import path from 'node:path';
import { fileURLToPath } from 'node:url';
const here = path.dirname(fileURLToPath(import.meta.url)); const root = path.join(here, '..');
const require = createRequire(path.join(process.env.SKYCTL_WEB_DIR || path.join(here, '..', '..', '..', 'web'), 'package.json'));
const { webkit: chromium } = require('@playwright/test');
const axeSrc = fs.readFileSync(path.join(here, 'node_modules/axe-core/axe.min.js'), 'utf8');
const { serve } = await import('./serve.mjs');
const { srv, port } = await serve(path.join(root, process.env.DIST || 'dist'));
const pages = (process.env.PAGES || '/,/features/,/tinkerers/,/how-it-works/,/solar/,/moon/,/planetary/,/deep-sky/,/install/,/hardware/,/404.html').split(',');
fs.mkdirSync(path.join(root, process.env.SHOTS || 'shots'), { recursive: true });
const browser = await chromium.launch();
const results = [];
for (const [w, h] of [[390, 844], [1280, 900], [320, 700]]) {
  const ctx = await browser.newContext({ viewport: { width: w, height: h } });
  for (const p of pages) {
    const page = await ctx.newPage(); const ext = [];
    page.on('request', (r) => { if (!r.url().startsWith(`http://127.0.0.1:${port}`) && !r.url().startsWith('data:')) ext.push(r.url()); });
    console.error('go', w, p); await page.goto(`http://127.0.0.1:${port}${p}`, { waitUntil: 'load', timeout: 30000 });
    await page.evaluate(() => document.querySelectorAll('img[loading=lazy]').forEach((i) => { i.loading = 'eager'; }));
    await page.evaluate(() => Promise.all([...document.images].map((i) => i.complete ? 0 : new Promise((r) => { i.onload = i.onerror = r; })))); await page.waitForTimeout(300);
    console.error('loaded'); const over = await page.evaluate(() => ({ sw: document.documentElement.scrollWidth, cw: document.documentElement.clientWidth, wide: [...document.querySelectorAll('body *')].filter((e) => e.getBoundingClientRect().right > document.documentElement.clientWidth + 1 && !e.closest('.cmd') && getComputedStyle(e).position !== 'absolute').slice(0, 3).map((e) => e.tagName + '.' + e.className) }));
    console.error('over'); let ax = null;
    if (w !== 320 && !process.env.NOAXE) { await page.addScriptTag({ content: axeSrc }); console.error('axe injected'); ax = await page.evaluate(async () => { const r = await axe.run(document, { runOnly: (window.__tags || ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'best-practice']), iframes: false, resultTypes: ['violations'] }); return r.violations.map((v) => ({ id: v.id, impact: v.impact, n: v.nodes.length, sample: v.nodes.slice(0, 2).map((n) => n.target.join(' ') + ' :: ' + (n.failureSummary || '').split('\n')[1]) })); }); }
    console.error('axe'); if (w !== 320) await page.screenshot({ path: path.join(root, process.env.SHOTS || 'shots', `${p === '/' ? 'home' : p.replace(/[\/.]/g, '_').replace(/^_|_$/g, '')}-${w}.png`), fullPage: true });
    results.push({ w, p, overflow: over.sw > over.cw, over, ext, ax });
    await page.close();
  }
  await ctx.close();
}
await browser.close(); srv.close();
for (const r of results) {
  console.log(`${r.w} ${r.p}  overflow=${r.overflow ? 'YES ' + JSON.stringify(r.over) : 'no'}  external=${r.ext.length}  axe=${r.ax ? r.ax.length : '-'}`);
  if (r.ax) r.ax.forEach((v) => console.log('   ', v.id, v.impact, v.n, JSON.stringify(v.sample)));
}
fs.writeFileSync(path.join(root, process.env.SHOTS || 'shots', 'results.json'), JSON.stringify(results, null, 1));
