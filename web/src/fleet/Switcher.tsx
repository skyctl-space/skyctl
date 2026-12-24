// The rig name in the top bar, with several boxes (mockup 04-switch): a border and a chevron, every scope with its state, All scopes and Add a
// scope. A chip says when ANOTHER scope needs a person.
import { ReactNode, useState } from 'react'
import { t } from '../i18n'
import { goTo, useHash } from '../shell/route'
import { byNeed, scopesOf, useFleet } from './store'
import { homeOrigin } from './home'
import { openHref, scopeOf, stateTone, stateWord } from './Card'
import './fleet.css'

export function RigSwitcher({ children }: { children: ReactNode }) {
  const [open, setOpen] = useState(false)
  const boxes = scopesOf(useFleet(true))
  const all = useHash() === '#fleet'
  const needing = boxes.filter((b) => stateTone(b) === 'need').length
  const need = !all && boxes.find((b) => b.peer && stateTone(b) === 'need')
  const home = homeOrigin()
  return (
    <>
      <div className="tb-pop fleet-switch" onKeyDown={(e) => { if (e.key === 'Escape') setOpen(false) }} onBlur={(e) => { if (!e.currentTarget.contains(e.relatedTarget as Node)) setOpen(false) }}>
        <button type="button" className="tb-btn fleet-rigbtn" data-testid="fleet-switcher" aria-expanded={open} aria-label={t('fleet.switch')} onClick={() => setOpen(!open)}>
          {all ? <span className="tb-rig" data-testid="rig"><b>{t('shell.all_scopes')}</b><small>{needing ? t('fleet.count_need', { count: boxes.length, need: needing }) : t('fleet.count', { count: boxes.length })}</small></span> : children}
          <span aria-hidden="true">▾</span>
        </button>
        {open && (
          <div className="tb-sheet" onClick={() => setOpen(false)}>
            {byNeed(boxes).map((b) => (
              <a key={b.peer?.box_id ?? 'home'} href={openHref(b)} aria-current={b.peer ? undefined : 'true'}>
                <b>{scopeOf(b)}</b><small>{b.glance?.name ?? b.peer?.name}</small><span className={`fleet-state ${stateTone(b)}`}>{stateWord(b)}</span>
              </a>
            ))}
            <button type="button" onClick={() => goTo('#fleet')}>{t('shell.all_scopes')}</button>
          </div>
        )}
      </div>
      {home && <a className="tb-chip fleet-home" data-testid="fleet-home" href={`${home}/#fleet`}>{t('fleet.back_home')}</a>}
      {need && <button type="button" className="tb-chip bad" data-testid="fleet-need" onClick={() => goTo('#fleet')}>{t('fleet.chip_need', { name: scopeOf(need) })}</button>}
    </>
  )
}
