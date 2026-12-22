import { useState } from 'react'
import { t } from '../../i18n'
import { DryRunChip } from '../plan/DryRun'
import { redoEdit, undoEdit, useHistory } from './history'
import './sequence.css'

/**
 * The Sequence toolbar (docs/project/deep-sky/shell.md): *Save*, *Undo*, *Redo*. The plan is saved on the box at every change (plan-workspace.md: no Save button), so Save says where the plan
 * stands and is greyed with that reason; Undo and Redo put back the changes made from this page (`history.ts`). Each button that cannot act is greyed with its reason, never hidden.
 */
export function SequenceBar() {
  const h = useHistory(false)
  const [err, setErr] = useState<string | null>(null)
  const go = async (f: () => Promise<{ text: string; kind: string } | null>) => { setErr(null); const p = await f(); if (p && p.kind !== 'stale') setErr(p.text) }
  const why = [h.undo, h.redo].find((c) => !c.enabled && c.why)?.why ?? null
  return (
    <>
      <button type="button" data-testid="seq-save" disabled aria-describedby="seq-bar-saved">{t('deepsky.tool_save')}</button>
      <span id="seq-bar-saved" className="hint-text seq-bar-saved" data-testid="seq-bar-saved" data-why="">{h.saved ? t('seq.bar.saved', { rev: h.saved.rev }) : t('seq.bar.no_plan')}</span>
      {h.saved && <span className="hint-text seq-bar-saved-short" aria-hidden="true">{t('seq.bar.saved_short', { rev: h.saved.rev })}</span>}
      <button type="button" data-testid="seq-undo" disabled={!h.undo.enabled || h.busy} aria-describedby={!h.undo.enabled ? 'seq-bar-why' : undefined} onClick={() => void go(undoEdit)}>{t('deepsky.tool_undo')}</button>
      <button type="button" data-testid="seq-redo" disabled={!h.redo.enabled || h.busy} aria-describedby={!h.redo.enabled ? 'seq-bar-why' : undefined} onClick={() => void go(redoEdit)}>{t('deepsky.tool_redo')}</button>
      <DryRunChip />
      {why && <span id="seq-bar-why" className="hint-text seq-bar-why" data-testid="seq-bar-why" data-why="">{why}</span>}
      {err && <span className="err" role="alert" data-testid="seq-bar-err">{err}</span>}
    </>
  )
}
