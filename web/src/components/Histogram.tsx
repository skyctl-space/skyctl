import { t } from '../i18n'
/** The three curves differ in line style as well as hue (solid, dashed, dotted), and each channel has its letter in the legend and on its clip marker.
 *  The colours are theme variables (--hist-r/g/b) so every stroke keeps at least 3:1 against the plot in the night and the day theme. */
const CH = [
  { k: 'R', name: 'red', fill: 'var(--hist-r)', dash: undefined },
  { k: 'G', name: 'green', fill: 'var(--hist-g)', dash: '7 4' },
  { k: 'B', name: 'blue', fill: 'var(--hist-b)', dash: '1.5 4' },
] as const

/**
 * A smooth curve over the 100 x 30 box for one channel: the counts are lightly averaged with their neighbours (the 256 bins of a 16-bit picture are
 * noisy, and an 8-bit camera fills only its own 256 levels, which shows as teeth) and drawn through the bin centres as a Catmull-Rom spline. The first
 * and the last bin (black and full scale) are not blended into their neighbours: a pile-up there is the news. Square-root scale, so small
 * populations stay visible. A few hundred points: no measurable cost.
 */
function smoothed(bins: number[]): number[] {
  if (bins.length < 4) return bins
  const out = bins.slice()
  for (let i = 1; i < bins.length - 1; i++) {
    const a = i === 1 ? bins[i] : bins[i - 1], c = i === bins.length - 2 ? bins[i] : bins[i + 1]
    out[i] = 0.25 * a + 0.5 * bins[i] + 0.25 * c
  }
  return out
}
function area(bins: number[], max: number, log = false): string {
  const v = smoothed(bins)
  const w = 100 / v.length
  const pt = (i: number): [number, number] => [(i + 0.5) * w, 30 - Math.min(1, (log ? logv(v[i]) : Math.sqrt(v[i])) / max) * 30]
  const P = v.map((_, i) => pt(i))
  let d = `M0 30L${P[0][0].toFixed(2)} ${P[0][1].toFixed(2)}`
  for (let i = 0; i < P.length - 1; i++) {
    const p0 = P[Math.max(0, i - 1)], p1 = P[i], p2 = P[i + 1], p3 = P[Math.min(P.length - 1, i + 2)]
    // Catmull-Rom to a cubic Bezier, kept inside the box so the curve never leaves the plot
    const c1: [number, number] = [p1[0] + (p2[0] - p0[0]) / 6, Math.min(30, Math.max(0, p1[1] + (p2[1] - p0[1]) / 6))]
    const c2: [number, number] = [p2[0] - (p3[0] - p1[0]) / 6, Math.min(30, Math.max(0, p2[1] - (p3[1] - p1[1]) / 6))]
    d += `C${c1[0].toFixed(2)} ${c1[1].toFixed(2)} ${c2[0].toFixed(2)} ${c2[1].toFixed(2)} ${p2[0].toFixed(2)} ${p2[1].toFixed(2)}`
  }
  return d + `L${P[P.length - 1][0].toFixed(2)} 30Z`
}

/**
 * What a planet's histogram needs. A planet is a tenth of a percent of the frame on black sky: the first bin holds nearly every pixel and everything
 * else is invisible on a square-root scale. So the sky bin is left out of the scaling (it is drawn at full height), the counts are on a log scale
 * (a fraction of 1e-6 is the floor, one subsampled pixel is about 2.5e-5) and the brightness axis is cut where the last pixels are (`shown` bins of
 * the 256, with a margin), so the planet's own brightness fills the plot.
 */
const FLOOR = 1e-6
const logv = (b: number) => Math.max(0, Math.log10(Math.max(b, FLOOR) / FLOOR))
function planetView(series: number[][]): { shown: number; max: number } {
  const n = series[0]?.length ?? 0
  let hi = 1
  for (const s of series) for (let i = n - 1; i >= 1; i--) if (s[i] > 1e-5) { hi = Math.max(hi, i); break }
  const shown = Math.min(n, Math.max(Math.round(n / 8), Math.ceil(hi * 1.25) + 2))
  let max = 1e-6
  for (const s of series) for (let i = 1; i < shown; i++) max = Math.max(max, logv(s[i]))
  return { shown, max }
}
/** How much of full scale the planet's histogram shows, as a percentage (for the caption). */
export function planetScalePct(bins: number[], rgb?: number[][] | null): number {
  const series = rgb && rgb.length === 3 && rgb[0].length ? rgb : [bins]
  return Math.round((planetView(series).shown / (series[0].length || 1)) * 100)
}

/**
 * The bars of a histogram: a single blue-grey series for a mono camera; for a colour camera three overlaid curves (red, green, blue)
 * with a stroke so they read in sunlight, and a marker at the right edge for every channel that clips.
 */
