import { Term } from '../../../components/Term'
import { fmtNumber, rich, t } from '../../../i18n'
import { ellipsePoints, histShape, linePath, ringRadii, scatterLimit, toUnit, type Analysis, type Hist, type Unit } from './model'

const S = 200
/** The RA error against the Dec error of every counted frame, the RMS ellipse, and a histogram per axis against a bell of the same RMS (visual mockup 03-scatter). */
export function Scatter({ a, unit }: { a: Analysis; unit: Unit }) {
  const sc = a.scatter
  const scale = unit === 'arcsec' ? (a.pixel_scale_arcsec ?? 1) : 1
  if (!sc || sc.frames < 2 || !sc.ellipse) return <p className="hint-text" role="status" data-testid="ga-empty">{t('deepsky.ga_log.plot_empty')}</p>
  const rms = (unit === 'arcsec' ? a.summary.rms_arcsec : a.summary.rms_px)?.total ?? null
  const lim = scatterLimit(sc.points, scale, rms)
  const xy = (ra: number, dec: number): [number, number] => [S / 2 + ((ra * scale) / lim) * (S / 2), S / 2 - ((dec * scale) / lim) * (S / 2)]
  const dots = sc.points.map(([ra, dec]) => { const [x, y] = xy(ra, dec); return `M${x.toFixed(1)} ${y.toFixed(1)}h0` }).join('')
  const ell = ellipsePoints(sc.ellipse, scale).map(([u, v], i) => { const [x, y] = xy(u / scale, v / scale); return `${i ? 'L' : 'M'}${x.toFixed(1)} ${y.toFixed(1)}` }).join('')
  const rings = ringRadii(lim)
  const say = (v: number) => t(unit === 'arcsec' ? 'deepsky.ga_log.big_arcsec' : 'deepsky.ga_log.big_px', { value: String(Number(v.toPrecision(3))) })
  const e = sc.ellipse
  const note = sc.decimated ? t('deepsky.ga_log.sc_decimated', { shown: fmtNumber(sc.points.length, { useGrouping: true }), frames: fmtNumber(sc.frames, { useGrouping: true }) })
    : t(a.settling === 'exclude' ? 'deepsky.ga_log.sc_note_out' : 'deepsky.ga_log.sc_note_in', { count: a.summary.lost })
  return (
    <div className="gx-scatter" data-testid="ga-scatter" data-points={sc.points.length} data-frames={sc.frames} data-elongation={e.elongation ?? ''} data-angle={e.angle_deg}>
      <p className="gx-sc-note hint-text" data-testid="ga-sc-note">{note} <Term id="rms-ellipse"><></></Term> <Term id="elongation"><></></Term></p>
      <div className="gx-sc-plot" role="img" aria-label={t('deepsky.ga_log.sc_label')} data-testid="ga-sc-plot" data-limit={lim}>
        <svg viewBox={`0 0 ${S} ${S}`} aria-hidden="true">
          {rings.map((r) => <circle key={r} className="gx-grid" cx={S / 2} cy={S / 2} r={(r / lim) * (S / 2)} />)}
          <path className="gx-grid" d={`M0 ${S / 2}H${S}M${S / 2} 0V${S}`} />
          <path className="gx-dots" d={dots} />
          <path className="gx-ellipse" data-testid="ga-ellipse" d={ell} />
        </svg>
        <span className="gx-sc-axis dec">{t('deepsky.ga_log.sc_axis_dec')}</span><span className="gx-sc-axis ra">{t('deepsky.ga_log.sc_axis_ra')}</span>
        {rings.map((r) => <span key={r} className="gx-ring" style={{ left: `${50 + (r / lim) * 50 * Math.SQRT1_2}%`, top: `${50 - (r / lim) * 50 * Math.SQRT1_2}%` }}>{say(r)}</span>)}
      </div>
      <div className="gx-sc-side">
        <Histo h={sc.ra} axis="ra" lim={sc.limit_px} scale={scale} unit={unit} />
        <Histo h={sc.dec} axis="dec" lim={sc.limit_px} scale={scale} unit={unit} />
        <p className="gx-why hint-text" data-testid="ga-sc-why">
          {e.elongation != null ? rich('deepsky.ga_log.sc_why', { angle: String(Math.round(e.angle_deg)), elong: e.elongation.toFixed(2) }) : t('deepsky.ga_log.sc_why_line', { angle: String(Math.round(e.angle_deg)) })}
        </p>
      </div>
    </div>
  )
}

function Histo({ h, axis, lim, scale, unit }: { h: Hist | null; axis: 'ra' | 'dec'; lim: number; scale: number; unit: Unit }) {
  if (!h) return null
  const W = 300, H = 90
  const { bars, bell } = histShape(h)
  const title = t(unit === 'arcsec' ? 'deepsky.ga_log.sc_hist_arcsec' : 'deepsky.ga_log.sc_hist_px', { axis: t(axis === 'ra' ? 'deepsky.ga_log.leg_ra' : 'deepsky.ga_log.leg_dec'), value: toUnit(h.rms_px, scale, unit).toFixed(2) })
  const end = (sign: string) => t(unit === 'arcsec' ? 'deepsky.ga_log.axis_arcsec' : 'deepsky.ga_log.axis_px', { sign, value: String(Number((lim * scale).toPrecision(3))) })
  return (
    <div className={`gx-hist ${axis}`} data-testid={`ga-hist-${axis}`} data-rms={h.rms_px}>
      <b className="gx-hist-title">{title}</b>
      <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" role="img" aria-label={title}>
        {bars.map(([x, w, ht], i) => ht > 0 && <rect key={i} className="gx-bar" x={x * W} width={Math.max(w * W - 1, 1)} y={(1 - ht) * H} height={ht * H} />)}
        <path className="gx-bell" d={linePath(bell, W, H)} />
      </svg>
      <div className="gx-hist-x" aria-hidden="true"><span>{end('−')}</span><span>0</span><span>{end('+')}</span></div>
    </div>
  )
}
