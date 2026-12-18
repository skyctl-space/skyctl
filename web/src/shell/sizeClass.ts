import { useEffect, useState } from 'react'
import type { Density, Orientation, SizeClass } from './types'

/** The one module that reads media queries for layout (B.2). The phone query is the one Settings uses (`isSheet`). */
const PHONE = '(max-width: 699px), (max-height: 520px) and (max-width: 950px)'
const match = (q: string) => window.matchMedia(q).matches

export interface Screen { size: SizeClass; orientation: Orientation; pointer: Density }
function read(): Screen {
  const size: SizeClass = match(PHONE) ? 'phone' : window.innerWidth >= 1680 ? 'desktop' : window.innerWidth >= 1280 ? 'laptop' : 'tablet'
  const orientation: Orientation = window.innerWidth >= window.innerHeight ? 'landscape' : 'portrait'
  const pointer: Density = size === 'phone' || size === 'tablet' || match('(pointer: coarse)') ? 'touch' : 'fine'
  return { size, orientation, pointer }
}

/** Sets `data-size-class` and `data-density` on <html> (only while the shell is on screen: the solar screen never has them). `gloves` is a device setting. */
export function useScreen(gloves: boolean): Screen & { density: Density } {
  const [s, setS] = useState(read)
  useEffect(() => {
    const on = () => setS((old) => { const n = read(); return n.size === old.size && n.orientation === old.orientation && n.pointer === old.pointer ? old : n })
    window.addEventListener('resize', on)
    return () => window.removeEventListener('resize', on)
  }, [])
  const density: Density = gloves ? 'gloves' : s.pointer
  useEffect(() => {
    const d = document.documentElement.dataset
    d.sizeClass = s.size; d.density = density
    return () => { delete d.sizeClass; delete d.density }
  }, [s.size, density])
  return { ...s, density }
}
