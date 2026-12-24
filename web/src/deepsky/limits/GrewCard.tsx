import { useState } from 'react'
import { api } from '../../api'
import { ErrorLine, useAction } from '../../components/ui'
import { t } from '../../i18n'
import type { PanelCtx } from '../../shell/types'
import type { FrameRec } from '../history'
import { grewOf, silenceGrew, useSilenced } from './grew'
import './limits.css'

/** The sentence about the likely cause, from what the box already measures: the star count of the step and the guiding. */
function cause(frames: FrameRec[], rise: number, over: number, rms: number | null): string[] {
  const last = frames[frames.length - 1]
  const before = frames.slice(0, Math.max(0, frames.length - over)).filter((f) => f.node === last?.node).map((f) => f.stars).sort((a, b) => a - b)
  const usual = before.length ? before[Math.floor(before.length / 2)] : null
  const out = [t('limits.grew', { pct: rise })]
  if (usual && last) out.push(last.stars < usual * 0.7 ? t('limits.cause_cloud', { count: last.stars, usual }) : t('limits.cause_focus', { count: last.stars }))
  if (rms != null) out.push(t('limits.cause_guiding', { rms: rms.toFixed(2) }))
  return out
}

/** The alert's part of *Sky and focus*: the number, the reason, and the offer. Nothing changes on its own; a phone only reads it. */
export function GrewCard({ c, frames }: { c: PanelCtx; frames: FrameRec[] }) {
  const act = useAction()
  const [asked, setAsked] = useState<string | null>(null)
  useSilenced()
  const g = grewOf(c.status)
  if (!g || g.silenced) return null
  const rms = c.status?.guide?.state === 'guiding' ? c.status.guide.rms_arcsec ?? null : null
  const noFocuser = c.status?.focuser ? null : t('plan.why.no_focuser')
  return (
    <div className="mon-grew" data-testid="mon-grew">
      <p className="big" data-testid="mon-grew-hfr">{t('limits.px', { value: g.hfr_px.toFixed(1) })}<small>{t('limits.hfr_word')}</small></p>
      <p className="hint-text">{t('limits.best_of', { best: g.best_px.toFixed(1), pct: g.rise_pct, count: g.frames })}</p>
      <p className="limit-line" data-testid="mon-grew-why">{cause(frames, g.rise_pct, g.frames, rms).join(' ')}</p>
      {!c.phone && (
        <>
          <div className="btnrow">
            <button type="button" data-testid="mon-grew-autofocus" disabled={!!noFocuser || act.busy || asked === g.key} aria-describedby={noFocuser ? 'grew-why' : undefined}
              onClick={() => void act.run(async () => { await api('POST', `/run/${encodeURIComponent(g.run.run_id ?? 'active')}/autofocus`); setAsked(g.key) })}>{t('limits.autofocus_after')}</button>
            <button type="button" data-testid="mon-grew-not-now" onClick={() => silenceGrew(g.key)}>{t('limits.not_now')}</button>
          </div>
          {noFocuser && <p className="hint-text gate-why" id="grew-why">{noFocuser}</p>}
          <p className="hint-text" data-testid="mon-grew-note">{asked === g.key ? t('limits.autofocus_asked') : t('limits.grew_note')}</p>
          <ErrorLine error={act.err} />
        </>
      )}
    </div>
  )
}
