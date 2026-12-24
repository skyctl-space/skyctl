import { useState } from 'react'
import { api, Status } from '../api'
import { useAction, ErrorLine, Segmented } from './ui'
import { useSetting } from '../settings'
import { defaultDarkFrames, rawFrameBytes, takeSeconds } from '../calframes'
import { durationText, listText, wordText } from '../calline'
import { APPLIED, LaneList, LaneRow, lacksDark, laneName, msText } from '../laneDarks'
import { fmtNumber, t } from '../i18n'

/** The shape of a row's state, as the step boxes draw it: check, triangle, ring, dash, open arc. */
function RowMark({ state }: { state: 'ok' | 'warn' | 'todo' | 'skipped' | 'now' }) {
  const p = { viewBox: '0 0 16 16', width: 16, height: 16, 'aria-hidden': true, focusable: false, className: `lane-mark ${state}` } as const
  if (state === 'ok') return <svg {...p}><circle cx="8" cy="8" r="7" fill="currentColor" /><path d="M4.6 8.2l2.4 2.4 4.4-5" fill="none" stroke="var(--mark-ink, #0e0c0b)" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round" /></svg>
  if (state === 'warn') return <svg {...p}><path d="M8 1.5L15 14H1z" fill="currentColor" /><path d="M8 6v4M8 11.6v.4" stroke="var(--mark-ink, #0e0c0b)" strokeWidth="1.8" strokeLinecap="round" /></svg>
  if (state === 'now') return <svg {...p}><path d="M8 2a6 6 0 1 1-6 6" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" /></svg>
  if (state === 'skipped') return <svg {...p}><path d="M3 8h10" stroke="currentColor" strokeWidth="2" strokeLinecap="round" /></svg>
  return <svg {...p}><circle cx="8" cy="8" r="6" fill="none" stroke="currentColor" strokeWidth="1.8" strokeDasharray="3 2.4" /></svg>
}

const onlyExposure = (differs: string[]) => differs.every((d) => d === 'exposure' || d === 'temperature')

const gainOf = (g: number | null) => (g == null ? '?' : fmtNumber(Math.round(g)))

/** Why a lane is where it is: one sentence. */
function whyText(r: LaneRow, temp: number | null): string {
  const d = r.dark
  if (d.match === 'short') return t('lanedarks.why_short', { used: msText(d.exposure_us ?? 0), wanted: msText(r.exposure_us) })
  if (APPLIED.includes(d.match)) {
    const date = d.written_utc?.slice(0, 10) ?? ''
    return d.temp_c != null && temp != null ? t('lanedarks.why_ready_temp', { date, then: fmtNumber(Math.round(d.temp_c)), now: fmtNumber(Math.round(temp)) }) : t('lanedarks.why_ready', { date })
  }
  if (d.match === 'skipped') return t('calline.skip_dark')
  // a master that differs only in its exposure (and temperature) is not one of this exposure: there is simply none
  if (d.match === 'nearest' && onlyExposure(d.differs)) return t('lanedarks.why_none')
  if (d.match === 'nearest' || d.match === 'pin_not_fitting') return t('lanedarks.why_differs', { list: listText(d.differs.map(wordText)) })
  if (d.match === 'pin_missing') return t('lanedarks.why_missing_chosen')
  return t('lanedarks.why_none')
}

/** The exposures of the recording, one row each: what its stacks get. */
export function LaneRows({ list }: { list: LaneList }) {
  // the gain is said only when the lanes do not share it
  const gains = new Set(list.rows.map((r) => r.gain))
  return (
    <ul className="lane-darks" aria-label={t('lanedarks.list_label')} data-testid="lane-darks">
      {list.rows.map((r) => {
        const ok = APPLIED.includes(r.dark.match)
        const state = ok ? 'ok' : r.dark.match === 'skipped' ? 'skipped' : r.dark.match === 'none' || (r.dark.match === 'nearest' && onlyExposure(r.dark.differs)) ? 'todo' : 'warn'
        return (
          <li key={`${r.name ?? ''}|${r.exposure_us}|${r.gain}`} data-state={state}>
            <RowMark state={state} />
            <span className="lane-name">{laneName(r.name)}</span>
            <span className="lane-val">{gains.size > 1 ? t('lanedarks.value_gain', { exposure: msText(r.exposure_us), gain: gainOf(r.gain) }) : msText(r.exposure_us)}</span>
            <span className={`lane-why${ok || r.dark.match === 'skipped' ? '' : ' warn'}`}>{whyText(r, list.temp)}</span>
          </li>
        )
      })}
    </ul>
  )
}

/** The distinct (exposure, gain) to take: the rows that lack a dark, or all of them. */
export function seriesOf(rows: LaneRow[], all: boolean): { exposure_us: number; gain: number | null }[] {
  const out: { exposure_us: number; gain: number | null }[] = []
  for (const r of rows.filter((x) => all || lacksDark(x))) if (!out.some((o) => o.exposure_us === r.exposure_us && o.gain === r.gain)) out.push({ exposure_us: r.exposure_us, gain: r.gain })
  return out
}

