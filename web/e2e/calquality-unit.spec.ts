import { expect, test } from '@playwright/test'
import { axesApart, calQuality } from '../src/calquality'

// The calibration's quality line (Track tab): the angle between the axes folded to 0..180 and the speed ratio, in three tones.
const dir = (deg: number) => ({ x: Math.cos((deg * Math.PI) / 180), y: Math.sin((deg * Math.PI) / 180) })
const cal = (a: number, b: number, rate?: number[]) => ({ primary_dir: dir(a), secondary_dir: dir(b), rate })

test('the angle is folded to 0..180 whichever way round the axes are', () => {
  expect(axesApart(cal(136, -134))).toBeCloseTo(90, 5)
  expect(axesApart(cal(-134, 136))).toBeCloseTo(90, 5)
  expect(axesApart(cal(0, 270))).toBeCloseTo(90, 5)
  expect(axesApart(cal(10, 130))).toBeCloseTo(120, 5)
})
test('green near 90, amber 65 to 80 and 100 to 115, red outside (the engine refuses outside 65 to 115)', () => {
  const tone = (apart: number) => calQuality(cal(0, apart, [60, 60])).tone
  for (const a of [80, 90, 100]) expect(tone(a)).toBe('ok')
  for (const a of [65, 75.4, 79, 101, 115]) expect(tone(a)).toBe('warn')
  for (const a of [40, 64, 116, 150]) expect(tone(a)).toBe('bad')
})
test('tonight: 75.4 degrees with 81 against 42 px/s is poor, 90.0 degrees with 84 against 86 is good', () => {
  const windy = calQuality(cal(0, 75.4, [81, 42]))
  expect(windy.tone).toBe('warn')
  expect(windy.speedsUneven).toBe(true)
  const steady = calQuality(cal(0, 90, [84, 86]))
  expect(steady.tone).toBe('ok')
  expect(steady.speedsUneven).toBe(false)
})
test('uneven speeds make a good angle poorer, and a calibration with no rate is judged by its angle', () => {
  expect(calQuality(cal(0, 90, [100, 60])).tone).toBe('warn')
  expect(calQuality(cal(0, 90, [100, 30])).tone).toBe('bad')
  expect(calQuality(cal(0, 90)).tone).toBe('ok')
})
