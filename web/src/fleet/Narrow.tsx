// The two notices that keep a page from changing boxes without a word (ADR 0093).
import { useEffect, useState } from 'react'
import { t } from '../i18n'
import { DROPPED, homeFetch, scopeHref } from './managed'

/** This box's own name, asked of it directly: while another box is managed, the status on the page is that box's. */
function useHomeName(): string {
  const [name, setName] = useState('')
  useEffect(() => { void homeFetch('/api/hello').then((r) => r.json()).then((h: { name?: string }) => setName(h.name ?? ''), () => { /* the words do without it */ }) }, [])
  return name || t('fleet.this_box_here')
}

/** A window that became narrow while another box is managed: which box the buttons act on, and the choice to stay or go home. */
export function NarrowChoice({ name, onStay }: { name: string; onStay: () => void }) {
  const home = useHomeName()
  return (
    <div className="fleet-narrow" data-testid="fleet-narrow" role="alertdialog" aria-modal="true" aria-label={t('fleet.narrow_title', { name })}>
      <div className="fleet-narrow-card">
        <p><b>{t('fleet.narrow_title', { name })}</b></p>
        <p>{t('fleet.narrow_body', { name })}</p>
        <div className="btnrow">
          <button type="button" autoFocus className="primary" data-testid="fleet-narrow-stay" onClick={onStay}>{t('fleet.narrow_stay', { name })}</button>
          <button type="button" data-testid="fleet-narrow-home" onClick={() => window.location.replace(scopeHref(null))}>{t('fleet.narrow_home', { home })}</button>
        </div>
      </div>
    </div>
  )
}

/** The address named another box and this browser has no Manage key for it: the page is this box's, and says so. */
export function DroppedNotice() {
  const [shown, setShown] = useState(() => window.sessionStorage.getItem(DROPPED) === '1')
  const home = useHomeName()
  if (!shown) return null
  return (
    <div className="fleet-narrow" data-testid="fleet-dropped" role="alertdialog" aria-modal="true" aria-label={t('fleet.dropped', { home })}>
      <div className="fleet-narrow-card">
        <p>{t('fleet.dropped', { home })}</p>
        <div className="btnrow"><button type="button" autoFocus onClick={() => { window.sessionStorage.removeItem(DROPPED); setShown(false) }}>{t('fleet.close')}</button></div>
      </div>
    </div>
  )
}
