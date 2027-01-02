import { describe, expect, it } from 'vitest'
import { ampTop, curvePoints, parseMinutes, periodParts, periodTicks, periodX, raLimit, readWorm, writeWorm, findingId, findingZoom, orderFindings, type Finding, ditherAxes, ditherOk, ellipsePoints, guidingIn, histShape, linePath, niceLimit, pickStretch, plotLimit, ringRadii, scatterLimit, segmentStarts, settlingRuns, timeTicks, toUnit, unitOf, type Column, type DitherRow, type GLog, type GStretch } from '../src/deepsky/logs/guide/model'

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

describe('the scatter', () => {
  it('its radius holds most frames and 2.5 times the RMS, in the shown unit', () => {
    const pts: [number, number][] = Array.from({ length: 100 }, (_, i) => [0.3 * Math.cos(i), 0.3 * Math.sin(i)])
    expect(scatterLimit(pts, 1, 0.3)).toBe(0.8)
    expect(scatterLimit(pts, 2, 0.6)).toBe(1.5)
    expect(scatterLimit([], 1, null)).toBe(1)
    // one far frame does not squeeze the plot: the 97th percentile, not the maximum
    expect(scatterLimit([...pts, [20, 0]], 1, 0.3)).toBe(0.8)
  })
  it('rings are round steps, two to four of them', () => {
    expect(ringRadii(2.7)).toEqual([1, 2])
    expect(ringRadii(4)).toEqual([1, 2, 3, 4])
    expect(ringRadii(0.8)).toEqual([0.2, 0.4, 0.6, 0.8])
    for (const lim of [0.6, 1, 1.5, 3, 6, 10]) { const r = ringRadii(lim); expect(r.length).toBeGreaterThanOrEqual(2); expect(r.length).toBeLessThanOrEqual(4); expect(r[r.length - 1]).toBeLessThanOrEqual(lim) }
    expect(ringRadii(0)).toEqual([])
  })
  it('the ellipse is closed, has the semi-axes along its angle, and is scaled into the unit', () => {
    const p = ellipsePoints({ major_px: 2, minor_px: 1, angle_deg: 0, elongation: 2 }, 1, 4)
    expect(p).toHaveLength(5)
    expect(p[0][0]).toBeCloseTo(2); expect(p[0][1]).toBeCloseTo(0)
    expect(p[1][0]).toBeCloseTo(0); expect(p[1][1]).toBeCloseTo(1)
    expect(p[4][0]).toBeCloseTo(p[0][0]); expect(p[4][1]).toBeCloseTo(p[0][1], 6)
    // turned to 90 degrees the long axis points along Dec; in arcseconds everything is times the scale
    const q = ellipsePoints({ major_px: 2, minor_px: 1, angle_deg: 90, elongation: 2 }, 3, 4)
    expect(q[0][0]).toBeCloseTo(0); expect(q[0][1]).toBeCloseTo(6)
  })
  it('a histogram shares one vertical scale between its bars and its bell', () => {
    const { bars, bell } = histShape({ counts: [1, 4, 1], gauss: [0.5, 5, 0.5], rms_px: 1, mean_px: 0, outside: 0 })
    expect(bars.map((b) => b[2])).toEqual([0.2, 0.8, 0.2])
    expect(bell.map((b) => Number(b[1].toFixed(2)))).toEqual([0.1, 1, 0.1])
    expect(bars[1][0]).toBeCloseTo(1 / 3); expect(bell[1][0]).toBeCloseTo(0.5)
    expect(linePath([[0, 0], [1, 1]], 100, 50)).toBe('M0.0 50.0L100.0 0.0')
  })
})

describe('the dithers', () => {
  const row = (more: Partial<DitherRow>): DitherRow => ({ t_ms: 0, frame: 1, dx_px: 3, dy_px: 4, amount_px: 5, outcome: 'settled', settle_s: 9, frames_to_settle: 9, peak_px: 5, rule: null, met_rule: true, curve: [[1, 5], [9, 0.4]], ...more })
  it('a dither is ok when it settled and, if a rule was logged, held it', () => {
    expect(ditherOk(row({}))).toBe(true)
    expect(ditherOk(row({ met_rule: null }))).toBe(true)
    expect(ditherOk(row({ met_rule: false }))).toBe(false)
    expect(ditherOk(row({ outcome: 'gave_up', met_rule: null }))).toBe(false)
    expect(ditherOk(row({ outcome: 'unfinished', settle_s: null, met_rule: null }))).toBe(false)
  })
  it('the axes hold the timeout and the longest settle in round seconds, and the largest peak in a round distance', () => {
    expect(ditherAxes([row({})], 60)).toEqual({ tMax: 60, yMax: 5 })
    expect(ditherAxes([row({ settle_s: 70, curve: [[1, 5], [70, 0.2]] })], 60)).toEqual({ tMax: 80, yMax: 5 })
    expect(ditherAxes([], null)).toEqual({ tMax: 5, yMax: 1 })
    expect(ditherAxes([row({ peak_px: 8.3 })], 10).yMax).toBe(10)
  })
})

