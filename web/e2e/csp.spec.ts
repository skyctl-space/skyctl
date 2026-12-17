import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { SKYVIEW_VERSION } from './skyview-version'

// The Content-Security-Policy the server sends (ADR 0070, crates/server/src/webheaders.rs): the page's own script is the only script, and nothing the
// page truly uses is blocked. Each main screen, the Settings sections and the API description page are opened and any violation (the browser's
// `securitypolicyviolation` event, a console message that names the policy) fails the test. On the simulators.

async function watch(page: Page) {
  const seen: string[] = []
  page.on('console', m => { if (/content security policy|refused to (load|execute|connect|apply)/i.test(m.text())) seen.push(`console: ${m.text()}`) })
  page.on('pageerror', e => { if (/content security policy/i.test(e.message)) seen.push(`pageerror: ${e.message}`) })
  await page.addInitScript(() => {
    ;(window as unknown as { __csp: string[] }).__csp = []
    document.addEventListener('securitypolicyviolation', e => (window as unknown as { __csp: string[] }).__csp.push(`${e.violatedDirective} ${e.blockedURI}`))
  })
  return async () => [...seen, ...(await page.evaluate(() => (window as unknown as { __csp?: string[] }).__csp ?? [])).map(v => `violation: ${v}`)]
}

test.beforeEach(async ({ page }) => { await resetSimulators(page) })

test('every answer carries the policy, nosniff and no-referrer', async ({ page }) => {
  for (const path of ['/', '/api/status', '/api/hello', '/favicon.svg']) {
    const r = await page.request.get(path)
    const h = r.headers()
    expect(h['content-security-policy'], path).toContain("script-src 'self' 'wasm-unsafe-eval'")
    expect(h['content-security-policy'], path).toContain("object-src 'none'")
    expect(h['x-content-type-options'], path).toBe('nosniff')
    expect(h['referrer-policy'], path).toBe('no-referrer')
  }
  const refused = await page.request.get('/api/no-such-route')
  expect(refused.headers()['x-content-type-options'], 'an error answer too').toBe('nosniff')
})

test('the main screens and the settings load with no violation of the policy', async ({ page }) => {
  const violations = await watch(page)
  await page.goto('/')
  // the live picture is the preview stream: it must load under img-src
  await expect.poll(() => page.evaluate(() => { const i = document.querySelector('img[src^="/stream.mjpg"]') as HTMLImageElement | null; return i ? i.naturalWidth : -1 }), { timeout: 15_000 }).toBeGreaterThan(0)
  for (const name of ['Camera', 'Aim', 'Track', 'Record', 'More']) {
    const tab = page.getByRole('tab', { name: new RegExp('^' + name) })
    await tab.click()
    await expect(tab).toHaveAttribute('aria-selected', 'true')
  }
  await page.getByTestId('settings-gear').click()
  const dlg = page.getByRole('dialog', { name: 'Settings', exact: true })
  await expect(dlg).toBeVisible()
  const rows = page.locator('[data-testid^="settings-row-"]')
  const ids = await rows.evaluateAll(els => els.map(e => (e.getAttribute('data-testid') ?? '').replace('settings-row-', '')))
  expect(ids.length).toBeGreaterThan(3)
  for (const id of ids) {
    await page.getByTestId(`settings-row-${id}`).click()
    await expect(page.getByTestId('settings-page')).toHaveAttribute('data-section', id)
    const back = page.getByRole('button', { name: 'Back to the list of settings' }) // the phone shows the list or a page; the desktop both
    if (await back.count()) await back.click()
  }
  expect(await violations()).toEqual([])
})

test('the API description page runs its own script and loads with no violation', async ({ page }) => {
  const violations = await watch(page)
  await page.goto('/api/docs')
  await expect(page.locator('#ops .op').first()).toBeVisible()
  expect(await violations()).toEqual([])
})

test('inline script is refused by the policy', async ({ page }) => {
  const violations = await watch(page)
  await page.goto('/')
  await page.evaluate(() => {
    const s = document.createElement('script')
    s.textContent = 'window.__ran = true'
    document.body.appendChild(s)
  })
  await expect.poll(async () => (await violations()).length).toBeGreaterThan(0)
  expect(await page.evaluate(() => (window as unknown as { __ran?: boolean }).__ran)).toBeUndefined()
})

// The sky map's module (milestone I5): the box serves the skyview component at /sky/skyview/<version>/ (a tiny stand-in module here), and the policy
// lets a page compile WebAssembly BY NAME ('wasm-unsafe-eval' on script-src) while eval and the like stay refused: a wildcard or 'unsafe-eval' would
// let a hostile imported name run script on an origin that can move the mount (ADR 0070).
test('the policy lets a page instantiate a wasm module from the box and still refuses eval', async ({ page }) => {
  const violations = await watch(page)
  const r = await page.request.get(`/sky/skyview/${SKYVIEW_VERSION}/skyview_wasm_bg.wasm`)
  expect(r.status()).toBe(200)
  expect(r.headers()['content-type']).toBe('application/wasm')
  expect(r.headers()['cache-control']).toBe('public, max-age=31536000, immutable')
  expect(r.headers()['x-content-type-options']).toBe('nosniff')
  expect((await page.request.get(`/sky/skyview/${SKYVIEW_VERSION}/nope.wasm`)).status()).toBe(404)
  expect((await page.request.get('/sky/pack/2026.12.1/manifest.json')).status()).toBe(404)
  await page.goto('/')
  const out = await page.evaluate(async (version) => {
    const res: { wasm: string; evalRefused: boolean; fnRefused: boolean } = { wasm: '', evalRefused: false, fnRefused: false }
    try { const m = await WebAssembly.instantiateStreaming(fetch(`/sky/skyview/${version}/skyview_wasm_bg.wasm`), {}); res.wasm = m.instance ? 'ok' : 'no instance' } catch (e) { res.wasm = String(e) }
    try { (0, eval)('1+1') } catch { res.evalRefused = true }
    try { new Function('return 1')() } catch { res.fnRefused = true }
    return res
  }, SKYVIEW_VERSION)
  expect(out.wasm).toBe('ok')
  expect(out.evalRefused, 'eval stays refused').toBe(true)
  expect(out.fnRefused, 'new Function stays refused').toBe(true)
  // the refused eval and Function are the policy doing its work: the one violation the test expects, nothing else
  const seen = (await violations()).filter(v => !/eval|unsafe-eval/i.test(v))
  expect(seen).toEqual([])
})
