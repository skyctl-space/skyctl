import { expect, test } from '@playwright/test'
import { altAt, joinSamples, keyTime, linePath, marks, place, toneBands, toneOf, type Samples } from '../src/sky/stripModel'

// The sky strip's model (#1387) is pure: played here with numbers (a day of samples from a noon, every ten minutes).

const STEP = 600
const day = (start: number, fn: (h: number) => number): number[] => Array.from({ length: 145 }, (_, i) => fn(i / 6))
// the Sun: 40 degrees at noon, down to -30 at midnight and back; the Moon: up from hour 8 to 20, its top at 14
const S: Samples = { start: 1_000_000, step_s: STEP, sun: day(0, (h) => 40 - 70 * Math.sin((Math.min(h, 24) / 24) * Math.PI)), moon: day(0, (h) => 50 * Math.sin(((h - 8) / 12) * Math.PI)), target: day(0, (h) => 60 * Math.sin((h / 24) * Math.PI)) }

test.describe('the sky strip model', () => {
  test('the tones follow the Sun: up, civil, nautical, astronomical and dark', () => {
    expect(toneOf(10)).toBe('day')
    expect(toneOf(-3)).toBe('civil')
    expect(toneOf(-8)).toBe('nautical')
    expect(toneOf(-15)).toBe('astro')
    expect(toneOf(-25)).toBe('dark')
  })
  test('the bands cover the axis without a gap, and the day sky is first and last', () => {
    const bands = toneBands(S, S.start, S.start + 86400)
    expect(bands[0].from).toBe(0)
    expect(bands[bands.length - 1].to).toBe(100)
    for (let i = 1; i < bands.length; i++) expect(bands[i].from).toBeCloseTo(bands[i - 1].to, 5)
    expect(bands[0].tone).toBe('day')
    expect(bands.some((b) => b.tone === 'dark')).toBe(true)
  })
  test('the dots: the Sun sets and the dark starts in order, the Moon rises and sets, the object has its highest point', () => {
    const m = marks(S, S.start, S.start + 86400)
    const kinds = m.map((x) => x.kind)
    expect(kinds).toContain('sunset')
    expect(kinds).toContain('dark_start')
    expect(kinds).toContain('moonrise')
    expect(kinds).toContain('moonset')
    expect(kinds).toContain('highest')
    expect(m.find((x) => x.kind === 'sunset')!.t).toBeLessThan(m.find((x) => x.kind === 'dark_start')!.t)
    expect(m.find((x) => x.kind === 'highest')!.t).toBeCloseTo(S.start + 12 * 3600, -3)
  })
  test('the line is drawn only above the horizon and a time has an altitude by straight lines', () => {
    const d = linePath(S, S.moon, S.start, S.start + 86400, 1000, 40)
    expect(d.startsWith('M')).toBe(true)
    expect(altAt(S, S.moon, S.start + 14 * 3600)).toBeCloseTo(50 * Math.sin((6 / 12) * Math.PI), 1)
    expect(altAt(S, S.moon, S.start - 1)).toBeNull()
  })
  test('the keys: arrows 10 minutes, Shift an hour, Home and End the ends, Page a night, never past the ends', () => {
    const ax = { a: 1000, b: 90000, night: 86400 }
    expect(keyTime('ArrowRight', false, 5000, ax)).toBe(5600)
    expect(keyTime('ArrowLeft', true, 5000, ax)).toBe(1400)
    expect(keyTime('ArrowLeft', true, 1100, ax)).toBe(1000)
    expect(keyTime('Home', false, 5000, ax)).toBe(1000)
    expect(keyTime('End', false, 5000, ax)).toBe(90000)
    expect(keyTime('PageUp', false, 5000, ax)).toBe(5000 + 86400)
    expect(keyTime('PageDown', false, 5000, ax)).toBe(5000 - 86400)
    expect(keyTime('x', false, 5000, ax)).toBeNull()
    expect(place(500, ax)).toBe(0)
    expect(place(45500, ax)).toBeCloseTo(0.5, 3)
  })
  test('two nights join without repeating the overlap', () => {
    const a: Samples = { start: 0, step_s: 600, sun: [1, 2, 3], moon: [1, 2, 3] }
    const b: Samples = { start: 1200, step_s: 600, sun: [3, 4, 5], moon: [3, 4, 5] }
    expect(joinSamples(a, b).sun).toEqual([1, 2, 3, 4, 5])
  })
})
