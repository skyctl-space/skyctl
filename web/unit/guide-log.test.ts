import { describe, expect, it } from 'vitest'
import { guidingIn, niceLimit, pickStretch, plotLimit, segmentStarts, settlingRuns, timeTicks, toUnit, unitOf, type Column, type GLog, type GStretch } from '../src/deepsky/logs/guide/model'

const st = (id: string, start: number, end: number | null, more: Partial<GStretch> = {}): GStretch => ({
  id, kind: 'guiding', start_utc: '', start_ms: start, end_utc: null, end_ms: end, open: end === null, frames: 10, lost: 0, dithers: 0, pier: null, pixel_scale_arcsec: 2,
  rms_px: 0.3, rms_arcsec: 0.6, ok: null, ...more,
})
const MIN = 60_000
const logs: GLog[] = [
  { file: '2027-01-01/guide-a.log', bytes: 1, modified_unix: 0, too_large: false, stretches: [st('g1', 0, 60 * MIN), { ...st('c1', 61 * MIN, null), kind: 'calibration' }, st('g2', 70 * MIN, 120 * MIN)] },
  { file: '2027-01-01/guide-b.log', bytes: 1, modified_unix: 0, too_large: false, stretches: [st('g1', 200 * MIN, null)] },
]

describe('the unit', () => {
  it('is arcseconds only when asked for and the scale is known', () => {
    expect(unitOf('arcsec', 2)).toBe('arcsec')
    expect(unitOf('arcsec', null)).toBe('px')
    expect(unitOf('arcsec', 0)).toBe('px')
    expect(unitOf('px', 2)).toBe('px')
  })
  it('converts pixels with the scale, and leaves pixels alone', () => {
    expect(toUnit(0.5, 2.4, 'arcsec')).toBeCloseTo(1.2)
    expect(toUnit(0.5, 2.4, 'px')).toBe(0.5)
    expect(toUnit(0.5, null, 'arcsec')).toBe(0.5)
  })
})

describe('which stretch an entry opens', () => {
  it('live: the one being written, else the newest', () => {
    expect(pickStretch(logs, { kind: 'live' })).toEqual({ file: '2027-01-01/guide-b.log', id: 'g1' })
    const closed = logs.map((l) => ({ ...l, stretches: l.stretches.map((s) => ({ ...s, open: false })) }))
    expect(pickStretch(closed, { kind: 'live' })).toEqual({ file: '2027-01-01/guide-b.log', id: 'g1' })
  })
  it('live: none when there is no guiding stretch (a calibration is not one)', () => {
    expect(pickStretch([], { kind: 'live' })).toBeNull()
    expect(pickStretch([{ ...logs[0], stretches: [logs[0].stretches[1]] }], { kind: 'live' })).toBeNull()
  })
  it('at a moment: the stretch that holds it, else one within ten minutes, else none', () => {
    expect(pickStretch(logs, { kind: 'at', ms: 30 * MIN })).toEqual({ file: logs[0].file, id: 'g1' })
    expect(pickStretch(logs, { kind: 'at', ms: 75 * MIN })).toEqual({ file: logs[0].file, id: 'g2' })
    expect(pickStretch(logs, { kind: 'at', ms: 125 * MIN })).toEqual({ file: logs[0].file, id: 'g2' })
    expect(pickStretch(logs, { kind: 'at', ms: 150 * MIN })).toBeNull()
    expect(pickStretch(logs, { kind: 'at', ms: 500 * MIN })).toEqual({ file: logs[1].file, id: 'g1' })
  })
  it('by name: only a stretch the list has', () => {
    expect(pickStretch(logs, { kind: 'stretch', file: logs[0].file, id: 'g2' })).toEqual({ file: logs[0].file, id: 'g2' })
    expect(pickStretch(logs, { kind: 'stretch', file: logs[0].file, id: 'g9' })).toBeNull()
    expect(pickStretch(logs, { kind: 'stretch', file: '../x', id: 'g1' })).toBeNull()
  })
  it('the stretches of a night are the guiding ones that started in it', () => {
    expect(guidingIn(logs, 0, 100 * MIN).map((x) => x.id)).toEqual(['g1', 'g2'])
    expect(guidingIn(logs, 100 * MIN, 300 * MIN).map((x) => `${x.file}:${x.id}`)).toEqual([`${logs[1].file}:g1`])
  })
})

describe('the plot', () => {
  it('a limit is a round number that holds the target', () => {
    expect(niceLimit(0.3)).toBe(0.3)
    expect(niceLimit(1.2)).toBe(1.5)
    expect(niceLimit(3.2)).toBe(4)
    expect(niceLimit(7)).toBe(8)
    expect(niceLimit(0)).toBe(1)
  })
  it('clips a spike instead of squeezing the plot: 2.5 times the RMS, or the 97th percentile', () => {
    const cols = Array.from({ length: 100 }, (_, i) => ({ ra_min: -0.4, ra_max: i === 50 ? 9 : 0.4, dec_min: -0.3, dec_max: 0.3 }))
    expect(plotLimit(cols, 1, 0.5)).toBe(1.5)
    expect(plotLimit(cols, 2, 0.9)).toBe(3)
  })
  it('round clock ticks', () => {
    const base = Date.UTC(2027, 0, 1, 19, 2)
    const ticks = timeTicks(base, base + 3.6 * 3600_000, 6, 0)
    expect(ticks.length).toBeLessThanOrEqual(6)
    expect(ticks.every((x) => x % (30 * MIN) === 0 || x % (60 * MIN) === 0)).toBe(true)
    expect(timeTicks(5, 5, 6)).toEqual([])
  })
  const col = (t: number, settling: boolean): Column => ({ t_ms: t, n: 1, ra_min: 0, ra_max: 0, dec_min: 0, dec_max: 0, settling, lost: 0 })
  it('settling runs and holes in the series', () => {
    expect(settlingRuns([col(0, false), col(1, true), col(2, true), col(3, false), col(4, true)])).toEqual([[1, 3], [4, 4]])
    expect(segmentStarts([col(0, false), col(2, false), col(4, false), col(6, false), col(30, false), col(32, false)])).toEqual([0, 4])
  })
})
