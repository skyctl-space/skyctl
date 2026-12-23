// The Focuser in the Inspector, picture first (visual/04-equipment-sct): the position big, the four nudges, the last autofocus as its curve, the rest behind Advanced.
import { api, type Status } from '../../api'
import { FocuserPanel } from '../../components/FocuserPanel'
import { Disclosure, ErrorLine, useAction } from '../../components/ui'
import { t, tr } from '../../i18n'
import { Icon } from '../../shell/icons'
import { setSelection } from '../../shell/selection'
import type { ActionSpec, PanelCtx } from '../../shell/types'
import { formatTime } from '../../timeofday'
import { FocuserNudges } from '../monitor/FocusCards'
import { Device, KINDS } from './Device'

export const focuserSettingsActions: ActionSpec[] = [{ id: 'focuser_settings', route: 'PUT /api/focuser/settings', tag: 'settings', confirm: 'none' }]

type Sweep = NonNullable<Status['star_focus']>
const W = 340, H = 104

/** HFR against position: the points measured, the fitted curve (the server's hyperbola, when it fitted one) and the position it chose. */
function Curve({ run }: { run: Sweep }) {
  const pts = run.points
  const xs = pts.map((p) => p[0]), ys = pts.map((p) => p[1])
  const lo = Math.min(...xs), hi = Math.max(...xs)
  const ylo = Math.min(...ys, run.best_hfr_px ?? Infinity) - 0.3, yhi = Math.max(...ys) + 0.2
  const X = (v: number) => 14 + ((W - 28) * (v - lo)) / Math.max(1, hi - lo)
  const Y = (v: number) => H - 16 - ((H - 30) * (v - ylo)) / Math.max(0.1, yhi - ylo)
  const { best, best_hfr_px: h0, fit } = run
  const curve = fit && best != null && h0 != null
    ? Array.from({ length: 41 }, (_, i) => lo + ((hi - lo) * i) / 40).map((v) => `${X(v).toFixed(1)},${Y(Math.min(yhi, Math.hypot(h0, fit.slope_px_per_step * (v - best)))).toFixed(1)}`).join(' ')
    : null
  const right = best != null && X(best) > W - 90
  return (
    <svg className="eq-vcurve" viewBox={`0 0 ${W} ${H}`} role="img" aria-label={t('deepsky.focus_curve')} data-testid="eq-focus-curve" data-points={pts.length}>
      {curve && <polyline className="fit" points={curve} />}
      {pts.map((p) => <circle key={p[0]} cx={X(p[0])} cy={Y(p[1])} r="3" />)}
      {best != null && best >= lo && best <= hi && <>
        <line x1={X(best)} x2={X(best)} y1="6" y2={H - 14} />
        <text className="best" x={X(best) + (right ? -4 : 4)} y="14" textAnchor={right ? 'end' : 'start'}>{t('deepsky.insp.best', { position: best })}</text>
      </>}
      <text x="8" y={H - 4}>{t('deepsky.insp.by_position')}</text>
    </svg>
  )
}

function LastAutofocus({ run }: { run: Sweep | null }) {
  const running = run?.phase === 'running'
  const when = run && !running && run.ended_unix != null ? formatTime(new Date(run.ended_unix * 1000)) : null
  const facts = running ? t('deepsky.focus_running', { done: run.points.length, total: run.planned }) : when && (run!.best_hfr_px != null ? t('deepsky.insp.when_hfr', { time: when, hfr: run!.best_hfr_px.toFixed(1) }) : when)
  return (
    <div className="eq-af" data-testid="eq-last-autofocus">
      <p className="eq-af-head"><b>{t('deepsky.insp.last_autofocus')}</b>{facts && <span>{facts}</span>}</p>
      {run && run.points.length > 1 ? <Curve run={run} /> : <p className="eq-af-empty">{run ? t('deepsky.insp.no_curve') : t('deepsky.insp.no_autofocus')}</p>}
      {run && (run.phase === 'failed' || run.phase === 'stopped') && <p className="hint-text">{tr(run.message_key, run.message_params, run.message)}</p>}
    </div>
  )
}

export function FocuserInspector({ c }: { c: PanelCtx }) {
  const status = c.status!
  const f = status.focuser
  const act = useAction()
  if (!f) return <Device kind={KINDS.focuser} status={status} bare />
  return (
    <section className="ds-device eq-focuser" aria-label={t('deepsky.devices.focuser')} data-device="focuser">
      <div className="eq-who"><Icon name="live" size={18} /><div><b>{f.name}</b><span>{t('deepsky.insp.steps_range', { max: f.max_step })}</span></div></div>
      <p className="mon-big"><b data-testid="eq-focuser-at">{f.position}</b><span>{f.temperature_c != null ? t('deepsky.mon.steps_temp', { temp: f.temperature_c.toFixed(1) }) : t('deepsky.mon.steps')}</span></p>
      <FocuserNudges status={status} act={act} />
      {f.moving && <button type="button" className="rescue stop" data-testid="eq-focuser-halt" onClick={() => void act.run(() => api('POST', '/focuser/halt'))}>{t('focuserpanel.stop')}</button>}
      <LastAutofocus run={status.star_focus ?? null} />
      <Disclosure title={t('deepsky.equipment.advanced')} summary={t('deepsky.insp.focuser_summary', { backlash: f.backlash, direction: f.reverse ? t('deepsky.insp.reversed') : t('deepsky.insp.forward') })}>
        <FocuserPanel status={status} part="advanced" />
      </Disclosure>
      <div className="eq-actions">
        <button type="button" data-testid="eq-open-autofocus" onClick={() => setSelection('equipment', 'autofocus')}>{t('deepsky.equipment.autofocus')}</button>
        <button type="button" className="quiet" onClick={() => void act.run(() => api('POST', KINDS.focuser.close))}>{t('deepsky.devices.disconnect')}</button>
      </div>
      <ErrorLine error={act.err} />
    </section>
  )
}
