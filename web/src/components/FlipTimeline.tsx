import { useEffect, useState, useSyncExternalStore } from 'react'
import { api, FlipSearch, Status } from '../api'
import { offFraming, flipTimeline, FlipMemory, newMemory, remember, stripLabel, searchText, mmss, clock, framingMarker, setFramingMarker, Timeline, Step } from '../flipTimeline'
import { noun, profileOf } from '../profile'
import { Disclosure, ErrorLine, useAction } from './ui'
import { MeridianFlip, flipSummary } from './MeridianFlip'
import { t as tx } from '../i18n'
import { loadDeviceSettings, useDeviceSetting } from '../shell/device'
import type { TabId } from './StatusStrip'

/** The manual's section on the flip, and a web search for a person with a connection: the Pi may have none in the field, so the sentences in the list come first. */
export const MANUAL_URL = 'https://github.com/skyctl-space/skyctl/blob/main/docs/guide/aim.md#meridian-flip'
export const SEARCH_URL = 'https://www.google.com/search?q=' + encodeURIComponent('what is a meridian flip german equatorial mount')

// what the page saw of the flip and what the person hid live here, not in a component: the overlay is unmounted when the picture is (a selection, a
// reconnect), and a flip that was hidden must stay hidden when it comes back
let memory: FlipMemory = newMemory()
let seen = false
let dismissedKey: string | null = null

/** Remembers what the page saw of the flip, ticks while there is something to show, and keeps what was dismissed. */
export function useFlipTimeline(status: Status | null) {
  const [now, setNow] = useState(() => Date.now())
  const [, force] = useState(0)
  const at = Date.now()
  memory = remember(memory, status, at, !seen)
  if (status) seen = true
  const tl = flipTimeline(status, memory, at)
  const live = !!tl || memory.finishedAt != null
  useEffect(() => {
    if (!live) return
    const t = window.setInterval(() => setNow(Date.now()), 1000)
    return () => window.clearInterval(t)
  }, [live])
  void now // the tick re-renders so a finished flip leaves after its 30 s
  // the dismissal of a flip that has not ended carries over to its end (it is the same flip); a new flip is a new key
  useEffect(() => {
    if (dismissedKey === 'live' && tl && tl.key !== 'live') { dismissedKey = tl.key; force((n) => n + 1) }
    else if (dismissedKey === 'live' && !tl) { dismissedKey = null; force((n) => n + 1) }
  }, [tl?.key]) // eslint-disable-line react-hooks/exhaustive-deps
  const shown = tl && tl.key !== dismissedKey ? tl : null
  return { tl: shown, raw: tl, dismiss: () => { if (tl) { dismissedKey = tl.key; force((n) => n + 1) } }, memory, now: at }
}

// the abort question is asked on the Aim tab; the pill's own Abort flip (wide screens) opens it there
let abortOpen = false
const abortListeners = new Set<() => void>()
const setAbortOpen = (v: boolean) => { if (abortOpen !== v) { abortOpen = v; abortListeners.forEach((l) => l()) } }
const useAbortOpen = () => useSyncExternalStore((l) => { abortListeners.add(l); return () => { abortListeners.delete(l) } }, () => abortOpen)

const answer = (a: string, extra: Record<string, unknown> = {}) => api('PUT', '/mount/flip/answer', { answer: a, ...extra })

/**
 * The flip pill (ADR 0078): fixed at the top of the picture, not a widget. One line that names the stage first with the dots as the progress; a tap opens the
 * Aim tab at the six steps. It has its own close button, hides itself when no flip is running, two minutes after a flip that did not finish (a flip that needs
 * the person stays until answered or closed), and carries Abort flip on a wide screen. Absent when there is no flip to show.
 */
