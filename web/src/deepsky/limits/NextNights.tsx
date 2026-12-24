import { useEffect, useState } from 'react'
import { t } from '../../i18n'
import { formatTime } from '../../timeofday'
import { targetColour } from '../TargetDisc'
import type { PlanDoc } from '../plan/api'
import './limits.css'

interface Month { tonight: string; month: string; nights: { date: string }[]; targets: { id: string; usable: number[] }[] }
export interface NightHours { date: string; hours: number }

const next = (month: string) => { const [y, m] = month.split('-').map(Number); return m === 12 ? `${y + 1}-01` : `${y}-${String(m + 1).padStart(2, '0')}` }
/** Enough hours to be worth a night. */
export const WORTH_H = 2

/** The usable hours of one target (dark, up, Moon rule, horizon) on the coming nights, from tonight: the box's month answer, this month and the next. */
export function useNextNights(plan: PlanDoc | null, target: string | null): NightHours[] {
  const [out, setOut] = useState<NightHours[]>([])
  const key = plan && target ? `${plan.id}|${plan.rev}|${target}` : ''
  useEffect(() => {
    if (!plan || !target) { setOut([]); return }
    let live = true
    void (async () => {
      const read = async (month?: string): Promise<Month | null> => {
        const r = await fetch(`/api/sky/month?plan=${encodeURIComponent(plan.id)}${month ? `&month=${month}` : ''}`).catch(() => null)
        return r?.ok ? (r.json() as Promise<Month>) : null
      }
      const of = (m: Month) => { const row = m.targets.find((x) => x.id === target); return row ? m.nights.map((n, i) => ({ date: n.date, hours: row.usable[i] ?? 0 })) : [] }
      const first = await read()
      if (!first?.month || !live) return
      let all = of(first).filter((n) => n.date >= first.tonight)
      if (all.length < 7 || !all.some((n) => n.hours >= WORTH_H)) {
        const more = await read(next(first.month))
        if (more?.month) all = [...all, ...of(more)]
      }
      if (live) setOut(all)
    })()
    return () => { live = false }
  }, [key]) // eslint-disable-line react-hooks/exhaustive-deps
  return out
}

export const day = (date: string) => formatTime(new Date(`${date}T12:00:00Z`), { weekday: 'short', day: 'numeric', timeZone: 'UTC' })
export const fullDay = (date: string) => formatTime(new Date(`${date}T12:00:00Z`), { weekday: 'short', day: 'numeric', month: 'short', timeZone: 'UTC' })
export const firstWorth = (n: NightHours[]) => n.find((x) => x.hours >= WORTH_H) ?? n.find((x) => x.hours > 0) ?? null

export function NextNights({ plan, target }: { plan: PlanDoc; target: string }) {
  const nights = useNextNights(plan, target).slice(0, 7)
  const number = plan.form.targets.findIndex((x) => x.id === target) + 1
  if (nights.length === 0) return null
  const most = Math.max(1, ...nights.map((n) => n.hours))
  return (
    <>
      <p className="hint-text">{t('limits.next_nights')}</p>
      <div className="nights" data-testid="insp-nights" data-colour={targetColour(number)}>
        {nights.map((n) => (
          <div key={n.date}>
            <span>{n.hours > 0 ? t('limits.hours_short', { h: String(Math.round(n.hours * 10) / 10) }) : ''}</span>
            <b data-none={n.hours > 0 ? undefined : ''} style={{ height: n.hours > 0 ? Math.max(4, (n.hours / most) * 36) : 2 }} />
            <span>{day(n.date)}</span>
          </div>
        ))}
      </div>
    </>
  )
}
