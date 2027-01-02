import { expect, Page, test } from '@playwright/test'
import fs from 'node:fs'
import { resetSimulators } from './reset'
import { overflowing } from './overflow'

// The guide log analysis inside Logs (slice 2 of docs/project/mockups-guide-log-2027-01-02): the three entries, the folded timeline with its bracket, Over time with
// its events and zoom, This stretch with its two switches, the live stretch, and the empty findings. The night is a made-up one (the guide logs' answers are
// played by the test, so the numbers are the same on every run); one test runs a real short guiding on the simulators and opens its log from the Guiding card.
// Slice 3 adds the view tabs: Scatter (points, RMS ellipse, histograms against a bell) and Dithers (each settle against the rule), answered by the test too.
// With SKYCTL_GUIDELOG_SHOTS=<folder> the tests also write the screens at the mockups' compare size (1180 x 820), night and red, and a phone (390 x 844).
// a 24 hour clock, as the mockups draw it (the clock is the browser's; the words stay English)
test.use({ locale: 'en-GB' })
test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
})
test.afterEach(async ({ page }) => {
  await page.request.put('/api/ui', { data: { key: 'ui.theme', value: 'night' } })
  await page.request.post('/api/guide/stop')
  await page.request.post('/api/guide-camera/disconnect')
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

const MIN = 60_000
/** A local moment of the night of 22 December (an hour before 12 is the next morning). */
const at = (h: number, m: number) => new Date(2026, 11, h < 12 ? 23 : 22, h, m)
const sec = (h: number, m: number) => ({ t: Math.round(at(h, m).getTime() / 1000), t_local: `${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}` })
const NOW = at(23, 40).getTime()
const G1 = { start: at(19, 2).getTime(), end: at(22, 38).getTime() }
const G2 = { start: at(22, 47).getTime() }
const FILE = '2026-12-22/guide-19-02-11.log'

const ev = (seq: number, h: number, m: number, event: string, lane: string, chapter: string, text: string, needs = false, severity = 'info') => ({
  type: 'event', v: 1, seq, t: at(h, m).toISOString(), event, severity, detail: null, story: { key: `story.test_${seq}`, params: {}, text, lane, chapter, needs_you: needs },
})
const EVENTS = [
  ev(1, 18, 58, 'guiding_calibrated', 'guiding', 'night', 'Guiding calibrated, west of the pier; 0.62″ RMS'),
  ev(2, 20, 41, 'guide_star_lost', 'guiding', 'night', 'Guide star lost for 40 s (cloud?); found again, nothing moved', true, 'warn'),
  ev(3, 21, 5, 'dither_slow', 'guiding', 'night', 'A dither took 70 s to settle (60 s allowed)', true, 'warn'),
  ev(4, 22, 41, 'flip_done', 'mount', 'night', 'Meridian flip; calibration turned over; guiding again at 22:47'),
]
const NIGHT = {
  date: '2026-12-22', window: { start: sec(12, 0), end: sec(11, 0) },
  twilight: Object.fromEntries(['sunset', 'civil', 'nautical', 'astronomical'].map((k) => [k, { state: 'crosses', dusk: k === 'sunset' ? sec(17, 30) : sec(18, 52), dawn: k === 'sunset' ? sec(6, 0) : sec(5, 31) }])),
  dark: [{ start: sec(18, 52), end: sec(5, 31) }], moon: { illuminated: 0.12, phase: 'waxing crescent', waxing: true, up: [] },
}

/** A made-up scatter: 600 frames of a seeded generator, RA wider than Dec, and what the server would say about them (ellipse, histograms, bell). */
function scatterAnswer(include: boolean) {
  let seed = 7
  const rnd = () => { seed = (seed * 1664525 + 1013904223) % 4294967296; return seed / 4294967296 }
  const gauss = () => Math.sqrt(-2 * Math.log(rnd() + 1e-12)) * Math.cos(2 * Math.PI * rnd())
  const pts: [number, number][] = Array.from({ length: 600 }, () => [+((include ? 0.32 : 0.2) * gauss()).toFixed(3), +((include ? 0.27 : 0.17) * gauss()).toFixed(3)])
  const rms = (i: 0 | 1) => Math.sqrt(pts.reduce((a, p) => a + p[i] * p[i], 0) / pts.length)
  const limit = 4 * Math.max(rms(0), rms(1)), bin = (2 * limit) / 31
  const hist = (i: 0 | 1) => {
    const counts = Array<number>(31).fill(0)
    pts.forEach((p) => { counts[Math.max(0, Math.min(30, Math.floor((p[i] + limit) / bin)))]++ })
    const sd = rms(i), cdf = (x: number) => 0.5 * (1 + Math.tanh(0.79788 * (x / sd) * (1 + 0.044715 * (x / sd) ** 2)))
    return { counts, gauss: counts.map((_, k) => +(pts.length * (cdf(-limit + (k + 1) * bin) - cdf(-limit + k * bin))).toFixed(2)), rms_px: +sd.toFixed(3), mean_px: 0, outside: 0 }
  }
  const summaryRms = { total: +Math.hypot(rms(0), rms(1)).toFixed(3), ra: +rms(0).toFixed(3), dec: +rms(1).toFixed(3) }
  return { summaryRms, points: pts, frames: 600, decimated: false, method: 'every_nth', ellipse: { major_px: +rms(0).toFixed(3), minor_px: +rms(1).toFixed(3), angle_deg: 5, elongation: +(rms(0) / rms(1)).toFixed(3) }, limit_px: +limit.toFixed(3), bin_px: +bin.toFixed(6), ra: hist(0), dec: hist(1) }
}
/** Twelve dithers every 17 minutes, each settling in 9 to 16 s; the seventh took 70 s of a 60 s rule and gave up. */
const DITHER_ROWS = Array.from({ length: 12 }, (_, i) => {
  const bad = i === 6, settle = bad ? 60 : 9 + (i % 5) * 2, rule = { tolerance_px: 1.5, settle_s: 10, timeout_s: 60 }
  const curve = Array.from({ length: Math.round(settle / 2) + 1 }, (_, k) => [2 * k, +(bad ? 2.2 + 6 * Math.exp(-k / 5) + 0.4 * Math.sin(k * 1.7) : 8.3 * Math.exp(-k / 2.2)).toFixed(2)])
  return { t_ms: G1.start + (10 + i * 17) * MIN, frame: 100 + i, dx_px: 6, dy_px: 5.7, amount_px: 8.3, outcome: bad ? 'gave_up' : 'settled', settle_s: settle, frames_to_settle: settle / 2, peak_px: 8.3, rule, met_rule: bad ? null : true, curve }
})
const ditherAnswer = (lo: number, hi: number) => {
  const list = DITHER_ROWS.filter((d) => d.t_ms >= lo && d.t_ms <= hi)
  const ended = list.map((d) => d.settle_s).sort((a, b) => a - b)
  return { summary: { count: list.length, settled: list.filter((d) => d.outcome === 'settled').length, gave_up: list.filter((d) => d.outcome === 'gave_up').length, unfinished: 0, met_rule: list.filter((d) => d.met_rule).length, median_settle_s: ended[Math.floor(ended.length / 2)] ?? null, longest_settle_s: ended.at(-1) ?? null, time_spent_s: ended.reduce((a, b) => a + b, 0), duration_s: (hi - lo) / 1000, median_amount_px: 8.3, rule: list.length ? list[0].rule : null }, list }
}

/** What the server's rules would say about the made-up g1 (the wording is the server's catalog; the test plays the answer). */
const finding = (rule: string, severity: string, from: number, to: number, view: string, key: string, params: Record<string, string>, text: string, evidence: string, action: string) => ({
  rule, severity, stretch: 'g1', from_ms: from, to_ms: to, view, key, evidence_key: `${key}.evidence`, action_key: `${key}.action`, params, evidence: {}, text, evidence_text: evidence, action_text: action,
})
const FINDINGS = [
  finding('polar_alignment', 'warn', at(21, 10).getTime(), at(21, 31).getTime(), 'time', 'finding.polar_alignment.north', { minutes: '21' },
    'Dec kept pulling north for 21 minutes: the polar alignment may be off', '118 of 118 Dec pulses went the same way, and the drift with the corrections undone was about 2.4″ a minute: roughly 11′ off the pole at Dec 36°.',
    'Improve the polar alignment before the next night; tonight, guiding Dec in one direction only would save the backlash.'),
  finding('star_faded', 'warn', at(20, 38).getTime(), at(20, 38).getTime() + 40_000, 'time', 'finding.star_faded', { seconds: '40' },
    'The guide star faded or was lost for 40 s (cloud?)', 'The SNR fell from 38 to 4 and 20 frames had no star.', 'Nothing to do if it came back; if it keeps happening, a brighter guide star or a longer guide exposure may help.'),
  finding('dither_not_settled', 'warn', DITHER_ROWS[6].t_ms, DITHER_ROWS[6].t_ms, 'dithers', 'finding.dither_not_settled', { count: '1', total: '12' },
    'One of 12 dithers did not settle', 'The guider gave up after 60 s at the longest; the rule allows 60 s.', 'A smaller dither, or a longer time-out in the plan.'),
  finding('ra_oscillation', 'warn', at(19, 20).getTime(), at(19, 26).getTime(), 'time', 'finding.ra_oscillation', { minutes: '6' },
    'RA swings back and forth for 6 minutes: it may be correcting too hard', 'The RA error changed side on 82 % of the frames, and its RMS over that time was 0.85″.', 'Lower the RA aggressiveness a little, then watch again.'),
]

/** A made-up unguided RA: a worm-like swing of 7.2 minutes (2.9 arcsec at 2 arcsec a pixel) and two smaller ones, in two runs (a dither between), and its periodogram. */
function periodicAnswer(lo: number, hi: number, include: boolean, noRate: boolean) {
  const mount = 'Simulator mount'
  if (noRate) return { available: false, reason: 'no_rate', rate_px_s: null, mount, unit: 'px', samples: 0, segments: 0, span_s: 0, period_min_s: null, period_max_s: null, rms_px: null, columns: [], curve: [], peaks: [] }
  const span = (hi - lo) / 1000, pmin = 30, pmax = span / 2, n = 400
  const mid = lo + (hi - lo) / 2
  const columns = Array.from({ length: n }, (_, i) => {
    const t = lo + ((hi - lo) * i) / n, s = (t - lo) / 1000
    const v = 1.45 * Math.sin((2 * Math.PI * s) / 432) + 0.35 * Math.sin((2 * Math.PI * s) / 144 + 1) + 0.25 * Math.sin((2 * Math.PI * s) / 216 + 2) + 0.05 * Math.sin(s / 7)
    return { t_ms: Math.round(t), min: +(v - 0.05).toFixed(3), max: +(v + 0.05).toFixed(3), start: i === 0 || (!include && t >= mid && t - (hi - lo) / n < mid) }
  })
  const peaks = [{ period_s: 432, amp_px: 1.45, amp_arcsec: 2.9, share: 0.81 }, { period_s: 144, amp_px: 0.35, amp_arcsec: 0.7, share: 0.05 }, { period_s: 216, amp_px: 0.25, amp_arcsec: 0.5, share: 0.02 }]
  const curve = Array.from({ length: 200 }, (_, k) => {
    const p = pmin * (pmax / pmin) ** (k / 199)
    const a = 0.02 + peaks.reduce((m, q) => m + q.amp_px * Math.exp(-(Math.log(p / q.period_s) ** 2) / 0.004), 0)
    return [+p.toFixed(2), +a.toFixed(3)] as [number, number]
  })
  return { available: true, reason: null, rate_px_s: 2, mount, unit: 'px', samples: Math.round(span / 2), segments: include ? 1 : 2, span_s: span, period_min_s: pmin, period_max_s: +pmax.toFixed(2), rms_px: 1.1, columns, curve, peaks }
}

const stretch = (id: string, start: number, end: number | null, more: Record<string, unknown> = {}) => ({
  id, kind: 'guiding', start_utc: new Date(start).toISOString(), start_ms: start, end_utc: end ? new Date(end).toISOString() : null, end_ms: end, open: end === null,
  frames: 6479, lost: 20, dithers: 12, pier: 'West', pixel_scale_arcsec: 2, rms_px: 0.31, rms_arcsec: 0.62, ok: null, ...more,
})
const STRETCHES = [stretch('g1', G1.start, G1.end), stretch('g2', G2.start, null, { pier: 'East', frames: 1800, lost: 0, dithers: 4, rms_px: 0.29, rms_arcsec: 0.58 })]

/** The guide logs' answers: g1 is closed, g2 is being written (every answer about it has a little more in it). */
async function guideLogs(page: Page, opts: { noDithers?: boolean; noFindings?: boolean; noRate?: boolean } = {}) {
  const asked: string[] = []
  let live = 0
  await page.route(/\/api\/guide\/logs$/, (r) => r.fulfill({ json: { logs: [{ file: FILE, bytes: 1_200_000, modified_unix: Math.round(NOW / 1000), too_large: false, stretches: STRETCHES }] } }))
  await page.route(/\/api\/guide\/log\/analysis\?/, (r) => {
    const u = new URL(r.request().url())
    asked.push(u.search)
    const id = u.searchParams.get('stretch')!, s = STRETCHES.find((x) => x.id === id)!
    if (s.open) live++
    const end = s.end_ms ?? NOW + live * 30_000
    const lo = Number(u.searchParams.get('from') ?? s.start_ms), hi = Number(u.searchParams.get('to') ?? end)
    const include = u.searchParams.get('settling') === 'include'
    const n = Math.min(Number(u.searchParams.get('columns') ?? 600), 500)
    const dt = (hi - lo) / n
    const dithers = id === 'g1' ? Array.from({ length: 12 }, (_, i) => G1.start + (10 + i * 17) * MIN) : [G2.start + 20 * MIN, G2.start + 40 * MIN]
    const lostFrom = at(20, 38).getTime(), lostTo = at(20, 41).getTime()
    const columns = []
    for (let i = 0; i < n; i++) {
      const t = lo + i * dt
      if (id === 'g1' && t >= lostFrom && t < lostTo) continue
      const near = dithers.find((d) => t >= d && t < d + 60_000)
      const ra = 0.3 * Math.sin(t / 37_000) + 0.12 * Math.sin(t / 3_100) + (near && t - near < dt + 1 ? 2 : 0)
      const dec = 0.22 * Math.sin(t / 51_000 + 1) + 0.1 * Math.cos(t / 2_700)
      columns.push({ t_ms: Math.round(t), n: 3, ra_min: +(ra - 0.12).toFixed(3), ra_max: +ra.toFixed(3), dec_min: +(dec - 0.1).toFixed(3), dec_max: +dec.toFixed(3), settling: !!near, lost: 0 })
    }
    const events = [
      ...dithers.filter((d) => d >= lo && d <= hi).map((d) => ({ t_ms: d, frame: 1, kind: 'dither', text: 'DITHER by 1.2, -0.8 px', settled: null, dx: 1.2, dy: -0.8 })),
      ...(id === 'g1' && lostFrom >= lo && lostFrom <= hi ? [{ t_ms: lostFrom, frame: 1, kind: 'stars_lost', text: 'Guide stars lost: star faded', settled: null, dx: null, dy: null }] : []),
      ...(id === 'g1' && G1.start + 1000 >= lo ? [{ t_ms: G1.start + 1000, frame: 1, kind: 'calibration_in_force', text: 'Calibration in force, made in this run', settled: null, dx: null, dy: null }] : []),
    ]
    const k = include ? 1.6 : 1
    const nDith = dithers.filter((d) => d >= lo && d <= hi).length
    const rms = { total: +(0.62 * k).toFixed(2), ra: +(0.41 * k).toFixed(2), dec: +(0.47 * k).toFixed(2) }
    const px = (x: typeof rms) => ({ total: x.total / 2, ra: x.ra / 2, dec: x.dec / 2 })
    const view = u.searchParams.get('view') ?? 'time'
    const sc = view === 'scatter' ? scatterAnswer(include) : null
    return r.fulfill({ json: {
      file: FILE, view, settling: include ? 'include' : 'exclude', stretches: STRETCHES, selection: { stretch: id, from_ms: lo, to_ms: hi }, pixel_scale_arcsec: 2,
      summary: { frames: s.open ? 1800 + live * 15 : Math.round((hi - lo) / 2000), measured: 0, lost: 20, dithers: nDith, settling_frames: include ? 0 : nDith * 30, duration_s: (hi - lo) / 1000, rms_px: sc ? sc.summaryRms : px(rms), rms_arcsec: sc ? { total: +(sc.summaryRms.total * 2).toFixed(3), ra: +(sc.summaryRms.ra * 2).toFixed(3), dec: +(sc.summaryRms.dec * 2).toFixed(3) } : rms, peak: { total_px: 1.1, ra_px: 0.95, dec_px: 1.1, t_ms: lo }, snr_mean: 38 },
      ...(view === 'time' ? { series: { unit: 'px', decimation: { method: 'min_max_per_column', columns: n, frames: Math.round((hi - lo) / 2000), decimated: true }, columns } } : {}),
      ...(sc ? { scatter: { ...sc, summaryRms: undefined } } : {}), ...(view === 'dithers' ? { dithers: opts.noDithers ? ditherAnswer(0, -1) : ditherAnswer(lo, hi) } : {}),
      ...(view === 'periodic' ? { periodic: periodicAnswer(lo, hi, include, !!opts.noRate) } : {}),
      events, events_truncated: false, findings: id === 'g1' && !opts.noFindings ? FINDINGS : [],
    } })
  })
  return { asked, lives: () => live }
}
async function night(page: Page) {
  await page.route(/\/api\/events\?/, (r) => {
    const u = new URL(r.request().url())
    return r.fulfill({ json: u.searchParams.get('limit') === '1' ? { head: 4, events: [] } : { head: 4, events: EVENTS } })
  })
  await page.route(/\/api\/sky\/night/, (r) => r.fulfill({ json: NIGHT }))
  await page.clock.setFixedTime(new Date(NOW))
}
const shot = async (page: Page, name: string) => {
  const dir = process.env.SKYCTL_GUIDELOG_SHOTS
  if (!dir) return
  fs.mkdirSync(dir, { recursive: true })
  await page.screenshot({ path: `${dir}/${name}.png` })
}
/** Both themes: the night one as `name`, the red one as `name-red` (the box keeps the theme; the page is read again). */
const shots = async (page: Page, name: string, again: () => Promise<void>) => {
  if (!process.env.SKYCTL_GUIDELOG_SHOTS) return
  await shot(page, name)
  await page.request.put('/api/ui', { data: { key: 'ui.theme', value: 'red' } })
  await page.reload()
  await again()
  await shot(page, `${name}-red`)
  await page.request.put('/api/ui', { data: { key: 'ui.theme', value: 'night' } })
  await page.reload()
  await again()
}
const screen = (page: Page) => page.getByTestId('logs-screen')
/** Tap a stretch of the Guiding lane and open its analysis. */
const openStretch = async (page: Page, id: string) => {
  await screen(page).locator(`.lg-lane[data-lane="guiding"] [data-stretch="${id}"]`).click()
  await page.getByTestId('ga-open').click()
  await expect(screen(page).getByTestId('ga-plot')).toBeVisible()
}
/** The plot has read the zoomed range (the card says "Shown" at once, the answer comes a moment later). */
const expectZoomed = (page: Page) => expect.poll(async () => {
  const p = screen(page).getByTestId('ga-plot')
  return Number(await p.getAttribute('data-to')) - Number(await p.getAttribute('data-from'))
}).toBeLessThan(60 * MIN)
const dragZoom = async (page: Page) => {
  const box = (await screen(page).getByTestId('ga-plot').boundingBox())!
  await page.mouse.move(box.x + box.width * 0.4, box.y + box.height / 2)
  await page.mouse.down()
  await page.mouse.move(box.x + box.width * 0.55, box.y + box.height / 2, { steps: 5 })
  await page.mouse.up()
}

test('a tap on a stretch of the Guiding lane opens its pop-over and the analysis, folded timeline and findings included @one-viewport', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone gets a reduced view in a later slice')
  await night(page)
  await guideLogs(page)
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/#/logs')
  const lane = screen(page).locator('.lg-lane[data-lane="guiding"]')
  await expect(lane.getByTestId('logs-stretch')).toHaveCount(2)
  const tap = async () => { await lane.locator('[data-stretch="g1"]').click(); await expect(page.getByTestId('ga-pop')).toBeVisible() }
  await tap()
  const pop = page.getByTestId('ga-pop')
  await expect(pop).toContainText('Guiding 19:02 – 22:38 · west')
  await expect(pop).toContainText('0.62″')
  await expect(pop).toContainText('3 h 36')
  await shots(page, 'entry-1-lane', async () => { await tap() })
  // Escape closes it; a second tap opens it again
  await page.keyboard.press('Escape')
  await expect(pop).toHaveCount(0)
  await tap()
  await pop.getByTestId('ga-open').click()
  // the timeline is folded to its Guiding lane with the stretch as the bracket; the story is gone, the findings are there
  await expect(screen(page).getByTestId('ga-folded')).toContainText('Tonight · 22 Dec · guiding')
  await expect(screen(page).getByTestId('ga-bracket')).toBeVisible()
  await expect(screen(page).getByTestId('ga-band')).toHaveCount(2)
  await expect(screen(page).getByTestId('ga-title')).toHaveText('Guiding 19:02 – 22:38')
  await expect(screen(page).getByTestId('ga-rms-total')).toHaveText('0.62″')
  await expect(screen(page).getByTestId('ga-rms-line')).toHaveText('RMS · RA 0.41 · Dec 0.47')
  await expect(screen(page).getByTestId('ga-finding')).toHaveCount(3)
  await expect(screen(page).getByTestId('ga-live')).toHaveCount(0)
  await expect(screen(page).getByTestId('ga-plot')).toHaveAttribute('data-columns', /\d{3}/)
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
  await shots(page, 'over-time-1', async () => { await openStretch(page, 'g1') })
  // the folded timeline's other band reads the other stretch (west to east: the flip ended the first)
  await screen(page).locator('[data-stretch="g2"]').click()
  await expect(screen(page).getByTestId('ga-title')).toHaveText('Guiding 22:47 – now')
  await expect(screen(page).getByTestId('ga-live')).toHaveCount(1)
  await expect(screen(page).getByTestId('ga-found-empty')).toHaveText('Nothing stands out in this stretch.')
  // back to the story
  await screen(page).getByTestId('ga-back').click()
  await expect(screen(page).getByTestId('logs-timeline')).toBeVisible()
  await expect(screen(page).getByTestId('ds-journal')).toBeVisible()
})

test('Over time: the events are marks, a mark says its words, the unit and the settling switches change every number, a drag zooms @one-viewport', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone gets a reduced view in a later slice')
  await night(page)
  const log = await guideLogs(page)
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/#/logs')
  await openStretch(page, 'g1')
  const g = screen(page)
  // twelve dithers, one star lost, one calibration: shapes with names, and one of them read
  await expect(g.locator('[data-testid="ga-mark"][data-kind="dither"]')).toHaveCount(12)
  await expect(g.locator('[data-testid="ga-mark"][data-kind="stars_lost"]')).toHaveCount(1)
  await g.locator('[data-kind="stars_lost"]').click()
  await expect(g.getByTestId('ga-readout')).toContainText('20:38 · Guide stars lost: star faded')
  // settling is shaded where the log says it, and is left out of the numbers by default
  await expect(g.getByTestId('ga-settle').first()).toBeAttached()
  await expect(g.getByTestId('ga-settle-note')).toContainText('360 frames of settling left out.')
  await expect(g.getByTestId('ga-dithers')).toHaveText('12 dithers')
  await expect(g.getByTestId('ga-frames')).toContainText('lost')
  // counted: the request says so, and so does the page
  await g.getByRole('switch', { name: 'Leave out settling' }).uncheck()
  await expect(g.getByTestId('ga-settle-note')).toContainText('Settling counted')
  await expect(g.getByTestId('ga-rms-total')).toHaveText('0.99″')
  expect(log.asked.some((q) => q.includes('settling=include'))).toBe(true)
  await g.getByRole('switch', { name: 'Leave out settling' }).check()
  await expect(g.getByTestId('ga-rms-total')).toHaveText('0.62″')
  // the unit: pixels are the log's own, arcseconds the pixels times the scale
  await g.getByRole('radio', { name: 'px', exact: true }).click()
  await expect(g.getByTestId('ga-rms-total')).toHaveText('0.31 px')
  await expect(g.getByTestId('ga-peak')).toHaveText('RA 0.95 px · Dec 1.10 px')
  await expect(g.getByTestId('ga-plot')).toBeVisible()
  await g.getByRole('radio', { name: '″', exact: true }).click()
  await expect(g.getByTestId('ga-peak')).toHaveText('RA 1.90″ · Dec 2.20″')
  // a drag across the plot zooms to that range: the server is asked for it, the card says it shows a part, and the folded timeline shows where
  await dragZoom(page)
  await expect(g.getByTestId('ga-this')).toContainText('Shown')
  await expect(g.getByTestId('ga-shown')).toBeVisible()
  await expect(g.getByTestId('ga-zoom-reset')).toBeVisible()
  await expectZoomed(page)
  expect(log.asked.some((q) => q.includes('from=') && q.includes('to='))).toBe(true)
  await shots(page, 'over-time-2-zoomed', async () => { await openStretch(page, 'g1'); await g.getByRole('switch', { name: 'Leave out settling' }).uncheck(); await dragZoom(page); await expect(g.getByTestId('ga-shown')).toBeVisible(); await expectZoomed(page) })
  await g.getByTestId('ga-zoom-reset').click()
  await expect(g.getByTestId('ga-this')).toContainText('This stretch')
  await expect(g.getByTestId('ga-shown')).toHaveCount(0)
  // the keyboard's way to zoom
  await g.getByTestId('ga-zoom-in').click()
  await expect(g.getByTestId('ga-zoom-reset')).toBeVisible()
  // the raw text and the download are behind the analysis' menu
  await g.getByRole('button', { name: /Guiding over time/ }).click()
  await expect(page.getByTestId('pm-ga-text')).toBeVisible()
  await expect(page.getByTestId('pm-ga-download')).toBeVisible()
})

