import { useEffect, useRef, useState } from 'react'
import { api, Status } from '../api'
import { closeCard, openCard, useCard } from '../pictureCard'
import { ErrorLine, useAction } from './ui'
import { PictureCard } from './PictureCard'
import { GoToSun } from './AimTab'

const hms = (h: number) => { const t = Math.round(h * 3600); return `${Math.floor(t / 3600)}h ${String(Math.floor((t % 3600) / 60)).padStart(2, '0')}m ${String(t % 60).padStart(2, '0')}s` }
const dms = (d: number) => { const a = Math.abs(d), t = Math.round(a * 3600); return `${d < 0 ? '−' : '+'}${Math.floor(t / 3600)}° ${String(Math.floor((t % 3600) / 60)).padStart(2, '0')}′ ${String(t % 60).padStart(2, '0')}″` }
const dist = (deg: number) => (deg < 1 ? `${(deg * 60).toFixed(1)}′` : `${deg.toFixed(1)}°`)
const pos = (ra: number, dec: number) => `${hms(ra)}   ${dms(dec)}`

/** Angle between two equatorial positions, in degrees. */
function separation(ra1: number, dec1: number, ra2: number, dec2: number) {
  const r = Math.PI / 180
  const a1 = ra1 * 15 * r, a2 = ra2 * 15 * r, d1 = dec1 * r, d2 = dec2 * r
  const c = Math.sin(d1) * Math.sin(d2) + Math.cos(d1) * Math.cos(d2) * Math.cos(a1 - a2)
  return Math.acos(Math.min(1, Math.max(-1, c))) / r
}

/**
 * A Go to, on the picture: where it is going, where the mount points now, how far is left and a Stop. Close hides the card, the slew goes on and
 * a chip stays on the picture. When the mount arrives the card says how far from the target it stopped, then closes by itself.
 */
export function GotoCard({ status, openMore }: { status: Status | null; openMore?: (focus: string) => void }) {
  const [open, , closeIt] = useCard('goto')
  const { err, run } = useAction()
  const g = status?.goto ?? null
  const bodies = status?.sky_targets ?? []
  const name = (id: string) => (id === 'sun' ? 'the Sun' : bodies.find((b) => b.id === id)?.name ?? id)
  // the Go to as it was last seen, to say how it ended
  const last = useRef<NonNullable<Status['goto']> | null>(null)
  const [ended, setEnded] = useState<NonNullable<Status['goto']> | null>(null)
  const was = useRef(false)
  useEffect(() => {
    if (g) {
      if (!was.current) openCard('goto') // a Go to starting shows its card; one card at a time
      was.current = true
      last.current = g
      setEnded(null)
    } else if (was.current) {
      was.current = false
      setEnded(last.current)
    }
  }, [g]) // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    if (!ended) return
    const t = setTimeout(() => { setEnded(null); closeCard('goto') }, 8000)
    return () => clearTimeout(t)
  }, [ended])
  const shown = g ?? ended
  if (!open) return null
  const p = status?.mount?.pointing
  const left = shown ? (g ? g.distance_deg : p ? separation(p.ra_hours, p.dec_deg, shown.ra_hours, shown.dec_deg) : null) : null
  const title = shown ? `${g ? 'Going to' : 'Arrived at'} ${name(shown.target)}` : 'Go to'
  const stop = () => run(() => api('POST', '/mount/stop'))
  const stopBtn = g ? <button type="button" className="danger solve-stop" onClick={() => void stop()}>STOP</button> : null
  return (
    <PictureCard id="goto" home="right" title={title} label="Go to" testId="goto-card" onClose={closeIt} extra={stopBtn}>
      {!shown ? (
        status?.mount ? (
          <>
            <GoToSun status={status} disabled={status.mount.park === 'parked' || status.mount.park === 'parking'} openMore={openMore && ((f) => { closeIt(); openMore(f) })} />
            <p className="hint-text" role="status">Where it is going, how far is left and STOP show here once it starts. Close keeps the Go to running.</p>
          </>
        ) : <p className="hint-text" role="status">Connect the mount first (Aim tab).</p>
      ) : (
        <>
          <dl className="goto-rows">
            {g?.from_ra_hours != null && g.from_dec_deg != null && <><dt>From</dt><dd>{pos(g.from_ra_hours, g.from_dec_deg)}</dd></>}
            {p && <><dt>Now</dt><dd>{pos(p.ra_hours, p.dec_deg)}</dd></>}
            <dt>To</dt><dd>{pos(shown.ra_hours, shown.dec_deg)}</dd>
            <dt>{g ? 'Left' : 'Off by'}</dt><dd><b>{left != null ? dist(left) : 'not read yet'}</b>{g ? (g.phase === 'starting' ? ' · starting' : g.attempt > 0 ? ' · step 2 of 2, the final move' : ' · slewing') : ' from the target'}</dd>
          </dl>
          {g ? (
            <>
              <button type="button" className="danger wide" onClick={() => void stop()}>STOP</button>
              <p className="hint-text">{g.attempt > 0 ? 'The mount missed by a little and was sent again.' : 'The mount may be sent once more after it arrives, to correct a miss.'} Closing this card does not stop the slew.</p>
            </>
          ) : <p className="hint-text" role="status">The mount has stopped{left != null && left > 0.5 ? ': it is not where it was asked to go. Check it before you trust the position.' : (status?.mount?.tracking ? '. Tracking is on.' : '.')}</p>}
        </>
      )}
      <ErrorLine error={err} />
    </PictureCard>
  )
}
