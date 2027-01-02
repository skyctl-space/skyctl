import { expect, test, Page } from '@playwright/test'
import { openSettings, resetSimulators } from './reset'
import { overflowing } from './overflow'

/**
 * Settings > Updates (ADR 0098), the page of the first slice: the versions this box ran, the release notes, a note on each and Marked good.
 * One test reads the real server (it lists the running version; it writes a note and Marked good and clears them again, so the next test finds nothing);
 * the others answer `/api/updates` in the browser with a small stand-in, one per state of the page (each page has its own, so the phone and the desktop
 * run never meet).
 */
type Check = { can: boolean; backend: string; state: 'idle' | 'checking'; last_at: string | null; last_result: 'online' | 'offline' | 'failed' | null; last_error: string | null; auto: boolean; latest: string | null; available: boolean; latest_notes: { version: string; in_short: string; before: string } | null }
const quiet: Check = { can: true, backend: 'sim', state: 'idle', last_at: null, last_result: null, last_error: null, auto: true, latest: null, available: false, latest_notes: null }
interface V { version: string; running: boolean; good: boolean; note: string; first_seen: string | null; left: string | null; hours: number; starts: number; in_short: string; before: string; installable: boolean; kept: boolean; failed: { at: string; reason: string; went_back: boolean } | null; undo: { taken_at: string; files: string[]; sections: string[] } | null }
const ver = (version: string, over: Partial<V> = {}): V => ({ version, running: false, good: false, note: '', first_seen: '2027-01-02T10:00:00Z', left: null, hours: 0, starts: 1, in_short: '', before: '', installable: false, kept: false, failed: null, undo: null, ...over })

async function fake(page: Page, info: { version: string; local_build?: boolean; versions: V[]; state?: string; check?: Partial<Check>; can_install?: boolean; install?: object | null; pin?: { on: boolean; at: string | null }; busy?: { code: string; text: string } | null; go_back?: string | null }) {
  const puts: { version: string; body: Record<string, unknown> }[] = []
  const state = { can_install: false, install: null, pin: { on: false, at: null }, busy: null, go_back: null, ...info, local_build: info.local_build ?? false, platform: 'linux', floor: '1.0.0-beta5', state: info.state ?? (info.local_build ? 'local' : 'unknown'), check: { ...quiet, ...(info.check ?? {}) } }
  await page.route('**/api/updates', (r) => r.fulfill({ json: state }))
  await page.route('**/api/updates/versions/*', async (r) => {
    const version = decodeURIComponent(r.request().url().split('/').pop() ?? '')
    const body = r.request().postDataJSON() as Record<string, unknown>
    puts.push({ version, body })
    const v = state.versions.find((x) => x.version === version)
    if (!v) return r.fulfill({ status: 404, json: { error: 'this version is not in the list of versions on this box', key: 'error.updates.unknown_version', params: {} } })
    if (typeof body.note === 'string') v.note = body.note
    if (typeof body.good === 'boolean') v.good = body.good
    return r.fulfill({ json: state })
  })
  return { puts, state }
}

const open = async (page: Page) => {
  await page.goto('/')
  await openSettings(page, 'updates')
  await expect(page.getByTestId('updates-page')).toHaveAttribute('data-state', /unknown|up_to_date|available|local/)
}

