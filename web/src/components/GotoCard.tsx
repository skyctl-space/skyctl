import { useEffect, useRef, useState } from 'react'
import { api, Status } from '../api'
import { closeCard, openCard, useCard } from '../pictureCard'
import { ErrorLine, useAction } from './ui'
import { PictureCard } from './PictureCard'
import { GoToSun } from './AimTab'
import { SkyEntry } from '../sky/SkyEntry'
import { t as tx } from '../i18n'

const hms = (h: number) => { const t = Math.round(h * 3600); return `${Math.floor(t / 3600)}h ${String(Math.floor((t % 3600) / 60)).padStart(2, '0')}m ${String(t % 60).padStart(2, '0')}s` }
const dms = (d: number) => { const a = Math.abs(d), t = Math.round(a * 3600); return `${d < 0 ? '−' : '+'}${Math.floor(t / 3600)}° ${String(Math.floor((t % 3600) / 60)).padStart(2, '0')}′ ${String(t % 60).padStart(2, '0')}″` }
const dist = (deg: number) => (deg < 1 ? `${(deg * 60).toFixed(1)}′` : `${deg.toFixed(1)}°`)
const pos = (ra: number, dec: number) => `${hms(ra)}   ${dms(dec)}`

/** Angle between two equatorial positions, in degrees. */
export function separation(ra1: number, dec1: number, ra2: number, dec2: number) {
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
  const name = (id: string) => (id === 'sun' ? tx('gotocard.the_sun') : bodies.find((b) => b.id === id)?.name ?? id)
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
  const title = shown ? `${g ? tx('gotocard.going_to') : tx('gotocard.arrived_at')} ${name(shown.target)}` : tx('gotocard.go_to')
  const stop = () => run(() => api('POST', '/mount/stop'))
  const stopBtn = g ? <button type="button" className="danger solve-stop" onClick={() => void stop()}>{tx('gotocard.stop')}</button> : null
  return (
    <PictureCard id="goto" home="right" title={title} label={tx('gotocard.go_to')} testId="goto-card" onClose={closeIt} extra={stopBtn}>
      {!shown ? (
        status?.mount ? (
          <>
            <GoToSun status={status} disabled={status.mount.park === 'parked' || status.mount.park === 'parking'} openMore={openMore && ((f) => { closeIt(); openMore(f) })} />
            <p className="hint-text" role="status">{tx('gotocard.where_it_is_going_how')}</p>
            <SkyEntry />
          </>
        ) : <><p className="hint-text" role="status">{tx('gotocard.connect_the_mount_first_aim')}</p><SkyEntry /></>
      ) : (
        <>
          <dl className="goto-rows">
            {g?.from_ra_hours != null && g.from_dec_deg != null && <><dt>{tx('gotocard.from')}</dt><dd>{pos(g.from_ra_hours, g.from_dec_deg)}</dd></>}
            {p && <><dt>{tx('gotocard.now')}</dt><dd>{pos(p.ra_hours, p.dec_deg)}</dd></>}
            <dt>{tx('gotocard.to')}</dt><dd>{pos(shown.ra_hours, shown.dec_deg)}</dd>
            <dt>{g ? tx('gotocard.left') : tx('gotocard.off_by')}</dt><dd><b>{left != null ? dist(left) : tx('gotocard.not_read_yet')}</b>{g ? (g.phase === 'starting' ? tx('gotocard.starting') : g.attempt > 0 ? tx('gotocard.step_2_of_2_the') : tx('gotocard.slewing')) : tx('gotocard.from_the_target')}</dd>
          </dl>
          {g ? (
            <>
              <button type="button" className="danger wide" onClick={() => void stop()}>{tx('gotocard.stop')}</button>
              <p className="hint-text">{g.attempt > 0 ? tx('gotocard.the_mount_missed_by_a') : tx('gotocard.the_mount_may_be_sent')}{' '}{tx('gotocard.closing_this_card_does_not')}</p>
            </>
          ) : <p className="hint-text" role="status">{tx('gotocard.the_mount_has_stopped')}{left != null && left > 0.5 ? tx('gotocard.it_is_not_where_it') : (status?.mount?.tracking ? tx('gotocard.tracking_is_on') : '.')}</p>}
        </>
      )}
      <ErrorLine error={err} />
    </PictureCard>
  )
}
