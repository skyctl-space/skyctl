import { useEffect, useRef } from 'react'
import { t } from '../i18n'
import { helpTopic, helpTopics, lastTouchedTopic, manualUrl, useHelpTopics } from './helpTopics'
import { panelsIn } from './registry'
import type { PlaceId } from './types'

/** A panel is on the screen now (a hidden or folded away one is not offered). */
const drawn = (id: string): boolean => !!document.querySelector(`[data-panel="${id}"]`)

/**
 * The "?" of the header: a short sheet with the help of the panel the person was working in (else the first panel of the workspace), a link to the manual page, the other panels of
 * the workspace one tap away, and the general help in Settings. With no panel to speak of (a phone's list, the fleet screen) it is the general help.
 */
export function PanelHelp({ place, topic, onTopic, onClose, onGeneral }: { place: PlaceId; topic: string | null; onTopic: (id: string) => void; onClose: () => void; onGeneral: () => void }) {
  useHelpTopics()
  const box = useRef<HTMLDivElement>(null)
  useEffect(() => { box.current?.querySelector<HTMLElement>('button, a')?.focus() }, [topic])
  useEffect(() => {
    const esc = (e: KeyboardEvent) => { if (e.key === 'Escape') onClose() }
    document.addEventListener('keydown', esc)
    return () => document.removeEventListener('keydown', esc)
  }, [onClose])
  const panels = panelsIn(place).filter((p) => drawn(p.id)).map((p) => helpTopic(p.id)).filter((x): x is NonNullable<typeof x> => !!x)
  // what is not a panel (the run bar, the Check) is offered when it is on the screen
  const here = [...panels, ...helpTopics().filter((x) => !panels.includes(x) && !panelsIn(place).some((p) => p.id === x.id) && !!x.match && !!document.querySelector(x.match) && !x.match.startsWith('[data-tab'))]
  const shown = helpTopic(topic)
  return (
    <div className="help-sheet" role="dialog" aria-label={t('help.sheet')} data-testid="panel-help" data-topic={shown?.id ?? 'general'} ref={box}>
      <div className="help-head">
        <h2>{shown ? t(shown.title) : t('help.general_title')}</h2>
        <button type="button" data-testid="panel-help-close" onClick={onClose}>{t('deepsky.close')}</button>
      </div>
      <p data-testid="panel-help-text">{shown ? t(shown.key) : t('help.general')}</p>
      <div className="btnrow">
        {shown && <a className="btn" data-testid="panel-help-manual" href={manualUrl(shown.manual)} target="_blank" rel="noopener noreferrer">{t('help.open_manual')}</a>}
        <button type="button" data-testid="panel-help-general" onClick={onGeneral}>{t('help.general_button')}</button>
      </div>
      {here.length > 1 && (
        <div className="help-others" role="group" aria-label={t('help.others')}>
          {here.filter((x) => x.id !== shown?.id).map((x) => <button key={x.id} type="button" data-testid="panel-help-other" data-topic={x.id} onClick={() => onTopic(x.id)}>{t(x.title)}</button>)}
        </div>
      )}
    </div>
  )
}

/** The topic to open with: the one touched last when it belongs to this workspace (or is the run bar or the Check, which every workspace has), else the first panel of the workspace. */
export function startTopic(place: PlaceId, phone = false): string | null {
  const here = panelsIn(place).map((p) => p.id).filter(drawn)
  const last = lastTouchedTopic()
  const t0 = helpTopic(last)
  if (t0 && (phone || t0.match || here.includes(t0.id))) return t0.id
  if (phone) return null
  const first = here.find((id) => !!helpTopic(id))
  return first ?? null
}