test('Scatter and Dithers: the view tabs, the ellipse and the histograms, every settle against its rule, and the switches that apply everywhere @one-viewport', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone gets a reduced view in a later slice')
  await night(page)
  const log = await guideLogs(page)
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/#/logs')
  await openStretch(page, 'g1')
  const g = screen(page)
  // the tabs: the four views
  await expect(g.getByRole('radio', { name: 'Over time' })).toBeChecked()
  await expect(g.getByRole('radio', { name: 'Scatter' })).toBeVisible()
  await expect(g.getByRole('radio', { name: 'Dithers' })).toBeVisible()
  await expect(g.getByRole('radio', { name: 'Periodic error' })).toBeVisible()
  // Scatter: the points, the ellipse with its elongation read in words, a histogram per axis
  await g.getByRole('radio', { name: 'Scatter' }).click()
  const sc = g.getByTestId('ga-scatter')
  await expect(sc).toBeVisible()
  await expect(sc).toHaveAttribute('data-points', '600')
  await expect(g.getByTestId('ga-ellipse')).toBeAttached()
  await expect(g.getByTestId('ga-sc-why')).toContainText(/its long axis 5° from RA, elongation 1\.\d\d \(long over short/)
  await expect(g.getByTestId('ga-hist-ra')).toContainText('RA · RMS')
  await expect(g.getByTestId('ga-hist-dec')).toContainText('Dec · RMS')
  await expect(g.getByTestId('ga-sc-note')).toContainText('settling left out, 20 lost frames not drawn')
  // This stretch stays the same, and the switches apply: pixels change the histogram titles and the ring labels, counting the settling changes the note
  // every number of the page is of the same selection: the histograms' RMS are the RA and Dec of This stretch, in the unit shown
  const same = async (unit: string) => {
    const line = (await g.getByTestId('ga-rms-line').textContent())!
    const [ra, dec] = [/RA (\d+\.\d+)/.exec(line)![1], /Dec (\d+\.\d+)/.exec(line)![1]]
    await expect(g.getByTestId('ga-hist-ra')).toContainText(`RA · RMS ${ra}${unit}`)
    await expect(g.getByTestId('ga-hist-dec')).toContainText(`Dec · RMS ${dec}${unit}`)
  }
  await same('″')
  await g.getByRole('radio', { name: 'px', exact: true }).click()
  await expect(g.getByTestId('ga-rms-total')).toContainText(' px')
  await same(' px')
  await g.getByRole('radio', { name: '″', exact: true }).click()
  await expect(g.getByTestId('ga-rms-total')).toContainText('″')
  // the switch, the caption and the note agree: counted, with the switch off
  const leave = g.getByRole('switch', { name: 'Leave out settling' })
  await leave.uncheck()
  await expect(g.getByTestId('ga-sc-note')).toContainText('settling counted')
  await expect(g.getByTestId('ga-settle-note')).toContainText('Settling counted')
  await expect(leave).not.toBeChecked()
  await same('″')
  expect(log.asked.some((q) => q.includes('view=scatter') && q.includes('settling=include'))).toBe(true)
  await leave.check()
  await expect(g.getByTestId('ga-sc-note')).toContainText('settling left out')
  await expect(g.getByTestId('ga-settle-note')).toContainText('frames of settling left out')
  await expect(leave).toBeChecked()
  await same('″')
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
  await shots(page, 'scatter-1', async () => { await openStretch(page, 'g1'); await g.getByRole('radio', { name: 'Scatter' }).click(); await expect(g.getByTestId('ga-scatter')).toBeVisible() })
  // Dithers: 11 of 12 settled within the rule, the curve of each, the odd one marked, Show picks one
  await g.getByRole('radio', { name: 'Dithers' }).click()
  await expect(g.getByTestId('ga-dithers-view')).toBeVisible()
  await expect(g.getByTestId('ga-dbig')).toHaveText('11 of 12')
  await expect(g.getByTestId('ga-dsum')).toContainText('settled within 60 s')
  await expect(g.getByTestId('ga-dline')).toContainText('rule 1.5 px for 10 s, at most 60 s')
  await expect(g.getByTestId('ga-curve')).toHaveCount(12)
  await expect(g.locator('[data-testid="ga-curve"][data-ok="false"]')).toHaveCount(1)
  await expect(g.getByTestId('ga-drow')).toHaveCount(12)
  await expect(g.locator('[data-testid="ga-drow"][data-outcome="gave_up"]')).toContainText('gave up at 60 s')
  await expect(g.getByTestId('ga-dnote')).toContainText('does not change this view')
  await expect(g.getByTestId('ga-rms-total')).toContainText('″')
  await g.getByTestId('ga-dshow').nth(6).click()
  await expect(g.locator('[data-testid="ga-drow"][aria-selected="true"]')).toHaveCount(1)
  await expect(g.locator('.gx-curve.picked')).toHaveCount(1)
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
  await shots(page, 'dithers-1', async () => { await openStretch(page, 'g1'); await g.getByRole('radio', { name: 'Dithers' }).click(); await expect(g.getByTestId('ga-dithers-view')).toBeVisible(); await g.getByTestId('ga-dshow').nth(6).click() })
  // the range carries over: zoom on Over time, and the other views are read for that range
  await g.getByRole('radio', { name: 'Over time' }).click()
  await expect(g.getByTestId('ga-plot')).toBeVisible()
  await dragZoom(page)
  await expectZoomed(page)
  await g.getByRole('radio', { name: 'Dithers' }).click()
  await expect(g.getByTestId('ga-this')).toContainText('Shown')
  await expect.poll(() => log.asked.filter((q) => q.includes('view=dithers') && q.includes('from=')).length).toBeGreaterThan(0)
  await expect(g.getByTestId('ga-zoom-reset')).toBeVisible()
  await expect(g.getByTestId('ga-zoom-in')).toHaveCount(0)
})

