import { useEffect, useState } from 'react'
import { api, type Status } from '../../api'

/** The observing site, read once for the drawing and the naming (the box judges with its own). */
let known: { latitude: number; longitude: number } | null = null
export function useSite() {
  const [site, setSite] = useState(known)
  useEffect(() => {
    let live = true
    void api<Status>('GET', '/status').then((s) => { known = s.site ?? null; if (live) setSite(known) }).catch(() => { /* no site, no names */ })
    return () => { live = false }
  }, [])
  return site
}
