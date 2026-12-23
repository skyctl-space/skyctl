// Renders shots/ from the pages: each device frame at 1180 x 820, the flow board whole, and the red theme of two pages.
// Usage: PLAYWRIGHT_BROWSERS_PATH=<dir> node shots.mjs <path to web/>   (playwright is taken from web/node_modules)
import fs from 'node:fs'; import path from 'node:path'; import { pathToFileURL, fileURLToPath } from 'node:url'
const here = path.dirname(fileURLToPath(import.meta.url))
const web = process.argv[2] ?? path.join(here, '..', '..', '..', '..', 'web')
const { chromium } = await import(pathToFileURL(path.join(web, 'node_modules', 'playwright', 'index.mjs')).href)
const list = fs.readFileSync(path.join(here, 'shots.txt'), 'utf8').trim().split('\n').map((l) => l.split(' '))
const b = await chromium.launch(); const p = await b.newPage({ viewport: { width: 1240, height: 900 } })
for (const [name, n] of list) {
  for (const red of n === '0' ? [false] : [false, ...(['02-targets-list', '05-frame'].includes(name) ? [true] : [])]) {
    await p.goto('about:blank'); await p.goto(pathToFileURL(path.join(here, name + '.html')).href + (red ? '#red' : '')); await p.waitForTimeout(300)
    await p.evaluate(() => { document.body.classList.remove('shownew'); document.querySelectorAll('.toggle-red,.toggle-new').forEach((e) => e.remove()) })
    if (n === '0') { await p.locator('.boardw').screenshot({ path: path.join(here, 'shots', name + '.png') }); continue }
    const devs = p.locator('.dev'); const k = await devs.count()
    for (let i = 0; i < k; i++) await devs.nth(i).screenshot({ path: path.join(here, 'shots', `${name}${k > 1 ? '-' + (i + 1) : ''}${red ? '-red' : ''}.png`) })
  }
}
await b.close()
