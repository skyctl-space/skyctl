import { useState, type ReactNode } from 'react'
import { Field, Switch } from '../../components/ui'
import { t } from '../../i18n'
import { parseClock } from '../plan/api'

/** The Inspector's controls. A greyed one says why under it (ADR 0021); a number or a time is typed and then applied (Enter, or leaving the field). */
export function Num({ id, label, value, min, max, integer, nullable, placeholder, disabled, why, onSet }: { id: string; label: string; value: number | null; min: number; max: number; integer?: boolean; nullable?: boolean; placeholder?: string; disabled?: boolean; why?: string | null; onSet: (v: number | null) => void }) {
  const [text, setText] = useState<string | null>(null)
  const apply = () => {
    if (text === null) return
    const s = text.trim().replace(',', '.')
    setText(null)
    if (s === '') { if (nullable && value !== null) onSet(null); return }
    const v = Number(s)
    if (!Number.isFinite(v)) return
    const next = Math.min(max, Math.max(min, integer ? Math.round(v) : v))
    if (next !== value) onSet(next)
  }
  return (
    <div data-testid={`insp-field-${id}`}>
      <Field label={label} hint={why ? <span data-why="">{why}</span> : undefined}>
        {(fid) => <input id={fid} type="text" inputMode="decimal" data-testid={`insp-${id}`} value={text ?? (value == null ? '' : String(value))} placeholder={placeholder} disabled={disabled || !!why} onChange={(e) => setText(e.target.value)} onBlur={apply} onKeyDown={(e) => { if (e.key === 'Enter') apply() }} />}
      </Field>
    </div>
  )
}

/** A clock time typed as text (`HH:MM`); empty takes it away. */
export function TimeIn({ id, label, value, disabled, onSet }: { id: string; label: string; value: string | null; disabled?: boolean; onSet: (hhmm: string | null) => void }) {
  const [bad, setBad] = useState(false)
  const commit = (text: string) => {
    const v = text.trim()
    if (v === '') { setBad(false); if (value) onSet(null); return }
    const hhmm = parseClock(v)
    if (!hhmm) { setBad(true); return }
    setBad(false)
    if (hhmm !== value) onSet(hhmm)
  }
  return (
    <div data-testid={`insp-field-${id}`}>
      <Field label={label} hint={bad ? <span role="alert" className="err">{t('plan.list.bad_time')}</span> : undefined}>
        {(fid) => <input key={value ?? ''} id={fid} type="text" inputMode="numeric" autoComplete="off" maxLength={5} size={5} data-testid={`insp-${id}`} defaultValue={value ?? ''} disabled={disabled} aria-invalid={bad || undefined} placeholder="HH:MM"
          onBlur={(e) => commit(e.currentTarget.value)} onKeyDown={(e) => { if (e.key === 'Enter') e.currentTarget.blur() }} />}
      </Field>
    </div>
  )
}

export function Sel({ id, label, value, options, disabled, onChange }: { id: string; label: string; value: string; options: { value: string; label: string }[]; disabled?: boolean; onChange: (v: string) => void }) {
  return (
    <div data-testid={`insp-field-${id}`}>
      <Field label={label}>{(fid) => <select id={fid} data-testid={`insp-${id}`} value={value} disabled={disabled} onChange={(e) => onChange(e.target.value)}>{options.map((o) => <option key={o.value} value={o.value}>{o.label}</option>)}</select>}</Field>
    </div>
  )
}

/** A switch with the reason it is greyed under it; `link` is the way out. */
export function Toggle({ id, label, checked, disabled, why, link, hint, onChange }: { id: string; label: string; checked: boolean; disabled?: boolean; why?: string | null; link?: { href: string; label: string }; hint?: ReactNode; onChange: (v: boolean) => void }) {
  return (
    <div data-testid={`insp-field-${id}`}>
      <Switch label={label} checked={checked} hint={hint} disabled={disabled || !!why} describedBy={why ? `why-${id}` : undefined} onChange={onChange} />
      {why && <p className="hint-text gate-why" id={`why-${id}`} data-why="">{why}{link && <> <a href={link.href}>{link.label}</a></>}</p>}
    </div>
  )
}
