import { useId, useState } from 'react'
import { t } from '../i18n'

/** The shortest password the box accepts (the server refuses less and the 20 most common ones). */
export const MIN_PASSWORD = 8

/** A password field with a Show / Hide toggle and no second field: a visible password beats a typo-checked hidden one on a phone. */
export function PasswordField({ label, value, onChange, autoComplete, invalid, describedBy, disabled, strength }: { label: string; value: string; onChange: (v: string) => void; autoComplete: 'current-password' | 'new-password'; invalid?: boolean; describedBy?: string; disabled?: boolean; /** say how good the password is under the field (the new one only) */ strength?: boolean }) {
  const id = useId()
  const [shown, setShown] = useState(false)
  const n = [...value].length
  const note = n === 0 ? null : n < MIN_PASSWORD ? { tone: 'bad', text: t('access.strength_short', { count: MIN_PASSWORD }) } : n < 12 ? { tone: 'ok', text: t('access.strength_ok') } : { tone: 'ok', text: t('access.strength_good', { count: n }) }
  return (
    <div className="field">
      <label htmlFor={id}>{label}</label>
      <div className="pw-row">
        <input id={id} type={shown ? 'text' : 'password'} value={value} autoComplete={autoComplete} autoCapitalize="off" autoCorrect="off" spellCheck={false} disabled={disabled} aria-invalid={invalid || undefined} aria-describedby={[describedBy, strength && note ? `${id}-strength` : null].filter(Boolean).join(' ') || undefined} onChange={(e) => onChange(e.target.value)} />
        <button type="button" className="pw-toggle" aria-pressed={shown} disabled={disabled} onClick={() => setShown(!shown)}>{shown ? t('access.hide') : t('access.show')}</button>
      </div>
      {strength && note && <div id={`${id}-strength`} className={`hint-text pw-strength ${note.tone}`} role="status">{note.text}</div>}
    </div>
  )
}
