import { useEffect, useState, useSyncExternalStore } from 'react'
import { api } from '../../api'
import { FileManagerScreen } from '../../components/FileManager'
import { gb, StorageSettings, useStorage } from '../../components/Storage'
import { ErrorLine } from '../../components/ui'
import { t } from '../../i18n'
import type { PanelCtx, PanelSpec } from '../../shell/types'
import { formatTime } from '../../timeofday'
import { openSettings } from '../../boxsettings/route'

/** Library, Viewer and Storage on the routes the box already has: nothing here changes a file except through the solar screen's file manager. */
interface Entry { name: string; path: string; dir: boolean; type: string; size: number; files: number; modified: number | null }
interface Stats { width: number; height: number; depth: number; frames: number; frames_present: number; complete: boolean; fps: number | null; duration_s: number | null; mean_avg: number }

// the frame picked in the Library is what the Viewer shows (a store, so the two panels never import each other's state)
let picked: Entry | null = null
const listeners = new Set<() => void>()
const pick = (e: Entry) => { picked = e; listeners.forEach((f) => f()) }
const usePicked = () => useSyncExternalStore((f) => { listeners.add(f); return () => { listeners.delete(f) } }, () => picked)

const size = (b: number) => (b >= 1e9 ? gb(b) : b >= 1e6 ? t('deepsky.review.mb', { value: (b / 1e6).toFixed(1) }) : t('deepsky.review.kb', { value: Math.max(b > 0 ? 1 : 0, Math.round(b / 1e3)) }))
const parent = (p: string) => p.split('/').slice(0, -1).join('/')

/** The drive line (cohesion design 10-review): where the recordings go and what is free, with a link to Settings > Storage. Storage's own card is out of the default Review (a strip needs a live summary). */
function DriveLine({ phone }: { phone: boolean }) {
  const { data } = useStorage()
  const cur = data?.current
  return (
    <p className="hint-text" data-testid="ds-drive-line">
      {cur ? (cur.available ? t('deepsky.review.free_on', { label: cur.label, free: gb(cur.free) }) : t('deepsky.review.unavailable', { label: cur.label })) : null}
      {!phone && <>{cur ? ' ' : ''}<button type="button" className="linklike" data-testid="ds-drive-settings" onClick={() => openSettings('storage')}>{t('deepsky.review.storage_settings')}</button></>}
    </p>
  )
}

