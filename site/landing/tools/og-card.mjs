// Draws the share card (1200x630) in WebKit with the site's own fonts and colours, into src/img-src/og-card.png;
// ./build.sh --images turns that into og-image.jpg. The headline is read from the built home page, so build first:
//   ./build.sh && PLAYWRIGHT_BROWSERS_PATH=<dir> node tools/og-card.mjs && ./build.sh --images
// Run it again when the headline, the mark or the picture changes. SITE_OUT and SKYCTL_WEB_DIR as elsewhere.
import { createRequire } from 'node:module'; import fs from 'node:fs'; import path from 'node:path'; import { fileURLToPath } from 'node:url';
const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const require = createRequire(path.join(process.env.SKYCTL_WEB_DIR || path.join(root, '..', '..', 'web'), 'package.json'));
const { webkit } = require('@playwright/test');
const read = (f) => fs.readFileSync(path.join(root, f));
const uri = (f, type) => `data:${type};base64,${read(f).toString('base64')}`;
const home = fs.readFileSync(path.resolve(root, process.env.SITE_OUT || 'dist', 'index.html'), 'utf8');
const headline = home.match(/<h1>([\s\S]*?)<\/h1>/)[1];
const font = (family, weight, file) => `@font-face{font-family:"${family}";font-weight:${weight};src:url(${uri('src/static/fonts/' + file, 'font/woff2')}) format("woff2")}`;
const html = `<!doctype html><meta charset="utf-8"><style>
${font('Newsreader', 500, 'newsreader-latin-500-normal.woff2')}
${font('Hanken Grotesk', 400, 'hanken-grotesk-latin-400-normal.woff2')}
body{margin:0;width:1200px;height:630px;background:#0E0C0B;color:#F3EBE2;position:relative;overflow:hidden;font-family:"Hanken Grotesk"}
.brand{position:absolute;left:64px;top:60px;display:flex;align-items:center;gap:14px;font:500 46px/1 "Newsreader"}
.brand img{width:46px;height:46px}
h1{position:absolute;left:64px;top:158px;width:500px;margin:0;font:500 56px/1.1 "Newsreader";letter-spacing:-.02em;text-wrap:balance}
p{position:absolute;left:64px;bottom:62px;width:500px;margin:0;font-size:25px;line-height:1.5;color:#B9ADA2}
.shot{position:absolute;right:44px;top:115px;width:560px;border:2px solid #8E8379;border-radius:10px;display:block}
</style>
<div class="brand"><img src="${uri('src/mark.svg', 'image/svg+xml')}" alt="">SkyCtl</div>
<h1>${headline}</h1>
<p>Open source. Run it from a phone, script it, or let an AI help.</p>
<img class="shot" src="${uri('src/img-src/section-prominence-view.png', 'image/png')}" alt="">`;
const b = await webkit.launch();
const p = await (await b.newContext({ viewport: { width: 1200, height: 630 } })).newPage();
await p.setContent(html);
await p.evaluate(() => document.fonts.ready);
if (!(await p.evaluate(() => document.fonts.check('500 56px Newsreader') && document.fonts.check('25px "Hanken Grotesk"')))) throw new Error('the fonts did not load');
await p.screenshot({ path: path.join(root, 'src', 'img-src', 'og-card.png') });
await b.close();
