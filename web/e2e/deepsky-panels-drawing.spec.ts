import { expect, Page, test } from '@playwright/test'
import fs from 'node:fs'
import path from 'node:path'
import { resetSimulators } from './reset'
import { listView } from './equipment-list'

// The telescope drawing (ADR 0091, slice E1): the Drawing field of the optical setup form in deep sky, the built-ins, a person's own drawing
// and the red theme. With SKYCTL_DRAWING_SHOTS=<folder> the test also writes the screens at the mockups' size (1180 x 820).
const put = (page: Page, url: string, data: unknown) => page.request.put(`/api${url}`, { data })
const post = (page: Page, url: string, data: unknown = {}) => page.request.post(`/api${url}`, { data })
const del = (page: Page, url: string) => page.request.delete(`/api${url}`)
const setups = async (page: Page) => (await (await page.request.get('/api/optics/setups')).json()).setups as { name: string; guiding: string | null; drawing_type: string | null; drawing: unknown }[]
const NAMES = ['Askar V80 + reducer', 'C11 + 0.7x reducer', 'SkyMax 150 Mak', '200P Newtonian', 'RedCat 71']
const redcat = fs.readFileSync(path.resolve('..', 'crates', 'server', 'tests', 'fixtures', 'drawing', 'redcat71-gen1.json'), 'utf8')

test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone only reads')
  await listView(page)
  await page.goto('/')
  await resetSimulators(page)
  for (const n of NAMES) await del(page, `/optics/setups/${encodeURIComponent(n)}`)
  await put(page, '/ui', { key: 'ui.theme', value: 'night' })
  await put(page, '/box', { mode: 'deepsky' })
  await page.setViewportSize({ width: 1180, height: 820 })
  // a whole rig: the drawing shows what is connected
  await post(page, '/filter-wheel/open', { driver: 'simulator', id: '0' })
  for (const [list, open] of [['/rotators', '/rotator/open'], ['/focusers', '/focuser/open']]) {
    const found = (await (await page.request.get(`/api${list}`)).json()) as unknown
    const sim = (Array.isArray(found) ? found : Object.values(found as object).flat()).find((d) => (d as { driver?: string }).driver === 'simulator') as { id: string } | undefined
    if (sim) await post(page, open, { driver: 'simulator', id: sim.id })
  }
})
test.afterEach(async ({ page }, info) => {
  if (info.project.name.includes('phone')) return
  for (const n of NAMES) await del(page, `/optics/setups/${encodeURIComponent(n)}`)
  await put(page, '/ui', { key: 'ui.theme', value: 'night' })
  await put(page, '/box', { mode: 'solar' })
  for (const d of ['/filter-wheel/close', '/rotator/close', '/focuser/close']) await post(page, d)
})

const save = (page: Page, name: string, aperture: number, focal: number, more: object = {}) =>
  put(page, `/optics/setups/${encodeURIComponent(name)}`, { aperture_mm: aperture, focal_length_mm: focal, focal_multiplier: 1, activate: false, ...more })

async function manage(page: Page) {
  await page.goto('/') // from the form of the round before: a fresh page, not a change of the hash
  await page.goto('/#/equipment')
  await expect(page.getByTestId('deepsky')).toBeVisible()
  await page.getByTestId('eq-row-optics').click()
  await page.getByRole('button', { name: /Manage/ }).click()
  return page.getByRole('dialog', { name: 'Optical setups' })
}
const edit = async (page: Page, name: string) => {
  const d = await manage(page)
  await d.getByRole('button', { name: `Edit “${name}”`, exact: true }).click()
  await expect(d.getByTestId('setup-drawing-preview').locator('svg')).toBeVisible()
  return d
}
const shot = async (page: Page, name: string) => {
  const dir = process.env.SKYCTL_DRAWING_SHOTS
  if (dir) await page.evaluate(() => document.querySelectorAll('.modal-body').forEach((e) => { e.scrollTop = 0 }))
  if (dir) await page.screenshot({ path: path.join(dir, `${name}.png`) })
}

