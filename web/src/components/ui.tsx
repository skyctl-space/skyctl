import type { Status } from '../api'
import { InputHTMLAttributes, ReactNode, useEffect, useId, useRef, useState } from 'react'
import { t, rich, fmtNumber, parseNumber } from '../i18n'
import { formatTime } from '../timeofday'

/** A small popover: open state, a ref for the box that holds button and sheet, closes on a tap outside and on Escape (focus returns to the button). */
export function usePopover() {
  const [open, setOpen] = useState(false)
  const box = useRef<HTMLDivElement>(null)
  const button = useRef<HTMLButtonElement>(null)
  useEffect(() => {
    if (!open) return
    const away = (e: Event) => { if (!box.current?.contains(e.target as Node)) setOpen(false) }
    const esc = (e: KeyboardEvent) => { if (e.key === 'Escape') { setOpen(false); button.current?.focus() } }
    document.addEventListener('pointerdown', away)
    document.addEventListener('keydown', esc)
    return () => { document.removeEventListener('pointerdown', away); document.removeEventListener('keydown', esc) }
  }, [open])
  return { open, setOpen, box, button }
}

/** Runs an async action, reporting failures inline. */
/** While a device list came back empty, look again every few seconds (a camera plugged in after the page opened). Only while the page is shown. */
export function useAgainWhileEmpty(empty: boolean, look: () => void) {
  const latest = useRef(look)
  latest.current = look
  useEffect(() => {
    if (!empty) return
    const timer = window.setInterval(() => { if (!document.hidden) latest.current() }, 4000)
    return () => window.clearInterval(timer)
  }, [empty])
}

export function useAction() {
  const [err, setErr] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const run = async (f: () => Promise<unknown>) => {
    setBusy(true)
    try {
      await f()
      setErr(null)
    } catch (e) {
      setErr((e as Error).message)
    } finally {
      setBusy(false)
    }
  }
  return { err, busy, run }
}

/** A titled block inside a tab. Sections are separated by whitespace and a hairline, never nested in cards. */
export function Section({ title, children, error, aside }: { title?: string; children: ReactNode; error?: string | null; aside?: ReactNode }) {
  return (
    <section className="sec">
      {(title || aside) && (
        <div className="sec-head">
          {title && <h2>{title}</h2>}
          {aside}
        </div>
      )}
      {children}
      <ErrorLine error={error} />
    </section>
  )
}

export function ErrorLine({ error }: { error?: string | null }) {
  return error ? <div className="err" role="alert">{error}</div> : null
}

/** Label above its control, so a 390 px screen never squeezes either. */
export function Field({ label, children, hint }: { label: string; children: (id: string) => ReactNode; hint?: ReactNode }) {
  const id = useId()
  return (
    <div className="field">
      <label htmlFor={id}>{label}</label>
      {children(id)}
      {hint && <div className="hint-text">{hint}</div>}
    </div>
  )
}

/** On/off switch (native checkbox underneath, so keyboard and screen readers just work). */
export function Switch({ checked, onChange, label, hint, disabled, describedBy }: { checked: boolean; onChange: (v: boolean) => void; label: string; hint?: ReactNode; disabled?: boolean; /** id of the line that says why this is greyed */ describedBy?: string }) {
  return (
    <label className={`switch ${disabled ? 'is-disabled' : ''}`}>
      <input type="checkbox" role="switch" checked={checked} disabled={disabled} aria-describedby={disabled ? describedBy : undefined} onChange={(e) => onChange(e.target.checked)} />
      <span className="sw-text">
        <span className="sw-label">{label}</span>
        {hint && <span className="hint-text">{hint}</span>}
      </span>
      <span className="sw-track" aria-hidden="true"><span className="sw-knob" /></span>
    </label>
  )
}

/**
 * A small set of mutually exclusive choices, shown all at once. An option that does not apply is greyed (still readable) and its reason
 * is said once per group under it: "Disc edge and Full disc are off: ...". Every greyed option points at its line with aria-describedby.
 */
