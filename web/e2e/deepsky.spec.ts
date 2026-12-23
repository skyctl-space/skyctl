import { expect, Page, test } from '@playwright/test'
import { openColumn } from './column'
import { openSettings, resetSimulators } from './reset'
import { overflowing } from './overflow'

// The Deep sky mode, on a server that offers it (SKYCTL_DEEPSKY=1, its own, see playwright.config.ts). Every panel is in its place; most are placeholders.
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
/** Registered, not built: not drawn (docs/project/deep-sky/panels.md, status coming soon). */
const UNBUILT = ['target_planner', 'framing_numbers', 'safety', 'flip', 'ready', 'topology', 'guide_log', 'roof', 'power_box', 'connect', 'uploads', 'saved_targets', 'decision_log']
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

test('each workspace has its panels, and a placeholder says what will be there', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone has destinations, not workspaces')
  for (const [ws, ids] of Object.entries({
    plan: ['framing'], frame: ['framing', 'mount'], // the Rotator card is absent without a rotator (deepsky-panels-mount.spec.ts)
    sequence: ['sequence_tree', 'inspector'], monitor: ['live_view', 'monitor_tonight', 'guiding', 'sky_focus'],
    review: ['night_review', 'review_tonight', 'review_files'], equipment: ['devices', 'device_inspector'], logs: ['journal', 'mount_log'],
  })) {
    await page.getByTestId(`ds-nav-${ws}`).click()
    // the column starts hidden where the map panel would be under 880 px (the width rule): open it to see its panels
    if (ws === 'plan' || ws === 'frame') await openColumn(page)
    for (const id of ids) await expect(panel(page, id), `${ws} ${id}`).toBeVisible()
    // Tonight is the night strip of the Plan tab, not a card of the column (S7b): hidden by default
    if (ws === 'plan') await expect(panel(page, 'tonight')).toHaveCount(0)
    // a strip needs a live summary (cohesion K3): the Audit log and Diagnostics have none, so they are shown from a card's menu, not placed; Live stack waits for the map's entry
    // Review is not a file manager: that is in Settings > Storage
    if (ws === 'review') await expect(panel(page, 'image_history')).toHaveCount(0)
    if (ws === 'logs') for (const id of ['audit', 'diagnostics']) await expect(panel(page, id)).toHaveCount(0)
    if (ws === 'monitor') await expect(panel(page, 'live_stack')).toHaveCount(0)
  }
  // a panel that is registered and not built is never drawn, on any workspace (it is still in the kit)
  for (const ws of ['plan', 'frame', 'sequence', 'monitor', 'review', 'equipment', 'logs']) {
    await page.getByTestId(`ds-nav-${ws}`).click()
    for (const id of UNBUILT) await expect(panel(page, id), `${ws} ${id}`).toHaveCount(0)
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

test('Stop motion is there on every size and stops the mount without asking', async ({ page }) => {
  const sent = page.waitForRequest((r) => r.url().endsWith('/api/mount/stop') && r.method() === 'POST')
  await page.getByTestId('ds-stop-motion').click()
  await sent
  await expect(page.getByRole('alertdialog')).toHaveCount(0)
})

test('the kit page shows the components and every panel', async ({ page }) => {
  await page.goto('/#kit')
  await expect(page.getByTestId('kit')).toBeVisible()
  await expect(panel(page, 'fleet')).toBeAttached()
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
  await back.getByTestId('box-mode-change').click()
  await expect(page.getByTestId('deepsky')).toBeVisible()
  // the solar screen's socket is closed on the way: the connection is not reported as lost
  await expect(page.getByText(/Connection lost/)).toHaveCount(0)
})

test('the Display and Layouts settings are on the deep-sky screen', async ({ page }) => {
  await openSettings(page, 'layouts')
  await expect(page.getByRole('button', { name: 'Reset all layouts' })).toBeVisible()
  await openSettings(page, 'display')
  await expect(page.getByRole('switch', { name: /Gloves/ })).toBeVisible()
})

test('the first-run setup offers Deep sky and the box keeps it, without leaving the wizard', async ({ page }) => {
  await page.request.post('/api/debug/sim-box-setup', { data: { step: 'mode', mode: 'solar' } })
  await page.request.put('/api/profile', { data: { id: 'sun_ha' } })
  await page.goto('/')
  const wizard = page.getByRole('dialog', { name: 'Set up SkyCtl', exact: true })
  await wizard.getByRole('radio', { name: /Deep sky/ }).click()
  await wizard.getByRole('button', { name: 'Next', exact: true }).click()
  await expect.poll(() => boxMode(page)).toBe('deepsky')
  // the person chose Deep sky in the wizard: the profile follows (a choice made in the setup, not a default the box keeps)
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).profile).toBe('deep_sky')
  // still setting up: the screen changes only when the setup is over
  await expect(wizard).toBeVisible()
  await expect(page.getByTestId('deepsky')).toHaveCount(0)
})
