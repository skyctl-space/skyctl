import { useState } from 'react'
import { api, Status } from '../api'
import { profileOf } from '../profile'
import { ErrorLine, useAction } from './ui'
import { PictureCard } from './PictureCard'
import { MeasuredScale } from './MeasuredScale'
import { useCard } from '../pictureCard'

const arcmin = (a: number) => (a < 100 ? `${a.toFixed(1)}′` : `${(a / 60).toFixed(2)}°`)
const hms = (h: number) => { const t = Math.round(h * 3600); return `${Math.floor(t / 3600)}h ${String(Math.floor((t % 3600) / 60)).padStart(2, '0')}m ${String(t % 60).padStart(2, '0')}s` }
const dms = (d: number) => { const a = Math.abs(d), t = Math.round(a * 3600); return `${d < 0 ? '−' : '+'}${Math.floor(t / 3600)}° ${String(Math.floor((t % 3600) / 60)).padStart(2, '0')}′ ${String(t % 60).padStart(2, '0')}″` }

/**
 * Plate solving, over the picture: a button on the image (for the Moon, planet and Other profiles, where the object is too big or too bright to
 * judge by eye) that opens a card on the picture. The card solves what is on the screen, says where the telescope really points and how far the
 * mount is from that, and then offers Sync and Sync and Go to: nothing moves until one of them is pressed and confirmed.
 */