export function Segmented<T extends string>({ value, options, onChange, label, disabled }: { value: T; options: { id: T; label: string; /** A badge after the label (Beta); the accessible name stays the label's words and the badge's */ badge?: ReactNode; /** Why this option does not apply now. Options with the same text share one line. */ off?: string | null }[]; onChange: (v: T) => void; label: string; disabled?: boolean }) {
  const uid = useId()
  const reasons: { text: string; labels: string[] }[] = []
  options.forEach((o) => {
    if (!o.off) return
    const r = reasons.find((x) => x.text === o.off)
    if (r) r.labels.push(o.label); else reasons.push({ text: o.off, labels: [o.label] })
  })
  const lineId = (text: string) => `${uid}-why-${reasons.findIndex((r) => r.text === text)}`
  return (
    <>
      <div className="seg" role="radiogroup" aria-label={label}>
        {options.map((o) => (
          <button key={o.id} type="button" role="radio" aria-checked={value === o.id} aria-describedby={o.off ? lineId(o.off) : undefined} disabled={disabled || !!o.off} className={value === o.id ? 'on' : ''} onClick={() => onChange(o.id)}>
            {o.label}{o.badge && <> {o.badge}</>}
          </button>
        ))}
      </div>
      {reasons.map((r) => <div key={r.text} id={lineId(r.text)} className="gate-why hint-text" role="note">{rich('ui.off', { labels: r.labels.join(t('ui.and_join')), text: r.text, count: r.labels.length })}</div>)}
    </>
  )
}

