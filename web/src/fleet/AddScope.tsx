// Add a scope (mockup 05-add-scope): find the box, pair with the 6 digits it shows, done. The page's policy names the boxes it may talk to, so
// naming a new one reloads the page once; the sheet comes back at the second step.
import { useEffect, useState } from 'react'
import { t } from '../i18n'
import { addHomePeer, asOrigin, dropHomePeer, FleetError, hello, mixedContent, nearby, pair, type Scope } from './client'
import { addPeer, useFleet } from './store'
import { problemText } from './Card'
import { BetaBadge } from './Beta'

const PENDING = 'skyctl.fleet.adding'
export const pendingAdd = (): string | null => window.sessionStorage.getItem(PENDING)

export function AddScope({ at, onClose }: { at?: string; onClose: () => void }) {
  const boxes = useFleet(true)
  const [origin] = useState(() => at ?? pendingAdd())
  const [typed, setTyped] = useState('')
  const [found, setFound] = useState<{ available: boolean; boxes: { box_id: string; name: string; origin: string }[] } | null>(null)
  const [who, setWho] = useState<{ box_id: string; name: string; auth: string; scope?: Scope } | null>(null)
  const [code, setCode] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [done, setDone] = useState<string | null>(null)
  const [got, setGot] = useState<'watch' | 'manage'>('watch')
  const say = (e: unknown) => setError(e instanceof FleetError ? problemText(e.problem) : (e as Error).message)

  useEffect(() => {
    if (origin) hello(origin).then(setWho, say)
    else nearby().then(setFound, () => setFound({ available: false, boxes: [] }))
  }, [origin]) // eslint-disable-line react-hooks/exhaustive-deps
  // the password is being set on the other box meanwhile: look again until it is there
  const open = who?.auth === 'open'
  useEffect(() => {
    if (!origin || !open) return
    const id = window.setInterval(() => { void hello(origin).then(setWho, () => {}) }, 3000)
    return () => window.clearInterval(id)
  }, [origin, open])

  const find = async (address: string) => {
    setError(null)
    const o = asOrigin(address)
    if (mixedContent(o)) return setError(problemText('mixed'))
    setBusy(true)
    try {
      const form = new URL(o).origin // as the box keeps it: lower case, no default port
      await addHomePeer(o)
      window.sessionStorage.setItem(PENDING, form)
      window.location.reload()
    } catch (e) { say(e); setBusy(false) }
  }
  const close = async () => {
    window.sessionStorage.removeItem(PENDING)
    // cancelled before pairing: the address leaves the list again
    if (!at && origin && !done && !boxes.some((b) => b.peer?.origin === origin)) await dropHomePeer(origin).catch(() => { /* it stays in the list; the next try reuses it */ })
    onClose()
  }
  const pairIt = async () => {
    if (!origin || !who) return
    setError(null); setBusy(true)
    try {
      const home = boxes[0]?.glance?.name ?? t('fleet.this_box')
      const key = await pair(origin, code, t('fleet.key_label', { name: home }).slice(0, 40))
      if (key.box_id !== who.box_id) throw new FleetError('wrong_box')
      // the home box remembers which box it is, for another browser (an admin's to change; the key is this browser's either way)
      const box = { box_id: key.box_id, name: who.name, scope_id: who.scope?.id ?? '' }
      await addHomePeer(origin, box).catch(() => {})
      addPeer({ ...box, origin, token: key.token, rights: key.rights ?? 'watch' })
      setGot(key.rights ?? 'watch')
      setDone(who.name)
      window.sessionStorage.removeItem(PENDING)
    } catch (e) { say(e) }
    setBusy(false)
  }

  return (
    <div className="fleet-veil">
      <div className="fleet-sheet" role="dialog" aria-modal="true" aria-label={t('fleet.add')} data-testid="fleet-add" onKeyDown={(e) => { if (e.key === 'Escape') void close() }}>
        <h2>{t('fleet.add')} <BetaBadge /></h2>
        {done ? <p role="status">{t('fleet.added', { name: done })} {t(got === 'manage' ? 'fleet.access_manage' : 'fleet.access_watch')}</p> : origin ? (
          <form onSubmit={(e) => { e.preventDefault(); void pairIt() }}>
            <p>{who ? t('fleet.found', { name: who.name, address: origin }) : origin}</p>
            {open && <p className="fleet-problem" role="note" data-testid="fleet-need-password">{t('fleet.need_password', { name: who.name })}</p>}
            <p className="hint-text">{t('fleet.code_where')} <a href={`${origin}/#settings/security`} target="_blank" rel="noopener noreferrer">{t('fleet.open_security', { name: who?.name ?? origin })}</a></p>
            <label>{t('fleet.code')}<input autoFocus inputMode="numeric" autoComplete="one-time-code" maxLength={6} value={code} onChange={(e) => setCode(e.target.value.replace(/\D/g, ''))} /></label>
            <p className="hint-text" data-testid="fleet-access">{t('fleet.access_chosen')}</p>
            <button type="submit" className="primary" disabled={busy || !who || open || code.length !== 6}>{t('fleet.pair')}</button>
          </form>
        ) : (
          <form onSubmit={(e) => { e.preventDefault(); void find(typed) }}>
            <p className="hint-text">{t('fleet.find_where')}</p>
            {found && !found.available && <p className="hint-text" data-testid="fleet-nearby-unavailable">{t('fleet.nearby_unavailable')}</p>}
            {found && found.boxes.length > 0 && <ul>{found.boxes.filter((f) => !boxes.some((b) => b.peer?.box_id === f.box_id)).map((f) => (
              <li key={f.box_id}><button type="button" disabled={busy} onClick={() => void find(f.origin)}>{f.name || f.origin}<small>{f.origin}</small></button></li>
            ))}</ul>}
            <label>{t('fleet.address')}<input autoFocus value={typed} placeholder="garden-pi.local:8080" onChange={(e) => setTyped(e.target.value)} /></label>
            <button type="submit" className="primary" disabled={busy || !typed.trim()}>{t('fleet.next')}</button>
          </form>
        )}
        {error && <p className="fleet-problem" role="alert">{error}</p>}
        <button type="button" onClick={() => void close()}>{done ? t('fleet.close') : t('confirm.cancel')}</button>
      </div>
    </div>
  )
}