/** Plate solving applies to the Moon, planet and Other profiles (the object is too big or too bright to judge by eye). */
export function solveApplies(status: Status | null) {
  const prof = profileOf(status)
  return !!status?.camera && (prof === 'moon' || prof === 'planet' || prof === 'other')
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
  const syncWhy = !m ? 'Connect the mount.' : !m.can_sync ? "This mount's driver cannot sync yet." : m.park === 'parked' || m.park === 'parking' ? 'The mount is parked.' : moving ? 'The mount is moving.' : !status.site ? 'Set your site first (More, Site).' : null
  const gotoWhy = syncWhy ?? (!body ? 'Choose where to go.' : body.altitude_deg < 0 ? `${body.name} is below the horizon.` : null)
  const sync = (goto: boolean) => run(async () => { await api('POST', '/solve/sync', goto ? { goto: target, confirm: true } : {}); setAsk(null) })
  // the picture the solver gets is the Still exposure: in Video it is a short one that rarely shows enough stars. The server's own mode is the truth
  // (it is the same after a reload and for every viewer; this browser's choice is sent to it by the Video/Still switch)
  const video = status.camera.manual_exposure === false
  const noPicture = status.camera.manual_exposure === true && status.camera.picture_ready === false
  const modeWhy = video ? 'Video mode: the picture is a short exposure that rarely solves. Use Still and Expose first.' : noPicture ? 'Press Expose first: there is no Still picture yet.' : null
  const solveWhy = modeWhy ?? (!sv?.ready ? sv?.reason ?? null : null)
  const cancel = () => run(async () => { await api('POST', '/solve/cancel') })
  const solveNow = () => run(async () => { setAsk(null); await api('POST', '/solve', { blind }) })
  return (
    <>
      {open && (
        <PictureCard id="solve" home="right" title="Plate solve" testId="solve-card" onClose={() => { closeIt(); setAsk(null) }}>
          <p className="hint-text">Solves the picture on the screen against the stars to find where the telescope really points. Choose Still beside the record button and press <b>Expose</b> first (a 5 to 30 second picture){expS != null ? <>; now <b>{expS >= 1 ? `${expS.toFixed(expS < 10 ? 1 : 0)} s` : `${(expS * 1000).toFixed(0)} ms`}</b>{expS < 1 ? ': too short to show stars' : ''}</> : null}.</p>
          {solving ? (
            <div className="btnrow tight">
              <button type="button" className="wide grow" disabled aria-live="off">Solving… {Math.floor(solve?.seconds ?? 0)} s{solve?.limit_seconds ? ` of ${solve.limit_seconds} s` : ''}</button>
              <button type="button" className="danger" disabled={busy} onClick={() => void cancel()}>Cancel</button>
            </div>
          ) : (
            <button type="button" className="wide" disabled={busy || !!solveWhy} onClick={solveNow} aria-describedby={solveWhy ? 'why-solve' : undefined}>{solve?.phase === 'solved' ? 'Solve again' : 'Solve'}</button>
          )}
          <label className="switch-line"><input type="checkbox" checked={blind} onChange={(e) => setBlind(e.target.checked)} /> <span>Solve without the focal length (it is unknown or wrong): slower, and the stars tell the scale</span></label>
          {solving && solve?.message && <p className="hint-text" role="status" data-testid="solve-doing">{solve.message}</p>}
          {solveWhy && !solving && <p className="gate-why hint-text" id="why-solve" role="note">{solveWhy}</p>}
          {solve?.phase === 'cancelled' && !solving && <p className="hint-text" role="status">Cancelled.</p>}
          {solve?.phase === 'failed' && <p className="solve-fail" role="alert">{solve.message}</p>}
          {solve?.phase === 'solved' && solve.ra_hours != null && solve.dec_deg != null && (
            <div className="solve-result" role="status">
              <p><b>{solve.message}</b>{solve.simulated ? ' (simulated)' : ''}</p>
              <p className="hint-text">The picture points at {hms(solve.ra_hours)}, {dms(solve.dec_deg)}{solve.stars != null ? ` · ${solve.stars} stars` : ''}{solve.rotation_deg != null ? ` · rotated ${Math.round(solve.rotation_deg)}°` : ''}{solve.scale_arcsec_px != null ? ` · ${solve.scale_arcsec_px.toFixed(3)}″ per pixel` : ''}{solve.offset_arcmin != null ? <> · the mount says it is <b>{arcmin(solve.offset_arcmin)}</b> away</> : null}.</p>
              {status.optics.measured_source === 'stars' && <MeasuredScale status={status} />}
              {solve.synced ? <p className="ok">The mount is synced to this position.</p> : !ask && (
                <>
                  <div className="btnrow wrap">
                    <button type="button" className="grow" disabled={!!syncWhy || busy} onClick={() => setAsk('sync')}>Sync</button>
                    <button type="button" className="grow" disabled={!!gotoWhy || busy} onClick={() => setAsk('goto')}>Sync and go to {body?.name ?? '…'}</button>
                  </div>
                  <label className="solve-target"><span>Go to</span>
                    <select aria-label="Go to after the sync" value={target} onChange={(e) => setPicked(e.target.value)}>
                      {bodies.map((b) => <option key={b.id} value={b.id}>{b.name}{b.altitude_deg < 0 ? ' (below the horizon)' : ''}</option>)}
                    </select>
                  </label>
                  {(syncWhy || gotoWhy) && <p className="gate-why hint-text" role="note">{syncWhy ?? gotoWhy}</p>}
                </>
              )}
              {ask && (
                <div className="confirm" role="alertdialog" aria-label={ask === 'goto' ? 'Sync and Go to' : 'Sync'}>
                  <p>{ask === 'goto'
                    ? `The mount is told where it really points${solve.offset_arcmin != null ? ` (its model changes by ${arcmin(solve.offset_arcmin)})` : ''}, then it MOVES to ${body?.name}.`
                    : `The mount is told where it really points${solve.offset_arcmin != null ? `: its model changes by ${arcmin(solve.offset_arcmin)}` : ''}. It moves nothing.`}</p>
                  <div className="btnrow tight">
                    <button type="button" className="grow" onClick={() => setAsk(null)}>Cancel</button>
                    <button type="button" className="danger grow" disabled={busy} onClick={() => void sync(ask === 'goto')}>{ask === 'goto' ? `Sync and go to ${body?.name}` : 'Sync'}</button>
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
