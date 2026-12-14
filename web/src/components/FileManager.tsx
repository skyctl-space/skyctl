import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { api, Status } from '../api'
import { ErrorLine } from './ui'
import { Modal } from './Modal'
import { useStorage } from './Storage'

interface StackInfo { frames: number | null; kept: number | null; seconds: number | null; dark: boolean | null; flat: boolean | null; dark_note?: string | null; flat_note?: string | null; colour?: boolean; bayer?: string | null }
/** How good a burst was (ADR 0050): the stacker's own ranking of its frames, summarised. `rel` is `top_mean` over the median of the folder's bursts of the same exposure and gain. */
interface Seeing { version: number; frames: number; top_percent: number; top_mean: number; median: number; good_frames: number; jitter_px?: number; exposure_us?: number; gain?: number; rel?: number }
interface Entry {
  name: string; path: string; dir: boolean; type: string; size: number; files: number; capped: boolean; modified: number | null
  stack?: { output: string; info: StackInfo }; from?: { source: string; info: StackInfo }
  /** A stack's usefulness (ADR 0036): measured at all, and, when three or more stacks of its folder were made the same way, its grade against them. */
  seeing?: Seeing
  measured?: boolean; quality?: number; grade?: Grade; reason?: string; level_rel?: number; sharp_rel?: number
}
type Grade = 'good' | 'dim' | 'soft' | 'noisy' | 'patchy' | 'dark'
const GRADE_WORD: Record<Grade, string> = { good: 'Good', dim: 'Dim', soft: 'Soft', noisy: 'Noisy', patchy: 'Patchy', dark: 'Dark' }
/** The grades "Select the poor stacks" picks. A noisy stack is only marked: it may be a long exposure that is simply grainy. A patchy one is only marked too: its detail may be fine and only the light of its tiles differs. */
const POOR: Grade[] = ['dark', 'dim', 'soft']
type SortKey = 'name' | 'new' | 'big' | 'quality' | 'bright' | 'sharp'
const QUALITY_SORTS: SortKey[] = ['quality', 'bright', 'sharp']
/** The number a quality sort orders by (smaller = worse); a stack that cannot be compared yet has none and goes last. */
const rankValue = (e: Entry, key: SortKey): number | undefined => (key === 'quality' ? e.quality : key === 'bright' ? e.level_rel : e.sharp_rel)
/** The words for a burst's seeing: its place against the folder's typical burst, the wobble of the picture and how many frames were good. */
const seeingParts = (s: Seeing) => [
  s.rel != null ? `seeing ${Math.round(s.rel * 100)} % of this folder's typical burst` : 'not compared yet (fewer than 3 bursts of this exposure and gain)',
  s.jitter_px != null ? `wobble ${s.jitter_px.toFixed(1)} px` : null,
  `${s.good_frames} of ${s.frames} frames good`,
].filter(Boolean) as string[]
const settingsKey = (s: Seeing) => `${s.exposure_us ?? '?'}|${s.gain ?? '?'}`
const settingsWords = (s: Seeing) => `${s.exposure_us != null ? `${+(s.exposure_us / 1000).toFixed(2)} ms` : 'unknown exposure'}, gain ${s.gain ?? 'unknown'}`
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
  const groups: { label: string; values: string[] }[] = [{ label: 'Target', values: [] }, { label: 'Camera', values: [] }, { label: 'Setup', values: [] }]
  for (const e of entries) {
    if (!e.dir) continue
    const p = folderParts(e.name)
    if (!p) continue
    ;[p.target, p.camera, p.setup].forEach((v, i) => { if (v && !groups[i].values.includes(v)) groups[i].values.push(v) })
  }
  return groups.filter((g) => g.values.length > 1)
}

interface Listing { path: string; entries: Entry[] }
interface Stats {
  width: number; height: number; depth: number; frames: number; frames_present: number; complete: boolean
  fps: number | null; duration_s: number | null; mean_min: number; mean_avg: number; mean_max: number
  sampled: number; dark_fraction: number; mostly_dark: boolean
}
type StatsOrError = Stats | { error: string }

