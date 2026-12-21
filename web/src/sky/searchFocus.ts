/**
 * "Focus the map's search" for a button elsewhere on the deep-sky screen (*Add from search* in Plan, *Find a target* in the Target form): the search on the
 * map registers itself while it is on screen. A caller that gets `false` has no search in front of it (Sequence has none) and opens the Sky sheet instead.
 */
let focuser: (() => void) | null = null
export function registerSearchFocus(f: () => void): () => void {
  focuser = f
  return () => { if (focuser === f) focuser = null }
}
export function focusMapSearch(): boolean {
  if (!focuser) return false
  focuser()
  return true
}
