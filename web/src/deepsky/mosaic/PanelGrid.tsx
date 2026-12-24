import { t } from '../../i18n'
import type { MosaicDoc } from '../plan/api'
import { enabledPanels, labelOf, panelsOf } from './model'
import './mosaic.css'

/** Where the cells sit: as the panels do in the picture (row by row from the top, left to right). */
const spatial = (m: MosaicDoc) => [...(m.panels ?? [])].sort((a, b) => a.row - b.row || a.col - b.col)

/** The mosaic's panels as a small grid: the label, one word and a bar each. Left out is dashed and says so. */
export function PanelGrid({ m, text, share, now, selected, onPick }: {
  m: MosaicDoc; text?: (id: string) => string; share?: (id: string) => number; now?: string | null; selected?: string | null; onPick?: (id: string) => void
}) {
  const Cell = onPick ? 'button' : 'div'
  return (
    <div className="pgrid" data-testid="panel-grid" style={{ gridTemplateColumns: `repeat(${m.columns}, minmax(0, 1fr))` }}>
      {spatial(m).map((p) => {
        const off = p.enabled === false
        const s = share?.(p.id) ?? 0
        return (
          <Cell key={p.id || `${p.col},${p.row}`} type={onPick ? 'button' : undefined} className="pgrid-cell" data-testid="panel-cell" data-panel={labelOf(p)} data-off={off ? '' : undefined} data-now={now === p.id ? '' : undefined}
            aria-pressed={onPick ? selected === p.id : undefined} onClick={onPick ? () => onPick(p.id) : undefined}>
            <b>{labelOf(p)}</b>
            <span>{off ? t('mosaic.left_out') : text?.(p.id) ?? ''}</span>
            <i aria-hidden="true"><u style={{ width: `${Math.round(s * 100)}%` }} /></i>
          </Cell>
        )
      })}
    </div>
  )
}

/** The grid at the size of a letter, beside the words "P4 of 6": done, now, to come, left out. */
export function MiniGrid({ m, now, done }: { m: MosaicDoc; now?: string | null; done?: (id: string) => boolean }) {
  return (
    <span className="minigrid" aria-hidden="true" style={{ gridTemplateColumns: `repeat(${m.columns}, 7px)` }}>
      {spatial(m).map((p) => <i key={p.id || `${p.col},${p.row}`} data-state={p.enabled === false ? 'off' : p.id === now ? 'now' : done?.(p.id) ? 'done' : 'todo'} />)}
    </span>
  )
}

/** The panels as the person counts them: "6 panels", the enabled ones. */
export const countOf = (m: MosaicDoc) => enabledPanels(m).length
export { panelsOf }
