import { useState } from 'react'
import { api, Status } from '../api'
import { profileOf } from '../profile'
import { ErrorLine, useAction } from './ui'
import { t } from '../i18n'

/** The angle between two equatorial positions (RA in hours, Dec in degrees), in arcminutes. */
function separationArcmin(ra1: number, dec1: number, ra2: number, dec2: number): number {
  const r = Math.PI / 180
  const c = Math.sin(dec1 * r) * Math.sin(dec2 * r) + Math.cos(dec1 * r) * Math.cos(dec2 * r) * Math.cos((ra1 - ra2) * 15 * r)
  return (Math.acos(Math.min(1, Math.max(-1, c))) * 180 / Math.PI) * 60
}

/**
 * Sync the mount to what is in view: with the object in the picture (centred, or on a ZWO mount anywhere in view), tell the mount that where it points now is where the object is, so its
 * pointing model is corrected and later Go to's land closer. A sync moves nothing. The ephemeris decides where the object is: under an arcminute for the
 * Sun and the Moon, a few arcminutes for the planets (so a planet sync is a rough correction: better than a Go to that is far off, not better than a good one).
 */
export function SyncPanel({ status, disabled }: { status: Status; disabled: boolean }) {
  const { err, busy, run } = useAction()
  const [picked, setPicked] = useState<string | null>(null)
  const [ask, setAsk] = useState<'object' | 'centre' | null>(null)
  const m = status.mount
  if (!m?.can_sync) return null
  const prof = profileOf(status)
  const bodies = status.sky_targets ?? []
  const sky = status.sky_sun
  // the same start as the Go to list: the Sun for the Sun profiles, the Moon for the Moon profile, nothing for the planets
  const initial = prof === 'moon' ? 'moon' : prof === 'planet' ? '' : 'sun'
  const target = picked ?? initial
  const planet = bodies.find((b) => b.id === target)
  const isSky = target === 'sun' ? sky : planet
  const name = target === '' ? t('syncpanel.the_object') : target === 'moon' ? t('syncpanel.the_moon') : planet?.name ?? t('syncpanel.the_sun')
  const alt = target === 'sun' ? sky?.altitude_deg : planet?.altitude_deg
  const point = m.pointing
  const off = isSky && point ? separationArcmin(point.ra_hours, point.dec_deg, isSky.ra_hours, isSky.dec_deg) : null
  // where the object is in the picture, against the optical axis (the middle of the sensor: a region of interest is not the axis)
  const cam = status.camera
  const roi = status.roi
  const loc = status.sun
  let centre: { px: number; arcmin: number | null; ok: boolean } | null = null
  if (cam && loc) {
    const [sw, sh, ox, oy, k] = roi ? [roi.sensor_width, roi.sensor_height, roi.x, roi.y, roi.width / Math.max(1, cam.width)] : [cam.width, cam.height, 0, 0, 1]
    const px = Math.hypot(ox + loc.pos.x * k - sw / 2, oy + loc.pos.y * k - sh / 2)
    const sc = status.optics.scale_arcsec_per_px
    centre = { px, arcmin: sc ? (px * sc) / 60 : null, ok: px <= 0.08 * Math.min(sw, sh) }
  }
  const whyBase = !status.site ? t('syncpanel.set_your_site_first_more')
    : disabled || m.slewing ? t('syncpanel.the_mount_is_moving_sync')
    : m.park === 'parked' || m.park === 'parking' ? t('syncpanel.the_mount_is_parked')
    : target === '' ? t('syncpanel.choose_the_object_you_centred')
    : alt != null && alt < 0 ? t('syncpanel.name_is_below_the_horizon', { name })
    : target !== '' && status.sync_crossed?.some((c) => c.target === target) ? t('syncpanel.tracked_across_the_meridian', { name })
    : !cam ? t('syncpanel.open_the_camera')
    : null
  const whyObject = whyBase ?? (!loc ? t('syncpanel.no_object_is_found_in') : null)
  // the Moon larger than the field has no limb to find: the person says the middle of the picture is its centre (no detection needed, so no gate on `loc`)
  const whyCentre = whyBase ?? (target !== 'moon' ? t('syncpanel.the_middle_is_only_for_the_moon') : null)
  const label = (b: { name: string; altitude_deg: number }) => `${b.name} · ${b.altitude_deg < 0 ? t('syncpanel.not_up_below_the_horizon') : t('syncpanel.altitude_deg_up', { altitude_deg: b.altitude_deg.toFixed(0) })}`
  const sync = (centred: boolean) => run(async () => { await api('POST', '/mount/sync', centred ? { target, centred: true } : { target }); setAsk(null) })
  return (
    <div className="sync" data-tour="sync">
      <h3>{t('syncpanel.sync_the_mount_to_what')}</h3>
      <p className="hint-text">{t('syncpanel.frame_the_object_short')}</p>
      <details className="sync-more"><summary>{t('syncpanel.how_a_sync_works')}</summary><p className="hint-text">{t('syncpanel.frame_the_object_in_the')}</p></details>
      {target === 'moon' && <p className="hint-text">{t('syncpanel.the_moon_fills_the_picture')}</p>}
      <select className="goto-target" aria-label={t('syncpanel.sync_target')} value={target} onChange={(e) => { setPicked(e.target.value); setAsk(null) }}>
        {target === '' && <option value="" disabled>{t('syncpanel.choose_the_object')}</option>}
        <option value="sun">{sky ? label({ name: 'Sun', altitude_deg: sky.altitude_deg }) : t('syncpanel.sun')}</option>
        {bodies.map((b) => <option key={b.id} value={b.id}>{label(b)}</option>)}
      </select>
      {centre && !centre.ok && !whyObject && <p className="hint-text" role="status">{t('syncpanel.name_is_px_px', { name: name.charAt(0).toUpperCase() + name.slice(1), px: Math.round(centre.px) })}{centre.arcmin != null ? ` (${centre.arcmin.toFixed(1)}′)` : ''}{' '}{t('syncpanel.from_the_middle_of_the')}</p>}
      {off != null && target !== '' && <p className="hint-text" role="status">{t('syncpanel.the_mount_says_it_points', { off: off < 100 ? off.toFixed(1) : (off / 60).toFixed(1), off2: off < 100 ? '′' : '°', name })}</p>}
      {!ask ? (
        <>
          <button type="button" className="wide" disabled={!!whyObject || busy} aria-describedby={whyObject ? 'why-sync' : undefined} onClick={() => setAsk('object')}>{t('syncpanel.sync_to_name', { name })}</button>
          {whyObject && <p className="gate-why hint-text" id="why-sync" role="note">{whyObject}</p>}
          <button type="button" className="wide" disabled={!!whyCentre || busy} aria-describedby={whyCentre ? 'why-sync-centre' : undefined} onClick={() => setAsk('centre')}>{t('syncpanel.the_middle_of_the_picture_is')}</button>
          {whyCentre && target !== '' && <p className="gate-why hint-text" id="why-sync-centre" role="note">{whyCentre}</p>}
        </>
      ) : ask === 'centre' ? (
        <div className="confirm" role="alertdialog" aria-label={t('syncpanel.the_middle_of_the_picture_is')}>
          <p>{t('syncpanel.the_middle_confirm')}</p>
          <div className="btnrow tight">
            <button type="button" className="grow" onClick={() => setAsk(null)}>{t('syncpanel.cancel')}</button>
            <button type="button" className="danger grow" disabled={busy} onClick={() => sync(true)}>{t('syncpanel.the_middle_of_the_picture_is')}</button>
          </div>
        </div>
      ) : (
        <div className="confirm" role="alertdialog" aria-label={t('syncpanel.sync_to_name', { name })}>
          <p>{t('syncpanel.this_tells_the_mount_that', { name })}{off != null ? `: its model changes by about ${off < 100 ? `${off.toFixed(1)}′` : `${(off / 60).toFixed(1)}°`}` : ''}{t('syncpanel.do_it_with_name_in', { name, name2: name })}{target !== 'sun' && target !== 'moon' ? t('syncpanel.the_planet_s_position_is') : ''}</p>
          <div className="btnrow tight">
            <button type="button" className="grow" onClick={() => setAsk(null)}>{t('syncpanel.cancel')}</button>
            <button type="button" className="danger grow" disabled={busy} onClick={() => sync(false)}>{t('syncpanel.sync_to_name', { name })}</button>
          </div>
        </div>
      )}
      <ErrorLine error={err} />
    </div>
  )
}
