import { useEffect, useState } from 'react'
import type { Status } from '../api'
import { t } from '../i18n'
import { altAz } from '../deepsky/limits/horizon'
import { clock } from './skyCard'
import { compassOf } from './look'
import { useMapOffset } from './mapTime'
import { objectCardAt, ObjectAnswer, SkyObject, Visibility } from './skyApi'

/** The dial: north up, an arrow for the direction; dashed and empty while the object is below the horizon. */
function Dial({ az, down }: { az: number | null; down: boolean }) {
  return (
    <svg className="look-dial" viewBox="0 0 44 44" width="44" height="44" aria-hidden="true" data-testid="look-dial">
      <circle cx="22" cy="22" r="20" fill="none" stroke="currentColor" strokeWidth="1.5" strokeDasharray={down ? '3 3' : undefined} opacity={down ? 0.6 : 1} />
      {!down && <text x="22" y="10" textAnchor="middle" fontSize="8" fontWeight="700" fill="currentColor">{t('sky.look.north_letter')}</text>}
      {!down && az != null && (
        <g transform={`rotate(${az} 22 22)`}>
          <line x1="22" y1="22" x2="22" y2="13" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round" />
          <circle cx="22" cy="13" r="2.6" fill="currentColor" />
          <circle cx="22" cy="22" r="2" fill="currentColor" />
        </g>
      )}
    </svg>
  )
}

/** The look of an object at a time: the card's own visibility for now, and one read (debounced) for the map's time when it is moved. */
function useVisibilityAt(id: string, vis: Visibility | null, serverMs: number | undefined, offset: number): Visibility | null {
  const [at, setAt] = useState<{ key: string; v: Visibility | null } | null>(null)
  const moved = offset !== 0 && serverMs != null
  const unix = moved ? Math.round(serverMs! / 1000 + offset) : 0
  const key = `${id}@${Math.round(unix / 60)}`
  useEffect(() => {
    if (!moved) return
    const ctl = new AbortController()
    const timer = window.setTimeout(() => {
      void objectCardAt(id, unix, ctl.signal).then((r) => { if (!ctl.signal.aborted && r.ok) setAt({ key, v: (r.value as ObjectAnswer).visibility }) })
    }, 250)
    return () => { ctl.abort(); window.clearTimeout(timer) }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [moved, key])
  return moved ? (at ? at.v : vis) : vis
}

/**
 * Where to look, in words (#1388): a 44 px dial and one sentence ("East-south-east, about three fists up"), the degrees under it. It follows the map's time when
 * the strip is moved and otherwise is now. The card shows it only with a site (no visibility, no look).
 */
export function WhereToLook({ o, vis, status }: { o: SkyObject; vis: Visibility | null; status: Status | null }) {
  const offset = useMapOffset()
  const v = useVisibilityAt(o.id, vis, status?.server_time_unix_ms, offset)
  if (!v) return null
  const look = v.now.look
  if (!look) return null
  const tz = status?.server_tz?.name
  const moved = offset !== 0 && status?.server_time_unix_ms != null
  const time = moved ? clock(Math.round(status!.server_time_unix_ms! / 1000 + offset), tz) : ''
  const dir = (c: string) => t(`sky.look.dir.${c}`)
  const cap = (s: string) => s.charAt(0).toLocaleUpperCase() + s.slice(1)
  const az = Math.round(v.now.az_deg), alt = Math.round(v.now.alt_deg)
  const when = moved ? 'map' : 'now'
  let title: string, sub: string
  if (look.level === 'below') {
    title = t('sky.look.below')
    let rising = ''
    if (v.rise != null && o.ra_hours != null && o.dec_deg != null && status?.site) rising = compassOf(altAz(o.ra_hours, o.dec_deg, status.site.latitude, status.site.longitude, v.rise).az)
    sub = v.rise == null ? t('sky.look.no_rise') : rising ? t('sky.look.rises_dir', { time: clock(v.rise, tz), direction: dir(rising) }) : t('sky.look.rises', { time: clock(v.rise, tz) })
  } else if (look.level === 'overhead') {
    title = t('sky.look.overhead')
    sub = t(`sky.look.overhead_${when}`, { time, alt })
  } else if (look.level === 'low') {
    title = t('sky.look.low', { direction: cap(dir(look.compass)) })
    sub = t(`sky.look.low_${when}`, { time, az, alt })
  } else {
    title = t('sky.look.up', { direction: cap(dir(look.compass)), count: look.fists, n: t(`sky.look.num.${look.fists}`) })
    sub = t(`sky.look.degrees_${when}`, { time, az, alt })
  }
  return (
    <div className="look" data-testid="where-to-look" data-level={look.level}>
      <Dial az={v.now.az_deg} down={look.level === 'below'} />
      <div className="look-text">
        <b data-testid="look-title">{title}</b>
        <span data-testid="look-sub">{sub}</span>
      </div>
    </div>
  )
}
