import { ReactNode, useCallback, useEffect, useRef, useState } from 'react'
import { Status } from '../api'
import { t, tr } from '../i18n'
import { useMoreBelow } from './moreBelow'
import { checkGoto, GotoCheck, startGoto, type GotoOffset, Visibility } from './skyApi'

/**
 * The foot of the object card: Go to, and the confirmation that replaces it (ADR 0070, milestone I3b of the sky plan). The page never moves the mount by itself:
 * a press asks the server what the Go to WOULD do (`check_only`, which moves nothing), the answer is shown in words, and only the second press sends the real
 * request. Cancel lies on the rectangle of Go to; the button that moves is the row below it, so a second tap in the same place can only cancel. Its words say what
 * will happen, and an unusual move arms for 1.5 s and shows it. Near the Sun the way past is a tick that asks the server for a one-use ticket (60 s), kept in
 * memory only and counted down on screen; when it ends the tick clears and the button greys.
 */

export interface Why { key: string; text: ReactNode; fix?: 'aim' | 'site' }

const ARM_MS = 500, ARM_MS_UNUSUAL = 1500
const IDLE_CLOSE_MS = 30_000

type Phase =
  | { s: 'idle' }
  | { s: 'asking' }
  | { s: 'ask'; a: GotoCheck }
  | { s: 'sending'; a: GotoCheck }
  | { s: 'late'; message: string }
  | { s: 'failed'; message: string; notFound: boolean }
  | { s: 'timed_out' }

const coordText = (a: GotoCheck) => {
  const h = Math.floor(a.ra_hours), m = Math.floor((a.ra_hours - h) * 60), s = Math.round(((a.ra_hours - h) * 60 - m) * 60)
  const sec = s === 60 ? 59 : s
  const sign = a.dec_deg < 0 ? '−' : '+', d = Math.abs(a.dec_deg), dd = Math.floor(d), dm = Math.floor((d - dd) * 60)
  return { ra: `${String(h).padStart(2, '0')}h ${String(m).padStart(2, '0')}m ${String(sec).padStart(2, '0')}s`, dec: `${sign}${String(dd).padStart(2, '0')}° ${String(dm).padStart(2, '0')}′` }
}

/** What to do about a refusal, by the reason the server gave: one sentence, and where the way on is. */
function hintFor(key: string | undefined): { text: string; fix?: 'aim' | 'site' } {
  switch (key) {
    case 'error.no_mount_connected': return { text: t('sky.ask.hint_connect'), fix: 'aim' }
    case 'error.the_pi_s_clock_is_not_2': return { text: t('sky.ask.hint_clock'), fix: 'site' }
    case 'error.goto.near_the_sun': case 'error.goto.point_near_the_sun': return { text: t('sky.ask.hint_sun') }
    case 'error.goto.point_below_the_horizon': case 'error.is_below_the_horizon_altitude_degrees': return { text: t('sky.ask.hint_below') }
    default: return { text: t('sky.ask.hint_other'), fix: undefined }
  }
}

