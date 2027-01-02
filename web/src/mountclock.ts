import { ClockPlace, MountSiteTime, Status } from './api'
import { t } from './i18n'
import { formatTime } from './timeofday'

/** "3 min 12 s", "45 s", "2 h 5 min", then "about 199 days" and "about 27 years" (a box with no clock battery). */
export function spanWords(secs: number): string {
  const s = Math.round(Math.abs(secs))
  if (s < 60) return `${s} s`
  if (s < 3600) return s % 60 ? t('mountclock.seconds_min_seconds2_s', { seconds: Math.floor(s / 60), seconds2: s % 60 }) : t('mountclock.seconds_min', { seconds: s / 60 })
  if (s >= 63072000) return t('mountclock.span_years', { count: Math.round(s / 31557600) })
  if (s >= 172800) return t('mountclock.span_days', { count: Math.round(s / 86400) })
  const m = Math.floor((s % 3600) / 60)
  return m ? t('mountclock.seconds_h_value_min', { seconds: Math.floor(s / 3600), value: m }) : `${s / 3600} h`
}

export const placeText = (c: ClockPlace) => (c.latitude_deg == null || c.longitude_east_deg == null ? t('mountclock.not_reported') : `${Math.abs(c.latitude_deg).toFixed(3)}° ${c.latitude_deg >= 0 ? 'N' : 'S'}, ${Math.abs(c.longitude_east_deg).toFixed(3)}° ${c.longitude_east_deg >= 0 ? 'E' : 'W'}`)

const pad = (n: number) => String(n).padStart(2, '0')
/** The UTC fields of `d`: the date as ISO writes it, and the time of day in the browser's habit. */
const clockOf = (d: Date) => formatTime(d, { hour: '2-digit', minute: '2-digit', second: '2-digit', timeZone: 'UTC' })
const stamp = (d: Date) => `${d.getUTCFullYear()}-${pad(d.getUTCMonth() + 1)}-${pad(d.getUTCDate())} ${clockOf(d)}`
const zoneName = (off: number) => `UTC${off < 0 ? '-' : '+'}${Math.floor(Math.abs(off) / 60)}${Math.abs(off) % 60 ? `:${pad(Math.abs(off) % 60)}` : ''}`

/** The clock in the Pi's local time first (its own zone), UTC second: "2026-11-26 21:04:10 (UTC+1) · 20:04:10 UTC". */
export function timeText(c: ClockPlace, piOffsetMinutes?: number | null): string {
  if (c.unix_secs == null) return t('mountclock.not_reported')
  const off = piOffsetMinutes ?? c.utc_offset_minutes ?? null
  const utc = stamp(new Date(c.unix_secs * 1000))
  if (off == null) return t('mountclock.utc_utc', { utc })
  return t('mountclock.value_off_utc_utc', { value: stamp(new Date((c.unix_secs + off * 60) * 1000)), off: zoneName(off), utc: clockOf(new Date(c.unix_secs * 1000)) })
}

const km = (deg: number) => Math.round(deg * 111)

/** Exact words: what was compared and what could not be ("time matches · place not reported", "time differs by 3 min · place matches"). */
export function clockSummary(st: MountSiteTime | null | undefined): string {
  if (!st) return t('mountclock.not_available')
  const time = st.time_ok == null ? t('mountclock.time_not_reported') : st.time_ok ? t('mountclock.time_matches') : `time differs by ${st.time_diff_s != null ? spanWords(st.time_diff_s) : 'some'}`
  const place = st.place_ok == null ? t('mountclock.place_not_reported') : st.place_ok ? t('mountclock.place_matches') : `place differs by ${st.place_diff_deg != null ? t('mountclock.place_diff_deg_km', { place_diff_deg: km(st.place_diff_deg) }) : 'some'}`
  return `${time} · ${place}`
}

/**
 * The section's summary: the comparison for a mount that reports its site and time; for one that only takes them (a Sky-Watcher), when the Pi
 * last gave them ("sent by the Pi at 10:09 · not reported by the mount", "not sent yet · not reported by the mount").
 */
export function mountClockSummary(status: Status): string {
  const m = status.mount
  if (m?.site_time || !m?.can_set_site_time) return clockSummary(m?.site_time)
  const sent = m.site_time_sent_unix
  const at = sent != null ? formatTime(new Date(sent * 1000)) : null
  return `${at ? t('mountclock.sent_by_the_pi_at', { at }) : t('mountclock.not_sent_yet')} · not reported by the mount`
}

/** Why the mount cannot be sent the Pi's site and time right now, or null. */
export function sendReason(status: Status): string | null {
  const m = status.mount
  if (!m) return t('mountclock.no_mount_is_connected')
  if (!m.can_set_site_time) return t('mountclock.this_mount_cannot_be_sent')
  if (!status.site) return t('mountclock.save_your_site_first_the')
  if (m.park === 'parked' || m.park === 'parking') return t('mountclock.the_mount_is_parked_unpark')
  if (m.slewing || status.goto || status.flip) return t('mountclock.the_mount_is_moving_wait')
  return null
}

/**
 * The difference worth telling about: only something that can be compared and differs. Go to always sends the site and time first, so
 * this is a note (never a warning); with the auto-send switch on the note says when they go out by themselves.
 */
export function clockNote(status: Status): string | null {
  const st = status.mount?.site_time
  if (!st || !(st.time_ok === false || st.place_ok === false)) return null
  const what = st.time_ok === false && st.place_ok === false ? t('mountclock.time_and_place_differ_from') : st.time_ok === false ? t('mountclock.clock_is_time_diff_s', { time_diff_s: st.time_diff_s != null ? spanWords(st.time_diff_s) : t('mountclock.some_time') }) : `place is ${st.place_diff_deg != null ? t('mountclock.place_diff_deg_km', { place_diff_deg: km(st.place_diff_deg) }) : t('mountclock.some_distance')} off`
  const fix = status.mount?.auto_sync_site_time && status.clock?.ntp_synchronized !== false && status.site
    ? t('mountclock.the_pi_sends_the_right')
    : t('mountclock.go_to_sends_the_pi')
  return t('mountclock.mount_what_fix', { what, fix })
}

/** The mount-clock difference in a few words, to lead a chip with: "Clock off 3 min", "Place off 120 km", "Clock and place off". */
export function clockShort(status: Status): string | null {
  const st = status.mount?.site_time
  if (!st || !(st.time_ok === false || st.place_ok === false)) return null
  if (st.time_ok === false && st.place_ok === false) return t('mountclock.clock_and_place_off')
  if (st.time_ok === false) return t('mountclock.clock_off_time_diff_s', { time_diff_s: st.time_diff_s != null ? spanWords(st.time_diff_s) : t('mountclock.some_time') })
  return `Place off ${st.place_diff_deg != null ? t('mountclock.place_diff_deg_km', { place_diff_deg: km(st.place_diff_deg) }) : t('mountclock.some_distance')}`
}