export function FlipPill({ status, goto }: { status: Status | null; goto: (t: TabId) => void }) {
  const { tl, dismiss, memory } = useFlipTimeline(status)
  const marker = tl && (tl.view === 'failed' || tl.view === 'needs') ? framingMarker(status, memory.finishedAt ?? Date.now(), Date.now()) : null
  const markerKey = JSON.stringify(marker)
  useEffect(() => { setFramingMarker(marker) }, [markerKey]) // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => () => setFramingMarker(null), [])
  if (!tl || !status) return null
  const toSteps = () => goto('aim')
  return (
    <div className={`fpill ${tl.tone}`} data-testid="flip-strip" data-view={tl.view} data-step={tl.current + 1} role="group" aria-label={tx('fliptimeline.meridian_flip')}
      onPointerDown={(e) => e.stopPropagation()} onPointerUp={(e) => e.stopPropagation()} onPointerMove={(e) => e.stopPropagation()} onDoubleClick={(e) => e.stopPropagation()}>
      <button type="button" className="fp-main" data-testid="flip-strip-open" aria-label={stripLabel(tl)} title={tx('fliptimeline.meridian_flip_the_steps')} onClick={toSteps}>
        <span className="fdots" aria-hidden="true">{tl.steps.map((st) => <i key={st.id} className={st.state} />)}</span>
        <b className="fp-head">{tl.head}</b>
        {tl.aside && <span className="fp-aside">{tl.aside}</span>}
      </button>
      {status.flip_abortable && (
        <button type="button" className="fp-abort" data-testid="flip-pill-abort" onClick={() => { setAbortOpen(true); toSteps() }}>{tx('fliptimeline.abort_flip')}</button>
      )}
      <button type="button" className="fclose" data-testid="flip-strip-close" aria-label={tx('fliptimeline.close_the_timeline')} title={tx('fliptimeline.close_the_timeline')} onClick={dismiss}>
        <svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true" focusable="false"><path d="M2.5 2.5l7 7M9.5 2.5l-7 7" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" /></svg>
      </button>
    </div>
  )
}

const Mark = ({ state }: { state: Step['state'] }) => (
  <svg className={tx('fliptimeline.fmark_state', { state })} viewBox="0 0 20 20" width="20" height="20" aria-hidden="true" focusable="false">
    {state === 'done' && <><circle cx="10" cy="10" r="9" fill="var(--ok)" /><path d="M5.8 10.3l2.9 2.9 5.5-6" fill="none" stroke="var(--mark-ink, #0e0c0b)" strokeWidth="2.1" strokeLinecap="round" strokeLinejoin="round" /></>}
    {state === 'now' && <><circle cx="10" cy="10" r="9" fill="none" stroke="var(--accent)" strokeOpacity=".4" strokeWidth="2" /><circle cx="10" cy="10" r="5" fill="var(--accent)" /></>}
    {state === 'failed' && <><path d="M10 1.5L19 17.5H1z" fill="var(--warn)" strokeLinejoin="round" stroke="var(--warn)" strokeWidth="1.4" /><path d="M10 7.5v5M10 14.2v.5" stroke="var(--mark-ink, #0e0c0b)" strokeWidth="2" strokeLinecap="round" /></>}
    {state === 'todo' && <circle cx="10" cy="10" r="7" fill="none" stroke="var(--faint)" strokeWidth="2" />}
  </svg>
)

const STATE_WORD: Record<Step['state'], string> = { get done() { return tx('fliptimeline.done') }, get now() { return tx('fliptimeline.now') }, get todo() { return tx('fliptimeline.not_yet') }, get failed() { return tx('fliptimeline.did_not_finish') } }

/**
 * The search that D draws: the grid of looks round the aim (a diamond), the looks made so far in grey, the one the mount is at in the accent colour
 * with a ring. A picture only: the text under it says the same in words, so the drawing is hidden from a screen reader.
 */
export function SearchMap({ q }: { q: FlipSearch }) {
  const R = q.radius_deg + q.step_deg * 0.6
  const cur = q.look - 1
  return (
    <svg className="fmap" viewBox={`${-R} ${-R} ${2 * R} ${2 * R}`} width="132" height="132" aria-hidden="true" focusable="false" data-testid="flip-search-map">
      <circle cx="0" cy="0" r={q.radius_deg} fill="none" stroke="var(--line)" strokeWidth={q.step_deg * 0.06} strokeDasharray={`${q.step_deg * 0.2} ${q.step_deg * 0.2}`} />
      {q.offsets.map(([x, y], i) => i === cur
        ? <g key={i}><circle cx={x} cy={-y} r={q.step_deg * 0.42} fill="none" stroke="var(--accent)" strokeWidth={q.step_deg * 0.08} /><circle cx={x} cy={-y} r={q.step_deg * 0.2} fill="var(--accent)" /></g>
        : <circle key={i} cx={x} cy={-y} r={q.step_deg * 0.13} className={i < cur ? 'seen' : 'next'} />)}
      <path d={`M0 ${-q.step_deg * 0.34}L${q.step_deg * 0.34} 0 0 ${q.step_deg * 0.34} ${-q.step_deg * 0.34} 0z`} fill="var(--fg)" />
    </svg>
  )
}

