import { Page } from '@playwright/test'

// A night the simulators cannot give (a plan run, a filter wheel, a guide camera, frames with a left-out one): the status is overlaid and the run's routes,
// the guide samples, the night and the plan's check are stubbed. The box's own picture stays. No real names or places.
export const NOW = Math.floor(Date.now() / 1000)
export const night = { on: false, idle: false }
const hm = (s: number) => new Date(s * 1000).toISOString().slice(11, 16)
const at = (s: number) => ({ t: s, t_local: hm(s) })
const limit = (a: number, b: number) => ({ state: 'crosses', dusk: at(a), dawn: at(b) })
export const NIGHT = { date: '2026-12-22', window: { start: at(NOW - 4 * 3600), end: at(NOW + 8 * 3600) }, twilight: { sunset: limit(NOW - 4 * 3600, NOW + 8 * 3600), civil: limit(NOW - 3.5 * 3600, NOW + 7.5 * 3600), nautical: limit(NOW - 3 * 3600, NOW + 7 * 3600), astronomical: limit(NOW - 2.5 * 3600, NOW + 6.5 * 3600) }, dark: [{ start: at(NOW - 2.5 * 3600), end: at(NOW + 6.5 * 3600) }], moon: { illuminated: 0.3, phase: 'crescent', waxing: true, up: [{ start: at(NOW - 4 * 3600), end: at(NOW + 3600) }] } }
const jpg = Buffer.from('/9j/4AAQSkZJRgABAQEASABIAAD/2wBDAP//////////////////////////////////////////////////////////////////////////////////////wgALCAABAAEBAREA/8QAFBABAAAAAAAAAAAAAAAAAAAAAP/aAAgBAQABPxA=', 'base64')
export const frames = Array.from({ length: 40 }, (_, i) => ({ n: i + 1, file: `f${i + 1}.fits`, node: 'n', filter: 'Ha', t: new Date((NOW - (40 - i) * 120) * 1000).toISOString().slice(0, 19), exposure_s: 120, temp_c: -10, hfr_px: i === 34 ? 3.9 : 2.2 + (i % 4) * 0.05, fwhm_px: 3, stars: i === 34 ? 500 : 1400 + (i % 7) * 12, guide_rms_arcsec: 0.6, left_out: i === 34 ? { reason: 'few_stars' } : null, put_back: false }))

export async function stubNight(page: Page, thumb?: Buffer) {
  await page.route(/\/api\/sky\/night/, (r) => r.fulfill({ json: NIGHT }))
  await page.route(/\/api\/run\/[^/]+\/frames$/, (r) => r.fulfill({ json: { run_id: 'run-1', frames, pending: 0 } }))
  await page.route(/\/api\/run\/[^/]+\/frames\/\d+\/thumb\.jpg/, (r) => r.fulfill({ status: 200, contentType: 'image/jpeg', body: thumb ?? jpg }))
  await page.route(/\/api\/guide\/samples/, (r) => r.fulfill({ json: { epoch: 'e', head: 200, samples: r.request().url().includes('since=0') ? Array.from({ length: 200 }, (_, i) => ({ seq: i + 1, t: (NOW - (200 - i) * 3) * 1000, ra: Math.sin(i / 3) * 0.6 + Math.cos(i * 2.3) * 0.3, dec: Math.cos(i / 4) * 0.5 + Math.sin(i * 1.7) * 0.3, snr: 38, dither: false })) : [] } }))
  await page.route(/\/api\/plans\/[0-9a-f-]{36}\/check/, async (r) => {
    const id = /plans\/([0-9a-f-]{36})\/check/.exec(r.request().url())![1]
    const doc = await (await page.request.get(`/api/plans/${id}`)).json()
    const ids = doc.form.targets.map((x: { id: string }) => x.id)
    const target = (k: number, a: number, b: number) => ({ id: ids[k], number: k + 1, status: 'ok', reason: null, start: at(a), end: at(b) })
    await r.fulfill({ json: { plan_id: id, rev: doc.rev, night: '2026-12-22', blocking: [], warnings: [], dark: null, sky_checked: true, sky_note: null, targets: [target(0, NOW - 2 * 3600, NOW + 2 * 3600), target(1, NOW + 2.2 * 3600, NOW + 5.5 * 3600)], totals: { targets: 2, frames: 40, exposure_s: 4800 },
      timeline: [{ t: NOW + 900, t_local: hm(NOW + 900), kind: 'autofocus', key: 'plan.dry.autofocus', params: {}, text: '', target_id: ids[0], node_id: 'a' }, { t: NOW + 1500, t_local: hm(NOW + 1500), kind: 'flip', key: 'plan.dry.flip', params: {}, text: '', target_id: ids[0], node_id: 'b' }] } })
  })
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => {
      try {
        const s = JSON.parse(String(m))
        if (s.box) s.box.name = 'skybox'
        if (night.on) {
          if (s.camera) s.camera.cooler = { available: true, on: true, target_c: 0, target_min_c: -20, target_max_c: 30, power_pct: 63, temp_c: 0.1, fan: null, heater: null }
          s.filter_wheel = { driver: 'simulator', id: 'w', name: 'Wheel', identity: null, slots: 3, slot_choices: [3], position: 2, target: null, moving: false, stuck: false, filters: ['L', 'Ha', 'OIII'], filter: 'Ha' }
          s.guide_camera = { driver: 'simulator-guide', id: 'g', name: 'Guide camera', identity: 'g', exposure_s: 1, gain: 100, binning: 1, focal_mm: 120, pixel_um: 2.9, scale_arcsec_px: 5, width: 640, height: 480, seq: 1, stars: 12 }
          s.guide = { state: 'guiding', tracked: 6, stars: 8, rms_arcsec: 0.62, rms_px: 0.12, rms_ra_px: 0.08, rms_dec_px: 0.09, marks: [], calibrated: true, calibration: null, dither: null }
          if (!night.idle) {
            s.plan_run = { run_id: 'run-1', plan_id: 'p', plan_name: 'Winter three', state: 'imaging', target_index: 1, targets_total: 2, target_id: 't', target_name: 'California Nebula', message: 'Taking the frames of California Nebula', message_key: 'run.imaging', message_params: { target: 'California Nebula' }, started_unix: NOW - 3600, ended_unix: null }
            s.filter_plan = { phase: 'running', message: '', step: 1, steps_total: 1, round: 1, rounds: 1, filter: 'Ha', frames_done: 40, frames_total: 120, started_unix: NOW - 3600, ended_unix: null, ends_at_unix: NOW + 3 * 3600 }
            s.capture = { ...s.capture, state: 'sequence', done: 40, total: 120 }
          }
        }
        ws.send(JSON.stringify(s))
      } catch { ws.send(m) }
    })
    ws.onMessage((m) => server.send(m))
  })
}