function Library({ c }: { c: PanelCtx }) {
  const [cwd, setCwd] = useState('')
  const [q, setQ] = useState('')
  const [found, setFound] = useState<Entry[] | null>(null)
  const [entries, setEntries] = useState<Entry[] | null>(null)
  const [err, setErr] = useState<string | null>(null)
  const [manage, setManage] = useState(false)
  const sel = usePicked()
  // read again when a recording ends or the file manager closes
  const changed = `${c.status?.capture.last_file}|${c.status?.capture.state}|${manage}`
  useEffect(() => {
    let alive = true
    api<{ entries: Entry[] }>('GET', `/files/list?path=${encodeURIComponent(cwd)}`)
      .then((d) => { if (alive) { setEntries(d.entries); setErr(null) } })
      .catch((e: Error) => { if (alive) { setEntries([]); setErr(e.message) } })
    return () => { alive = false }
  }, [cwd, changed])
  const search = () => api<{ entries: Entry[] }>('GET', `/files/search?q=${encodeURIComponent(q.trim())}`).then((d) => { setFound(d.entries); setErr(null) }).catch((e: Error) => setErr(e.message))
  const shown = found ?? [...(entries ?? [])].sort((a, b) => Number(b.dir) - Number(a.dir) || (b.modified ?? 0) - (a.modified ?? 0))
  const go = (p: string) => { setFound(null); setQ(''); setCwd(p) }
  return (
    <>
      <form className="ds-row" onSubmit={(e) => { e.preventDefault(); if (q.trim()) void search(); else setFound(null) }}>
        <input type="search" aria-label={t('deepsky.review.search')} placeholder={t('deepsky.review.search')} value={q} onChange={(e) => { setQ(e.target.value); if (!e.target.value) setFound(null) }} />
        <button type="submit">{t('deepsky.review.find')}</button>
      </form>
      <div className="ds-row">
        <button type="button" disabled={!cwd && !found} onClick={() => go(found ? cwd : parent(cwd))}>{t('deepsky.review.up')}</button>
        <span className="ds-path">{found ? t('deepsky.review.results') : cwd || t('deepsky.review.top')}</span>
        {!c.phone && <button type="button" onClick={() => setManage(true)}>{t('deepsky.review.manage')}</button>}
      </div>
      <ErrorLine error={err} />
      {entries && shown.length === 0 && <p className="hint-text">{t('deepsky.review.nothing')}</p>}
      <ul className="ds-files">
        {shown.slice(0, 200).map((e) => (
          <li key={e.path}>
            <button type="button" aria-current={sel?.path === e.path ? 'true' : undefined} onClick={() => (e.dir ? go(e.path) : pick(e))}>
              <b>{e.dir ? `${e.name}/` : e.name}</b>
              <span>{e.dir ? t('deepsky.review.files', { count: e.files }) : found ? parent(e.path) || t('deepsky.review.top') : e.modified ? formatTime(new Date(e.modified * 1000), { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' }) : ''} · {size(e.size)}</span>
            </button>
          </li>
        ))}
      </ul>
      {shown.length > 200 && <p className="hint-text">{t('deepsky.review.more', { count: shown.length - 200 })}</p>}
      <DriveLine phone={!!c.phone} />
      {manage && <FileManagerScreen status={c.status} onClose={() => setManage(false)} />}
    </>
  )
}

function Viewer() {
  const f = usePicked()
  const [stats, setStats] = useState<Stats | null>(null)
  const [err, setErr] = useState<string | null>(null)
  const recording = f?.type === 'recording'
  useEffect(() => {
    setStats(null); setErr(null)
    if (!f || !recording) return
    let alive = true
    api<Stats>('GET', `/files/stats?path=${encodeURIComponent(f.path)}`).then((s) => { if (alive) setStats(s) }).catch((e: Error) => { if (alive) setErr(e.message) })
    return () => { alive = false }
  }, [f?.path]) // eslint-disable-line react-hooks/exhaustive-deps
  if (!f) return <p data-why="">{t('deepsky.review.pick')}</p>
  const picture = f.type === 'stack' ? `/api/stack/thumb/${f.path.replace(/^stacks\//, '')}` : f.type === 'image' ? `/files/${f.path}` : null
  return (
    <>
      <div className="lv-chips" data-testid="ds-viewer-chips">
        <span className="lv-chip"><b>{f.name}</b></span>
        <span className="lv-chip">{size(f.size)}</span>
        {stats && <span className="lv-chip">{t('deepsky.review.frame_size', { width: stats.width, height: stats.height, depth: stats.depth })}</span>}
        <a className="btn lv-chip" href={`/files/${f.path}`} download>{t('deepsky.review.download')}</a>
      </div>
      {picture && <img className="ds-stored" src={picture} alt={f.name} />}
      {stats && (
        <dl className="ds-facts">
          <dt>{t('deepsky.review.frame')}</dt><dd>{t('deepsky.review.frame_size', { width: stats.width, height: stats.height, depth: stats.depth })}</dd>
          <dt>{t('deepsky.review.frames')}</dt><dd>{stats.complete ? stats.frames_present : t('deepsky.review.incomplete', { present: stats.frames_present, frames: stats.frames })}</dd>
          {stats.duration_s != null && <><dt>{t('deepsky.review.duration')}</dt><dd>{t('deepsky.review.seconds', { value: stats.duration_s.toFixed(1) })}</dd></>}
          <dt>{t('deepsky.review.brightness')}</dt><dd>{`${Math.round(stats.mean_avg * 100)} %`}</dd>
        </dl>
      )}
      <ErrorLine error={err} />
    </>
  )
}

function Storage({ c }: { c: PanelCtx }) {
  const { data } = useStorage()
  if (!c.phone) return <><p><button type="button" className="linklike" data-testid="ds-storage-settings" onClick={() => openSettings('storage')}>{t('deepsky.review.storage_settings')}</button></p><StorageSettings status={c.status} deepSky /></>
  const cur = data?.current
  return cur ? <p>{cur.available ? t('deepsky.review.free_on', { label: cur.label, free: gb(cur.free) }) : t('deepsky.review.unavailable', { label: cur.label })}</p> : null
}

export const library: Partial<PanelSpec> = {
  data: { status: ['capture.state', 'capture.last_file'] },
  actions: [
    { id: 'list', route: 'GET /api/files/list', tag: 'read', confirm: 'none' },
    { id: 'search', route: 'GET /api/files/search', tag: 'read', confirm: 'none' },
    { id: 'delete', route: 'POST /api/files/delete', tag: 'destructive', confirm: 'inline' },
  ],
  render: (c) => <Library c={c} />,
}

export const viewer: Partial<PanelSpec> = {
  actions: [{ id: 'stats', route: 'GET /api/files/stats', tag: 'read', confirm: 'none' }],
  render: () => <Viewer />,
}

export const storage: Partial<PanelSpec> = {
  data: { status: ['capture.state', 'camera.*'] },
  actions: [
    { id: 'set', route: 'PUT /api/storage', tag: 'session', confirm: 'none' },
    { id: 'eject', route: 'POST /api/storage/eject', tag: 'session', confirm: 'none' },
    { id: 'reserve', route: 'PUT /api/storage/reserve', tag: 'settings', confirm: 'none' },
  ],
  render: (c) => <Storage c={c} />,
}