function Link({ href, children, external }: { href: string; children: React.ReactNode; external?: boolean }) {
  return (
    <a className="flink" href={href} target="_blank" rel="noopener noreferrer">
      {children}
      {external && <svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true" focusable="false"><path d="M5 2H2.5A.5.5 0 002 2.5v7a.5.5 0 00.5.5h7a.5.5 0 00.5-.5V7M7 2h3v3M10 2L5.5 6.5" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" /></svg>}
      {external && <span className="sr-only">{' '}{tx('fliptimeline.opens_in_a_new_tab')}</span>}
    </a>
  )
}

const signed = (v: number) => `${v >= 0 ? '+' : '−'}${Math.abs(Math.round(v))}`

/** What the person has to do, in one line (the "You:" line of the Aim tab), and how loud it is. */
function youOf(status: Status, tl: Timeline): { tone: 'ok' | 'warn' | 'bad'; text: string } | null {
  const body = noun(profileOf(status))
  const help = status.flip_help
  if (tl.view === 'needs' && help) {
    const reason = help.reason === 'not_turned_over' ? 'not_turned_over' : help.reason
    return { tone: 'bad', text: `${tx(`fliptimeline.needs_${reason}`, { body })} ${help.recording_paused ? tx('fliptimeline.needs_state_paused') : tx('fliptimeline.needs_state_off')}` }
  }
  if (status.flip_ask) return null // the question has its own box
  if (tl.view === 'armed') {
    if (tl.current >= 1) return { tone: 'warn', text: tx('fliptimeline.you_cables') }
    return { tone: 'ok', text: status.mount?.flip_jump ? tx('fliptimeline.you_nothing_clock') : tx('fliptimeline.you_first_flip', { body }) }
  }
  if (tl.view === 'running') {
    const f = status.flip
    if (f?.waiting?.reason === 'cloud') return { tone: 'warn', text: tx('fliptimeline.you_cloud', { body }) }
    if (f?.phase === 'searching' || f?.phase === 'settling') return { tone: 'ok', text: tx('fliptimeline.you_finding') }
    if (f?.phase === 'centring' || f?.phase === 're-centring' || f?.phase === 'nudging' || f?.phase === 'recalibrating') return { tone: 'ok', text: tx('fliptimeline.you_nothing') }
    return { tone: 'ok', text: tx('fliptimeline.you_turning') }
  }
  if (tl.view === 'done') {
    const lr = status.capture.last_resume
    const fr = (status.last_flip as { framing?: { error_px?: number | null; tolerance_px?: number; asked?: boolean } | null } | null | undefined)?.framing
    const off = fr?.asked && fr.error_px != null && fr.error_px > (fr.tolerance_px ?? 30)
    if (lr && lr.after === 'flip') {
      const gap = lr.gap_s >= 60 ? tx('recordtab.dur_min_s', { m: Math.floor(lr.gap_s / 60), s: Math.round(lr.gap_s % 60) }) : tx('recordtab.dur_s', { s: Math.round(lr.gap_s) })
      return { tone: off ? 'warn' : 'ok', text: tx(off ? 'fliptimeline.you_done_off' : 'fliptimeline.you_done_resumed', { burst: lr.burst, gap, px: Math.round(fr?.error_px ?? 0) }) }
    }
    return { tone: off ? 'warn' : 'ok', text: off ? tx('fliptimeline.you_done_off_norec', { body, px: Math.round(fr?.error_px ?? 0) }) : tx('fliptimeline.you_nothing') }
  }
  return null
}

const HELP_ORDER = ['flip_again', 'resume', 'search_again', 'keep_waiting']
const HELP_LABEL: Record<string, () => string> = {
  flip_again: () => tx('fliptimeline.act_flip_again'), resume: () => tx('fliptimeline.act_resume'), search_again: () => tx('fliptimeline.act_search_again'), keep_waiting: () => tx('fliptimeline.act_keep_waiting'),
}

/**
 * The six steps with what you have to do first, on the Aim tab while a flip is armed, runs, ended badly or needs you (decision 15): the "You:" line, the
 * question (with its countdown) or the needs-you buttons, Abort flip with its one question, then the steps. Shown from the flip's own timeline, so a pill that
 * was closed does not take the buttons away.
 */