test('the drawing is guessed from the name and focal ratio, a tap chooses another, and a size can be typed', async ({ page }) => {
  expect((await save(page, 'C11 + 0.7x reducer', 280, 2800)).ok()).toBe(true)
  let d = await edit(page, 'C11 + 0.7x reducer')
  await expect(d.getByRole('button', { name: /^SCT/ })).toHaveAttribute('aria-pressed', 'true')
  await expect(d).toContainText('Guessed from the name')
  await d.getByRole('button', { name: /^Newtonian/ }).click()
  await expect(d.getByRole('img', { name: 'Side view: Newtonian' })).toBeVisible()
  await d.getByText('Drawing size').click()
  await d.getByLabel('Tube diameter (mm)').fill('5')
  await expect(d).toContainText('10 to 600 mm')
  await d.getByLabel('Tube diameter (mm)').fill('300')
  await d.getByRole('button', { name: 'Save', exact: true }).click()
  await expect.poll(async () => (await setups(page)).find((s) => s.name === 'C11 + 0.7x reducer')?.drawing_type).toBe('newtonian')
  d = await edit(page, 'C11 + 0.7x reducer')
  await expect(d.getByRole('button', { name: /^Newtonian/ })).toHaveAttribute('aria-pressed', 'true')
  // no drawing of one's own yet: the tile offers to make one with an assistant
  await expect(d.getByRole('button', { name: /My telescope.*with an assistant/ })).toBeEnabled()
})

test('each built-in draws', async ({ page }) => {
  for (const [name, aperture, focal, tile] of [['Askar V80 + reducer', 80, 480, /^Refractor/], ['C11 + 0.7x reducer', 280, 2800, /^SCT/], ['SkyMax 150 Mak', 150, 1800, /^Maksutov/], ['200P Newtonian', 200, 800, /^Newtonian/]] as const) {
    expect((await save(page, name, aperture, focal)).ok()).toBe(true)
    const d = await edit(page, name)
    await expect(d.getByRole('button', { name: tile })).toHaveAttribute('aria-pressed', 'true')
    expect(await d.getByTestId('setup-drawing-preview').locator('rect').count()).toBeGreaterThan(12)
    await shot(page, `night-${tile.source.replace(/\W/g, '')}`)
  }
})

test('a drawing of one\'s own: picture and line, hostile text is refused, strict red, and a built-in takes its place', async ({ page }) => {
  expect((await save(page, 'RedCat 71', 71, 348)).ok()).toBe(true)
  const url = '/optics/setups/RedCat%2071/drawing'
  const bad = await page.request.put(`/api${url}`, { data: '{"schema":"skyctl.drawing/2","type":"refractor","optical_tube":[{"part":"tube","length_mm":300,"diameter_mm":90,"colour":"#00ff00"}]}', headers: { 'content-type': 'text/plain' } })
  expect(bad.status()).toBe(400)
  expect((await bad.json()).problems[0].key).toBe('drawing.colour')
  expect((await setups(page)).find((s) => s.name === 'RedCat 71')?.drawing).toBeNull()
  const ok = await page.request.put(`/api${url}`, { data: redcat, headers: { 'content-type': 'application/json' } })
  expect(ok.ok()).toBe(true)

  let d = await edit(page, 'RedCat 71')
  const preview = d.getByTestId('setup-drawing-preview')
  await expect(d.getByRole('button', { name: /My telescope/ })).toHaveAttribute('aria-pressed', 'true')
  await expect(preview.locator('.dwg-c-red').first()).toBeAttached()
  await shot(page, 'night-redcat-picture')
  await d.getByRole('button', { name: 'Line', exact: true }).click()
  await expect(preview.locator('.dwg-c-red')).toHaveCount(0)
  await shot(page, 'night-redcat-line')

  // strict red: every colour the drawing computes has no green and no blue, in both styles
  await put(page, '/ui', { key: 'ui.theme', value: 'red' })
  await page.reload()
  d = await edit(page, 'RedCat 71')
  const notRed = () => page.evaluate(() => {
    const bad: string[] = []
    for (const el of Array.from(document.querySelectorAll('.dwg, .dwg *'))) {
      const cs = getComputedStyle(el)
      const stop = el.tagName.toLowerCase() === 'stop'
      for (const v of stop ? [cs.stopColor] : [cs.fill, cs.stroke]) {
        const m = /^rgba?\(([^)]*)\)/.exec(v)
        if (!m) continue
        const [, g, b, a] = m[1].split(',').map(Number)
        if ((g > 0 || b > 0) && a !== 0) bad.push(`${el.getAttribute('class')}: ${v}`)
      }
    }
    return bad.slice(0, 10)
  })
  await expect(d.getByTestId('setup-drawing-preview').locator('stop').first()).toBeAttached()
  await expect.poll(notRed).toEqual([])
  await shot(page, 'red-redcat-picture')
  await d.getByRole('button', { name: 'Line', exact: true }).click()
  await expect.poll(notRed).toEqual([])
  for (const [tile, label] of [[/^Refractor/, 'Refractor'], [/^SCT/, 'SCT']] as const) {
    await d.getByRole('button', { name: tile }).click()
    await expect(d.getByRole('img', { name: `Side view: ${label}` })).toBeVisible()
    await expect.poll(notRed).toEqual([])
    await shot(page, `red-${label}`)
  }
  await d.getByRole('button', { name: 'Save', exact: true }).click()
  await expect.poll(async () => { const s = (await setups(page)).find((x) => x.name === 'RedCat 71'); return [s?.drawing_type, s?.drawing] }).toEqual(['sct', null])
})

