import { t } from '../../i18n'
import type { PanelCtx } from '../../shell/types'
import { usePlans, type PlanTargetDoc } from '../plan/api'
import { activeRun } from '../plan/run'
import { useProgress } from '../review/data'
import { TargetDisc } from '../TargetDisc'
import { mosaicOf, panelShare, runPlace } from './model'
import { PanelGrid } from './PanelGrid'

/** How much of each panel is done, from the light the box kept (`/api/plans/{id}/progress`). */
export function usePanelShares(c: PanelCtx, target: PlanTargetDoc | null) {
  const p = usePlans()
  const s = c.status
  const progress = useProgress(p.doc?.id ?? null, `${p.doc?.rev ?? 0}|${s?.filter_plan?.frames_done ?? 0}|${s?.plan_run?.state ?? ''}|${s?.plan_run?.target_id ?? ''}`)
  const mine = progress.find((x) => x.id === target?.id)?.panels
  const of = (id: string) => mine?.find((q) => q.id === id)
  return { share: (id: string) => (target ? panelShare(target, of(id)?.kept_s, of(id)?.done) : 0), kept: (id: string) => of(id)?.kept_s }
}

export const percent = (share: number) => t('mosaic.percent', { value: Math.round(share * 100) })

/** A target's grid with each panel's share of its light. */
export function TargetPanels({ c, target, now }: { c: PanelCtx; target: PlanTargetDoc; now?: string | null }) {
  const m = mosaicOf(target)
  const { share } = usePanelShares(c, target)
  return m ? <PanelGrid m={m} share={share} text={(id) => percent(share(id))} now={now} /> : null
}

/** The phone's Run: the grid of every mosaic of the night, to read only (deep-sky/mosaic/03). */
export function PanelsOnPhone({ c }: { c: PanelCtx }) {
  const p = usePlans()
  const run = activeRun(c.status)
  const place = run ? runPlace(run, p.doc) : null
  const mine = (p.doc?.form.targets ?? []).map((x, i) => ({ x, n: i + 1 })).filter((y) => mosaicOf(y.x))
  if (!mine.length) return null
  return (
    <div className="phone-panels" data-testid="phone-panels">
      {mine.map(({ x, n }) => (
        <section key={x.id} aria-label={x.object.name}>
          <p className="phone-panels-head"><TargetDisc n={n} /><b>{x.object.name}</b></p>
          <TargetPanels c={c} target={x} now={place?.target?.id === x.id ? place.panel?.id : null} />
        </section>
      ))}
      <p className="hint-text">{t('mosaic.phone_readonly')}</p>
    </div>
  )
}
