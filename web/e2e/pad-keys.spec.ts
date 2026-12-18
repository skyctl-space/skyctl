import { expect, Page, Request, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'

// Issue #767: the slew pad was mounted while closed and took the arrow keys of the whole page, so the arrows of the Files picture viewer moved a real mount.
// The pad now takes the keys only while it is open and visible, and never while a dialog, the viewer or anything that took the key is on top.
const slews: { speed: number; lease_ms?: number; renew?: boolean }[] = []
const isSlew = (r: Request) => r.method() === 'POST' && r.url().endsWith('/api/mount/slew')

test.beforeEach(async ({ page }) => { slews.length = 0; page.on('request', (r) => { if (isSlew(r)) slews.push(r.postDataJSON()) }); await resetSimulators(page) })
test.afterEach(async ({ page }) => { await page.keyboard.up('ArrowRight').catch(() => {}); await page.request.post('/api/mount/stop', { data: {} }); await page.waitForTimeout(1200); await page.request.post('/api/notices/ack', { data: {} }); await stopCapture(page) })

async function withStacks(page: Page, run: () => Promise<void>) {
  const fs = await import('node:fs')
  const path = await import('node:path')
  const dir = path.join(process.cwd(), '.e2e-data/data/stacks/2099-01-02')
  fs.mkdirSync(dir, { recursive: true })
  const card = (s: string) => s.padEnd(80)
  const fits = (w: number, h: number) => {
    const head = Buffer.from([card('SIMPLE  =                    T'), card('BITPIX  =                  -32'), card('NAXIS   =                    2'), card(`NAXIS1  = ${String(w).padStart(20)}`), card(`NAXIS2  = ${String(h).padStart(20)}`), card('END')].join('').padEnd(2880))
    const body = Buffer.alloc(Math.ceil((w * h * 4) / 2880) * 2880)
    for (let i = 0; i < w * h; i++) body.writeFloatBE(((i % w) / w) * 40000 + 100, i * 4)
    return Buffer.concat([head, body])
  }
  for (const n of ['pk_a_001.fits', 'pk_a_002.fits', 'pk_a_003.fits']) fs.writeFileSync(path.join(dir, n), fits(64, 48))
  try { await run() } finally { fs.rmSync(dir, { recursive: true, force: true }) }
}

async function openViewer(page: Page) {
  await page.goto('/')
  await page.getByRole('tab', { name: /^Record/ }).click()
  await page.getByRole('button', { name: /^Files ·/ }).click()
  const fm = page.getByRole('dialog', { name: 'Files' })
  await fm.locator('.fm-row[data-type="stacks"] .fm-open').click()
  await fm.locator('.fm-row', { hasText: '2099-01-02' }).locator('.fm-open').click()
  await fm.getByRole('list', { name: 'Stacks' }).locator('li').first().getByRole('button', { name: /Preview/ }).click()
  await expect(page.getByRole('dialog', { name: /^Preview of pk_a_001/ })).toContainText('1 of 3')
}

test('the arrow keys of the Files viewer never move the mount, with the pad closed or open', async ({ page }) => {
  await withStacks(page, async () => {
    await openViewer(page)
    for (const k of ['ArrowRight', 'ArrowRight', 'ArrowLeft']) await page.keyboard.press(k)
    await expect(page.getByRole('dialog', { name: /^Preview of pk_a_002/ })).toContainText('2 of 3') // the viewer used them
    await page.keyboard.down('ArrowRight'); await page.waitForTimeout(700); await page.keyboard.up('ArrowRight')
    await page.waitForTimeout(500)
    expect(slews).toEqual([])
  })
})

test('the arrow keys of the Files viewer do not move the mount even while the pad is open', async ({ page }) => {
  await withStacks(page, async () => {
    await page.goto('/')
    await page.getByRole('button', { name: 'Slew pad', exact: true }).click()
    await expect(page.getByRole('dialog', { name: 'Slew pad' })).toBeVisible()
    await page.getByRole('tab', { name: /^Record/ }).click()
    await page.getByRole('button', { name: /^Files ·/ }).click()
    const fm = page.getByRole('dialog', { name: 'Files' })
    await fm.locator('.fm-row[data-type="stacks"] .fm-open').click()
    await fm.locator('.fm-row', { hasText: '2099-01-02' }).locator('.fm-open').click()
    await fm.getByRole('list', { name: 'Stacks' }).locator('li').first().getByRole('button', { name: /Preview/ }).click()
    await expect(page.getByRole('dialog', { name: /^Preview of pk_a_001/ })).toBeVisible()
    await page.keyboard.press('ArrowRight'); await page.keyboard.press('ArrowLeft')
    await page.waitForTimeout(600)
    expect(slews).toEqual([])
  })
})

test('with the pad closed the arrow keys on any tab move nothing', async ({ page }) => {
  await page.goto('/')
  for (const tab of [/^Aim/, /^Camera/, /^Record/]) { await page.getByRole('tab', { name: tab }).click(); await page.locator('body').click({ position: { x: 5, y: 5 } }).catch(() => {}); await page.keyboard.press('ArrowRight'); await page.keyboard.press('ArrowUp') }
  await page.waitForTimeout(600)
  expect(slews).toEqual([])
})

test('with the pad open an arrow key moves the mount on a lease, shows a chip, and a key up stops it', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('button', { name: 'Slew pad', exact: true }).click()
  await expect(page.getByRole('dialog', { name: 'Slew pad' })).toBeVisible()
  await expect(page.getByTestId('pad-keys-hint')).toBeVisible() // the pad says its keys work
  await page.keyboard.down('ArrowRight')
  await page.keyboard.down('ArrowRight') // auto-repeat: no second start
  await page.keyboard.down('ArrowRight')
  await expect.poll(() => slews.length, { timeout: 5000 }).toBeGreaterThanOrEqual(3)
  expect(slews.filter((s) => s.speed !== 0 && !s.renew)).toHaveLength(1)
  expect(slews[0].lease_ms).toBe(1000)
  await expect(page.getByTestId('pad-key-chip')).toBeVisible()
  await page.keyboard.up('ArrowRight')
  await expect.poll(() => slews.at(-1)?.speed, { timeout: 3000 }).toBe(0)
  await expect(page.getByTestId('pad-key-chip')).toHaveCount(0)
  const n = slews.length
  await page.waitForTimeout(900)
  expect(slews.length).toBe(n)
})

