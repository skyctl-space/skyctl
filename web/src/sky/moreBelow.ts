import { useCallback, useRef } from 'react'

/**
 * Says that a scrolling region goes on below its edge: a callback ref that keeps `data-more` on the element while something is under it (the fade and the
 * chevron are CSS, `[data-more]::after`). Nothing on the screen said that a card's buttons were further down.
 */
export function useMoreBelow(): (el: HTMLElement | null) => void {
  const stop = useRef<(() => void) | null>(null)
  return useCallback((el: HTMLElement | null) => {
    stop.current?.()
    stop.current = null
    if (!el) return
    const check = () => { el.toggleAttribute('data-more', el.scrollHeight - el.clientHeight - el.scrollTop > 2) }
    const size = new ResizeObserver(check)
    const watch = () => { size.disconnect(); size.observe(el); for (const c of el.children) size.observe(c); check() }
    const tree = new MutationObserver(watch) // a block that arrives later (the framing) is watched too
    tree.observe(el, { childList: true, subtree: true, characterData: true })
    el.addEventListener('scroll', check, { passive: true })
    watch()
    stop.current = () => { size.disconnect(); tree.disconnect(); el.removeEventListener('scroll', check) }
  }, [])
}
