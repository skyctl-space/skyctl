import { ReactNode, useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'

/**
 * A small menu that opens under its button and is never cut by a scrolling row (it is laid on the page, not inside the row). Closes on a tap outside and on Escape,
 * and gives the focus back to the button. Used by the Plan list's rows and by the plan picker (the picker's pop-over holds forms, so its content is a function of `close`).
 */
export function Menu({ label, text, testid, className, width = 280, children }: { label: string; text: ReactNode; testid: string; className?: string; /** the widest the pop-over gets, in px: it opens under its button and is moved left only as far as it needs to stay on the screen */ width?: number; children: (close: () => void) => ReactNode }) {
  const [open, setOpen] = useState(false)
  const [at, setAt] = useState<{ left: number; top?: number; bottom?: number } | null>(null)
  const button = useRef<HTMLButtonElement>(null)
  const pop = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (!open) return
    const away = (e: Event) => { const n = e.target as Node; if (!pop.current?.contains(n) && !button.current?.contains(n)) setOpen(false) }
    const esc = (e: KeyboardEvent) => { if (e.key === 'Escape') { setOpen(false); button.current?.focus() } }
    document.addEventListener('pointerdown', away)
    document.addEventListener('keydown', esc)
    return () => { document.removeEventListener('pointerdown', away); document.removeEventListener('keydown', esc) }
  }, [open])
  const toggle = () => {
    if (!open && button.current) {
      const r = button.current.getBoundingClientRect()
      const left = Math.max(4, Math.min(r.left, window.innerWidth - Math.min(width, window.innerWidth - 8) - 4))
      // in the lower half of the screen the list opens upward, so it is never cut
      setAt(r.bottom > window.innerHeight / 2 ? { left, bottom: window.innerHeight - r.top + 2 } : { left, top: r.bottom + 2 })
    }
    setOpen(!open)
  }
  return (
    <>
      <button ref={button} type="button" className={className} aria-haspopup="menu" aria-expanded={open} aria-label={label} data-testid={testid} onClick={toggle}>{text}</button>
      {open && at && createPortal(
        <div ref={pop} className="plan-pop" role="menu" data-testid={`${testid}-pop`} style={{ left: at.left, top: at.top, bottom: at.bottom }} data-scrolls="">{children(() => { setOpen(false); button.current?.focus() })}</div>,
        button.current?.closest('.ds') ?? document.body,
      )}
    </>
  )
}
