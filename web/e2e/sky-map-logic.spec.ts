import { expect, test } from '@playwright/test'
import { bodiesFrom, boxNow, centreAltAz, centreFor, julianDay, layerChanges, lstDeg, mountPoint, offeredLayers, readLayerChoice, skyTheme, suggestion } from '../src/sky/mapLogic'

// The pure part of the map's wrapper, without a browser.

test('the app theme maps to the component theme; red is the built-in strict red', () => {
  expect(skyTheme('night')).toBe('default')
  expect(skyTheme('day')).toBe('default')
  expect(skyTheme('red')).toBe('night')
  expect(skyTheme(undefined)).toBe('default')
})

test('sidereal time from the box clock matches the standard value', () => {
  // 2000-01-01 12:00 UTC: GMST 280.46 degrees
  expect(julianDay(Date.UTC(2000, 0, 1, 12))).toBeCloseTo(2451545.0, 6)
  expect(lstDeg(Date.UTC(2000, 0, 1, 12), 0)).toBeCloseTo(280.4606, 3)
  expect(lstDeg(Date.UTC(2000, 0, 1, 12), 90)).toBeCloseTo((280.4606 + 90) % 360, 3)
  expect(lstDeg(Date.UTC(2026, 11, 17, 3), -105)).toBeGreaterThanOrEqual(0)
})

test('the centre is shifted so the object lands in the part that shows', () => {
  expect(centreFor(10, 20, { top: 0, bottom: 0, right: 0 }, 400, 40)).toEqual({ ra: 10, dec: 20 })
  // 200 px covered at the bottom, 10 px per degree: the object is 10 degrees above the centre of the map, so the centre is south of it
  const c = centreFor(10, 20, { top: 0, bottom: 200, right: 0 }, 400, 40)
  expect(c.dec).toBeCloseTo(10, 6); expect(c.ra).toBeCloseTo(10, 6)
  // the top covered pushes the other way
  expect(centreFor(10, 20, { top: 100, bottom: 0, right: 0 }, 400, 40).dec).toBeCloseTo(25, 6)
  // the right covered: the centre has a smaller right ascension (east is left)
  expect(centreFor(10, 0, { top: 0, bottom: 0, right: 200 }, 400, 40).ra).toBeCloseTo(0, 6)
  // never past the pole, never NaN, RA stays in range
  expect(centreFor(1, 89, { top: 0, bottom: -4000, right: 0 }, 400, 40).dec).toBeLessThanOrEqual(89.5)
  expect(centreFor(1, 0, { top: 0, bottom: 0, right: 400 }, 400, 40).ra).toBeGreaterThanOrEqual(0)
  expect(centreFor(5, 5, { top: 0, bottom: 10, right: 0 }, 0, 40)).toEqual({ ra: 5, dec: 5 })
})

test('with a site the shift is made in altitude and azimuth, because the ground is level', () => {
  const none = { top: 0, bottom: 0, right: 0 }
  // on the meridian, latitude 40, declination 0: due south at 50 degrees
  const south = centreAltAz(100, 0, 40, 100, none, 400, 40)
  expect(south.alt).toBeCloseTo(50, 6); expect(south.az).toBeCloseTo(180, 6)
  // six hours after the meridian on the equator: setting, due west
  const west = centreAltAz(10, 0, 40, 100, none, 400, 40)
  expect(west.alt).toBeCloseTo(0, 6); expect(west.az).toBeCloseTo(270, 6)
  // covered at the bottom: the centre is that much lower, in the same direction
  const under = centreAltAz(100, 0, 40, 100, { top: 0, bottom: 200, right: 0 }, 400, 40)
  expect(under.alt).toBeCloseTo(40, 6); expect(under.az).toBeCloseTo(180, 6)
  // covered at the right: the centre has a larger azimuth
  expect(centreAltAz(100, 0, 40, 100, { top: 0, bottom: 0, right: 200 }, 400, 40).az).toBeGreaterThan(180)
  // never past the zenith, never NaN
  expect(centreAltAz(100, 40, 40, 100, { top: 4000, bottom: 0, right: 0 }, 400, 40).alt).toBeLessThanOrEqual(89.5)
  expect(Number.isFinite(centreAltAz(5, 90, 90, 5, none, 0, 40).az)).toBe(true)
})