const TYPE_LABEL: Record<string, string> = {
  stacks: 'Stacked images', logs: 'Logs and debug', day: 'Day', hdr: 'HDR lanes', prominence: 'Prominence video', lane: 'Lane', folder: 'Folder',
  recording: 'SER', stack: 'Stack', fits: 'FITS', image: 'Picture', notes: 'Notes', file: 'File',
}
const size = (b: number) => (b > 1e12 ? `${(b / 1e12).toFixed(2)} TB` : b > 1e9 ? `${(b / 1e9).toFixed(2)} GB` : b > 1e6 ? `${(b / 1e6).toFixed(1)} MB` : b > 0 ? `${Math.max(1, Math.round(b / 1e3))} kB` : '0 kB')
/** The modified time in this device's own zone, with the zone named. */
const when = (s: number | null) => (s ? new Date(s * 1000).toLocaleString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit', timeZoneName: 'short' }) : '')
/** Names since ADR 0031 are in the Pi's local time and carry no marker. Older ones, "seq_051747Z.ser", are in UTC (05:17:47 UTC) in a folder of
 * the UTC date; they are never renamed, so they are explained, and the time is also given in this device's own zone when the day is known (from the
 * file's path, `2026-11-29/...` or `stacks/2026-11-29/...`). */
const utcNote = (name: string, path = ''): string => {
  const m = /_(\d\d)(\d\d)(\d\d)Z/.exec(name)
  if (!m) return ''
  const day = /(?:^|\/)(\d{4})-(\d\d)-(\d\d)(?:\/|$)/.exec(path)
  const local = day ? new Date(Date.UTC(+day[1], +day[2] - 1, +day[3], +m[1], +m[2], +m[3])).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit', timeZoneName: 'short' }) : ''
  return `${local ? `${local} your time · ` : ''}named in UTC: ${m[1]}:${m[2]}:${m[3]} UTC`
}
/** A folder that holds both old UTC names (`_160901Z`) and new local ones (`_100901`) cannot be ordered by its names: the time of day is not on one clock. */
const mixedClocks = (names: string[]) => names.some((n) => /_\d{6}Z/.test(n)) && names.some((n) => /_\d{6}(?![\dZ])/.test(n))
const parentOf = (p: string) => p.split('/').slice(0, -1).join('/')
const plural = (n: number, w: string) => `${n} ${w}${n === 1 ? '' : 's'}`

function useListing(path: string, refreshKey: unknown, enabled = true) {
  const [data, setData] = useState<Listing | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [loading, setLoading] = useState(true)
  const load = useCallback(() => {
    if (!enabled) { setLoading(false); return Promise.resolve() }
    setLoading(true)
    return api<Listing>('GET', `/files/list?path=${encodeURIComponent(path)}`)
      .then((d) => { setData(d); setError(null) })
      .catch((e) => { setData(null); setError(e instanceof Error ? e.message : String(e)) })
      .finally(() => setLoading(false))
  }, [path, enabled])
  useEffect(() => { load() }, [load, refreshKey])
  return { data, error, loading, load }
}

/** Record-tab entry point: a summary line and the button that opens the full-screen manager. */
export function FileManagerButton({ status, onOpen }: { status: Status | null; onOpen: () => void }) {
  const { data } = useListing('', status?.capture.last_file)
  const n = data?.entries.reduce((a, e) => a + e.files, 0) ?? 0
  const total = data?.entries.reduce((a, e) => a + e.size, 0) ?? 0
  return (
    <button type="button" className="wide" onClick={onOpen}>
      Files · {n ? `${plural(n, 'file')}, ${size(total)}` : 'nothing captured yet'}
    </button>
  )
}

/** Folder tree for wide screens: the drive's folders, opened on demand. */
function Tree({ cwd, go, refreshKey }: { cwd: string; go: (p: string) => void; refreshKey: unknown }) {
  return <nav className="fm-tree" aria-label="Folders"><TreeNode path="" name="Captures" cwd={cwd} go={go} depth={0} refreshKey={refreshKey} /></nav>
}
function TreeNode({ path, name, cwd, go, depth, refreshKey }: { path: string; name: string; cwd: string; go: (p: string) => void; depth: number; refreshKey: unknown }) {
  const onPath = cwd === path || cwd.startsWith(path ? path + '/' : '')
  const [open, setOpen] = useState(depth === 0)
  const expanded = open || onPath
  const { data } = useListing(path, refreshKey, expanded)
  const dirs = expanded && data && data.path === path ? data.entries.filter((e) => e.dir) : []
  // `stacks` first, `logs` last, days newest first
  dirs.sort((a, b) => rank(a) - rank(b) || (a.type === 'day' ? b.name.localeCompare(a.name) : a.name.localeCompare(b.name)))
  return (
    <div role="group" aria-label={name}>
      <div className={`fm-tnode ${cwd === path ? 'cur' : ''}`} style={{ paddingLeft: `${depth * 0.9}rem` }}>
        <button type="button" className="fm-tog" aria-label={`${expanded ? 'Collapse' : 'Expand'} ${name}`} aria-expanded={expanded} onClick={() => setOpen(!expanded)}><svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true" style={{ transform: expanded ? 'rotate(90deg)' : undefined }}><path d="M4 2l4.5 4L4 10" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" /></svg></button>
        <button type="button" className="fm-tname" aria-current={cwd === path ? 'page' : undefined} onClick={() => go(path)}>{name}</button>
      </div>
      {expanded && dirs.map((d) => <TreeNode key={d.path} path={d.path} name={d.name} cwd={cwd} go={go} depth={depth + 1} refreshKey={refreshKey} />)}
    </div>
  )
}
const rank = (e: Entry) => (e.type === 'stacks' ? 0 : e.type === 'logs' ? 2 : 1)

/** Full-screen file manager: a breadcrumb path and one folder at a time (a folder tree beside it on wide screens). */
export function FileManagerScreen({ status, onClose }: { status: Status | null; onClose: () => void }) {
  const busy = !!status && status.capture.state !== 'idle'
  const [bump, setBump] = useState(0) // raised after an export so the listing is read again
  const [cwd, setCwd] = useState(() => sessionStorage.getItem('rf-fm-cwd') ?? '')
  const refreshKey = `${status?.capture.last_file}|${busy}|${status?.after_burst?.stacked}|${bump}`
  const { data, error, loading, load } = useListing(cwd, refreshKey)
  const { data: storage } = useStorage()
  const [stats, setStats] = useState<Record<string, StatsOrError>>({})
  const [sel, setSel] = useState<Set<string>>(new Set())
  const [sort, setSort] = useState<SortKey>('name')
  const [bestFirst, setBestFirst] = useState(false) // the quality sorts start with the worst, because those are the ones to look at
  const [q, setQ] = useState('')
  const [hour, setHour] = useState<number | null>(null) // local hour of the day, to jump to in a folder with many items
  const [found, setFound] = useState<{ query: string; entries: Entry[]; capped: boolean } | null>(null) // the result of a search across all folders
  const [searching, setSearching] = useState(false)
  const [checking, setChecking] = useState(false)
  const [ask, setAsk] = useState(false)
  const [peek, setPeek] = useState<number | null>(null)
  const [limit, setLimit] = useState(120)
  const [view, setView] = useState<'grid' | 'list'>(() => (localStorage.getItem('rf-fm-view') === 'list' ? 'list' : 'grid'))
  const [rs, setRs] = useState<Entry | null>(null)
  const [rsMsg, setRsMsg] = useState<string | null>(null)
  const [err, setErr] = useState<string | null>(null)
  const [note, setNote] = useState<string | null>(null)
  const [dl, setDl] = useState(false)
  const saveAs = (href: string) => { const a = document.createElement('a'); a.href = href; a.download = ''; document.body.appendChild(a); a.click(); a.remove() }
  // The names of a big selection do not fit in a URL (HTTP/2 refuses about 16 KB), so the server checks them first and answers a short token, or the reason.
  const downloadSelection = async () => {
    setErr(null); setDl(true)
    try {
      if (cwd !== '' && selEntries.length === entries.length) { saveAs(`/api/files/archive?path=${encodeURIComponent(cwd)}`); return }
      const r = await api<{ token: string }>('POST', '/files/archive', { path: cwd, names: selEntries.map((e) => e.name) })
      saveAs(`/api/files/archive?token=${encodeURIComponent(r.token)}`)
    } catch (e) { setErr(e instanceof Error ? e.message : String(e)) } finally { setDl(false) }
  }
  const exportCal = async () => {
    setErr(null); setNote(null)
    try {
      const r = (await api('POST', '/catalog/export', { path: cwd })) as { copied: number; bytes: number; missing: string[] }
      setNote(r.copied > 0 ? `Copied ${r.copied} calibration ${r.copied === 1 ? 'file' : 'files'} (${size(r.bytes)}) into calibration/ here.` : 'The calibration files are already in this folder.')
      if (r.missing.length) setErr(`Not found in the library: ${r.missing.join(', ')}`)
      setBump((k) => k + 1)
    } catch (e) { setErr((e as Error).message) }
  }
  const [treeW, setTreeW] = useState(() => { const n = Number(localStorage.getItem('rf-fm-tree')); return n >= 150 && n <= 520 ? n : 240 })
  const setW = (n: number) => { const w = Math.max(150, Math.min(520, Math.round(n))); setTreeW(w); localStorage.setItem('rf-fm-tree', String(w)) }
  const drag = useRef<{ x: number; w: number } | null>(null)
  const closeRef = useRef<HTMLButtonElement>(null)
  const listRef = useRef<HTMLDivElement>(null)

  const go = (p: string) => { setHour(null); setFound(null); setLimit(120); setPeek(null); setCwd(p); setSel(new Set()); setAsk(false); setErr(null); setQ(''); sessionStorage.setItem('rf-fm-cwd', p); listRef.current?.scrollTo(0, 0) }


  // a remembered folder that no longer exists (deleted, other drive): say so, and go back to the top
  useEffect(() => { if (error && cwd) { setErr(`${cwd} is not on the drive any more: showing the top.`); setCwd(''); sessionStorage.removeItem('rf-fm-cwd') } }, [error, cwd])

  const entries = data?.entries ?? []
  const shown = useMemo(() => {
    const f = entries.filter((e) => (!q || e.name.toLowerCase().includes(q.toLowerCase())) && (hour == null || (e.modified != null && new Date(e.modified * 1000).getHours() === hour)))
    const dates = entries.filter((e) => e.dir).length > 0 && entries.filter((e) => e.dir).every((e) => /^\d{4}-\d\d-\d\d$/.test(e.name))
    const mixed = mixedClocks(entries.map((e) => e.name)) // old UTC names and new local ones side by side: by the file time, the same clock for both
    const byRank = (a: Entry, b: Entry) => {
      const [x, y] = [rankValue(a, sort), rankValue(b, sort)]
      if (x == null || y == null) return x == null && y == null ? a.name.localeCompare(b.name, undefined, { numeric: true }) : x == null ? 1 : -1 // not measured: last either way
      return (bestFirst ? y - x : x - y) || a.name.localeCompare(b.name, undefined, { numeric: true })
    }
    const by = (a: Entry, b: Entry) => (QUALITY_SORTS.includes(sort) ? byRank(a, b) : sort === 'big' ? b.size - a.size : sort === 'new' ? (b.modified ?? 0) - (a.modified ?? 0) : mixed && !a.dir && !b.dir ? (a.modified ?? 0) - (b.modified ?? 0) || a.name.localeCompare(b.name) : cwd === '' || (dates && a.dir && b.dir) ? b.name.localeCompare(a.name) : a.name.localeCompare(b.name, undefined, { numeric: true }))
    return f.sort((a, b) => (cwd === '' ? rank(a) - rank(b) : Number(b.dir) - Number(a.dir)) || by(a, b))
  }, [entries, q, sort, bestFirst, cwd, hour])

  const stacksShown = useMemo(() => shown.filter((e) => e.type === 'stack'), [shown])
  const grid = view === 'grid' && stacksShown.length > 0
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
    try { setFound(await api('GET', `/files/search?q=${encodeURIComponent(q.trim())}`)) } catch (e) { setErr((e as Error).message) }
    setSearching(false)
  }
  const check = async (p: string) => {
    try { const s = await api<Stats>('GET', `/files/stats?path=${encodeURIComponent(p)}`); setStats((x) => ({ ...x, [p]: s })) }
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
        if (r.measure.queued === 0 && !r.measure.current) { setMeasuring(false); setBump((k) => k + 1); setNote(r.measure.failed ? 'Measuring is over; some stacks could not be read.' : 'Measuring is over.') }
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
        setNote(`The stacker will stack the best ${picked.length} bursts together into ${r.output.split('/').pop()}. It appears under Stacked images when it is done.`)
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
          setNote(st.last_error && st.failed > 0 ? `The stacker could not finish: ${st.last_error}` : job.kind === 'seeing' ? 'The bursts have been looked at.' : 'The best bursts are stacked: see Stacked images.')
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
  const selectable = shown.filter((e) => cwd !== '' || !['stacks', 'logs', 'day'].includes(e.type))
  const selEntries = entries.filter((e) => sel.has(e.path))
  const selSize = selEntries.reduce((a, f) => a + f.size, 0)
  const selFiles = selEntries.reduce((a, f) => a + f.files, 0)
  const total = entries.reduce((a, f) => a + f.size, 0)
  const free = storage?.current.free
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

  const row = (f: Entry, inSearch = false) => {
    const st = stats[f.path]
    const s = okStat(f.path)
    const info = f.from?.info ?? f.stack?.info
    const protectedTop = inSearch || (cwd === '' && ['stacks', 'logs', 'day'].includes(f.type))
    return (
      <li key={f.path} className={`fm-row ${sel.has(f.path) ? 'sel' : ''} ${protectedTop ? 'nocheck' : ''} ${f.type === 'stacks' ? 'hero' : ''}`} data-type={f.type}>
        {protectedTop ? null : <label className="fm-check"><input type="checkbox" checked={sel.has(f.path)} onChange={() => toggle(f.path)} aria-label={`Select ${f.name}`} /></label>}
        <div className="fm-main">
          <div className="fm-head">
            {f.type === 'stack' && <img className="fm-thumb" loading="lazy" alt="" src={`/api/stack/thumb/${f.path.replace(/^stacks\//, '')}`} />}
            {f.dir
              ? <button type="button" className="fm-open" onClick={() => go(f.path)}><svg className="fm-ico" viewBox="0 0 12 12" width="12" height="12" aria-hidden="true"><path d="M4 2l4.5 4L4 10" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" /></svg>{f.type === 'stacks' ? 'Stacked images' : f.name}</button>
              : <span className="fm-name">{f.name}</span>}
            {!['stack', 'recording', 'notes', 'file', 'image', 'fits', 'folder', 'day'].includes(f.type) && <span className="tag">{TYPE_LABEL[f.type] ?? f.type}</span>}
            {f.stack && <button type="button" className="tag ok linkish" onClick={() => go(parentOf(f.stack!.output))}>Stacked, show</button>}
            {f.type === 'stack' && info?.colour && <span className="tag fm-colour" title={`A colour stack: three planes (red, green, blue)${info.bayer ? ` made from a ${info.bayer} mosaic` : ''}. The file is not white balanced; the picture here is, for display.`}>Colour</span>}
            {f.type === 'stack' && f.grade && f.grade !== 'good' && <span className={`tag warn fm-grade ${f.grade}`} title={f.reason}>{GRADE_WORD[f.grade]}</span>}
            {f.type === 'stack' && f.quality != null && <span className="muted fm-q" title={`Quality ${f.quality} of 100, against the other stacks of this folder${f.reason ? `: ${f.reason}` : ''}`}>{f.quality}</span>}
            {s?.mostly_dark && <span className="tag warn" title={`${Math.round(s.dark_fraction * 100)}% of sampled frames are dark`}>Mostly dark</span>}
            {s && !s.complete && <span className="tag warn" title="The file ends early: the recording was cut off">Incomplete</span>}
          </div>
          <div className="muted fm-sub">
            {inSearch && <>in {parentOf(f.path) || 'the top'} · </>}{f.type === 'stacks' && <>Your finished stacks, by day · </>}{when(f.modified)}{f.modified ? ' · ' : ''}{f.dir ? `${plural(f.files, 'file')} · ` : ''}{f.capped ? 'at least ' : ''}{size(f.size)}{utcNote(f.name, f.path) ? ` · ${utcNote(f.name, f.path)}` : ''}
            {f.type === 'stack' && f.grade && f.grade !== 'good' && f.reason && <> · {f.reason}</>}
            {f.type === 'recording' && f.seeing && <span className="fm-seeing" title={`The mean detail of the best ${f.seeing.top_percent} % of its frames: ${f.seeing.top_mean.toPrecision(3)}. ${settingsWords(f.seeing)}.`}> · {seeingParts(f.seeing).join(' · ')}</span>}
            {f.type === 'stack' && info && <> · best {info.kept} of {info.frames} frames{info.seconds ? ` · stacked in ${info.seconds.toFixed(0)} s` : ''}{info.dark || info.flat ? ` · ${[info.dark && 'dark', info.flat && 'flat'].filter(Boolean).join(' + ')} applied` : ' · no dark or flat'}{(info.dark_note || info.flat_note) && <span className="fm-calnote"><br />{info.dark_note ? `Dark: ${info.dark_note}` : 'Dark: none'}<br />{info.flat_note ? `Flat: ${info.flat_note}` : 'Flat: none'}</span>}</>}
            {s && <> · {s.width}×{s.height} · {s.depth}-bit · {s.frames_present}/{s.frames} frames{s.fps ? ` · ${s.fps.toFixed(1)} fps` : ''}{s.duration_s ? ` · ${s.duration_s.toFixed(1)} s` : ''} · brightness {Math.round(s.mean_avg * 100)}% (min {Math.round(s.mean_min * 100)}, max {Math.round(s.mean_max * 100)})</>}
            {st && 'error' in st && <> · {st.error}</>}
          </div>
          {f.from && <div className="muted fm-sub">From <button type="button" className="linklike" onClick={() => go(parentOf(f.from!.source))}>{f.from.source.split('/').pop()}</button></div>}
        </div>
        <div className="fm-actions">
          {f.path.startsWith('stacks/') && f.files > 0 && !busy && <button type="button" className="small" onClick={() => { setRs(f); setErr(null) }}>Re-stack</button>}
          {f.type === 'recording' && <button type="button" className="small" onClick={() => check(f.path)}>{st ? 'Re-check' : 'Check'}</button>}
          {f.dir
            ? (f.files === 0 ? <span className="muted">Empty</span> : <a className="btn small" href={`/api/files/archive?path=${encodeURIComponent(f.path)}`} download aria-label={`Download ${f.name} as one .tar file, ${size(f.size)}`}>Download all · {size(f.size)}</a>)
            : <a className="btn small" href={`/files/${f.path}`} download>Download</a>}
        </div>
      </li>
    )
  }

  return (
    <Modal bare title="Files" className="fm-screen" onClose={onClose} initialFocus={closeRef} canEscape={(e) => !(e.target instanceof HTMLInputElement) && !document.querySelector('.fm-peek')}>
      <header className="fm-top">
        <h2>Files</h2>
        <div className="fm-summary muted">
          {loading && !data ? 'Loading…' : <>{plural(entries.length, 'item')} · {size(total)}{free != null ? ` · ${size(free)} free on the drive` : ''}</>}
          {dark.length > 0 && <> · <b className="warn-text">{dark.length} mostly dark</b></>}
          {cut.length > 0 && <> · <b className="warn-text">{cut.length} incomplete</b></>}
        </div>
        <button ref={closeRef} type="button" className="fm-close" onClick={onClose} aria-label="Close Files"><svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path d="M3 3l10 10M13 3L3 13" stroke="currentColor" strokeWidth="2" strokeLinecap="round" /></svg></button>
      </header>

      <nav className="fm-crumbs" aria-label="Folder path" ref={crumbsRef}>
        {cwd && <button type="button" className="fm-up" onClick={() => go(parentOf(cwd))} aria-label="Up one folder"><svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path d="M8 13V3M3.5 7.5L8 3l4.5 4.5" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" /></svg></button>}
        <button type="button" className="fm-crumb" aria-current={cwd === '' ? 'page' : undefined} onClick={() => go('')}>Captures</button>
        {crumbs.map((c, i) => {
          const p = crumbs.slice(0, i + 1).join('/')
          return <span key={p} className="fm-crumbwrap"><span aria-hidden="true">›</span><button type="button" className="fm-crumb" aria-current={i === crumbs.length - 1 ? 'page' : undefined} onClick={() => go(p)}>{c}</button></span>
        })}
      </nav>

      {/^\d{4}-\d\d-\d\d$/.test(cwd) && tagChips(entries).map((g) => (
        <div className="fm-chips" key={g.label} role="group" aria-label={`Filter by ${g.label.toLowerCase()}`}>
          <span className="muted">{g.label}</span>
          {g.values.map((v) => <button type="button" key={v} className="small" aria-pressed={q === v} onClick={() => setQ(q === v ? '' : v)}>{v}</button>)}
        </div>
      ))}
      {hours.length > 0 && !found && (
        <div className="fm-chips" role="group" aria-label="Jump to an hour">
          <span className="muted">Hour</span>
          {hours.map(([h, n]) => <button type="button" key={h} className="small" aria-pressed={hour === h} onClick={() => setHour(hour === h ? null : h)}>{String(h).padStart(2, '0')}:00 · {n}</button>)}
        </div>
      )}
      <div className="fm-bar">
        <input type="search" className="fm-find" placeholder="Filter this folder" aria-label="Filter this folder by name" value={q} onChange={(e) => { setQ(e.target.value); setFound(null) }} />
        {q.trim().length >= 2 && <button type="button" disabled={searching} onClick={search}>{searching ? 'Searching…' : 'Search all folders'}</button>}
        <label className="fm-sort">Sort <select value={sort} onChange={(e) => setSort(e.target.value as typeof sort)}>
          <option value="name">Name</option><option value="new">Newest first</option><option value="big">Largest first</option>
          {ranked && <><option value="quality">Quality</option><option value="bright">Brightness</option><option value="sharp">Sharpness</option></>}
        </select></label>
        {QUALITY_SORTS.includes(sort) && <button type="button" aria-pressed={bestFirst} onClick={() => setBestFirst(!bestFirst)}>{bestFirst ? 'Best first' : 'Worst first'}</button>}
        {poor.length > 0 && <button type="button" title="Picks every stack here graded dark, dim or soft; the usual Delete button then asks before anything goes" onClick={() => { setSel(new Set(poor.map((f) => f.path))); setAsk(false) }}>Select the poor stacks ({poor.length})</button>}
        {unmeasured.length > 0 && <span className="hint-text fm-measure" role="status">{measuring && measure
          ? `Measuring the stacks: ${measure.done} done, ${measure.queued + (measure.current ? 1 : 0)} to go. The stacker does it between jobs.`
          : <>{plural(unmeasured.length, 'stack')} here {unmeasured.length === 1 ? 'is' : 'are'} not measured yet, so {unmeasured.length === 1 ? 'it' : 'they'} cannot be ranked. </>}
          {!measuring && <button type="button" className="small" disabled={busy} title={busy ? 'Not while recording or writing' : 'Asks the stacker to measure the old stacks of this folder, one at a time, when nothing is recording. The pictures are not changed.'} onClick={startMeasure}>Measure</button>}</span>}
        {burstRecs.length > 0 && <button type="button" className="fm-burstsbtn" aria-pressed={bursts} title="Ranks the recordings of this folder by how sharp their best frames were, and stacks the best ones together" onClick={() => setBursts(!bursts)}>Best bursts</button>}
        {selectable.length > 0 && <button type="button" onClick={() => setSel(sel.size === selectable.length ? new Set() : new Set(selectable.map((f) => f.path)))}>{sel.size === selectable.length && sel.size > 0 ? 'Select none' : 'Select all'}</button>}
        {recs.length > 0 && <button type="button" disabled={checking || busy} onClick={checkAll}>{checking ? 'Checking…' : `Check ${plural(recs.length, 'recording')}`}</button>}
        {total > 1e9 && cwd !== '' && <div className="hint-text fm-big">{size(total)} is a long download over Wi-Fi: keep this tab open until it finishes. The file is a .tar, which opens by double-click on a Mac or PC.</div>}
        {dark.length > 0 && <button type="button" onClick={() => setSel(new Set(dark.map((f) => f.path)))}>Select dark ({dark.length})</button>}
        {cwd !== '' && total > 0 && <a className="btn" href={`/api/files/archive?path=${encodeURIComponent(cwd)}`} download>Download this folder · {size(total)}</a>}
        {cwd !== '' && entries.some((e) => e.name === 'catalog.json') && <button type="button" disabled={busy} title="Copies the darks and flats this folder's catalog names into the folder, so it is complete when you copy it to another computer" onClick={() => exportCal()}>Export with calibration</button>}
        {note && <div className="hint-text" role="status">{note}</div>}
      </div>

      <div className="fm-body" style={{ ['--fm-tree-w' as string]: `${treeW}px` }}>
        <Tree cwd={cwd} go={go} refreshKey={refreshKey} />
        <div
          className="fm-divider" role="separator" aria-orientation="vertical" aria-label="Resize the folder tree" aria-valuemin={150} aria-valuemax={520} aria-valuenow={treeW} tabIndex={0}
          onPointerDown={(e) => { drag.current = { x: e.clientX, w: treeW }; e.currentTarget.setPointerCapture(e.pointerId) }}
          onPointerMove={(e) => { if (drag.current) setW(drag.current.w + e.clientX - drag.current.x) }}
          onPointerUp={() => { drag.current = null }}
          onPointerCancel={() => { drag.current = null }}
          onDoubleClick={() => setW(240)}
          onKeyDown={(e) => { if (e.key === 'ArrowLeft') { e.preventDefault(); setW(treeW - 20) } else if (e.key === 'ArrowRight') { e.preventDefault(); setW(treeW + 20) } else if (e.key === 'Home') { e.preventDefault(); setW(240) } }}
        />
        <div className="fm-list" ref={listRef}>
          {found && (
            <>
              <div className="hint-text" role="status">{found.entries.length === 0 ? `Nothing on the drive has “${found.query}” in its name.` : `${plural(found.entries.length, 'match')} for “${found.query}” in all folders${found.capped ? ' (the newest are shown)' : ''}, newest first.`} <button type="button" className="linklike" onClick={() => setFound(null)}>Back to this folder</button></div>
              <ul className="fm" aria-label="Search results">{found.entries.map((f) => row(f, true))}</ul>
            </>
          )}
          {bursts && burstRecs.length > 0 && !found && (
            <section className="fm-bursts" aria-label="Best bursts">
              <h3>Best bursts</h3>
              <p className="muted">The recordings of this folder, the best first. The score is how much detail the best {scored[0]?.seeing?.top_percent ?? 25} % of a burst's frames had, as the stacker measures it when it ranks the frames; 100 % is a typical burst of this folder taken with the same exposure and gain. Nothing is changed by looking.</p>
              {unscored > 0 && (
                <p className="hint-text fm-measure" role="status">{job?.kind === 'seeing'
                  ? `Looking at the bursts${job.state ? `: ${Math.max(0, job.state.done + job.state.failed - job.base)} done, ${job.state.queued + (job.state.current ? 1 : 0)} to go` : ''}. The stacker does it between jobs.`
                  : <>{plural(unscored, 'burst')} not looked at yet. <button type="button" className="small" disabled={busy || job != null} title={busy ? 'Not while recording or writing' : 'Asks the stacker to read each of them once, when nothing is recording. Nothing is stacked and no file changes.'} onClick={() => startJob('seeing')}>Look at {unscored === 1 ? 'it' : 'them'}</button></>}</p>
              )}
              {scored.length > 0 && (
                <ol className="fm-burstlist">
                  {scored.map((f, i) => {
                    const pick = picked.includes(f)
                    return (
                      <li key={f.path} className={pick ? 'pick' : ''} data-testid="burst">
                        <span className="fm-rank">{i + 1}</span>
                        <span className="fm-bname">{f.name}</span>
                        <b className="fm-bscore" title={`Mean detail of the best frames: ${f.seeing!.top_mean.toPrecision(3)}`}>{f.seeing!.rel != null ? `${Math.round(f.seeing!.rel * 100)} %` : '–'}</b>
                        <span className="muted fm-bsub">{[pick ? 'to stack' : null, ...seeingParts(f.seeing!).filter((p) => !p.startsWith('seeing ')), settingsWords(f.seeing!)].filter(Boolean).join(' · ')}</span>
                      </li>
                    )
                  })}
                </ol>
              )}
              {topGroup.length >= 2 && (
                <div className="fm-bestbar">
                  <label>Stack the best <input type="number" inputMode="numeric" min={2} max={topGroup.length} value={n} onChange={(e) => setBestN(Number(e.target.value) || 2)} aria-label="How many of the best bursts to stack" /> of {topGroup.length}</label>
                  <button type="button" className="primary" disabled={busy || job != null} title={busy ? 'Not while recording or writing' : 'The stacker ranks the frames of these bursts as one list and stacks the best part into one still. The recordings are not changed.'} onClick={() => startJob('combine')}>{job?.kind === 'combine' ? 'Stacking…' : `Stack the best ${n}`}</button>
                  {scored.length > topGroup.length && <div className="hint-text">Only bursts taken with the same exposure and gain stack together: these are the {topGroup.length} taken at {settingsWords(scored[0].seeing!)}.</div>}
                </div>
              )}
            </section>
          )}
          {cwd === '' && entries.length === 0 && !loading && <div className="empty">Nothing captured yet. Record something in the Record tab and it appears here.</div>}
          {cwd !== '' && entries.length === 0 && !loading && !error && <div className="empty">This folder is empty.</div>}
          {q && shown.length === 0 && entries.length > 0 && <div className="empty">Nothing in this folder matches “{q}”.</div>}
          {stacksShown.length > 0 && (
            <div className="fm-viewbar" role="group" aria-label="Show the stacks as">
              <button type="button" aria-pressed={grid} onClick={() => { setView('grid'); localStorage.setItem('rf-fm-view', 'grid') }}>Thumbnails</button>
              <button type="button" aria-pressed={!grid} onClick={() => { setView('list'); localStorage.setItem('rf-fm-view', 'list') }}>List</button>
            </div>
          )}
          {!found && <ul className="fm">{(grid ? visible.filter((e) => e.type !== 'stack') : visible).map((f) => row(f))}</ul>}
          {grid && !found && (
            <ul className="fm-grid" aria-label="Stacks">
              {visible.filter((e) => e.type === 'stack').map((f) => (
                <li key={f.path} className={sel.has(f.path) ? 'sel' : ''}>
                  <button type="button" className="fm-cell" aria-label={`Preview ${f.name}`} onClick={() => setPeek(stacksShown.findIndex((x) => x.path === f.path))}>
                    <img loading="lazy" alt="" src={`/api/stack/thumb/${f.path.replace(/^stacks\//, '')}`} />
                    {f.quality != null && <span className={`fm-cellq ${f.grade ?? ''}`} title={f.reason || `Quality ${f.quality} of 100`}>{f.grade && f.grade !== 'good' ? `${GRADE_WORD[f.grade]} · ` : ''}{f.quality}</span>}
                    <span className="fm-cellname">{f.name.replace(/^stack_/, '').replace(/\.fits$/, '')}</span>
                  </button>
                  <label className="fm-cellcheck"><input type="checkbox" checked={sel.has(f.path)} onChange={() => toggle(f.path)} aria-label={`Select ${f.name}`} /></label>
                </li>
              ))}
            </ul>
          )}
          {shown.length > limit && <button type="button" className="wide" onClick={() => setLimit(limit + 120)}>Show {Math.min(120, shown.length - limit)} more ({shown.length - limit} not shown)</button>}
        </div>
      </div>

      {peek != null && stacksShown[peek] && <Peek items={stacksShown} index={peek} setIndex={setPeek} />}

      <footer className="fm-foot">
        <ErrorLine error={err} />
        {rsMsg && <div className="hint-text" role="status">{rsMsg}</div>}
        {rs && (
          <div className="confirm" role="alertdialog" aria-label="Confirm re-stack">
            <p>Delete {rs.dir ? `the ${plural(rs.files, 'stack')} in ${rs.name}` : rs.name} and make {rs.dir || rs.files > 1 ? 'them' : 'it'} again from the recording with the current stacker settings?</p>
            <div className="btnrow tight">
              <button type="button" className="grow" onClick={() => setRs(null)}>Keep</button>
              <button type="button" className="danger grow" onClick={async () => {
                try { const r = await api<{ queued: number }>('POST', '/stack/restack', { path: rs.path, confirm: true }); setRsMsg(`${plural(r.queued, 'stack')} will be made again by the stacker.`); load() }
                catch (e) { setErr(e instanceof Error ? e.message : String(e)) }
                setRs(null)
              }}>Re-stack</button>
            </div>
          </div>
        )}
        {busy && <div className="hint-text">Deleting is disabled while recording or writing.</div>}
        {sel.size > 0 && !ask && <button type="button" className="wide" disabled={dl} aria-busy={dl} onClick={downloadSelection}>{dl ? 'Preparing the download…' : `Download ${plural(sel.size, 'selected item')} · ${size(selSize)} (.tar)`}</button>}
        {!ask ? (selectable.length === 0 ? null : <button type="button" className="danger wide" disabled={sel.size === 0 || busy} onClick={() => setAsk(true)}>
            {sel.size === 0 ? 'Select items to delete' : `Delete ${plural(sel.size, 'item')} (${size(selSize)})…`}
          </button>
        ) : (
          <div className="confirm" role="alertdialog" aria-label="Confirm delete">
            <p className="fm-names">{selEntries.slice(0, 3).map((e) => e.name).join(', ')}{selEntries.length > 3 ? ` and ${selEntries.length - 3} more` : ''}</p>
            {selEntries.some((e) => e.type === 'recording' && !e.stack) && <p className="warn">{plural(selEntries.filter((e) => e.type === 'recording' && !e.stack).length, 'recording')} {selEntries.filter((e) => e.type === 'recording' && !e.stack).length === 1 ? 'has' : 'have'} not been stacked: the raw data is gone for good.</p>}
            <p>Delete {plural(sel.size, 'item')}{selFiles > sel.size ? `, ${plural(selFiles, 'file')} in all,` : ''} ({size(selSize)}) permanently?{free != null ? ` That frees ${size(selSize)}: ${size(free + selSize)} will be free.` : ''}</p>
            <div className="btnrow tight">
              <button type="button" className="grow" onClick={() => setAsk(false)}>Keep</button>
              <button type="button" className="danger grow" onClick={del}>Delete</button>
            </div>
          </div>
        )}
      </footer>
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
      else if (e.key === 'ArrowLeft') setIndex(Math.max(0, index - 1))
      else if (e.key === 'ArrowRight') setIndex(Math.min(items.length - 1, index + 1))
    }
    document.addEventListener('keydown', key, true)
    return () => document.removeEventListener('keydown', key, true)
  }, [index, items.length, setIndex])
  return (
    <div className="fm-peek" role="dialog" aria-modal="true" aria-label={`Preview of ${f.name}`}>
      <header>
        <b>{f.name}</b>
        <span className="muted">{index + 1} of {items.length}{info ? ` · best ${info.kept} of ${info.frames} frames` : ''}{f.quality != null ? ` · quality ${f.quality}${f.grade && f.grade !== 'good' ? `, ${GRADE_WORD[f.grade].toLowerCase()}: ${f.reason}` : ''}` : ''}</span>
        <button ref={ref} type="button" onClick={() => setIndex(null)} aria-label="Close preview"><svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path d="M3 3l10 10M13 3L3 13" stroke="currentColor" strokeWidth="2" strokeLinecap="round" /></svg></button>
      </header>
      <img alt={`Preview of ${f.name}, stretched for display`} src={`/api/stack/thumb/${f.path.replace(/^stacks\//, '')}`} />
      <footer>
        <button type="button" disabled={index === 0} onClick={() => setIndex(index - 1)}>‹ Previous</button>
        <a className="btn" href={`/files/${f.path}`} download>Download · {size(f.size)}</a>
        <button type="button" disabled={index === items.length - 1} onClick={() => setIndex(index + 1)}>Next ›</button>
      </footer>
      <p className="muted fm-peekhint">A preview stretched for display; the FITS file has the data.</p>
    </div>
  )
}