export function FlipSteps({ status }: { status: Status }) {
  const { raw: tl, now, memory } = useFlipTimeline(status)
  const { err, run, busy } = useAction()
  const asking = useAbortOpen()
  const body = noun(profileOf(status))
  useEffect(() => { if (!tl && abortOpen) setAbortOpen(false) }, [!!tl]) // eslint-disable-line react-hooks/exhaustive-deps
  if (!tl) return null
  const help = status.flip_help
  const ask = status.flip_ask
  const you = youOf(status, tl)
  const marker = tl.view === 'failed' ? framingMarker(status, memory.finishedAt, Date.now()) : null
  const recPaused = !!status.capture.paused
  const abortable = !!status.flip_abortable || !!help
  const left = help?.deadline_unix != null ? Math.max(0, help.deadline_unix - now / 1000) : null
  const acts = (help?.actions ?? []).filter((a) => HELP_LABEL[a]).sort((a, b) => HELP_ORDER.indexOf(a) - HELP_ORDER.indexOf(b))
  const abort = (recording?: 'leave_paused' | 'end') => run(async () => { await answer('abort', recording ? { recording } : {}); setAbortOpen(false) })
  return (
    <section className="flipaim" data-testid="flip-card" aria-label={tx('fliptimeline.meridian_flip_steps')}>
      <div className="bh"><h2>{tx('aimtab.meridian_flip')}</h2><span className="muted rs" data-testid="flip-words">{tl.words}</span></div>
      {tl.view === 'failed' && (
        <div className="flast" role="note">
          {tl.result && <p><b>{tl.result}</b></p>}
          <p>{marker ? tx('fliptimeline.put_the_body_where_the', { body }) : tx('fliptimeline.put_the_body_back_as', { body })}</p>
        </div>
      )}
      {you && (
        <div className={`you ${you.tone}`} role={tl.view === 'needs' ? 'alert' : 'status'} data-testid={tl.view === 'needs' ? 'flip-help' : 'flip-you'}>
          {tl.view !== 'needs' && <b>{tx('fliptimeline.you')}</b>}{tl.view !== 'needs' && ' '}{you.text}
          {tl.view === 'needs' && left != null && help && (
            <span className="dl warn" data-testid="flip-deadline">{tx('fliptimeline.tracking_ends_in', { time: mmss(left), clock: clock((help.deadline_unix ?? 0) * 1000) })}</span>
          )}
        </div>
      )}
      {ask && (
        <div className="you warn" role="alert" data-testid="flip-ask">
          <p>{tx('fliptimeline.ask_text', { body, px: Math.round(ask.px), dx: signed(ask.dx), dy: signed(ask.dy), tolerance: Math.round(ask.tolerance_px) })}</p>
          <p className="hint-text">{tx('fliptimeline.ask_timeout', { seconds: Math.ceil(ask.remaining_s) })}</p>
          <span className="cd" aria-hidden="true"><i style={{ width: `${Math.max(0, Math.min(100, (ask.remaining_s / 60) * 100))}%` }} /></span>
          <div className="btnrow tight">
            <button type="button" className="grow" data-testid="flip-ask-recentre" onClick={() => void run(() => answer('recentre'))}>{tx('fliptimeline.ask_recentre')}</button>
            <button type="button" className="grow primary" data-testid="flip-ask-resume" onClick={() => void run(() => answer('resume'))}>{tx('fliptimeline.ask_resume')}</button>
          </div>
        </div>
      )}
      {tl.view === 'needs' && acts.length > 0 && (
        <div className="grid4" data-testid="flip-help-actions">
          {acts.map((a) => (
            <button key={a} type="button" disabled={busy} data-testid={`flip-act-${a}`} className={a === 'resume' || a === 'flip_again' ? 'primary' : undefined}
              onClick={() => void run(() => answer(a))}>{a === 'resume' && help?.reason === 'not_turned_over' ? tx('fliptimeline.act_i_flipped_it') : HELP_LABEL[a]()}</button>
          ))}
        </div>
      )}
      {tl.view === 'running' && status.flip?.can_pause_search && (
        <button type="button" className="wide" data-testid="flip-pause-search" disabled={busy} onClick={() => void run(() => answer('pause_search'))}>{tx('fliptimeline.pause_search')}</button>
      )}
      {abortable && !asking && (
        <button type="button" className="wide dangero" data-testid="flip-abort" onClick={() => setAbortOpen(true)}>{help ? tx('fliptimeline.act_abort') : tx('fliptimeline.abort_flip')}</button>
      )}
      {abortable && asking && (
        <div className="you bad" role="alertdialog" aria-label={tx('fliptimeline.abort_question')} data-testid="flip-abort-ask">
          <p><b>{tx('fliptimeline.abort_question')}</b> {tx('fliptimeline.abort_stays')}</p>
          <div className="btnrow tight wrap">
            <button type="button" className="grow" data-testid="flip-abort-back" onClick={() => setAbortOpen(false)}>{tx('fliptimeline.abort_back')}</button>
            {recPaused
              ? <>
                  <button type="button" className="grow danger" disabled={busy} data-testid="flip-abort-leave" onClick={() => void abort('leave_paused')}>{tx('fliptimeline.abort_leave_paused')}</button>
                  <button type="button" className="grow danger" disabled={busy} data-testid="flip-abort-end" onClick={() => void abort('end')}>{tx('fliptimeline.abort_end_recording')}</button>
                </>
              : <button type="button" className="grow danger" disabled={busy} data-testid="flip-abort-yes" onClick={() => void abort()}>{tx('fliptimeline.abort_yes')}</button>}
          </div>
        </div>
      )}
      <ol className="ftl" aria-label={tx('fliptimeline.meridian_flip_steps')}>
        {tl.steps.map((st, i) => {
          const here = i === tl.current && tl.view !== 'done' || st.state === 'now' || st.state === 'failed'
          return (
            <li key={st.id} className={`fstep ${st.state}${here ? ' here' : ''}`} aria-current={here ? 'step' : undefined} data-step={st.id}>
              <Mark state={st.state} />
              <div className="fbody">
                <div className="frow">
                  <b>{st.title}</b>
                  {st.time && <span className="ftime">{st.time}</span>}
                </div>
                <span className="sr-only">{STATE_WORD[st.state]}. </span>
                <p className="hint-text fwhy">{st.why}</p>
                {st.note && <p className="hint-text fwhy" data-testid="flip-clock-note">{st.note}</p>}
                {st.extra && <p className="hint-text fwhy" data-testid="flip-jump-note">{st.extra}</p>}
                {here && st.sub && <p className="hint-text fwhy">{st.sub}</p>}
                {here && st.id === 'find' && tl.search && (
                  <div className="fsearch">
                    <SearchMap q={tl.search} />
                    <p className="fsearch-text" data-testid="flip-search-text">{searchText(tl.search)}</p>
                  </div>
                )}
                {here && (
                  <p className="flinks">
                    <Link href={MANUAL_URL}>{tx('fliptimeline.read_more')}</Link>
                    <Link href={SEARCH_URL} external>{tx('fliptimeline.search_the_web')}</Link>
                  </p>
                )}
              </div>
            </li>
          )
        })}
      </ol>
      {tl.view === 'running' && (
        <div className="btnrow tight"><button type="button" className="danger grow stopb" data-testid="flip-stop" onClick={() => void run(() => api('POST', '/mount/stop'))}>{tx('fliptimeline.stop')}</button></div>
      )}
      <ErrorLine error={err} />
    </section>
  )
}

