// Renders the live overlay mockups (2026-12-31) from the RUNNING app on the simulators: the real screen and the real simulator frame, with the proposed
// layer drawn over them by overlay-mock.js. Not product code.
//
//   SKYCTL_DEV_OVERLAY=1 SKYCTL_TEST_ROUTES=1 ./target/release/skyctl-server --bind 127.0.0.1:18631 --web-dir web/dist --data-dir <tmp> --config-file <tmp>/cfg.json
//   PLAYWRIGHT_BROWSERS_PATH=<dir> node shots.mjs <path to web/> [http://127.0.0.1:18631]
//
// It sets the simulators itself (the simulated mount tracking, the Moon or the planet scene, the profile, the tracker on) and turns the crosshair and
// rings off so that the names are what is seen.
import { createRequire } from 'module'
import fs from 'fs'
import path from 'path'
import { fileURLToPath } from 'url'

const here = path.dirname(fileURLToPath(import.meta.url))
const web = process.argv[2]
const base = process.argv[3] ?? 'http://127.0.0.1:18631'
const require = createRequire(path.join(path.resolve(web), 'package.json'))
const { chromium, request } = require('@playwright/test')
const mock = fs.readFileSync(path.join(here, 'overlay-mock.js'), 'utf8')
const api = await request.newContext({ baseURL: base })
const put = (p, data) => api.put('/api' + p, { data })
const post = (p, data) => api.post('/api' + p, { data })
const wait = (ms) => new Promise((r) => setTimeout(r, ms))
async function until(f, what, ms = 20000) { const t = Date.now(); while (Date.now() - t < ms) { if (await f()) return; await wait(250) } throw new Error('timed out: ' + what) }
const status = async () => (await api.get('/api/status')).json()

// the simulators
await post('/camera/open', { driver: 'simulator', id: 'sim_osc' })
await post('/mount/connect', { driver: 'simulator' })
await post('/mount/tracking', { enabled: true })
const ui = await (await api.get('/api/ui')).json().catch(() => ({}))
await put('/ui', { key: 'display', value: { ...(ui.display ?? {}), crosshair: false, rings: 0, sunOutline: false, sunCentre: false, overlays: true, grid: false, invert: false, tint: 'none', brightness: 1, contrast: 1, gamma: 1, fps: 15 } })

async function scene(profile, sc, zoom, phase, mode) {
  await post('/tracking/stop')
  await put('/profile', { id: profile })
  await put('/camera/control', { id: 'sim_zoom', value: zoom })
  if (phase != null) await put('/camera/control', { id: 'sim_phase', value: phase })
  await put('/camera/control', { id: 'sim_scene', value: 0 })
  await wait(600)
  await put('/camera/control', { id: 'sim_scene', value: sc }) // back to the Moon or the planet: it starts in the middle of the frame
  await wait(2500)
  await post('/tracking/start', { mode })
  await until(async () => { const s = await status(); return s.tracking && !s.tracking.lost && s.sun }, 'the disc tracked')
  await wait(1500)
}

// a waxing Moon lit like the simulator's (about 63 % lit): the features on the terminator then, from the app's own route
async function moonAt() {
  const t0 = Date.UTC(2027, 0, 1) / 1000
  let best = null
  for (let t = t0; t < t0 + 30 * 86400; t += 6 * 3600) {
    const a = await (await api.get(`/api/sky/moon?t=${t}&window_deg=30&limit=60`)).json()
    if (a.moon.waxing && (!best || Math.abs(a.moon.illuminated - 0.63) < Math.abs(best.moon.illuminated - 0.63))) best = a
  }
  return best
}

const T = { transit: '{name} (in front)', shadow: "{name}'s shadow", outside: '{name} · {radii} R' }
const jupiterMoons = (assumed) => [
  { name: 'Io', kind: 'clear', e: 3.6, n: -1.2 },
  { name: 'Europa', kind: 'clear', e: -4.8, n: 1.8 },
  { name: 'Ganymede', kind: 'transit', e: 0.35, n: 0.05 },
  { name: 'Ganymede', kind: 'shadow', e: -0.2, n: 0.08 },
  { name: 'Callisto', kind: 'outside', e: 24, n: -0.6 },
].map((m) => ({ ...m, assumed }))

const b = await chromium.launch()
async function shot(file, vp, theme, draw, before) {
  const ctx = await b.newContext({ viewport: vp, deviceScaleFactor: 2, bypassCSP: true })
  const p = await ctx.newPage()
  await p.goto(base + '/')
  for (let i = 0; i < 2; i++) { const nn = p.getByRole('button', { name: 'Not now' }); if (await nn.isVisible().catch(() => false)) await nn.click(); await wait(400) }
  await p.waitForSelector('.live .zoomed svg[viewBox]')
  await p.evaluate(() => { document.querySelectorAll('[data-testid="moons-overlay"]').forEach((e) => e.remove()) })
  if (theme === 'red') await p.evaluate(() => { document.documentElement.dataset.theme = 'red' })
  if (before) await before(p)
  await wait(1200)
  await p.evaluate(mock)
  await p.evaluate((o) => window.__overlayMock(o), draw)
  await wait(300)
  await p.screenshot({ path: path.join(here, file) })
  console.log(file)
  await ctx.close()
}
const desk = { width: 1280, height: 800 }, phone = { width: 390, height: 844 }

