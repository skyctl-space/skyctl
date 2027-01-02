// The rig name in the top bar, with several boxes (mockup 04-switch): a border and a chevron, every scope with its state, All scopes and Add a
// scope. A chip says when ANOTHER scope needs a person.
import { ReactNode, useState } from 'react'
import { t } from '../i18n'
import { goTo, useHash } from '../shell/route'
import { byNeed, scopesOf, useFleet } from './store'
import { homeOrigin } from './home'
import { managed, scopeHref } from './managed'
import { BetaBadge } from './Beta'
import { openHref, RigDraw, scopeOf, stateTone, stateWord } from './Card'
import { AddScope } from './AddScope'
import './fleet.css'

export function RigSwitcher({ children }: { children: ReactNode }) {
  const [open, setOpen] = useState(false)
  const [adding, setAdding] = useState(false)
  const boxes = scopesOf(useFleet(true))
  const all = useHash() === '#fleet'
  const needing = boxes.filter((b) => stateTone(b) === 'need').length
  const need = !all && boxes.find((b) => b.peer && stateTone(b) === 'need')
  const home = homeOrigin()
  return (
    <>
      <div className="tb-pop fleet-switch" onKeyDown={(e) => { if (e.key === 'Escape') setOpen(false) }} onBlur={(e) => { if (!e.currentTarget.contains(e.relatedTarget as Node)) setOpen(false) }}>
        <button type="button" className="tb-btn fleet-rigbtn" data-testid="fleet-switcher" aria-expanded={open} aria-label={t('fleet.switch')} onClick={() => setOpen(!open)}>
          {all ? <span className="tb-rig" data-testid="rig"><b>{t('shell.all_scopes')} <BetaBadge /></b><small>{needing ? t('fleet.count_need', { count: boxes.length, need: needing }) : t('fleet.count', { count: boxes.length })}</small></span> : children}
          <span aria-hidden="true">▾</span>
        </button>
        {open && (
          <div className="tb-sheet" onClick={() => setOpen(false)}>
            {byNeed(boxes).map((b) => {
              // a Manage scope keeps you on this screen (the page loads again, talking to it); a watched one opens its own page
              const runs = !b.peer || (b.peer.rights === 'manage' && !!b.peer.token)
              const here = (b.peer?.box_id ?? null) === (managed?.box_id ?? null)
              return (
                <a key={b.peer?.box_id ?? 'home'} href={runs ? scopeHref(b.peer?.box_id ?? null) : openHref(b)} aria-current={here ? 'true' : undefined}>
                  <b>{scopeOf(b)}</b><small>{b.glance?.name ?? b.peer?.name}</small><span className={`fleet-state ${stateTone(b)}`}>{stateWord(b)}</span>
                  <RigDraw box={b} className="fleet-rigdraw" />
                  {b.peer && <span className="fleet-right">{b.peer.rights === 'manage' ? t('fleet.right_manage') : t('fleet.right_watch')}</span>}
                </a>
              )
            })}
            <button type="button" onClick={() => goTo('#fleet')}>{t('shell.all_scopes')} <BetaBadge /></button>
            <button type="button" className="fleet-switch-add" data-testid="fleet-switch-add" onClick={() => setAdding(true)}>{t('fleet.add')} <BetaBadge /></button>
          </div>
        )}
      </div>
      {adding && <AddScope onClose={() => setAdding(false)} />}
      {home && <a className="tb-chip fleet-home" data-testid="fleet-home" href={`${home}/#fleet`}>{t('fleet.back_home')}</a>}
      {need && <button type="button" className="tb-chip bad" data-testid="fleet-need" onClick={() => goTo('#fleet')}>{t('fleet.chip_need', { name: scopeOf(need) })}</button>}
    </>
  )
}
