import { useEffect, useState } from 'react'

/**
 * Cards on the picture (plate solve, Go to, slew pad, focuser, rotator, filter wheel, flat cover): only one is open at a time, so the picture is never covered twice. Opening one
 * closes the other. Closing a card never stops anything that is running; a chip on the picture opens it again.
 */
export type CardId = 'solve' | 'goto' | 'slew' | 'focus' | 'rotator' | 'filterwheel' | 'flatcover' | 'tools' | 'widgets' | 'display' | 'flip' | 'planethelper' | 'powerout' | 'names'
let current: CardId | null = null
const listeners = new Set<() => void>()
const emit = () => listeners.forEach((l) => l())

export const openCard = (id: CardId | null) => { if (current !== id) { current = id; emit() } }
export const closeCard = (id: CardId) => { if (current === id) { current = null; emit() } }

/** [is this card open, open it, close it] */
export function useCard(id: CardId): [boolean, () => void, () => void] {
  const [, force] = useState(0)
  useEffect(() => { const l = () => force((n) => n + 1); listeners.add(l); return () => { listeners.delete(l) } }, [])
  return [current === id, () => openCard(id), () => closeCard(id)]
}

/** Is any card open? (The "Set up" chip steps aside while one is, so it is never drawn on top of a card.) */
export function useAnyCard(): boolean {
  const [, force] = useState(0)
  useEffect(() => { const l = () => force((n) => n + 1); listeners.add(l); return () => { listeners.delete(l) } }, [])
  return current !== null
}