export function GotoFoot({ id, name, why, status, vis, toAim, openSite, offset, plain }: { offset?: GotoOffset; /** an outlined button: the screen's one filled one is elsewhere (the run bar) */ plain?: boolean; id: string; name: string; why: Why | null; status: Status | null; vis: Visibility | null | undefined; toAim: () => void; openSite: () => void }) {
  const [phase, setPhase] = useState<Phase>({ s: 'idle' })
  const [ticket, setTicket] = useState<{ id: string; until: number } | null>(null) // memory only: never written anywhere
  const [asking, setAsking] = useState(false) // the tick asked the server for a ticket
  const [expired, setExpired] = useState(false)
  const [left, setLeft] = useState(0)
  const [idleLeft, setIdleLeft] = useState(Math.round(IDLE_CLOSE_MS / 1000))
  const [armed, setArmed] = useState(false)
  const [early, setEarly] = useState(0)
  const cancel = useRef<HTMLButtonElement>(null)
  const closeBtn = useRef<HTMLButtonElement>(null)
  const touched = useRef(Date.now())
  const askRef = useMoreBelow()
  const ask = phase.s === 'ask' || phase.s === 'sending' ? phase.a : null
  const sunKind = !!ask && ask.would === 'refuse' && ask.kind === 'sun' && !!ask.near_sun

  const reset = useCallback(() => { setPhase({ s: 'idle' }); setTicket(null); setExpired(false); setArmed(false); setAsking(false) }, [])
  // another object, another card: nothing carries over
  useEffect(() => { reset() }, [id, offset?.offset_east_arcmin, offset?.offset_north_arcmin, reset])
  // a Go to that began (by anyone) ends the question
  const moving = !!status?.goto
  useEffect(() => { if (moving && phase.s === 'ask') reset() }, [moving]) // eslint-disable-line react-hooks/exhaustive-deps

  const open = async () => {
    setPhase({ s: 'asking' })
    const r = await checkGoto(id, offset)
    if (!r.ok) { setPhase({ s: 'failed', message: r.message, notFound: r.notFound }); return }
    touched.current = Date.now()
    setPhase({ s: 'ask', a: r.value })
  }

  // focus goes to Cancel (or Close), the safe one
  useEffect(() => {
    if (phase.s === 'ask') (ask?.would === 'refuse' ? closeBtn : cancel).current?.focus({ preventScroll: true })
  }, [phase.s]) // eslint-disable-line react-hooks/exhaustive-deps

  // arming: the button that moves is not live at once, and says so; near the Sun it starts when the ticket is in hand
  const unusual = !!ask && (ask.kind !== 'ok' && ask.kind !== 'trackoff' || (vis != null && ask.alt_deg < vis.limit_deg))
  const armKey = phase.s === 'ask' && ask?.would === 'go' ? `go:${unusual}` : phase.s === 'ask' && sunKind && ticket ? `sun:${ticket.id}` : ''
  useEffect(() => {
    setArmed(false)
    if (!armKey) return
    const h = window.setTimeout(() => setArmed(true), unusual || armKey.startsWith('sun') ? ARM_MS_UNUSUAL : ARM_MS)
    return () => window.clearTimeout(h)
  }, [armKey]) // eslint-disable-line react-hooks/exhaustive-deps

  // the ticket's clock
  useEffect(() => {
    if (!ticket) return
    const tick = () => {
      const s = Math.ceil((ticket.until - Date.now()) / 1000)
      if (s <= 0) { setTicket(null); setExpired(true); setLeft(0) } else setLeft(s)
    }
    tick()
    const h = window.setInterval(tick, 500)
    return () => window.clearInterval(h)
  }, [ticket])

  // the box does not close while it is being read: 30 s without a touch, a scroll or a key, and not at all near the Sun (the ticket decides there).
  // A page that is hidden (another window, another tab) does not burn the time: the count starts again when it is shown.
  useEffect(() => {
    if (phase.s !== 'ask' || sunKind) return
    const onVis = () => { touched.current = Date.now() }
    document.addEventListener('visibilitychange', onVis)
    const h = window.setInterval(() => {
      if (document.hidden) { touched.current = Date.now(); return }
      const s = Math.ceil((IDLE_CLOSE_MS - (Date.now() - touched.current)) / 1000)
      setIdleLeft(Math.max(s, 0))
      if (s <= 0) { reset(); setPhase({ s: 'timed_out' }) }
    }, 1000)
    return () => { window.clearInterval(h); document.removeEventListener('visibilitychange', onVis); setIdleLeft(Math.round(IDLE_CLOSE_MS / 1000)) }
  }, [phase.s, sunKind, reset])

  const tickSun = async (on: boolean) => {
    if (!on) { setTicket(null); setExpired(false); return }
    setAsking(true); setExpired(false)
    const r = await checkGoto(id, offset) // a fresh answer, a fresh ticket valid from now
    setAsking(false)
    if (!r.ok) { setPhase({ s: 'late', message: r.message }); return }
    if (r.value.near_sun) setTicket({ id: r.value.near_sun.ticket, until: Date.now() + r.value.near_sun.expires_s * 1000 })
    else setPhase({ s: 'ask', a: r.value }) // the Sun is no longer the reason: the answer is the new one
  }

  const send = async () => {
    if (!ask) return
    const used = sunKind ? ticket?.id : undefined
    setTicket(null) // a ticket is spent by any try
    setPhase({ s: 'sending', a: ask })
    const r = await startGoto(id, used, offset)
    if (r.ok) { reset(); return }
    if (r.ticketInvalid) { setExpired(true); setPhase({ s: 'ask', a: ask }); return }
    setPhase({ s: 'late', message: r.message })
  }

  const early1 = () => setEarly((n) => n + 1)
  const touch = () => { touched.current = Date.now() }

  const nm = name
  const idleBtn = (
    <button type="button" className={plain ? 'wide sky-go' : 'primary wide sky-go'} data-tour="sky-card" data-testid="sky-goto" aria-disabled={why || phase.s === 'asking' ? 'true' : undefined} aria-describedby={why ? `sky-why-${why.key}` : undefined}
      onClick={() => { if (!why && phase.s !== 'asking') void open() }}>{phase.s === 'asking' ? t('sky.ask.asking') : t('sky.goto.button')}</button>
  )

  // the confirmation
  if (ask || phase.s === 'late') {
    const sending = phase.s === 'sending'
    if (phase.s === 'late') {
      return (
        <div className="sky-foot" data-testid="sky-foot">
          <div className="sky-ask sky-ask-body" role="alert" data-testid="sky-ask-late">
            <b>{t('sky.ask.late_head', { name: nm })}</b>
            <p>{phase.message || t('sky.ask.late_unknown')}</p>
          </div>
          <div className="sky-actions">
            <button type="button" className="wide sky-go" data-testid="sky-ask-close" onClick={reset} ref={closeBtn} autoFocus>{t('sky.ask.close')}</button>
            <span />
          </div>
        </div>
      )
    }
    const a = ask!
    const co = coordText(a)
    const sep = Math.round(a.near_sun?.separation_deg ?? a.separation_sun_deg)
    const sunDown = vis ? vis.sun.alt_deg < 0 : null
    const alt = Math.round(a.alt_deg)
    const turn = a.turn_deg != null ? Math.round(a.turn_deg) : null
    // a flip: the sky distance can be a few degrees while the RA axis turns half a circle, so the axis' turn is what is said
    const turnText = a.flip && a.axis_turn ? t('sky.ask.turn_flip', { name: nm, deg: Math.round(a.axis_turn.ra_deg), ra: co.ra, dec: co.dec })
      : turn != null ? t('sky.ask.turn', { name: nm, deg: turn, ra: co.ra, dec: co.dec }) : t('sky.ask.turn_unknown', { name: nm, ra: co.ra, dec: co.dec })
    const labelled = `sky-ask-head`
    const refuse = a.would === 'refuse'
    const hint = hintFor(a.reason_key)
    const reasonText = refuse ? tr(a.reason_key, a.reason_params, a.reason ?? '') : ''
    let head: string, btn: string
    if (sunKind) { head = t('sky.ask.head_sun', { name: nm, sep }); btn = t('sky.ask.button_sun', { name: nm, sep }) }
    else if (refuse) { head = t('sky.ask.head_refuse', { name: nm }); btn = '' }
    else if (a.kind === 'user') { head = t('sky.ask.head_user', { name: nm }); btn = t('sky.ask.button_user') }
    else if (a.kind === 'leave') { head = t('sky.ask.head_leave', { name: nm }); btn = t('sky.ask.button_leave', { name: nm }) }
    else if (vis && alt < vis.limit_deg) { head = t('sky.ask.head_limit', { limit: Math.round(vis.limit_deg) }); btn = t('sky.ask.button_limit', { limit: Math.round(vis.limit_deg) }) }
    else { head = t('sky.ask.head_ok', { name: nm }); btn = t('sky.ask.button_ok', { name: nm }) }
    const live = refuse ? !!(sunKind && ticket && armed) : armed
    const facts = sunDown == null ? t('sky.ask.facts_nosun', { alt, sep }) : alt < (vis?.limit_deg ?? -999) ? t('sky.ask.facts_low', { alt, limit: Math.round(vis!.limit_deg), sep }) : sunDown ? t('sky.ask.facts_sun_down', { alt, sep }) : t('sky.ask.facts_sun_up', { alt, sep })
    return (
      <div className="sky-foot asking" data-testid="sky-foot" role="alertdialog" aria-labelledby={labelled} aria-describedby="sky-ask-text" onPointerDown={touch} onKeyDown={touch} onScrollCapture={touch} onFocus={touch}>
        <div className="sky-ask-body" onScroll={touch} tabIndex={-1} ref={askRef}>
          <b id={labelled} className={sunKind ? 'sky-ask-head bad' : 'sky-ask-head'} data-testid="sky-ask-head">{head}</b>
          {!refuse && <p className="hint-text sky-ask-safe" data-testid="sky-ask-safe">{t('sky.ask.nothing_moves')}</p>}
          <div id="sky-ask-text" data-testid="sky-ask-text">
            {/* near the Sun the heading already says how near and the warning says why: the server's refusal would only say both again */}
            {sunKind ? (
              <p className="sky-ask-danger" data-testid="sky-ask-danger">{t('sky.ask.sun_danger')}</p>
            ) : refuse ? (
              <>
                <p data-testid="sky-ask-reason" role="alert">{reasonText}</p>
                <p>{hint.text}</p>
              </>
            ) : null}
            {!refuse && (
              <>
                <p data-testid="sky-ask-turn">{turnText}</p>
                <p data-testid="sky-ask-facts">{facts}</p>
                {a.kind === 'trackoff' && <p>{t('sky.ask.trackoff')}</p>}
                {a.kind === 'leave' && <p>{t('sky.ask.leave')}</p>}
                {a.kind === 'user' && <p>{t('sky.ask.user')}</p>}
              </>
            )}
            {sunKind && <p>{turnText}</p>}
            {sunKind && a.near_sun && <p data-testid="sky-ask-facts">{t('sky.ask.facts_near', { alt })}</p>}
          </div>
        </div>
        {sunKind && (
          <div className="sky-ask-tick">
            <label className="sky-tick"><input type="checkbox" data-testid="sky-ask-tick" checked={!!ticket} disabled={asking || sending} onChange={(e) => { void tickSun(e.currentTarget.checked) }} /><span>{t('sky.ask.tick')}</span></label>
            <p className="hint-text" role="status" data-testid="sky-ask-ticket">{ticket ? t('sky.ask.ticket_left', { seconds: left }) : expired ? t('sky.ask.ticket_expired') : asking ? t('sky.ask.asking') : t('sky.ask.tick_hint')}</p>
          </div>
        )}
        <p className="hint-text sky-ready" role="status" key={early} data-testid="sky-ask-ready">{!refuse && !sunKind && idleLeft <= 10 ? t('sky.ask.closing', { seconds: idleLeft }) : !refuse && !live && !sending && !(sunKind && !ticket) ? t('sky.ask.arming') : ''}</p>
        <div className="sky-actions">
          {refuse && !sunKind ? (
            <>
              <button type="button" className="wide sky-go" data-testid="sky-ask-close" onClick={reset} ref={closeBtn}>{t('sky.ask.close')}</button>
              {hint.fix === 'aim' ? <button type="button" className="wide sky-go-2" onClick={() => { reset(); toAim() }}>{t('sky.goto.open_aim')}</button>
                : hint.fix === 'site' ? <button type="button" className="wide sky-go-2" onClick={() => { reset(); openSite() }}>{t('sky.nosite.open')}</button> : <span />}
            </>
          ) : (
            <>
              <button type="button" className="wide sky-go" data-testid="sky-ask-cancel" onClick={reset} ref={cancel} disabled={false}>{t('sky.ask.cancel')}</button>
              <button type="button" className={`${sunKind || (vis != null && alt < vis.limit_deg) ? 'danger' : 'primary'} wide sky-go-2 sky-confirm${live || sending ? '' : ' arming'}`} data-testid="sky-ask-confirm" data-armed={live ? '1' : '0'} aria-disabled={!live || sending ? 'true' : undefined}
                style={{ ['--arm-ms' as string]: `${unusual || sunKind ? ARM_MS_UNUSUAL : ARM_MS}ms` }}
                onClick={() => { if (!live || sending) { if (!sending) early1(); return } void send() }}>
                {sending ? t('sky.ask.asking') : btn}
              </button>
            </>
          )}
        </div>
      </div>
    )
  }

  // at rest: Go to, its row below for what the reason or the answer says
  return (
    <div className="sky-foot" data-testid="sky-foot">
      {phase.s === 'failed' && (
        <div className="needs sky-note" role="alert" data-testid="sky-ask-failed">
          <b>{phase.notFound ? t('sky.notfound.title') : t('sky.ask.failed', { name: nm })}</b>
          <p>{phase.notFound ? (id.startsWith('user:') ? t('sky.notfound.user') : t('sky.notfound.text')) : phase.message || t('sky.ask.late_unknown')}</p>
        </div>
      )}
      {phase.s === 'timed_out' && (
        <div className="sky-note" role="status" data-testid="sky-ask-timeout">
          <p className="hint-text">{t('sky.ask.timed_out', { name: nm, seconds: Math.round(IDLE_CLOSE_MS / 1000) })}</p>
          <button type="button" data-testid="sky-ask-again" onClick={() => { void open() }}>{t('sky.ask.again')}</button>
        </div>
      )}
      <div className="sky-actions">
        {idleBtn}
        {why ? (
          <div className="sky-why-row">
            <p className="gate-why hint-text sky-why" id={`sky-why-${why.key}`} role="note" data-testid="sky-goto-why">{why.text}</p>
            {why.fix === 'aim' && <button type="button" onClick={toAim}>{t('sky.goto.open_aim')}</button>}
            {why.fix === 'site' && <button type="button" onClick={openSite}>{t('sky.nosite.open')}</button>}
          </div>
        ) : <span />}
      </div>
    </div>
  )
}
