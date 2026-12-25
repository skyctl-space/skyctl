import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'

// What the page shows when the box runs on Windows (experimental, ADR 0094). The box under test runs on whatever this machine is, so its answers are
// rewritten on the way: the status says `windows` and the box's addresses are numbers, as the Windows server answers them.
const post = (page: Page, path: string, body: unknown = {}) => page.request.post(`/api${path}`, { data: body })
const ADDRESS = 'http://192.168.1.20:8080/'

async function asWindows(page: Page) {
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => {
      const s = JSON.parse(String(m))
      if (s && typeof s === 'object' && 'capture' in s) s.platform = 'windows'
      ws.send(JSON.stringify(s))
    })
  })
  await page.route('**/api/status', async (route) => {
    const r = await route.fetch()
    await route.fulfill({ response: r, json: { ...(await r.json()), platform: 'windows' } })
  })
  await page.route('**/api/box', async (route) => {
    const r = await route.fetch()
    await route.fulfill({ response: r, json: { ...(await r.json()), addresses: [ADDRESS] } })
  })
}

test.beforeEach(async ({ page }) => { await resetSimulators(page); await asWindows(page) })
test.afterEach(async ({ page }) => { await post(page, '/debug/sim-box-setup', { step: 'done' }) })

test('the setup greys the computer name with its reason and shows the number, not a .local name', async ({ page }) => {
  await post(page, '/debug/sim-box-setup', { step: 'name' })
  let renamed = false
  page.on('request', (r) => { if (r.url().endsWith('/api/box/hostname')) renamed = true })
  await page.goto('/')
  await page.getByRole('button', { name: 'Start setup' }).click()
  const step = page.getByTestId('setup-name')
  await expect(step).toBeVisible()
  const host = step.getByRole('switch')
  await expect(host).toBeDisabled()
  await expect(host).not.toBeChecked()
  await expect(step).toContainText('Rename the computer in Windows Settings.')
  await expect(step.getByTestId('reach-list')).toContainText(ADDRESS)
  await expect(step).not.toContainText('.local')
  await step.getByLabel('Name', { exact: true }).fill('Garden scope')
  await page.getByRole('button', { name: 'Next', exact: true }).click()
  await expect(page.getByTestId('setup-mode')).toBeVisible()
  expect(renamed).toBe(false)
})

test('Settings, Box greys what Windows does itself', async ({ page }) => {
  await page.goto('/#settings/box')
  const box = page.getByTestId('box-page')
  await expect(box.getByTestId('box-host')).toBeDisabled()
  await expect(box).toContainText('Rename the computer in Windows Settings.')
  await expect(box.getByTestId('reach-list')).toContainText(ADDRESS)
  await expect(box).not.toContainText('.local')
})