export type Tone = 'ok' | 'warn' | 'bad' | 'info' | 'off' | 'rec' | 'paused'
/** A state mark that differs in shape as well as colour: check in a circle (ok), triangle (warn), diamond (bad), ring (info, off), dot (recording). */
export function ToneIcon({ tone, size = 14 }: { tone: Tone; size?: number }) {
  return (
    <svg className={t('ui.tone_icon_t_tone', { tone })} viewBox="0 0 16 16" width={size} height={size} aria-hidden="true" focusable="false">
      {tone === 'ok' && <><circle cx="8" cy="8" r="7" fill="currentColor" /><path d="M4.6 8.2l2.4 2.4 4.4-5" fill="none" stroke="var(--mark-ink, #0e0c0b)" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round" /></>}
      {tone === 'warn' && <><path d="M8 1.5L15 14H1z" fill="currentColor" strokeLinejoin="round" stroke="currentColor" strokeWidth="1.2" /><path d="M8 6v4M8 11.6v.4" stroke="var(--mark-ink, #0e0c0b)" strokeWidth="1.8" strokeLinecap="round" /></>}
      {tone === 'bad' && <><path d="M8 .8L15.2 8 8 15.2.8 8z" fill="currentColor" /><path d="M5.6 5.6l4.8 4.8M10.4 5.6l-4.8 4.8" stroke="var(--mark-ink, #0e0c0b)" strokeWidth="1.8" strokeLinecap="round" /></>}
      {tone === 'info' && <><circle cx="8" cy="8" r="6.2" fill="none" stroke="currentColor" strokeWidth="1.8" /><path d="M8 7.2v4M8 4.9v.2" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" /></>}
      {tone === 'off' && <circle cx="8" cy="8" r="6" fill="none" stroke="currentColor" strokeWidth="1.8" />}
      {tone === 'rec' && <circle cx="8" cy="8" r="6" fill="currentColor" />}
      {tone === 'paused' && <path d="M4.5 2.5v11M11.5 2.5v11" stroke="currentColor" strokeWidth="3.2" strokeLinecap="round" />}
    </svg>
  )
}

/** Native <details>: collapsed by default, with a one-line summary of the current setting. */
export function Disclosure({ title, summary, children, open, onToggle, tour }: { title: string; summary?: ReactNode; children: ReactNode; open?: boolean; onToggle?: (o: boolean) => void; /** the guided tour's name for this section (`data-tour`) */ tour?: string }) {
  return (
    <details className="disc" data-tour={tour} open={open} onToggle={onToggle ? (e) => onToggle((e.currentTarget as HTMLDetailsElement).open) : undefined}>
      <summary>
        <span className="disc-title">{title}</span>
        {summary != null && <span className="disc-sum">{summary}</span>}
        <svg className="chev" viewBox="0 0 12 12" width="14" height="14" aria-hidden="true"><path d="M2 4l4 4 4-4" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" /></svg>
      </summary>
      <div className="disc-body">{children}</div>
    </details>
  )
}

export function Empty({ children }: { children: ReactNode }) {
  return <p className="empty">{children}</p>
}

export function RangeField({ label, value, min, max, step, show, onChange }: { label: string; value: number; min: number; max: number; step: number; show: string; onChange: (v: number) => void }) {
  const id = useId()
  return (
    <div className="ctl">
      <div className="ctl-head"><label htmlFor={id}>{label}</label><output htmlFor={id} className="ctl-val">{show}</output></div>
      <input id={id} type="range" min={min} max={max} step={step} value={value} onChange={(e) => onChange(parseFloat(e.target.value))} />
    </div>
  )
}

/** "about 14:32 (in 1 h 12 min)" for a time `seconds` from now. */
/**
 * What happens when the running recording finishes by itself, for the lines that say when it ends: " · then the mount goes home, then the Pi powers off".
 * A recording with no end (it runs until stopped) never finishes by itself, and a stop sends nothing home: it says so instead of promising.
 */
export function afterText(status: Status | null | undefined): string {
  const c = status?.capture
  if (!c || !['sequence', 'bursts'].includes(c.state)) return ''
  const off = !!status?.power_off
  const home = !!c.home_when_done || (off && !!status?.mount) // powering off sends the mount home first
  const cooler = !!status?.camera?.cooler?.available && status.camera.cooler.on && (off || !!status.cooler_off_when_done) // and switches a cooler that is on off
  if (!home && !off && !cooler) return ''
  const things = [home && t('ui.the_mount_goes_home'), cooler && t('ui.the_cooler_is_switched_off'), off && t('ui.the_pi_powers_off')].filter(Boolean) as string[]
  // a sequence ends at its frame count; a series of bursts at its number of bursts (the frames of one burst are not the end of the series)
  const endsBySelf = c.state === 'sequence' ? c.total != null || (c.eta_s != null && c.eta_s > 0) : c.bursts_total != null
  if (!endsBySelf) return t('ui.set_to_do_something_when', { things: things.join(t('ui.then')) })
  return t('ui.then_things', { things: things.join(t('ui.then')) })
}

export function endsText(seconds: number): string {
  const when = formatTime(new Date(Date.now() + seconds * 1000))
  const m = Math.round(seconds / 60)
  const left = seconds < 90 ? t('ui.in_value_s', { value: Math.max(1, Math.round(seconds)) }) : m < 90 ? t('ui.in_value_min', { value: m }) : t('ui.in_value_h_value2_min', { value: Math.floor(m / 60), value2: m % 60 })
  return t('ui.about_when_left', { when, left })
}

/** A drawn snowflake: the cooler is on. */
export function Snow({ title = t('ui.cooler_on') }: { title?: string }) {
  return (
    <svg className="snow" viewBox="0 0 20 20" width="14" height="14" role="img" aria-label={title}>
      <title>{title}</title>
      <g fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round">
        <path d="M10 2v16M3.1 6l13.8 8M3.1 14L16.9 6" />
        <path d="M7.8 3.4L10 5.4l2.2-2M7.8 16.6L10 14.6l2.2 2M2.6 8.9l2.9.5-.6 2.9M17.4 8.9l-2.9.5.6 2.9M2.6 11.1l2.9-.5-.6-2.9M17.4 11.1l-2.9-.5.6-2.9" />
      </g>
    </svg>
  )
}

/** "about 40 s left", "about 2 min left": the stacker's own estimate; null when none is known. A stack that has run longer than expected says so. */
export function stackLeftText(seconds: number | null | undefined): string | null {
  if (seconds == null) return null
  if (seconds < 1.5) return t('ui.finishing_up')
  if (seconds < 90) return t('ui.about_seconds_s_left', { seconds: Math.round(seconds / 5) * 5 || 5 })
  return t('ui.about_seconds_min_left', { seconds: Math.round(seconds / 60) })
}

/**
 * What the recorder is doing after the last frame, from the status alone: frames still queued for the drive (`writing`), bursts being stacked
 * from memory (`stacking`, with the stacker's estimate of what is left), or only the files being closed on the drive (`finishing`).
 * `stopping` is true when the user pressed Stop; a burst that ended by itself says "Saving", not "Stopping".
 */
export type Drain =
  | { kind: 'writing'; frames: number; stopping: boolean }
  | { kind: 'stacking'; bursts: number; burst: number | null; left: string | null; stopping: boolean }
  | { kind: 'finishing'; stopping: boolean }

export function drainOf(status: Status): Drain | null {
  const c = status.capture
  const stopping = !!c.stopping
  const queued = c.stopping?.writing_frames ?? c.buffer_queued
  const bursts = Math.max(status.after_burst?.stacking ?? 0, c.stopping?.stacks_pending ?? 0)
  const flushing = c.state === 'flushing'
  if (!stopping && !flushing) return null
  // the frames queued for the drive come first: that is the one thing the unplug warning is about
  if (queued > 0) return { kind: 'writing', frames: queued, stopping }
  if (bursts > 0) return { kind: 'stacking', bursts, burst: bursts === 1 ? (c.burst ?? null) : null, left: stackLeftText(status.after_burst?.stack_left_s), stopping }
  return { kind: 'finishing', stopping }
}


/**
 * A number field that follows the APP's language, not the computer's: a text field (never `type=number`, whose decimal mark is the
 * browser's own: a comma on a German machine in an English page) with the decimal keyboard. `value` is the canonical text ('4.5', what
 * the server and the code use), the field shows it in the language's decimal mark ('4,5' in French), and `onValue` gets the canonical
 * text back (what was typed, when it is not a number yet, so the caller's own check still says no). min, max and step are kept:
 * a value outside them is flagged (`aria-invalid`), the arrow keys move by one step within them, and a caller that must refuse reads `data-min`/`data-max`.
 */
export function NumInput({ value, onValue, min, max, step, inputMode = 'decimal', onBlur, onKeyDown, ...rest }: Omit<InputHTMLAttributes<HTMLInputElement>, 'value' | 'onChange' | 'type' | 'min' | 'max' | 'step'> & { value: string | number; onValue: (canonical: string) => void; min?: number; max?: number; step?: number }) {
  const shown = (v: string | number) => { const n = typeof v === 'number' ? v : v.trim() === '' ? NaN : parseNumber(v); return Number.isFinite(n) ? fmtNumber(n) : String(v) }
  const [text, setText] = useState(() => shown(value))
  // the value changed from outside (a server answer, a preset button): show it; what is being typed stays as typed while the value is the same number
  useEffect(() => { const a = parseNumber(text), b = typeof value === 'number' ? value : parseNumber(value); if (!(a === b || (Number.isNaN(a) && Number.isNaN(b)) || (text.trim() === '' && String(value).trim() === ''))) setText(shown(value)) }, [value]) // eslint-disable-line react-hooks/exhaustive-deps
  const set = (tx: string) => { setText(tx); const n = parseNumber(tx); onValue(Number.isFinite(n) ? String(n) : tx.trim() === '' ? '' : tx) }
  const n = parseNumber(text)
  const out = Number.isFinite(n) && ((min != null && n < min) || (max != null && n > max))
  return (
    <input {...rest} type="text" inputMode={inputMode} autoComplete="off" data-min={min} data-max={max} data-step={step} aria-invalid={out || undefined} value={text}
      onChange={(e) => set(e.target.value)}
      onBlur={(e) => { if (text.trim() !== '' && !Number.isFinite(n)) set(shown(value)); onBlur?.(e) }}
      onKeyDown={(e) => {
        onKeyDown?.(e)
        if (e.defaultPrevented || (e.key !== 'ArrowUp' && e.key !== 'ArrowDown')) return
        e.preventDefault()
        const by = (step ?? 1) * (e.key === 'ArrowUp' ? 1 : -1)
        const next = Math.round(((Number.isFinite(n) ? n : 0) + by) * 1e6) / 1e6
        set(fmtNumber(Math.min(max ?? Infinity, Math.max(min ?? -Infinity, next))))
      }} />
  )
}
