/** The box's network name (ADR 0063): the part of a name that a phone can find at `<host>.local`. Pure. */

/** `Garden scope` becomes `garden-scope`: lower case letters, digits and single hyphens, at most 63 characters; empty when nothing usable is left. */
export function hostFromName(name: string): string {
  const plain = name.normalize('NFD').replace(/[̀-ͯ]/g, '').toLowerCase()
  return plain.replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 63).replace(/-+$/g, '')
}

/** A host name that every phone's own name for the box would replace: the factory name of a Raspberry Pi, or the loopback name. */
export const isDefaultHost = (host: string | null | undefined): boolean => host === 'raspberrypi' || host === 'localhost'

/** The address of the page after a rename (same port and path), only where the page was reached by a `.local` name: any other address stays as it is. */
export function addressAfterRename(current: URL, mdns: string): string | null {
  if (!current.hostname.endsWith('.local')) return null
  const to = new URL(current.href)
  to.hostname = mdns
  return to.origin + '/'
}