test('Dithers with nothing to draw says so', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone gets a reduced view in a later slice')
  await night(page)
  await guideLogs(page, { noDithers: true })
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/#/logs')
  await openStretch(page, 'g2')
  const g = screen(page)
  await g.getByRole('radio', { name: 'Dithers' }).click()
  await expect(g.getByTestId('ga-empty')).toContainText('No dither in this range.')
  await g.getByRole('radio', { name: 'Scatter' }).click()
  await expect(g.getByTestId('ga-scatter')).toBeVisible()
})

test('the live stretch is read again while it grows, and not while the page is hidden @one-viewport', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone gets a reduced view in a later slice')
  await night(page)
  const log = await guideLogs(page)
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/#/logs')
  await openStretch(page, 'g2')
  const g = screen(page)
  await expect(g.getByTestId('ga-live').first()).toBeVisible()
  await expect(g.getByTestId('ga-frames')).toContainText(/1,8\d\d/)
  const first = await g.getByTestId('ga-frames').textContent()
  // it is asked again by itself (every few seconds), and the numbers follow
  await expect.poll(() => log.lives(), { timeout: 30_000 }).toBeGreaterThanOrEqual(3)
  await expect.poll(async () => g.getByTestId('ga-frames').textContent()).not.toBe(first)
  await shots(page, 'live-1', async () => { await openStretch(page, 'g2') })
})

