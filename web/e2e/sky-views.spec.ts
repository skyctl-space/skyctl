import { expect, test } from '@playwright/test'
import { frameDraggable, layerSettingKey, viewDefs, viewLayers, VIEWS } from '../src/sky/views'
import { layerChanges, type LayerDef } from '../src/sky/mapLogic'

// The pure part of the map's view profiles (docs/project/deep-sky/sky-map.md), without a browser.
const defs: LayerDef[] = ['fov_compass', 'constellation_lines', 'constellation_names', 'stars', 'horizon_fill'].map((id) => ({ id, default: id !== 'fov_compass' && id !== 'horizon_fill', group: 'sky', later: false }))

test('every view starts with the Ground on (skyview\'s own default stays off); Frame also turns the compass on and the constellations off', () => {
  expect(VIEWS.sheet.layers).toEqual({ horizon_fill: true })
  expect(VIEWS.plan.layers).toEqual({ horizon_fill: true, observation_list: false })
  expect(VIEWS.frame.layers).toEqual({ horizon_fill: true, fov_compass: true, constellation_lines: false, constellation_names: false })
  const frame = Object.fromEntries(viewDefs('frame', defs).map((d) => [d.id, d.default]))
  expect(frame).toEqual({ fov_compass: true, constellation_lines: false, constellation_names: false, stars: true, horizon_fill: true })
  for (const v of ['sheet', 'plan', 'frame'] as const) expect(viewDefs(v, defs).find((d) => d.id === 'horizon_fill')!.default).toBe(true)
})

test('Ground: a saved choice without it gets it on; a person who turned it off keeps it off, and only that difference is saved', () => {
  expect(viewLayers('sheet', {}).horizon_fill).toBe(true)
  expect(viewLayers('sheet', { constellation_lines: false }).horizon_fill).toBe(true)
  expect(viewLayers('sheet', { horizon_fill: false }).horizon_fill).toBe(false)
  const sheet = viewDefs('sheet', defs)
  expect(layerChanges(sheet, { horizon_fill: true })).toEqual({})
  expect(layerChanges(sheet, { horizon_fill: false })).toEqual({ horizon_fill: false })
  expect(layerChanges(sheet, { horizon_fill: false, stars: false })).toEqual({ horizon_fill: false, stars: false })
})

test('the person\'s changes lie on top of the view\'s own layers', () => {
  expect(viewLayers('frame', { constellation_lines: true, stars: false })).toEqual({ horizon_fill: true, fov_compass: true, constellation_lines: true, constellation_names: false, stars: false })
  expect(viewLayers('plan', { stars: false })).toEqual({ horizon_fill: true, observation_list: false, stars: false })
})

test('only Plan draws the plan\'s targets on the map', () => {
  expect(Object.entries(VIEWS).filter(([, v]) => v.planList).map(([k]) => k)).toEqual(['plan'])
})

test('only Frame presses the Frame button at the start; Plan and Frame are read only on a phone, the sheet is not', () => {
  expect(VIEWS.frame.framePressed).toBe(true)
  expect(VIEWS.plan.framePressed).toBe(false)
  expect(VIEWS.sheet.framePressed).toBe(false)
  expect(VIEWS.frame.start).toBe('framing')
  expect(VIEWS.plan.start).toBe('selected')
  expect([VIEWS.sheet, VIEWS.plan, VIEWS.frame].map((v) => v.readOnlyOnPhone)).toEqual([false, true, true])
  expect([VIEWS.sheet, VIEWS.plan, VIEWS.frame].map((v) => v.tapSelects)).toEqual([true, true, true])
})

test('the framing rectangle is dragged only in Frame, with the numbers panel there, and unlocked', () => {
  expect(frameDraggable('frame', false, false)).toBe(false)
  expect(frameDraggable('frame', true, true)).toBe(false)
  expect(frameDraggable('frame', true, false)).toBe(true)
  expect(frameDraggable('plan', true, false)).toBe(false)
  expect(frameDraggable('sheet', true, false)).toBe(false)
})

test('layer changes are kept per view in the device store', () => {
  expect(layerSettingKey('plan')).not.toBe(layerSettingKey('frame'))
  expect(layerSettingKey('frame')).toBe('sky.layers.frame')
})

