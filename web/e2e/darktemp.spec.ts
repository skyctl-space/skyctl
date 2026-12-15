import { expect, test } from '@playwright/test'
import type { Status } from '../src/api'
import { calibrationLine } from '../src/components/CalibrationModal'
import { darkDeltaText, darkView } from '../src/calline'

// The dark of an uncooled camera that differs only in temperature reads "applied" (green) with the difference as a number; a cooled camera, and any
// other difference, stay a mismatch (amber). Pure functions, no browser: the overlay, the Camera tab's line and the sheet's step all read `darkView`.

const COOLER = { available: true, on: true, target_c: -10, target_min_c: -30, target_max_c: 30, power_pct: 40, temp_c: -9, fan: null, heater: null }
function status(over: { cooled?: boolean; temp?: number; differs?: string[]; masterTemp?: number }): Status {
  const differs = over.differs ?? ['temperature']
  return {
    camera: { name: 'Sim', temperature_c: over.temp ?? 36.3, cooler: over.cooled ? COOLER : undefined },
    darks: { available: true, applied: true, name: 'd_p32C', exposure_us: 7448, gain: 71, matches_camera: differs.length === 0, differs, temp_c: over.masterTemp ?? 32 },
    flats: { available: false, applied: false, name: null, differs: [] },
  } as unknown as Status
}

test('uncooled, temperature only: applied, green, with the number', () => {
  const v = darkView(status({}))
  expect(v.tone).toBe('ok')
  expect(v.word).toBe('applied')
  expect(v.temp).toEqual({ then: 32, now: 36.3, delta: 4 })
  expect(darkDeltaText(v.temp!.delta)).toBe('4 °C warmer than the dark')
  expect(calibrationLine(status({}))).toBe('No flat · Dark applied · 4 °C warmer than the dark')
})

test('uncooled and colder than the dark says colder', () => {
  const v = darkView(status({ temp: 26 }))
  expect(v.tone).toBe('ok')
  expect(darkDeltaText(v.temp!.delta)).toBe('6 °C colder than the dark')
})

test('cooled, temperature only: still a mismatch (amber)', () => {
  const v = darkView(status({ cooled: true }))
  expect(v).toEqual({ tone: 'warn', word: 'mismatch', temp: null })
  expect(calibrationLine(status({ cooled: true }))).toContain('dark differs: temperature')
})

test('uncooled with another difference: a mismatch (amber)', () => {
  for (const differs of [['gain'], ['gain', 'temperature'], ['exposure'], ['offset'], ['bit depth'], ['region']]) {
    const v = darkView(status({ differs }))
    expect(v.tone, differs.join()).toBe('warn')
    expect(v.word).toBe('mismatch')
    expect(calibrationLine(status({ differs }))).toContain(`dark differs: ${differs.join(', ')}`)
  }
})

test('a match and no dark are as before', () => {
  expect(darkView(status({ differs: [] }))).toEqual({ tone: 'ok', word: 'applied', temp: null })
  expect(darkView({ darks: { applied: false } } as unknown as Status)).toEqual({ tone: 'muted', word: 'none', temp: null })
  // the master's temperature unknown: nothing to state, so the old amber
  const s = status({})
  delete (s.darks as { temp_c?: number }).temp_c
  expect(darkView(s).tone).toBe('warn')
})
