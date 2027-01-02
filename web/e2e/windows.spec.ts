import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'

// What the page shows when the box runs on Windows (ADR 0094). The box under test runs on whatever this machine is, so its answers are
// rewritten on the way: the status says `windows` and the box's addresses are numbers, as the Windows server answers them.
const post = (page: Page, path: string, body: unknown = {}) => page.request.post(`/api${path}`, { data: body })
const ADDRESS = 'http://192.168.1.20:8080/'
const BY_NAME = 'http://sim-pc.local:8080/'
let blocked: { reason: string; network: string } | null = null

async function asWindows(page: Page) {
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => {
      const s = JSON.parse(String(m))
      if (s && typeof s === 'object' && 'capture' in s) Object.assign(s, { platform: 'windows', phone_blocked: blocked })
      ws.send(JSON.stringify(s))
    })
  })
  await page.route('**/api/status', async (route) => {
    const r = await route.fetch()
    await route.fulfill({ response: r, json: { ...(await r.json()), platform: 'windows', phone_blocked: blocked } })
  })
  await page.route('**/api/box', async (route) => {
    const r = await route.fetch()
    await route.fulfill({ response: r, json: { ...(await r.json()), addresses: [ADDRESS, BY_NAME] } })
  })
}

test.beforeEach(async ({ page }) => { blocked = null; await resetSimulators(page); await asWindows(page) })
test.afterEach(async ({ page }) => { await post(page, '/debug/sim-box-setup', { step: 'done' }) })

test('the setup greys the computer name with its reason and shows the number and the name', async ({ page }) => {
  await post(page, '/debug/sim-box-setup', { step: 'name' })
  let renamed = false
  page.on('request', (r) => { if (r.url().endsWith('/api/box/hostname')) renamed = true })
  await page.goto('/')
  await page.getByRole('button', { name: 'Start setup' }).click()
  await page.getByRole('button', { name: 'Next', exact: true }).click()
  const step = page.getByTestId('setup-name')
  await expect(step).toBeVisible()
  const host = step.getByRole('switch')
  await expect(host).toBeDisabled()
  await expect(host).not.toBeChecked()
  await expect(step).toContainText('Rename the computer in Windows Settings.')
  await expect(step.getByTestId('reach-list')).toContainText(ADDRESS)
  await expect(step.getByTestId('reach-list')).toContainText(BY_NAME)
  await expect(step).toContainText('A phone may need the number instead')
  await step.getByLabel('Name', { exact: true }).fill('Garden scope')
  await page.getByRole('button', { name: 'Next', exact: true }).click()
  await expect(page.getByTestId('setup-mode')).toBeVisible()
  expect(renamed).toBe(false)
})

test('Settings, Wi-Fi shows the network read only, with what to type on a phone and why it would not get in', async ({ page }) => {
  const reason = { key: 'error.wifi.windows', text: 'Windows manages this computer\'s network' }
  await page.route('**/api/wifi', (route) => route.fulfill({ json: { available: false, reason } }))
  await page.route('**/api/network', (route) => route.fulfill({ json: {
    available: true, phone_urls: [ADDRESS, BY_NAME], phone_blocked: { reason: 'public', network: 'Sim Home' }, routes: [], dns: [],
    interfaces: [{ name: 'Wi-Fi', kind: 'wifi', up: true, category: 'public', addresses: [{ family: 'ipv4', address: '192.168.1.20', prefix: 24 }] }],
  } }))
  await page.goto('/#settings/wifi')
  const wifi = page.getByTestId('wifi-page')
  await expect(wifi.getByTestId('wifi-unavailable')).toContainText('Windows manages')
  const net = wifi.getByTestId('wifi-netstatus')
  // closed on a phone, open on a wide screen (the component's own rule)
  if ((page.viewportSize()?.width ?? 1280) < 700) await net.getByText('Network status').click()
  await expect(net.getByTestId('net-phone')).toContainText(ADDRESS)
  await expect(net.getByTestId('net-category-public')).toBeVisible()
  await expect(net.getByTestId('phone-blocked-public')).toContainText('Private network')
})

test('a phone that Windows keeps out is said in the status bar and in the setup, with how to fix it', async ({ page }) => {
  blocked = { reason: 'public', network: 'Sim Home' }
  await page.goto('/')
  await expect(page.getByText('Phones cannot connect to this computer')).toBeVisible()
  await post(page, '/debug/sim-box-setup', { step: 'name' })
  await page.goto('/')
  await page.getByRole('button', { name: 'Start setup' }).click()
  await page.getByRole('button', { name: 'Next', exact: true }).click()
  await expect(page.getByTestId('setup-name').getByTestId('phone-blocked-public')).toContainText('works either way')
})

test('Settings, Box greys what Windows does itself', async ({ page }) => {
  await page.goto('/#settings/box')
  const box = page.getByTestId('box-page')
  await expect(box.getByTestId('box-host')).toBeDisabled()
  await expect(box).toContainText('Rename the computer in Windows Settings.')
  await expect(box.getByTestId('reach-list')).toContainText(ADDRESS)
  await expect(box.getByTestId('reach-list')).toContainText(BY_NAME)
})

test('Settings, Sky downloads the colour picture, shows the progress, can cancel, and removes it', async ({ page }) => {
  const total = 83_667_928
  let state = { available: true, installed: null as string | null, latest: false, version: '0.1.0-beta.5', total_bytes: total, done_bytes: 0, phase: 'idle', paused: false, error: null as unknown }
  const calls: string[] = []
  await page.route('**/api/sky/colour**', async (route) => {
    const r = route.request()
    const path = new URL(r.url()).pathname.replace('/api/sky/colour', '')
    if (r.method() !== 'GET') calls.push(`${r.method()} ${path}`)
    if (path === '/download') state = { ...state, phase: 'downloading', done_bytes: 20_000_000, error: null }
    if (path === '/cancel') state = { ...state, phase: 'idle', done_bytes: 0 }
    if (r.method() === 'DELETE') state = { ...state, installed: null, latest: false }
    await route.fulfill({ json: state })
  })
  await page.goto('/#settings/sky')
  const box = page.getByTestId('sky-colour-download')
  const download = box.getByRole('button', { name: 'Download the colour picture (84 MB)' })
  await expect(box.getByTestId('sky-colour-missing')).toContainText('84 MB')
  await expect(page.getByText('sudo apt install')).toHaveCount(0)
  await download.click()
  await expect(box.getByTestId('sky-colour-progress')).toHaveText('Downloading: 20 of 84 MB')
  await box.getByRole('button', { name: 'Cancel' }).click()
  await expect(box.getByTestId('sky-colour-progress')).toHaveCount(0)

  await download.click()
  await expect(box.getByTestId('sky-colour-progress')).toBeVisible()
  state = { ...state, phase: 'idle', installed: state.version, latest: true }
  await expect(box.getByTestId('sky-colour-ready')).toContainText(state.version)
  await box.getByRole('button', { name: 'Remove the colour picture' }).click()
  await expect(box.getByTestId('sky-colour-missing')).toBeVisible()

  state = { ...state, error: { key: 'error.sky.colour_download', params: {}, text: 'the colour sky picture could not be downloaded' } }
  await page.reload()
  await expect(box.getByRole('alert')).toContainText('could not be downloaded')
  expect(calls).toEqual(['POST /download', 'POST /cancel', 'POST /download', 'DELETE '])
})
