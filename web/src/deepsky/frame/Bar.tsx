import { useEffect } from 'react'
import { t } from '../../i18n'
import { setSelection, useSelection } from '../../shell/selection'
import { selectTarget, showPlans, usePlans } from '../plan/api'
import { PlanBar } from '../plan/PlanBar'
import { selectNode } from '../sequence/model'
import { TargetDisc } from '../TargetDisc'
import { plannedOf, useDraft, sameFraming } from './draft'
import '../target.css'
import './frame.css'

/** The toolbar of Frame: the plan, then the night's targets as chips (one is framed at a time), each saying its angle, "camera" (as the camera sits) or "draft". */
export function FrameBar() {
  const p = usePlans()
  const [selected] = useSelection('frame')
  const draft = useDraft()
  useEffect(() => { showPlans() }, [])
  const targets = p.doc?.form.targets ?? []
  const framed = targets.filter((x) => x.framing?.angle_deg != null || x.framing?.offset_east_arcmin || x.framing?.offset_north_arcmin).length
  return (
    <>
      <PlanBar plain />
      <span className="frm-chips" role="group" aria-label={t('frame.targets')}>
        {targets.map((x, i) => {
          const d = draft && draft.id === x.object.id && !sameFraming(draft, plannedOf(x))
          const mz = draft && draft.id === x.object.id ? draft.mosaic : plannedOf(x).mosaic
          const a = x.framing?.angle_deg
          return (
            <button key={x.id} type="button" className="frm-target" aria-pressed={selected === x.object.id} data-testid="frame-target" onClick={() => { setSelection('frame', x.object.id); selectTarget(x.id); selectNode(x.id) }}>
              <TargetDisc n={i + 1} hidden /><span>{x.object.name}</span><small>{d ? t('frame.draft_word') : mz ? t('mosaic.chip_grid', { columns: String(mz.columns), rows: String(mz.rows) }) : a != null ? `${a}\u00b0` : t('frame.camera_word')}</small>
            </button>
          )
        })}
      </span>
      {targets.length > 0 && <span className="frm-count" data-testid="frame-count">{t('frame.count', { framed: String(framed), total: String(targets.length) })}</span>}
    </>
  )
}
