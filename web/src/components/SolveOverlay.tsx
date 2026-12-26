import { onDesktop, onMac } from '../platform'
import { useState } from 'react'
import { api, Status } from '../api'
import { profileOf } from '../profile'
import { ErrorLine, useAction } from './ui'
import { PictureCard } from './PictureCard'
import { MeasuredScale } from './MeasuredScale'
import { useCard } from '../pictureCard'
import { t as tx, rich, tr } from '../i18n'

export const arcmin = (a: number) => (a < 100 ? `${a.toFixed(1)}′` : `${(a / 60).toFixed(2)}°`)
export const hms = (h: number) => { const t = Math.round(h * 3600); return `${Math.floor(t / 3600)}h ${String(Math.floor((t % 3600) / 60)).padStart(2, '0')}m ${String(t % 60).padStart(2, '0')}s` }
export const dms = (d: number) => { const a = Math.abs(d), t = Math.round(a * 3600); return `${d < 0 ? '−' : '+'}${Math.floor(t / 3600)}° ${String(Math.floor((t % 3600) / 60)).padStart(2, '0')}′ ${String(t % 60).padStart(2, '0')}″` }

/**
 * Plate solving, over the picture: a button on the image (for the Moon, planet and Other profiles, where the object is too big or too bright to
 * judge by eye) that opens a card on the picture. The card solves what is on the screen, says where the telescope really points and how far the
 * mount is from that, and then offers Sync and Sync and Go to: nothing moves until one of them is pressed and confirmed.
 */
/** Plate solving applies to the Moon, planet and Other profiles (the object is too big or too bright to judge by eye). */
export function solveApplies(status: Status | null) {
  const prof = profileOf(status)
  return !!status?.camera && (prof === 'moon' || prof === 'planet' || prof === 'other' || prof === 'deep_sky')
}

