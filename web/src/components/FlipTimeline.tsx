import { useEffect, useState } from 'react'
import { api, FlipSearch, Status } from '../api'
import { useCard, closeCard } from '../pictureCard'
import { flipTimeline, FlipMemory, newMemory, remember, stripLabel, searchText, mmss, framingMarker, setFramingMarker, Timeline, Step } from '../flipTimeline'
import { noun, profileOf } from '../profile'
import { ErrorLine, useAction } from './ui'
import { PictureCard } from './PictureCard'
import { Widget, HudApi } from './Hud'
import { t as tx } from '../i18n'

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
  return { tl: shown, dismiss: () => { if (tl) { dismissedKey = tl.key; force((n) => n + 1) } }, memory }
}

/**
 * The one Meridian flip overlay over the picture: a draggable widget (the same one the recording, guiding and mount overlays are, so its place is
 * kept with theirs) whose one line names the flip first and says the next step with the dots as the progress; a tap opens the six steps in a card.
 * Absent when there is no flip to show. The card's close button and Escape put the card away and leave the overlay; "Hide this timeline" hides the
 * overlay for this flip (a new flip shows it again).
 */
export function FlipOverlay({ status, w, api }: { status: Status | null; w: ReturnType<HudApi['get']>; api: HudApi }) {
  const { tl, dismiss, memory } = useFlipTimeline(status)
  const marker = tl && tl.view === 'failed' ? framingMarker(status, memory.finishedAt, Date.now()) : null
  const markerKey = JSON.stringify(marker)
  useEffect(() => { setFramingMarker(marker) }, [markerKey]) // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => () => setFramingMarker(null), [])
  const [open, openIt, closeIt] = useCard('flip')
  useEffect(() => { if (open && !tl) closeIt() }, [open, !!tl]) // eslint-disable-line react-hooks/exhaustive-deps
  if (!tl || !status) return null
  const back = () => { closeIt(); (document.querySelector('[data-testid="flip-strip"]') as HTMLElement | null)?.focus() }
  return (
    <>
      <Widget id="flipbar" label={tx('hud.meridian_flip')} w={{ ...w, min: true }} api={api} onTap={() => (open ? back() : openIt())} testId="flip-strip" expanded={open} ariaLabel={stripLabel(tl, open)}
        className={`flipw ${tl.tone}`} attrs={{ 'data-view': tl.view, 'data-step': tl.current + 1, 'aria-haspopup': 'dialog', title: tx('fliptimeline.meridian_flip_the_steps') }}
        mini={<>
          <span className="fdots" aria-hidden="true">{tl.steps.map((st) => <i key={st.id} className={st.state} />)}</span>
          <span className="fwords">{tl.head}</span>
          {tl.elapsed_s != null && <span className="ftimer">{mmss(tl.elapsed_s)}</span>}
          {tl.view !== 'running' && (
            <button type="button" className="fclose" data-nodrag="1" data-testid="flip-strip-close" aria-label={tx('fliptimeline.close_the_timeline')} title={tx('fliptimeline.close_the_timeline')}
              onClick={(e) => { e.stopPropagation(); dismiss(); closeCard('flip') }}>
              <svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true" focusable="false"><path d="M2.5 2.5l7 7M9.5 2.5l-7 7" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" /></svg>
            </button>
          )}
          <svg className={`fchev${open ? ' up' : ''}`} viewBox="0 0 12 12" width="14" height="14" aria-hidden="true"><path d="M2 4l4 4 4-4" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" /></svg>
        </>} />
      {open && <FlipCard status={status} tl={tl} ring={!!marker} onClose={back} dismiss={() => { dismiss(); closeCard('flip') }} />}
    </>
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

const STATE_WORD: Record<Step['state'], string> = { get done() { return tx('fliptimeline.done') }, now: 'Now', get todo() { return tx('fliptimeline.not_yet') }, get failed() { return tx('fliptimeline.did_not_finish') } }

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

function FlipCard({ status, tl, ring, onClose, dismiss }: { status: Status; tl: Timeline; ring: boolean; onClose: () => void; dismiss: () => void }) {
  const { err, run } = useAction()
  const body = noun(profileOf(status))
  const running = tl.view === 'running'
  return (
    <PictureCard id="flip" home="left" title={tx('fliptimeline.flip')} label={tx('fliptimeline.meridian_flip_steps')} testId="flip-card" onClose={onClose}>
      {tl.view === 'failed' && (
        <div className="flast" role="note">
          {tl.result && <p><b>{tl.result}</b></p>}
          <p>{ring ? tx('fliptimeline.put_the_body_where_the', { body }) : tx('fliptimeline.put_the_body_back_as', { body })}</p>
        </div>
      )}
      {status.flip_help && (
        <div className="flast" role="alert" data-testid="flip-help"><p><b>{tx(`fliptimeline.help_${status.flip_help.reason}`)}</b></p></div>
      )}
      {status.flip_ask && (
        <div className="flast" role="alert" data-testid="flip-ask">
          <p><b>{tx('fliptimeline.ask_text', { body, px: Math.round(status.flip_ask.px), dx: signed(status.flip_ask.dx), dy: signed(status.flip_ask.dy), tolerance: Math.round(status.flip_ask.tolerance_px) })}</b></p>
          <p className="hint-text">{tx('fliptimeline.ask_timeout', { seconds: Math.ceil(status.flip_ask.remaining_s) })}</p>
          <div className="btnrow tight">
            <button type="button" className="grow" data-testid="flip-ask-resume" onClick={() => void run(() => api('PUT', '/mount/flip/answer', { answer: 'resume' }))}>{tx('fliptimeline.ask_resume')}</button>
            <button type="button" className="grow" data-testid="flip-ask-recentre" onClick={() => void run(() => api('PUT', '/mount/flip/answer', { answer: 'recentre' }))}>{tx('fliptimeline.ask_recentre')}</button>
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
      {tl.view === 'armed' && <p className="hint-text">{tx('fliptimeline.nothing_moves_yet_switch_off')}</p>}
      <div className="btnrow tight">
        {running && <button type="button" className="danger grow" onClick={() => void run(() => api('POST', '/mount/stop'))}>{tx('fliptimeline.stop')}</button>}
        <button type="button" className="grow" onClick={dismiss}>{tx('fliptimeline.hide_this_timeline')}</button>
      </div>
      <ErrorLine error={err} />
    </PictureCard>
  )
}