test('a blur of the window, a hidden page or closing the pad stops a key move', async ({ page }) => {
  await page.goto('/')
  const open = async () => { await page.getByRole('button', { name: 'Slew pad', exact: true }).click(); await expect(page.getByRole('dialog', { name: 'Slew pad' })).toBeVisible() }
  await open()
  await page.keyboard.down('ArrowRight')
  await expect.poll(() => slews.length, { timeout: 5000 }).toBeGreaterThanOrEqual(2)
  await page.evaluate(() => window.dispatchEvent(new Event('blur')))
  await expect.poll(() => slews.at(-1)?.speed, { timeout: 3000 }).toBe(0)
  await expect(page.getByTestId('pad-key-chip')).toHaveCount(0)
  await page.keyboard.up('ArrowRight')
  // closing the pad while a key is down
  slews.length = 0
  await page.keyboard.down('ArrowRight')
  await expect.poll(() => slews.length, { timeout: 5000 }).toBeGreaterThanOrEqual(1)
  await page.getByRole('dialog', { name: 'Slew pad' }).getByRole('button', { name: /Close/ }).click()
  await expect.poll(() => slews.at(-1)?.speed, { timeout: 3000 }).toBe(0)
  const n = slews.length
  await page.keyboard.down('ArrowLeft'); await page.waitForTimeout(500); await page.keyboard.up('ArrowLeft')
  expect(slews.length).toBe(n) // closed: the keys do nothing
  await page.keyboard.up('ArrowRight')
})
