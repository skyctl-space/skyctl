// A picture of the managed box (ADR 0093): an <img> sends no key, so it is fetched with it and shown from a blob address.
import { useEffect, useState } from 'react'
import { managed } from './managed'

/** `url` as it is for this box; for a managed one the fetched picture, '' while it is on its way. */
export function useBoxSrc(url: string): string {
  const [src, setSrc] = useState('')
  useEffect(() => {
    if (!managed) return
    let gone = false
    let made = ''
    setSrc('')
    fetch(url).then((r) => (r.ok ? r.blob() : Promise.reject(new Error(String(r.status))))).then(
      (b) => { if (!gone) { made = URL.createObjectURL(b); setSrc(made) } },
      () => { if (!gone) setSrc('data:,') },
    )
    return () => { gone = true; if (made) URL.revokeObjectURL(made) }
  }, [url])
  return managed ? src : url
}
