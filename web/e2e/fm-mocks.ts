// rustflare-legacy:file (the drive folder from before the rename stays in use, so the page names it)
import type { Page, Route } from '@playwright/test'

// Synthetic storage devices, listings, plans and jobs for the file manager's browser tests (ADR 0096). The test server has one device only, so the
// places, the copy dialog, the job pages and the eject are driven against answers made here; nothing in them is a real drive, name or id.

export const GB = 1e9
export const DEVS = {
  internal: { id: '6c1e5a3f-0000-4000-8000-4d1f000077a0', label: 'Internal data', kind: 'internal', fstype: 'ext4', total: 22.4 * GB, free: 6.4 * GB, read_only: false, problem: null, capture: true, folder: 'skyctl', folder_used: 14 * GB, max_file_bytes: null, link_mbps: null, removable: false, in_use_by: [], identity: { uuid: '6c1e5a3f-0000-4000-8000-4d1f000077a0', size: 22.4 * GB, usb_serial: null }, duplicate_id: false, reserve_bytes: 2 * GB, cluster: 4096 },
  field: { id: '4F2A-91C3', label: 'FIELD SSD', kind: 'usb', fstype: 'exfat', total: 1000 * GB, free: 612 * GB, read_only: false, problem: null, capture: false, folder: 'skyctl', folder_used: 340 * GB, max_file_bytes: null, link_mbps: 5000, removable: true, in_use_by: [], identity: { uuid: '4F2A-91C3', size: 1000 * GB, usb_serial: null }, duplicate_id: false, reserve_bytes: 0, cluster: 131072 },
  stick: { id: '1B07-E5D2', label: 'STICK 64', kind: 'usb', fstype: 'vfat', total: 64 * GB, free: 58.1 * GB, read_only: false, problem: null, capture: false, folder: null, folder_used: null, max_file_bytes: 4294967295, link_mbps: 480, removable: true, in_use_by: [], identity: { uuid: '1B07-E5D2', size: 64 * GB, usb_serial: null }, duplicate_id: false, reserve_bytes: 0, cluster: 32768 },
  archive: { id: 'a91f7c20-5d3b-4e0a-9b61-2c8e100003bd', label: 'OLD ARCHIVE', kind: 'usb', fstype: 'ext4', total: 2000 * GB, free: 1210 * GB, read_only: false, problem: null, capture: false, folder: 'rustflare', folder_used: 640 * GB, max_file_bytes: null, link_mbps: 5000, removable: true, in_use_by: [], identity: { uuid: 'a91f7c20-5d3b-4e0a-9b61-2c8e100003bd', size: 2000 * GB, usb_serial: null }, duplicate_id: false, reserve_bytes: 0, cluster: 4096 },
  laptop: { id: '7e5c3d10-0000-4000-8000-00000000a410', label: 'LAPTOP DISK', kind: 'usb', fstype: 'ntfs', total: 500 * GB, free: 212 * GB, read_only: true, problem: null, capture: false, folder: null, folder_used: null, max_file_bytes: null, link_mbps: 5000, removable: true, in_use_by: [], identity: { uuid: '7e5c3d10-0000-4000-8000-00000000a410', size: 500 * GB, usb_serial: null }, duplicate_id: false, reserve_bytes: 0, cluster: 4096 },
}
export const allDevices = () => [DEVS.internal, DEVS.field, DEVS.stick, DEVS.archive, DEVS.laptop].map((d) => ({ ...d }))

