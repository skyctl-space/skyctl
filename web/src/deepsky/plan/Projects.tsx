import { useEffect, useState } from 'react'
import { ErrorLine } from '../../components/ui'
import { fmtNumber, t, tr } from '../../i18n'
import { TargetDisc } from '../TargetDisc'
import type { PanelCtx } from '../../shell/types'
import { editPlan, startPlans, usePlans, type PlanDoc } from './api'
import { shift, short, type MonthDoc } from './Month'
import './projects.css'

/**
 * `ds.projects` (docs/project/deep-sky/panels.md, Projects and scheduler): the plan's targets over the coming nights. What is built is what needs no store of its own:
 * for each target of the plan its goal (the integration its blocks ask for) and its three best nights among the next thirty (by the target's own limits, as the Month
 * view and the dry run judge them), and ONE suggestion, the night on which the plan's targets together have the most usable dark time. The scheduler only
 * suggests: *Use this night* writes the plan's night like any edit and nothing here starts a run or moves the mount (ADR 0070). Not built, said on screen: the
 * progress of a target across nights (the library does not record the target of a recording) and a goal kept apart from the plan.
 */
const WINDOW = 30
interface Night { date: string; lit: number; usable: number[]; total: number }
interface Rolling { tonight: string; nights: Night[]; targets: { id: string; name: string; number: number; best: string[] }[] }
type Read = { kind: 'loading' } | { kind: 'ok'; r: Rolling } | { kind: 'nosite' } | { kind: 'failed'; text: string }

async function month(plan: string, m: string | null): Promise<{ doc?: MonthDoc; site?: false; problem?: string }> {
  const q = new URLSearchParams({ plan })
  if (m) q.set('month', m)
  let r: Response
  try { r = await fetch(`/api/sky/month?${q}`) } catch { return { problem: t('plan.projects.failed') } }
  const j = (await r.json().catch(() => ({}))) as Record<string, unknown>
  if (r.ok && j.site === null) return { site: false }
  if (r.ok) return { doc: j as unknown as MonthDoc }
  return { problem: tr(typeof j.key === 'string' ? j.key : '', (j.params as Record<string, string> | undefined) ?? null, typeof j.error === 'string' ? j.error : t('plan.projects.failed')) }
}

/** The next thirty nights from two months of the box's answers: for each, the usable hours of every target, summed. */
export function rolling(a: MonthDoc, b: MonthDoc): Rolling {
  const nights: Night[] = []
  for (const d of [a, b]) {
    d.nights.forEach((n, i) => { if (n.date >= a.tonight) nights.push({ date: n.date, lit: n.moon_illuminated, usable: d.targets.map((x) => x.usable[i] ?? 0), total: d.targets.reduce((s, x) => s + (x.usable[i] ?? 0), 0) }) })
  }
  const win = nights.slice(0, WINDOW)
  const order = (idx: number[], pick: (i: number) => number) => idx.sort((x, y) => pick(y) - pick(x) || win[x].lit - win[y].lit || x - y)
  const targets = a.targets.map((x, k) => ({
    id: x.id, name: x.name, number: x.number,
    best: order(win.map((_, i) => i).filter((i) => win[i].usable[k] > 0), (i) => win[i].usable[k]).slice(0, 3).map((i) => win[i].date).sort(),
  }))
  return { tonight: a.tonight, nights: win, targets }
}

/** The night for the whole plan: the most usable time across the targets, the less lit Moon first on a tie, then the earlier. null when no night has any. */
export function suggestion(r: Rolling): Night | null {
  const idx = r.nights.map((_, i) => i).filter((i) => r.nights[i].total > 0)
  idx.sort((x, y) => r.nights[y].total - r.nights[x].total || r.nights[x].lit - r.nights[y].lit || x - y)
  return idx.length ? r.nights[idx[0]] : null
}

/** The integration the plan asks of a target: the frames of its enabled blocks, in rounds, at their exposures. */
export const goalSeconds = (x: PlanDoc['form']['targets'][number]): number => (x.blocks ?? []).filter((b) => b.enabled !== false).reduce((s, b) => s + b.count * b.exposure_s, 0) * (typeof x.rounds === 'number' ? x.rounds : 1)

