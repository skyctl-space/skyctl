import { test, expect } from '@playwright/test'
import { browserHourCycle, formatTime, serverTime } from '../src/timeofday'

// The helper reads the browser's default locale; these unit tests stand in for it by giving `undefined` a locale.
function asBrowser(locale: string, run: () => void) {
  const Real = Intl.DateTimeFormat
  Intl.DateTimeFormat = function (l?: string, o?: Intl.DateTimeFormatOptions) { return new Real(l ?? locale, o) } as unknown as typeof Intl.DateTimeFormat
  try { run() } finally { Intl.DateTimeFormat = Real }
}

const at = new Date(Date.UTC(2026, 11, 17, 15, 4, 9))
const utc = { hour: '2-digit', minute: '2-digit', timeZone: 'UTC' } as const

test('the browser chooses 12 or 24 hours, whatever the language of the words', () => {
  asBrowser('en-US', () => {
    expect(browserHourCycle()).toBe('h12')
    for (const language of [undefined, 'en', 'es', 'fr']) expect(formatTime(at, utc, language)).toMatch(/^03:04\s\D+/)
  })
  asBrowser('en-GB', () => {
    expect(browserHourCycle()).toBe('h23')
    for (const language of [undefined, 'en-US', 'es', 'fr']) expect(formatTime(at, utc, language)).toBe('15:04')
  })
  asBrowser('en-US-u-hc-h23', () => expect(formatTime(at, utc, 'en-US')).toBe('15:04'))
})

test('a time the server wrote is rewritten in place, with its own numbers', () => {
  asBrowser('en-GB', () => {
    expect(serverTime('21:04:10')).toBe('21:04:10')
    expect(serverTime('2026-12-12 00:05')).toBe('2026-12-12 00:05')
  })
  asBrowser('en-US', () => {
    expect(serverTime('2026-12-12 21:04', 'en-US')).toMatch(/^2026-12-12 09:04\sPM$/)
    expect(serverTime('12:00:07 UTC: a lane ran long', 'en-US')).toMatch(/^12:00:07\sPM UTC: a lane ran long$/)
    expect(serverTime('no time here')).toBe('no time here')
  })
  expect(formatTime(new Date(NaN))).toBe('')
})
