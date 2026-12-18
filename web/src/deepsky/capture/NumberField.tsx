import { useState } from 'react'
import { Field } from '../../components/ui'

/** A number that is typed and then applied (Enter, or leaving the field): a half-typed value is never sent to the camera. */
export function NumberField({ label, value, min, max, disabled, onSet }: { label: string; value: number; min: number; max: number; disabled?: boolean; onSet: (v: number) => void }) {
  const [text, setText] = useState<string | null>(null)
  const apply = () => {
    if (text === null) return
    const v = Number(text.replace(',', '.'))
    setText(null)
    if (text.trim() !== '' && Number.isFinite(v)) onSet(Math.min(max, Math.max(min, v)))
  }
  return (
    <Field label={label}>
      {(id) => <input id={id} type="text" inputMode="decimal" value={text ?? String(value)} disabled={disabled} onChange={(e) => setText(e.target.value)} onBlur={apply} onKeyDown={(e) => { if (e.key === 'Enter') apply() }} />}
    </Field>
  )
}