test('a tap suggests only an id of the four kinds; the empty sky and anything odd suggests nothing', () => {
  expect(suggestion({ host_id: 'dso:NGC 224' })).toBe('dso:NGC 224')
  expect(suggestion({ host_id: 'star:32349' })).toBe('star:32349')
  expect(suggestion({ host_id: 'body:Moon' })).toBe('body:Moon')
  expect(suggestion({ host_id: 'user:9a1e-1' })).toBe('user:9a1e-1')
  expect(suggestion({ host_id: null })).toBeNull()
  expect(suggestion(undefined)).toBeNull()
  expect(suggestion({ host_id: 'javascript:alert(1)' })).toBeNull()
  expect(suggestion({ host_id: 'dso:' })).toBeNull()
  expect(suggestion({ host_id: 'dso:' + 'x'.repeat(90) })).toBeNull()
  expect(suggestion({ host_id: 'dso:a\nb' })).toBeNull()
})

test('the bodies are the box\'s: the Sun first, the Moon and planets after, bad numbers dropped', () => {
  const b = bodiesFrom({
    sky_sun: { altitude_deg: 10, azimuth_deg: 100, ra_hours: 6, dec_deg: 23, hour_angle_h: 0, minutes_to_meridian: 0 },
    sky_targets: [{ id: 'moon', name: 'Moon', altitude_deg: 1, azimuth_deg: 1, ra_hours: 12, dec_deg: -5 }, { id: 'venus', name: 'Venus', altitude_deg: 1, azimuth_deg: 1, ra_hours: Number.NaN, dec_deg: 0 }, { id: 'mars', name: 'Mars', altitude_deg: 1, azimuth_deg: 1, ra_hours: 1, dec_deg: 1 }],
  }, 'Sun')
  expect(b.map((x) => [x.kind, x.name])).toEqual([['sun', 'Sun'], ['moon', 'Moon'], ['planet', 'Mars']])
  expect(b[0].ra_deg).toBe(90)
  expect(new Set(b.map((x) => x.id)).size).toBe(3)
  expect(b.map((x) => x.image)).toEqual([undefined, 'moon', 'mars'])
  const l = bodiesFrom({ sky_sun: undefined, sky_targets: [{ id: 'moon', name: 'Moon', altitude_deg: 1, azimuth_deg: 1, ra_hours: 12, dec_deg: -5 }] }, 'Sun', { moon: { phase: 0.4, limb_deg: 70 } })
  expect([l[0].phase, l[0].limb_deg]).toEqual([0.4, 70])
  expect(bodiesFrom(null, 'Sun')).toEqual([])
})

test('the mount marker and the box clock', () => {
  expect(mountPoint(null)).toBeNull()
  expect(mountPoint({ mount: { pointing: { ra_hours: 2, dec_deg: 3 } } } as never)).toEqual({ ra: 30, dec: 3 })
  expect(mountPoint({ mount: { pointing: { ra_hours: Number.NaN, dec_deg: 3 } } } as never)).toBeNull()
  expect(boxNow(1000, 50, 80)).toBe(1030)
  expect(boxNow(undefined, 0, 10)).toBeNull()
  expect(boxNow(1000, 50, 40)).toBe(1000)
})

test('layers: unknown, deprecated and the landscape are not offered; only changes are kept; a bad saved choice is ignored', () => {
  const defs = [
    { id: 'stars', default: true, group: 'sky' as const, later: false }, { id: 'milky_way', default: true, group: 'sky' as const, later: false, deprecated: true },
    { id: 'landscape', default: false, group: 'overlays' as const, later: false }, { id: 'brand_new', default: true, group: 'sky' as const, later: false },
    { id: 'satellites', default: false, group: 'sky' as const, later: true }, { id: 'fov', default: true, group: 'overlays' as const, later: false },
  ]
  const o = offeredLayers(defs)
  expect(o.sky.map((d) => d.id)).toEqual(['stars', 'satellites'])
  expect(o.overlays.map((d) => d.id)).toEqual(['fov'])
  expect(layerChanges(defs, { stars: false, fov: true, satellites: false, bogus: true })).toEqual({ stars: false })
  expect(readLayerChoice('{"stars":false,"x":1,"Bad Key":true}')).toEqual({ stars: false })
  expect(readLayerChoice('not json')).toEqual({})
  expect(readLayerChoice(null)).toEqual({})
})
