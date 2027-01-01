import { expect, Page, test } from '@playwright/test'
import { openSettings, resetSimulators } from './reset'
import { overflowing } from './overflow'

// The Deep sky mode, on a server of its own (see playwright.config.ts). Every panel is in its place; most are placeholders.
const setMode = (page: Page, mode: string) => page.request.put('/api/box', { data: { mode } })
const boxMode = async (page: Page) => (await (await page.request.get('/api/box')).json()).mode as string

test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await setMode(page, 'deepsky')
  await page.goto('/')
  await expect(page.getByTestId('deepsky')).toBeVisible()
})
test.afterEach(async ({ page }) => {
  await page.request.post('/api/debug/sim-box-setup', { data: { step: 'done' } })
  await setMode(page, 'solar')
})

const PHONE = ['glance', 'live', 'run', 'alerts', 'more'] // no Scopes while there is one scope (K9)
const WIDE = ['monitor', 'plan', 'frame', 'sequence', 'review', 'equipment', 'logs']
/** Designed, later than the first release, so not registered (docs/project/deep-sky/panels.md, status not started). */
const REMOVED = ['target_planner', 'safety', 'flip', 'ready', 'topology', 'guide_log', 'roof', 'power_box', 'connect', 'uploads', 'saved_targets', 'decision_log']
const panel = (page: Page, id: string) => page.locator(`[data-panel="ds.${id}"]`)

/** The document is as big as the window and nothing sticks out of it. */
async function fixed(page: Page, what: string) {
  const size = await page.evaluate(() => ({ h: document.documentElement.scrollHeight - window.innerHeight, w: document.documentElement.scrollWidth - window.innerWidth }))
  expect(size, what).toEqual({ h: 0, w: 0 })
  expect((await overflowing(page)).filter((o) => !o.clippedBy), what).toEqual([])
}

test('the screen is fixed in every place, at phone, tablet and laptop sizes, in three languages', async ({ page }, info) => {
  test.setTimeout(120_000)
  const phone = info.project.name.includes('phone')
  const sizes = phone ? [[320, 640], [390, 844], [844, 390]] : [[1180, 820], [820, 1180], [1440, 900]]
  for (const lang of ['en', 'es', 'fr']) {
    await page.evaluate((l) => localStorage.setItem('rf-lang', l), lang)
    for (const [width, height] of sizes) {
      await page.setViewportSize({ width, height })
      await page.goto('/')
      await expect(page.getByTestId('deepsky')).toBeVisible()
      for (const place of phone ? PHONE : WIDE) {
        await page.getByTestId(`ds-nav-${place}`).click()
        await fixed(page, `${lang} ${width}x${height} ${place}`)
      }
    }
  }
  await page.evaluate(() => localStorage.removeItem('rf-lang'))
})

test('each workspace has its panels', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone has destinations, not workspaces')
  for (const [ws, ids] of Object.entries({
    plan: ['targets', 'object'], frame: ['framing', 'framing_card', 'last_solve', 'mount'], // the Rotator card is absent without a rotator (deepsky-panels-mount.spec.ts)
    sequence: ['sequence_tree', 'inspector'], monitor: ['live_view', 'monitor_tonight', 'guiding', 'sky_focus'],
    review: ['night_review', 'review_tonight', 'review_files'], equipment: ['devices', 'device_inspector'], logs: ['journal'],
  })) {
    await page.getByTestId(`ds-nav-${ws}`).click()
    for (const id of ids) await expect(panel(page, id), `${ws} ${id}`).toBeVisible()
    // Tonight is the list's own time axis, not a card of the column: hidden by default
    if (ws === 'plan') await expect(panel(page, 'tonight')).toHaveCount(0)
    // a strip needs a live summary (cohesion K3): Live stack waits for the map's entry. Mount commands, the security log and Diagnostics are behind the Logs screen's menu
    // Review is not a file manager: that is in Settings > Storage
    if (ws === 'review') await expect(panel(page, 'image_history')).toHaveCount(0)
    if (ws === 'logs') for (const id of ['mount_log', 'audit', 'diagnostics']) await expect(panel(page, id)).toHaveCount(0)
    if (ws === 'monitor') await expect(panel(page, 'live_stack')).toHaveCount(0)
  }
  // the designed panels that are not in this release are on no workspace
  for (const ws of ['plan', 'frame', 'sequence', 'monitor', 'review', 'equipment', 'logs']) {
    await page.getByTestId(`ds-nav-${ws}`).click()
    for (const id of REMOVED) await expect(panel(page, id), `${ws} ${id}`).toHaveCount(0)
    await expect(page.getByTestId('deepsky')).not.toContainText('Coming soon')
  }
})

