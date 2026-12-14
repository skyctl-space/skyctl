import { api, Choice, Status } from '../api'
import { ErrorLine, Field, useAction } from './ui'
import { t } from '../i18n'

/** What the page says about each choice by its id (static keys, so the check finds them); an id the page does not know yet falls back to the camera's English. */
const TEXT: Record<string, { label: () => string; hint: () => string; path: string }> = {
  read_mode: { label: () => t('control.read_mode'), hint: () => t('choice.read_mode_hint'), path: '/camera/read-mode' },
}

/** The labelled selects a camera offers (today: the read mode of a QHY CMOS camera). The label is the page's own text (`control.<id>`), the options are the maker's own names.
 *  A camera with one option greys the select and says why; nothing changes while a recording runs (greyed, with the reason written under it). */
export function ChoiceControl({ status }: { status: Status | null }) {
  const { err, busy, run } = useAction()
  const choices = status?.camera?.choices ?? []
  if (choices.length === 0) return null
  const idle = status?.capture.state === 'idle'
  const set = (c: Choice, index: number) => run(() => api('PUT', TEXT[c.id]?.path ?? '/camera/read-mode', { index }))
  return (
    <div data-testid="choices">
      {choices.map((c) => {
        const single = c.options.length < 2
        const why = single ? t('choice.only_one_option') : !idle ? t('choice.not_while_recording') : null
        return (
          <div key={c.id}>
            <Field label={TEXT[c.id]?.label() ?? c.label}>
              {(id) => (
                <select id={id} value={c.value} disabled={!!why || busy} aria-describedby={why ? `why-choice-${c.id}` : undefined} onChange={(e) => set(c, parseInt(e.target.value, 10))}>
                  {c.options.map((o, i) => <option key={i} value={i}>{o}</option>)}
                </select>
              )}
            </Field>
            {why ? <div className="gate-why hint-text" id={`why-choice-${c.id}`} role="note">{why}</div> : <div className="hint-text">{TEXT[c.id]?.hint()}</div>}
          </div>
        )
      })}
      <ErrorLine error={err} />
    </div>
  )
}
