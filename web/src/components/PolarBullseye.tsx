import { t } from '../i18n'

/** Where the axis points against the pole, as the ASIAIR shows it (docs/project/deep-sky/polar-alignment.md, "The bullseye"). */
export type Bullseye = { x_arcmin: number; y_arcmin: number; total_arcmin: number; ring_arcmin: number }

const R = 90 // the outer ring's radius in the 200 x 200 drawing
const MIN_GOOD_PX = 5 // a "good enough" circle smaller than this is drawn at this size, and the screen says it is not to scale

/** The label of a ring: degrees, arcminutes or arcseconds, one key each (the unit signs are part of the language's way of writing). */
export function ringLabel(arcmin: number): string {
  if (arcmin >= 60) return t('polaralign.ring_deg', { n: String(arcmin / 60) })
  if (arcmin >= 1) return t('polaralign.ring_arcmin', { n: String(arcmin) })
  return t('polaralign.ring_arcsec', { n: String(Math.round(arcmin * 60)) })
}

/**
 * The bullseye: the centre is the pole, the dot is the axis (up: too high, right: too far east), inside four rings that auto-scale. It is drawn from the
 * error alone, so it never depends on a star being in the picture. The dot, the rings and the good-enough circle differ by shape and line style, not
 * by colour, so the red theme keeps them apart. `stale` dims the dot and dashes its outline when the value is old.
 */
export function PolarBullseye({ b, goodArcmin, stale = false }: { b: Bullseye; goodArcmin: number; stale?: boolean }) {
  const ring = b.ring_arcmin > 0 ? b.ring_arcmin : 1
  // beyond the outer ring the dot sits on the rim, in the direction of the error
  const far = b.total_arcmin > ring
  const k = far && b.total_arcmin > 0 ? ring / b.total_arcmin : 1
  const cx = 100 + (b.x_arcmin * k / ring) * R
  const cy = 100 - (b.y_arcmin * k / ring) * R
  const good = Math.max(MIN_GOOD_PX, (goodArcmin / ring) * R)
  const notToScale = (goodArcmin / ring) * R < MIN_GOOD_PX
  return (
    <figure className="polar-bullseye" data-testid="polar-bullseye" data-ring={ring} data-total={b.total_arcmin.toFixed(2)} data-stale={stale ? 'yes' : 'no'}>
      <svg viewBox="0 0 200 200" role="img" aria-label={t('polaralign.bullseye_aria', { total: b.total_arcmin.toFixed(1), ring: ringLabel(ring) })}>
        {[1, 2, 3, 4].map((i) => <circle key={i} cx="100" cy="100" r={(R * i) / 4} fill="none" stroke="currentColor" strokeWidth={i === 4 ? 1.5 : 0.6} opacity={i === 4 ? 0.9 : 0.5} />)}
        <line x1="10" y1="100" x2="190" y2="100" stroke="currentColor" strokeWidth="0.6" opacity="0.5" />
        <line x1="100" y1="10" x2="100" y2="190" stroke="currentColor" strokeWidth="0.6" opacity="0.5" />
        <circle data-testid="polar-good" cx="100" cy="100" r={good} fill="none" stroke="currentColor" strokeWidth="1.5" strokeDasharray="4 3" />
        <g opacity={stale ? 0.45 : 1}>
          <circle data-testid="polar-dot" cx={cx} cy={cy} r="6" fill="currentColor" stroke="currentColor" strokeWidth="2" strokeDasharray={stale ? '2 2' : undefined} />
          {far && <path d={`M ${cx - 4} ${cy - 10} L ${cx} ${cy - 16} L ${cx + 4} ${cy - 10}`} fill="none" stroke="currentColor" strokeWidth="1.5" />}
        </g>
        <text x="100" y="8" textAnchor="middle" fontSize="9" fill="currentColor">{ringLabel(ring)}</text>
      </svg>
      <figcaption className="hint-text">
        {t('polaralign.bullseye_legend')}
        {notToScale && <> {t('polaralign.bullseye_not_to_scale')}</>}
        {far && <> {t('polaralign.bullseye_beyond', { total: b.total_arcmin.toFixed(0) })}</>}
      </figcaption>
    </figure>
  )
}