/** Taking the darks of the lanes: cap on once, a master per exposure, the camera's settings put back at the end. */
export function TakeSeries({ status, list, onClose }: { status: Status | null; list: LaneList; onClose: () => void }) {
  const { err, busy, run } = useAction()
  const [stored, setStored] = useSetting<string | null>('capture.dark_frames', null)
  const missing = seriesOf(list.rows, false)
  const [all, setAll] = useState(false)
  const items = missing.length && !all ? missing : seriesOf(list.rows, true)
  const cam = status?.camera
  const bytes = rawFrameBytes(cam)
  const number = stored != null ? Math.max(1, parseInt(stored, 10) || 0) || null : null
  const counted = items.map((i) => ({ ...i, frames: number ?? defaultDarkFrames(i.exposure_us, bytes).count }))
  const frames = counted.reduce((n, i) => n + i.frames, 0)
  const now = cam?.controls.find((c) => c.id === 'exposure_us')?.value
  const seconds = counted.reduce((n, i) => n + takeSeconds(i.frames, i.exposure_us, i.exposure_us === now ? cam?.fps ?? null : null), 0)
  const start = () => run(async () => {
    await api('POST', '/capture/darks', { series: items.map((i) => ({ exposure_us: i.exposure_us, ...(i.gain != null ? { gain: i.gain } : {}), ...(number != null ? { frames: number } : {}) })) })
    onClose()
  })
  return (
    <div className="cb-detail-in" data-testid="take-series">
      <ol className="cb-hands">
        <li>{t('calline.dark_steps_1')}</li>
        <li>{t('lanedarks.steps_2')}</li>
      </ol>
      <span className="cb-label">{t('lanedarks.frames_each')}</span>
      <Segmented label={t('lanedarks.frames_each')} value={number == null ? 'auto' : String(number)} options={[{ id: 'auto', label: t('lanedarks.follows') }, { id: '50', label: '50' }, { id: '100', label: '100' }, { id: '300', label: '300' }]} onChange={(v) => setStored(v === 'auto' ? null : v)} />
      {missing.length > 0 && missing.length < seriesOf(list.rows, true).length && (
        <label className="check"><input type="checkbox" checked={all} onChange={(e) => setAll(e.target.checked)} /><span>{t('lanedarks.take_all_again', { count: seriesOf(list.rows, true).length })}</span></label>
      )}
      <ul className="lane-counts">{counted.map((i) => <li key={`${i.exposure_us}|${i.gain}`}>{t('lanedarks.item_frames', { exposure: msText(i.exposure_us), count: i.frames })}</li>)}</ul>
      <p className="hint-text" data-testid="series-total"><b>{t('lanedarks.total', { count: items.length, frames, duration: durationText(seconds) })}</b></p>
      <p className="hint-text">{t('calline.keep_note')}</p>
      <div className="btnrow tight">
        <button type="button" className="grow" onClick={onClose}>{t('calline.cancel')}</button>
        <button type="button" className="primary grow" disabled={busy} onClick={start}>{t('lanedarks.start', { count: items.length })}</button>
      </div>
      <ErrorLine error={err} />
    </div>
  )
}

/** The series that is running: a row per dark, one progress bar, Stop that keeps the finished ones. */
export function SeriesProgress({ status }: { status: Status | null }) {
  const { err, busy, run } = useAction()
  const c = status?.capture.calibration
  const s = c?.series
  if (!c || !s) return null
  const gains = new Set(s.items.map((i) => i.gain))
  const left = s.items.reduce((n, i, k) => n + (k > s.index ? i.frames * i.exposure_us : 0), 0) + Math.max(0, c.total - c.done) * s.items[s.index].exposure_us
  return (
    <div className="cb-detail-in" data-testid="run-dark-series">
      <ul className="lane-darks">
        {s.items.map((i, k) => {
          const state = k < s.index ? 'ok' : k === s.index ? 'now' : 'todo'
          return (
            <li key={k} data-state={state}>
              <RowMark state={state} />
              <span className="lane-name">{msText(i.exposure_us)}</span>
              <span className="lane-val">{gains.size > 1 ? t('lanedarks.gain_only', { gain: gainOf(i.gain) }) : ''}</span>
              <span className="lane-why">{k < s.index ? t('lanedarks.saved', { count: i.frames }) : k === s.index ? t('lanedarks.taking', { done: c.done, count: c.total }) : t('lanedarks.next')}</span>
            </li>
          )
        })}
      </ul>
      <progress max={Math.max(s.total_frames, 1)} value={s.done_frames} aria-label={t('lanedarks.progress', { done: s.done_frames, count: s.total_frames, left: durationText(left / 1e6) })} />
      <p className="hint-text" role="status">{t('lanedarks.progress', { done: s.done_frames, count: s.total_frames, left: durationText(left / 1e6) })}</p>
      <p className="hint-text">{t('lanedarks.hold')}</p>
      <p className="hint-text">{t('lanedarks.stop_keeps')}</p>
      <div className="btnrow tight"><button type="button" className="danger grow" disabled={busy} onClick={() => run(() => api('POST', '/capture/stop', {}))}>{t('calline.stop')}</button></div>
      <ErrorLine error={err} />
    </div>
  )
}
