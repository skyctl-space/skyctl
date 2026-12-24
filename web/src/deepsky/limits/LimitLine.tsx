import { t } from '../../i18n'
import { clock } from '../../sky/skyCard'
import { checkTarget, type CheckDoc, type PlanTargetDoc } from '../plan/api'
import { useSite } from './site'
import { altAz, stretchName, useHorizon, wayWord, altAt } from './horizon'
import './limits.css'

/** Why the horizon ends a target early tonight, with the stretch's name; null when it does not. */
export function useHorizonEnd(check: CheckDoc | null, target: PlanTargetDoc | null): { time: number; name: string; way: string; alt: number } | null {
  const { points } = useHorizon()
  const site = useSite()
  const info = target ? checkTarget(check, target.id) : null
  const { ra_deg: ra, dec_deg: dec } = target?.object ?? {}
  if (!info?.end || info.reason !== 'horizon' || !site || typeof ra !== 'number' || typeof dec !== 'number') return null
  const at = altAz(ra / 15, dec, site.latitude, site.longitude, info.end.t + 60)
  return { time: info.end.t, name: stretchName(points, at.az) ?? t('limits.horizon_word'), way: wayWord(at.az), alt: Math.round(altAt(points, at.az) ?? 0) }
}

/** What stands where a target is now, while the run waits for it to clear the horizon. */
export function useBehindNow(target: PlanTargetDoc | null, nowMs?: number): string | null {
  const { points } = useHorizon()
  const site = useSite()
  const { ra_deg: ra, dec_deg: dec } = target?.object ?? {}
  if (!site || typeof ra !== 'number' || typeof dec !== 'number') return null
  return stretchName(points, altAz(ra / 15, dec, site.latitude, site.longitude, (nowMs ?? Date.now()) / 1000).az)
}

export function LimitLine({ check, target, testid }: { check: CheckDoc | null; target: PlanTargetDoc; testid: string }) {
  const end = useHorizonEnd(check, target)
  if (!end) return null
  return <p className="limit-line" data-testid={testid}>{t('limits.ends_behind', { stretch: end.name, time: clock(end.time), way: end.way, alt: String(end.alt) })}</p>
}
