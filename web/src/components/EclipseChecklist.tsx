import { useEffect, useState } from 'react'
import { api, Status } from '../api'
import { clockNote } from '../mountclock'
import { useSetting } from '../settings'
import { t as tx } from '../i18n'
import { formatTime } from '../timeofday'

interface Next { found: boolean; kind?: 'partial' | 'total' | 'annular'; c1?: number; c2?: number | null; max?: number; c3?: number | null; c4?: number; totality_s?: number | null; magnitude?: number; obscuration?: number; sun_altitude_deg?: number; accuracy_s?: number; now?: number; searched_days?: number }

const two = (n: number) => String(n).padStart(2, '0')
const SECONDS = { hour: '2-digit', minute: '2-digit', second: '2-digit' } as const
/** A time as the browser's own clock reads it, with the date, and in UTC: the clock of a travelling owner is not the site's. */
function when(unix: number): string {
  const d = new Date(unix * 1000)
  const local = `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())} ${formatTime(d, SECONDS)}`
  const off = -d.getTimezoneOffset()
  const tz = `UTC${off >= 0 ? '+' : '-'}${Math.floor(Math.abs(off) / 60)}${Math.abs(off) % 60 ? ':' + two(Math.abs(off) % 60) : ''}`
  return tx('eclipsechecklist.local_tz_utc', { local, tz, utc: formatTime(d, { ...SECONDS, timeZone: 'UTC' }) })
}
const span = (s: number) => tx('eclipsechecklist.seconds_min_seconds2_s', { seconds: Math.floor(s / 60), seconds2: Math.round(s % 60) })

type Item = { key: string; state: 'ok' | 'todo' | 'info'; text: string }

/**
 * The next eclipse at the site, with its contact times (good to about 3 seconds), and a checklist: what the app can check itself (site, clock, profile,
 * optics, tracking, mode, trace) and what only the owner can (the filter, the exposure plan, space, power). The ticks are kept on the Pi.
 */
