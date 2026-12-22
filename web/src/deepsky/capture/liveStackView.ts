import { useEffect, useState } from 'react'

/** Which picture the Live view shows while a live stack exists: the stack, or the last frame (the stream). One choice for the page. */
export type StackView = 'stack' | 'last'
let view: StackView = 'stack'
const listeners = new Set<() => void>()

export function useStackView(): [StackView, (v: StackView) => void] {
  const [, force] = useState(0)
  useEffect(() => { const l = () => force((n) => n + 1); listeners.add(l); return () => { listeners.delete(l) } }, [])
  return [view, (v) => { view = v; listeners.forEach((l) => l()) }]
}
