import { Term } from '../../../components/Term'
import { t } from '../../../i18n'
import { timeOf } from '../Story'
import { durationText } from '../../../calline'
import { ditherAxes, ditherOk, toUnit, type Analysis, type DitherRow, type Unit } from './model'

const W = 1000, H = 200
/** Seconds the way the rest of the app says them: "60 s", "3 min", and hours for a whole stretch. */
const secs = (s: number): string => (s >= 3600 ? t('deepsky.ga_log.duration', { hours: Math.floor(s / 3600), minutes: Math.floor((s % 3600) / 60) }) : durationText(s))

/** Every dither of the range: its settle as a curve against the rule, and a table with the verdict of each (visual mockup 05-dithers). */
export function Dithers({ a, unit, picked, pick }: { a: Analysis; unit: Unit; picked: number | null; pick: (t_ms: number | null) => void }) {
  const d = a.dithers
  const scale = unit === 'arcsec' ? (a.pixel_scale_arcsec ?? 1) : 1
  if (!d || !d.list.length) return <p className="hint-text" role="status" data-testid="ga-empty">{t('deepsky.ga_log.dt_none')}</p>
  const sm = d.summary, rule = sm.rule
  const { tMax, yMax } = ditherAxes(d.list, rule?.timeout_s ?? null)
  const yU = Math.max(yMax * scale, 1e-6)
  const x = (s: number) => (s / tMax) * W
  const y = (px: number) => H - Math.min(1, (px * scale) / yU) * H
  const path = (r: DitherRow) => r.curve.map(([s, v], i) => `${i ? 'L' : 'M'}${x(s).toFixed(1)} ${y(v).toFixed(1)}`).join('')
  const ok = d.list.filter(ditherOk).length
  const num = (px: number) => toUnit(px, a.pixel_scale_arcsec, unit).toFixed(unit === 'arcsec' ? 1 : 1)
  const ylab = (v: number) => t(unit === 'arcsec' ? 'deepsky.ga_log.big_arcsec' : 'deepsky.ga_log.big_px', { value: String(Number(v.toPrecision(3))) })
  const pct = sm.duration_s > 0 ? ((sm.time_spent_s / sm.duration_s) * 100).toFixed(1) : '0'
  const order = [...d.list.filter((r) => !ditherOk(r) && r.t_ms !== picked), ...d.list.filter((r) => ditherOk(r) && r.t_ms !== picked), ...d.list.filter((r) => r.t_ms === picked)]
  const move = (r: DitherRow) => r.amount_px == null ? '' : unit === 'arcsec' ? t('deepsky.ga_log.dt_move', { arcsec: num(r.amount_px), px: r.amount_px.toFixed(1) }) : t('deepsky.ga_log.big_px', { value: r.amount_px.toFixed(1) })
  const verdict = (r: DitherRow) => {
    if (r.outcome === 'gave_up') return <span className="w-t" data-verdict="gave_up">{t('deepsky.ga_log.dt_gave_up', { value: Math.round(r.settle_s ?? 0) })}</span>
    if (r.outcome === 'unfinished') return <span className="n-t" data-verdict="unfinished">{t('deepsky.ga_log.dt_unfinished')}</span>
    if (r.met_rule === false) return <span className="w-t" data-verdict="not_held">{t('deepsky.ga_log.dt_not_held', { value: Math.round(r.settle_s ?? 0) })}</span>
    return <span className="ok-t" data-verdict="settled">{t(r.met_rule ? 'deepsky.ga_log.dt_ok' : 'deepsky.ga_log.dt_ok_norule')}</span>
  }
  return (
    <div className="gx-dithers" data-testid="ga-dithers-view" data-count={sm.count} data-ok={ok}>
      <div className="gx-dsum" data-testid="ga-dsum">
        <b className="gx-dbig" data-testid="ga-dbig">{t('deepsky.ga_log.dt_big', { ok, count: sm.count })}</b>
        {rule && <span>{t('deepsky.ga_log.dt_big_tail', { value: Math.round(rule.timeout_s) })}</span>}
        <span className="gx-dline" data-testid="ga-dline">
          {sm.median_settle_s != null && sm.longest_settle_s != null ? t('deepsky.ga_log.dt_settle_time', { median: secs(sm.median_settle_s), longest: secs(sm.longest_settle_s) }) : t('deepsky.ga_log.dt_settle_none')}
          {' · '}{t('deepsky.ga_log.dt_time_spent', { spent: secs(sm.time_spent_s), total: secs(sm.duration_s), pct })}
          {rule && <>{' · '}{t('deepsky.ga_log.dt_rule', { tol: rule.tolerance_px.toFixed(1), settle: Math.round(rule.settle_s), timeout: Math.round(rule.timeout_s) })}</>}
          {sm.median_amount_px != null && <>{' · '}{t('deepsky.ga_log.dt_amount', { value: unit === 'arcsec' ? t('deepsky.ga_log.dt_move', { arcsec: num(sm.median_amount_px), px: sm.median_amount_px.toFixed(1) }) : t('deepsky.ga_log.big_px', { value: sm.median_amount_px.toFixed(1) }) })}</>}
          {' '}<Term id="settle-rule"><></></Term>
        </span>
      </div>
      <div className="gx-plot-wrap gx-dplot-wrap">
        <div className="gx-plot gx-dplot" data-testid="ga-dplot" data-tmax={tMax} data-ymax={yU} role="img" aria-label={t('deepsky.ga_log.dt_plot_label')}>
          <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" aria-hidden="true">
            {rule && <rect className="gx-tol" x="0" y={y(rule.tolerance_px)} width={W} height={H - y(rule.tolerance_px)} />}
            {rule && <path className="gx-grid dashed" d={`M0 ${y(rule.tolerance_px)}H${W}`} />}
            {rule && rule.timeout_s <= tMax && <path className="gx-grid dashed" d={`M${x(rule.timeout_s)} 0V${H}`} />}
            {order.map((r) => <path key={r.t_ms} className={`gx-curve${ditherOk(r) ? '' : ' bad'}${r.t_ms === picked ? ' picked' : ''}`} data-testid="ga-curve" data-ok={ditherOk(r)} d={path(r)} />)}
          </svg>
          <b className="gx-ptitle">{t(unit === 'arcsec' ? 'deepsky.ga_log.dt_plot_arcsec' : 'deepsky.ga_log.dt_plot_px')}</b>
          {rule && <span className={`gx-tlabel${rule.timeout_s >= tMax * 0.85 ? ' end' : ''}`} style={{ left: `${(x(rule.timeout_s) / W) * 100}%` }}>{t('deepsky.ga_log.dt_giveup', { value: Math.round(rule.timeout_s) })}</span>}
          {rule && <span className="gx-slabel" style={{ bottom: `${(1 - y(rule.tolerance_px) / H) * 100}%` }}>{t(unit === 'arcsec' ? 'deepsky.ga_log.dt_tol_arcsec' : 'deepsky.ga_log.dt_tol_px', { tol: num(rule.tolerance_px), settle: Math.round(rule.settle_s) })}</span>}
          <span className="gx-y top">{ylab(yU)}</span><span className="gx-y bottom">{ylab(0)}</span>
        </div>
        <div className="gx-xaxis" aria-hidden="true">{[0, 0.25, 0.5, 0.75, 1].map((f) => <b key={f} style={{ left: `${f * 100}%` }}>{secs(f * tMax)}</b>)}</div>
      </div>
      <div className="gx-dtable" data-scrolls="" data-testid="ga-dtable">
        <table>
          <thead><tr><th>{t('deepsky.ga_log.dt_col_dither')}</th><th>{t('deepsky.ga_log.dt_col_move')}</th><th className="n">{t('deepsky.ga_log.dt_col_settled')}</th><th>{t('deepsky.ga_log.dt_col_rule')}</th><th /></tr></thead>
          <tbody>
            {d.list.map((r) => (
              <tr key={r.t_ms} data-testid="ga-drow" data-outcome={r.outcome} aria-selected={r.t_ms === picked} className={r.t_ms === picked ? 'sel' : ''}>
                <td>{timeOf(r.t_ms)}</td><td className="n">{move(r)}</td><td className="n">{r.settle_s != null ? secs(r.settle_s) : '–'}</td><td>{verdict(r)}</td>
                <td><button type="button" className="linklike" data-testid="ga-dshow" aria-pressed={r.t_ms === picked} aria-label={t('deepsky.ga_log.dt_show_aria', { time: timeOf(r.t_ms) })} onClick={() => pick(r.t_ms === picked ? null : r.t_ms)}>{t('deepsky.ga_log.dt_show')}</button></td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <p className="hint-text" data-testid="ga-dnote">{t('deepsky.ga_log.dt_note')}</p>
    </div>
  )
}
