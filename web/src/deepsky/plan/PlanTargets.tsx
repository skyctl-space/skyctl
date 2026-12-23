import { ToneIcon } from '../../components/ui'
import { t, tr } from '../../i18n'
import { serverTimes } from '../../timeofday'
import { reloadPlans, usePlans, type CheckIssue } from './api'
import './plan.css'

/** Shown wherever the plan is edited: another device or page changed the plan first, so the change was not saved (`If-Match`). The person reads the plan again; nothing is written over theirs. */
export function Conflict() {
  const p = usePlans()
  if (!p.conflict) return null
  return (
    <div className="needs plan-conflict" role="alert" data-testid="plan-conflict">
      <p>{t('plan.conflict')}</p>
      <div className="btnrow"><button type="button" data-testid="plan-reload" onClick={() => void reloadPlans()}>{t('plan.reload')}</button></div>
    </div>
  )
}

/** One check message in the box's words, in the language of the page (the server sends the key and the parameters). */
export const issueText = (i: CheckIssue): string => serverTimes(tr(i.key, i.params, i.text))
export function Issues({ issues, testid }: { issues: CheckIssue[]; testid: string }) {
  if (!issues.length) return null
  return (
    <ul className="plan-issues" data-testid={testid}>
      {issues.map((i, n) => <li key={`${i.key}-${n}`} data-blocking={i.blocking ? '' : undefined}><ToneIcon tone={i.blocking ? 'bad' : 'warn'} size={14} /><span>{issueText(i)}</span></li>)}
    </ul>
  )
}

/** Why the plan cannot be changed here now, or null. A recording does not stop edits: the plan is a document (only the sky's part of its check waits, and says so). A live run does not stop them either: the targets that have not begun are edited through the run (`api.ts`, `editLive`), and the ones it protects are locked one by one (`runLockedWhy`). */
export function lockWhy(phone: boolean, hasPlan: boolean): string | null {
  if (phone) return t('plan.why.phone_read_only')
  return hasPlan ? null : t('plan.why.no_plan')
}
