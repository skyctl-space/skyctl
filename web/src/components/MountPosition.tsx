import { Status } from '../api'
import { t as tx, rich } from '../i18n'

const pad2 = (n: number) => String(n).padStart(2, '0')
/** Right ascension in hours as 05h 12m 03s. */
export const hms = (h: number) => {
  const t = Math.round((((h % 24) + 24) % 24) * 3600)
  return `${pad2(Math.floor(t / 3600) % 24)}h ${pad2(Math.floor(t / 60) % 60)}m ${pad2(t % 60)}s`
}
/** Declination in degrees as +21° 32′. */
export const dms = (d: number) => {
  const m = Math.round(Math.abs(d) * 60)
  return `${d < 0 ? '−' : '+'}${Math.floor(m / 60)}° ${pad2(m % 60)}′`
}
export const spanText = (m: number) => {
  const a = Math.abs(m)
  return a >= 90 ? tx('mountposition.a_h_a2_min', { a: Math.floor(a / 60), a2: pad2(Math.round(a % 60)) }) : tx('mountposition.a_min', { a: Math.round(a) })
}

/** How long until the mount's own pointing crosses the meridian, and what the automatic flip will do about it. Null without a reading and a saved site. */
/** A bearing in whole degrees, 0 to 359: 359.6 is 0, never 360. */
export const azDeg = (deg: number) => ((Math.round(deg) % 360) + 360) % 360

export function meridianText(status: Status | null): { text: string; tone: 'warn' | '' } | null {
  const m = status?.mount?.pointing?.minutes_to_meridian
  if (m == null) return null
  const af = status?.auto_flip
  const armed = !!af?.enabled && af.stage !== 'off'
  if (m >= 0) {
    const flipAt = armed ? tx('mountposition.automatic_flip_value_from_now', { value: spanText(m + (af?.flip_min ?? 0)) }) : ''
    return { text: tx('mountposition.meridian_in_value_flipat', { value: spanText(m), flipAt }), tone: m < 10 && !armed ? 'warn' : '' }
  }
  return { text: tx('mountposition.past_the_meridian_by_value', { value: spanText(m), armed: armed ? '' : tx('mountposition.flip_soon_most_mounts_stop') }), tone: armed ? '' : 'warn' }
}

/** Where the mount says it points and how long until the meridian flip, with fixed rows so nothing moves under the thumb (ADR 0022). */
export function MountPosition({ status }: { status: Status }) {
  const p = status.mount?.pointing
  const mer = meridianText(status)
  return (
    <div className="mount-pos" data-tour="mount-position" aria-live="polite">
      <div className="mp-title">{tx('mountposition.mount_points_at')}</div>
      <div className="mp-row">
        {p ? (
          <>{rich('mountposition.ra_ra_hours_dec_dec', { ra_hours: hms(p.ra_hours), dec_deg: dms(p.dec_deg) })}{p.altitude_deg != null && p.azimuth_deg != null && <>{' '}{rich('mountposition.alt_altitude_deg_az_azimuth', { altitude_deg: p.altitude_deg.toFixed(0), azimuth_deg: azDeg(p.azimuth_deg) })}</>}</>
        ) : <span className="muted">{tx('mountposition.not_reported_yet')}</span>}
      </div>
      <div className={tx('mountposition.mp_row_tone', { tone: mer?.tone ?? '' })}>{mer ? mer.text : <span className="muted">{p ? tx('mountposition.set_your_site_more_to') : ' '}</span>}</div>
    </div>
  )
}