const T = 1_798_000_000
export const entry = (name: string, path: string, type: string, size: number, files: number, extra: Record<string, unknown> = {}) => ({ name, path, dir: !['recording', 'notes', 'file', 'stack'].includes(type), type, size, files, capped: false, modified: T, ...extra })
export const listing = (path: string, entries: unknown[]) => ({ path, entries })
/** The listings of the synthetic internal drive. */
export const LISTINGS: Record<string, unknown> = {
  '': listing('', [entry('stacks', 'stacks', 'stacks', 0.2 * GB, 6), entry('2026-12-27', '2026-12-27', 'day', 21.7 * GB, 40), entry('2026-12-26', '2026-12-26', 'day', 11.4 * GB, 66), entry('calibration', 'calibration', 'folder', 0.21 * GB, 28), entry('logs', 'logs', 'logs', 0.01 * GB, 9)]),
  '2026-12-27': listing('2026-12-27', [
    entry('jupiter_ASI462MC_c8-barlow2x', '2026-12-27/jupiter_ASI462MC_c8-barlow2x', 'folder', 6.2 * GB, 19),
    entry('moon_ASI462MC_c8', '2026-12-27/moon_ASI462MC_c8', 'folder', 6.1 * GB, 8),
    entry('sun_ha_ASI174MM_lunt60', '2026-12-27/sun_ha_ASI174MM_lunt60', 'folder', 9.4 * GB, 44),
    entry('other_ASI462MC_c8', '2026-12-27/other_ASI462MC_c8', 'folder', 0.041 * GB, 3),
  ]),
  '2026-12-27/jupiter_ASI462MC_c8-barlow2x': listing('2026-12-27/jupiter_ASI462MC_c8-barlow2x', [
    entry('burst_213405_001.ser', '2026-12-27/jupiter_ASI462MC_c8-barlow2x/burst_213405_001.ser', 'recording', 1.6 * GB, 2, { stack: { output: 'stacks/2026-12-27/x.fits', info: { frames: 1200, kept: 120, seconds: 3, dark: null, flat: null } } }),
    entry('burst_213912_002.ser', '2026-12-27/jupiter_ASI462MC_c8-barlow2x/burst_213912_002.ser', 'recording', 1.6 * GB, 2, { stack: { output: 'stacks/2026-12-27/y.fits', info: { frames: 1200, kept: 120, seconds: 3, dark: null, flat: null } } }),
    entry('burst_214420_003.ser', '2026-12-27/jupiter_ASI462MC_c8-barlow2x/burst_214420_003.ser', 'recording', 1.6 * GB, 2, { stack: { output: 'stacks/2026-12-27/z.fits', info: { frames: 1200, kept: 120, seconds: 3, dark: null, flat: null } } }),
    entry('burst_215031_004.ser', '2026-12-27/jupiter_ASI462MC_c8-barlow2x/burst_215031_004.ser', 'recording', 1.2 * GB, 2),
    entry('catalog.json', '2026-12-27/jupiter_ASI462MC_c8-barlow2x/catalog.json', 'notes', 3000, 1),
  ]),
  '2026-12-26': listing('2026-12-26', [entry('sun_ha_ASI174MM_lunt60', '2026-12-26/sun_ha_ASI174MM_lunt60', 'folder', 9.4 * GB, 44), entry('moon_ASI462MC_c8', '2026-12-26/moon_ASI462MC_c8', 'folder', 2.0 * GB, 3)]),
}

