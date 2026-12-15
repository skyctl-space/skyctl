/**
 * The location hop (ADR 0062): a phone shares its position only with a secure page and the box's page is plain http, so a small static page of the
 * project asks for it and brings the phone back with the numbers in the FRAGMENT of the box's own address. A URL alone never applies a position:
 * the box confirms the nonce and the person confirms the numbers.
 */

/** Pinned in code: the box never accepts another address for the hop. */
export const LOCATION_PAGE = 'https://skyctl-space.github.io/skyctl/location/'

/** The address the phone is sent to: everything is in the fragment, so no request to the project's host carries it. */
export function hopUrl(opts: { nonce: string; returnUrls: string[]; boxName: string; page?: string }): string {
  const [r, a] = opts.returnUrls
  const parts = [`r=${encodeURIComponent(r ?? '')}`]
  if (a) parts.push(`a=${encodeURIComponent(a)}`)
  parts.push(`n=${encodeURIComponent(opts.nonce)}`, `b=${encodeURIComponent(opts.boxName)}`)
  return `${opts.page ?? LOCATION_PAGE}#${parts.join('&')}`
}

export interface HopReturn { latitude: number; longitude: number; accuracy: number | null; nonce: string }

/** `#site=12.34,56.78,25&n=<nonce>` as the phone brings it back, else null (anything else in the hash is not ours). */
export function parseReturn(hash: string): HopReturn | null {
  const q = new URLSearchParams(hash.startsWith('#') ? hash.slice(1) : hash)
  const site = q.get('site'), nonce = q.get('n')
  if (!site || !nonce) return null
  const [la, lo, ac] = site.split(',')
  const latitude = Number(la), longitude = Number(lo)
  if (!la || !lo || !Number.isFinite(latitude) || !Number.isFinite(longitude) || Math.abs(latitude) > 90 || Math.abs(longitude) > 180) return null
  const accuracy = ac !== undefined && ac !== '' && Number.isFinite(Number(ac)) ? Number(ac) : null
  return { latitude, longitude, accuracy, nonce }
}

/**
 * Read once, when the page loads: the numbers are taken out of the address bar at once (`replaceState`) so they are not left in the history or a
 * bookmark, and kept in memory until the person confirms or cancels.
 */
let returned: HopReturn | null = null
if (typeof window !== 'undefined') {
  returned = parseReturn(window.location.hash)
  if (returned) window.history.replaceState(window.history.state, '', window.location.pathname + window.location.search)
}
export function takeReturn(): HopReturn | null {
  const r = returned
  returned = null
  return r
}
export function hasReturn(): boolean { return returned !== null }

/** Can this phone reach the project's page? A `no-cors` fetch of a small file, 3 seconds: asked when the step opens, so the button is greyed with its reason before it is pressed. */
export async function pageReachable(page: string = LOCATION_PAGE): Promise<boolean> {
  const ctl = new AbortController()
  const timer = window.setTimeout(() => ctl.abort(), 3000)
  try {
    await fetch(`${page}ping.txt`, { mode: 'no-cors', cache: 'no-store', signal: ctl.signal })
    return true
  } catch {
    return false
  } finally {
    window.clearTimeout(timer)
  }
}
