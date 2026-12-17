import { createContext, ReactNode, useContext, useEffect, useMemo, useRef, useState } from 'react'

/** The picture's slot beside the rail: where a card opens (it can then be dragged over the whole page, see PictureCard), and the one transparency every widget and card shares. */
export const StageCtx = createContext<{ el: HTMLElement | null; compact: boolean; opacity?: number }>({ el: null, compact: false })
export const useStage = () => useContext(StageCtx)

/** Below this height (a phone in portrait) the cards use their compact form. */
const COMPACT_BELOW = 360

/** The stage is the picture's own slot, with the controls shown or hidden: what floats over the picture keeps to it, so hiding the controls never puts a
 *  widget over the rail, the status line or the Show controls and Stop buttons. */
export function Stage({ children, opacity }: { children: ReactNode; /** one transparency for every widget and card on the stage (0.25 to 1) */ opacity?: number }) {
  const ref = useRef<HTMLDivElement>(null)
  const [state, setState] = useState<{ el: HTMLElement | null; compact: boolean }>({ el: null, compact: false })
  useEffect(() => {
    const el = ref.current
    if (!el) return
    const measure = () => setState((s) => { const compact = el.clientHeight < COMPACT_BELOW; return s.el === el && s.compact === compact ? s : { el, compact } })
    measure()
    const ro = new ResizeObserver(measure)
    ro.observe(el)
    return () => ro.disconnect()
  }, [])
  const ctx = useMemo(() => ({ ...state, opacity }), [state, opacity])
  return <div className="stage" ref={ref} style={opacity != null ? ({ '--hud-a': opacity } as React.CSSProperties) : undefined} data-compact={state.compact ? '1' : undefined}><StageCtx.Provider value={ctx}>{children}</StageCtx.Provider></div>
}