// the Display card's row (o06): the real card, with the proposed rows put in after "Centre dot and arrow"
async function displayRows(p, greyed) {
  await p.getByRole('navigation', { name: 'Picture panels and tools' }).getByRole('button', { name: 'Display' }).click().catch(async () => {
    await p.getByRole('button', { name: 'More tools' }).click(); await p.getByRole('button', { name: 'Display' }).click()
  })
  await p.waitForSelector('text=Centre dot and arrow', { timeout: 10000 }).catch(() => {})
  await p.evaluate((greyed) => {
    const label = [...document.querySelectorAll('label, .switch, div')].find((e) => e.textContent?.trim().startsWith('Crosshair') && e.querySelector('input'))
    if (!label) return
    const row = label.closest('label') ?? label
    const clone = row.cloneNode(true)
    const walk = (n) => { for (const c of n.childNodes) { if (c.nodeType === 3 && c.textContent.trim() === 'Crosshair') c.textContent = 'Names on the picture'; else walk(c) } }
    walk(clone)
    const input = clone.querySelector('input'); input.checked = !greyed; input.disabled = greyed
    clone.style.outline = '2px dashed var(--accent)'; clone.style.outlineOffset = '4px'
    const note = document.createElement('p'); note.className = 'hint-text'
    note.textContent = greyed ? 'Names are for the Moon and the planets: pick the Moon or Planet profile (More \u203a Profile).' : 'Moon: the features near the terminator first. Drawn on the screen only: never in the recording.'
    const seg = document.createElement('div'); seg.setAttribute('style', 'display:flex;gap:0;margin:6px 0 4px;border:1.5px solid var(--control-line);border-radius:10px;overflow:hidden;width:max-content')
    for (const [w, on] of [['Few', true], ['More', false]]) { const s = document.createElement('span'); s.textContent = w; s.setAttribute('style', `padding:0 18px;min-height:40px;display:flex;align-items:center;font-weight:700;${on && !greyed ? 'background:var(--accent);color:var(--accent-ink)' : 'color:' + (greyed ? 'var(--disabled-fg)' : 'var(--fg)')}`); seg.appendChild(s) }
    if (greyed) { seg.style.borderStyle = 'dashed' }
    const anchor = [...document.querySelectorAll('label, div')].find((e) => e.textContent?.trim().startsWith('Centre dot and arrow') && e.querySelector('input'))
    const after = (anchor?.closest('label') ?? anchor ?? row)
    after.after(clone); clone.after(seg); seg.after(note)
    clone.scrollIntoView({ block: 'center' })
  }, greyed)
}

// Moon
await scene('moon', 2, 1.0, 0.3, 'limb')
const moon = await moonAt()
console.log('Moon for the mockups:', new Date(moon.t * 1000).toISOString(), moon.moon, moon.features.length, 'features')
for (const theme of ['night', 'red']) {
  const sfx = theme === 'red' ? '-red' : ''
  await shot(`o01-moon-desktop${sfx}.png`, desk, theme, { body: 'moon', moon, few: false })
  await shot(`o02-moon-phone${sfx}.png`, phone, theme, { body: 'moon', moon, few: true })
}

// (the names are left off in o06: the mock's layer would sit above the card, which the product's layer, inside the picture, does not)
await shot('o06-controls-moon.png', desk, 'night', { body: 'planet', moons: [], t: T }, (p) => displayRows(p, false))

// Jupiter
await scene('planet', 3, 2.4, null, 'planet')
for (const theme of ['night', 'red']) {
  const sfx = theme === 'red' ? '-red' : ''
  const chips = [{ text: "Ganymede's shadow until about 23:10", tone: 'info' }]
  await shot(`o03-jupiter-desktop${sfx}.png`, desk, theme, { body: 'planet', moons: jupiterMoons(false), t: T, chips })
  await shot(`o04-jupiter-phone${sfx}.png`, phone, theme, { body: 'planet', moons: jupiterMoons(false), t: T, chips })
}
// the orientation is not known yet: the moons dimmed and the chip, then the card it opens
await shot('o05-north-chip-phone.png', phone, 'night', { body: 'planet', moons: jupiterMoons(true), assumed: true, t: T, chips: [{ text: 'North assumed: set it', tone: 'warn' }] })
// the orientation is not known yet: dimmed, a chip, and the one-time card
await shot('o05-north-phone.png', phone, 'night', {
  body: 'planet', moons: jupiterMoons(true), assumed: true, t: T,
  chips: [],
  card: { north: -20, title: 'Which way is north?', body: 'Turn the arrow to the sky\u2019s north on this picture, or switch Mirrored if the moons are on the wrong side. Kept for this optical setup and this side of the pier.', mirrored: 'Mirrored', done: 'Done', short: 'Turn the arrow to north on this picture. Kept for this setup.' },
})

await put('/profile', { id: 'sun_white' })
await shot('o06-controls-sun.png', desk, 'night', { body: 'planet', moons: [], t: T }, (p) => displayRows(p, true))
await put('/profile', { id: 'planet' })
await b.close()
await api.dispose()
