import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import { api, Status, StorageInfo, reportError, useUiError } from '../api'
import { Message, messagesFor, Severity, useCalProblem, usePlanLaneProblem, useDismissed, usePlanProblem } from '../messages'
import { Saved } from '../saved'
import { fmtTime, t, tr } from '../i18n'
import { digestText, dismissMissed, isLost, useJournal, useStaleSeconds } from '../journal'
import { digestMissed, limitDigest } from '../journalDigest'
import { serverTime } from '../timeofday'
import { openSettings } from '../boxsettings/route'
import { useUpdates } from '../boxsettings/updates/store'
import { Badge, type BadgeTone } from './Badge'

/** The idle text of the bar (ADR 0078, section 4): the one sentence for the session, no countdown and nothing the strip or the vitals already say. A warning replaces it. */
function sessionText(status: Status | null, deepsky = false): string {
  const c = status?.capture
  if (!status || !c) return t('statusbar.ready')
  if (c.state === 'flushing') return t('statusbar.session_saving')
  if (c.paused && c.paused_reason === 'paused for the meridian flip') return t('statusbar.session_paused_flip')
  if (c.paused && c.paused_reason === 'paused for refocus') return t('statusbar.session_paused_refocus')
  if (c.paused) return t('statusbar.session_paused')
  if (c.state !== 'idle') return t('statusbar.session_recording')
  return status.camera ? t(deepsky ? 'statusbar.session_ready_night' : 'statusbar.session_ready') : t('statusbar.session_no_camera')
}

type Entry = { key: string; tone: Severity; text: string; detail?: string; action?: Message['action']; at?: string; dismiss: (() => void) | null }
// ok ties with info (the sort is stable, notices come first): an `ok` notice is news that leaves after OK_SEEN_MS, so a standing info message (saving to the
// internal storage) must not hide it for the whole time it is there
const RANK: Record<Severity, number> = { bad: 0, warn: 1, info: 2, ok: 2 }
/** A server notice keeps the tone of its level: error is bad, warning is warn, ok is ok, everything else (info) is info. */
export const noticeTone = (level: string): Severity => (level === 'error' ? 'bad' : level === 'warning' || level === 'warn' ? 'warn' : level === 'ok' ? 'ok' : 'info')
/** An `ok` notice is news, not a state: it leaves by itself once it has been on the bar this long. */
const OK_SEEN_MS = 8000

/**
 * One reserved line at the bottom for messages (errors, lost target, connection, advice about the drive and the plan), so showing or hiding one never
 * moves the controls. Tap it to read all of them (it opens upwards over the page, it does not push anything). The worst message leads; each can be
 * dismissed, and stays dismissed until its condition ends or changes (see messages.ts).
 */
