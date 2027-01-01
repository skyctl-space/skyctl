import { useEffect, useState } from 'react'
import { useSize, useSizeChoice } from '../size'
import type { Density, Orientation, SizeClass } from './types'

/** The one module that reads media queries for layout (B.2). The phone query is the one Settings uses (`isSheet`). */
const PHONE = '(max-width: 699px), (max-height: 520px) and (max-width: 950px)'
const match = (q: string) => window.matchMedia(q).matches

let users = 0
export interface Screen { size: SizeClass; orientation: Orientation; pointer: Density }
function read(): Screen {
  const size: SizeClass = match(PHONE) ? 'phone' : window.innerWidth >= 1680 ? 'desktop' : window.innerWidth >= 1280 ? 'laptop' : 'tablet'
  const orientation: Orientation = window.innerWidth >= window.innerHeight ? 'landscape' : 'portrait'
  const pointer: Density = size === 'phone' || size === 'tablet' || match('(pointer: coarse)') ? 'touch' : 'fine'
  return { size, orientation, pointer }
}

/** Sets `data-size-class` and `data-density` on <html> (only while the shell is on screen: the solar screen never has them). `gloves` is a device setting. */
export function useScreen(gloves: boolean): Screen & { density: Density } {
  const size = useSize()
  const [choice] = useSizeChoice()
  const [s, setS] = useState(read)
  useEffect(() => {
    const on = () => setS((old) => { const n = read(); return n.size === old.size && n.orientation === old.orientation && n.pointer === old.pointer ? old : n })
    window.addEventListener('resize', on)
    return () => window.removeEventListener('resize', on)
  }, [])
  // one setting for both products (size.ts): Gloves is `gloves`, Standard `touch`, Compact `fine`; the old Night watch flag still says gloves
  // Automatic keeps the deep-sky screen's own rule (a phone, a tablet or a coarse pointer is `touch`, the rest `fine`), so it looks as it did before the setting
  const density: Density = gloves || size === 'gloves' && choice !== 'auto' ? 'gloves' : choice === 'auto' ? s.pointer : size === 'standard' ? 'touch' : 'fine'
  useEffect(() => {
    const d = document.documentElement.dataset
    d.sizeClass = s.size; d.density = density
    users++
    return () => { if (--users === 0) { delete d.sizeClass; delete d.density } } // the deep-sky screen and its settings page both call this: the last one out clears
  }, [s.size, density])
  return { ...s, density }
}
