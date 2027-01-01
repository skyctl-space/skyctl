import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { api, Status } from '../api'
import { ErrorLine } from './ui'
import { Modal } from './Modal'
import { rich, t as tx } from '../i18n'
import { formatTime, serverTime } from '../timeofday'
import '../filemanager/filemanager.css'
import { forgetEjected, readEjected, rememberEjected, useDevices, useJob, type Ejected } from '../filemanager/hooks'
import { Places, PlacesColumn } from '../filemanager/Places'
import { JobLine } from '../filemanager/JobLine'
import { JobPage } from '../filemanager/JobPage'
import { TransferDialog } from '../filemanager/TransferDialog'
import { CaptureSheet } from '../filemanager/CaptureSheet'
import { EjectDialog } from '../filemanager/EjectDialog'
import { bytes as fmBytes, clock, jobActive } from '../filemanager/format'
import type { Device } from '../filemanager/types'

interface StackInfo { frames: number | null; kept: number | null; seconds: number | null; dark: boolean | null; flat: boolean | null; dark_note?: string | null; flat_note?: string | null; colour?: boolean; bayer?: string | null }
/** How good a burst was (ADR 0050): the stacker's own ranking of its frames, summarised. `rel` is `top_mean` over the median of the folder's bursts of the same exposure and gain. */
interface Seeing { version: number; frames: number; top_percent: number; top_mean: number; median: number; good_frames: number; jitter_px?: number; exposure_us?: number; gain?: number; rel?: number }
interface Entry {
  name: string; path: string; dir: boolean; type: string; size: number; files: number; capped: boolean; modified: number | null
  /** A folder: false while its total has not been counted yet (`size` and `files` then mean nothing); `size_age_s` is how old the count is. */
  counted?: boolean; size_age_s?: number
  stack?: { output: string; info: StackInfo }; from?: { source: string; info: StackInfo; /** its folder was deleted from the drive */ source_gone?: boolean }
  /** A stack's usefulness (ADR 0036): measured at all, and, when three or more stacks of its folder were made the same way, its grade against them. */
  seeing?: Seeing
  measured?: boolean; quality?: number; grade?: Grade; reason?: string; level_rel?: number; sharp_rel?: number
}
type Grade = 'good' | 'dim' | 'soft' | 'noisy' | 'patchy' | 'dark'
const GRADE_WORD: Record<Grade, string> = { get good() { return tx('filemanager.good') }, get dim() { return tx('filemanager.dim') }, get soft() { return tx('filemanager.soft') }, get noisy() { return tx('filemanager.noisy') }, get patchy() { return tx('filemanager.patchy') }, get dark() { return tx('filemanager.dark') } }
/** The grades "Select the poor stacks" picks. A noisy stack is only marked: it may be a long exposure that is simply grainy. A patchy one is only marked too: its detail may be fine and only the light of its tiles differs. */
const POOR: Grade[] = ['dark', 'dim', 'soft']
type SortKey = 'name' | 'new' | 'big' | 'quality' | 'bright' | 'sharp'
const QUALITY_SORTS: SortKey[] = ['quality', 'bright', 'sharp']
/** The number a quality sort orders by (smaller = worse); a stack that cannot be compared yet has none and goes last. */
const rankValue = (e: Entry, key: SortKey): number | undefined => (key === 'quality' ? e.quality : key === 'bright' ? e.level_rel : e.sharp_rel)
/** The words for a burst's seeing: its place against the folder's typical burst, the wobble of the picture and how many frames were good. */
const seeingParts = (s: Seeing) => [
  s.rel != null ? tx('filemanager.seeing_rel_of_this_folder', { rel: Math.round(s.rel * 100) }) : tx('filemanager.not_compared_yet_fewer_than'),
  s.jitter_px != null ? tx('filemanager.wobble_jitter_px_px', { jitter_px: s.jitter_px.toFixed(1) }) : null,
  tx('filemanager.good_frames_of_frames_frames', { good_frames: s.good_frames, frames: s.frames }),
].filter(Boolean) as string[]
const settingsKey = (s: Seeing) => `${s.exposure_us ?? '?'}|${s.gain ?? '?'}`
const settingsWords = (s: Seeing) => `${s.exposure_us != null ? tx('filemanager.value_ms', { value: +(s.exposure_us / 1000).toFixed(2) }) : tx('filemanager.unknown_exposure')}, gain ${s.gain ?? 'unknown'}`
/** Bursts, best first: against the folder's typical burst where that is known, the best frames' score within one setting otherwise. */
const byBest = (a: Entry, b: Entry) => (b.seeing!.rel ?? -1) - (a.seeing!.rel ?? -1) || b.seeing!.top_mean - a.seeing!.top_mean || a.name.localeCompare(b.name, undefined, { numeric: true })
interface JobState { queued: number; done: number; failed: number; current: string | null; last_error: string | null }
interface MeasureState { queued: number; done: number; failed: number; current: string | null; last_error: string | null }

/** The parts of a recording folder's name (`saturn_ASI533MC-Pro_c11-barlow2x`, `sun_ha_Apollo-M-MINI`): target, camera tag and setup tag. The tags have no underscores; the target may (sun_ha, sun_white). */
export function folderParts(name: string): { target: string; camera: string; setup: string } | null {
  const sun = /^(sun_ha|sun_white)_(.+)$/.exec(name)
  const [target, rest] = sun ? [sun[1], sun[2]] : [name.split('_')[0], name.split('_').slice(1).join('_')]
  if (!target || !rest || /^(seq|burst|frame|prom|hdr|prominence|lane|dark|flat)(_|-)/.test(name)) return null
  const [camera, ...setup] = rest.split('_')
  return camera ? { target, camera, setup: setup.join('_') } : null
}

/** Filter chips for a day's folders when they hold more than one target, camera or optical setup: each fills the name filter. */
function tagChips(entries: { name: string; dir: boolean }[]) {
  const groups: { label: string; values: string[] }[] = [{ label: tx('filemanager.target'), values: [] }, { label: tx('filemanager.camera'), values: [] }, { label: tx('filemanager.setup'), values: [] }]
  for (const e of entries) {
    if (!e.dir) continue
    const p = folderParts(e.name)
    if (!p) continue
    ;[p.target, p.camera, p.setup].forEach((v, i) => { if (v && !groups[i].values.includes(v)) groups[i].values.push(v) })
  }
  return groups.filter((g) => g.values.length > 1)
}

interface Listing {
  path: string; entries: Entry[]; /** dated folders of the top that hold no file: not listed (#513) */ empty_days?: number
  /** The drive was too busy to answer in time: this is its last answer, `age_s` old. */
  stale?: boolean; age_s?: number
  /** Some folder's total is not counted yet; `totals_paused`: it waits for the recording to end. */
  totals_pending?: boolean; totals_paused?: boolean
}
/** What deleting a whole day folder would remove (`GET /api/files/day-summary`). */
interface DaySummary { name: string; files: number; size: number; recordings: number; unstacked: number; masters: number; /** the folder is the Pi's local date today */ is_today?: boolean }
interface Stats {
  width: number; height: number; depth: number; frames: number; frames_present: number; complete: boolean
  fps: number | null; duration_s: number | null; mean_min: number; mean_avg: number; mean_max: number
  sampled: number; dark_fraction: number; mostly_dark: boolean
}
type StatsOrError = Stats | { error: string }

