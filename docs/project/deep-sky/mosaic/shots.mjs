// Renders shots/ from the pages: each device frame at its size, the phones, and the red theme of the first frames of some pages.
// Usage: PLAYWRIGHT_BROWSERS_PATH=<dir> node shots.mjs <path to web/> [page ...]   (playwright is taken from web/node_modules)
import fs from 'node:fs'; import path from 'node:path'; import { pathToFileURL, fileURLToPath } from 'node:url'
const here = path.dirname(fileURLToPath(import.meta.url))
const web = process.argv[2] ?? path.join(here, '..', '..', '..', '..', 'web')
const only = process.argv.slice(3)
const { chromium } = await import(pathToFileURL(path.join(web, 'node_modules', 'playwright', 'index.mjs')).href)
const list = fs.readFileSync(path.join(here, 'shots.txt'), 'utf8').trim().split('\n').map((l) => l.split(' '))
const RED = ['01-frame-mosaic', '03-run-mosaic']
fs.mkdirSync(path.join(here, 'shots'), { recursive: true })
const b = await chromium.launch(); const p = await b.newPage({ viewport: { width: 1500, height: 1000 } })
for (const [name] of list) {
  const [file, part] = name.split('#')
  if (only.length && !only.some((o) => file.startsWith(o))) continue
  for (const red of part ? [false] : [false, ...(RED.includes(file) ? [true] : [])]) {
    await p.goto('about:blank'); await p.goto(pathToFileURL(path.join(here, file + '.html')).href + (red ? '#red' : '')); await p.waitForTimeout(300)
    await p.evaluate(() => { document.body.classList.remove('shownew'); document.querySelectorAll('.toggle-red,.toggle-new').forEach((e) => e.remove()) })
    if (part === 'phones') { const ph = p.locator('.dev.phone'); for (let i = 0; i < await ph.count(); i++) await ph.nth(i).screenshot({ path: path.join(here, 'shots', `${file}-phone-${i + 1}.png`) }); continue }
    const devs = p.locator('.dev:not(.phone)'); const k = await devs.count()
    for (let i = 0; i < k; i++) {
      if (red && i > 0) continue
      await devs.nth(i).screenshot({ path: path.join(here, 'shots', `${file}-${i + 1}${red ? '-red' : ''}.png`) })
    }
  }
}
await b.close()
