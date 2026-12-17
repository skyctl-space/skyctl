import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'

// The Sky sheet follows the profile (milestone I10, ADR 0021): the profile chooses the first tab and the order of the bodies, and it never hides or locks
// anything. The profile is set through the real simulator API; the sky's own routes are answered by the test (the simulators have no sky pack).

const put = (page: Page, path: string, body: unknown) => page.request.put(`/api${path}`, { data: body })
const json = (route: import('@playwright/test').Route, status: number, body: unknown) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) })

async function open(page: Page, profile: string) {
  await put(page, '/profile', { id: profile })
  await page.route(/\/api\/sky\/objects\/[^?]+/, (r) => json(r, 503, { error: 'no data', key: 'error.sky.no_data' }))
  await page.goto('/')
  await page.getByRole('tab', { name: /^Aim/ }).click()
  await page.getByTestId('sky-entry').click()
  await expect(page.getByTestId('sky-sheet')).toBeVisible()
}

test.describe('Sky sheet and the profile', () => {
  test.beforeEach(async ({ page }) => {
    await resetSimulators(page)
    await put(page, '/site', { latitude: 40, longitude: -105 })
    await page.addInitScript(() => localStorage.removeItem('rf-sky-recents'))
  })
  test.afterEach(async ({ page }) => { await page.unrouteAll({ behavior: 'ignoreErrors' }); await put(page, '/profile', { id: 'sun_ha' }) })

  for (const p of ['sun_white', 'sun_ha']) {
    test(`${p}: opens on the solar system with the Sun's safety words up front; search stays available`, async ({ page }) => {
      await open(page, p)
      await expect(page.getByTestId('sky-solar')).toBeVisible()
      await expect(page.getByTestId('sky-sun-safety')).toContainText('solar filter')
      await expect(page.getByTestId('sky-solar-row').first()).toHaveAttribute('data-body', 'sun')
      await expect(page.getByTestId('sky-search')).toBeEnabled()
      await page.getByTestId('sky-tab-recent').click()
      await expect(page.getByTestId('sky-home')).toContainText('A name or a number still finds')
      const w = await page.evaluate(() => [document.documentElement.scrollWidth, window.innerWidth])
      expect(w[0]).toBeLessThanOrEqual(w[1])
    })
  }

  test('moon: the Moon is the first row and says its phase', async ({ page }) => {
    await open(page, 'moon')
    await expect(page.getByTestId('sky-solar-row').first()).toHaveAttribute('data-body', 'moon')
    await expect(page.getByTestId('sky-moon-line')).toContainText(/% lit, (waxing|waning)/)
    await expect(page.getByTestId('sky-sun-safety')).toHaveCount(0)
  })

  test('planet: the planets that are up come first, highest first; a body is never locked', async ({ page }) => {
    // the bodies are set here, so the order does not depend on the time of day
    const at = (id: string, name: string, alt: number) => ({ id, name, altitude_deg: alt, azimuth_deg: 180, ra_hours: 5, dec_deg: 10 })
    await page.routeWebSocket(/\/api\/ws/, (ws) => {
      const server = ws.connectToServer()
      server.onMessage((m) => { try { const st = JSON.parse(String(m)); st.sky_targets = [at('moon', 'Moon', 20), at('mars', 'Mars', 10), at('jupiter', 'Jupiter', 50), at('saturn', 'Saturn', -5), at('venus', 'Venus', 70)]; ws.send(JSON.stringify(st)) } catch { ws.send(m) } })
      ws.onMessage((m) => server.send(m))
    })
    await open(page, 'planet')
    const rows = page.getByTestId('sky-solar-row')
    await expect(rows.first()).toHaveAttribute('data-body', 'venus')
    await expect(rows).toHaveCount(6)
    const order = await rows.evaluateAll((els) => els.map((e) => e.getAttribute('data-body')))
    expect(order).toEqual(['venus', 'jupiter', 'mars', 'saturn', 'moon', 'sun'])
    await expect(rows.nth(3)).toContainText('Below the horizon now')
    await rows.first().click()
    await expect(page).toHaveURL(/#sky\/body%3A/)
  })

  const night = { site: { lat_deg: 40, lon_deg: -105 }, objects: [
    { id: 'dso:NGC 224', name: 'M 31', kind: 'galaxy', mag: 3.4, best_time: 1790000000, max_alt_deg: 78, hours_above: 6.5, meets: true, moon_separation_deg: 90, warning: null },
    { id: 'dso:NGC 5457', name: 'M 101', kind: 'galaxy', mag: 7.9, best_time: 1790003600, max_alt_deg: 41, hours_above: 2.5, meets: true, moon_separation_deg: 20, warning: 'sky.tonight.moon_near' },
  ] }
  test('other: Tonight leads, the solar system is the last tab and still opens', async ({ page }) => {
    await page.route(/\/api\/sky\/tonight/, (r) => json(r, 200, night))
    await open(page, 'other')
    await expect(page.getByTestId('sky-solar')).toHaveCount(0)
    await expect(page.getByTestId('sky-sheet').getByRole('tab').first()).toHaveAttribute('data-testid', 'sky-tab-tonight')
    await expect(page.getByTestId('sky-tonight-row')).toHaveCount(2)
    await expect(page.getByTestId('sky-tonight-row').first()).toContainText('78° high')
    await expect(page.getByTestId('sky-tonight-row').first()).toContainText('6.5 h in the dark')
    await expect(page.getByTestId('sky-tonight-warning')).toContainText('The Moon is 20° away')
    await page.getByTestId('sky-tab-solar').click()
    await expect(page.getByTestId('sky-solar')).toBeVisible()
    await page.getByTestId('sky-tab-tonight').click()
    await page.getByTestId('sky-tonight-row').first().click()
    await expect(page).toHaveURL(/#sky\/dso%3ANGC%20224|#sky\/dso%3ANGC%2B224|#sky\/dso/)
    await expect(page.getByTestId('sky-sun-safety')).toHaveCount(0)
  })

  test('other without a site: Tonight says why and how to fix it', async ({ page }) => {
    await page.route(/\/api\/sky\/tonight/, (r) => json(r, 200, { site: null, reason_key: 'error.sky.no_site', objects: [], bodies: [], total: 0 }))
    await open(page, 'other')
    await expect(page.getByTestId('sky-tonight-nosite')).toContainText('set the site first')
    await expect(page.getByTestId('sky-tonight-nosite').getByRole('button')).toBeVisible()
  })

  for (const w of [320, 360, 390]) {
    for (const p of ['sun_ha', 'other']) {
      test(`${p} at ${w} px: the tab strip and the rows fit and are 44 px high`, async ({ page }) => {
        await page.route(/\/api\/sky\/tonight/, (r) => json(r, 200, night))
        await page.setViewportSize({ width: w, height: 800 })
        await open(page, p)
        await expect(page.getByTestId(p === 'other' ? 'sky-tonight' : 'sky-solar')).toBeVisible()
        const m = await page.evaluate(() => {
          const bad: string[] = []
          const vw = window.innerWidth
          for (const el of Array.from(document.querySelectorAll<HTMLElement>('[data-testid=sky-sheet] [role=tab], [data-testid=sky-solar-row], [data-testid=sky-tonight-row]'))) {
            const r = el.getBoundingClientRect()
            if (r.height < 44) bad.push('short ' + (el.textContent ?? '').slice(0, 20) + ' ' + r.height)
            if (r.right > vw + 0.5 || r.left < -0.5) bad.push('wide ' + (el.textContent ?? '').slice(0, 20))
          }
          return { bad, over: document.documentElement.scrollWidth - vw }
        })
        expect(m.bad).toEqual([])
        expect(m.over).toBeLessThanOrEqual(0)
      })
    }
  }
})