const unit = (name: string, kind: string, files: number, bytes: number) => ({ name, kind, files, bytes, keep_source: kind === 'master' })
export const okChecks = (to: string, op: 'copy' | 'move') => [
  { key: 'transfer.check.idle', level: 'ok', params: {}, text: 'Nothing is recording, and no plan is running.' },
  { key: 'transfer.check.room_ok', level: 'ok', params: { needed: '12.6 GB', free: '612 GB', after: '599 GB' }, text: 'Room: needs 12.6 GB, has 612 GB, 599 GB left.' },
  { key: 'transfer.check.lands', level: 'ok', params: { folder: 'skyctl', drive: to }, text: `Lands in skyctl on ${to}.` },
  { key: 'transfer.check.clashes', level: 'warn', params: { skipped: '1', refused: '0' }, text: '1 skipped (identical), 0 refused (same name, other contents).' },
  ...(op === 'move' ? [{ key: 'transfer.check.verify_move', level: 'ok', params: {}, text: 'The originals are deleted one recording at a time, only after its copy is read back and matches.' }] : []),
  { key: 'transfer.check.estimate', level: 'ok', params: { files: '27', minutes: '8' }, text: '27 files, about 8 min.' },
]
/** What the server would plan for each destination of the synthetic set (12.6 GB, 2 folders, 6 stacks, 2 masters). */
export function plan(body: { op: 'copy' | 'move'; from?: { paths: string[] }; to: { device: string }; with_stacks?: boolean; with_calibration?: boolean }) {
  const to = allDevices().find((d) => d.id === body.to.device)!
  const stacks = body.with_stacks === false ? [] : [unit('stacks/2026-12-27 (6 stacks)', 'stack', 6, 0.24 * GB)]
  const masters = body.with_calibration === false ? [] : [unit('calibration/ASI462MC (2 masters)', 'master', 4, 0.018 * GB)]
  const library = body.from?.paths.length === 1 && body.from.paths[0] === 'calibration'
  const units = library ? [unit('calibration/ASI462MC/darks/dark_a_master.fits', 'master', 2, 0.105 * GB), unit('calibration/ASI462MC/flats/flat_b_master.fits', 'master', 2, 0.105 * GB)] : [unit('jupiter_ASI462MC_c8-barlow2x', 'folder', 19, 6.2 * GB), unit('moon_ASI462MC_c8', 'folder', 8, 6.1 * GB), ...stacks, ...masters]
  const bytes = units.reduce((a, u) => a + u.bytes, 0)
  const base = { token: `tok-${to.id}`, op: body.op, units, files: 27, bytes, needed_bytes: bytes, free: to.free, free_after: to.free - bytes, reserve_bytes: 0, lands_in: to.folder ?? 'skyctl', skipped: [{ path: 'stacks/2026-12-27/a.fits', reason_key: 'transfer.skip.identical' }], refused: [] as unknown[], checks: okChecks(to.label, body.op), estimate_s: 492, can_start: true, from: { device: DEVS.internal.id, label: 'Internal data' }, to: { device: to.id, label: to.label } }
  if (to.fstype === 'vfat') {
    base.refused = [{ path: '2026-12-27/moon_ASI462MC_c8/seq_221030.ser', reason_key: 'transfer.refuse.fat32', params: { file: 'seq_221030.ser', size: '4600000000', fs: 'vfat' } }]
    base.can_start = true
  }
  if (to.free < bytes) {
    base.can_start = false
    base.checks = [{ key: 'transfer.check.room', level: 'block', params: { needed: '62.4 GB', free: '58.1 GB' }, text: 'Not enough room: needs 62.4 GB, has 58.1 GB.' }]
  }
  return base
}

export interface Mock {
  devices: ReturnType<typeof allDevices>
  job: Record<string, unknown> | null
  last: Record<string, unknown>[]
  transfer: Record<string, unknown> | null
  recording: boolean
  posts: { path: string; body: unknown }[]
  planFor: typeof plan
  /** the answer to `PUT /api/storage` */
  storagePut: Record<string, unknown>
}
export const newMock = (over: Partial<Mock> = {}): Mock => ({ devices: allDevices(), job: null, last: [], transfer: null, recording: false, posts: [], planFor: plan, storagePut: {}, ...over })

const json = (route: Route, body: unknown, status = 200) => route.fulfill({ status, json: body })

/** Puts the synthetic answers in front of the real test server: the devices, the listings, the transfer routes, and a status that carries `transfer` (and a recording, when asked). */
export async function mockPlaces(page: Page, m: Mock) {
  await page.route('**/api/storage/devices', (r) => json(r, { devices: m.devices }))
  await page.route(/\/api\/files\/list\?/, (r) => {
    const u = new URL(r.request().url())
    const l = LISTINGS[u.searchParams.get('path') ?? ''] ?? listing(u.searchParams.get('path') ?? '', [])
    if (u.searchParams.get('device') && u.searchParams.get('device') !== DEVS.internal.id) return json(r, listing(u.searchParams.get('path') ?? '', [entry('2026-11-30', '2026-11-30', 'day', 3 * GB, 12)]))
    return json(r, l)
  })
  await page.route('**/api/transfer', (r) => (r.request().method() === 'GET' ? json(r, { job: m.job, last: m.last }) : r.continue()))
  await page.route('**/api/transfer/plan', (r) => { const b = r.request().postDataJSON(); m.posts.push({ path: '/transfer/plan', body: b }); return json(r, m.planFor(b)) })
  for (const p of ['copy', 'move', 'cancel', 'resume']) {
    await page.route(`**/api/transfer/${p}`, (r) => { m.posts.push({ path: `/transfer/${p}`, body: r.request().postDataJSON() }); return json(r, { ok: true, id: 'job-1' }) })
  }
  await page.route('**/api/storage/eject', (r) => { const b = r.request().postDataJSON(); m.posts.push({ path: '/storage/eject', body: b }); m.devices = m.devices.filter((d) => d.id !== b.device); return json(r, { message: 'Safe to remove the drive.' }) })
  await page.route(/\/api\/storage$/, (r) => { if (r.request().method() === 'PUT') { m.posts.push({ path: '/storage', body: r.request().postDataJSON() }); return json(r, m.storagePut) } return r.continue() })
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((msg) => {
      try {
        const s = JSON.parse(String(msg))
        s.transfer = m.transfer
        if (m.recording) s.capture = { ...s.capture, state: 'capturing', done: 4, total: 20, disk_mb_s: 38 }
        ws.send(JSON.stringify(s))
      } catch { ws.send(msg) }
    })
    ws.onMessage((msg) => server.send(msg))
  })
}

