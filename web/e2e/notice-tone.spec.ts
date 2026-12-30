import { expect, test } from '@playwright/test'

// A server notice keeps the tone of its level (owner, 2026-12-30, ui-guidelines "What goes where"): `ok` and `info` are not amber. The status is
// stubbed on the websocket, as the Spanish notice test does; nothing is changed on the simulators.
type Level = 'error' | 'warning' | 'info' | 'ok'
const notice = (level: Level, text: string) => ({ id: 9101, level, text, at: '12:00:00', acked: false })

for (const [level, tone] of [['error', 'bad'], ['warning', 'warn'], ['info', 'info'], ['ok', 'ok']] as [Level, string][]) {
  test(`a ${level} notice is drawn in the ${tone} tone`, async ({ page }) => {
    await page.routeWebSocket(/\/api\/ws/, (ws) => {
      const server = ws.connectToServer()
      server.onMessage((m) => {
        try { const s = JSON.parse(String(m)); s.notices = [notice(level, `A ${level} notice`)]; ws.send(JSON.stringify(s)) } catch { ws.send(m) }
      })
      ws.onMessage((m) => server.send(m))
    })
    await page.goto('/')
    const bar = page.locator('.sbar')
    await expect(bar).toContainText(`A ${level} notice`, { timeout: 10_000 })
    await expect(bar).toHaveClass(new RegExp(`\\b${tone}\\b`))
    if (tone !== 'warn') await expect(bar).not.toHaveClass(/\bwarn\b/)
  })
}
