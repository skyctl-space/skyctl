/**
 * A latitude or a longitude as a person types it: `45.7640`, `-3.2`, `45 45.8 N`, `45° 45′ 48″ N`, `12.5 W`, `45,764` (a decimal comma).
 * Pure, so the browser tests can run it without a page. The answer is a number or the key of what to tell the person.
 */
export type Axis = 'lat' | 'lon'
export type Parsed = { value: number } | { error: 'setup.coord_unreadable' | 'setup.coord_lat_range' | 'setup.coord_lon_range' }

const LETTERS: Record<Axis, string> = { lat: 'NS', lon: 'EW' }

export function parseCoord(text: string, axis: Axis): Parsed {
  const unreadable = { error: 'setup.coord_unreadable' as const }
  let s = text.trim().toUpperCase()
  if (!s) return unreadable
  let sign = 1
  const m = /^([NSEW])\s*(.*)$|^(.*?)\s*([NSEW])$/.exec(s)
  if (m) {
    const letter = m[1] ?? m[4]
    if (!LETTERS[axis].includes(letter)) return unreadable
    if (letter === 'S' || letter === 'W') sign = -1
    s = (m[2] ?? m[3] ?? '').trim()
  }
  if (s.startsWith('-')) { sign = -sign; s = s.slice(1).trim() }
  else if (s.startsWith('+')) s = s.slice(1).trim()
  // a decimal comma only when it is the one separator ("45,764"), never "45, 45.8"
  if (/^\d+,\d+$/.test(s)) s = s.replace(',', '.')
  const parts = s.replace(/[°º'′"″]/g, ' ').split(/\s+/).filter(Boolean)
  if (parts.length < 1 || parts.length > 3 || !parts.every((p) => /^\d+(\.\d+)?$/.test(p))) return unreadable
  const [d, mi = 0, se = 0] = parts.map(Number)
  if (parts.length > 1 && (!Number.isInteger(d) || (parts.length === 3 && !Number.isInteger(mi)) || mi >= 60 || se >= 60)) return unreadable
  const value = sign * (d + mi / 60 + se / 3600)
  const max = axis === 'lat' ? 90 : 180
  if (Math.abs(value) > max) return { error: axis === 'lat' ? 'setup.coord_lat_range' : 'setup.coord_lon_range' }
  return { value }
}

/** `45° 45.8′ N`: degrees and decimal minutes, the way a chart writes it. */
export function formatDm(value: number, axis: Axis): string {
  const letter = axis === 'lat' ? (value < 0 ? 'S' : 'N') : (value < 0 ? 'W' : 'E')
  const a = Math.abs(value)
  let d = Math.floor(a)
  let m = Math.round((a - d) * 600) / 10
  if (m >= 60) { d += 1; m = 0 }
  return `${d}° ${m.toFixed(1)}′ ${letter}`
}