export async function openFiles(page: Page, opts: { cwd?: string; device?: string } = {}) {
  await page.addInitScript(([cwd, dev]) => { sessionStorage.setItem('rf-fm-cwd', cwd as string); if (dev) sessionStorage.setItem('rf-fm-dev', dev as string); else sessionStorage.removeItem('rf-fm-dev') }, [opts.cwd ?? '', opts.device ?? ''])
  await page.goto('/')
  await page.getByRole('tab', { name: /^Record/ }).click()
  await page.getByRole('button', { name: /Files/ }).first().click()
  return page.getByRole('dialog', { name: 'Files' })
}

const unitsRunning = [
  { name: 'burst_213405_001 (.ser, .json)', kind: 'recording', state: 'checked', files: 2, bytes: 1.6 * GB, file_state: null, file_percent: null, keep_source: false },
  { name: 'burst_213912_002 (.ser, .json)', kind: 'recording', state: 'checked', files: 2, bytes: 1.6 * GB, file_state: null, file_percent: null, keep_source: false },
  { name: 'burst_214420_003 (.ser, .json)', kind: 'recording', state: 'copying', files: 2, bytes: 1.6 * GB, file_state: 'checking', file_percent: 70, keep_source: false },
  { name: 'burst_215031_004 (.ser, .json)', kind: 'recording', state: 'copying', files: 2, bytes: 1.2 * GB, file_state: 'copying', file_percent: 35, keep_source: false },
  { name: 'burst_215540_005 (.ser, .json)', kind: 'recording', state: 'waiting', files: 2, bytes: 0.5 * GB, file_state: null, file_percent: null, keep_source: false },
  { name: 'moon_ASI462MC_c8, 4 recordings', kind: 'folder', state: 'waiting', files: 8, bytes: 6.1 * GB, file_state: null, file_percent: null, keep_source: false },
]
/** A job in the shape of `GET /api/transfer`; `over` changes what a test needs. */
export function job(over: Record<string, unknown> = {}) {
  const j = {
    id: 'job-1', op: 'copy', state: 'running', reason_key: null, reason_label: null, from_label: 'Internal data', to_label: 'FIELD SSD', bytes_done: 5.3 * GB, bytes_total: 12.6 * GB, files_checked: 4, files_total: 27, rate_bytes_s: 41e6, eta_s: 240,
    error: null, started_unix: T, ended_unix: null, record: null, problems: 0, skipped: [], repointed: null, library_copy: false, from: { device: DEVS.internal.id, label: 'Internal data' }, to: { device: DEVS.field.id, label: 'FIELD SSD' }, units: unitsRunning, files: [], ...over,
  }
  return j
}
export const statusOf = (j: Record<string, unknown>) => { const { error, started_unix, ended_unix, record, problems, skipped, repointed, library_copy, from, to, units, files, ...rest } = j as Record<string, unknown>; void [error, started_unix, ended_unix, record, problems, skipped, repointed, library_copy, from, to, units, files]; return rest }