test('the Guiding answer is drawn, saved, and an off-axis guider guides at the setup\'s focal length', async ({ page }) => {
  expect((await save(page, 'C11 + 0.7x reducer', 280, 2800, { focal_multiplier: 0.7 })).ok()).toBe(true)
  let d = await edit(page, 'C11 + 0.7x reducer')
  const guiding = d.getByRole('group', { name: 'Guiding', exact: true })
  const guideShapes = d.getByTestId('setup-drawing-preview').locator('[data-part="guide"]')
  await expect(guiding.getByRole('button', { name: 'Guide scope' })).toHaveAttribute('aria-pressed', 'true')
  const scope = await guideShapes.count()
  await guiding.getByRole('button', { name: 'None' }).click()
  await expect(guideShapes).toHaveCount(0)
  await guiding.getByRole('button', { name: 'Off-axis guider' }).click()
  await expect(d).toContainText('no guide optics to enter')
  await expect.poll(() => guideShapes.count()).toBeGreaterThan(0)
  expect(await guideShapes.count()).not.toBe(scope)
  await shot(page, 'night-oag-form')
  await put(page, '/ui', { key: 'ui.theme', value: 'red' })
  await page.reload()
  d = await edit(page, 'C11 + 0.7x reducer')
  await d.getByRole('group', { name: 'Guiding', exact: true }).getByRole('button', { name: 'Off-axis guider' }).click()
  await shot(page, 'red-oag-form')
  await put(page, '/ui', { key: 'ui.theme', value: 'night' })
  await d.getByRole('button', { name: 'Save', exact: true }).click()
  await expect.poll(async () => (await setups(page)).find((s) => s.name === 'C11 + 0.7x reducer')?.guiding).toBe('oag')

  // the guide camera then guides at 2800 x 0.7 mm: nothing to enter
  expect((await post(page, `/optics/setups/${encodeURIComponent('C11 + 0.7x reducer')}/apply`)).ok()).toBe(true)
  expect((await post(page, '/guide-camera/connect', { driver: 'simulator-guide', id: 'simg0' })).ok()).toBe(true)
  await page.goto('/')
  await page.goto('/#/equipment')
  await page.getByTestId('eq-row-guide_camera').click()
  await expect(page.getByTestId('ds-guide-oag')).toContainText('1960 mm')
  await expect(page.getByLabel('Focal length of the guide scope (mm)')).toHaveCount(0)
  await shot(page, 'night-oag-inspector')
  await put(page, '/ui', { key: 'ui.theme', value: 'red' })
  await page.reload()
  await page.getByTestId('eq-row-guide_camera').click()
  await expect(page.getByTestId('ds-guide-oag')).toBeVisible()
  await shot(page, 'red-oag-inspector')
  await post(page, '/guide-camera/disconnect')
})

const BROKEN = `Sure! Here is the drawing for your RedCat 71:
\`\`\`json
{ "schema": "skyctl.drawing/2", "name": "RedCat 71 <b>WIFD</b>", "type": "refractor", "colour": "red",
  "optical_tube": [
    {"part": "dew_shield", "length_mm": 110, "diameter_mm": 98, "colour": "#ff2200"},
    {"part": "lens hood", "length_mm": 20, "diameter_mm": 96},
    {"part": "tube", "length_mm": 170, "diameter_mm": 1200},
    {"part": "helical_focuser", "length_mm": 55, "diameter_mm": 94}
  ],
  "focus_motor": {"at_mm": 330, "side": "below", "drive": "gear"},
  "guiding": {"kind": "oag"}, "train": ["filter_wheel", "camera"] }
\`\`\``
const PICTURE = 'https://pictures.example.invalid/redcat71.jpg'

