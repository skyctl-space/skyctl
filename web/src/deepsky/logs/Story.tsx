import { Fragment, useEffect, useState } from 'react'
import { t } from '../../i18n'
import { useBoxSrc } from '../../fleet/boxSrc'
import { ToneIcon } from '../../components/ui'
import { PanelMenu } from '../../shell/PanelFrame'
import { formatTime } from '../../timeofday'
import { copyText, leftOutText, maskSite, MASK, msOf, type Chapter, type Frame, type Row } from './data'
import { LaneIcon } from './icons'

/** The story (one sentence per event, in chapters) and the one event that is open (visual mockup 10-logs, slices L1 and L3). */
export const timeOf = (ms: number) => formatTime(new Date(ms), { hour: '2-digit', minute: '2-digit' })
const CHAPTERS: Record<Chapter, string> = { get setup() { return t('deepsky.logs.ch_setup') }, get night() { return t('deepsky.logs.ch_night') }, get morning() { return t('deepsky.logs.ch_morning') } }
const LANES: Record<Row['lane'], string> = {
  get run() { return t('deepsky.logs.f_run') }, get mount() { return t('deepsky.logs.f_mount') }, get guiding() { return t('deepsky.logs.f_guiding') },
  get camera() { return t('deepsky.logs.f_camera') }, get focus() { return t('deepsky.logs.lane_focus') }, get box() { return t('deepsky.logs.lane_box') },
}

export function Look() {
  return <span className="badge warn lg-look"><ToneIcon tone="warn" size={12} /><span className="badge-text">{t('deepsky.logs.look')}</span></span>
}

export function StoryList({ rows, selected, pick, names, newestFirst, open }: {
  rows: Row[]; selected: string | null; pick: (id: string) => void; names: boolean; newestFirst?: boolean
  /** what opens under the selected row (a phone has no second column) */
  open?: (r: Row) => React.ReactNode
}) {
  const list = newestFirst ? [...rows].reverse() : rows
  return (
    <ul className="ds-log lg-story" data-testid="ds-journal">
      {list.map((r, i) => (
        <Fragment key={r.id}>
          {!newestFirst && r.chapter !== list[i - 1]?.chapter && <li className="lg-chapter" role="presentation">{CHAPTERS[r.chapter]}</li>}
          <li data-event={r.ev?.event ?? 'frame_left_out'} data-severity={r.ev?.severity ?? 'warn'} data-lane={r.lane}>
            <button type="button" className="lg-row" data-testid="ds-log-row" aria-current={!open && r.id === selected ? 'true' : undefined} aria-expanded={open ? r.id === selected : undefined} onClick={() => pick(r.id)}>
              <span className="lg-time">{timeOf(r.ms)}</span>
              <span className={`lg-lane-icon${r.needs ? ' hot' : ''}`}><LaneIcon lane={r.lane} /></span>
              <span className="lg-words">{r.text}{names && r.ev && <code className="ds-key">{r.ev.event}</code>}</span>
              {r.needs && <Look />}
            </button>
            {open && r.id === selected && open(r)}
          </li>
        </Fragment>
      ))}
    </ul>
  )
}

/** A small picture of one saved frame; the box may not have made it yet, so it is asked again a few times. */
function Thumb({ runId, n, label }: { runId: string; n: number; label: string }) {
  const [tries, setTries] = useState(0)
  const [lost, setLost] = useState(false)
  const [wait, setWait] = useState<number | null>(null)
  useEffect(() => {
    if (wait === null) return
    const id = window.setTimeout(() => { setTries(wait); setWait(null) }, 2000)
    return () => window.clearTimeout(id)
  }, [wait])
  // on a managed computer the picture is fetched from THAT computer with its key (ADR 0093); '' while it is on its way
  const src = useBoxSrc(`/api/run/${encodeURIComponent(runId)}/frames/${n}/thumb.jpg?try=${tries}`)
  if (lost) return null
  return (
    <figure className="lg-thumb">
      <span className="lg-pic">{src ? <img data-testid="logs-thumb" src={src} alt={label} onError={() => (tries < 5 ? setWait(tries + 1) : setLost(true))} /> : null}</span>
      <figcaption>{label}</figcaption>
    </figure>
  )
}

/** The frame an event is about: its own (a left-out frame), else the one taken within five minutes of it. */
export function frameNear(r: Row, frames: Frame[]): Frame | null {
  if (r.frame) return r.frame
  if (r.lane === 'mount' || r.lane === 'box') return null
  let best: Frame | null = null
  for (const f of frames) {
    const d = Math.abs(msOf(f.t) - r.ms)
    if (d <= 5 * 60_000 && (!best || d < Math.abs(msOf(best.t) - r.ms))) best = f
  }
  return best
}

