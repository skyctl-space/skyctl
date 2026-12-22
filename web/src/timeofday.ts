/**
 * The one place a time of day becomes text. The 12 or 24 hour clock is always the BROWSER's (its locale, `-u-hc-` included), on every screen,
 * whatever language the page is in; the locale given here only chooses the words (month names, "p. m."). `scripts/check-time-format.mjs` (CI)
 * refuses a time formatted anywhere else.
 */
export function browserHourCycle(): 'h12' | 'h23' {
  const o = new Intl.DateTimeFormat(undefined, { hour: 'numeric' }).resolvedOptions() as Intl.ResolvedDateTimeFormatOptions & { hourCycle?: string }
  const cycle = o.hourCycle ?? (o.hour12 ? 'h12' : 'h23') // an older browser says only hour12
  return cycle === 'h11' || cycle === 'h12' ? 'h12' : 'h23'
}

/** A moment as the person reads a time ("14:05" or "02:05 PM"). `opts` may add date parts, seconds or a `timeZone`; an invalid date gives ''. */
export function formatTime(d: Date, opts: Intl.DateTimeFormatOptions = { hour: '2-digit', minute: '2-digit' }, locale?: string): string {
  if (Number.isNaN(d.getTime())) return ''
  return new Intl.DateTimeFormat(locale, { ...opts, hourCycle: browserHourCycle() }).format(d)
}

/**
 * A time the server already wrote out ("21:04", "21:04:10", "2026-12-12 21:04", "21:04:10 UTC: why"): its first clock time is rewritten in the
 * browser's habit. The numbers stay in whatever zone the server wrote them in; anything else in the text is left alone.
 */
const CLOCK = /\b([01]\d|2[0-3]):([0-5]\d)(?::([0-5]\d))?\b/
const CLOCK_ALL = new RegExp(CLOCK.source, 'g')
export function serverTime(text: string, locale?: string): string {
  return text.replace(CLOCK, (_, h: string, m: string, s?: string) =>
    formatTime(new Date(Date.UTC(2000, 0, 1, +h, +m, +(s ?? 0))), { hour: '2-digit', minute: '2-digit', second: s ? '2-digit' : undefined, timeZone: 'UTC' }, locale))
}

/** Every clock time in a sentence the server wrote, rewritten in the browser's habit (`serverTime` rewrites the first one only). */
export function serverTimes(text: string, locale?: string): string {
  return text.replace(CLOCK_ALL, (m) => serverTime(m, locale))
}