export function HistPlot({ bins, rgb, clipped, className, hidden, planet }: { bins: number[]; rgb?: number[][] | null; saturatedRgb?: number[] | null; clipped: boolean; className?: string; hidden?: boolean; /** the planet's view: the sky left out, log counts, the brightness axis cut where the planet's pixels end */ planet?: boolean }) {
  const a11y = hidden ? { 'aria-hidden': true as const } : { role: 'img' as const, 'aria-label': rgb ? t('histogram.histogram_of_pixel_brightness_per') : t('histogram.histogram_of_pixel_brightness') }
  if (rgb && rgb.length === 3 && rgb[0].length) {
    const pv = planet ? planetView(rgb) : null
    const max = pv ? pv.max : Math.max(...rgb.flat().map(Math.sqrt), 1e-6)
    return (
      <svg className={`${className ?? ''} hist-rgb`.trim()} viewBox="0 0 100 30" preserveAspectRatio="none" data-testid="hist-rgb" {...a11y}>
        {CH.map((c, i) => <path key={c.k} d={area(pv ? rgb[i].slice(0, pv.shown) : rgb[i], max, !!pv)} fillOpacity={0.3} style={{ fill: c.fill, stroke: c.fill }} strokeWidth={2} strokeDasharray={c.dash} strokeLinecap="round" vectorEffect="non-scaling-stroke" data-channel={c.k} />)}
      </svg>
    )
  }
  const pv = planet ? planetView([bins]) : null
  const shownBins = pv ? bins.slice(0, pv.shown) : bins
  const max = pv ? pv.max : Math.max(...bins.map(Math.sqrt), 1e-6)
  return (
    <svg className={className} viewBox="0 0 100 30" preserveAspectRatio="none" {...a11y}>
      <path d={area(shownBins, max, !!pv)} style={{ fill: 'var(--hist-m)', stroke: 'var(--hist-m)', fillOpacity: 0.45 }} strokeWidth={1.5} vectorEffect="non-scaling-stroke" strokeLinejoin="round" />
      {!pv && clipped && <rect x={98.6} y={0} width={1.4} height={30} style={{ fill: 'var(--bad)' }} />}
    </svg>
  )
}

/** "R 1.2%, B 0.4%" for the channels at full scale, or '' when none are. */
export function clipText(sat: number[] | null | undefined): string {
  if (!sat) return ''
  return CH.map((c, i) => (sat[i] > 0.001 ? `${c.k} ${(sat[i] * 100).toFixed(1)}%` : '')).filter(Boolean).join(', ')
}

/** Pixel-level histogram with a clipping warning. A colour camera gets one curve per channel, in its colour. */
export function Histogram({ bins, saturated, rgb, saturatedRgb, planetClip }: { bins: number[]; saturated: number; rgb?: number[][] | null; saturatedRgb?: number[] | null; planetClip?: { clipped: boolean; value: string } | null }) {
  if (!bins.length) return null
  // the planet profile judges clipping by the brightest part of the picture (a planet is a tenth of a percent of the frame)
  const clipped = planetClip ? planetClip.clipped : saturated > 0.001
  const which = clipText(saturatedRgb)
  return (
    <div className="hist">
      <HistPlot bins={bins} rgb={rgb} saturatedRgb={saturatedRgb} clipped={clipped} planet={!!planetClip} />
      {planetClip && <div className="hint-text hist-scale">{t('histogram.the_planet_s_pixels_only', { bins: planetScalePct(bins, rgb) })}</div>}
      {rgb && saturatedRgb && (
        <div className="hist-clip" aria-hidden="true">
          {CH.map((c, i) => (saturatedRgb[i] ?? 0) > 0.001 && <b key={c.k} data-clip={c.k} style={{ background: c.fill }}>{c.k}</b>)}
        </div>
      )}
      <div className="hist-foot">
        <div className={`hist-msg ${clipped ? 'bad' : 'ok'}`} role={clipped ? 'alert' : undefined}>
          {planetClip
            ? (clipped ? t('histogram.clipping_the_brightest_part_of', { value: planetClip.value }) : t('histogram.no_clipping'))
            : clipped
            ? (which ? `Clipping: ${which} of the ${which.includes(',') ? 'channels' : 'channel'}'s pixels at full scale. Reduce exposure or gain.` : t('histogram.clipping_saturated_of_pixels_at', { saturated: (saturated * 100).toFixed(1) }))
            : t('histogram.no_clipping')}
        </div>
        {rgb && (
          <div className="hist-legend" aria-hidden="true">
            {CH.map((c) => (
              <span key={c.k}>
                <svg viewBox="0 0 26 10"><line x1="2" y1="5" x2="24" y2="5" style={{ stroke: c.fill }} strokeWidth="2.4" strokeDasharray={c.dash} strokeLinecap="round" /></svg>
                {c.k}
              </span>
            ))}
          </div>
        )}
      </div>
    </div>
  )
}
