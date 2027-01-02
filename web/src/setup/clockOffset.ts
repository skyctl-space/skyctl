import { t } from '../i18n'

/** How far off a clock is, in the unit a person reads: seconds up to a minute, then minutes, hours, days (rounded; the unit never drops below one). */
export type ClockOffset = { unit: 'seconds' | 'minutes' | 'hours' | 'days'; count: number }

export function clockOffset(seconds: number): ClockOffset {
  const s = Math.abs(seconds)
  if (s < 60) return { unit: 'seconds', count: Math.max(1, Math.round(s)) }
  if (s < 3600) return { unit: 'minutes', count: Math.max(1, Math.round(s / 60)) }
  if (s < 86400) return { unit: 'hours', count: Math.max(1, Math.round(s / 3600)) }
  return { unit: 'days', count: Math.max(1, Math.round(s / 86400)) }
}

/** The sentence that says how far off the computer's clock is ("about 199 days off"): one key per unit, plural by count, the one place that formats it. */
export function clockOffsetLine(seconds: number): string {
  const o = clockOffset(seconds)
  switch (o.unit) {
    case 'seconds': return t('setup.clock_differs_seconds', { count: o.count })
    case 'minutes': return t('setup.clock_differs_minutes', { count: o.count })
    case 'hours': return t('setup.clock_differs_hours', { count: o.count })
    default: return t('setup.clock_differs_days', { count: o.count })
  }
}
