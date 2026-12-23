/**
 * Review of a mosaic target (deep-sky/mosaic/04): each panel's best frame drawn where it sits (a quick look, never a stitched picture), the light kept per
 * panel, and the panel chosen for the rest of the page.
 */
import { t } from '../../i18n'
import { useCard } from '../../sky/skyCard'
import { useLayoutOf, project } from '../frame/mosaicData'
import { plannedOf } from '../frame/draft'
import { labelOf, mosaicOf, panelsOf } from '../mosaic/model'
import type { CheckTarget, MosaicDoc, PlanTargetDoc } from '../plan/api'
import { FilterMark } from '../monitor/Chips'
import { filterTone } from '../monitor/data'
import { activeBlocks } from '../capture/model'
import { bestOf, span, thumbUrl, totalOf, type NightFrame, type TargetProgress } from './data'

export function MosaicLayout({ target, frames, chosen, onChoose }: { target: PlanTargetDoc; frames: NightFrame[]; chosen: string | null; onChoose: (panel: string) => void }) {
  const m = mosaicOf(target)!
  const card = useCard(target.object.id)
  const o = card && card.s === 'ok' ? card.a.object : null
  const at = plannedOf(target)
  const laid = useLayoutOf(o && o.ra_hours != null && o.dec_deg != null && at.mosaic ? { ra_hours: o.ra_hours, dec_deg: o.dec_deg, angle: at.angle ?? m.sensor_angle_deg ?? null, east: at.east, north: at.north, mosaic: at.mosaic } : null)
  if (!laid || !o || o.ra_hours == null || o.dec_deg == null) return <div className="rv-mosaic" role="status"><span className="rv-nothumb">{t('sky.loading')}</span></div>
  const centre = { ra_hours: o.ra_hours, dec_deg: o.dec_deg }
  const xy = (p: { ra_hours: number; dec_deg: number }): [number, number] => { const [e, n] = project(centre, p); return [-e, -n] }
  const cells = panelsOf(m).map((q) => {
    const laidAt = laid.layout.panels.find((l) => l.col === q.col && l.row === q.row)
    return laidAt ? { q, pts: laidAt.corners.map(xy), mid: xy(laidAt) } : null
  }).filter((x) => !!x)
  const xs = cells.flatMap((c) => c.pts.map((p) => p[0])), ys = cells.flatMap((c) => c.pts.map((p) => p[1]))
  const pad = 0.04 * Math.max(...xs.map(Math.abs), 1)
  const [x0, x1, y0, y1] = [Math.min(...xs) - pad, Math.max(...xs) + pad, Math.min(...ys) - pad, Math.max(...ys) + pad]
  const unit = (x1 - x0) / 380
  return (
    <figure className="rv-mosaic" data-testid="ds-review-mosaic">
      <svg viewBox={`${x0} ${y0} ${x1 - x0} ${y1 - y0}`} role="group" aria-label={t('mosaic.layout')}>
        {cells.map(({ q, pts, mid }) => {
          const off = q.enabled === false
          const best = bestOf(frames.filter((f) => f.panel_id === q.id))
          return (
            <g key={q.id} className="rv-cell" data-testid="ds-review-panel" data-panel={labelOf(q)} data-empty={best ? undefined : ''} data-off={off ? '' : undefined} data-chosen={chosen === q.id ? '' : undefined}
              role="button" tabIndex={0} aria-pressed={chosen === q.id} aria-label={t('mosaic.panel', { panel: labelOf(q) })} onClick={() => onChoose(q.id)} onKeyDown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); onChoose(q.id) } }}>
              {best && <image href={thumbUrl(best, true)} x={mid[0] - laid.width / 2} y={mid[1] - laid.height / 2} width={laid.width} height={laid.height} preserveAspectRatio="none" transform={`rotate(${-laid.angle} ${mid[0]} ${mid[1]})`} />}
              <polygon points={pts.map((p) => p.join(',')).join(' ')} style={{ strokeWidth: (chosen === q.id ? 3 : 1.2) * unit }} />
              <g transform={`translate(${mid[0]} ${mid[1]}) scale(${unit})`}><rect x="-15" y="-10" width="30" height="20" rx="10" /><text textAnchor="middle" y="4">{labelOf(q)}</text></g>
            </g>
          )
        })}
      </svg>
      <figcaption className="lv-chip">{t('mosaic.not_stitched')}</figcaption>
    </figure>
  )
}

/** One row a panel: its light per filter against the goal (else the plan), and what is done, still to come tonight, or waits for the next night. */
export function PanelLight({ target, progress, frames, check, chosen, onChoose }: { target: PlanTargetDoc; progress: TargetProgress | undefined; frames: NightFrame[]; check: CheckTarget | null; chosen: string | null; onChoose: (panel: string) => void }) {
  const m = mosaicOf(target) as MosaicDoc
  const goals = target.goal_h ?? {}
  const filters = [...new Set(activeBlocks(target).map((b) => b.filter ?? ''))]
  const whole = (f: string) => (goals[f] ? goals[f] * 3600 : activeBlocks(target).filter((b) => (b.filter ?? '') === f).reduce((s, b) => s + b.count * b.exposure_s * (target.rounds ?? 1), 0))
  return (
    <ul className="rv-panels">
      {panelsOf(m).map((q) => {
        const p = progress?.panels?.find((x) => x.id === q.id)
        const kept = p?.kept_s ?? {}
        const mine = frames.filter((f) => f.panel_id === q.id && !f.left_out)
        const tonight = check?.panels?.some((x) => x.panel === q.id && x.status === 'imaged')
        const total = totalOf(kept)
        return (
          <li key={q.id}>
            <button type="button" className="rv-panel-row" data-testid="ds-review-panel-row" aria-pressed={chosen === q.id} onClick={() => onChoose(q.id)}>
              <b>{labelOf(q)}</b>
              {filters.map((f) => (
                <span className="rv-panel-f" key={f}>
                  {f ? <FilterMark name={f} /> : null}
                  <span className="rv-track" data-filter={filterTone(f) ?? undefined} aria-hidden="true"><i style={{ width: `${whole(f) > 0 ? Math.min(100, ((kept[f] ?? 0) / whole(f)) * 100) : 0}%` }} /></span>
                </span>
              ))}
              <span className="rv-n">{q.enabled === false ? t('mosaic.left_out') : total > 0 || mine.length ? span(total) : tonight ? t('mosaic.tonight') : t('mosaic.next_night')}</span>
            </button>
          </li>
        )
      })}
    </ul>
  )
}