export function StatusBar({ status, connected, storage, saved, onRecordTab, coolerOnScreen = false, onAction, deepsky, night }: { status: Status | null; connected: boolean; storage: StorageInfo | null; saved: Saved | null; onRecordTab: boolean; /** the Cooler box is on screen (the camera tab, deep-sky Equipment): what it says is not said again here */ coolerOnScreen?: boolean; onAction: (a: NonNullable<Message['action']>) => void; deepsky?: boolean; /** what the deep-sky bar says besides a message (deepsky/NightStatus.tsx) */ night?: { sentence: string | null; idle: ReactNode; end: ReactNode } }) {
  const [open, setOpen] = useState(false)
  const upd = useUpdates(true)
  const ins = upd?.install
  const badge: { tone: BadgeTone; text: string } | null = ins && ins.phase !== 'ended' ? { tone: 'run', text: t('updates.badge_installing', { version: ins.to ?? '' }) }
    : ins && ins.result === 'went_back' ? { tone: 'bad', text: t('updates.badge_went_back') }
    : upd?.pin.on ? { tone: 'plain', text: t('updates.badge_pinned') }
    : upd?.state === 'available' && upd.check.latest ? { tone: 'info', text: t('updates.badge_available', { latest: upd.check.latest }) } : null
  const [uiError, clearUiError, uiErrorAt, uiErrorCalm] = useUiError()
  // the time each page message first appeared (the server's notices carry their own): kept while the message stays, forgotten when it goes
  const seen = useRef(new Map<string, string>())
  const messages = messagesFor(status, storage, saved, usePlanProblem(), useCalProblem(), usePlanLaneProblem())
  const [dismissed, dismissMsg] = useDismissed(messages, !!status && !!storage)
  // things the user has to know about from the server stay until dismissed, newest first
  const notices = (status?.notices ?? []).filter((n) => !n.acked).reverse()
  const ack = (id?: number) => api('POST', '/notices/ack', id === undefined ? {} : { id }).catch((e) => reportError(e, t('statusbar.dismissing_the_message')))
  // an `ok` notice (warm-up done, a drive back) has been seen after a few seconds on the bar: it is acknowledged, so it never stays among the things that need you
  const okIds = notices.filter((n) => n.level === 'ok').map((n) => n.id).join(',')
  useEffect(() => {
    if (!okIds) return
    const timers = okIds.split(',').map((id) => window.setTimeout(() => void ack(Number(id)), OK_SEEN_MS))
    return () => timers.forEach((x) => window.clearTimeout(x))
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [okIds])
  // the connection (ADR 0054): the values on the page are old while the link is down, and what happened meanwhile is listed once it is back
  const journal = useJournal()
  const staleS = useStaleSeconds()
  const lost = !!status && isLost(journal, staleS)
  useEffect(() => { document.querySelector('.app')?.classList.toggle('stale', lost) }, [lost])
  // what happened meanwhile, as a few sentences (journalDigest.ts); the events with no sentence are not listed
  const digest = useMemo(() => digestMissed(journal.missed, journal.missedExtra, (iso) => fmtTime(new Date(iso))), [journal.missed, journal.missedExtra])
  const hasMissed = !journal.dismissed && !lost && (digest.length > 0 || journal.restarted)
  const away: Entry[] = [
    ...(lost ? [{ key: 'conn.lost', tone: 'warn' as const, text: t('journal.lost_text', { seconds: staleS }), detail: t('journal.lost_detail'), dismiss: null }] : []),
    ...(hasMissed ? [{ key: 'conn.away', tone: (journal.restarted ? 'warn' : 'info') as Severity, text: journal.restarted ? t('journal.away_restarted') : t('journal.away_digest', { count: digest.length }),
      detail: [journal.restarted ? t(digest.length > 0 ? 'journal.restarted_intro' : 'journal.restarted_nothing') : '', ...limitDigest(digest).shown.map(digestText), limitDigest(digest).more > 0 ? t('journal.and_n_more', { count: limitDigest(digest).more }) : ''].filter(Boolean).join('\n'),
      dismiss: dismissMissed }] : []),
  ]
  const entries: Entry[] = ([
    ...away,
    ...(uiError ? [{ key: 'ui', tone: (uiErrorCalm ? 'warn' : 'bad') as Severity, text: uiError, at: fmtTime(new Date(uiErrorAt)), dismiss: clearUiError }] : []),
    ...notices.map((n) => ({ key: `n${n.id}`, tone: noticeTone(n.level), text: tr(n.key, n.params, n.text), at: serverTime(n.at.slice(0, 5)), dismiss: () => void ack(n.id) })),
    ...messages.filter((m) => !dismissed(m) && (onRecordTab || !m.recordOnly) && !(coolerOnScreen && m.coolerBoxSays)).map((m) => ({ key: m.id, tone: m.severity, text: m.text, detail: m.detail, action: m.action, dismiss: m.fixed ? null : () => dismissMsg(m) })),
  ] as Entry[]).map((e) => {
    if (e.at) return e
    const at = seen.current.get(e.key) ?? fmtTime(new Date())
    seen.current.set(e.key, at)
    return { ...e, at }
  }).sort((a, b) => RANK[a.tone] - RANK[b.tone])
  for (const k of [...seen.current.keys()]) if (!entries.some((e) => e.key === k)) seen.current.delete(k)
  const first = entries[0]
  // the list closes with its last message: left open, the next message would open it by itself, over the page's buttons
  const empty = !first
  useEffect(() => { if (empty) setOpen(false) }, [empty])
  const tone = first?.tone ?? ''
  const text = !connected && !status ? t('statusbar.connecting_to_the_skyctl_server') : first?.text ?? ''
  const shownTone = !connected && !status ? 'warn' : tone
  const count = entries.length
  const done = (f: () => void) => () => { setOpen(false); f() }
  const act = (a: NonNullable<Message['action']>) => done(() => onAction(a))
  return (
    <div className={`sbar ${shownTone}${text ? ' has-msg' : ''}`} role="status" aria-live="polite">
      {text ? (
        <button type="button" className="sbar-btn" aria-expanded={open} data-open={open} aria-label={`${text}. ${count > 1 ? t('statusbar.count_messages', { count }) : ''}Tap to read all of it.`} onClick={() => setOpen(!open)}>
          <i aria-hidden="true" /><span aria-hidden="true">{text}</span>
          {shownTone === 'info' && night?.idle}
          {count > 1 && <b className="sbar-count" aria-hidden="true">{count}</b>}
          <svg className="sbar-chev" viewBox="0 0 16 16" width="18" height="18" aria-hidden="true" focusable="false"><path d="M3 10.5l5-5 5 5" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" /></svg>
        </button>
      ) : <span className="sbar-btn"><span className="sbar-idle">{night?.sentence ?? sessionText(status, deepsky)}</span>{night?.idle}</span>}
      {night?.end}
      {status?.version && <button type="button" className="sbar-ver sbar-ver-btn" data-testid="sbar-version" title={t('updates.corner_title')} aria-label={t('updates.corner_label', { version: status.version })} data-badge={badge ? badge.tone : undefined} onClick={() => openSettings('updates')}><span className="sbar-ver-num">v{status.version}</span>{badge && <Badge tone={badge.tone} data-testid="sbar-version-badge">{badge.text}</Badge>}</button>}
      {first?.action && <button type="button" className="sbar-dismiss sbar-action" onClick={act(first.action)}>{first.action.label}</button>}
      {first?.dismiss && <button type="button" className="sbar-dismiss" title={t('statusbar.hide_this_message_it_comes')} onClick={done(first.dismiss)}>{t('statusbar.dismiss')}</button>}
      {open && first && (
        <div className="sbar-pop">
          {entries.map((e) => (
            <div key={e.key} className={t('statusbar.sbar_msg_tone', { tone: e.tone })}>
              <p className={e.tone === 'bad' ? 'error' : e.tone === 'warn' ? 'warning' : e.tone === 'ok' ? 'ok' : 'note'}>{e.at && <b>{e.at} </b>}{e.text}</p>
              {e.detail && <p className="sbar-detail" style={{ whiteSpace: 'pre-line' }}>{e.detail}</p>}
              <div className="sbar-msg-actions">
                {e.action && <button type="button" className="link" onClick={act(e.action)}>{e.action.label}</button>}
                {e.dismiss && <button type="button" className="link" onClick={() => { if (entries.length <= 1) setOpen(false); e.dismiss?.() }}>{t('statusbar.dismiss')}</button>}
              </div>
            </div>
          ))}
        </div>
      )}
    </div>
  )
}
