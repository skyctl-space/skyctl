import { useEffect, useState } from 'react'
import { ErrorLine } from '../../components/ui'
import { setColumn } from '../../shell/column'
import { fmtDate, fmtNumber, t, tr } from '../../i18n'
import { editPlan, showPlans, usePlans } from './api'
import { Menu } from './Menu'
import './month.css'

/**
 * Plan's toolbar, *Tonight* and *Month* (docs/project/deep-sky/plan-workspace.md): the night the plan is for is chosen here. *Tonight* puts the plan back on the next
 * night that has not ended (`night: null`); *Month* opens a calendar of nights: the Moon's light and the dark time of each (`GET /api/sky/month`, the sky's own
 * maths) and, for the plan's targets, the three best nights of each, by the plan's own limits (its minimum altitude and Moon distance, the ones the dry run
 * uses). Tapping a night makes it the plan's night, a plan edit like any other (refused with its reason while a run holds the plan). Nothing here moves a device.
 */
export interface Night { date: string; dark_s: number; moon_up_dark_s: number; moon_illuminated: number }
export interface MonthTarget { id: string; name: string; number: number; min_alt_deg: number; hours: number[]; usable: number[]; best: string[] }
export interface MonthDoc { month: string; tonight: string; nights: Night[]; targets: MonthTarget[] }
type Read = { kind: 'loading' } | { kind: 'ok'; doc: MonthDoc } | { kind: 'nosite' } | { kind: 'failed'; text: string }

export const shift = (m: string, by: number) => { const y = Number(m.slice(0, 4)), n = Number(m.slice(5, 7)) - 1 + by; const yy = y + Math.floor(n / 12); return `${String(yy).padStart(4, '0')}-${String(((n % 12) + 12) % 12 + 1).padStart(2, '0')}` }
export const dateOf = (iso: string) => new Date(Date.UTC(Number(iso.slice(0, 4)), Number(iso.slice(5, 7)) - 1, Number(iso.slice(8, 10))))
export const short = (iso: string) => fmtDate(dateOf(iso), { month: 'short', day: 'numeric', timeZone: 'UTC' })
const hoursText = (s: number) => fmtNumber(Math.round(s / 360) / 10, { maximumFractionDigits: 1 })

function useMonth(month: string | null, plan: string | null, rev: number | null): [Read, () => void] {
  const [read, setRead] = useState<Read>({ kind: 'loading' })
  const [again, setAgain] = useState(0)
  useEffect(() => {
    let live = true
    setRead((r) => (r.kind === 'ok' ? r : { kind: 'loading' }))
    void (async () => {
      const q = new URLSearchParams()
      if (month) q.set('month', month)
      if (plan) q.set('plan', plan)
      let r: Response
      try { r = await fetch(`/api/sky/month?${q}`) } catch { if (live) setRead({ kind: 'failed', text: t('plan.month.failed') }); return }
      const j = (await r.json().catch(() => ({}))) as Record<string, unknown>
      if (!live) return
      if (r.ok && j.site === null) setRead({ kind: 'nosite' })
      else if (r.ok) setRead({ kind: 'ok', doc: j as unknown as MonthDoc })
      else setRead({ kind: 'failed', text: tr(typeof j.key === 'string' ? j.key : '', (j.params as Record<string, string> | undefined) ?? null, typeof j.error === 'string' ? j.error : t('plan.month.failed')) })
    })()
    return () => { live = false }
  }, [month, plan, rev, again])
  return [read, () => setAgain((n) => n + 1)]
}

