import { expect, test } from '@playwright/test'
import { formatDm, parseCoord } from '../src/setup/coords'
import { hopUrl, parseReturn } from '../src/setup/location'
import { addressAfterRename, hostFromName, isDefaultHost } from '../src/setup/host'

// The pure parts of the first-run wizard, without a browser: typed coordinates, the location hop's address and return, the network name.

test.describe('typed coordinates', () => {
  test('decimal, degrees and minutes, with letters and signs', () => {
    expect(parseCoord('45.7640', 'lat')).toEqual({ value: 45.764 })
    expect(parseCoord('-3.2', 'lon')).toEqual({ value: -3.2 })
    expect(parseCoord('45,764', 'lat')).toEqual({ value: 45.764 })
    expect((parseCoord('45 45.8 N', 'lat') as { value: number }).value).toBeCloseTo(45.76333, 4)
    expect((parseCoord('45° 45′ 48″ N', 'lat') as { value: number }).value).toBeCloseTo(45.76333, 4)
    expect((parseCoord('12.5 W', 'lon') as { value: number }).value).toBe(-12.5)
    expect((parseCoord('S 33 52', 'lat') as { value: number }).value).toBeCloseTo(-33.8667, 3)
    expect((parseCoord('40 N', 'lat') as { value: number }).value).toBe(40)
    expect((parseCoord('105 W', 'lon') as { value: number }).value).toBe(-105)
  })

  test('what cannot be read or is out of range says which', () => {
    expect(parseCoord('', 'lat')).toEqual({ error: 'setup.coord_unreadable' })
    expect(parseCoord('abc', 'lon')).toEqual({ error: 'setup.coord_unreadable' })
    expect(parseCoord('45 N', 'lon')).toEqual({ error: 'setup.coord_unreadable' }) // a latitude letter on a longitude
    expect(parseCoord('45 75.0', 'lat')).toEqual({ error: 'setup.coord_unreadable' }) // sixty minutes or more
    expect(parseCoord('1 2 3 4', 'lat')).toEqual({ error: 'setup.coord_unreadable' })
    expect(parseCoord('95', 'lat')).toEqual({ error: 'setup.coord_lat_range' })
    expect(parseCoord('181', 'lon')).toEqual({ error: 'setup.coord_lon_range' })
    expect(parseCoord('-91', 'lat')).toEqual({ error: 'setup.coord_lat_range' })
  })

  test('degrees and decimal minutes are written the way a chart writes them', () => {
    expect(formatDm(45.76333, 'lat')).toBe('45° 45.8′ N')
    expect(formatDm(-3.5, 'lon')).toBe('3° 30.0′ W')
    expect(formatDm(59.99999, 'lat')).toBe('60° 0.0′ N')
  })
})

test.describe('the location hop', () => {
  test('the address carries everything in the fragment, the way the page expects it', () => {
    const u = hopUrl({ nonce: 'abc123', returnUrls: ['http://garden-scope.local/', 'http://192.168.1.50/'], boxName: 'Garden scope', page: 'https://example.test/location/' })
    expect(u.startsWith('https://example.test/location/#')).toBe(true)
    const q = new URLSearchParams(u.split('#')[1])
    expect(q.get('r')).toBe('http://garden-scope.local/')
    expect(q.get('a')).toBe('http://192.168.1.50/')
    expect(q.get('n')).toBe('abc123')
    expect(q.get('b')).toBe('Garden scope')
    expect(new URL(u).search).toBe('') // nothing in the query: no request to the host carries it
  })

  test('only a well formed return is read', () => {
    expect(parseReturn('#site=12.34,56.78,25&n=abc')).toEqual({ latitude: 12.34, longitude: 56.78, accuracy: 25, nonce: 'abc' })
    expect(parseReturn('#site=12.34,56.78&n=abc')).toEqual({ latitude: 12.34, longitude: 56.78, accuracy: null, nonce: 'abc' })
    expect(parseReturn('#site=12.34,56.78')).toBeNull() // no nonce: never applied
    expect(parseReturn('#n=abc')).toBeNull()
    expect(parseReturn('#site=91,0,1&n=abc')).toBeNull()
    expect(parseReturn('#site=0,181,1&n=abc')).toBeNull()
    expect(parseReturn('#site=a,b,c&n=abc')).toBeNull()
    expect(parseReturn('#settings/box')).toBeNull()
  })
})

test.describe('the network name', () => {
  test('a box name becomes a host name', () => {
    expect(hostFromName('Garden scope')).toBe('garden-scope')
    expect(hostFromName('  Télescope du toit! ')).toBe('telescope-du-toit')
    expect(hostFromName('---')).toBe('')
    expect(hostFromName('a'.repeat(80)).length).toBe(63)
  })

  test('the factory name is the one that is replaced by default', () => {
    expect(isDefaultHost('raspberrypi')).toBe(true)
    expect(isDefaultHost('astropi')).toBe(false)
    expect(isDefaultHost(null)).toBe(false)
  })

  test('the page moves to the new name only where it was reached by a .local name', () => {
    expect(addressAfterRename(new URL('http://astropi.local:8080/#settings/box'), 'garden-scope.local')).toBe('http://garden-scope.local:8080/')
    expect(addressAfterRename(new URL('http://192.168.1.50/'), 'garden-scope.local')).toBeNull()
  })
})
