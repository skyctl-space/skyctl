// Renders shots/ from the pages: every device frame in the night theme and in the red theme (-red), the phones one by one.
// Usage: PLAYWRIGHT_BROWSERS_PATH=<dir> node shots.mjs <path to web/> [page ...]   (playwright is taken from web/node_modules)
import fs from 'node:fs'; import path from 'node:path'; import { pathToFileURL, fileURLToPath } from 'node:url'
const here = path.dirname(fileURLToPath(import.meta.url))
const web = process.argv[2] ?? path.join(here, '..', '..', '..', 'web')
const only = process.argv.slice(3)
const { chromium } = await import(pathToFileURL(path.join(web, 'node_modules', 'playwright', 'index.mjs')).href)
const list = fs.readFileSync(path.join(here, 'shots.txt'), 'utf8').trim().split('\n').map((l) => l.split(' ')[0])
fs.mkdirSync(path.join(here, 'shots'), { recursive: true })
const b = await chromium.launch(); const p = await b.newPage({ viewport: { width: 1500, height: 1000 } })
p.on('pageerror', (e) => console.log('ERR', e.message))
for (const file of list) {
  if (only.length && !only.some((o) => file.startsWith(o))) continue
  for (const red of [false, true]) {
    await p.goto('about:blank'); await p.goto(pathToFileURL(path.join(here, file + '.html')).href + (red ? '#red' : '')); await p.waitForTimeout(300)
    await p.evaluate(() => { document.body.classList.remove('shownew'); document.querySelectorAll('.toggle-red,.toggle-new').forEach((e) => e.remove()) })
    const devs = p.locator('.dev'); const k = await devs.count()
    for (let i = 0; i < k; i++) {
      const phone = await devs.nth(i).evaluate((e) => e.classList.contains('phone'))
      const name = `${file}-${phone ? 'phone-' : ''}${i + 1}${red ? '-red' : ''}.png`
      await devs.nth(i).screenshot({ path: path.join(here, 'shots', name) })
    }
  }
}
await b.close()
