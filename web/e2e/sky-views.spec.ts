import { expect, test } from '@playwright/test'
import { frameDraggable, layerSettingKey, viewDefs, viewLayers, VIEWS } from '../src/sky/views'
import type { LayerDef } from '../src/sky/mapLogic'

// The pure part of the map's view profiles (docs/project/deep-sky/sky-map.md), without a browser.
const defs: LayerDef[] = ['fov_compass', 'constellation_lines', 'constellation_names', 'stars'].map((id) => ({ id, default: id !== 'fov_compass', group: 'sky', later: false }))

test('the sheet changes nothing, Frame turns the compass on and the constellations off', () => {
  expect(VIEWS.sheet.layers).toEqual({})
  expect(VIEWS.plan.layers).toEqual({ observation_list: true })
  expect(VIEWS.frame.layers).toEqual({ fov_compass: true, constellation_lines: false, constellation_names: false })
  const frame = Object.fromEntries(viewDefs('frame', defs).map((d) => [d.id, d.default]))
  expect(frame).toEqual({ fov_compass: true, constellation_lines: false, constellation_names: false, stars: true })
  expect(viewDefs('sheet', defs)).toEqual(defs)
})

test('the person\'s changes lie on top of the view\'s own layers', () => {
  expect(viewLayers('frame', { constellation_lines: true, stars: false })).toEqual({ fov_compass: true, constellation_lines: true, constellation_names: false, stars: false })
  expect(viewLayers('plan', { stars: false })).toEqual({ observation_list: true, stars: false })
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

test('the Sequence map: objects and labels off, the Moon and the meridian on, no Frame button, a tap names the object, it never moves by itself', () => {
  const v = VIEWS.sequence
  expect(v.layers).toMatchObject({ deep_sky_objects: false, deep_sky_labels: false, constellation_lines: false, star_labels: false, planets: true, meridian: true, observation_list: true })
  expect(v.frameButton).toBe(false)
  expect(v.framePressed).toBe(false)
  expect(v.moveFrame).toBe('never')
  expect(v.tapChip).toBe(true)
  expect(v.neverMoves).toBe(true)
  expect(v.readOnlyOnPhone).toBe(true)
  expect(frameDraggable('sequence', true, false)).toBe(false)
  expect([VIEWS.sheet, VIEWS.plan, VIEWS.frame].map((x) => x.tapChip)).toEqual([false, false, false])
  expect(layerSettingKey('sequence')).toBe('sky.layers.sequence')
})
