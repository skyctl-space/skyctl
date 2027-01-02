import { useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react'
import { api, reportError, Status } from '../api'
import { useAuth } from '../access/auth'
import { Badge } from '../components/Badge'
import { Modal } from '../components/Modal'
import { StopAsk, stopAsks, useAskTimeout } from '../components/StatusStrip'
import { ToneIcon } from '../components/ui'
import type { StorageData } from '../components/Storage'
import { t } from '../i18n'
import { SectionIcon } from './icons'
import { RENAMED_SECTIONS } from './moved'
import { Ctx, groupTitle, titleOf, useRegistry, visibleGroups, Visible } from './registry'
import { closeSettings, isSheet, openSettings, parseHash, upInSettings, useSettingsHash } from './route'

/**
 * Settings (ADR 0056): a full-screen sheet of two levels on a phone (the list, then a section's page), a dialog with the list at its left on a wider
 * screen. It owns the dialog, the list, the hash routes and the deep links, and it names no section: it shows what `registerSection` was given.
 * The page behind it keeps running (the live view is never paused); the dialog is a `Modal` (focus trap, Escape, the page behind inert).
 */

function useSheet(): boolean {
  return useSyncExternalStore(
    (f) => { const m = window.matchMedia('(max-width: 699px), (max-height: 520px) and (max-width: 950px)'); m.addEventListener('change', f); return () => m.removeEventListener('change', f) },
    isSheet,
  )
}

/** A recording runs: its state and a Stop that asks once, as the bar under the picture does. Pinned over the sheet, so a running recording is never out of sight. */
export function RecBar({ status }: { status: Status }) {
  const c = status.capture
  const [asking, setAsking] = useState(false)
  useAskTimeout(asking, () => setAsking(false))
  useEffect(() => { if (c.state === 'idle') setAsking(false) }, [c.state])
  const stop = () => { api('POST', '/capture/stop').catch((e) => reportError(e, t('app.stop'))) }
  if (asking) return <div className="settings-rec asking" data-testid="settings-rec"><StopAsk status={status} onKeep={() => setAsking(false)} onConfirm={() => { setAsking(false); stop() }} /></div>
  return (
    <div className="settings-rec" role="status" data-testid="settings-rec">
      <span className="settings-rec-what"><ToneIcon tone="rec" size={12} /> {c.state === 'flushing' ? t('statusstrip.saving') : t('statusstrip.recording')}{c.total ? ` ${c.done}/${c.total}` : ` ${c.done}`}</span>
      <button type="button" className="small" onClick={() => (stopAsks(status) ? setAsking(true) : stop())}>{t('settings.stop')}</button>
    </div>
  )
}

function Row({ v, c, on, selected, sheet }: { v: Visible; c: Ctx; on: () => void; selected: boolean; sheet: boolean }) {
  const s = v.section
  const sum = s.summary(c)
  const locked = c.recording && s.safeDuringRecording === 'partly'
  const attention = !!s.attention?.(c)
  return (
    <button type="button" className={`settings-row${selected ? ' on' : ''}${sum.tone ? ` ${sum.tone}` : ''}`} data-tour={`settings-row-${s.id}`} data-testid={`settings-row-${s.id}`} aria-current={selected && !sheet ? 'true' : undefined} onClick={on}>
      <SectionIcon name={s.icon} />
      <span className="settings-row-main">
        <span className="settings-row-title">{titleOf(s)}{s.scope === 'device' && <span className="settings-row-scope"> · {t('settings.this_phone_only')}</span>}</span>
        {sum.text && <span className="settings-row-sum" data-testid={`settings-sum-${s.id}`}>{sum.text}</span>}
      </span>
      {sum.tag && <Badge tone="warn">{sum.tag}</Badge>}
      {attention && <span className="settings-dot" aria-label={t('settings.needs_attention')} />}
      {locked && (
        <span className="settings-lock" role="img" aria-label={t('settings.locked_while_recording')} title={t('settings.locked_while_recording')}>
          <svg viewBox="0 0 20 20" width="16" height="16" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><rect x="4.5" y="9" width="11" height="8" rx="2" /><path d="M7 9V6.5a3 3 0 0 1 6 0V9" /></svg>
        </span>
      )}
      <svg className="settings-chev" viewBox="0 0 12 12" width="14" height="14" aria-hidden="true"><path d="M4 2l4 4-4 4" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" /></svg>
    </button>
  )
}

export function SettingsShell({ mode, status, storage, openFiles, role }: { mode: string; status: Status | null; storage: StorageData | null; openFiles: (path?: string) => void; role?: Ctx['role'] }) {
  const hash = useSettingsHash()
  const auth = useAuth()
  const route = parseHash(hash)
  if (!route) return null
  return <Open route={route} mode={mode} status={status} storage={storage} openFiles={openFiles} role={role ?? auth.role ?? 'device'} />
}

function Open({ route, mode, status, storage, openFiles, role }: { route: NonNullable<ReturnType<typeof parseHash>>; mode: string; status: Status | null; storage: StorageData | null; openFiles: (path?: string) => void; role: Ctx['role'] }) {
  useRegistry()
  const sheet = useSheet()
  const titleRef = useRef<HTMLHeadingElement>(null)
  const recording = !!status && status.capture.state !== 'idle'
  const c: Ctx = useMemo(() => ({ status, mode, role, recording, storage, openFiles, openSettings: (id, task) => openSettings(id, task) }), [status, mode, role, recording, storage, openFiles])
  // a section that was merged into another: its old link opens the new one (the old address is replaced, so Back does not return to it)
  const renamed = route.id ? RENAMED_SECTIONS[route.id] : undefined
  useEffect(() => { if (renamed) openSettings(renamed, route.task, { replace: true }) }, [renamed, route.task])
  const groups = visibleGroups(c)
  const all = groups.flatMap((g) => g.items)
  // an id nobody registered (a link from a later version, a deep-sky id on a solar box) opens the list and says nothing
  const asked = route.id ? all.find((v) => v.section.id === route.id) : undefined
  // a plain #settings opens on the FIRST section, always (not on the one used last: the owner found it on Help and records); a deep link names its own
  const fallback = all[0]
  const current = asked ?? (sheet ? undefined : fallback)
  const level2 = !!current && (!sheet || !!asked)

  // the new level or page is announced: focus goes to its title (the dialog's title on the first open)
  useEffect(() => { titleRef.current?.focus() }, [level2 && current?.section.id, route.task]) // eslint-disable-line react-hooks/exhaustive-deps
  // when the dialog goes, focus returns to what opened it (Modal does that); when that is gone, to the gear
  useEffect(() => () => { window.requestAnimationFrame(() => { if (document.activeElement === document.body || !document.activeElement) document.querySelector<HTMLElement>("[data-tour='settings-gear']")?.focus() }) }, [])

  const pick = (id: string) => openSettings(id, null, { replace: !sheet })
  const nav = { task: route.task ?? undefined, go: (task?: string) => openSettings(current?.section.id ?? null, task ?? null) }
  const up = () => (route.task ? upInSettings(current?.section.id ?? null) : upInSettings(null))
  const onKeyList = (e: React.KeyboardEvent) => {
    if (sheet || (e.key !== 'ArrowDown' && e.key !== 'ArrowUp')) return
    const i = all.findIndex((v) => v.section.id === current?.section.id)
    const n = all[Math.min(all.length - 1, Math.max(0, i + (e.key === 'ArrowDown' ? 1 : -1)))]
    if (!n || n === all[i]) return
    e.preventDefault()
    pick(n.section.id)
    window.requestAnimationFrame(() => document.querySelector<HTMLElement>(`[data-testid='settings-row-${n.section.id}']`)?.focus())
  }

  const wide = !!route.task && !!current?.section.wide?.(route.task)
  const title = wide ? t('limits.title') : sheet && level2 && current ? titleOf(current.section) : t('settings.title')
  const grey = current && current.state !== 'show' ? current.state.grey || t('settings.only_admin') : null
  return (
    <div className="settings-back" data-testid="settings-scrim" onMouseDown={(e) => { if (e.target === e.currentTarget) closeSettings() }}>
      <Modal bare title={t('settings.title')} className="settings-dialog" initialFocus={titleRef} canEscape={() => {
        if (document.querySelector('.tour')) return false // the tour is on top: its Escape is the one that counts
        if (route.task) { up(); return false }
        return true
      }} onClose={closeSettings}>
        <header className="settings-head">
          {(wide || (sheet && level2)) && <button type="button" className="settings-back-btn" onClick={up} aria-label={route.task ? t('settings.back_to_section', { section: current ? titleOf(current.section) : '' }) : t('settings.back_to_list')}><svg viewBox="0 0 16 16" width="18" height="18" aria-hidden="true"><path d="M10 3L5 8l5 5" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" /></svg></button>}
          <h2 ref={titleRef} tabIndex={-1} className="settings-title">{title}{wide && current && <small className="hint-text"> {titleOf(current.section)}</small>}</h2>
          <button type="button" className="modal-close" onClick={closeSettings} aria-label={t('settings.close')}><svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path d="M3 3l10 10M13 3L3 13" stroke="currentColor" strokeWidth="2" strokeLinecap="round" /></svg></button>
        </header>
        {recording && status && <RecBar status={status} />}
        <div className="settings-body" data-level={level2 ? '2' : '1'} data-wide={wide ? '' : undefined}>
          {(!sheet || !level2) && !wide && (
            <nav className="settings-list" aria-label={t('settings.sections')} onKeyDown={onKeyList} data-testid="settings-list">
              {groups.map((g) => (
                <div key={g.group} role="group" aria-label={groupTitle(g.group)}>
                  <h3 className="settings-group">{groupTitle(g.group)}</h3>
                  {g.items.map((v) => <Row key={v.section.id} v={v} c={c} sheet={sheet} selected={v.section.id === current?.section.id} on={() => pick(v.section.id)} />)}
                </div>
              ))}
            </nav>
          )}
          {level2 && current && (
            <div className="settings-page" role="region" aria-label={titleOf(current.section)} data-testid="settings-page" data-section={current.section.id}>
              {!wide && <h3 className="settings-page-title">{titleOf(current.section)}</h3>}
              <div data-tour={current.section.tour ?? `settings-${current.section.id}`}>
                {grey && <p className="hint-text gate-why" id="settings-grey-why" role="note">{grey}</p>}
                <fieldset className="settings-fieldset" disabled={!!grey} aria-describedby={grey ? 'settings-grey-why' : undefined}>
                  {current.section.render(c, nav)}
                </fieldset>
              </div>
            </div>
          )}
        </div>
      </Modal>
    </div>
  )
}