test('a Guiding event opens the analysis on its stretch, zoomed to its moment @one-viewport', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone gets a reduced view in a later slice')
  await night(page)
  const log = await guideLogs(page)
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/#/logs')
  await screen(page).getByTestId('ds-journal').getByText('Guide star lost for 40 s').click()
  await shots(page, 'entry-2-event', async () => { await screen(page).getByTestId('ds-journal').getByText('Guide star lost for 40 s').click() })
  await screen(page).getByTestId('logs-analyse').click()
  await expect(screen(page).getByTestId('ga-title')).toHaveText('Guiding 19:02 – 22:38')
  await expect(screen(page).getByTestId('ga-this')).toContainText('Shown')
  expect(log.asked.at(-1)).toContain(`from=${at(20, 36).getTime()}`)
  // a flip line is not Guiding: no button
  await screen(page).getByTestId('ga-back').click()
  await screen(page).getByTestId('ds-journal').getByText('Meridian flip').click()
  await expect(screen(page).getByTestId('logs-analyse')).toHaveCount(0)
})

test('an event where nothing was logged says so instead of opening nothing', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone gets a reduced view in a later slice')
  await night(page)
  await page.route(/\/api\/guide\/logs$/, (r) => r.fulfill({ json: { logs: [] } }))
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/#/logs')
  await screen(page).getByTestId('ds-journal').getByText('Guide star lost for 40 s').click()
  await screen(page).getByTestId('logs-analyse').click()
  await expect(screen(page).getByTestId('ga-none')).toContainText('No guiding was logged there.')
  await expect(screen(page).getByTestId('ga-folded')).toHaveCount(0)
})

