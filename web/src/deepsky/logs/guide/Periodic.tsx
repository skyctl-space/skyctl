import { useEffect, useState } from 'react'
import { Term } from '../../../components/Term'
import { t } from '../../../i18n'
import { ampTop, curvePoints, linePath, parseMinutes, periodParts, periodTicks, periodX, raLimit, readWorm, writeWorm, type Analysis, type PPeak, type Unit } from './model'

const W = 1000, H = 200

const periodText = (s: number) => { const p = periodParts(s); return t(p.unit === 's' ? 'deepsky.ga_log.pe_period_s' : 'deepsky.ga_log.pe_period_min', { value: p.value }) }
const axisText = (unit: Unit, sign: string, v: number) => t(unit === 'arcsec' ? 'deepsky.ga_log.axis_arcsec' : 'deepsky.ga_log.axis_px', { sign, value: String(Number(v.toPrecision(3))) })

/**
 * Periodic error (visual mockup 04-frequencies, built in slice 5): the RA with the guider's corrections undone, and below it how much the RA swings at each
 * period (a Lomb-Scargle periodogram), with its peaks named and, when the person marked one, the worm period. The numbers are the server's (`view=periodic`);
 * nothing here is guessed, and a log without the calibration's RA rate says so instead of drawing.
 */
export function Periodic({ a, unit }: { a: Analysis; unit: Unit }) {
  const p = a.periodic
  const scale = unit === 'arcsec' ? (a.pixel_scale_arcsec ?? 1) : 1
  const mount = p?.mount ?? null
  const [worm, setWorm] = useState<number | null>(() => readWorm(mount))
  const [editing, setEditing] = useState(false)
  const [text, setText] = useState('')
  const [bad, setBad] = useState(false)
  useEffect(() => { setWorm(readWorm(mount)); setEditing(false) }, [mount])
  if (!p) return null
  if (!p.available) {
    const why = p.reason === 'no_rate' ? 'deepsky.ga_log.pe_no_rate' : p.reason === 'too_short' ? 'deepsky.ga_log.pe_too_short' : 'deepsky.ga_log.pe_no_frames'
    return (
      <div className="gx-pe off" data-testid="ga-periodic" data-available="false" data-reason={p.reason ?? ''}>
        <div className="gx-pe-plot" aria-hidden="true"><b className="gx-pe-title">{t('deepsky.ga_log.pe_ra_title')}</b></div>
        <div className="gx-pe-plot" aria-hidden="true"><b className="gx-pe-title">{t('deepsky.ga_log.pe_spec_title')}</b></div>
        <p className="hint-text" role="status" data-testid="ga-pe-reason">{t(why)}</p>
      </div>
    )
  }
  const cols = p.columns
  const pmin = p.period_min_s ?? 30, pmax = p.period_max_s ?? 1800
  const lim = raLimit(cols, scale)
  const t0 = cols[0]?.t_ms ?? 0, t1 = cols[cols.length - 1]?.t_ms ?? 1
  const x = (ms: number) => ((ms - t0) / Math.max(1, t1 - t0)) * W
  const y = (px: number) => H / 2 - Math.max(-1, Math.min(1, (px * scale) / lim)) * (H / 2)
  const runs = cols.map((c, i) => (c.start || i === 0 ? i : -1)).filter((i) => i >= 0)
  const ra = runs.map((s, k) => {
    const pts: string[] = []
    for (let i = s; i < (runs[k + 1] ?? cols.length); i++) {
      const c = cols[i], px = x(c.t_ms).toFixed(1)
      pts.push(`${px},${y(c.max).toFixed(1)}`)
      if (c.min !== c.max) pts.push(`${px},${y(c.min).toFixed(1)}`)
    }
    return pts.length > 1 ? `M${pts.join('L')}` : `M${pts[0]}l0.1,0`
  }).join('')
  const top = ampTop(p.curve, p.peaks, scale)
  const line = linePath(curvePoints(p.curve, pmin, pmax, top, scale), W, H)
  const ticks = periodTicks(pmin, pmax)
  const minutes = Math.round(p.span_s / 60)
  const amp = (k: PPeak) => axisText(unit, '±', unit === 'arcsec' && k.amp_arcsec != null ? k.amp_arcsec : k.amp_px * scale)
  const wormIn = worm != null && worm >= pmin && worm <= pmax
  const save = () => {
    const s = parseMinutes(text)
    if (s == null) { setBad(true); return }
    writeWorm(mount, s); setWorm(s); setEditing(false); setBad(false)
  }
  const clear = () => { writeWorm(mount, null); setWorm(null); setEditing(false); setBad(false) }
  const open = () => { setText(worm != null ? String(Math.round((worm / 60) * 100) / 100) : ''); setBad(false); setEditing(true) }
  return (
    <div className="gx-pe" data-testid="ga-periodic" data-available="true" data-peaks={p.peaks.length} data-samples={p.samples} data-segments={p.segments}>
      <div className="gx-pe-plot" data-testid="ga-pe-ra" data-limit={lim} data-columns={cols.length} role="img" aria-label={t('deepsky.ga_log.pe_plot_label')}>
        <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" aria-hidden="true">
          <path className="gx-grid" d={`M0 ${H / 2}H${W}`} />
          <path className="gx-line ra" d={ra} />
        </svg>
        <b className="gx-pe-title">{t('deepsky.ga_log.pe_ra_title')} <Term id="periodic-error"><></></Term></b>
        <span className="gx-pe-sub">{t('deepsky.ga_log.pe_ra_note', { limit: axisText(unit, '±', lim), count: minutes })}</span>
      </div>
      <p className="gx-pe-note hint-text">{t(a.settling === 'exclude' ? 'deepsky.ga_log.pe_spec_note_out' : 'deepsky.ga_log.pe_spec_note_in')}</p>
      <div className="gx-pe-plot spec" data-testid="ga-pe-spec" data-top={top} data-from={pmin} data-to={pmax} role="img" aria-label={t('deepsky.ga_log.pe_spec_label')}>
        <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" aria-hidden="true">
          {ticks.map((s) => <path key={s} className="gx-grid dotted" d={`M${periodX(s, pmin, pmax) * W} 0V${H}`} />)}
          <path className="gx-line ra" d={line} />
          {wormIn && <path className="gx-cursor dashed" data-testid="ga-pe-marked-line" d={`M${periodX(worm!, pmin, pmax) * W} 0V${H}`} />}
        </svg>
        <b className="gx-pe-title">{t('deepsky.ga_log.pe_spec_title')}</b>
        {wormIn && <span className="gx-pe-worm" style={{ left: `${periodX(worm!, pmin, pmax) * 100}%` }}>{t('deepsky.ga_log.pe_marked_line', { period: periodText(worm!) })}</span>}
        {p.peaks.map((k) => {
          const px = periodX(k.period_s, pmin, pmax)
          const yy = Math.min(1, (k.amp_px * scale) / top)
          return (
            <span key={k.period_s} className={`gx-pe-peak${px > 0.78 ? ' right' : ''}`} data-testid="ga-pe-peak" data-period={k.period_s} data-amp={k.amp_px} data-share={k.share}
              style={{ left: `${px * 100}%`, bottom: `${yy * 100}%` }} title={t('deepsky.ga_log.pe_peak_title', { period: periodText(k.period_s), amp: amp(k), share: String(Math.round(k.share * 100)) })}>
              <i aria-hidden="true" />{t('deepsky.ga_log.pe_peak', { period: periodText(k.period_s), amp: amp(k) })}
            </span>
          )
        })}
        {!p.peaks.length && <span className="gx-pe-none" data-testid="ga-pe-none">{t('deepsky.ga_log.pe_none')}</span>}
      </div>
      <div className="gx-xaxis gx-pe-axis" aria-hidden="true">{ticks.map((s) => <b key={s} style={{ left: `${(periodX(s, pmin, pmax) * 100).toFixed(2)}%` }}>{periodText(s)}</b>)}</div>
      <div className="gx-pe-foot">
        {editing ? (
          <form className="gx-pe-form" data-testid="ga-pe-form" onSubmit={(e) => { e.preventDefault(); save() }}>
            <label>{t('deepsky.ga_log.pe_mark_label')} <input type="text" inputMode="decimal" data-testid="ga-pe-mark-input" value={text} aria-invalid={bad} autoFocus onChange={(e) => { setText(e.target.value); setBad(false) }} /></label>
            <button type="submit" className="small" data-testid="ga-pe-mark-save">{t('deepsky.ga_log.pe_mark_save')}</button>
            {worm != null && <button type="button" className="quiet small" data-testid="ga-pe-mark-clear" onClick={clear}>{t('deepsky.ga_log.pe_mark_clear')}</button>}
            <button type="button" className="quiet small" data-testid="ga-pe-mark-cancel" onClick={() => setEditing(false)}>{t('deepsky.ga_log.pe_mark_cancel')}</button>
            <span className={`hint-text${bad ? ' bad' : ''}`} role={bad ? 'alert' : undefined} data-testid="ga-pe-mark-hint">{t(bad ? 'deepsky.ga_log.pe_mark_bad' : 'deepsky.ga_log.pe_mark_hint')}</span>
          </form>
        ) : worm == null ? (
          <p className="hint-text" data-testid="ga-pe-worm-note">
            {mount ? t('deepsky.ga_log.pe_no_worm_mount', { mount }) : t('deepsky.ga_log.pe_no_worm')} <Term id="worm-period"><></></Term>{' '}
            <button type="button" className="quiet small linkish" data-testid="ga-pe-mark-btn" onClick={open}>{t('deepsky.ga_log.pe_mark')}</button>
          </p>
        ) : (
          <p className="hint-text" data-testid="ga-pe-marked" data-seconds={worm}>
            {t(wormIn ? 'deepsky.ga_log.pe_marked' : 'deepsky.ga_log.pe_marked_off', { period: periodText(worm) })} <Term id="worm-period"><></></Term>{' '}
            <button type="button" className="quiet small linkish" data-testid="ga-pe-mark-btn" onClick={open}>{t('deepsky.ga_log.pe_change')}</button>
          </p>
        )}
      </div>
    </div>
  )
}
