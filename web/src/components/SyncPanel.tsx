import { useState } from 'react'
import { api, Status } from '../api'
import { profileOf } from '../profile'
import { ErrorLine, useAction } from './ui'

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
  const [ask, setAsk] = useState(false)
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
  const name = target === '' ? 'the object' : target === 'moon' ? 'the Moon' : planet?.name ?? 'the Sun'
  const alt = target === 'sun' ? sky?.altitude_deg : planet?.altitude_deg
  const accuracy = target === 'sun' || target === 'moon' ? 'good to under an arcminute' : 'good to a few arcminutes'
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
  const why = !status.site ? 'Set your site first (More, Site).'
    : disabled || m.slewing ? 'The mount is moving: sync when it has stopped.'
    : m.park === 'parked' || m.park === 'parking' ? 'The mount is parked.'
    : target === '' ? 'Choose the object you centred.'
    : alt != null && alt < 0 ? `${name} is below the horizon.`
    : !cam ? 'Open the camera.'
    : !loc ? 'No object is found in the picture: centre it first.'
    : null
  const label = (b: { name: string; altitude_deg: number }) => `${b.name} · ${b.altitude_deg < 0 ? 'not up (below the horizon)' : `${b.altitude_deg.toFixed(0)}° up`}`
  const sync = () => run(async () => { await api('POST', '/mount/sync', { target }); setAsk(false) })
  return (
    <div className="sync" data-tour="sync">
      <h3>Sync the mount to what is in view</h3>
      <p className="hint-text">Frame the object in the picture, choose it here and sync: the mount's pointing model is corrected there, so later Go to's land closer. On a ZWO mount any framing in view works (the app corrects for the distance from the centre, using the guiding calibration of this side of the pier); on other mounts centre it first (the pad, or Hold position). A sync moves nothing.</p>
      <select className="goto-target" aria-label="Sync target" value={target} onChange={(e) => { setPicked(e.target.value); setAsk(false) }}>
        {target === '' && <option value="" disabled>Choose the object…</option>}
        <option value="sun">{sky ? label({ name: 'Sun', altitude_deg: sky.altitude_deg }) : 'Sun'}</option>
        {bodies.map((b) => <option key={b.id} value={b.id}>{label(b)}</option>)}
      </select>
      {centre && !centre.ok && !why && <p className="hint-text" role="status">{name} is {Math.round(centre.px)} px{centre.arcmin != null ? ` (${centre.arcmin.toFixed(1)}′)` : ''} from the middle of the sensor: a ZWO mount with a guiding calibration for this side of the pier corrects for that, any other mount asks you to centre it first.</p>}
      {off != null && target !== '' && <p className="hint-text" role="status">The mount says it points {off < 100 ? off.toFixed(1) : (off / 60).toFixed(1)}{off < 100 ? '′' : '°'} from {name} (the position of {name} is {accuracy}).</p>}
      {!ask ? (
        <button type="button" className="wide" disabled={!!why || busy} aria-describedby={why ? 'why-sync' : undefined} onClick={() => setAsk(true)}>Sync to {name}</button>
      ) : (
        <div className="confirm" role="alertdialog" aria-label={`Sync to ${name}`}>
          <p>This tells the mount that where it points now is where {name} is{off != null ? `: its model changes by about ${off < 100 ? `${off.toFixed(1)}′` : `${(off / 60).toFixed(1)}°`}` : ''}. Do it with {name} in the picture (centred, or on a ZWO mount anywhere in view), and with the mount on the side of the pier it took for {name} (a Go to chooses it). It moves nothing and can be undone by another sync or by searching home.{target !== 'sun' && target !== 'moon' ? ' The planet\'s position is good to a few arcminutes, so this is a rough correction.' : ''}</p>
          <div className="btnrow tight">
            <button type="button" className="grow" onClick={() => setAsk(false)}>Cancel</button>
            <button type="button" className="danger grow" disabled={busy} onClick={sync}>{`Sync to ${name}`}</button>
          </div>
        </div>
      )}
      {why && <p className="gate-why hint-text" id="why-sync" role="note">{why}</p>}
      <ErrorLine error={err} />
    </div>
  )
}