/** The calendar and the best nights, for the month `month` (null: the month of tonight). */
export function MonthBody({ close }: { close: () => void }) {
  const p = usePlans()
  const [month, setMonth] = useState<string | null>(null)
  const [err, setErr] = useState<string | null>(null)
  const [read, again] = useMonth(month, p.doc?.id ?? null, p.doc?.rev ?? null)
  const locked = !!p.running
  const doc = read.kind === 'ok' ? read.doc : null
  const shown = month ?? doc?.month ?? null
  const choose = async (date: string) => {
    setErr(null)
    const r = await editPlan(() => undefined, { night: date })
    if (!r.ok) { setErr(r.problem.text); return }
    close()
  }
  const why = !p.doc ? t('plan.month.no_plan') : locked ? t('plan.why.running') : null
  const best = new Map<string, number>()
  for (const x of doc?.targets ?? []) for (const d of x.best) best.set(d, (best.get(d) ?? 0) + 1)
  const first = doc ? (dateOf(`${doc.month}-01`).getUTCDay() + 6) % 7 : 0
  const chosen = p.doc?.night ?? doc?.tonight ?? null
  return (
    <div className="mo" data-testid="mo" data-month={doc?.month}>
      <div className="mo-head">
        <button type="button" data-testid="mo-prev" aria-label={t('plan.month.prev')} disabled={!shown} onClick={() => shown && setMonth(shift(shown, -1))}>{'\u2039'}</button>
        <h3 data-testid="mo-title">{doc ? fmtDate(dateOf(`${doc.month}-01`), { month: 'long', year: 'numeric', timeZone: 'UTC' }) : '\u00a0'}</h3>
        <button type="button" data-testid="mo-next" aria-label={t('plan.month.next')} disabled={!shown} onClick={() => shown && setMonth(shift(shown, 1))}>{'\u203a'}</button>
      </div>
      {read.kind === 'loading' && <p className="hint-text" role="status" data-testid="mo-loading">{t('plan.month.loading')}</p>}
      {read.kind === 'nosite' && <p className="hint-text" data-testid="mo-no-site">{t('plan.month.no_site')}</p>}
      {read.kind === 'failed' && (
        <>
          <p className="hint-text" role="alert" data-testid="mo-failed">{read.text}</p>
          <div className="btnrow"><button type="button" data-testid="mo-again" onClick={again}>{t('plan.month.again')}</button></div>
        </>
      )}
      {doc && (
        <>
          <div className="mo-grid" role="grid" aria-label={t('plan.month.label')}>
            {Array.from({ length: 7 }, (_, i) => <span key={i} className="mo-dow" role="columnheader">{fmtDate(new Date(Date.UTC(2024, 0, 1 + i)), { weekday: 'narrow', timeZone: 'UTC' })}</span>)}
            {Array.from({ length: first }, (_, i) => <span key={`b${i}`} />)}
            {doc.nights.map((n) => {
              const count = best.get(n.date) ?? 0
              const past = n.date < doc.tonight
              const label = `${short(n.date)}: ${count > 0 ? t('plan.month.cell_best', { hours: hoursText(n.dark_s), percent: String(Math.round(n.moon_illuminated * 100)), count }) : t('plan.month.cell', { hours: hoursText(n.dark_s), percent: String(Math.round(n.moon_illuminated * 100)) })}`
              return (
                <button key={n.date} type="button" role="gridcell" className="mo-day" data-testid="mo-day" data-date={n.date} data-best={count || undefined} data-tonight={n.date === doc.tonight ? '' : undefined}
                  aria-label={label} aria-pressed={n.date === chosen} title={why ?? (past ? t('plan.month.past') : label)} disabled={!!why || past} onClick={() => void choose(n.date)}>
                  <span className="mo-n">{Number(n.date.slice(8))}</span>
                  <span className="mo-lit" aria-hidden="true"><i style={{ width: `${Math.round(n.moon_illuminated * 100)}%` }} /></span>
                  <span className="mo-dots" aria-hidden="true">{'\u2022'.repeat(Math.min(count, 3))}</span>
                </button>
              )
            })}
          </div>
          <p className="hint-text mo-legend" data-testid="mo-legend">{t('plan.month.legend')}</p>
          {why && <p className="hint-text" data-why="" data-testid="mo-why">{why}</p>}
          <ErrorLine error={err} />
          <h4 className="mo-sub">{t('plan.month.best_head')}</h4>
          {!p.doc && <p className="hint-text" data-testid="mo-no-plan">{t('plan.month.no_plan')}</p>}
          {p.doc && doc.targets.length === 0 && <p className="hint-text" data-testid="mo-no-targets">{t('plan.month.no_targets')}</p>}
          <ul className="mo-targets" data-testid="mo-targets">
            {doc.targets.map((x) => (
              <li key={x.id} data-testid="mo-target">
                <span className="plan-num">{x.number}</span><span className="mo-name">{x.name}</span>
                {x.best.length === 0 ? <span className="mo-none">{t('plan.month.best_none')}</span> : <span className="mo-dates">{x.best.map((d) => <time key={d} dateTime={d}>{short(d)}</time>)}</span>}
              </li>
            ))}
          </ul>
        </>
      )}
    </div>
  )
}

/** Opens the Projects panel where the layout has it (it is a strip in the right column by default): the panel's own collapse button is pressed, so the layout keeps its way of remembering it. */
async function showProjects(): Promise<boolean> {
  let panel = document.querySelector('[data-panel="ds.projects"]')
  // the column may be hidden by the width rule (ADR 0084): the button opens it, and the panel is looked for again once it is drawn
  if (!panel) { setColumn('plan', 'open'); await new Promise((r) => setTimeout(r, 60)); panel = document.querySelector('[data-panel="ds.projects"]') }
  if (!panel) return false
  const b = panel.querySelector<HTMLButtonElement>('button.pf-collapse')
  if (b?.getAttribute('aria-expanded') === 'false') b.click()
  panel.scrollIntoView({ block: 'nearest' })
  return true
}

/** The toolbar's items after the chips: *Tonight*, *Month* and *Projects*. */
export function PlanViews() {
  const [hidden, setHidden] = useState(false)
  const p = usePlans()
  useEffect(() => { showPlans() }, [])
  const locked = !!p.running
  const why = !p.doc ? t('plan.month.no_plan') : locked ? t('plan.why.running') : undefined
  const tonight = !!p.doc && !p.doc.night
  return (
    <>
      <button type="button" className="mo-tonight" data-testid="tool-tonight" aria-pressed={tonight} disabled={!p.doc || locked || tonight} title={tonight ? undefined : why}
        onClick={() => void editPlan(() => undefined, { night: null })}>{t('deepsky.tool_tonight')}</button>
      <Menu label={t('plan.month.open')} testid="tool-month" className="mo-open" text={t('deepsky.tool_month')}>{(close) => <MonthBody close={close} />}</Menu>
      <button type="button" className="mo-projects" data-testid="tool-projects" onClick={() => void showProjects().then((ok) => setHidden(!ok))}>{t('deepsky.tool_projects')}</button>
      {hidden && <span className="hint-text" role="status" data-testid="tool-projects-hidden">{t('plan.projects.hidden')}</span>}
    </>
  )
}
