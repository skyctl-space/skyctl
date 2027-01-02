import { describe, expect, test } from 'vitest'
import { spanWords } from '../src/mountclock'
import { clockOffset } from '../src/setup/clockOffset'

// How the first-run setup says that the computer's clock is off: in the unit a person reads, never in raw seconds.

describe('the clock offset wording', () => {
  test('the bug report: 17173326 s is about 199 days', () => {
    expect(clockOffset(17173326)).toEqual({ unit: 'days', count: 199 })
  })
  test('seconds up to a minute, then minutes, hours and days', () => {
    expect(clockOffset(12)).toEqual({ unit: 'seconds', count: 12 })
    expect(clockOffset(59.4)).toEqual({ unit: 'seconds', count: 59 })
    expect(clockOffset(180)).toEqual({ unit: 'minutes', count: 3 })
    expect(clockOffset(3599)).toEqual({ unit: 'minutes', count: 60 })
    expect(clockOffset(3 * 3600)).toEqual({ unit: 'hours', count: 3 })
    expect(clockOffset(86400)).toEqual({ unit: 'days', count: 1 })
  })
  test('the sign does not matter and a tiny offset never reads zero', () => {
    expect(clockOffset(-180)).toEqual({ unit: 'minutes', count: 3 })
    expect(clockOffset(0.2)).toEqual({ unit: 'seconds', count: 1 })
  })
})

describe('the mount clock notice', () => {
  test('a huge difference is in days or years, a small one keeps its exact words', () => {
    expect(spanWords(192)).toBe('3 min 12 s')
    expect(spanWords(236730 * 3600 + 1260)).toContain('27')
    expect(spanWords(236730 * 3600 + 1260)).not.toContain(' h')
    expect(spanWords(17173326)).toContain('199')
  })
})
