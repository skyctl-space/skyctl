import { useEffect } from 'react'
import { t } from '../../i18n'
import { GrewCard } from '../limits/GrewCard'
import { forgetSilence, grewOf, useSilenced } from '../limits/grew'
import { usePlans } from '../plan/api'
import type { PanelCtx, PanelSpec } from '../../shell/types'
import { formatTime } from '../../timeofday'
import { useRunFrames, type FrameRec } from '../history'
import { useAutofocusTimes } from './data'

const SHOWN = 80
const W = 320, H = 92

const ms = (iso: string | null) => (iso ? Date.parse(iso.endsWith('Z') ? iso : `${iso}Z`) : NaN)
const clock = (iso: string | null) => (Number.isFinite(ms(iso)) ? formatTime(new Date(ms(iso)), { hour: '2-digit', minute: '2-digit' }) : '')

/** The stars' size as a line over the star count as bars, the autofocus runs as dashed marks and a cloud marked where frames were left out. */
export function SkyPlot({ frames, focus, grew }: { frames: FrameRec[]; focus: number[]; /** the alert: the step's best and how many frames are over it */ grew?: { best_px: number; frames: number; pct: number } | null }) {
  const n = frames.length
  const x = (i: number) => (n < 2 ? W / 2 : 4 + (i * (W - 8)) / (n - 1))
  const hfr = frames.map((f) => f.hfr_px).filter((v): v is number => v != null)
  const over = grew ? grew.best_px * (1 + grew.pct / 100) : null
  const lo = Math.min(...hfr, ...(grew ? [grew.best_px] : [])), hi = Math.max(...hfr, ...(over ? [over] : []))
  const y = (v: number) => (hi > lo ? 48 - ((v - lo) / (hi - lo)) * 38 : 29)
  const most = Math.max(1, ...frames.map((f) => f.stars))
  const bar = Math.max(1, (W - 8) / Math.max(n, 1) - 1)
  const marks = focus.map((at) => frames.findIndex((f) => ms(f.t) / 1000 >= at)).filter((i) => i > 0)
  const cloud = frames.findIndex((f) => !!f.left_out && !f.put_back)
  return (
    <svg className="mon-plot" viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" role="img" aria-label={t('deepsky.mon.sky_plot')} data-testid="ds-history-graph">
      {frames.map((f, i) => { const h = (f.stars / most) * 34; return <rect key={f.file} className={f.left_out && !f.put_back ? 'mon-bar out' : 'mon-bar'} x={x(i) - bar / 2} y={H - h} width={bar} height={h} /> })}
      {marks.map((i) => <line key={i} className="mon-af" x1={x(i)} x2={x(i)} y1="2" y2={H} />)}
      {grew && over != null && <g data-testid="mon-grew-lines">
        <line className="mon-best" x1="0" x2={W} y1={y(grew.best_px)} y2={y(grew.best_px)} />
        <line className="mon-over" x1="0" x2={W} y1={y(over)} y2={y(over)} />
        <line className="mon-since" x1={x(Math.max(0, n - grew.frames))} x2={x(Math.max(0, n - grew.frames))} y1="2" y2={H} />
      </g>}
      <polyline className="mon-hfr" points={frames.map((f, i) => (f.hfr_px != null ? `${x(i)},${y(f.hfr_px)}` : '')).filter(Boolean).join(' ')} />
      {cloud >= 0 && <text className="mon-cloud" x={Math.min(x(cloud), W - 36)} y="10">{t('deepsky.mon.cloud_mark')}</text>}
    </svg>
  )
}

function Body({ c }: { c: PanelCtx }) {
  const { runId, data, lost } = useRunFrames(c)
  const frames = (data?.frames ?? []).slice(-SHOWN)
  const focus = useAutofocusTimes(frames.length)
  useSilenced()
  const grew = grewOf(c.status)
  const plan = usePlans().doc
  const pct = plan?.form.rules?.hfr_rise_pct ?? 40
  useEffect(() => { forgetSilence(c.status) }, [c.status])
  if (!runId || lost) return <p className="hint-text" data-testid="ds-history-none">{t('deepsky.history.none')}</p>
  if (frames.length === 0) return <p className="hint-text" data-testid="ds-history-empty">{t('deepsky.history.empty')}</p>
  const all = data!.frames
  const out = all.filter((f) => f.left_out && !f.put_back)
  const clouds = out.filter((f) => f.left_out!.reason !== 'large_stars')
  const since = clock(all[0].t)
  const summary = out.length === 0 ? t('deepsky.mon.since_clean', { time: since, count: all.length })
    : clouds.length === out.length ? t('deepsky.mon.since_cloud', { time: since, count: out.length, when: clouds.slice(-3).map((f) => clock(f.t)).join(', ') })
    : t('deepsky.mon.since_left_out', { time: since, count: out.length })
  return (
    <div className="mon-sky" data-testid="ds-history">
      <SkyPlot frames={frames} focus={focus} grew={grew && !grew.silenced ? { best_px: grew.best_px, frames: grew.frames, pct: Number(pct) } : null} />
      <GrewCard c={c} frames={all} />
      <p className="mon-legend" aria-hidden="true"><span className="k-hfr">{t('deepsky.mon.legend_hfr')}</span><span className="k-stars">{t('deepsky.mon.legend_stars')}</span><span className="k-af">{t('deepsky.mon.legend_focus')}</span></p>
      <p className="hint-text" data-testid="ds-history-caption">{summary}</p>
      {data!.pending > 0 && <p className="hint-text" role="status">{t('deepsky.history.measuring', { count: data!.pending })}</p>}
    </div>
  )
}

export const skyFocus: Partial<PanelSpec> = {
  summary: ({ status }) => { const g = grewOf(status); return g && !g.silenced ? { text: { key: 'limits.look' }, tone: 'warn' } : null },
  data: { status: ['plan_run', 'hand_run', 'filter_plan'] },
  actions: [],
  render: (c) => <Body c={c} />,
}