export function EventCard({ row, runId, frames, names, setNames, around, setAround, head, analyse }: {
  row: Row; runId: string | null; frames: Frame[]; names: boolean; setNames: (v: boolean) => void
  around?: boolean; setAround?: (v: boolean) => void; head?: boolean
  /** a Guiding event opens the guide analysis on the stretch it belongs to (not on a phone: its reduced view comes later) */
  analyse?: (ms: number) => void
}) {
  const [site, setSite] = useState(false)
  const [copied, setCopied] = useState<'yes' | 'no' | null>(null)
  useEffect(() => setCopied(null), [row.id])
  const e = row.ev
  const f = runId ? frameNear(row, frames) : null
  const before = f ? frames.filter((x) => x.n < f.n && !x.left_out && x.filter === f.filter).pop() : undefined
  const after = f ? frames.find((x) => x.n > f.n) : undefined
  const raw = e?.detail ? JSON.stringify(maskSite(e.detail, site), null, 2) : null
  const line = e ? `${e.t} ${e.severity} ${e.event} (${row.text})${raw ? `\n${raw}` : ''}` : `${new Date(row.ms).toISOString()} ${row.text}`
  const items = [
    { id: 'copy', label: t('deepsky.logs.copy'), go: () => { void copyText(line).then((ok) => setCopied(ok ? 'yes' : 'no')) } },
    ...(names && raw && (raw.includes(MASK) || site) ? [{ id: 'site', label: site ? t('deepsky.logs.hide_site') : t('deepsky.logs.show_site'), go: () => setSite(!site) }] : []),
  ]
  const title = `${timeOf(row.ms)} · ${row.frame ? t('deepsky.logs.frame_left_out', { n: row.frame.n }) : LANES[row.lane]}`
  return (
    <div className="lg-event" data-testid="logs-event">
      {head && <header className="lg-head"><h3>{title}</h3><span className="lg-tools">{row.needs && <Look />}<PanelMenu title={title} items={items} /></span></header>}
      <div className="lg-body" data-scrolls="">
        {f && runId && (
          <div className="lg-pics">
            <Thumb key={f.n} runId={runId} n={f.n} label={t('deepsky.logs.frame', { n: f.n })} />
            {before && <Thumb key={before.n} runId={runId} n={before.n} label={t('deepsky.logs.frame_before', { n: before.n })} />}
          </div>
        )}
        <p className="lg-says">{row.frame ? leftOutText(frames, row.frame) : row.text}</p>
        {row.frame && (
          <p className="lg-did">{after ? t('deepsky.logs.did_left_out_next', { n: after.n }) : t('deepsky.logs.did_left_out')}</p>
        )}
        {setAround && (
          <div className="btnrow">
            {f && <button type="button" data-testid="logs-review" onClick={() => { window.location.hash = '#/review' }}>{t('deepsky.logs.show_review')}</button>}
            {analyse && row.lane === 'guiding' && <button type="button" data-testid="logs-analyse" onClick={() => analyse(row.ms)}>{t('deepsky.ga_log.open_event')}</button>}
            <button type="button" className="quiet" aria-pressed={around} onClick={() => setAround(!around)}>{around ? t('deepsky.logs.whole_night') : t('deepsky.logs.around')}</button>
          </div>
        )}
        {!head && <div className="btnrow"><button type="button" data-testid="ds-log-copy" onClick={items[0].go}>{t('deepsky.logs.copy')}</button></div>}
        {copied && <p className="hint-text" role="status">{t(copied === 'yes' ? 'deepsky.logs.copied' : 'deepsky.logs.copy_failed')}</p>}
        <label className="lg-switch"><input type="checkbox" data-testid="logs-names" checked={names} onChange={(x) => setNames(x.target.checked)} />{t('deepsky.logs.names')}</label>
        {names && e && (
          <div className="ds-log-open" data-testid="ds-log-open">
            <code className="ds-key">{e.event}</code>
            {raw && <pre>{raw}</pre>}
            {!head && raw && (raw.includes(MASK) || site) ? <button type="button" className="quiet" aria-pressed={site} onClick={() => setSite(!site)}>{site ? t('deepsky.logs.hide_site') : t('deepsky.logs.show_site')}</button> : null}
          </div>
        )}
      </div>
    </div>
  )
}
