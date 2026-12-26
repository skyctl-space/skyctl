import { useEffect, useRef, useState } from 'react'
import { t } from '../i18n'

/** How long before the confirm button works (a second tap of the same finger must not confirm), and after how long the question goes away. */
export const ARM_MS = 500
export const ASK_MS = 8000

/** The question in place of a button row (docs/project/deep-sky/shell.md, Actions and safety): it names the action, arms after 500 ms and times out after 8 s. */
export function InlineConfirm({ label, title, text, action, onConfirm, onCancel }: { label: string; /** A bold line above the question. */ title?: string; text: string; action: string; onConfirm: () => void; onCancel: () => void }) {
  const [armed, setArmed] = useState(false)
  const cancel = useRef(onCancel)
  cancel.current = onCancel
  useEffect(() => {
    setArmed(false)
    const arm = window.setTimeout(() => setArmed(true), ARM_MS)
    const out = window.setTimeout(() => cancel.current(), ASK_MS)
    return () => { window.clearTimeout(arm); window.clearTimeout(out) }
  }, [text])
  return (
    <div className="confirm" role="alertdialog" aria-label={label}>
      {title && <p>{title}</p>}
      <p className={title ? 'confirm-more' : undefined}>{text}</p>
      <div className="btnrow tight">
        <button type="button" className="grow" onClick={onCancel}>{t('confirm.cancel')}</button>
        <button type="button" className="danger grow" disabled={!armed} onClick={onConfirm}>{action}</button>
      </div>
    </div>
  )
}
