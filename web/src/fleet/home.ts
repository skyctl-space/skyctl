// The way back from a box that was opened from another box's All scopes (ADR 0093). The address carries the home page's origin; it is only ever used
// for a link, after it was checked to be an address on a local network. No key and no trust go with it.
const KEY = 'skyctl.fleet.home'
const SUFFIXES = ['.local', '.lan', '.home.arpa', '.internal', '.ts.net', '.skyctl.link']

/** The same addresses the server takes as a neighbouring box's page (`fleet::peer_origin`). */
function localOrigin(v: string): boolean {
  let u: URL
  try { u = new URL(v) } catch { return false }
  if (u.origin !== v || (u.protocol !== 'http:' && u.protocol !== 'https:')) return false
  const h = u.hostname
  const ip = /^(\d+)\.(\d+)\.\d+\.\d+$/.exec(h)
  if (ip) {
    const a = Number(ip[1]), b = Number(ip[2])
    return a === 10 || a === 127 || (a === 192 && b === 168) || (a === 172 && b >= 16 && b < 32) || (a === 169 && b === 254) || (a === 100 && b >= 64 && b < 128)
  }
  if (h.endsWith('.skyctl.link')) return u.protocol === 'https:'
  return /^[a-z0-9-]{3,}$/.test(h) || SUFFIXES.some((s) => h.endsWith(s))
}

function take(): void {
  const m = /^(.*)&home=([^&]*)$/.exec(window.location.hash)
  if (!m) return
  try {
    const home = decodeURIComponent(m[2])
    if (localOrigin(home) && home !== window.location.origin) window.sessionStorage.setItem(KEY, home)
  } catch { /* not an address */ }
  window.history.replaceState(null, '', m[1])
}
if (typeof window !== 'undefined') take()

export function homeOrigin(): string | null {
  const v = window.sessionStorage.getItem(KEY)
  return v && localOrigin(v) ? v : null
}