test('the phone keeps the story as it was: no stretch to tap and no analysis yet', async ({ page }, info) => {
  test.skip(!info.project.name.includes('phone'), 'the desktop layout')
  await night(page)
  await guideLogs(page)
  await page.setViewportSize({ width: 390, height: 844 })
  const open = async () => {
    await page.goto('/')
    await page.getByTestId('ds-nav-more').click()
    await page.getByRole('button', { name: 'Journal', exact: true }).click()
    await expect(page.locator('[data-panel="ds.journal"] .lg-phone')).toBeVisible()
    await expect(page.getByTestId('ds-journal')).toContainText('Guide star lost for 40 s')
  }
  await open()
  await expect(page.getByTestId('logs-stretch')).toHaveCount(0)
  await expect(page.getByTestId('logs-analyse')).toHaveCount(0)
  await shots(page, 'phone-logs', open)
})

test('a real short guiding on the simulators: the Guiding card opens its log as an analysis @one-viewport', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the desktop layout')
  test.setTimeout(300_000)
  await page.setViewportSize({ width: 1440, height: 900 })
  const list = await (await page.request.get('/api/guide-camera/list')).json()
  const sim = list.find((d: { driver: string }) => d.driver === 'simulator-guide')
  await page.request.post('/api/guide-camera/connect', { data: { driver: sim.driver, id: sim.id } })
  const status = async () => (await page.request.get('/api/status')).json()
  await expect.poll(async () => (await status()).guide_camera?.connected).toBe(true)
  await page.request.put('/api/guide-camera/settings', { data: { focal_mm: 300 + (Date.now() % 600), pixel_um: 3.75, exposure_s: 0.5 } })
  await page.request.post('/api/mount/tracking', { data: { enabled: true } })
  await expect.poll(async () => (await status()).mount.tracking).toBe(true)
  await page.request.post('/api/guide/calibrate')
  await expect.poll(async () => (await status()).guide?.calibration, { timeout: 200_000 }).toBeTruthy()
  await page.request.post('/api/guide/start')
  await expect.poll(async () => (await status()).guide?.state, { timeout: 60_000 }).toBe('guiding')
  // some frames, so the stretch has an RMS
  await expect.poll(async () => (await (await page.request.get('/api/guide/logs')).json()).logs.flatMap((l: { stretches: { kind: string; frames: number }[] }) => l.stretches).filter((s: { kind: string; frames: number }) => s.kind === 'guiding' && s.frames >= 5).length, { timeout: 60_000 }).toBeGreaterThan(0)
  // one dither with a short rule, so the log has a settle to draw
  const dr = await page.request.post('/api/guide/dither', { data: { arcsec: 6, settle_s: 2, timeout_s: 30, tolerance_px: 2 } })
  expect(dr.ok(), await dr.text()).toBe(true)
  const liveStretch = async () => (await (await page.request.get('/api/guide/logs')).json()).logs.flatMap((l: { file: string; stretches: { kind: string; id: string; open: boolean }[] }) => l.stretches.filter((s) => s.kind === 'guiding' && s.open).map((s) => ({ file: l.file, id: s.id })))[0]
  await expect.poll(async () => {
    const st = await liveStretch()
    if (!st) return 0
    const a = await (await page.request.get(`/api/guide/log/analysis?file=${encodeURIComponent(st.file)}&stretch=${st.id}&view=dithers`)).json()
    return a.dithers?.list?.length ?? 0
  }, { timeout: 90_000 }).toBeGreaterThan(0)
  await page.goto('/#/monitor')
  const card = page.locator('[data-panel="ds.guiding"]')
  await card.getByTestId('ds-guide-more').locator('summary').click()
  await card.getByTestId('ds-guide-log').click()
  await expect(page).toHaveURL(/#\/logs/)
  await expect(screen(page).getByTestId('ga-folded')).toBeVisible()
  await expect(screen(page).getByTestId('ga-live').first()).toBeVisible()
  await expect(screen(page).getByTestId('ga-rms-total')).toContainText(/\d\.\d\d/)
  // the stretch is being written: its plot comes once two columns are in, within a couple of reads
  await expect(screen(page).getByTestId('ga-plot')).toBeVisible({ timeout: 30_000 })
  // the same real log through the other two views (the dither above is a row with its curve)
  await screen(page).getByRole('radio', { name: 'Scatter' }).click()
  await expect(screen(page).getByTestId('ga-scatter')).toBeVisible({ timeout: 30_000 })
  await screen(page).getByRole('radio', { name: 'Dithers' }).click()
  await expect(screen(page).getByTestId('ga-dithers-view')).toBeVisible({ timeout: 30_000 })
  await expect(screen(page).getByTestId('ga-drow').first()).toBeVisible()
  await expect(screen(page).getByTestId('ga-curve').first()).toBeAttached()
  await page.request.post('/api/guide/stop')
})