/** Is there a flip for the Aim tab to show (the same one the pill follows, whether or not the pill was closed)? */
export function useFlipShown(status: Status | null): boolean {
  return !!useFlipTimeline(status).raw
}

/** The Aim tab while a flip runs (decision 15): the steps first, and the flip's own settings under them. */
export function FlipAim({ status, open, onToggle, openAuto, onAutoToggle }: { status: Status; open?: boolean; onToggle?: (o: boolean) => void; openAuto?: boolean; onAutoToggle?: (o: boolean) => void }) {
  // the Aim tab owns the open state of the two rows: switching the automatic flip on can bring the steps in, and the rows being edited must stay open
  return (
    <>
      <FlipSteps status={status} />
      <Disclosure tour="flip" title={tx('aimtab.meridian_flip')} summary={flipSummary(status)} open={open || undefined} onToggle={onToggle}>
        <MeridianFlip status={status} openAuto={openAuto} onAutoToggle={onAutoToggle} />
      </Disclosure>
    </>
  )
}

const MARK_KEY = 'rf.flipMarkGone'
void loadDeviceSettings([MARK_KEY])
/** The mark on the recording after a flip that went on off its framing (decision 23): stays until dismissed; the file notes keep the numbers. */
export function FlipMark({ status }: { status: Status }) {
  const off = offFraming(status)
  const [gone, setGone] = useDeviceSetting<string>(MARK_KEY, '')
  if (!off || gone === String(off.finished)) return null
  const lr = status.capture.last_resume
  const burst = lr && lr.after === 'flip' ? lr.burst : null
  return (
    <p className="flipmark" role="note" data-testid="flip-mark">
      <span>{burst != null ? tx('fliptimeline.mark_off_burst', { px: off.px, burst }) : tx('fliptimeline.mark_off', { px: off.px })}</span>
      <button type="button" className="quiet" onClick={() => setGone(String(off.finished))}>{tx('fliptimeline.mark_dismiss')}</button>
    </p>
  )
}
