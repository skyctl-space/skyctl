import { useEffect, useState, type ReactNode } from 'react'
import { t } from '../../i18n'
import { serverTime } from '../../timeofday'
import { MiniGrid, PanelGrid } from '../mosaic/PanelGrid'
import { labelOf, mosaicOf, panelSpan, panelsOf } from '../mosaic/model'
import { usePanelShares } from '../mosaic/PanelsCard'
import { Menu } from '../plan/Menu'
import type { CheckTarget, MosaicDoc, PlanTargetDoc } from '../plan/api'
import type { PanelCtx } from '../../shell/types'
import { Sel } from './fields'

/**
 * The Inspector's Panels of a mosaic target (deep-sky/mosaic/02): where each panel falls in the night, the visit order and the goal per panel. The framing
 * (columns, rows, overlap, angle) is changed in Frame only.
 */
export function PanelsBlock({ c, target, check, off, edit, goal }: { c: PanelCtx; target: PlanTargetDoc; check: CheckTarget | null; off: boolean; edit: (m: (x: PlanTargetDoc) => void) => void; goal: ReactNode }) {
  const m = mosaicOf(target)
  const [sel, setSel] = useState<string | null>(null)
  useEffect(() => setSel(null), [target.id])
  const { share } = usePanelShares(c, target)
  if (!m) return null
  const all = panelsOf(m)
  const chosen = all.find((q) => q.id === sel) ?? all.find((q) => q.enabled !== false) ?? all[0]
  const when = (id: string) => { const s = panelSpan(check, id); return s ? serverTime(s.start.t_local) : check ? t('mosaic.next_night') : '' }
  const span = chosen ? panelSpan(check, chosen.id) : null
  const left = all.filter((q) => q.enabled !== false && !panelSpan(check, q.id)?.done).map(labelOf)
  const change = (f: (x: MosaicDoc) => void) => edit((x) => { const mz = x.framing?.mosaic; if (mz) f(mz) })
  const take = (patch: { enabled?: boolean; again?: boolean }) => change((mz) => { const q = mz.panels?.find((z) => z.id === chosen.id); if (q) Object.assign(q, patch) })
  return (
    <div className="insp-panels" data-testid="insp-panels">
      <div className="insp-panels-head"><b><MiniGrid m={m} now={chosen?.id} /> {t('mosaic.panels')}</b>
        {chosen && (
          <Menu label={t('mosaic.panel_menu', { panel: labelOf(chosen) })} text={'\u22ef'} testid="insp-panel-menu" width={220}>{(close) => (
            <div className="plan-actions-list">
              <button type="button" role="menuitem" data-testid="insp-panel-toggle" disabled={off} onClick={() => { close(); take({ enabled: chosen.enabled === false }) }}>{t(chosen.enabled === false ? 'mosaic.take_again_panel' : 'mosaic.leave_out_panel', { panel: labelOf(chosen) })}</button>
              {chosen.again !== true && <button type="button" role="menuitem" data-testid="insp-panel-again" disabled={off} onClick={() => { close(); take({ again: true }) }}>{t('mosaic.take_again_done', { panel: labelOf(chosen) })}</button>}
            </div>
          )}</Menu>
        )}
      </div>
      <PanelGrid m={m} share={share} text={when} selected={chosen?.id} onPick={setSel} />
      <div className="insp-grid">
        <Sel id="visit" label={t('mosaic.visit')} value={m.visit ?? 'panel_after_panel'} disabled={off} options={[{ value: 'panel_after_panel', label: t('mosaic.visit_panel') }, { value: 'round_each', label: t('mosaic.visit_round') }]} onChange={(v) => change((mz) => { mz.visit = v })} />
        {goal}
      </div>
      {chosen && check && (
        <p className="hint-text" data-testid="insp-panel-note">
          {chosen.enabled === false ? t('mosaic.note_off', { panel: labelOf(chosen) })
            : span ? t('mosaic.note_span', { panel: labelOf(chosen), start: serverTime(span.start.t_local), end: serverTime(span.end.t_local) })
              : t('mosaic.note_next', { panel: labelOf(chosen) })}
          {left.length > 0 && <> {t('mosaic.note_rest', { panels: left.join(', ') })}</>} {t('mosaic.note_frame')}
        </p>
      )}
    </div>
  )
}