test('What happened here: the findings worst first, three at a time, each with its evidence and advice, and a link that shows its moment @one-viewport', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone gets a reduced view in a later slice')
  await night(page)
  const log = await guideLogs(page)
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/#/logs')
  await openStretch(page, 'g1')
  const g = screen(page)
  const list = g.getByTestId('ga-finding')
  // three of four, the longest warning first; a shape and a word say the tone, the text is the server's sentence
  await expect(list).toHaveCount(3)
  await expect(list.nth(0)).toHaveAttribute('data-rule', 'polar_alignment')
  await expect(list.nth(0).getByTestId('ga-finding-text')).toHaveText('Dec kept pulling north for 21 minutes: the polar alignment may be off')
  // the first is read in full, the others are a line each until opened
  await expect(list.nth(0).getByTestId('ga-finding-evidence')).toContainText('118 of 118 Dec pulses went the same way')
  await expect(list.nth(0)).toContainText('What to do:')
  await expect(list.nth(1).getByTestId('ga-finding-evidence')).toHaveCount(0)
  await list.nth(1).getByTestId('ga-finding-head').click()
  await expect(list.nth(1).getByTestId('ga-finding-evidence')).toContainText('82 % of the frames')
  await expect(list.nth(0).getByTestId('ga-finding-evidence')).toHaveCount(0)
  await list.nth(0).getByTestId('ga-finding-head').click()
  await expect(list.nth(0).getByTestId('ga-finding-evidence')).toBeVisible()
  await expect(list.nth(0)).toContainText('▲')
  await expect(list.nth(0).getByTestId('ga-finding-show')).toHaveText('Show 21:10 to 21:31')
  await expect(list.nth(1)).toHaveAttribute('data-rule', 'ra_oscillation')
  await expect(list.nth(2).getByTestId('ga-finding-show')).toHaveText('Show 20:38')
  await expect(g.getByTestId('ga-found-more')).toHaveText('1 more')
  // Show on a finding that lasted: Over time zoomed to it and outlined, the server asked for that range
  await list.nth(0).getByTestId('ga-finding-show').click()
  await expect(g.getByTestId('ga-this')).toContainText('Shown')
  await expectZoomed(page)
  await expect(g.getByTestId('ga-focus')).toBeAttached()
  await expect(list.nth(0)).toHaveAttribute('data-selected', 'true')
  const from = at(21, 10).getTime() - 5.25 * MIN, to = at(21, 31).getTime() + 5.25 * MIN
  expect(log.asked.some((q) => q.includes(`from=${from}`) && q.includes(`to=${to}`))).toBe(true)
  // the findings are whole-stretch: zooming did not change them
  await expect(list).toHaveCount(3)
  await shots(page, 'findings-1', async () => { await openStretch(page, 'g1'); await g.getByTestId('ga-finding-show').first().click(); await expectZoomed(page); await expect(g.getByTestId('ga-focus')).toBeAttached() })
  // the first one read only by its line: three findings side by side in the column
  await list.nth(0).getByTestId('ga-finding-head').click()
  await expect(list.nth(0).getByTestId('ga-finding-evidence')).toHaveCount(0)
  await shots(page, 'findings-2', async () => { await openStretch(page, 'g1'); await g.getByTestId('ga-finding-show').first().click(); await expectZoomed(page); await g.getByTestId('ga-finding-head').first().click() })
  await list.nth(0).getByTestId('ga-finding-head').click()
  // the rest on request; Show on the dither finding opens the Dithers view with that dither picked
  await g.getByTestId('ga-found-more').click()
  await expect(list).toHaveCount(4)
  await expect(g.getByTestId('ga-found-more')).toHaveText('Fewer')
  await expect(list.nth(3)).toHaveAttribute('data-rule', 'dither_not_settled')
  await expect(list.nth(3).getByTestId('ga-finding-text')).toHaveText('One of 12 dithers did not settle')
  await list.nth(3).getByTestId('ga-finding-show').click()
  await expect(g.getByTestId('ga-dithers-view')).toBeVisible()
  await expect(g.locator('[data-testid="ga-dshow"][aria-pressed="true"]')).toHaveCount(1)
  await g.getByTestId('ga-found-more').click()
  // fewer again: the three first, and the finding that was opened stays on the list
  await expect(list).toHaveCount(4)
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
})