const TYPE_LABEL: Record<string, string> = {
  get stacks() { return tx('filemanager.stacked_images') }, get logs() { return tx('filemanager.logs_and_debug') }, get day() { return tx('filemanager.day') }, get hdr() { return tx('filemanager.hdr_lanes') }, get prominence() { return tx('filemanager.prominence_video') }, get lane() { return tx('filemanager.lane') }, get folder() { return tx('filemanager.folder') },
  recording: 'SER', get stack() { return tx('filemanager.stack') }, fits: 'FITS', get image() { return tx('filemanager.picture') }, get notes() { return tx('filemanager.notes') }, get file() { return tx('filemanager.file') },
}
/** A folder whose total is not counted yet shows a gap, never a 0. */
const sizeOf = (f: Entry) => (f.dir && f.counted === false ? tx('filemanager.not_counted') : size(f.size))
const size = (b: number) => (b > 1e12 ? tx('filemanager.b_tb', { b: (b / 1e12).toFixed(2) }) : b > 1e9 ? tx('filemanager.b_gb', { b: (b / 1e9).toFixed(2) }) : b > 1e6 ? tx('filemanager.b_mb', { b: (b / 1e6).toFixed(1) }) : b > 0 ? tx('filemanager.value_kb', { value: Math.max(1, Math.round(b / 1e3)) }) : tx('filemanager.0_kb'))
/** The modified time in this device's own zone, with the zone named. */
const when = (s: number | null) => (s ? formatTime(new Date(s * 1000), { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit', timeZoneName: 'short' }) : '')
/** Names since ADR 0031 are in the Pi's local time and carry no marker. Older ones, "seq_051747Z.ser", are in UTC (05:17:47 UTC) in a folder of
 * the UTC date; they are never renamed, so they are explained, and the time is also given in this device's own zone when the day is known (from the
 * file's path, `2026-11-29/...` or `stacks/2026-11-29/...`). */
const utcNote = (name: string, path = ''): string => {
  const m = /_(\d\d)(\d\d)(\d\d)Z/.exec(name)
  if (!m) return ''
  const day = /(?:^|\/)(\d{4})-(\d\d)-(\d\d)(?:\/|$)/.exec(path)
  const local = day ? formatTime(new Date(Date.UTC(+day[1], +day[2] - 1, +day[3], +m[1], +m[2], +m[3])), { hour: '2-digit', minute: '2-digit', second: '2-digit', timeZoneName: 'short' }) : ''
  return `${local ? tx('filemanager.local_your_time', { local }) : ''}named in UTC: ${serverTime(`${m[1]}:${m[2]}:${m[3]}`)} UTC`
}
/** A folder that holds both old UTC names (`_160901Z`) and new local ones (`_100901`) cannot be ordered by its names: the time of day is not on one clock. */
const mixedClocks = (names: string[]) => names.some((n) => /_\d{6}Z/.test(n)) && names.some((n) => /_\d{6}(?![\dZ])/.test(n))
const parentOf = (p: string) => p.split('/').slice(0, -1).join('/')
/** "3 files", "1 recording": a plural key each (the page's English is in en.json as `filemanager.n_<word>_one` and `_other`). */
const PLURALS: Record<string, (count: number) => string> = {
  file: (count) => tx('filemanager.n_files', { count }),
  recording: (count) => tx('filemanager.n_recordings', { count }),
  stack: (count) => tx('filemanager.n_stacks', { count }),
  match: (count) => tx('filemanager.n_matches', { count }),
  item: (count) => tx('filemanager.n_items', { count }),
  burst: (count) => tx('filemanager.n_bursts', { count }),
  'selected item': (count) => tx('filemanager.n_selected_items', { count }),
}
const plural = (n: number, w: string) => PLURALS[w]?.(n) ?? `${n} ${w}${n === 1 ? '' : 's'}`

function useListing(path: string, refreshKey: unknown, enabled = true, device: string | null = null) {
  const [data, setData] = useState<Listing | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [gone, setGone] = useState(false) // the server said the folder is not there (404), nothing else may say that
  const [slow, setSlow] = useState(false) // the drive did not answer yet and there is no list of this folder to show
  const [loading, setLoading] = useState(true)
  // how old what is shown is, in seconds: the server's own age when it answers from its last list, the time since the last answer when it does not answer
  const [behind, setBehind] = useState(0)
  const lastOk = useRef({ at: 0, path: '', serverAge: 0 })
  const latest = useRef(0) // only the newest request may set the list: an answer for a folder the person has already left arrives late and must not draw over the one they are in
  const load = useCallback(() => {
    if (!enabled) { setLoading(false); return Promise.resolve() }
    const mine = ++latest.current
    setLoading(true)
    return api<Listing>('GET', `/files/list?path=${encodeURIComponent(path)}${device ? `&device=${encodeURIComponent(device)}` : ''}`)
      .then((d) => {
        if (mine !== latest.current) return
        lastOk.current = { at: Date.now(), path, serverAge: d.stale ? (d.age_s ?? 0) : 0 }
        setData(d); setError(null); setGone(false); setSlow(false); setBehind(Math.round(lastOk.current.serverAge))
      })
      .catch((e) => {
        if (mine !== latest.current) return
        // a drive that is late or silent (a recording saturates it) keeps the last list on the screen with its age, or says it is busy and asks again
        const status = (e as { status?: number }).status
        if (status === undefined || status === 503) {
          if (lastOk.current.at && lastOk.current.path === path) setBehind(Math.round(lastOk.current.serverAge + (Date.now() - lastOk.current.at) / 1000))
          else { setData(null); setError(null); setGone(false); setSlow(true) }
          return
        }
        setData(null); setSlow(false); setGone(status === 404); setError(e instanceof Error ? e.message : String(e))
      })
      .finally(() => { if (mine === latest.current) setLoading(false) })
  }, [path, enabled, device])
  useEffect(() => { load() }, [load, refreshKey])
  // totals still being counted, or a list that is the last one read: ask again in a moment
  const again = slow || (!!data && ((!!data.totals_pending && !data.totals_paused) || !!data.stale))
  useEffect(() => {
    if (!again) return
    const t = window.setInterval(() => { load() }, 3000)
    return () => window.clearInterval(t)
  }, [again, load])
  return { data, error, gone, slow, loading, load, behind }
}

/** Record-tab entry point: a summary line and the button that opens the full-screen manager. */
export function FileManagerButton({ status, onOpen }: { status: Status | null; onOpen: () => void }) {
  const { data, loading } = useListing('', status?.capture.last_file)
  const n = data?.entries.reduce((a, e) => a + e.files, 0) ?? 0
  const total = data?.entries.reduce((a, e) => a + e.size, 0) ?? 0
  return (
    <button type="button" className="wide" onClick={onOpen}>
      {tx('filemanager.files')}{' '}{n ? `${plural(n, 'file')}${data?.totals_pending ? '' : `, ${size(total)}`}` : !data ? (loading ? tx('filemanager.counting') : '') : data.totals_pending ? tx('filemanager.counting') : tx('filemanager.nothing_captured_yet')}
    </button>
  )
}

/** Folder tree for wide screens: the drive's folders, opened on demand. */
function Tree({ cwd, go, refreshKey, device, rootName }: { cwd: string; go: (p: string) => void; refreshKey: unknown; device: string | null; rootName: string }) {
  return <nav className="fm-tree" aria-label={tx('filemanager.folders')}><TreeNode path="" name={rootName} cwd={cwd} go={go} depth={0} refreshKey={refreshKey} device={device} /></nav>
}
function TreeNode({ path, name, cwd, go, depth, refreshKey, device }: { path: string; name: string; cwd: string; go: (p: string) => void; depth: number; refreshKey: unknown; device: string | null }) {
  const onPath = cwd === path || cwd.startsWith(path ? path + '/' : '')
  const [open, setOpen] = useState(depth === 0)
  const expanded = open || onPath
  const { data } = useListing(path, refreshKey, expanded, device)
  const dirs = expanded && data && data.path === path ? data.entries.filter((e) => e.dir) : []
  // `stacks` first, `logs` last, days newest first
  dirs.sort((a, b) => rank(a) - rank(b) || (a.type === 'day' ? b.name.localeCompare(a.name) : a.name.localeCompare(b.name)))
  return (
    <div role="group" aria-label={name}>
      <div className={`fm-tnode ${cwd === path ? 'cur' : ''}`} style={{ paddingLeft: `${depth * 0.9}rem` }}>
        <button type="button" className="fm-tog" aria-label={`${expanded ? tx('filemanager.collapse') : tx('filemanager.expand')} ${name}`} aria-expanded={expanded} onClick={() => setOpen(!expanded)}><svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true" style={{ transform: expanded ? 'rotate(90deg)' : undefined }}><path d="M4 2l4.5 4L4 10" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" /></svg></button>
        <button type="button" className="fm-tname" aria-current={cwd === path ? 'page' : undefined} onClick={() => go(path)}>{name}</button>
      </div>
      {expanded && dirs.map((d) => <TreeNode key={d.path} path={d.path} name={d.name} cwd={cwd} go={go} depth={depth + 1} refreshKey={refreshKey} device={device} />)}
    </div>
  )
}
/** The Show chips: what a listed item is, for choosing a selection of one kind in two taps. */
const kindOf = (e: Entry): 'stacks' | 'cal' | 'logs' | 'recordings' => (e.type === 'stacks' || e.type === 'stack' || e.path.startsWith('stacks/') ? 'stacks' : e.path === 'calibration' || e.path.startsWith('calibration/') || /^(dark|flat)_/.test(e.name) ? 'cal' : e.type === 'logs' ? 'logs' : 'recordings')
const rank = (e: Entry) => (e.type === 'stacks' ? 0 : e.type === 'logs' ? 2 : 1)

/** Full-screen file manager: a breadcrumb path and one folder at a time (a folder tree beside it on wide screens). */
export function FileManagerScreen({ status, onClose }: { status: Status | null; onClose: () => void }) {
  const busy = !!status && status.capture.state !== 'idle'
  const [bump, setBump] = useState(0) // raised after an export so the listing is read again
  const [cwd, setCwd] = useState(() => sessionStorage.getItem('rf-fm-cwd') ?? '')
  // Places (ADR 0096): the device being browsed (null: the capture drive, as before) and what the screen shows: the places, the folders of a device, or the copy or move job
  const [device, setDevice] = useState<string | null>(() => sessionStorage.getItem('rf-fm-dev'))
  const [screen, setScreen] = useState<'places' | 'browse' | 'job'>('browse')
  const { devices, load: loadDevices } = useDevices()
  const [ejected, setEjected] = useState<Ejected[]>(() => readEjected())
  const [ejectNote, setEjectNote] = useState<{ title: string; sub: string } | null>(null)
  const [xfer, setXfer] = useState<'copy' | 'move' | null>(null)
  const [capFor, setCapFor] = useState<Device | null>(null)
  const [ejFor, setEjFor] = useState<Device | null>(null)
  const [show, setShow] = useState<'all' | 'recordings' | 'stacks' | 'cal'>('all')
  const [seen, setSeen] = useState<string | null>(() => sessionStorage.getItem('rf-fm-job-seen'))
  const { job: tjob, load: loadTjob } = useJob(status?.transfer)
  const st = status?.transfer ?? null
  const shownJob = st && (jobActive(st) || st.id !== seen) ? st : null
  const dq = device && (!devices || devices.some((d) => d.id === device)) ? device : null
  const cur = devices?.find((d) => d.id === (dq ?? '')) ?? devices?.find((d) => d.capture) ?? null
  const captureDev = devices?.find((d) => d.capture)
  const refreshKey = `${status?.capture.last_file}|${busy}|${status?.after_burst?.stacked}|${bump}|${status?.transfer?.state}`
  const { data, error, gone, slow, loading, load, behind } = useListing(cwd, refreshKey, screen === 'browse', dq)
  const devQ = dq ? `&device=${encodeURIComponent(dq)}` : ''
  const devParam = dq ? `?device=${encodeURIComponent(dq)}` : ''
  const [stats, setStats] = useState<Record<string, StatsOrError>>({})
  const [sel, setSel] = useState<Set<string>>(new Set())
  const [sort, setSort] = useState<SortKey>('name')
  const [bestFirst, setBestFirst] = useState(false) // the quality sorts start with the worst, because those are the ones to look at
  const [q, setQ] = useState('')
  const [hour, setHour] = useState<number | null>(null) // local hour of the day, to jump to in a folder with many items
  const [found, setFound] = useState<{ query: string; entries: Entry[]; capped: boolean; partial?: boolean; stale?: boolean; age_s?: number } | null>(null) // the result of a search across all folders
  const [searching, setSearching] = useState(false)
  const [checking, setChecking] = useState(false)
  const [ask, setAsk] = useState(false)
  const [peek, setPeek] = useState<number | null>(null)
  const [limit, setLimit] = useState(120)
  const [view, setView] = useState<'grid' | 'list'>(() => (localStorage.getItem('rf-fm-view') === 'list' ? 'list' : 'grid'))
  const [rs, setRs] = useState<Entry | null>(null)
  const [dayDel, setDayDel] = useState<DaySummary | null>(null) // the summary of the day folder being asked about: the second step is its Delete button
  const [dayBusy, setDayBusy] = useState(false)
  const [rsMsg, setRsMsg] = useState<string | null>(null)
  const [err, setErr] = useState<string | null>(null)
  const [note, setNote] = useState<string | null>(null)
  const [dl, setDl] = useState(false)
  useEffect(() => { const v = sessionStorage.getItem('rf-fm-view'); if (v === 'job' || v === 'places') { sessionStorage.removeItem('rf-fm-view'); setScreen(v) } }, [])
  // a remembered device that is not there any more: back to the capture drive
  useEffect(() => { if (devices && device && !devices.some((d) => d.id === device)) { setDevice(null); sessionStorage.removeItem('rf-fm-dev') } }, [devices, device])
  // a drive that came back is no longer ejected
  useEffect(() => { if (devices && ejected.some((e) => devices.some((d) => d.id === e.id))) { forgetEjected(devices.map((d) => d.id)); setEjected(readEjected()) } }, [devices]) // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => { if (!ejectNote) return; const id = window.setTimeout(() => setEjectNote(null), 20000); return () => window.clearTimeout(id) }, [ejectNote])
  const saveAs = (href: string) => { const a = document.createElement('a'); a.href = href; a.download = ''; document.body.appendChild(a); a.click(); a.remove() }
  // The names of a big selection do not fit in a URL (HTTP/2 refuses about 16 KB), so the server checks them first and answers a short token, or the reason.
  const downloadSelection = async () => {
    setErr(null); setDl(true)
    try {
      if (cwd !== '' && selEntries.length === entries.length) { saveAs(`/api/files/archive?path=${encodeURIComponent(cwd)}${devQ}`); return }
      const r = await api<{ token: string }>('POST', '/files/archive', { path: cwd, names: selEntries.map((e) => e.name), ...(dq ? { device: dq } : {}) })
      saveAs(`/api/files/archive?token=${encodeURIComponent(r.token)}`)
    } catch (e) { setErr(e instanceof Error ? e.message : String(e)) } finally { setDl(false) }
  }
  const exportCal = async () => {
    setErr(null); setNote(null)
    try {
      const r = (await api('POST', '/catalog/export', { path: cwd })) as { copied: number; bytes: number; missing: string[] }
      setNote(r.copied > 0 ? `Copied ${r.copied} calibration ${r.copied === 1 ? 'file' : 'files'} (${size(r.bytes)}) into calibration/ here.` : tx('filemanager.the_calibration_files_are_already'))
      if (r.missing.length) setErr(tx('filemanager.not_found_in_the_library', { missing: r.missing.join(', ') }))
      setBump((k) => k + 1)
    } catch (e) { setErr((e as Error).message) }
  }
  const [treeW, setTreeW] = useState(() => { const n = Number(localStorage.getItem('rf-fm-tree')); return n >= 150 && n <= 520 ? n : 240 })
  const setW = (n: number) => { const w = Math.max(150, Math.min(520, Math.round(n))); setTreeW(w); localStorage.setItem('rf-fm-tree', String(w)) }
  const drag = useRef<{ x: number; w: number } | null>(null)
  const closeRef = useRef<HTMLButtonElement>(null)
  const listRef = useRef<HTMLDivElement>(null)

  const go = (p: string) => { setScreen('browse'); setHour(null); setFound(null); setLimit(120); setPeek(null); setCwd(p); setSel(new Set()); setAsk(false); setDayDel(null); setErr(null); setQ(''); sessionStorage.setItem('rf-fm-cwd', p); listRef.current?.scrollTo(0, 0) }


  const openDevice = (d: Device, path = '') => { setDevice(d.id); sessionStorage.setItem('rf-fm-dev', d.id); go(path) }

  // a remembered folder that no longer exists (deleted, other drive): say so, and go back to the top
  useEffect(() => { if (gone && cwd) { setNote(tx('filemanager.cwd_is_not_on_the', { cwd })); setCwd(''); sessionStorage.removeItem('rf-fm-cwd') } }, [gone, cwd])

  const entries = data?.entries ?? []
  const shown = useMemo(() => {
    const f = entries.filter((e) => (!q || e.name.toLowerCase().includes(q.toLowerCase())) && (hour == null || (e.modified != null && new Date(e.modified * 1000).getHours() === hour)) && (show === 'all' || kindOf(e) === show))
    const dates = entries.filter((e) => e.dir).length > 0 && entries.filter((e) => e.dir).every((e) => /^\d{4}-\d\d-\d\d$/.test(e.name))
    const mixed = mixedClocks(entries.map((e) => e.name)) // old UTC names and new local ones side by side: by the file time, the same clock for both
    const byRank = (a: Entry, b: Entry) => {
      const [x, y] = [rankValue(a, sort), rankValue(b, sort)]
      if (x == null || y == null) return x == null && y == null ? a.name.localeCompare(b.name, undefined, { numeric: true }) : x == null ? 1 : -1 // not measured: last either way
      return (bestFirst ? y - x : x - y) || a.name.localeCompare(b.name, undefined, { numeric: true })
    }
    const by = (a: Entry, b: Entry) => (QUALITY_SORTS.includes(sort) ? byRank(a, b) : sort === 'big' ? b.size - a.size : sort === 'new' ? (b.modified ?? 0) - (a.modified ?? 0) : mixed && !a.dir && !b.dir ? (a.modified ?? 0) - (b.modified ?? 0) || a.name.localeCompare(b.name) : cwd === '' || (dates && a.dir && b.dir) ? b.name.localeCompare(a.name) : a.name.localeCompare(b.name, undefined, { numeric: true }))
    return f.sort((a, b) => (cwd === '' ? rank(a) - rank(b) : Number(b.dir) - Number(a.dir)) || by(a, b))
  }, [entries, q, sort, bestFirst, cwd, hour, show])

  const stacksShown = useMemo(() => shown.filter((e) => e.type === 'stack'), [shown])
  // the thumbnail route knows only the capture drive's stacks: another device shows its stacks as a list
  const thumbOk = !dq || !!cur?.capture
  const grid = view === 'grid' && stacksShown.length > 0 && thumbOk
  const visible = shown.slice(0, limit)
  useEffect(() => { setLimit(120) }, [q, sort, bestFirst, hour])
  const hours = useMemo(() => {
    const files = entries.filter((e) => !e.dir && e.modified != null)
    if (files.length < 30) return []
    const n = new Map<number, number>()
    for (const e of files) { const h = new Date(e.modified! * 1000).getHours(); n.set(h, (n.get(h) ?? 0) + 1) }
    return n.size > 1 ? [...n.entries()].sort((a, b) => a[0] - b[0]) : []
  }, [entries])
  const search = async () => {
    setSearching(true); setErr(null)
    try { setFound(await api('GET', `/files/search?q=${encodeURIComponent(q.trim())}${devQ}`)) } catch (e) { if (!found) setErr((e as Error).message) } // a late drive leaves the last result on the screen
    setSearching(false)
  }
  const check = async (p: string) => {
    try { const s = await api<Stats>('GET', `/files/stats?path=${encodeURIComponent(p)}${devQ}`); setStats((x) => ({ ...x, [p]: s })) }
    catch (e) { setStats((x) => ({ ...x, [p]: { error: e instanceof Error ? e.message : String(e) } })) }
  }
  const recs = shown.filter((e) => e.type === 'recording')
  const poor = entries.filter((e) => e.type === 'stack' && e.grade != null && POOR.includes(e.grade))
  const unmeasured = entries.filter((e) => e.type === 'stack' && e.from != null && e.measured === false)
  const ranked = entries.some((e) => e.type === 'stack' && e.quality != null)
  const [measure, setMeasure] = useState<MeasureState | null>(null)
  const [measuring, setMeasuring] = useState(false)
  const startMeasure = async () => {
    setErr(null); setNote(null)
    try {
      const r = await api<{ queued: number; already_measured: number }>('POST', '/stack/measure', { path: cwd })
      if (r.queued > 0) { setMeasure({ queued: r.queued, done: 0, failed: 0, current: null, last_error: null }); setMeasuring(true) }
    } catch (e) { setErr(e instanceof Error ? e.message : String(e)) }
  }
  // while the stacker measures, ask it how far it is and read the folder again when it is done
  useEffect(() => {
    if (!measuring) return
    let alive = true
    let first = true
    let base = 0
    const t = setInterval(async () => {
      try {
        const r = await api<{ measure: MeasureState }>('GET', '/stack/measure')
        if (!alive) return
        if (first) { base = r.measure.done; first = false }
        setMeasure({ ...r.measure, done: r.measure.done - base })
        if (r.measure.queued === 0 && !r.measure.current) { setMeasuring(false); setBump((k) => k + 1); setNote(r.measure.failed ? tx('filemanager.measuring_is_over_some_stacks') : tx('filemanager.measuring_is_over')) }
      } catch { /* the next tick tries again */ }
    }, 3000)
    return () => { alive = false; clearInterval(t) }
  }, [measuring])
  // the best bursts of this folder (ADR 0050): ranked by the seeing the stacker worked out, and stacked together on request
  const [bursts, setBursts] = useState(false)
  const [bestN, setBestN] = useState<number | null>(null)
  const [job, setJob] = useState<{ kind: 'seeing' | 'combine'; base: number; since: number; state: JobState | null } | null>(null)
  const burstRecs = entries.filter((e) => e.type === 'recording' && !/^(dark_|flat_)|_part\d/.test(e.name))
  const scored = useMemo(() => entries.filter((e) => e.type === 'recording' && e.seeing).sort(byBest), [entries])
  const unscored = burstRecs.length - scored.length
  // only bursts of one exposure and gain stack together: the setting of the best burst
  const topGroup = scored.length ? scored.filter((e) => settingsKey(e.seeing!) === settingsKey(scored[0].seeing!)) : []
  const defaultN = Math.min(topGroup.length, Math.max(5, Math.ceil(topGroup.length / 10)))
  const n = Math.max(2, Math.min(topGroup.length, bestN ?? defaultN))
  const picked = topGroup.slice(0, n)
  const startJob = async (kind: 'seeing' | 'combine') => {
    setErr(null); setNote(null)
    try {
      const was = await api<Record<'seeing' | 'combine', JobState>>('GET', '/stack/seeing').then((r) => r[kind].done + r[kind].failed).catch(() => 0)
      if (kind === 'seeing') {
        const r = await api<{ queued: number; already_measured: number }>('POST', '/stack/seeing', { path: cwd })
        if (r.queued > 0) setJob({ kind, base: was, since: Date.now(), state: null })
      } else {
        const r = await api<{ queued: boolean; output: string }>('POST', '/stack/best', { paths: picked.map((e) => e.path) })
        setNote(tx('filemanager.the_stacker_will_stack_the', { length: picked.length, output: r.output.split('/').pop() }))
        setJob({ kind, base: was, since: Date.now(), state: null })
      }
    } catch (e) { setErr(e instanceof Error ? e.message : String(e)) }
  }
  // while the stacker works on it, ask how far it is, and read the folder again when it is done
  useEffect(() => {
    if (!job) return
    let alive = true
    const t = setInterval(async () => {
      try {
        const r = await api<Record<'seeing' | 'combine', JobState>>('GET', '/stack/seeing')
        if (!alive) return
        const st = r[job.kind]
        if (st.queued === 0 && !st.current && st.done + st.failed > job.base) {
          setJob(null); setBump((k) => k + 1)
          setNote(st.last_error && st.failed > 0 ? tx('filemanager.the_stacker_could_not_finish', { last_error: st.last_error }) : job.kind === 'seeing' ? tx('filemanager.the_bursts_have_been_looked') : tx('filemanager.the_best_bursts_are_stacked'))
        } else if (Date.now() - job.since > 30 * 60 * 1000) setJob(null)
        else setJob((j) => (j ? { ...j, state: st } : j))
      } catch { /* the next tick tries again */ }
    }, 3000)
    return () => { alive = false; clearInterval(t) }
  }, [job?.kind, job?.base]) // eslint-disable-line react-hooks/exhaustive-deps
  const checkAll = async () => { setChecking(true); for (const f of recs) await check(f.path); setChecking(false) }
  const toggle = (p: string) => setSel((s) => { const n = new Set(s); if (n.has(p)) n.delete(p); else n.add(p); return n })
  const okStat = (p: string) => { const s = stats[p]; return s && !('error' in s) ? s : undefined }
  const dark = entries.filter((f) => okStat(f.path)?.mostly_dark)
  const cut = entries.filter((f) => okStat(f.path) && !okStat(f.path)!.complete)
  const selectable = shown
  const selEntries = entries.filter((e) => sel.has(e.path))
  // a day folder, the stacks and the logs at the top have buttons of their own for deleting: a selection that holds one is copied or moved, never deleted from here
  const noDelete = selEntries.some((e) => cwd === '' && ['stacks', 'logs', 'day'].includes(e.type))
  const selSize = selEntries.reduce((a, f) => a + f.size, 0)
  const selFiles = selEntries.reduce((a, f) => a + f.files, 0)
  const total = entries.reduce((a, f) => a + f.size, 0)
  const free = cur?.free ?? undefined
  const crumbs = cwd ? cwd.split('/') : []
  const crumbsRef = useRef<HTMLElement>(null)
  useEffect(() => { crumbsRef.current?.scrollTo({ left: 9999 }) }, [cwd])

  const del = async () => {
    setErr(null)
    for (const p of sel) {
      try { await api('POST', '/files/delete', { path: p, confirm: true }) }
      catch (e) { setErr(`${p}: ${e instanceof Error ? e.message : e}`); break }
      setSel((s) => { const n = new Set(s); n.delete(p); return n })
      setStats(({ [p]: _gone, ...rest }) => rest)
    }
    setAsk(false)
    load()
  }

  // Delete a whole day folder (#513): step one reads what is in it (the server refuses here while anything uses it), step two is the button after the summary.
  const askDay = async (name: string) => {
    setErr(null); setNote(null); setAsk(false); setDayBusy(true)
    try { setDayDel(await api<DaySummary>('GET', `/files/day-summary?path=${encodeURIComponent(name)}`)) }
    catch (e) { setDayDel(null); setErr(e instanceof Error ? e.message : String(e)) }
    finally { setDayBusy(false) }
  }
  const delDay = async () => {
    if (!dayDel) return
    setErr(null); setDayBusy(true)
    try {
      const r = await api<{ freed: number }>('POST', '/files/delete-day', { path: dayDel.name, confirm: true })
      setNote(tx('filemanager.day_deleted', { name: dayDel.name, size: size(r.freed) }))
    } catch (e) { setErr(e instanceof Error ? e.message : String(e)) }
    setDayDel(null); setDayBusy(false); load()
  }
  const removeEmpty = async () => {
    setErr(null); setNote(null); setDayBusy(true)
    try {
      const r = await api<{ removed: number }>('POST', '/files/remove-empty', { confirm: true })
      setNote(tx('filemanager.empty_removed', { count: r.removed }))
    } catch (e) { setErr(e instanceof Error ? e.message : String(e)) }
    setDayBusy(false); load()
  }

  const row = (f: Entry, inSearch = false) => {
    const st = stats[f.path]
    const s = okStat(f.path)
    const info = f.from?.info ?? f.stack?.info
    const protectedTop = inSearch
    return (
      <li key={f.path} className={`fm-row ${sel.has(f.path) ? 'sel' : ''} ${protectedTop ? 'nocheck' : ''} ${f.type === 'stacks' ? 'hero' : ''}`} data-type={f.type}>
        {protectedTop ? null : <label className="fm-check"><input type="checkbox" checked={sel.has(f.path)} onChange={() => toggle(f.path)} aria-label={tx('filemanager.select_name', { name: f.name })} /></label>}
        <div className="fm-main">
          <div className="fm-head">
            {f.type === 'stack' && thumbOk && <img className="fm-thumb" loading="lazy" alt="" src={`/api/stack/thumb/${f.path.replace(/^stacks\//, '')}`} />}
            {f.dir
              ? <button type="button" className="fm-open" onClick={() => go(f.path)}><svg className="fm-ico" viewBox="0 0 12 12" width="12" height="12" aria-hidden="true"><path d="M4 2l4.5 4L4 10" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" /></svg>{f.type === 'stacks' ? tx('filemanager.stacked_images') : f.name}</button>
              : <span className="fm-name">{f.name}</span>}
            {!['stack', 'recording', 'notes', 'file', 'image', 'fits', 'folder', 'day'].includes(f.type) && <span className="tag">{TYPE_LABEL[f.type] ?? f.type}</span>}
            {f.stack && <button type="button" className="tag ok linkish" onClick={() => go(parentOf(f.stack!.output))}>{tx('filemanager.stacked_show')}</button>}
            {f.type === 'stack' && info?.colour && <span className="tag fm-colour" title={`A colour stack: three planes (red, green, blue)${info.bayer ? tx('filemanager.made_from_a_bayer_mosaic', { bayer: info.bayer }) : ''}. The file is not white balanced; the picture here is, for display.`}>{tx('filemanager.colour')}</span>}
            {f.type === 'stack' && f.grade && f.grade !== 'good' && <span className={tx('filemanager.tag_warn_fm_grade_grade', { grade: f.grade })} title={f.reason}>{GRADE_WORD[f.grade]}</span>}
            {f.type === 'stack' && f.quality != null && <span className="muted fm-q" title={`Quality ${f.quality} of 100, against the other stacks of this folder${f.reason ? `: ${f.reason}` : ''}`}>{f.quality}</span>}
            {s?.mostly_dark && <span className="tag warn" title={tx('filemanager.dark_fraction_of_sampled_frames', { dark_fraction: Math.round(s.dark_fraction * 100) })}>{tx('filemanager.mostly_dark')}</span>}
            {s && !s.complete && <span className="tag warn" title={tx('filemanager.the_file_ends_early_the')}>{tx('filemanager.incomplete')}</span>}
          </div>
          <div className="muted fm-sub">
            {inSearch && <>{tx('filemanager.in')}{' '}{parentOf(f.path) || tx('filemanager.the_top')} · </>}{f.type === 'stacks' && <>{tx('filemanager.your_finished_stacks_by_day')}{' '}</>}{when(f.modified)}{f.modified ? ' · ' : ''}{f.dir && f.counted !== false ? `${plural(f.files, 'file')} · ` : ''}{f.capped ? tx('filemanager.at_least') : ''}{sizeOf(f)}{utcNote(f.name, f.path) ? ` · ${utcNote(f.name, f.path)}` : ''}
            {f.type === 'stack' && f.grade && f.grade !== 'good' && f.reason && <> · {f.reason}</>}
            {f.type === 'recording' && f.seeing && <span className="fm-seeing" title={tx('filemanager.the_mean_detail_of_the', { top_percent: f.seeing.top_percent, top_mean: f.seeing.top_mean.toPrecision(3), seeing: settingsWords(f.seeing) })}> · {seeingParts(f.seeing).join(' · ')}</span>}
            {f.type === 'stack' && info && <>{' '}{tx('filemanager.best_kept_of_frames_frames', { kept: info.kept, frames: info.frames })}{info.seconds ? tx('filemanager.stacked_in_seconds_s', { seconds: info.seconds.toFixed(0) }) : ''}{info.dark || info.flat ? ` · ${[info.dark && 'dark', info.flat && 'flat'].filter(Boolean).join(' + ')} applied` : tx('filemanager.no_dark_or_flat')}{(info.dark_note || info.flat_note) && <span className="fm-calnote"><br />{info.dark_note ? tx('filemanager.dark_dark_note', { dark_note: info.dark_note }) : tx('filemanager.dark_none')}<br />{info.flat_note ? tx('filemanager.flat_flat_note', { flat_note: info.flat_note }) : tx('filemanager.flat_none')}</span>}</>}
            {s && <>{' '}{tx('filemanager.width_height_depth_bit_frames', { width: s.width, height: s.height, depth: s.depth, frames_present: s.frames_present, frames: s.frames })}{s.fps ? tx('filemanager.fps_fps', { fps: s.fps.toFixed(1) }) : ''}{s.duration_s ? ` · ${s.duration_s.toFixed(1)} s` : ''}{' '}{tx('filemanager.brightness_mean_avg_min_mean', { mean_avg: Math.round(s.mean_avg * 100), mean_min: Math.round(s.mean_min * 100), mean_max: Math.round(s.mean_max * 100) })}</>}
            {st && 'error' in st && <> · {st.error}</>}
          </div>
          {f.from && <div className="muted fm-sub">{tx('filemanager.from')}{' '}{f.from.source_gone ? <span>{f.from.source.split('/').pop()}</span> : <button type="button" className="linklike" onClick={() => go(parentOf(f.from!.source))}>{f.from.source.split('/').pop()}</button>}</div>}
        </div>
        <div className="fm-actions">
          {cwd === '' && !inSearch && f.type === 'day' && /^\d{4}-\d\d-\d\d$/.test(f.name) && <button type="button" className="small danger" disabled={dayBusy} aria-label={tx('filemanager.delete_day_label', { name: f.name })} onClick={() => askDay(f.name)}>{tx('filemanager.delete_day')}</button>}
          {f.path.startsWith('stacks/') && f.files > 0 && !busy && <button type="button" className="small" onClick={() => { setRs(f); setErr(null) }}>{tx('filemanager.re_stack')}</button>}
          {f.type === 'recording' && <button type="button" className="small" onClick={() => check(f.path)}>{st ? tx('filemanager.re_check') : tx('filemanager.check')}</button>}
          {f.dir
            ? (f.counted !== false && f.files === 0 ? <span className="muted">{tx('filemanager.empty')}</span> : <a className="btn small" href={`/api/files/archive?path=${encodeURIComponent(f.path)}${devQ}`} download aria-label={tx('filemanager.download_name_as_one_tar', { name: f.name, size: sizeOf(f) })}>{f.counted === false ? tx('filemanager.download_all') : tx('filemanager.download_all_size', { size: size(f.size) })}</a>)
            : <a className="btn small" href={`/files/${f.path}${devParam}`} download>{tx('filemanager.download')}</a>}
        </div>
      </li>
    )
  }

  return (
    <Modal bare title={tx('filemanager.files_2')} className="fm-screen" onClose={onClose} initialFocus={closeRef} canEscape={(e) => !(e.target instanceof HTMLInputElement) && !document.querySelector('.fm-peek')}>
      <header className="fm-top">
        <h2>{tx('filemanager.files_2')}</h2>
        <div className="fm-summary muted">
          {slow && !data ? <span role="status" data-testid="files-busy">{tx('filemanager.drive_busy')}</span> : loading && !data ? tx('filemanager.loading') : screen === 'places' ? tx('fm.places_summary', { count: devices?.length ?? 0, free: fmBytes((devices ?? []).reduce((a, d) => a + (d.free ?? 0), 0)) }) : <>{cur?.label ?? ''}{free != null ? ` · ${tx('fm.free_plain', { free: fmBytes(free) })}` : ''}</>}
          {data?.totals_pending && <> · <span data-testid="files-sizes">{data.totals_paused ? tx('filemanager.sizes_wait_for_the_recording') : tx('filemanager.counting_folder_sizes')}</span></>}
          {behind >= 10 && <> · <span data-testid="files-age" role="status">{tx('filemanager.updated_ago', { seconds: behind })}</span></>}
          {dark.length > 0 && <> · <b className="warn-text">{tx('filemanager.length_mostly_dark', { length: dark.length })}</b></>}
          {cut.length > 0 && <> · <b className="warn-text">{tx('filemanager.length_incomplete', { length: cut.length })}</b></>}
        </div>
        <button ref={closeRef} type="button" className="fm-close" onClick={onClose} aria-label={tx('filemanager.close_files')}><svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path d="M3 3l10 10M13 3L3 13" stroke="currentColor" strokeWidth="2" strokeLinecap="round" /></svg></button>
      </header>
      {busy && <div className="fmx-recbar" role="status" data-testid="fm-recbar"><i /><b>{tx('fm.recording')}</b><span>{status?.capture.total != null ? tx('fm.recording_progress', { done: status.capture.done, total: status.capture.total }) : ''}{status?.capture.total != null ? ' · ' : ''}{tx('fm.recording_stop_main')}</span></div>}
      <JobLine job={shownJob ? tjob : null} st={shownJob} capture={captureDev} status={status} devices={devices} note={ejectNote} onOpenJob={() => setScreen('job')} />

      <nav className="fm-crumbs" aria-label={tx('filemanager.folder_path')} ref={crumbsRef}>
        {screen === 'browse' && cwd && <button type="button" className="fm-up" onClick={() => go(parentOf(cwd))} aria-label={tx('filemanager.up_one_folder')}><svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path d="M8 13V3M3.5 7.5L8 3l4.5 4.5" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" /></svg></button>}
        <button type="button" className="fm-crumb" aria-current={screen === 'places' ? 'page' : undefined} onClick={() => setScreen('places')}>{tx('fm.places')}</button>
        {screen === 'job' && <span className="fm-crumbwrap"><span aria-hidden="true">›</span><button type="button" className="fm-crumb" aria-current="page">{tjob ? tx(tjob.op === 'move' ? 'fm.crumb_move' : 'fm.crumb_copy', { to: tjob.to_label }) : tx('fm.crumb_job')}</button></span>}
        {screen === 'browse' && <span className="fm-crumbwrap"><span aria-hidden="true">›</span><button type="button" className="fm-crumb" aria-current={cwd === '' ? 'page' : undefined} onClick={() => go('')}>{cur?.label ?? tx('filemanager.captures')}</button></span>}
        {screen === 'browse' && crumbs.map((c, i) => {
          const p = crumbs.slice(0, i + 1).join('/')
          return <span key={p} className="fm-crumbwrap"><span aria-hidden="true">›</span><button type="button" className="fm-crumb" aria-current={i === crumbs.length - 1 ? 'page' : undefined} onClick={() => go(p)}>{c}</button></span>
        })}
      </nav>

      {screen === 'browse' && (
        <div className="fmx-show" role="group" aria-label={tx('fm.show_label')}>
          <span>{tx('fm.show_label')}</span>
          {(['all', 'recordings', 'stacks', 'cal'] as const).map((k) => <button type="button" key={k} aria-pressed={show === k} onClick={() => setShow(k)}>{tx(`fm.show_${k}`)}</button>)}
        </div>
      )}
      {screen === 'browse' && <>
      {/^\d{4}-\d\d-\d\d$/.test(cwd) && tagChips(entries).map((g) => (
        <div className="fm-chips" key={g.label} role="group" aria-label={tx('filemanager.filter_by_label', { label: g.label.toLowerCase() })}>
          <span className="muted">{g.label}</span>
          {g.values.map((v) => <button type="button" key={v} className="small" aria-pressed={q === v} onClick={() => setQ(q === v ? '' : v)}>{v}</button>)}
        </div>
      ))}
      {hours.length > 0 && !found && (
        <div className="fm-chips" role="group" aria-label={tx('filemanager.jump_to_an_hour')}>
          <span className="muted">{tx('filemanager.hour')}</span>
          {hours.map(([h, n]) => <button type="button" key={h} className="small" aria-pressed={hour === h} onClick={() => setHour(hour === h ? null : h)}>{serverTime(`${String(h).padStart(2, '0')}:00`)} · {n}</button>)}
        </div>
      )}
      <div className="fm-bar">
        <input type="search" className="fm-find" placeholder={tx('filemanager.filter_this_folder')} aria-label={tx('filemanager.filter_this_folder_by_name')} value={q} onChange={(e) => { setQ(e.target.value); setFound(null) }} />
        {q.trim().length >= 2 && <button type="button" disabled={searching} onClick={search}>{searching ? tx('filemanager.searching') : tx('filemanager.search_all_folders')}</button>}
        <label className="fm-sort">{tx('filemanager.sort')}{' '}<select value={sort} onChange={(e) => setSort(e.target.value as typeof sort)}>
          <option value="name">{tx('filemanager.name')}</option><option value="new">{tx('filemanager.newest_first')}</option><option value="big">{tx('filemanager.largest_first')}</option>
          {ranked && <><option value="quality">{tx('filemanager.quality')}</option><option value="bright">{tx('filemanager.brightness')}</option><option value="sharp">{tx('filemanager.sharpness')}</option></>}
        </select></label>
        {QUALITY_SORTS.includes(sort) && <button type="button" aria-pressed={bestFirst} onClick={() => setBestFirst(!bestFirst)}>{bestFirst ? tx('filemanager.best_first') : tx('filemanager.worst_first')}</button>}
        {poor.length > 0 && <button type="button" title={tx('filemanager.picks_every_stack_here_graded')} onClick={() => { setSel(new Set(poor.map((f) => f.path))); setAsk(false) }}>{tx('filemanager.select_the_poor_stacks_length', { length: poor.length })}</button>}
        {unmeasured.length > 0 && <span className="hint-text fm-measure" role="status">{measuring && measure
          ? tx('filemanager.measuring_the_stacks_done_done', { done: measure.done, queued: measure.queued + (measure.current ? 1 : 0) })
          : <>{plural(unmeasured.length, 'stack')}{' '}{tx('filemanager.here')}{' '}{unmeasured.length === 1 ? 'is' : 'are'}{' '}{tx('filemanager.not_measured_yet_so')}{' '}{unmeasured.length === 1 ? 'it' : 'they'}{' '}{tx('filemanager.cannot_be_ranked')}{' '}</>}
          {!measuring && <button type="button" className="small" disabled={busy} title={busy ? tx('filemanager.not_while_recording_or_writing') : tx('filemanager.asks_the_stacker_to_measure')} onClick={startMeasure}>{tx('filemanager.measure')}</button>}</span>}
        {burstRecs.length > 0 && <button type="button" className="fm-burstsbtn" aria-pressed={bursts} title={tx('filemanager.ranks_the_recordings_of_this')} onClick={() => setBursts(!bursts)}>{tx('filemanager.best_bursts')}</button>}
        {selectable.length > 0 && <button type="button" onClick={() => setSel(sel.size === selectable.length ? new Set() : new Set(selectable.map((f) => f.path)))}>{sel.size === selectable.length && sel.size > 0 ? tx('filemanager.select_none') : tx('filemanager.select_all')}</button>}
        {recs.length > 0 && <button type="button" disabled={checking || busy} onClick={checkAll}>{checking ? tx('filemanager.checking') : `Check ${plural(recs.length, 'recording')}`}</button>}
        {total > 1e9 && cwd !== '' && <div className="hint-text fm-big">{tx('filemanager.total_is_a_long_download', { total: size(total) })}</div>}
        {dark.length > 0 && <button type="button" onClick={() => setSel(new Set(dark.map((f) => f.path)))}>{tx('filemanager.select_dark_length', { length: dark.length })}</button>}
        {cwd !== '' && total > 0 && <a className="btn" href={`/api/files/archive?path=${encodeURIComponent(cwd)}${devQ}`} download>{tx('filemanager.download_this_folder_total', { total: size(total) })}</a>}
        {cwd !== '' && entries.some((e) => e.name === 'catalog.json') && <button type="button" disabled={busy} title={tx('filemanager.copies_the_darks_and_flats')} onClick={() => exportCal()}>{tx('filemanager.export_with_calibration')}</button>}
        {status?.downloads?.throttled && <div className="hint-text fm-slowed" role="status">{tx('filemanager.downloads_are_slowed_while_recording')}</div>}
        {note && <div className="hint-text" role="status">{note}</div>}
        {error && !gone && <div className="err" role="alert">{error}</div>}
      </div>
      </>}

      <div className="fm-body" style={{ ['--fm-tree-w' as string]: `${treeW}px` }}>
        <aside className="fm-side" aria-label={tx('fm.places')}>
          <PlacesColumn devices={devices ?? []} ejected={ejected} selectedId={screen === 'places' ? null : cur?.id ?? null} recording={busy} onOpen={(d) => openDevice(d)} />
          {screen === 'browse' && cur && <>
            <div className="fmx-lbl">{cur.label.toUpperCase()}</div>
            <Tree cwd={cwd} go={go} refreshKey={refreshKey} device={dq} rootName={cur.folder ?? 'skyctl'} />
          </>}
        </aside>
        <div
          className="fm-divider" role="separator" aria-orientation="vertical" aria-label={tx('filemanager.resize_the_folder_tree')} aria-valuemin={150} aria-valuemax={520} aria-valuenow={treeW} tabIndex={0}
          onPointerDown={(e) => { drag.current = { x: e.clientX, w: treeW }; e.currentTarget.setPointerCapture(e.pointerId) }}
          onPointerMove={(e) => { if (drag.current) setW(drag.current.w + e.clientX - drag.current.x) }}
          onPointerUp={() => { drag.current = null }}
          onPointerCancel={() => { drag.current = null }}
          onDoubleClick={() => setW(240)}
          onKeyDown={(e) => { if (e.key === 'ArrowLeft') { e.preventDefault(); e.stopPropagation(); setW(treeW - 20) } else if (e.key === 'ArrowRight') { e.preventDefault(); e.stopPropagation(); setW(treeW + 20) } else if (e.key === 'Home') { e.preventDefault(); setW(240) } }}
        />
        <div className="fm-list" ref={listRef}>
          {screen === 'places' && <Places devices={devices ?? []} ejected={ejected} recording={busy} onOpen={(d) => openDevice(d)} onUse={(d) => setCapFor(d)} onEject={(d) => setEjFor(d)} />}
          {screen === 'job' && (tjob
            ? <JobPage job={tjob} devices={devices} recording={busy} onBack={() => { if (jobActive(tjob)) setScreen('browse'); else { sessionStorage.setItem('rf-fm-job-seen', tjob.id); setSeen(tjob.id); setScreen('browse') } }} onChanged={() => { loadTjob(); loadDevices() }} onShow={(id, path) => { const d = devices?.find((x) => x.id === id); if (d) openDevice(d, path) }} onEject={(d) => setEjFor(d)} />
            : <div className="empty">{tx('fm.no_job')}</div>)}
          {screen === 'browse' && <>
          {found && (
            <>
              <div className="hint-text" role="status">{found.entries.length === 0 ? tx('filemanager.nothing_on_the_drive_has', { query: found.query }) : `${plural(found.entries.length, 'match')} for “${found.query}” in all folders${found.capped ? tx('filemanager.the_newest_are_shown') : ''}, newest first.`}{found.partial && <> <span data-testid="files-search-partial">{tx('filemanager.search_stopped_early')}</span></>}{found.stale && <> <span data-testid="files-search-age">{tx('filemanager.updated_ago', { seconds: Math.round(found.age_s ?? 0) })}</span></>} <button type="button" className="linklike" onClick={() => setFound(null)}>{tx('filemanager.back_to_this_folder')}</button></div>
              <ul className="fm" aria-label={tx('filemanager.search_results')}>{found.entries.map((f) => row(f, true))}</ul>
            </>
          )}
          {bursts && burstRecs.length > 0 && !found && (
            <section className="fm-bursts" aria-label={tx('filemanager.best_bursts')}>
              <h3>{tx('filemanager.best_bursts')}</h3>
              <p className="muted">{tx('filemanager.the_recordings_of_this_folder', { top_percent: scored[0]?.seeing?.top_percent ?? 25 })}</p>
              {unscored > 0 && (
                <p className="hint-text fm-measure" role="status">{job?.kind === 'seeing'
                  ? `Looking at the bursts${job.state ? tx('filemanager.value_done_queued_to_go', { value: Math.max(0, job.state.done + job.state.failed - job.base), queued: job.state.queued + (job.state.current ? 1 : 0) }) : ''}. The stacker does it between jobs.`
                  : <>{plural(unscored, 'burst')}{' '}{tx('filemanager.not_looked_at_yet')}{' '}<button type="button" className="small" disabled={busy || job != null} title={busy ? tx('filemanager.not_while_recording_or_writing') : tx('filemanager.asks_the_stacker_to_read')} onClick={() => startJob('seeing')}>{tx('filemanager.look_at')}{' '}{unscored === 1 ? 'it' : 'them'}</button></>}</p>
              )}
              {scored.length > 0 && (
                <ol className="fm-burstlist">
                  {scored.map((f, i) => {
                    const pick = picked.includes(f)
                    return (
                      <li key={f.path} className={pick ? 'pick' : ''} data-testid="burst">
                        <span className="fm-rank">{i + 1}</span>
                        <span className="fm-bname">{f.name}</span>
                        <b className="fm-bscore" title={tx('filemanager.mean_detail_of_the_best', { top_mean: f.seeing!.top_mean.toPrecision(3) })}>{f.seeing!.rel != null ? `${Math.round(f.seeing!.rel * 100)} %` : '–'}</b>
                        <span className="muted fm-bsub">{[pick ? tx('filemanager.to_stack') : null, ...seeingParts(f.seeing!).filter((p) => !p.startsWith('seeing ')), settingsWords(f.seeing!)].filter(Boolean).join(' · ')}</span>
                      </li>
                    )
                  })}
                </ol>
              )}
              {topGroup.length >= 2 && (
                <div className="fm-bestbar">
                  <label>{tx('filemanager.stack_the_best')}{' '}<input type="number" inputMode="numeric" min={2} max={topGroup.length} value={n} onChange={(e) => setBestN(Number(e.target.value) || 2)} aria-label={tx('filemanager.how_many_of_the_best')} />{' '}{tx('filemanager.of_length', { length: topGroup.length })}</label>
                  <button type="button" className="primary" disabled={busy || job != null} title={busy ? tx('filemanager.not_while_recording_or_writing') : tx('filemanager.the_stacker_ranks_the_frames')} onClick={() => startJob('combine')}>{job?.kind === 'combine' ? tx('filemanager.stacking') : tx('filemanager.stack_the_best_number', { number: n })}</button>
                  {scored.length > topGroup.length && <div className="hint-text">{tx('filemanager.only_bursts_taken_with_the', { length: topGroup.length, seeing: settingsWords(scored[0].seeing!) })}</div>}
                </div>
              )}
            </section>
          )}
          {cwd === '' && entries.length === 0 && !loading && !slow && <div className="empty">{tx('filemanager.nothing_captured_yet_record_something')}</div>}
          {cwd !== '' && entries.length === 0 && !loading && !error && !slow && <div className="empty">{tx('filemanager.this_folder_is_empty')}</div>}
          {q && shown.length === 0 && entries.length > 0 && <div className="empty">{tx('filemanager.nothing_in_this_folder_matches', { q })}</div>}
          {stacksShown.length > 0 && (
            <div className="fm-viewbar" role="group" aria-label={tx('filemanager.show_the_stacks_as')}>
              <button type="button" aria-pressed={grid} onClick={() => { setView('grid'); localStorage.setItem('rf-fm-view', 'grid') }}>{tx('filemanager.thumbnails')}</button>
              <button type="button" aria-pressed={!grid} onClick={() => { setView('list'); localStorage.setItem('rf-fm-view', 'list') }}>{tx('filemanager.list')}</button>
            </div>
          )}
          {!found && <ul className="fm">{(grid ? visible.filter((e) => e.type !== 'stack') : visible).map((f) => row(f))}</ul>}
          {grid && !found && (
            <ul className="fm-grid" aria-label={tx('filemanager.stacks')}>
              {visible.filter((e) => e.type === 'stack').map((f) => (
                <li key={f.path} className={sel.has(f.path) ? 'sel' : ''}>
                  <button type="button" className="fm-cell" aria-label={tx('filemanager.preview_name', { name: f.name })} onClick={() => setPeek(stacksShown.findIndex((x) => x.path === f.path))}>
                    <img loading="lazy" alt="" src={`/api/stack/thumb/${f.path.replace(/^stacks\//, '')}`} />
                    {f.quality != null && <span className={tx('filemanager.fm_cellq_grade', { grade: f.grade ?? '' })} title={f.reason || tx('filemanager.quality_quality_of_100', { quality: f.quality })}>{f.grade && f.grade !== 'good' ? `${GRADE_WORD[f.grade]} · ` : ''}{f.quality}</span>}
                    <span className="fm-cellname">{f.name.replace(/^stack_/, '').replace(/\.fits$/, '')}</span>
                  </button>
                  <label className="fm-cellcheck"><input type="checkbox" checked={sel.has(f.path)} onChange={() => toggle(f.path)} aria-label={tx('filemanager.select_name', { name: f.name })} /></label>
                </li>
              ))}
            </ul>
          )}
          {shown.length > limit && <button type="button" className="wide" onClick={() => setLimit(limit + 120)}>{tx('filemanager.show_value_more_length_not', { value: Math.min(120, shown.length - limit), length: shown.length - limit })}</button>}
          </>}
        </div>
      </div>

      {screen === 'browse' && peek != null && stacksShown[peek] && <Peek items={stacksShown} index={peek} setIndex={setPeek} />}

      {screen === 'browse' && <footer className="fm-foot">
        <ErrorLine error={err} />
        {rsMsg && <div className="hint-text" role="status">{rsMsg}</div>}
        {rs && (
          <div className="confirm" role="alertdialog" aria-label={tx('filemanager.confirm_re_stack')}>
            <p>{tx('filemanager.delete')}{' '}{rs.dir ? `the ${plural(rs.files, 'stack')} in ${rs.name}` : rs.name}{' '}{tx('filemanager.and_make')}{' '}{rs.dir || rs.files > 1 ? 'them' : 'it'}{' '}{tx('filemanager.again_from_the_recording_with')}</p>
            <div className="btnrow tight">
              <button type="button" className="grow" onClick={() => setRs(null)}>{tx('filemanager.keep')}</button>
              <button type="button" className="danger grow" onClick={async () => {
                try { const r = await api<{ queued: number }>('POST', '/stack/restack', { path: rs.path, confirm: true }); setRsMsg(`${plural(r.queued, 'stack')} will be made again by the stacker.`); load() }
                catch (e) { setErr(e instanceof Error ? e.message : String(e)) }
                setRs(null)
              }}>{tx('filemanager.re_stack')}</button>
            </div>
          </div>
        )}
        {cwd === '' && (data?.empty_days ?? 0) > 0 && !dayDel && <button type="button" className="wide" disabled={dayBusy || busy} title={tx('filemanager.remove_empty_hint')} onClick={removeEmpty}>{tx('filemanager.remove_empty', { count: data?.empty_days ?? 0 })}</button>}
        {dayDel && (
          <div className="confirm" role="alertdialog" aria-label={tx('filemanager.delete_day_confirm', { name: dayDel.name })}>
            <p className="fm-names">{dayDel.name}</p>
            <p>{tx('filemanager.delete_day_summary', { name: dayDel.name, count: dayDel.files, size: size(dayDel.size) })}</p>
            {dayDel.is_today && <p className="warn fm-today" data-testid="day-today">{tx('filemanager.delete_day_today_warn')}</p>}
            {dayDel.unstacked > 0 && <p className="warn" data-testid="day-unstacked">{tx('filemanager.delete_day_unstacked', { count: dayDel.unstacked })}</p>}
            {dayDel.masters > 0 && <p className="warn">{tx('filemanager.delete_day_masters', { count: dayDel.masters })}</p>}
            <div className="btnrow tight">
              <button type="button" className="grow" onClick={() => setDayDel(null)}>{tx('filemanager.keep')}</button>
              <button type="button" className="danger grow" disabled={dayBusy} onClick={delDay}>{tx(dayDel.is_today ? 'filemanager.delete_day_today_go' : 'filemanager.delete_day_go', { count: dayDel.files, size: size(dayDel.size) })}</button>
            </div>
          </div>
        )}
        {busy && sel.size === 0 && <div className="hint-text">{tx('filemanager.deleting_is_disabled_while_recording')}</div>}
        {sel.size > 0 && !ask && (
          <div className="fmx-sel" data-testid="fm-selection">
            <div className="fmx-line">{rich('fm.sel_summary', { selected: sel.size, size: fmBytes(selSize), count: selFiles })}</div>
            <div className="fmx-btns">
              <button type="button" className={busy ? 'fmx-dis' : 'primary'} disabled={busy || !cur} aria-describedby={busy ? 'fm-why-copy' : undefined} data-testid="fm-copy-to" onClick={() => setXfer('copy')}>{tx('fm.copy_to')}</button>
              <button type="button" className={busy ? 'fmx-dis' : ''} disabled={busy || !cur} aria-describedby={busy ? 'fm-why-copy' : undefined} data-testid="fm-move-to" onClick={() => setXfer('move')}>{tx('fm.move_to')}</button>
              {busy && <p className="fmx-why fmx-span" id="fm-why-copy">{tx('fm.not_while_recording')}</p>}
              <button type="button" disabled={dl} aria-busy={dl} aria-label={tx('filemanager.download_size_selsize_tar', { size: plural(sel.size, tx('filemanager.selected_item')), selSize: size(selSize) })} onClick={downloadSelection}>{dl ? tx('filemanager.preparing_the_download') : tx('fm.download_tar')}</button>
              <button type="button" className={busy || noDelete ? 'fmx-dis' : 'danger'} disabled={busy || noDelete} aria-describedby={busy || noDelete ? 'fm-why-del' : undefined} aria-label={tx('fm.delete_aria', { items: plural(sel.size, 'item'), size: size(selSize) })} onClick={() => setAsk(true)}>{tx('fm.delete_dots')}</button>
              {(busy || noDelete) && <p className="fmx-why fmx-span" id="fm-why-del">{busy ? tx('fm.download_delete_recording') : tx('fm.delete_not_here')}</p>}
            </div>
          </div>
        )}
        {ask && (
          <div className="confirm" role="alertdialog" aria-label={tx('filemanager.confirm_delete')}>
            <p className="fm-names">{selEntries.slice(0, 3).map((e) => e.name).join(', ')}{selEntries.length > 3 ? tx('filemanager.and_length_more', { length: selEntries.length - 3 }) : ''}</p>
            {selEntries.some((e) => e.type === 'recording' && !e.stack) && <p className="warn">{plural(selEntries.filter((e) => e.type === 'recording' && !e.stack).length, 'recording')} {selEntries.filter((e) => e.type === 'recording' && !e.stack).length === 1 ? 'has' : 'have'}{' '}{tx('filemanager.not_been_stacked_the_raw')}</p>}
            <p>{tx('filemanager.delete')}{' '}{plural(sel.size, 'item')}{selFiles > sel.size ? `, ${plural(selFiles, 'file')} in all,` : ''}{' '}{tx('filemanager.selsize_permanently', { selSize: size(selSize) })}{free != null ? tx('filemanager.that_frees_selsize_free_will', { selSize: size(selSize), free: size(free + selSize) }) : ''}</p>
            <div className="btnrow tight">
              <button type="button" className="grow" onClick={() => setAsk(false)}>{tx('filemanager.keep')}</button>
              <button type="button" className="danger grow" onClick={del}>{tx('filemanager.delete')}</button>
            </div>
          </div>
        )}
      </footer>}
      {xfer && cur && <TransferDialog ask={{ device: cur, paths: selEntries.map((e) => e.path), folders: selEntries.filter((e) => e.dir).length }} devices={devices ?? []} initialOp={xfer} onClose={() => setXfer(null)} onStarted={() => { setXfer(null); setSel(new Set()); setSeen(null); sessionStorage.removeItem('rf-fm-job-seen'); loadTjob(); setScreen('job'); loadDevices() }} />}
      {capFor && <CaptureSheet device={capFor} devices={devices ?? []} recording={busy} onClose={() => setCapFor(null)} onDone={(lib) => { setCapFor(null); loadDevices(); if (lib) { setSeen(null); sessionStorage.removeItem('rf-fm-job-seen'); setScreen('job') } }} />}
      {ejFor && <EjectDialog device={ejFor} recording={busy} onClose={() => setEjFor(null)} onDone={() => { rememberEjected(ejFor); setEjected(readEjected()); setEjectNote({ title: tx('fm.ejected_note_title', { name: ejFor.label }), sub: tx('fm.ejected_note_sub', { time: clock(Math.floor(Date.now() / 1000)) }) }); setEjFor(null); loadDevices(); setScreen('places') }} />}
    </Modal>
  )
}

/** Preview of a stack (a picture made for display, not the data) with the previous and next one in the folder. */
function Peek({ items, index, setIndex }: { items: Entry[]; index: number; setIndex: (i: number | null) => void }) {
  const f = items[index]
  const info = f.from?.info
  const ref = useRef<HTMLButtonElement>(null)
  useEffect(() => { ref.current?.focus() }, [])
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key === 'Escape') { e.stopPropagation(); setIndex(null) }
      else if (e.key === 'ArrowLeft') { e.preventDefault(); e.stopPropagation(); setIndex(Math.max(0, index - 1)) } // the viewer owns these keys: nothing behind it (the slew pad, issue #767) may see them
      else if (e.key === 'ArrowRight') { e.preventDefault(); e.stopPropagation(); setIndex(Math.min(items.length - 1, index + 1)) }
      else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') { e.preventDefault(); e.stopPropagation() }
    }
    document.addEventListener('keydown', key, true)
    return () => document.removeEventListener('keydown', key, true)
  }, [index, items.length, setIndex])
  return (
    <div className="fm-peek" role="dialog" aria-modal="true" aria-label={tx('filemanager.preview_of_name', { name: f.name })}>
      <header>
        <b>{f.name}</b>
        <span className="muted">{tx('filemanager.index_of_length', { index: index + 1, length: items.length })}{info ? tx('filemanager.best_kept_of_frames_frames_2', { kept: info.kept, frames: info.frames }) : ''}{f.quality != null ? ` · quality ${f.quality}${f.grade && f.grade !== 'good' ? `, ${GRADE_WORD[f.grade].toLowerCase()}: ${f.reason}` : ''}` : ''}</span>
        <button ref={ref} type="button" onClick={() => setIndex(null)} aria-label={tx('filemanager.close_preview')}><svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path d="M3 3l10 10M13 3L3 13" stroke="currentColor" strokeWidth="2" strokeLinecap="round" /></svg></button>
      </header>
      <img alt={tx('filemanager.preview_of_name_stretched_for', { name: f.name })} src={`/api/stack/thumb/${f.path.replace(/^stacks\//, '')}`} />
      <footer>
        <button type="button" disabled={index === 0} onClick={() => setIndex(index - 1)}>{tx('filemanager.previous')}</button>
        <a className="btn" href={`/files/${f.path}`} download>{tx('filemanager.download_size', { size: size(f.size) })}</a>
        <button type="button" disabled={index === items.length - 1} onClick={() => setIndex(index + 1)}>{tx('filemanager.next')}</button>
      </footer>
      <p className="muted fm-peekhint">{tx('filemanager.a_preview_stretched_for_display')}</p>
    </div>
  )
}
