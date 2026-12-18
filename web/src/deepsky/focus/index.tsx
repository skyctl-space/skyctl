import { useState } from 'react'
import { api, type Status } from '../../api'
import { InlineConfirm } from '../../components/InlineConfirm'
import { ErrorLine, useAction } from '../../components/ui'
import { Term } from '../../components/Term'
import { t, tr } from '../../i18n'
import type { PanelCtx, PanelSpec } from '../../shell/types'

type Sweep = NonNullable<Status['star_focus']>

/** The size of the stars against the focuser position: a curve that comes down to a minimum. No axis text: the table beside it has the numbers. */
function Curve({ points, best }: { points: Sweep['points']; best: number | null }) {
  if (points.length < 2) return null
  const xs = points.map((p) => p[0]), ys = points.map((p) => p[1])
  const [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)]
  const px = (x: number) => 6 + (x1 > x0 ? ((x - x0) / (x1 - x0)) * 188 : 94)
  const py = (y: number) => 54 - (y1 > y0 ? ((y - y0) / (y1 - y0)) * 48 : 24)
  return (
    <svg className="vcurve" viewBox="0 0 200 60" role="img" aria-label={t('deepsky.focus_curve')} data-testid="ds-focus-curve">
      <polyline fill="none" stroke="currentColor" strokeWidth="1.5" points={points.map((p) => `${px(p[0])},${py(p[1])}`).join(' ')} />
      {points.map((p) => <circle key={p[0]} cx={px(p[0])} cy={py(p[1])} r="2.5" fill="currentColor" />)}
      {best !== null && <line x1={px(best)} x2={px(best)} y1="2" y2="58" stroke="currentColor" strokeDasharray="3 3" />}
    </svg>
  )
}

function FocusBody({ c }: { c: PanelCtx }) {
  const status = c.status
  const f = status?.focuser
  const run = status?.star_focus ?? null
  const running = run?.phase === 'running'
  const act = useAction()
  const [ask, setAsk] = useState(false)
  const still = !!status?.camera?.manual_exposure
  const recording = !!status && status.capture.state !== 'idle'
  const why = !f ? t('deepsky.focus_no_focuser') : !still ? t('deepsky.centre_why_still') : recording ? t('deepsky.why_recording') : null
  const go = () => { setAsk(false); void act.run(() => api('POST', '/night/autofocus', {})) }
  return (
    <div className="focus-star" data-testid="ds-focus">
      {f && <p className="ds-facts">{t('deepsky.focus_at', { position: f.position, max: f.max_step })}</p>}
      {running ? (
        <>
          <p className="ds-facts" role="status">{t('deepsky.focus_running', { done: run.points.length, total: run.planned })}</p>
          <button type="button" className="rescue stop" data-testid="ds-focus-stop" onClick={() => void act.run(() => api('POST', '/night/autofocus/stop'))}>{t('deepsky.focus_stop')}</button>
        </>
      ) : ask ? (
        <InlineConfirm label={t('deepsky.focus_start')} text={t('deepsky.focus_ask')} action={t('deepsky.focus_start')} onCancel={() => setAsk(false)} onConfirm={go} />
      ) : (
        <button type="button" data-testid="ds-focus-start" disabled={!!why || act.busy} aria-describedby={why ? 'ds-focus-why' : undefined} onClick={() => setAsk(true)}>{t('deepsky.focus_start')}</button>
      )}
      {why && !running && <p className="hint-text" id="ds-focus-why" data-why="">{why}</p>}
      {run && (
        <>
          <Curve points={run.points} best={run.best} />
          {run.points.length > 0 && (
            <table className="focus-points" data-testid="ds-focus-points">
              <thead><tr><th>{t('deepsky.focus_col_position')}</th><th>{t('deepsky.focus_col_hfr')}</th><th>{t('deepsky.focus_col_stars')}</th></tr></thead>
              <tbody>{run.points.map((p) => <tr key={p[0]}><td>{p[0]}</td><td>{p[1].toFixed(2)}</td><td>{p[2]}</td></tr>)}</tbody>
            </table>
          )}
          {!running && <p className={run.phase === 'failed' ? 'solve-fail' : 'hint-text'} role={run.phase === 'failed' ? 'alert' : 'status'} data-testid="ds-focus-result">{tr(run.message_key, run.message_params, run.message)}</p>}
        </>
      )}
      <p className="ds-facts"><Term id="hfr" /></p>
      <p className="hint-text">{t('deepsky.focus_note')}</p>
      <ErrorLine error={act.err} />
    </div>
  )
}

export const focus: Partial<PanelSpec> = {
  data: { status: ['focuser.*', 'star_focus', 'camera.manual_exposure', 'capture.state'] },
  actions: [
    { id: 'start', route: 'POST /api/night/autofocus', tag: 'moves', confirm: 'inline' },
    { id: 'stop', route: 'POST /api/night/autofocus/stop', tag: 'session', confirm: 'none', rescue: true },
  ],
  summary: (c) => ({ text: { key: c.status?.focuser ? (c.status.star_focus?.phase === 'running' ? 'deepsky.focus_summary_running' : 'deepsky.focus_summary') : 'deepsky.focus_no_focuser' } }),
  render: (c) => <FocusBody c={c} />,
}