test('a panel is collapsed, floated, hidden and brought back from its menu, and the choice is kept', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'no docking on a phone')
  const guiding = panel(page, 'guiding')
  const menu = async (id: string, item: string) => {
    await panel(page, id).getByRole('button', { name: /^Menu of/ }).click()
    await page.getByTestId(`pm-${item}`).click()
  }
  // an open card has no chevron (cohesion K3): its menu folds it, and then the chevron is there to open it again
  await expect(page.getByTestId('pc-ds.guiding')).toHaveCount(0)
  await menu('guiding', 'fold')
  await expect(guiding).toHaveClass(/strip/)
  await expect(page.getByTestId('pc-ds.guiding')).toHaveAttribute('aria-expanded', 'false')
  // the write to the device store is not waited for by the page: wait for it here, then reload
  await expect.poll(() => page.evaluate(() => new Promise<string>((ok) => {
    const open = indexedDB.open('skyctl')
    open.onsuccess = () => { const get = open.result.transaction('device').objectStore('device').get('layouts'); get.onsuccess = () => { open.result.close(); ok(JSON.stringify(get.result ?? null)) } }
  }))).toContain('collapsed')
  await page.reload()
  await expect(guiding).toHaveClass(/strip/)
  await menu('guiding', 'float')
  await expect(page.locator('.ws-float')).toBeVisible()
  await menu('guiding', 'right')
  await expect(page.locator('.ws-float')).toHaveCount(0)
  await menu('guiding', 'hide')
  await expect(guiding).toHaveCount(0)
  await menu('sky_focus', 'show-ds.guiding')
  await expect(guiding).toBeVisible()
  await menu('sky_focus', 'reset')
  await expect(guiding).not.toHaveClass(/strip/)
})

test('a saved layout that names a panel which no longer exists still loads', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'no docking on a phone')
  const one = {
    preset: 'default',
    changes: {
      monitor: { 'ds.flip': { region: 'float', x: 40, y: 40 }, 'ds.safety': { hidden: false }, 'ds.guiding': { collapsed: true } },
      equipment: { 'ds.ready': { region: 'main' }, 'ds.roof': { collapsed: false } },
      sequence: { 'ds.decision_log': { region: 'right', stack: 'ds.inspector' } },
    },
    tabs: { 'sequence/ds.inspector': 'ds.decision_log' },
  }
  const layouts = { layoutVersion: 1, classes: { laptop: one, desktop: one, 'tablet-landscape': one } }
  await page.evaluate((value) => new Promise<void>((ok) => {
    const open = indexedDB.open('skyctl')
    open.onsuccess = () => { const tx = open.result.transaction('device', 'readwrite'); tx.objectStore('device').put(value, 'layouts'); tx.oncomplete = () => { open.result.close(); ok() } }
  }), layouts)
  await page.reload()
  await page.getByTestId('ds-nav-monitor').click()
  // the saved choice for a panel that is there still applies
  await expect(panel(page, 'guiding')).toHaveClass(/strip/)
  await expect(panel(page, 'live_view')).toBeVisible()
  await expect(panel(page, 'flip')).toHaveCount(0)
  await page.getByTestId('ds-nav-sequence').click()
  await expect(panel(page, 'inspector')).toBeVisible()
  await page.getByTestId('ds-nav-equipment').click()
  await expect(panel(page, 'devices')).toBeVisible()
})

test('Stop motion is there on every size and stops the mount without asking', async ({ page }) => {
  const sent = page.waitForRequest((r) => r.url().endsWith('/api/mount/stop') && r.method() === 'POST')
  await page.getByTestId('ds-stop-motion').click()
  await sent
  await expect(page.getByRole('alertdialog')).toHaveCount(0)
})

