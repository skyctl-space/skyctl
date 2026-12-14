import { api, Optics, Status } from '../api'
import { profileOf } from '../profile'
import { ErrorLine, useAction } from './ui'
import { t, rich } from '../i18n'

const BODY: Record<string, string> = { sun_white: 'Sun', sun_ha: 'Sun', get moon() { return t('measuredscale.moon') }, planet: 'planet', other: 'target' }
export const differs = (o: Optics) => o.suggested_multiplier != null && o.focal_length_mm != null && Math.abs(o.suggested_multiplier / o.focal_multiplier - 1) > 0.03

/**
 * The one place that compares the optical setup with what the picture says and offers to adopt it. What the picture says comes from the stars (a plate
 * solve measured the scale: the better number, no disc needed) or, failing that, from the size of the Sun, Moon or planet in it; the server picks
 * (`optics.measured_source`) and the wording follows. Shown in More, Optics and under a plate solve's result, so there is one way to correct the optics.
 */
export function MeasuredScale({ status }: { status: Status | null }) {
  const o = status?.optics
  const { err, run } = useAction()
  if (!o) return null
  const body = BODY[profileOf(status)] ?? 'target'
  const apply = (focal: number | null, mult: number) => run(async () => { await api('PUT', '/optics', { focal_length_mm: focal, focal_multiplier: mult, pixel_size_um: o.pixel_size_override_um, binning: o.binning }) })
  const stars = o.measured_source === 'stars'
  const what = stars ? t('measuredscale.the_stars_in_the_plate') : t('measuredscale.the_measured_size_of_the', { body })
  const sm = o.suggested_multiplier
  const eff = o.suggested_effective_focal_mm
  let out = null
  if (o.focal_length_mm == null) {
    out = eff != null ? (
      <div className="measure">
        <p className="hint-text">{t('measuredscale.no_focal_length_entered_but', { what, eff: eff.toFixed(0) })}</p>
        <button type="button" className="wide" onClick={() => apply(Math.round(eff), 1)}>{t('measuredscale.set_effective_focal_length_to', { eff: eff.toFixed(0) })}</button>
      </div>
    ) : null
  } else if (sm == null) {
    out = null
  } else if (!differs(o)) {
    out = <p className="hint-text measure ok-line">{t('measuredscale.barlow_reducer_matches_what_focal', { what, focal_multiplier: o.focal_multiplier })}</p>
  } else {
    const rough = !stars && o.expected_radius_px != null && o.expected_radius_px > 1400
    out = (
      <div className="measure">
        {stars ? (
          <p className="measure-line">{rich('measuredscale.size_check_the_stars_say', { measured_scale_arcsec_px: o.measured_scale_arcsec_px?.toFixed(3), focal_length_mm: o.focal_length_mm, focal_multiplier: o.focal_multiplier, scale_arcsec_per_px: o.scale_arcsec_per_px?.toFixed(3), sm: sm.toFixed(2), eff: eff?.toFixed(0) })}</p>
        ) : (
          <p className="measure-line">{rich('measuredscale.size_check_the_edge_of', { body, measured_radius_px: o.measured_radius_px?.toFixed(0), focal_length_mm: o.focal_length_mm, focal_multiplier: o.focal_multiplier, expected_radius_px: o.expected_radius_px?.toFixed(0), sm: sm.toFixed(2) })}</p>
        )}
        {rough && <p className="hint-text">{t('measuredscale.the_body_is_bigger_than', { body })}</p>}
        <p className="hint-text">{t('measuredscale.a_barlow_s_real_factor')}</p>
        <div className="btnrow tight wrap">
          <button type="button" className="primary grow" onClick={() => apply(o.focal_length_mm, Math.round(sm * 1000) / 1000)}>{t('measuredscale.use_measured_sm', { sm: sm.toFixed(2) })}</button>
          {eff != null && <button type="button" className="grow" onClick={() => apply(Math.round(eff), 1)}>{t('measuredscale.or_set_the_focal_length', { eff: eff.toFixed(0) })}</button>}
        </div>
      </div>
    )
  }
  return <>{out}<ErrorLine error={err} /></>
}