export function SolveOverlay({ status }: { status: Status | null }) {
  const [open, , closeIt] = useCard('solve')
  const [ask, setAsk] = useState<null | 'sync' | 'goto'>(null)
  const [picked, setPicked] = useState<string | null>(null)
  const [blind, setBlind] = useState(false)
  const { err, busy, run } = useAction()
  const prof = profileOf(status)
  const m = status?.mount
  const sv = status?.solver
  const solve = status?.solve
  if (!solveApplies(status) || !status?.camera) return null
  const bodies = (status.sky_targets ?? []).filter((b) => b.id !== 'sun')
  const initial = prof === 'moon' ? 'moon' : prof === 'planet' ? (status.target?.id ?? bodies.find((b) => b.id !== 'moon')?.id ?? '') : 'moon'
  const target = picked ?? initial
  const body = bodies.find((b) => b.id === target)
  const exp = status.camera.controls.find((c) => c.id === 'exposure_us')?.value
  const expS = exp != null ? exp / 1e6 : null
  const solving = solve?.phase === 'solving'
  const moving = !!status.goto || !!m?.slewing
  const syncWhy = !m ? tx('solveoverlay.connect_the_mount') : !m.can_sync ? tx('solveoverlay.this_mount_s_driver_cannot') : m.park === 'parked' || m.park === 'parking' ? tx('solveoverlay.the_mount_is_parked') : moving ? tx('solveoverlay.the_mount_is_moving') : !status.site ? tx('solveoverlay.set_your_site_first_more') : null
  const gotoWhy = syncWhy ?? (!body ? tx('solveoverlay.choose_where_to_go') : body.altitude_deg < 0 ? tx('solveoverlay.name_is_below_the_horizon', { name: body.name }) : null)
  const sync = (goto: boolean) => run(async () => { await api('POST', '/solve/sync', goto ? { goto: target, confirm: true } : {}); setAsk(null) })
  // the picture the solver gets is the Still exposure: in Video it is a short one that rarely shows enough stars. The server's own mode is the truth
  // (it is the same after a reload and for every viewer; this browser's choice is sent to it by the Video/Still switch)
  const video = status.camera.manual_exposure === false
  const noPicture = status.camera.manual_exposure === true && status.camera.picture_ready === false
  const modeWhy = video ? tx('solveoverlay.video_mode_the_picture_is') : noPicture ? tx('solveoverlay.press_expose_first_there_is') : null
  const solveWhy = modeWhy ?? (!sv?.ready ? (onDesktop(status) ? tx(onMac(status) ? 'macos.solver' : 'windows.solver') : sv?.reason ?? null) : null)
  const cancel = () => run(async () => { await api('POST', '/solve/cancel') })
  const solveNow = () => run(async () => { setAsk(null); await api('POST', '/solve', { blind }) })
  return (
    <>
      {open && (
        <PictureCard id="solve" home="right" title={tx('solveoverlay.plate_solve')} testId="solve-card" onClose={() => { closeIt(); setAsk(null) }}>
          <p className="hint-text">{rich('solveoverlay.solves_the_picture_on_the')}{expS != null ? <>{tx('solveoverlay.now')}{' '}<b>{expS >= 1 ? `${expS.toFixed(expS < 10 ? 1 : 0)} s` : tx('solveoverlay.exps_ms', { expS: (expS * 1000).toFixed(0) })}</b>{expS < 1 ? tx('solveoverlay.too_short_to_show_stars') : ''}</> : null}.</p>
          {solving ? (
            <div className="btnrow tight">
              <button type="button" className="wide grow" disabled aria-live="off">{tx('solveoverlay.solving_seconds_s', { seconds: Math.floor(solve?.seconds ?? 0) })}{solve?.limit_seconds ? tx('solveoverlay.of_limit_seconds_s', { limit_seconds: solve.limit_seconds }) : ''}</button>
              <button type="button" className="danger" disabled={busy} onClick={() => void cancel()}>{tx('solveoverlay.cancel')}</button>
            </div>
          ) : (
            <button type="button" className="wide" disabled={busy || !!solveWhy} onClick={solveNow} aria-describedby={solveWhy ? 'why-solve' : undefined}>{solve?.phase === 'solved' ? tx('solveoverlay.solve_again') : tx('solveoverlay.solve')}</button>
          )}
          <label className="switch-line"><input type="checkbox" checked={blind} onChange={(e) => setBlind(e.target.checked)} /> <span>{tx('solveoverlay.solve_without_the_focal_length')}</span></label>
          {solving && solve?.message && <p className="hint-text" role="status" data-testid="solve-doing">{tr(solve.message_key, solve.message_params, solve.message)}</p>}
          {!solving && sv?.field_arcmin != null && sv.field_arcmin < 10 && <p className="hint-text" id="solve-small-field" role="note" data-testid="solve-small-field">{tx('solveoverlay.small_field', { field: sv.field_arcmin.toFixed(1) })}</p>}
          {solveWhy && !solving && <p className="gate-why hint-text" id="why-solve" role="note">{solveWhy}</p>}
          {solve?.phase === 'cancelled' && !solving && <p className="hint-text" role="status">{tx('solveoverlay.cancelled')}</p>}
          {solve?.phase === 'failed' && <p className="solve-fail" role="alert">{tr(solve.message_key, solve.message_params, solve.message)}</p>}
          {solve?.phase === 'solved' && solve.ra_hours != null && solve.dec_deg != null && (
            <div className="solve-result" role="status">
              <p><b>{tr(solve.message_key, solve.message_params, solve.message)}</b>{solve.simulated ? tx('solveoverlay.simulated') : ''}</p>
              <p className="hint-text">{tx('solveoverlay.the_picture_points_at_ra', { ra_hours: hms(solve.ra_hours), dec_deg: dms(solve.dec_deg) })}{solve.stars != null ? tx('solveoverlay.stars_stars', { stars: solve.stars }) : ''}{solve.rotation_deg != null ? tx('solveoverlay.rotated_rotation_deg', { rotation_deg: Math.round(solve.rotation_deg) }) : ''}{solve.scale_arcsec_px != null ? tx('solveoverlay.scale_arcsec_px_per_pixel', { scale_arcsec_px: solve.scale_arcsec_px.toFixed(3) }) : ''}{solve.offset_arcmin != null ? <>{' '}{rich('solveoverlay.the_mount_says_it_is', { offset_arcmin: arcmin(solve.offset_arcmin) })}</> : null}.</p>
              {status.optics.measured_source === 'stars' && <MeasuredScale status={status} />}
              {solve.synced ? <p className="ok">{tx('solveoverlay.the_mount_is_synced_to')}</p> : !ask && (
                <>
                  <div className="btnrow wrap">
                    <button type="button" className="grow" disabled={!!syncWhy || busy} onClick={() => setAsk('sync')}>{tx('solveoverlay.sync')}</button>
                    <button type="button" className="grow" disabled={!!gotoWhy || busy} onClick={() => setAsk('goto')}>{tx('solveoverlay.sync_and_go_to_name', { name: body?.name ?? '…' })}</button>
                  </div>
                  <label className="solve-target"><span>{tx('solveoverlay.go_to')}</span>
                    <select aria-label={tx('solveoverlay.go_to_after_the_sync')} value={target} onChange={(e) => setPicked(e.target.value)}>
                      {bodies.map((b) => <option key={b.id} value={b.id}>{b.name}{b.altitude_deg < 0 ? tx('solveoverlay.below_the_horizon') : ''}</option>)}
                    </select>
                  </label>
                  {(syncWhy || gotoWhy) && <p className="gate-why hint-text" role="note">{syncWhy ?? gotoWhy}</p>}
                </>
              )}
              {ask && (
                <div className="confirm" role="alertdialog" aria-label={ask === 'goto' ? tx('solveoverlay.sync_and_go_to') : tx('solveoverlay.sync')}>
                  <p>{ask === 'goto'
                    ? tx(solve.offset_arcmin != null ? 'solveoverlay.told_then_moves_offset' : 'solveoverlay.told_then_moves', { offset_arcmin: solve.offset_arcmin != null ? arcmin(solve.offset_arcmin) : '', name: body?.name })
                    : tx(solve.offset_arcmin != null ? 'solveoverlay.told_moves_nothing_offset' : 'solveoverlay.told_moves_nothing', { offset_arcmin: solve.offset_arcmin != null ? arcmin(solve.offset_arcmin) : '' })}</p>
                  <div className="btnrow tight">
                    <button type="button" className="grow" onClick={() => setAsk(null)}>{tx('solveoverlay.cancel')}</button>
                    <button type="button" className="danger grow" disabled={busy} onClick={() => void sync(ask === 'goto')}>{ask === 'goto' ? tx('solveoverlay.sync_and_go_to_name', { name: body?.name }) : tx('solveoverlay.sync')}</button>
                  </div>
                </div>
              )}
            </div>
          )}
          <ErrorLine error={err} />
        </PictureCard>
      )}
    </>
  )
}