const fnd = (rule: string, severity: 'warn' | 'info', from: number, to: number): Finding => ({
  rule, severity, stretch: 'g1', from_ms: from, to_ms: to, view: 'time', key: `finding.${rule}`, evidence_key: '', action_key: '', params: {}, evidence: {}, text: '', evidence_text: '', action_text: '',
})
describe('findings', () => {
  it('are ordered warn before info, then the longer, and a tie keeps the server order', () => {
    const list = [fnd('seeing_limited', 'info', 0, 9_000_000), fnd('star_faded', 'warn', 0, 40_000), fnd('polar_alignment', 'warn', 0, 1_200_000), fnd('dither_not_settled', 'warn', 5, 5), fnd('x', 'warn', 6, 6)]
    expect(orderFindings(list).map((f) => f.rule)).toEqual(['polar_alignment', 'star_faded', 'dither_not_settled', 'x', 'seeing_limited'])
    expect(list[0].rule).toBe('seeing_limited')
  })
  it('zoom to the moment with a quarter of its length on each side, and at least a minute', () => {
    expect(findingZoom(fnd('a', 'warn', 1_000_000, 1_000_000))).toEqual([940_000, 1_060_000])
    expect(findingZoom(fnd('a', 'warn', 0, 1_200_000))).toEqual([-300_000, 1_500_000])
    expect(findingId(fnd('polar_alignment', 'warn', 0, 1))).toBe('g1/polar_alignment')
  })
})

describe('periodic error: the periodogram axes', () => {
  it('puts a period on a logarithmic axis from the shortest to the longest', () => {
    expect(periodX(30, 30, 1800)).toBe(0)
    expect(periodX(1800, 30, 1800)).toBe(1)
    expect(periodX(Math.sqrt(30 * 1800), 30, 1800)).toBeCloseTo(0.5)
    expect(periodX(10, 30, 1800)).toBe(0)
    expect(periodX(99999, 30, 1800)).toBe(1)
    expect(periodX(60, 0, 0)).toBe(0)
  })
  it('labels with round periods inside the range, at most as many as asked', () => {
    expect(periodTicks(30, 1800)).toEqual([30, 60, 120, 300, 600, 1200, 1800])
    expect(periodTicks(30, 1800, 4).length).toBe(4)
    expect(periodTicks(30, 1800, 4)[0]).toBe(30)
    expect(periodTicks(30, 100)).toEqual([30, 60])
  })
  it('says a period in seconds under a minute and a half, else in minutes with a decimal when it needs one', () => {
    expect(periodParts(30)).toEqual({ unit: 's', value: '30' })
    expect(periodParts(60)).toEqual({ unit: 's', value: '60' })
    expect(periodParts(120)).toEqual({ unit: 'min', value: '2' })
    expect(periodParts(432)).toEqual({ unit: 'min', value: '7.2' })
    expect(periodParts(144)).toEqual({ unit: 'min', value: '2.4' })
    expect(periodParts(1200)).toEqual({ unit: 'min', value: '20' })
  })
  it('scales the amplitude axis to the largest value with room, in the shown unit', () => {
    expect(ampTop([[60, 0.1], [432, 1.45]], [{ amp_px: 1.45 }], 2)).toBeCloseTo(2.9 * 1.25)
    expect(ampTop([], [], 2)).toBe(1)
    const pts = curvePoints([[30, 0], [432, 1.45], [1800, 0.5]], 30, 1800, 2.9 * 1.25, 2)
    expect(pts[0]).toEqual([0, 0])
    expect(pts[1][1]).toBeCloseTo(1 / 1.25)
    expect(pts[2][0]).toBe(1)
  })
  it('keeps the RA plot round: a round limit over the largest value, nothing clipped', () => {
    const cols = [{ t_ms: 0, min: -2.4, max: 1, start: true }, { t_ms: 1, min: -1, max: 2.6, start: false }]
    expect(raLimit(cols, 1)).toBe(3)
    expect(raLimit(cols, 2)).toBe(6)
    expect(raLimit([], 1)).toBeGreaterThan(0)
  })
})

describe('periodic error: the period a person marks', () => {
  const memory = () => { const m = new Map<string, string>(); return { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v), removeItem: (k: string) => void m.delete(k), m } }
  it('takes minutes, with a comma or a point, from half a minute to a day', () => {
    expect(parseMinutes('7.2')).toBe(432)
    expect(parseMinutes(' 7,2 ')).toBe(432)
    expect(parseMinutes('0.5')).toBe(30)
    expect(parseMinutes('1440')).toBe(86400)
    for (const bad of ['', 'abc', '0.4', '1441', '-3', 'NaN', '7 min']) expect(parseMinutes(bad)).toBeNull()
  })
  it('is kept per mount, and forgotten on request', () => {
    const st = memory()
    expect(readWorm('AM5', st)).toBeNull()
    writeWorm('AM5', 432, st)
    writeWorm('CEM70', 479, st)
    expect(readWorm('AM5', st)).toBe(432)
    expect(readWorm('CEM70', st)).toBe(479)
    writeWorm('AM5', null, st)
    expect(readWorm('AM5', st)).toBeNull()
    expect(readWorm('CEM70', st)).toBe(479)
    st.setItem('skyctl.guidelog.worm.bad', 'x')
    expect(readWorm('bad', st)).toBeNull()
    expect(readWorm(null, st)).toBeNull()
  })
  it('survives a browser that refuses storage', () => {
    const refuse = { getItem: () => { throw new Error('no') }, setItem: () => { throw new Error('no') }, removeItem: () => { throw new Error('no') } }
    expect(readWorm('AM5', refuse)).toBeNull()
    expect(() => writeWorm('AM5', 432, refuse)).not.toThrow()
  })
})
