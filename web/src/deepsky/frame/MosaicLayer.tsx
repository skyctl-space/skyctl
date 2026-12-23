import { useEffect, useRef, useState } from 'react'
import { t } from '../../i18n'
import { TargetDisc } from '../TargetDisc'
import type { Framed } from './draft'
import { project, type Laid, type SkyPoint } from './mosaicData'

/**
 * The mosaic on the sky of Frame (approved deep-sky/mosaic/01): the panels as the box lays them, numbered, joined by the order as a dashed path. Drag it to
 * move it, turn it by its knob, tap a panel to leave it out. A drawing of the draft: nothing is written and nothing moves.
 */
export function MosaicLayer({ laid, framed, centre, size, k, locked, number, chosen, onChoose, down, moved, up, onKey, onTurnKey, onToggle }: {
  laid: Laid; framed: Framed; centre: SkyPoint; size: { w: number; h: number }; k: number; locked: boolean; number: number
  chosen: string | null; onChoose: (cell: string | null) => void
  down: (kind: 'move' | 'turn') => (e: React.PointerEvent) => void; moved: (e: React.PointerEvent) => void; up: () => void
  onKey: (e: React.KeyboardEvent) => void; onTurnKey: (e: React.KeyboardEvent) => void; onToggle: (cell: string) => void
}) {
  const press = useRef<{ x: number; y: number; cell: string | null } | null>(null)
  const [hover, setHover] = useState(false)
  useEffect(() => { if (hover) setHover(false) }, [laid]) // eslint-disable-line react-hooks/exhaustive-deps
  const at = (p: SkyPoint): [number, number] => { const [e, n] = project(centre, p); return [size.w / 2 - e * k, size.h / 2 - n * k] }
  // what the last layout was laid for, moved and turned to the draft until the box answers for it
  const dx = -((framed.east - laid.at.east) / 60) * k, dy = -((framed.north - laid.at.north) / 60) * k
  const turn = framed.angle != null && laid.at.angle != null ? framed.angle - laid.at.angle : framed.angle != null ? framed.angle - laid.angle : 0
  const cx = size.w / 2 - (framed.east / 60) * k, cy = size.h / 2 - (framed.north / 60) * k
  const angle = framed.angle ?? laid.angle
  const off = new Set(framed.mosaic?.off ?? [])
  const cells = [...laid.layout.panels].sort((a, b) => a.seq - b.seq).map((p) => {
    const cell = `${p.col},${p.row}`
    return { cell, p, pts: p.corners.map(at), mid: at(p), off: off.has(cell) }
  })
  const path = cells.filter((c) => !c.off).map((c) => c.mid.join(',')).join(' ')
  const half = (laid.layout.covered.height_deg * k) / 2
  const tap = (cell: string) => ({
    onPointerDown: (e: React.PointerEvent) => { press.current = { x: e.clientX, y: e.clientY, cell }; down('move')(e) },
    onPointerUp: (e: React.PointerEvent) => {
      const s = press.current
      press.current = null
      if (s && s.cell === cell && Math.hypot(e.clientX - s.x, e.clientY - s.y) < 6) onChoose(chosen === cell ? null : cell)
    },
  })
  const info = cells.find((c) => c.cell === chosen)
  return (
    <>
      <svg className="frm-svg" viewBox={`0 0 ${size.w} ${size.h}`} onPointerMove={moved} onPointerUp={up} onPointerCancel={up} data-testid="frame-mosaic" data-panels={cells.length}>
        <g transform={`translate(${dx} ${dy}) rotate(${-turn} ${size.w / 2 - (laid.at.east / 60) * k} ${size.h / 2 - (laid.at.north / 60) * k})`} data-east={framed.east} data-north={framed.north} data-angle={framed.angle ?? ''} data-testid="frame-mosaic-group">
          {cells.map((c) => (
            <polygon key={c.cell} className="frm-panel" data-off={c.off ? '' : undefined} data-chosen={chosen === c.cell ? '' : undefined} points={c.pts.map((q) => q.join(',')).join(' ')}
              tabIndex={0} role="button" aria-label={t(c.off ? 'mosaic.panel_off_label' : 'mosaic.panel_label', { panel: `P${c.p.seq}` })} data-testid="frame-panel" data-panel={`P${c.p.seq}`}
              onKeyDown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); onChoose(chosen === c.cell ? null : c.cell) } else onKey(e) }} {...tap(c.cell)} />
          ))}
          {cells.filter((c) => !c.off).length > 1 && <polyline className="frm-path" points={path} />}
          {cells.map((c) => (
            <g key={c.cell} className="frm-pnum" data-off={c.off ? '' : undefined} transform={`translate(${c.mid[0]} ${c.mid[1]})`}>
              <rect x="-14" y="-10" width="28" height="20" rx="10" /><text textAnchor="middle" y="4">{`P${c.p.seq}`}</text>
            </g>
          ))}
        </g>
        <g transform={`translate(${cx} ${cy}) rotate(${-angle})`}>
          <path className="frm-cross" d="M-9 0H9M0 -9V9" />
          {!locked && <>
            <line className="frm-stem" x1="0" x2="0" y1={-half} y2={-half - 24} />
            <circle className="frm-knob" cx="0" cy={-half - 34} r="11" tabIndex={0} role="slider" aria-label={t('plan.card.angle')} aria-valuenow={angle} aria-valuemin={0} aria-valuemax={359} data-testid="frame-knob" onPointerDown={down('turn')} onKeyDown={onTurnKey} />
          </>}
        </g>
      </svg>
      {info && (
        <div className="frm-pop" role="dialog" aria-label={t('mosaic.panel', { panel: `P${info.p.seq}` })} data-testid="frame-panel-pop" style={{ left: Math.min(Math.max(8, info.mid[0] + dx - 125), Math.max(8, size.w - 258)), top: Math.min(Math.max(8, info.mid[1] + dy + 18), Math.max(8, size.h - 150)) }}>
          <p className="frm-pop-head"><TargetDisc n={number} hidden /><b>{t('mosaic.panel', { panel: `P${info.p.seq}` })}</b>{info.off && <span className="badge">{t('mosaic.left_out')}</span>}</p>
          <p className="hint-text">{t(info.off ? 'mosaic.pop_off' : 'mosaic.pop_on')}</p>
          <div className="btnrow">
            {!locked && <button type="button" data-testid="frame-panel-toggle" onClick={() => onToggle(info.cell)}>{t(info.off ? 'mosaic.take_again' : 'mosaic.leave_out')}</button>}
            <button type="button" data-testid="frame-panel-close" onClick={() => onChoose(null)}>{t('mosaic.close')}</button>
          </div>
        </div>
      )}
    </>
  )
}
