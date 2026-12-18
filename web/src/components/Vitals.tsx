import { useEffect, useState } from 'react'
import { Status, StorageInfo } from '../api'
import { useHold } from '../hold'
import { t as tx } from '../i18n'
import { vitalsFor } from '../vitals'
import { ToneIcon } from './ui'
import type { TabId } from './StatusStrip'

/**
 * The vitals strip (ADR 0078, section 2): five cells along the bottom edge of the picture on every tab, on a phone and on a wide screen. It is not a widget:
 * it cannot be dragged or switched off, and it takes no height from the picture. A cell that is not well changes its mark, its border and its word; a tap
 * opens the tab that fixes it; a cell that does not apply stays in place, greyed, and a tap says why.
 */
export function Vitals({ status, storage, goto }: { status: Status; storage?: StorageInfo | null; goto: (t: TabId) => void }) {
  const hold = useHold(status)
  const cells = vitalsFor(status, storage, hold)
  const [why, setWhy] = useState<string | null>(null)
  useEffect(() => { if (!why) return; const h = window.setTimeout(() => setWhy(null), 5000); return () => window.clearTimeout(h) }, [why])
  const stop = (e: React.SyntheticEvent) => e.stopPropagation()
  return (
    <div className="vitals" data-testid="vitals" role="group" aria-label={tx('vitals.title')} onPointerDown={stop} onPointerUp={stop} onPointerMove={stop} onDoubleClick={stop} onWheel={stop}>
      {why && <div className="vitals-why" role="status">{why}</div>}
      {cells.map((v) => (
        <button key={v.id} type="button" data-vital={v.id} className={`vt ${v.tone}${v.why ? ' na' : ''}`} aria-disabled={v.why ? true : undefined}
          aria-label={tx('vitals.cell_aria', { label: v.label, value: v.value, why: v.why ?? '' })}
          onClick={() => (v.why ? setWhy(v.why) : goto(v.tab))}>
          <ToneIcon tone={v.tone} size={11} />
          <span className="vl">{v.label}</span>
          <b>{v.value}</b>
        </button>
      ))}
    </div>
  )
}