test('the kit page shows the components and every panel', async ({ page }) => {
  await page.goto('/#kit')
  await expect(page.getByTestId('kit')).toBeVisible()
  for (const id of ['devices', ...REMOVED]) await expect(panel(page, id)).toHaveCount(id === 'devices' ? 1 : 0)
  await page.goto('/#kit/panel/ds.guiding')
  await expect(page.getByTestId('kit').locator('[data-panel]')).toHaveCount(1)
})

test('the sequencer shows the Night in its main area, with the Inspector beside it and no map', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the sequence is not on a phone')
  await page.getByTestId('ds-nav-sequence').click()
  await expect(page.locator('[data-slot=main] [data-panel="ds.sequence_tree"]')).toBeVisible()
  await expect(panel(page, 'framing')).toHaveCount(0)
  await expect(panel(page, 'target_form')).toHaveCount(0)
  await expect(panel(page, 'inspector')).toBeVisible()
  // the run bar and the Monitor's numbers carry the run: no Run state card
  await expect(panel(page, 'run_state')).toHaveCount(0)
})

test('the screen follows the box mode, changed in Settings, Box after a question', async ({ page }) => {
  const pg = await openSettings(page, 'box')
  await pg.getByRole('radio', { name: 'Solar and planetary' }).click()
  await pg.getByTestId('box-mode-change').click()
  await expect(page.getByTestId('deepsky')).toHaveCount(0)
  expect(await boxMode(page)).toBe('solar')
  const back = await openSettings(page, 'box')
  await back.getByRole('radio', { name: 'Deep sky' }).click()
  await back.getByTestId('deepsky-beta-ok').click() // the first switch of a computer is asked once (Beta)
  await expect(page.getByTestId('deepsky')).toBeVisible()
  // the solar screen's socket is closed on the way: the connection is not reported as lost
  await expect(page.getByText(/Connection lost/)).toHaveCount(0)
})

test('the Display and Layouts settings are on the deep-sky screen', async ({ page }) => {
  await openSettings(page, 'layouts')
  await expect(page.getByRole('button', { name: 'Reset all layouts' })).toBeVisible()
  // the size of the controls is one setting for both products (Settings, Display): Gloves is the deep-sky density `gloves`, Standard `touch`, Compact `fine`
  await openSettings(page, 'display')
  await page.getByRole('radio', { name: 'Compact' }).click()
  await expect(page.locator('html')).toHaveAttribute('data-density', 'fine')
  await page.getByRole('radio', { name: 'Standard' }).click()
  await expect(page.locator('html')).toHaveAttribute('data-density', 'touch')
  await page.getByRole('radio', { name: 'Gloves' }).click()
  await expect(page.locator('html')).toHaveAttribute('data-density', 'gloves')
})

test('the first-run setup offers Deep sky and the box keeps it, without leaving the wizard', async ({ page }) => {
  await page.request.post('/api/debug/sim-box-setup', { data: { step: 'mode', mode: 'solar' } })
  await page.request.put('/api/profile', { data: { id: 'sun_ha' } })
  await page.goto('/')
  const wizard = page.getByRole('dialog', { name: 'Set up SkyCtl', exact: true })
  await wizard.getByRole('radio', { name: /Deep sky/ }).click()
  await wizard.getByRole('button', { name: 'Next', exact: true }).click()
  // Deep sky is Beta: the first choice on a computer is asked once, and nothing is stored before the answer
  await expect(wizard.getByTestId('deepsky-beta-ask')).toBeVisible()
  expect(await boxMode(page)).toBe('solar')
  await wizard.getByTestId('deepsky-beta-ok').click()
  await expect.poll(() => boxMode(page)).toBe('deepsky')
  // the person chose Deep sky in the wizard: the profile follows (a choice made in the setup, not a default the box keeps)
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).profile).toBe('deep_sky')
  // still setting up: the screen changes only when the setup is over
  await expect(wizard).toBeVisible()
  await expect(page.getByTestId('deepsky')).toHaveCount(0)
})