test('the status bar version is a button that opens Settings > Updates', async ({ page }) => {
  await fake(page, { version: '1.0.1', versions: [ver('1.0.1', { running: true })] })
  await resetSimulators(page) // on a narrow phone a status message takes the bar and the version waits: no notice from an earlier test
  await page.goto('/')
  await expect(page.getByTestId('sbar-version')).toBeAttached()
  // below 480 px a status message takes the bar and the version waits (styles.css, #283): whatever notice a runner has at hand, the button is then hidden and
  // the page is reached from Settings; only the idle bar offers the button
  const narrow = (page.viewportSize()?.width ?? 0) <= 480
  if (narrow && (await page.locator('.sbar.has-msg').count()) > 0) {
    await expect(page.getByTestId('sbar-version')).toBeHidden()
    return
  }
  await page.getByTestId('sbar-version').click()
  await expect(page.getByTestId('settings-page')).toHaveAttribute('data-section', 'updates')
  await expect(page).toHaveURL(/#settings\/updates/)
})

test('Updates is a section of Settings and lists the running version first, with the notes of each', async ({ page }) => {
  await fake(page, {
    version: '1.0.1',
    versions: [
      ver('1.0.1', { running: true, good: true, note: 'Flip fine on the 12 Jan Sun', hours: 19.2, in_short: 'The flip waits for the focuser.\nOne fix to the guide graph.', before: 'Back up your settings first.' }),
      ver('1.0.0', { left: '2027-01-10T21:40:00Z', hours: 31, starts: 6, note: 'worked well' }),
    ],
  })
  await page.goto('/')
  await page.getByTestId('settings-gear').click()
  await expect(page.getByTestId('settings-row-updates')).toContainText('Updates')
  await expect(page.getByTestId('settings-sum-updates')).toContainText('· running')
  await open(page)
  await expect(page.getByTestId('updates-state')).toContainText('SkyCtl 1.0.1 is running')
  await expect(page.getByTestId('updates-state')).toContainText('has not looked for updates yet')
  const rows = page.getByTestId('updates-versions')
  await expect(rows.getByTestId('updates-row-1.0.1')).toContainText('Running')
  await expect(rows.getByTestId('updates-row-1.0.1')).toContainText('Good')
  await expect(rows.getByTestId('updates-row-1.0.1')).toContainText('Flip fine on the 12 Jan Sun')
  await expect(page.getByTestId('updates-release-notes')).toContainText('The flip waits for the focuser.')
  await expect(page.getByTestId('updates-release-notes')).toContainText('Back up your settings first.')
  await expect(page.getByTestId('updates-older')).toContainText('1.0.0-beta5')
  // selecting another row moves the editor to it
  await rows.getByTestId('updates-row-1.0.0').click()
  await expect(page.getByTestId('updates-note')).toHaveValue('worked well')
  await expect(page.getByTestId('updates-release-notes')).toHaveCount(0)
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
})

test('a note is saved on the box, and Marked good is a switch', async ({ page }) => {
  const f = await fake(page, { version: '1.0.1', versions: [ver('1.0.1', { running: true }), ver('1.0.0')] })
  await open(page)
  const save = page.getByTestId('updates-note-save')
  await expect(save).toBeDisabled()
  await page.getByTestId('updates-note').fill('  great on the 29 December session ')
  await save.click()
  await expect.poll(() => f.puts.length).toBe(1)
  expect(f.puts[0]).toEqual({ version: '1.0.1', body: { note: 'great on the 29 December session' } })
  await expect(page.getByTestId('updates-row-1.0.1')).toContainText('great on the 29 December session')
  await expect(save).toBeDisabled()
  await page.getByRole('switch', { name: /Marked good/ }).click()
  await expect(page.getByTestId('updates-row-1.0.1')).toContainText('Good')
  expect(f.puts[1].body).toEqual({ good: true })
})

test('a refused note says why and keeps the text', async ({ page }) => {
  await page.route('**/api/updates', (r) => r.fulfill({ json: { version: '1.0.1', local_build: false, platform: 'linux', floor: '1.0.0-beta5', state: 'unknown', check: quiet, can_install: false, install: null, pin: { on: false, at: null }, busy: null, go_back: null, versions: [ver('1.0.1', { running: true })] } }))
  await page.route('**/api/updates/versions/*', (r) => r.fulfill({ status: 400, json: { error: 'the update setting note is not valid', key: 'error.updates.invalid', params: { field: 'note' } } }))
  await open(page)
  await page.getByTestId('updates-note').fill('x')
  await page.getByTestId('updates-note-save').click()
  await expect(page.getByTestId('updates-error')).toContainText('the update setting note is not valid')
  await expect(page.getByTestId('updates-note')).toHaveValue('x')
})

test('a local build says it was not installed from the repository', async ({ page }) => {
  await fake(page, { version: '1.0.1 (local 3f9c2a1)', local_build: true, versions: [] })
  await open(page)
  await expect(page.getByTestId('updates-state')).toContainText('Not installed from the repository')
  await expect(page.getByTestId('updates-none')).toBeVisible()
})

const AT = '2027-01-12T21:40:00Z'

test('up to date: says it was checked, with the switch for the daily look on', async ({ page }) => {
  const f = await fake(page, { version: '1.0.1', state: 'up_to_date', check: { last_at: AT, last_result: 'online' }, versions: [ver('1.0.1', { running: true })] })
  await page.route('**/api/updates/settings', async (r) => { f.puts.push({ version: '', body: r.request().postDataJSON() }); return r.fulfill({ json: f.state }) })
  await open(page)
  await expect(page.getByTestId('updates-state')).toHaveAttribute('data-tone', 'ok')
  await expect(page.getByTestId('updates-state')).toContainText('SkyCtl 1.0.1 is the newest version')
  await expect(page.getByTestId('updates-look')).toHaveText('Look again')
  const auto = page.getByRole('switch', { name: /Look for updates by itself/ })
  await expect(auto).toBeChecked()
  await auto.click()
  await expect.poll(() => f.puts.length).toBe(1)
  expect(f.puts[0].body).toEqual({ look_daily: false })
})

test('an update is available: the notes say what changes, the button in the status bar says so too, and nothing installs by itself', async ({ page }) => {
  await fake(page, {
    version: '1.0.1', state: 'available', versions: [ver('1.0.1', { running: true })],
    check: { last_at: AT, last_result: 'online', latest: '1.0.2', available: true, latest_notes: { version: '1.0.2', in_short: 'The flip waits for the focuser.', before: 'Stop tracking before you update.' } },
  })
  await page.goto('/')
  // below 480 px a status message takes the bar and the version button waits (#283): then the page is reached from Settings
  await expect(page.getByTestId('sbar-version-badge').or(page.locator('.sbar.has-msg')).first()).toBeAttached()
  if ((page.viewportSize()?.width ?? 0) <= 480 && (await page.locator('.sbar.has-msg').count()) > 0) {
    await openSettings(page, 'updates')
  } else {
    await expect(page.getByTestId('sbar-version-badge')).toHaveText('1.0.2 available')
    await page.getByTestId('sbar-version').click()
  }
  await expect(page.getByTestId('updates-page')).toHaveAttribute('data-state', 'available')
  await expect(page.getByTestId('updates-state')).toContainText('SkyCtl 1.0.2 is available')
  await expect(page.getByTestId('updates-latest-notes')).toContainText('The flip waits for the focuser.')
  await expect(page.getByTestId('updates-latest-notes')).toContainText('Stop tracking before you update.')
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
  // and, where the list stays beside the page, the list says it too
  if ((page.viewportSize()?.width ?? 0) >= 900) await expect(page.getByTestId('settings-sum-updates')).toContainText('1.0.2 available')
})

test('offline is quiet: it says when it looked and that it will look again, not an error', async ({ page }) => {
  await fake(page, { version: '1.0.1', state: 'up_to_date', versions: [ver('1.0.1', { running: true })], check: { last_at: AT, last_result: 'offline' } })
  await open(page)
  await expect(page.getByTestId('updates-state')).toContainText('No internet to look with')
  await expect(page.getByTestId('updates-state')).toHaveAttribute('data-tone', 'warn')
  await expect(page.getByTestId('updates-error')).toHaveCount(0)
})

test('a look that failed says why and that nothing was changed', async ({ page }) => {
  await fake(page, { version: '1.0.1', state: 'unknown', versions: [ver('1.0.1', { running: true })], check: { last_at: AT, last_result: 'failed', last_error: 'bad_signature' } })
  await open(page)
  await expect(page.getByTestId('updates-state')).toHaveAttribute('data-tone', 'bad')
  await expect(page.getByTestId('updates-state')).toContainText("could not check the repository's signature")
})

test('a computer with no helper does not offer a look', async ({ page }) => {
  await fake(page, { version: '1.0.1', versions: [ver('1.0.1', { running: true })], check: { can: false, backend: 'none', auto: true } })
  await open(page)
  await expect(page.getByTestId('updates-state')).toContainText('cannot look for updates from here')
  await expect(page.getByTestId('updates-look')).toHaveCount(0)
  await expect(page.getByRole('switch', { name: /Look for updates by itself/ })).toBeDisabled()
})

test('a look that is running shows it and the button waits', async ({ page }) => {
  await fake(page, { version: '1.0.1', versions: [ver('1.0.1', { running: true })], check: { state: 'checking' } })
  await open(page)
  await expect(page.getByTestId('updates-state')).toContainText('Looking for updates')
  await expect(page.getByTestId('updates-look')).toBeDisabled()
})

test('the simulated repository: look, find 1.0.2 with its notes, go offline, and the box says so', async ({ page, request }) => {
  const sim = (body: object) => request.post('/api/debug/sim-updates', { data: body })
  try {
    await sim({ reset: true, versions: ['1.0.0-beta4', '1.0.2'], notes: { '1.0.2': '## In short\n\nThe flip is steadier.\n\n## Before you update\n\nStop tracking first.\n' } })
    await open(page)
    await page.getByTestId('updates-look').click()
    await expect(page.getByTestId('updates-page')).toHaveAttribute('data-state', 'available')
    await expect(page.getByTestId('updates-latest-notes')).toContainText('The flip is steadier.')
    await expect(page.getByTestId('updates-latest-notes')).toContainText('Stop tracking first.')
    if (!((page.viewportSize()?.width ?? 0) <= 480 && (await page.locator('.sbar.has-msg').count()) > 0)) await expect(page.getByTestId('sbar-version-badge')).toHaveText('1.0.2 available')
    // no network now: the look says offline and the box keeps what it knew
    await sim({ online: false })
    await page.getByTestId('updates-look').click()
    await expect(page.getByTestId('updates-state')).toHaveAttribute('data-tone', 'info')
    await expect.poll(async () => (await (await request.get('/api/updates')).json()).check.last_result).toBe('offline')
    await expect(page.getByTestId('updates-error')).toHaveCount(0)
    expect((await (await request.get('/api/updates')).json()).check.latest).toBe('1.0.2')
  } finally {
    await sim({ reset: true })
  }
})

test('the real box lists its running version; a note and Marked good are kept and cleared', async ({ page }) => {
  await open(page)
  const running = page.getByTestId('updates-versions').locator('[data-testid^="updates-row-"]').first()
  await expect(running).toContainText('Running')
  await page.getByTestId('updates-note').fill('kept by the box')
  await page.getByTestId('updates-note-save').click()
  await expect(running).toContainText('kept by the box')
  await page.reload()
  await openSettings(page, 'updates')
  await expect(page.getByTestId('updates-versions').locator('[data-testid^="updates-row-"]').first()).toContainText('kept by the box')
  // leave nothing behind for the next test
  await page.getByTestId('updates-note').fill('')
  await page.getByTestId('updates-note-save').click()
  await expect(page.getByTestId('updates-versions').locator('[data-testid^="updates-row-"]').first()).not.toContainText('kept by the box')
})


// ---- installing, going back and pinning (slice 3) ----

const avail = { latest: '1.0.2', available: true, last_at: '2027-01-13T20:00:00Z', last_result: 'online' as const, latest_notes: { version: '1.0.2', in_short: 'The flip is steadier.', before: '' } }
const three = () => [
  ver('1.0.2', { installable: true }),
  ver('1.0.1', { running: true, good: true }),
  ver('1.0.0', { installable: true, kept: true, good: true, undo: { taken_at: '2027-01-10T21:00:00Z', files: ['skyctl.json', 'plans/p2.json'], sections: ['guiding', 'power'] } }),
]

/** Answers the actions of the page and records what was asked. */
async function actions(page: Page, state: Record<string, unknown>) {
  const asked: { path: string; method: string; body: unknown }[] = []
  await page.route(/\/api\/updates\/(install|go-back|pin)$/, async (r) => {
    const req = r.request()
    asked.push({ path: new URL(req.url()).pathname, method: req.method(), body: req.postDataJSON() ?? null })
    if (req.method() === 'POST' && req.url().endsWith('/install')) Object.assign(state, { install: { id: 'u-1', mode: 'update', phase: 'installing', from: '1.0.1', to: '1.0.2' } })
    if (req.url().endsWith('/go-back')) Object.assign(state, { install: { id: 'u-1', mode: 'go_back', phase: 'restoring', from: '1.0.1', to: '1.0.0' } })
    if (req.url().endsWith('/pin')) Object.assign(state, { pin: { on: req.method() === 'PUT', at: null } })
    if (req.method() === 'DELETE' && req.url().endsWith('/install')) Object.assign(state, { install: null })
    return r.fulfill({ status: req.method() === 'POST' ? 202 : 200, json: state })
  })
  return asked
}

test('Install asks once with what will happen, then shows the steps and the lock', async ({ page }) => {
  const { state } = await fake(page, { version: '1.0.1', versions: three(), state: 'available', check: avail, can_install: true })
  const asked = await actions(page, state)
  await open(page)
  await page.getByTestId('updates-install').click()
  const ask = page.getByTestId('updates-ask')
  await expect(ask).toContainText('Install SkyCtl 1.0.2?')
  await expect(ask).toContainText('1.0.1 is kept on this computer')
  await expect(ask).toContainText('goes back to 1.0.1 by itself')
  await ask.getByRole('button', { name: 'Cancel' }).click()
  await expect(ask).toHaveCount(0)
  expect(asked).toHaveLength(0)
  await page.getByTestId('updates-install').click()
  await page.getByTestId('updates-confirm').click()
  await expect(page.getByTestId('updates-install-box')).toHaveAttribute('data-phase', 'installing')
  await expect(page.getByTestId('updates-steps')).toContainText('Checking that 1.0.2 answers')
  await expect(page.getByTestId('updates-install-box')).toContainText('locked until 1.0.2 answers')
  await expect(page.getByTestId('sbar-version-badge').or(page.locator('.sbar.has-msg')).first()).toBeAttached()
  expect(asked).toEqual([{ path: '/api/updates/install', method: 'POST', body: { version: '1.0.2' } }])
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
})

test('Install and Go back are greyed with the reason while a recording runs, and while pinned', async ({ page }) => {
  const f = await fake(page, { version: '1.0.1', versions: three(), state: 'available', check: avail, can_install: true, busy: { code: 'recording', text: 'a recording or calibration is running' } })
  await open(page)
  await expect(page.getByTestId('updates-install')).toBeDisabled()
  await expect(page.getByTestId('updates-why')).toContainText('a recording or calibration is running')
  await page.getByTestId('updates-row-1.0.0').click()
  await expect(page.getByTestId('updates-go-back')).toBeDisabled()
  await expect(page.getByTestId('updates-act-why')).toContainText('a recording or calibration is running')
  await expect(page.getByTestId('updates-note')).toBeEnabled() // notes stay editable
  // pinned: the reason is the pin, and the page still looks
  f.state.busy = null
  f.state.pin = { on: true, at: '2027-01-12T10:00:00Z' }
  await page.reload()
  await openSettings(page, 'updates')
  await expect(page.getByTestId('updates-install')).toBeDisabled()
  await expect(page.getByTestId('updates-why')).toContainText('pinned')
  await expect(page.getByTestId('updates-look')).toBeEnabled()
})

test('Pin is a switch that holds the app and releases it', async ({ page }) => {
  const { state } = await fake(page, { version: '1.0.1', versions: three(), state: 'up_to_date', check: { last_at: '2027-01-13T20:00:00Z', last_result: 'online' }, can_install: true })
  const asked = await actions(page, state)
  await open(page)
  const pin = page.getByRole('switch', { name: /Stay on this version/ })
  await pin.click()
  await expect(pin).toBeChecked()
  await pin.click()
  await expect(pin).not.toBeChecked()
  expect(asked.map((a) => a.method)).toEqual(['PUT', 'DELETE'])
})

test('Go back asks which settings: the copy from when that version was left, or today\'s', async ({ page }) => {
  const { state } = await fake(page, { version: '1.0.1', versions: three(), state: 'up_to_date', check: { last_at: '2027-01-13T20:00:00Z', last_result: 'online' }, can_install: true })
  const asked = await actions(page, state)
  await open(page)
  await page.getByTestId('updates-row-1.0.0').click()
  await page.getByTestId('updates-go-back').click()
  const ask = page.getByTestId('updates-ask')
  await expect(ask).toContainText('Go back to SkyCtl 1.0.0?')
  await expect(page.getByTestId('updates-copy')).toBeChecked()
  await expect(page.getByTestId('updates-settings-choice')).toContainText('guiding, power')
  await page.getByTestId('updates-keep').check()
  await page.getByTestId('updates-confirm').click()
  await expect(page.getByTestId('updates-install-box')).toHaveAttribute('data-phase', 'restoring')
  expect(asked[0]).toEqual({ path: '/api/updates/go-back', method: 'POST', body: { version: '1.0.0', settings: 'keep' } })
})

test('a version that did not start: the box went back by itself, says why, and the notice is read away', async ({ page }) => {
  const failed = { at: '2027-01-14T21:13:00Z', reason: 'no_answer', went_back: true }
  const { state } = await fake(page, {
    version: '1.0.1', state: 'available', check: avail, can_install: true,
    versions: [ver('1.0.2', { installable: true, failed }), ver('1.0.1', { running: true, good: true })],
    install: { id: 'u-1', mode: 'update', phase: 'ended', result: 'went_back', reason: 'no_answer', from: '1.0.1', to: '1.0.2', back_ok: true, journal: ['21:12 settings copied', '21:17 1.0.2 did not answer'] },
  })
  await actions(page, state)
  await open(page)
  const box = page.getByTestId('updates-install-box')
  await expect(box).toHaveAttribute('data-result', 'went_back')
  await expect(box).toContainText('1.0.2 did not start, so the computer went back to 1.0.1')
  await expect(box).toContainText('did not answer within 4 minutes')
  await box.getByText('Show what went wrong').click()
  await expect(page.getByTestId('updates-journal')).toContainText('1.0.2 did not answer')
  await expect(page.getByTestId('updates-row-1.0.2')).toContainText('failed')
  await expect(page.getByTestId('sbar-version-badge').or(page.locator('.sbar.has-msg')).first()).toBeAttached()
  await page.getByTestId('updates-dismiss').click()
  await expect(page.getByTestId('updates-install-box')).toHaveCount(0)
})

test('while the box restarts the page says so and keeps waiting', async ({ page }) => {
  const f = await fake(page, { version: '1.0.1', versions: three(), state: 'available', check: avail, can_install: true, install: { id: 'u-1', mode: 'update', phase: 'installing', from: '1.0.1', to: '1.0.2' } })
  await open(page)
  await page.route('**/api/updates', (r) => r.abort())
  await expect(page.getByTestId('updates-reconnecting')).toBeVisible({ timeout: 15000 })
  // it comes back as the new version: the page reloads itself
  await page.unroute('**/api/updates')
  f.state.version = '1.0.2'
  await page.route('**/api/updates', (r) => r.fulfill({ json: f.state }))
  await page.waitForEvent('load', { timeout: 20000 })
})

test('the simulated box: install 1.0.2, the helper is asked, and a recording refuses it with the reason', async ({ page, request }) => {
  const sim = (body: object) => request.post('/api/debug/sim-updates', { data: body })
  try {
    await sim({ reset: true, running: '1.0.1', versions: ['1.0.0', '1.0.1', '1.0.2'] })
    await open(page)
    await page.getByTestId('updates-look').click()
    await expect(page.getByTestId('updates-page')).toHaveAttribute('data-state', 'available')
    await page.getByTestId('updates-install').click()
    await page.getByTestId('updates-confirm').click()
    await expect.poll(async () => ((await (await sim({})).json()).sim.asked as { version: string }[]).map((a) => a.version)).toContain('1.0.2')
    // the helper's progress shows on the page, and starting a recording is refused meanwhile
    await sim({ progress: { v: 1, id: 'x', mode: 'update', phase: 'installing', from: '1.0.1', to: '1.0.2', updated_at: new Date().toISOString().replace(/[-:]|\.\d+/g, '') } })
    await expect(page.getByTestId('updates-install-box')).toHaveAttribute('data-phase', 'installing')
    const r = await request.post('/api/capture/single', { data: {} })
    expect(r.status()).toBe(409)
    expect((await r.json()).key).toBe('error.updates.locked')
    await sim({ progress: { v: 1, id: 'x', mode: 'update', phase: 'ended', result: 'done', from: '1.0.1', to: '1.0.2', ended_at: new Date().toISOString().replace(/[-:]|\.\d+/g, '') } })
    await expect(page.getByTestId('updates-install-box')).toHaveAttribute('data-result', 'done')
  } finally {
    await sim({ reset: true })
  }
})

test('the Windows app: the same page, and the sheet says it downloads, installs through the app and asks before going back', async ({ page }) => {
  const f = await fake(page, { version: '1.0.1', versions: three(), state: 'available', check: avail, can_install: true })
  f.state.platform = 'windows'
  await open(page)
  await page.getByTestId('updates-install').click()
  const ask = page.getByTestId('updates-ask')
  await expect(ask).toContainText('downloads 1.0.2 now and checks its signature')
  await expect(ask).toContainText('this app asks whether to go back to 1.0.1')
  await expect(ask).not.toContainText('kept on this computer')
})

test('release notes show their small markdown as text, with no asterisks and no markup from the note', async ({ page }) => {
  await fake(page, {
    version: '1.0.1',
    versions: [ver('1.0.1', { running: true, in_short: '**A beta is offered** to you, see `the log` and [the page](https://example.com/x).', before: 'Stop <b>now</b>.' })],
  })
  await open(page)
  const notes = page.getByTestId('updates-release-notes')
  await expect(notes.locator('strong')).toHaveText('A beta is offered')
  await expect(notes.locator('code')).toHaveText('the log')
  await expect(notes).not.toContainText('**')
  await expect(notes).toContainText('the page.')
  await expect(notes.locator('a')).toHaveCount(0)
  // somebody else's tags are only text
  await expect(notes).toContainText('Stop <b>now</b>.')
  await expect(notes.locator('b')).toHaveCount(0)
})