test('make a drawing of my telescope: the prompt, the problems, the preview, save and reset', async ({ page, context }) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write'])
  const outside: string[] = []
  page.on('request', (r) => { if (!r.url().startsWith('http://127.0.0.1') && !r.url().startsWith('http://localhost') && !/^(data|blob):/.test(r.url())) outside.push(r.url()) })
  expect((await save(page, 'RedCat 71', 71, 348)).ok()).toBe(true)
  const stored = async () => (await setups(page)).find((s) => s.name === 'RedCat 71')?.drawing

  const open = async () => {
    const d = await edit(page, 'RedCat 71')
    await d.getByRole('button', { name: /My telescope|Make a drawing/ }).last().click()
    const make = page.getByRole('dialog', { name: 'Make a drawing of my telescope · RedCat 71 setup' })
    await expect(make.getByTestId('make-drawing')).toBeVisible()
    return make
  }
  let make = await open()
  await make.getByLabel('Telescope', { exact: true }).fill('William Optics RedCat 71, first generation')
  await make.getByLabel('Accessories').fill('ZWO EAF on a bracket with a belt; 32/120 guide scope on the handle; EFW; ASI2600MM')
  await make.getByLabel('Picture of your telescope (link, optional)').fill(PICTURE)
  const prompt = make.getByLabel('The prompt', { exact: true })
  await expect(prompt).toHaveValue(new RegExp(`My telescope: William Optics RedCat 71[\\s\\S]*A picture of my telescope \\(optional\\): ${PICTURE}[\\s\\S]*skyctl\\.drawing/2`))
  await make.getByRole('button', { name: 'Copy the prompt' }).click()
  await expect(make).toContainText('Copied.')
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(await prompt.inputValue())

  // a broken answer: the box's problems in words, nothing to save
  const answer = make.getByLabel('The assistant’s answer')
  const saveButton = make.getByRole('button', { name: 'Save the drawing' })
  await answer.fill(BROKEN)
  const problems = make.getByTestId('drawing-problems')
  await expect(problems.locator('li')).toHaveCount(5)
  await expect(problems).toContainText('"#ff2200" is not in the palette')
  await expect(problems).toContainText('1200 mm is outside 10 to 600 mm')
  await expect(saveButton).toBeDisabled()
  await expect(make).toContainText('Save waits: 5 problems to fix.')
  await make.getByRole('button', { name: 'Copy the problems' }).click()
  await expect.poll(() => page.evaluate(() => navigator.clipboard.readText())).toContain('lens hood')
  await shot(page, 'night-make-problems')
  // back to the form and in again: nothing typed is lost
  await make.getByRole('button', { name: 'Cancel', exact: true }).click()
  const form = page.getByRole('dialog', { name: 'Optical setups' })
  await form.getByRole('button', { name: /My telescope/ }).click()
  make = page.getByRole('dialog', { name: /^Make a drawing/ })
  await expect(make.getByLabel('The assistant’s answer')).toHaveValue(BROKEN)

  await make.getByLabel('The assistant’s answer').fill(`Here it is.\n\`\`\`json\n${redcat}\n\`\`\``)
  await expect(make).toContainText('No problems')
  await expect(make.locator('.dwg-parts tbody tr')).toHaveCount(6)
  await expect(make).toContainText('Focuser motor: belt drive, below the tube.')
  await expect(make.getByTestId('make-drawing-preview').locator('.dwg-c-red').first()).toBeAttached()
  await expect(make.getByRole('button', { name: 'Reset to the built-in drawing' })).toBeDisabled()
  await shot(page, 'night-make-preview')
  expect(await stored()).toBeNull()
  await make.getByRole('button', { name: 'Save the drawing' }).click()
  await expect.poll(async () => (await stored() as { name: string } | null)?.name ?? null).toContain('RedCat 71')
  await expect(form.getByRole('button', { name: /My telescope/ })).toHaveAttribute('aria-pressed', 'true')

  // red theme, then back to the built-in drawing
  await put(page, '/ui', { key: 'ui.theme', value: 'red' })
  await page.reload()
  make = await open()
  await make.getByLabel('The assistant’s answer').fill(BROKEN)
  await expect(make.getByTestId('drawing-problems')).toBeVisible()
  await shot(page, 'red-make-problems')
  await make.getByLabel('The assistant’s answer').fill(redcat)
  await expect(make).toContainText('No problems')
  await shot(page, 'red-make-preview')
  await make.getByRole('button', { name: 'Reset to the built-in drawing' }).click()
  await expect.poll(stored).toBeNull()
  expect(outside, 'the app fetches nothing').toEqual([])
})

test('the solar screen\'s form has no drawing', async ({ page }) => {
  await put(page, '/box', { mode: 'solar' })
  await page.goto('/')
  await expect(page.getByTestId('deepsky')).toHaveCount(0)
  await page.getByRole('tab', { name: 'More' }).click()
  const more = page.locator('details').filter({ has: page.locator('summary', { hasText: 'Optical setup' }) }).first()
  if (!(await more.evaluate((e) => (e as HTMLDetailsElement).open))) await more.locator('summary').first().click()
  await page.getByRole('button', { name: 'Manage…' }).click()
  await page.getByRole('button', { name: 'New setup…' }).click()
  await expect(page.getByLabel('Aperture (mm)')).toBeVisible()
  await expect(page.getByTestId('setup-drawing-preview')).toHaveCount(0)
})