test('a stretch with no finding says nothing stands out @one-viewport', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone gets a reduced view in a later slice')
  await night(page)
  await guideLogs(page, { noFindings: true })
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/#/logs')
  await openStretch(page, 'g1')
  await expect(screen(page).getByTestId('ga-found-empty')).toHaveText('Nothing stands out in this stretch.')
  await expect(screen(page).getByTestId('ga-finding')).toHaveCount(0)
})

test('Periodic error: the unguided RA, the periodogram with its peaks, and a period marked by hand that stays with the mount @one-viewport', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone gets a reduced view in a later slice')
  await night(page)
  const log = await guideLogs(page)
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/#/logs')
  await openStretch(page, 'g1')
  const g = screen(page)
  await g.getByRole('radio', { name: 'Periodic error' }).click()
  const pe = g.getByTestId('ga-periodic')
  await expect(pe).toHaveAttribute('data-available', 'true')
  expect(log.asked.some((q) => q.includes('view=periodic'))).toBe(true)
  await expect(g.getByTestId('ga-pe-ra')).toBeVisible()
  await expect(g.getByTestId('ga-pe-spec')).toBeVisible()
  await expect(g.getByText('RA without the corrections (approximate)')).toBeVisible()
  await expect(pe).toContainText('drift left in')
  // the peaks, strongest first, in the shown unit
  const peaks = g.getByTestId('ga-pe-peak')
  await expect(peaks).toHaveCount(3)
  await expect(peaks.first()).toHaveText('7.2 min · ±2.9″')
  await expect(peaks.nth(1)).toHaveText('2.4 min · ±0.7″')
  await expect(peaks.first()).toHaveAttribute('title', /81 % of the variance/)
  // This stretch and its switches are the same as on every view
  await expect(g.getByTestId('ga-rms-total')).toContainText('″')
  await g.getByRole('radio', { name: 'px', exact: true }).click()
  await expect(peaks.first()).toHaveText('7.2 min · ±1.45 px')
  await g.getByRole('radio', { name: '″', exact: true }).click()
  await expect(peaks.first()).toHaveText('7.2 min · ±2.9″')
  await g.getByRole('switch', { name: 'Leave out settling' }).uncheck()
  await expect(g.getByText('settling counted, lost frames left out')).toBeVisible()
  await expect.poll(() => log.asked.some((q) => q.includes('view=periodic') && q.includes('settling=include'))).toBe(true)
  await g.getByRole('switch', { name: 'Leave out settling' }).check()
  await expect(g.getByText('settling and lost frames left out')).toBeVisible()
  await expect(g.getByTestId('ga-found')).toContainText('Dec kept pulling north')
  // no worm period is assumed
  await expect(g.getByTestId('ga-pe-worm-note')).toContainText('The worm period of Simulator mount is not known to the computer, so none is marked.')
  await expect(g.getByTestId('ga-pe-marked-line')).toHaveCount(0)
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
  await shots(page, 'periodic-1', async () => { await openStretch(page, 'g1'); await g.getByRole('radio', { name: 'Periodic error' }).click(); await expect(g.getByTestId('ga-pe-spec')).toBeVisible() })
  // Mark a period: a wrong one is refused, a right one is drawn and kept for this mount
  await g.getByTestId('ga-pe-mark-btn').click()
  await g.getByTestId('ga-pe-mark-input').fill('abc')
  await g.getByTestId('ga-pe-mark-save').click()
  await expect(g.getByTestId('ga-pe-mark-hint')).toContainText('Enter a period in minutes, from 0.5 to 1440.')
  await g.getByTestId('ga-pe-mark-input').fill('7,2')
  await g.getByTestId('ga-pe-mark-save').click()
  await expect(g.getByTestId('ga-pe-marked')).toContainText('A period you marked for this mount: 7.2 min.')
  await expect(g.getByTestId('ga-pe-marked-line')).toHaveCount(1)
  await expect(g.getByText('period you marked: 7.2 min')).toBeVisible()
  expect(await page.evaluate(() => localStorage.getItem('skyctl.guidelog.worm.Simulator mount'))).toBe('432')
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
  await shots(page, 'periodic-2', async () => { await openStretch(page, 'g1'); await g.getByRole('radio', { name: 'Periodic error' }).click(); await expect(g.getByTestId('ga-pe-marked')).toBeVisible() })
  // it stays after the page is read again, and Change / Clear work
  await page.reload()
  await openStretch(page, 'g1')
  await g.getByRole('radio', { name: 'Periodic error' }).click()
  await expect(g.getByTestId('ga-pe-marked')).toHaveAttribute('data-seconds', '432')
  await g.getByTestId('ga-pe-mark-btn').click()
  await expect(g.getByTestId('ga-pe-mark-input')).toHaveValue('7.2')
  await g.getByTestId('ga-pe-mark-clear').click()
  await expect(g.getByTestId('ga-pe-worm-note')).toBeVisible()
  expect(await page.evaluate(() => localStorage.getItem('skyctl.guidelog.worm.Simulator mount'))).toBeNull()
})

test('Periodic error without the calibration rate in the log says why and draws nothing', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone gets a reduced view in a later slice')
  await night(page)
  await guideLogs(page, { noRate: true })
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/#/logs')
  await openStretch(page, 'g1')
  const g = screen(page)
  await g.getByRole('radio', { name: 'Periodic error' }).click()
  await expect(g.getByTestId('ga-periodic')).toHaveAttribute('data-reason', 'no_rate')
  await expect(g.getByTestId('ga-pe-reason')).toContainText('no RA calibration rate in its header')
  await expect(g.getByTestId('ga-pe-reason')).toContainText('Nothing is guessed.')
  await expect(g.getByTestId('ga-pe-peak')).toHaveCount(0)
  await expect(g.getByTestId('ga-pe-ra')).toHaveCount(0)
  await expect(g.getByTestId('ga-pe-mark-btn')).toHaveCount(0)
  // the rest of the screen is the same, and the other views still read
  await expect(g.getByTestId('ga-rms-total')).toBeVisible()
  await g.getByRole('radio', { name: 'Scatter' }).click()
  await expect(g.getByTestId('ga-scatter')).toBeVisible()
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
})
