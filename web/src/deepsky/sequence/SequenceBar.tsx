import { useState } from 'react'
import { t } from '../../i18n'
import { DryRunChip } from '../plan/DryRun'
import { NightPicker } from '../plan/Month'
import { PlanBar } from '../plan/PlanBar'
import { redoEdit, undoEdit, useHistory } from './history'
import './sequence.css'

/**
 * The Night's toolbar (docs/project/deep-sky/sequencer/, page 04): the plan and the night, *Undo*, *Redo*, the Check, and where the plan stands (it is saved on the box
 * at every change: there is no Save button). Each button that cannot act is greyed with its reason, never hidden.
 */
export function SequenceBar() {
  const h = useHistory(false)
  const [err, setErr] = useState<string | null>(null)
  const go = async (f: () => Promise<{ text: string; kind: string } | null>) => { setErr(null); const p = await f(); if (p && p.kind !== 'stale') setErr(p.text) }
  const why = [h.undo, h.redo].find((c) => !c.enabled && c.why)?.why ?? null
  return (
    <>
      <PlanBar plain />
      <NightPicker phone={false} />
      <button type="button" data-testid="seq-undo" title={h.undo.why ?? undefined} disabled={!h.undo.enabled || h.busy} aria-describedby={!h.undo.enabled ? 'seq-bar-why' : undefined} onClick={() => void go(undoEdit)}>{t('deepsky.tool_undo')}</button>
      <button type="button" data-testid="seq-redo" title={h.redo.why ?? undefined} disabled={!h.redo.enabled || h.busy} aria-describedby={!h.redo.enabled ? 'seq-bar-why' : undefined} onClick={() => void go(redoEdit)}>{t('deepsky.tool_redo')}</button>
      <DryRunChip />
      <span className="hint-text seq-bar-saved" data-testid="seq-bar-saved">{h.saved ? t('seq.bar.saved', { rev: h.saved.rev }) : t('seq.bar.no_plan')}</span>
      {why && <span id="seq-bar-why" className="hint-text seq-bar-why" data-testid="seq-bar-why" data-why="">{why}</span>}
      {err && <span className="err" role="alert" data-testid="seq-bar-err">{err}</span>}
    </>
  )
}
