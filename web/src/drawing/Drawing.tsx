// A telescope drawing as SVG elements React creates from the shapes of `layout` (ADR 0091, ADR 0070 T2): no markup from anywhere, no
// colour in the drawing's data: every class comes from a fixed list, every colour from drawing.css.
import { useId, useMemo } from 'react'
import { layout, Mode, Shape } from './layout'
import type { Devices, Spec } from './schema'
import './drawing.css'

export interface DrawingProps {
  spec: Spec
  /** `picture` (colours and shading) needs a `skyctl.drawing/2` spec; anything else is the line drawing */
  mode?: Mode
  devices?: Devices
  /** the device whose shapes are outlined in the accent */
  selected?: string
  /** what a screen reader hears; without it the drawing is decoration */
  label?: string
  className?: string
}

export function Drawing({ spec, mode = 'line', devices, selected, label, className = '' }: DrawingProps) {
  const uid = useId().replace(/[^A-Za-z0-9_-]/g, '')
  const { shapes, box } = useMemo(() => layout(spec, { mode, devices }), [spec, mode, devices?.rotator, devices?.filterWheel, devices?.focuser])
  const [x, y, w, h] = box
  const pad = Math.max(w, h) * 0.015
  const down = `${uid}-d`, across = `${uid}-a`
  const shading = shapes.some((s) => s.k === 'rect' && s.shade)
  const shape = (s: Shape, i: number) => {
    const cls = selected && s.part === selected && /dwg-(l|edge|edged|leg)\b/.test(s.cls) ? `${s.cls} dwg-sel` : s.cls
    if (s.k === 'rect') return <rect key={i} data-part={s.part} className={cls} x={s.x} y={s.y} width={s.w} height={s.h} rx={s.rx} fill={s.shade ? `url(#${s.shade === 'down' ? down : across})` : undefined} />
    if (s.k === 'line') return <line key={i} data-part={s.part} className={cls} x1={s.x1} y1={s.y1} x2={s.x2} y2={s.y2} />
    if (s.k === 'circle') return <circle key={i} data-part={s.part} className={cls} cx={s.cx} cy={s.cy} r={s.r} />
    return <path key={i} data-part={s.part} className={cls} d={`M${s.points.map(([a, b]) => `${a} ${b}`).join(' L')}${s.close ? ' Z' : ''}`} />
  }
  const gradient = (id: string, x2: number, y2: number) => (
    <linearGradient id={id} x1="0" y1="0" x2={x2} y2={y2}>
      <stop offset="0" className="dwg-dark" stopOpacity=".45" />
      <stop offset=".24" className="dwg-light" stopOpacity=".22" />
      <stop offset=".4" className="dwg-light" stopOpacity=".05" />
      <stop offset=".7" className="dwg-dark" stopOpacity=".12" />
      <stop offset="1" className="dwg-dark" stopOpacity=".55" />
    </linearGradient>
  )
  return (
    <svg className={`dwg ${className}`} viewBox={`${x - pad} ${y - pad} ${w + 2 * pad} ${h + 2 * pad}`} preserveAspectRatio="xMidYMid meet"
      role={label ? 'img' : undefined} aria-label={label} aria-hidden={label ? undefined : true} focusable="false">
      {shading && <defs>{gradient(down, 0, 1)}{gradient(across, 1, 0)}</defs>}
      {shapes.map(shape)}
    </svg>
  )
}
