// The Focuser in the Inspector, picture first (visual/04-equipment-sct): the position big, the four nudges, the last autofocus as its curve, the rest behind Advanced.
import { useEffect, useState } from 'react'
import { api, type Status } from '../../api'
import { FocuserPanel } from '../../components/FocuserPanel'
import { Disclosure, ErrorLine, Switch, useAction } from '../../components/ui'
import { FilterBadge } from '../sequence/TargetPane'
import { t, tr } from '../../i18n'
import { Icon } from '../../shell/icons'
import { setSelection } from '../../shell/selection'
import type { ActionSpec, PanelCtx } from '../../shell/types'
import { formatTime } from '../../timeofday'
import { FocuserNudges } from '../monitor/FocusCards'
import { Device, KINDS } from './Device'

export const focuserSettingsActions: ActionSpec[] = [
  { id: 'focuser_settings', route: 'PUT /api/focuser/settings', tag: 'settings', confirm: 'none' },
  { id: 'focus_offsets', route: 'PUT /api/focus-offsets', tag: 'settings', confirm: 'none' },
  { id: 'focus_offsets_forget', route: 'POST /api/focus-offsets/forget', tag: 'destructive', confirm: 'inline' },
]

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

interface Offsets { setup: string; wheel: string; enabled: boolean; offsets: Record<string, { steps: number; at_unix: number; temp_c: number | null }> }

/** Focus offsets per filter, set once per rig (the box learns them from autofocus sweeps in plan runs and moves the focuser by them at a filter change). */
function FocusOffsets({ status }: { status: Status }) {
  const [data, setData] = useState<Offsets | null>(null)
  const [asking, setAsking] = useState(false)
  const act = useAction()
  const wheel = status.filter_wheel
  const sig = `${status.optics?.setup?.active ?? ''}|${wheel?.filters.join('|') ?? ''}|${status.plan_run?.state ?? ''}|${status.star_focus?.ended_unix ?? ''}`
  const [again, setAgain] = useState(0)
  useEffect(() => {
    let live = true
    void api<Offsets>('GET', '/focus-offsets').then((d) => { if (live) setData(d) }, () => {})
    return () => { live = false }
  }, [sig, again])
  if (!data) return null
  const change = (f: () => Promise<unknown>) => void act.run(async () => { await f(); setAsking(false); setAgain((n) => n + 1) })
  const names = [...new Set([...(wheel?.filters ?? []), ...Object.keys(data.offsets)])].filter(Boolean)
  const none = Object.keys(data.offsets).length === 0
  return (
    <section className="eq-offsets" data-testid="eq-offsets" aria-label={t('seq.offsets.title')}>
      <h4>{t('seq.offsets.title')}</h4>
      <Switch label={t('seq.offsets.enable')} checked={data.enabled} disabled={!wheel || act.busy} describedBy={wheel ? undefined : 'why-offsets'} onChange={(enabled) => change(() => api('PUT', '/focus-offsets', { enabled }))} />
      {!wheel && <p className="hint-text" id="why-offsets" data-why="">{t('seq.offsets.no_wheel')}</p>}
      {names.length > 0 && (
        <table className="eq-offsets-table">
          <thead><tr><th>{t('seq.insp.filter')}</th><th>{t('seq.offsets.steps')}</th><th>{t('seq.offsets.from')}</th><th><span className="sr-only">{t('seq.offsets.forget')}</span></th></tr></thead>
          <tbody>{names.map((f) => {
            const o = data.offsets[f]
            return (
              <tr key={f} data-testid="eq-offset" data-filter={f}>
                <td><FilterBadge name={f} /></td>
                <td>{o ? o.steps : '\u2014'}</td>
                <td>{o ? (o.temp_c != null ? t('seq.offsets.learned_at', { date: formatTime(new Date(o.at_unix * 1000), { day: 'numeric', month: 'short' }), temp: o.temp_c.toFixed(1) }) : t('seq.offsets.learned', { date: formatTime(new Date(o.at_unix * 1000), { day: 'numeric', month: 'short' }) })) : t('seq.offsets.not_learned')}</td>
                <td>{o && <button type="button" className="linklike" data-testid="eq-offset-forget" disabled={act.busy} onClick={() => change(() => api('POST', '/focus-offsets/forget', { filter: f }))}>{t('seq.offsets.forget')}</button>}</td>
              </tr>
            )
          })}</tbody>
        </table>
      )}
      <p className="hint-text">{t('seq.offsets.note')}</p>
      {asking ? (
        <div className="btnrow" role="alertdialog" aria-label={t('seq.offsets.forget_ask')}>
          <p>{t('seq.offsets.forget_ask')}</p>
          <button type="button" autoFocus onClick={() => setAsking(false)}>{t('plan.menu.cancel')}</button>
          <button type="button" className="danger" data-testid="eq-offsets-forget-yes" disabled={act.busy} onClick={() => change(() => api('POST', '/focus-offsets/forget', {}))}>{t('seq.offsets.forget_all')}</button>
        </div>
      ) : (
        <>
          <button type="button" data-testid="eq-offsets-forget" disabled={none} aria-describedby={none ? 'why-forget' : undefined} onClick={() => setAsking(true)}>{t('seq.offsets.forget_all')}</button>
          {none && <p className="hint-text" id="why-forget" data-why="">{t('seq.offsets.none_yet')}</p>}
        </>
      )}
      <ErrorLine error={act.err} />
    </section>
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
      <FocusOffsets status={status} />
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
