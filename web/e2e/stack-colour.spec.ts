import { expect, test } from '@playwright/test'
import { deflateSync } from 'node:zlib'

// ADR 0041: a one-shot colour recording is stacked as three planes. The file view says so (a Colour tag, with the pattern in its tooltip)
// and shows the stack's thumbnail in colour. The simulators make no stacks, so the folder listing and the thumbnails are answered here.

const DAY = 'stacks/2026-12-10'

function crc32(buf: Buffer): number {
  let c = ~0
  for (const b of buf) {
    c ^= b
    for (let k = 0; k < 8; k++) c = (c >>> 1) ^ (0xedb88320 & -(c & 1))
  }
  return ~c >>> 0
}
function chunk(type: string, data: Buffer): Buffer {
  const len = Buffer.alloc(4); len.writeUInt32BE(data.length)
  const body = Buffer.concat([Buffer.from(type, 'ascii'), data])
  const crc = Buffer.alloc(4); crc.writeUInt32BE(crc32(body))
  return Buffer.concat([len, body, crc])
}
/** An RGB PNG of 8 by 4 pixels: an orange left half and a blue right half. */
function colourPng(): Buffer {
  const w = 8, h = 4
  const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(w, 0); ihdr.writeUInt32BE(h, 4); ihdr[8] = 8; ihdr[9] = 2
  const rows: number[] = []
  for (let y = 0; y < h; y++) {
    rows.push(0)
    for (let x = 0; x < w; x++) rows.push(...(x < w / 2 ? [230, 120, 30] : [30, 90, 230]))
  }
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ihdr), chunk('IDAT', deflateSync(Buffer.from(rows))), chunk('IEND', Buffer.alloc(0))])
}

const stack = (n: number, info: Record<string, unknown>) => ({
  name: `stack_seq_${n}.fits`, path: `${DAY}/stack_seq_${n}.fits`, dir: false, type: 'stack', size: 33_000_000, files: 1, capped: false, modified: 1_796_000_000 + n * 60,
  from: { source: `2026-12-10/seq_${n}.ser`, info: { frames: 300, kept: 75, seconds: 41, dark: true, flat: false, ...info } }, measured: true,
})

test('a colour stack is tagged and its thumbnail is the colour picture', async ({ page }) => {
  const asked: string[] = []
  await page.addInitScript((d) => { sessionStorage.setItem('rf-fm-cwd', d); localStorage.setItem('rf-fm-view', 'list') }, DAY)
  await page.route('**/api/files/list?**', (route) => {
    const u = new URL(route.request().url())
    if (u.searchParams.get('path') === DAY) return route.fulfill({ json: { path: DAY, entries: [stack(1, { colour: true, bayer: 'RGGB' }), stack(2, {})] } })
    return route.continue()
  })
  await page.route('**/api/stack/thumb/**', (route) => { asked.push(new URL(route.request().url()).pathname); return route.fulfill({ status: 200, contentType: 'image/png', body: colourPng() }) })
  await page.goto('/')
  await page.getByRole('tab', { name: /^Record/ }).click()
  await page.getByRole('button', { name: /Files/ }).first().click()
  const fm = page.getByRole('dialog', { name: 'Files' })
  const colour = fm.locator('.fm-row', { hasText: 'stack_seq_1.fits' })
  const mono = fm.locator('.fm-row', { hasText: 'stack_seq_2.fits' })
  await expect(colour.locator('.fm-colour')).toHaveText('Colour')
  await expect(colour.locator('.fm-colour')).toHaveAttribute('title', /RGGB mosaic.*not white balanced/)
  await expect(mono.locator('.fm-colour')).toHaveCount(0)
  // the thumbnail loaded, and it is a colour picture (the test's PNG is orange on the left and blue on the right)
  const img = colour.locator('img.fm-thumb')
  await expect(img).toHaveJSProperty('naturalWidth', 8)
  const px = await img.evaluate((el: HTMLImageElement) => {
    const c = document.createElement('canvas'); c.width = el.naturalWidth; c.height = el.naturalHeight
    const g = c.getContext('2d')!; g.drawImage(el, 0, 0)
    return { left: Array.from(g.getImageData(1, 1, 1, 1).data), right: Array.from(g.getImageData(6, 1, 1, 1).data) }
  })
  expect(px.left[0]).toBeGreaterThan(px.left[2] + 100)
  expect(px.right[2]).toBeGreaterThan(px.right[0] + 100)
  expect(asked.some((p) => p.endsWith('/stack/thumb/2026-12-10/stack_seq_1.fits'))).toBe(true)
})

test.afterEach(async ({ page }) => {
  await page.request.post('/api/camera/open', { data: { driver: 'simulator', id: 'sim0' } })
  await page.request.put('/api/capture/after-burst', { data: { mode: 'video' } })
})

// ADR 0041 / issue #369: the Pi stacker stacks colour recordings as three planes, so a colour camera must be able to
// choose a stacking mode under After each burst (before, the modes were greyed with the mono-only reason).
test('a colour camera can choose a stacking mode under After each burst', async ({ page }) => {
  await page.request.post('/api/camera/open', { data: { driver: 'simulator', id: 'sim_osc' } })
  await expect.poll(async () => ((await (await page.request.get('/api/status')).json()) as { camera: { bayer?: string } | null }).camera?.bayer, { timeout: 10_000 }).toBe('RGGB')
  await page.request.put('/api/capture/after-burst', { data: { mode: 'video' } })
  await page.goto('/')
  await page.getByRole('tab', { name: /^Record/ }).click()
  await page.locator('.rec-row', { hasText: 'After each burst' }).click()
  await expect(page.getByText(/only handles mono/)).toHaveCount(0)
  for (const name of [/Video \+ stack/, /Stack only/, /Best frames \+ stack/]) await expect(page.getByRole('button', { name })).toBeEnabled()
})
