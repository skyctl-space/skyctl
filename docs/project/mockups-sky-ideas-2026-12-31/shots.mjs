// Renders shots/ from the pages: each framed device or panel, in the night theme and (for the pages listed in RED) the strict red theme.
// Usage: PLAYWRIGHT_BROWSERS_PATH=<dir> node shots.mjs <path to web/>   (playwright is taken from web/node_modules)
import path from 'node:path'; import { pathToFileURL, fileURLToPath } from 'node:url'
const here = path.dirname(fileURLToPath(import.meta.url))
const web = process.argv[2] ?? path.join(here, '..', '..', '..', 'web')
const { chromium } = await import(pathToFileURL(path.join(web, 'node_modules', 'playwright', 'index.mjs')).href)
const PAGES = ['01-night-strip', '02-where-to-look', '03-coming-up', '04-moon-terminator', '05-sky-darkness', '06-detail-hint']
const RED = ['01-night-strip', '02-where-to-look', '03-coming-up', '04-moon-terminator', '05-sky-darkness', '06-detail-hint']
const b = await chromium.launch(); const p = await b.newPage({ viewport: { width: 1300, height: 900 } })
for (const name of PAGES) {
  for (const red of RED.includes(name) ? [false, true] : [false]) {
    await p.goto('about:blank'); await p.goto(pathToFileURL(path.join(here, name + '.html')).href + (red ? '#red' : '')); await p.waitForTimeout(300)
    await p.evaluate(() => { document.body.classList.remove('shownew'); document.querySelectorAll('.toggle-red,.toggle-new').forEach((e) => e.remove()) })
    const items = p.locator('.dev, .sph, .anat, .setdlg'); const k = await items.count()
    for (let i = 0; i < k; i++) await items.nth(i).screenshot({ path: path.join(here, 'shots', `${name}-${i + 1}${red ? '-red' : ''}.png`) })
  }
}
await b.close()