function useRolling(plan: PlanDoc | null): [Read, () => void] {
  const [read, setRead] = useState<Read>({ kind: 'loading' })
  const [again, setAgain] = useState(0)
  const id = plan?.id ?? null, rev = plan?.rev ?? null
  useEffect(() => {
    if (!id) return
    let live = true
    setRead((r) => (r.kind === 'ok' ? r : { kind: 'loading' }))
    void (async () => {
      const a = await month(id, null)
      if (!live) return
      if (a.site === false) { setRead({ kind: 'nosite' }); return }
      if (!a.doc) { setRead({ kind: 'failed', text: a.problem ?? t('plan.projects.failed') }); return }
      const b = await month(id, shift(a.doc.month, 1))
      if (!live) return
      if (!b.doc) { setRead({ kind: 'failed', text: b.problem ?? t('plan.projects.failed') }); return }
      setRead({ kind: 'ok', r: rolling(a.doc, b.doc) })
    })()
    return () => { live = false }
  }, [id, rev, again])
  return [read, () => setAgain((n) => n + 1)]
}

const minutes = (s: number) => ({ hours: String(Math.floor(s / 3600)), minutes: String(Math.round((s % 3600) / 60)) })

export function Projects({ c }: { c: PanelCtx }) {
  void c
  const p = usePlans()
  useEffect(() => { startPlans() }, [])
  const [read, again] = useRolling(p.doc)
  const [err, setErr] = useState<string | null>(null)
  if (!p.doc) return <p className="hint-text" data-testid="pj-no-plan">{t('plan.projects.no_plan')}</p>
  const targets = p.doc.form.targets.filter((x) => x.enabled !== false)
  if (targets.length === 0) return <p className="hint-text" data-testid="pj-no-targets">{t('plan.projects.no_targets')}</p>
  const locked = !!p.running
  const note = <><p className="hint-text" data-testid="pj-only-suggests">{t('plan.projects.only_suggests')}</p><p className="hint-text" data-testid="pj-progress-later">{t('plan.projects.progress_later')}</p></>
  if (read.kind === 'loading') return <p className="hint-text" role="status" data-testid="pj-loading">{t('plan.projects.loading')}</p>
  if (read.kind === 'nosite') return <p className="hint-text" data-testid="pj-no-site">{t('plan.projects.no_site')}</p>
  if (read.kind === 'failed') return <div data-testid="pj-failed"><p className="hint-text" role="alert">{read.text}</p><div className="btnrow"><button type="button" data-testid="pj-again" onClick={again}>{t('plan.projects.again')}</button></div></div>
  const r = read.r
  const sug = suggestion(r)
  const chosen = p.doc.night ?? r.tonight
  const byId = new Map(r.targets.map((x) => [x.id, x]))
  const use = async (date: string) => {
    setErr(null)
    const e = await editPlan(() => undefined, { night: date })
    if (!e.ok) setErr(e.problem.text)
  }
  return (
    <div className="pj" data-testid="pj">
      {sug ? (
        <div className="pj-suggest" data-testid="pj-suggest" data-date={sug.date}>
          <p>{t('plan.projects.suggest', { date: short(sug.date), hours: fmtNumber(Math.round(sug.total * 10) / 10, { maximumFractionDigits: 1 }), percent: String(Math.round(sug.lit * 100)), days: String(WINDOW) })}</p>
          <div className="btnrow">
            <button type="button" data-testid="pj-use" disabled={locked || chosen === sug.date} aria-describedby={locked || chosen === sug.date ? 'pj-use-why' : undefined} onClick={() => void use(sug.date)}>{t('plan.projects.use')}</button>
          </div>
          {(locked || chosen === sug.date) && <p className="hint-text" id="pj-use-why" data-why="" data-testid="pj-use-why">{locked ? t('plan.why.running') : t('plan.projects.already')}</p>}
        </div>
      ) : (
        <p className="hint-text" data-testid="pj-none-up">{t('plan.projects.none_up', { days: String(WINDOW) })}</p>
      )}
      <ErrorLine error={err} />
      <ol className="pj-targets" data-testid="pj-targets">
        {targets.map((x) => {
          const n = p.doc!.form.targets.indexOf(x) + 1
          const w = byId.get(x.id)
          return (
            <li key={x.id} data-testid="pj-target">
              <TargetDisc n={n} /><span className="pj-name">{x.object.name}</span>
              <span className="pj-goal" data-testid="pj-goal">{t('plan.projects.goal', minutes(goalSeconds(x)))}</span>
              {w && (w.best.length === 0 ? <span className="pj-none">{t('plan.projects.best_none', { days: String(WINDOW) })}</span> : <span className="pj-dates">{w.best.map((d) => <time key={d} dateTime={d}>{short(d)}</time>)}</span>)}
            </li>
          )
        })}
      </ol>
      {note}
    </div>
  )
}
