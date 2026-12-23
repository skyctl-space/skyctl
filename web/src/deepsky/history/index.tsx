import { useEffect, useState } from 'react'
import { api } from '../../api'
import { ErrorLine } from '../../components/ui'
import { InfoTip } from '../../components/Term'
import { t } from '../../i18n'
import type { PanelCtx, PanelSpec } from '../../shell/types'
import { formatTime } from '../../timeofday'

/** One frame of a run as `GET /api/run/{id}/frames` tells it. */
export interface FrameRec {
  /** the frame's place in the run, from 1 (its picture is `/frames/{n}/thumb.jpg`) */
  n?: number
  /** why the box left it out of the night's light (nothing is deleted), and whether the person put it back */
  left_out?: { reason: 'no_stars' | 'few_stars' | 'large_stars' } | null
  put_back?: boolean
  file: string; node: string; filter: string; t: string | null; exposure_s: number | null; temp_c: number | null
  hfr_px: number | null; fwhm_px: number | null; stars: number; guide_rms_arcsec: number | null
}
export interface Answer { run_id: string; frames: FrameRec[]; pending: number }

const SHOWN = 60

const when = (iso: string | null) => {
  if (!iso) return ''
  const ms = Date.parse(iso.endsWith('Z') ? iso : `${iso}Z`)
  return Number.isFinite(ms) ? formatTime(new Date(ms), { hour: 'numeric', minute: '2-digit' }) : iso
}

/** The stars' size frame by frame: a line, no axis text (the table has the numbers); a break where a frame had no stars. */
function Graph({ frames }: { frames: FrameRec[] }) {
  const pts = frames.map((f, i) => ({ i, y: f.hfr_px })).filter((p): p is { i: number; y: number } => p.y != null)
  if (pts.length < 2) return null
  const ys = pts.map((p) => p.y)
  const [y0, y1] = [Math.min(...ys), Math.max(...ys)]
  const n = Math.max(1, frames.length - 1)
  const px = (i: number) => 6 + (i / n) * 288
  const py = (y: number) => 54 - (y1 > y0 ? ((y - y0) / (y1 - y0)) * 48 : 24)
  return (
    <svg className="vcurve" viewBox="0 0 300 60" role="img" aria-label={t('deepsky.history.graph')} data-testid="ds-history-graph">
      <polyline fill="none" stroke="currentColor" strokeWidth="1.5" points={pts.map((p) => `${px(p.i)},${py(p.y)}`).join(' ')} />
      {pts.map((p) => <circle key={p.i} cx={px(p.i)} cy={py(p.y)} r="2" fill="currentColor" />)}
    </svg>
  )
}

/** The frames of the run on screen (the plan run, else the last hand run), read again when a frame is counted or the run changes state. Shared by the history panel and the Live view's chips. */
export function useRunFrames(c: PanelCtx): { runId: string | null; data: Answer | null; err: string | null; lost: boolean } {
  const runId = c.status?.plan_run?.run_id ?? c.status?.hand_run?.run_id ?? null
  const [data, setData] = useState<Answer | null>(null)
  const [err, setErr] = useState<string | null>(null)
  const [lost, setLost] = useState(false)
  // a frame finished (the night runner's count) or the run changed state: read again
  const frameCount = c.status?.filter_plan?.frames_done ?? 0
  const runState = c.status?.plan_run?.state ?? c.status?.hand_run?.state ?? ''
  useEffect(() => {
    if (!runId) { setData(null); return }
    let alive = true
    let timer: ReturnType<typeof setTimeout> | undefined
    const load = () => api<Answer>('GET', `/run/${encodeURIComponent(runId)}/frames`)
      .then((r) => { if (!alive) return; setData(r); setErr(null); setLost(false); if (r.pending > 0) timer = setTimeout(load, 2000) })
      .catch((e: Error & { status?: number }) => { if (alive) { if (e.status === 404) setLost(true); else setErr(e.message) } })
    void load()
    return () => { alive = false; if (timer) clearTimeout(timer) }
  }, [runId, frameCount, runState])
  return { runId, data, err, lost }
}

function HistoryBody({ c }: { c: PanelCtx }) {
  const { runId, data, err, lost } = useRunFrames(c)
  if (!runId || lost) return <p className="hint-text" data-testid="ds-history-none">{t('deepsky.history.none')}</p>
  const frames = data?.frames ?? []
  const last = frames[frames.length - 1]
  // Monitor watches the night: the line and its caption (cohesion mockup 01-monitor); the table of every frame is Review's
  const compact = c.workspace === 'monitor'
  const shown = frames.slice(-SHOWN)
  return (
    <div className="ds-history" data-testid="ds-history" data-compact={compact ? '' : undefined}>
      <ErrorLine error={err} />
      {data && frames.length === 0 && <p className="hint-text" data-testid="ds-history-empty">{t('deepsky.history.empty')}</p>}
      {last && <p className="ds-facts" data-testid="ds-history-last">{last.hfr_px != null ? t('deepsky.history.last', { count: frames.length, hfr: last.hfr_px.toFixed(2), stars: last.stars }) : t('deepsky.history.last_no_stars', { count: frames.length })}</p>}
      <Graph frames={compact ? shown : frames} />
      {compact && shown.length > 1 && <p className="hint-text" data-testid="ds-history-caption">{t('deepsky.history.caption', { count: shown.length })}</p>}
      {data && data.pending > 0 && <p className="hint-text" role="status">{t('deepsky.history.measuring', { count: data.pending })}</p>}
      {!compact && frames.length > 0 && (
        <table className="focus-points" data-testid="ds-history-table">
          <thead><tr><th>{t('deepsky.history.col_time')}</th><th>{t('deepsky.history.col_filter')}</th><th>{t('deepsky.history.col_hfr')}</th><th>{t('deepsky.history.col_stars')}</th><th>{t('deepsky.history.col_exposure')}</th><th>{t('deepsky.history.col_temp')}</th><th>{t('deepsky.history.col_guide')}</th></tr></thead>
          <tbody>
            {shown.slice().reverse().map((f) => (
              <tr key={f.file}>
                <td>{when(f.t)}</td><td>{f.filter}</td><td>{f.hfr_px != null ? f.hfr_px.toFixed(2) : '–'}</td><td>{f.stars}</td>
                <td>{f.exposure_s != null ? f.exposure_s : '–'}</td><td>{f.temp_c != null ? f.temp_c.toFixed(1) : '–'}</td><td>{f.guide_rms_arcsec != null ? f.guide_rms_arcsec.toFixed(2) : '–'}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {!compact && <p className="ds-facts"><InfoTip title={t('deepsky.p_image_history')} text={t('deepsky.history.note')} /></p>}
    </div>
  )
}

export const imageHistory: Partial<PanelSpec> = {
  data: { status: ['plan_run', 'hand_run', 'filter_plan'] },
  actions: [],
  summary: () => ({ text: { key: 'deepsky.history.summary' } }),
  render: (c) => <HistoryBody c={c} />,
}
