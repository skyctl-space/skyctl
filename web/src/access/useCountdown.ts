import { useEffect, useState } from 'react'

/** Whole seconds left until `endsAt` (a `Date.now()` value), or 0. Draws again twice a second while there is time left. */
export function useCountdown(endsAt: number | null): number {
  const [, tick] = useState(0)
  useEffect(() => {
    if (endsAt == null) return
    const id = window.setInterval(() => tick((n) => n + 1), 500)
    return () => window.clearInterval(id)
  }, [endsAt])
  return endsAt == null ? 0 : Math.max(0, Math.ceil((endsAt - Date.now()) / 1000))
}

/** The parts of `m:ss`, for a sentence with the named parameters `{minutes}` and `{seconds}`. */
export const clock = (s: number): { minutes: number; seconds: string } => ({ minutes: Math.floor(s / 60), seconds: String(s % 60).padStart(2, '0') })
