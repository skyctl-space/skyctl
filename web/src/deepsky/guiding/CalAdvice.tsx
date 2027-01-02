// PHD2's advice about the star guider's calibration (docs/project/phd2-parity-plan-2027-01-01.md, stage 3; approved mockup M2,
// docs/project/mockups-phd2-parity-2027-01-01/02-calibration-alerts). Advice, never a refusal: guiding works. A triangle and a word with the colour.
import { useState } from 'react'
import { api, type Status } from '../../api'
import { ErrorLine, ToneIcon, useAction } from '../../components/ui'
import { t } from '../../i18n'
import { goTo } from '../../shell/route'
import { setSelection } from '../../shell/selection'

export type CalAlertStatus = { code: 'steps' | 'square' | 'ratio' | 'changed' | 'high'; params: Record<string, string>; details: string }

const CODES = ['steps', 'square', 'ratio', 'changed', 'high'] as const
type Code = (typeof CODES)[number]

/** The one short line, from the code and its numbers (one key each, the word order differs between languages). */
export function adviceLine(a: CalAlertStatus): string {
  switch (a.code as Code) {
    case 'steps': return t('deepsky.caladv.line_steps', a.params)
    case 'square': return t('deepsky.caladv.line_square', a.params)
    case 'ratio': return t('deepsky.caladv.line_ratio', a.params)
    case 'changed': return t('deepsky.caladv.line_changed', a.params)
    default: return t('deepsky.caladv.line_high', a.params)
  }
}
const mean = (a: CalAlertStatus) => {
  switch (a.code as Code) {
    case 'steps': return t('deepsky.caladv.mean_steps', a.params)
    case 'square': return t('deepsky.caladv.mean_square', a.params)
    case 'ratio': return t('deepsky.caladv.mean_ratio', a.params)
    case 'changed': return t('deepsky.caladv.mean_changed', a.params)
    default: return t('deepsky.caladv.mean_high', a.params)
  }
}
const todo = (a: CalAlertStatus) => {
  switch (a.code as Code) {
    case 'steps': return t('deepsky.caladv.todo_steps', a.params)
    case 'square': return t('deepsky.caladv.todo_square', a.params)
    case 'ratio': return t('deepsky.caladv.todo_ratio', a.params)
    case 'changed': return t('deepsky.caladv.todo_changed', a.params)
    default: return t('deepsky.caladv.todo_high', a.params)
  }
}

/** The advice the calibration in use carries, if any. */
export const calAdvice = (status: Status): CalAlertStatus | null => (status.guide?.calibration?.alert as CalAlertStatus | null | undefined) ?? null

/** Monitor > Guiding card: the line and a way to the guide camera's Inspector, where the advice is in full. */
export function CalAdviceLine({ a }: { a: CalAlertStatus }) {
  const open = () => { setSelection('equipment', 'guide_camera'); goTo('#/equipment') }
  return (
    <div className="cal-advice-line" data-testid="ds-guide-advice" data-code={a.code}>
      <p className="cal-advice-title"><ToneIcon tone="warn" size={14} /><span>{adviceLine(a)}.</span> <button type="button" className="linklike" data-testid="ds-guide-advice-open" onClick={open}>{t('deepsky.caladv.what_to_do')}</button></p>
      <p className="hint-text">{t('deepsky.caladv.note')}</p>
    </div>
  )
}

const keptKey = (at: number | null | undefined, code: string) => `skyctl.calAdviceKept.${at ?? 0}.${code}`

/** Equipment > guide camera Inspector: the advice box (the short line as its title, what it means, what to do, Calibrate again, Keep it). */
export function CalAdviceBox({ status, a, calWhy }: { status: Status; a: CalAlertStatus; calWhy: string | null }) {
  const at = status.guide?.calibration?.at_unix
  const [kept, setKept] = useState(() => { try { return localStorage.getItem(keptKey(at, a.code)) === '1' } catch { return false } })
  const act = useAction()
  if (kept) return null
  const keep = () => { try { localStorage.setItem(keptKey(at, a.code), '1') } catch { /* private mode: kept for this visit */ } setKept(true) }
  return (
    <div className="cal-advice-box" role="note" data-testid="eq-guide-advice" data-code={a.code}>
      <h4><ToneIcon tone="warn" size={14} /> {adviceLine(a)}</h4>
      <p>{mean(a)}</p>
      <p><b>{t('deepsky.caladv.what_to_do_label')}</b> {todo(a)}</p>
      <div className="btnrow">
        <button type="button" data-testid="eq-guide-advice-calibrate" disabled={!!calWhy || act.busy} aria-describedby={calWhy ? 'eq-guide-advice-why' : undefined} onClick={() => void act.run(() => api('POST', '/guide/calibrate', {}))}>{t('deepsky.guiding.calibrate_again')}</button>
        <button type="button" className="quiet" data-testid="eq-guide-advice-keep" onClick={keep}>{t('deepsky.caladv.keep')}</button>
      </div>
      {calWhy && <p className="gate-why hint-text" id="eq-guide-advice-why" data-why="">{calWhy}</p>}
      <p className="hint-text">{t('deepsky.caladv.note_phd2')}</p>
      <ErrorLine error={act.err} />
    </div>
  )
}