export function EclipseChecklist({ status }: { status: Status | null }) {
  const [next, setNext] = useState<Next | null>(null)
  const [why, setWhy] = useState('')
  const site = status?.site
  useEffect(() => {
    let live = true
    setWhy('')
    if (!site) { setNext(null); return }
    api<Next>('GET', '/eclipse/next?days=1500').then((n) => { if (live) setNext(n) }).catch((e: Error) => { if (live) setWhy(e.message) })
    return () => { live = false }
  }, [site?.latitude, site?.longitude]) // eslint-disable-line react-hooks/exhaustive-deps
  const [ticks, setTicks] = useSetting<Record<string, boolean>>('eclipse.checklist', {})
  const tick = (k: string) => setTicks({ ...ticks, [k]: !ticks[k] })

  const sunProfile = status?.profile === 'sun_white' || status?.profile === 'sun_ha'
  const clock = status ? clockNote(status) : null
  const mountSite = status?.mount?.site_time
  const items: Item[] = [
    { key: 'site', state: site ? 'ok' : 'todo', text: site ? tx('eclipsechecklist.the_site_is_set') : tx('eclipsechecklist.set_the_site_more_site') },
    { key: 'clock', state: status?.mount ? (mountSite && !clock ? 'ok' : 'todo') : 'info', text: status?.mount ? (clock ?? (mountSite ? tx('eclipsechecklist.the_mount_s_clock_and') : tx('eclipsechecklist.the_mount_has_not_been'))) : tx('eclipsechecklist.no_mount_is_connected_the') },
    { key: 'profile', state: sunProfile ? 'ok' : 'todo', text: sunProfile ? tx('eclipsechecklist.the_profile_is_a_sun') : tx('eclipsechecklist.choose_a_sun_profile_camera') },
    { key: 'optics', state: status?.optics.effective_focal_mm && status.optics.pixel_size_um ? 'ok' : 'todo', text: status?.optics.effective_focal_mm && status.optics.pixel_size_um ? tx('eclipsechecklist.the_optical_setup_gives_the') : tx('eclipsechecklist.set_the_optical_setup_more') },
    { key: 'camera', state: status?.camera ? 'ok' : 'todo', text: status?.camera ? tx('eclipsechecklist.the_camera_is_open') : tx('eclipsechecklist.open_the_camera') },
    { key: 'tracking', state: status?.guiding.state === 'guiding' ? 'ok' : 'todo', text: status?.guiding.state === 'guiding' ? tx('eclipsechecklist.the_sun_is_held_in') : tx('eclipsechecklist.track_the_sun_and_press') },
    { key: 'mode', state: status?.eclipse_settings?.mode === 'off' ? 'todo' : 'ok', text: status?.eclipse_settings?.mode === 'off' ? tx('eclipsechecklist.eclipse_mode_is_off_the') : `Eclipse mode is ${status?.eclipse_settings?.mode ?? 'auto'}.` },
    { key: 'trace', state: status?.eclipse_settings?.trace === false ? 'todo' : 'ok', text: status?.eclipse_settings?.trace === false ? tx('eclipsechecklist.the_debug_trace_is_off') : tx('eclipsechecklist.the_debug_trace_will_start') },
  ]
  const manual: [string, string][] = [
    ['filter', tx('eclipsechecklist.the_solar_filter_is_on')],
    ['plan', tx('eclipsechecklist.exposure_and_gain_are_decided')],
    ['space', tx('eclipsechecklist.there_is_enough_free_space')],
    ['power', tx('eclipsechecklist.power_is_enough_for_the')],
  ]
  const nextTimes: [string, number | null | undefined][] = next?.found ? [[tx('eclipsechecklist.first_contact'), next.c1], [tx('eclipsechecklist.totality_begins'), next.c2], [tx('eclipsechecklist.greatest_eclipse'), next.max], [tx('eclipsechecklist.totality_ends'), next.c3], [tx('eclipsechecklist.last_contact'), next.c4]] : []
  const days = next?.found && next.max && next.now ? Math.round((next.max - next.now) / 86400) : null
  return (
    <div className="eclipse-check">
      <h3>{tx('eclipsechecklist.next_eclipse_at_your_site')}</h3>
      {!site && <p className="hint-text">{tx('eclipsechecklist.set_the_site_more_site_2')}</p>}
      {site && !next && !why && <p className="hint-text">{tx('eclipsechecklist.looking')}</p>}
      {why && <p className="hint-text" role="alert">{why}</p>}
      {next && !next.found && <p className="hint-text">{tx('eclipsechecklist.no_eclipse_of_the_sun', { searched_days: Math.round((next.searched_days ?? 0) / 365.25 * 10) / 10 })}</p>}
      {next?.found && (
        <div>
          <p><b>{next.kind === 'total' ? tx('eclipsechecklist.total') : next.kind === 'annular' ? tx('eclipsechecklist.annular') : tx('eclipsechecklist.partial')}{' '}{tx('eclipsechecklist.eclipse')}{days != null ? `, in ${days} day${days === 1 ? '' : 's'}` : ''}</b>{tx('eclipsechecklist.the_moon_covers_obscuration_of', { obscuration: Math.round((next.obscuration ?? 0) * 100) })}{next.totality_s ? `, ${next.kind === 'total' ? 'totality' : tx('eclipsechecklist.the_ring')} lasts about ${span(next.totality_s)}` : ''}{tx('eclipsechecklist.the_sun_is_sun_altitude', { sun_altitude_deg: Math.round(next.sun_altitude_deg ?? 0) })}</p>
          <dl className="specs">{nextTimes.filter(([, t]) => t != null).map(([k, t]) => <div key={k}><dt>{k}</dt><dd>{when(t!)}</dd></div>)}</dl>
          <p className="hint-text">{tx('eclipsechecklist.good_to_about_a_minute')}</p>
        </div>
      )}
      <h3>{tx('eclipsechecklist.checklist')}</h3>
      <ul className="checklist" aria-label={tx('eclipsechecklist.eclipse_checklist')}>
        {items.map((i) => (
          <li key={i.key} className={`ck-${i.state}`}>
            <span className="ck-mark" aria-hidden="true">{i.state === 'ok' ? '✓' : i.state === 'todo' ? '!' : '○'}</span>
            <span className="sr-only">{i.state === 'ok' ? tx('eclipsechecklist.done') : i.state === 'todo' ? tx('eclipsechecklist.to_do') : tx('eclipsechecklist.note')}</span>
            <span>{i.text}</span>
          </li>
        ))}
        {manual.map(([k, text]) => (
          <li key={k} className={ticks[k] ? 'ck-ok' : 'ck-manual'}>
            <label><input type="checkbox" checked={!!ticks[k]} onChange={() => tick(k)} /> <span>{text}</span></label>
          </li>
        ))}
      </ul>
      <button type="button" onClick={() => setTicks({})} disabled={!Object.values(ticks).some(Boolean)}>{tx('eclipsechecklist.clear_my_ticks_for_the')}</button>
    </div>
  )
}
