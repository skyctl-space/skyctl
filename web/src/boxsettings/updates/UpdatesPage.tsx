import { Badge } from '../../components/Badge'
import { useCallback, useEffect, useRef, useState } from 'react'
import { Switch } from '../../components/ui'
import { fmtDate, fmtTime, t } from '../../i18n'
import { manualUrl } from '../../shell/helpTopics'
import type { Ctx } from '../registry'
import { useStatus } from '../../api'
import { dismissInstall, postCheck, postGoBack, postInstall, putPin, putSettings, putVersion, type InstallInfo, type UpdatesInfo, type UpdateVersion } from './api'
import { noteText as markNote } from './notesText'
import { refreshUpdates, rememberUpdates, useUpdates, useUpdatesLost } from './store'

const NOTE_MAX = 500

/** The facts of one version on one line: when it first ran and for how long. */
function facts(v: UpdateVersion): string {
  const since = v.first_seen ? fmtDate(new Date(v.first_seen), { day: 'numeric', month: 'short' }) : null
  if (v.running) return since ? t('updates.row_running', { date: since, hours: v.hours }) : t('updates.row_running_nodate', { hours: v.hours })
  return since ? t('updates.row_ran', { date: since, hours: v.hours }) : t('updates.row_never')
}

/**
 * Settings > Updates. This page: the state of the running version, the versions this box has run with their release notes, your note on each and Marked
 * good (kept on the box, outside every settings copy). Rows select; one editor beside them on a wide screen, below on a phone.
 */
export function UpdatesPage({ c }: { c: Ctx }) {
  void c
  const info = useUpdates()
  const [looking, setLooking] = useState(false)
  const [sel, setSel] = useState<string | null>(null)
  const [draft, setDraft] = useState<{ version: string; text: string } | null>(null)
  const [err, setErr] = useState<string | null>(null)
  const [ask, setAsk] = useState<{ mode: 'update' | 'go_back'; version: string } | null>(null)
  const [keepToday, setKeepToday] = useState(false)
  const [sending, setSending] = useState(false)
  // Install or Go back was accepted and the helper has not written its first progress yet: the box is asked every second until it does (not once a minute)
  const [pressed, setPressed] = useState(false)
  const lost = useUpdatesLost()
  const alive = useRef(true)
  useEffect(() => { alive.current = true; return () => { alive.current = false } }, [])

  const take = useCallback((i: UpdatesInfo) => { rememberUpdates(i) }, [])
  useEffect(() => { void refreshUpdates() }, [])
  // while a look runs (this page started it, or the daily one) the box is asked every few seconds until it is idle
  const checking = info?.check.state === 'checking'
  useEffect(() => {
    if (!checking) return
    const id = window.setInterval(() => { void refreshUpdates() }, 2000)
    return () => window.clearInterval(id)
  }, [checking])
  const look = async () => {
    setErr(null); setLooking(true)
    const r = await postCheck()
    if (!alive.current) return
    setLooking(false)
    if (!r.ok) { setErr(r.message ?? t('updates.no_answer')); return }
    if (r.info) take(r.info)
  }
  const setAuto = async (look_daily: boolean) => {
    setErr(null)
    const r = await putSettings({ look_daily })
    if (!alive.current) return
    if (!r.ok) { setErr(r.message ?? t('updates.no_answer')); return }
    if (r.info) take(r.info)
  }

  const installing = !!info?.install && info.install.phase !== 'ended'
  useEffect(() => {
    if (!installing) return
    const id = window.setInterval(() => { void refreshUpdates() }, 2000)
    return () => window.clearInterval(id)
  }, [installing])
  const waitingForHelper = pressed && !info?.install
  useEffect(() => {
    if (!waitingForHelper) return
    const id = window.setInterval(() => { void refreshUpdates() }, 1000)
    const stop = window.setTimeout(() => setPressed(false), 60_000)
    return () => { window.clearInterval(id); window.clearTimeout(stop) }
  }, [waitingForHelper])
  useEffect(() => { if (pressed && info?.install) setPressed(false) }, [pressed, info?.install])
  const act = async (r: Promise<{ ok: boolean; message?: string; info?: UpdatesInfo }>) => {
    setErr(null); setSending(true)
    const x = await r
    if (!alive.current) return
    setSending(false); setAsk(null)
    if (!x.ok) { setErr(x.message ?? t('updates.no_answer')); return }
    if (x.info) take(x.info)
  }
  const confirm = () => {
    if (!ask) return
    void act((ask.mode === 'update' ? postInstall(ask.version) : postGoBack(ask.version, keepToday ? 'keep' : 'copy')).then((x) => { if (x.ok && alive.current) setPressed(true); return x }))
  }

  if (!info) return <div data-testid="updates-page" data-state="loading"><p className="hint-text" role="status">{t('updates.loading')}</p></div>

  const shown = info.versions.find((v) => v.version === (sel ?? '')) ?? info.versions.find((v) => v.running) ?? info.versions[0]
  const noteText = draft && shown && draft.version === shown.version ? draft.text : shown?.note ?? ''
  const dirty = !!shown && noteText.trim() !== shown.note
  const save = async (body: { note?: string; good?: boolean }) => {
    if (!shown) return
    setErr(null)
    const r = await putVersion(shown.version, body)
    if (!alive.current) return
    if (!r.ok) { setErr(r.message ?? t('updates.no_answer')); return }
    if (r.info) take(r.info)
    if (body.note !== undefined) setDraft(null)
  }

  return (
    <div data-testid="updates-page" data-state={info.state} className="upd">
      {err && <p className="field-err" role="alert" data-testid="updates-error">{err}</p>}
      {ask && <ConfirmSheet info={info} ask={ask} keepToday={keepToday} setKeepToday={setKeepToday} busy={sending} onCancel={() => setAsk(null)} onConfirm={confirm} />}
      {info.install
        ? <InstallBox info={info} install={info.install} lost={lost} onDismiss={() => void act(dismissInstall())} />
        : <StateBox info={info} busy={looking || checking} onLook={() => void look()} onInstall={() => { setKeepToday(false); setAsk({ mode: 'update', version: info.check.latest ?? '' }) }} />}
      {info.install && info.install.phase === 'ended' && <StateBox info={info} busy={looking || checking} onLook={() => void look()} onInstall={() => { setKeepToday(false); setAsk({ mode: 'update', version: info.check.latest ?? '' }) }} />}
      {!info.local_build && (
        <Switch checked={info.check.auto} disabled={!info.check.can} label={t('updates.auto')} hint={t('updates.auto_hint')} onChange={(on) => void setAuto(on)} />
      )}
      {!info.local_build && info.can_install && (
        <Switch checked={info.pin.on} disabled={sending || installing || (!!info.busy && !info.pin.on)} label={t('updates.pin')} hint={info.busy && !info.pin.on ? t('updates.busy_hint', { reason: info.busy.text }) : t('updates.pin_hint')}
          onChange={(on) => void act(putPin(on))} />
      )}

      <h2 className="subhead">{t('updates.versions_title')}</h2>
      {info.versions.length === 0
        ? <p className="hint-text" data-testid="updates-none">{t('updates.none')}</p>
        : (
          <div className="upd-cols">
            <ul className="upd-rows" data-testid="updates-versions" aria-label={t('updates.versions_title')}>
              {info.versions.map((v) => (
                <li key={v.version}>
                  <button type="button" className={`upd-row${shown?.version === v.version ? ' on' : ''}`} data-testid={`updates-row-${v.version}`} aria-pressed={shown?.version === v.version} onClick={() => { setSel(v.version); setErr(null) }}>
                    <span className="upd-row-main">
                      <b>{v.version}</b>
                      <small>{facts(v)}</small>
                      {v.note && <span className="upd-row-note">{v.note}</span>}
                    </span>
                    <span className="upd-row-badges">
                      {v.running && <Badge tone="run">{t('updates.badge_running')}</Badge>}
                      {v.good && <Badge tone="ok">{t('updates.badge_good')}</Badge>}
                      {v.kept && !v.running && <Badge>{t('updates.badge_kept')}</Badge>}
                      {v.failed && <Badge tone="bad">{t('updates.badge_failed')}</Badge>}
                    </span>
                  </button>
                </li>
              ))}
              <li className="upd-older" data-testid="updates-older">{t('updates.older', { floor: info.floor })} <a href={manualUrl('updating.md#going-back-from-a-terminal')} target="_blank" rel="noreferrer noopener">{t('updates.older_link')}</a></li>
            </ul>

            {shown && (
              <section className="upd-editor" data-testid="updates-editor" aria-label={t('updates.editor_title', { version: shown.version })}>
                <div className="upd-h">{t('updates.editor_h')}</div>
                <div className="upd-vt"><b>{shown.version}</b>{shown.good && <Badge tone="ok">{t('updates.badge_good')}</Badge>}</div>
                <dl className="upd-facts">
                  <dt>{t('updates.fact_first')}</dt><dd>{shown.first_seen ? fmtDate(new Date(shown.first_seen), { dateStyle: 'medium' }) : t('updates.fact_none')}</dd>
                  <dt>{t('updates.fact_ran')}</dt><dd>{t('updates.fact_hours', { hours: shown.hours, count: shown.starts })}</dd>
                  <dt>{t('updates.fact_left')}</dt><dd>{shown.running ? t('updates.fact_running') : shown.left ? fmtDate(new Date(shown.left), { dateStyle: 'medium' }) : t('updates.fact_none')}</dd>
                </dl>
                {shown.failed && (
                  <p className="upd-text" data-testid="updates-failed-fact">{t(shown.failed.went_back ? 'updates.fact_failed_back' : 'updates.fact_failed', { when: when(shown.failed.at), why: t(`updates.why_${reasonKey(shown.failed.reason)}`) })}</p>
                )}
                {(shown.in_short || shown.before) && (
                  <div className="upd-notes" data-testid="updates-release-notes">
                    {shown.in_short && <><div className="upd-h">{t('updates.in_short')}</div><p className="upd-text">{markNote(shown.in_short)}</p></>}
                    {shown.before && <><div className="upd-h warn">{t('updates.before')}</div><p className="upd-text">{markNote(shown.before)}</p></>}
                  </div>
                )}
                <label className="upd-h" htmlFor="updates-note">{t('updates.your_note')}</label>
                <textarea id="updates-note" data-testid="updates-note" rows={3} maxLength={NOTE_MAX} value={noteText} placeholder={t('updates.note_placeholder')}
                  onChange={(e) => setDraft({ version: shown.version, text: e.target.value })} />
                <div className="btnrow">
                  <button type="button" data-testid="updates-note-save" disabled={!dirty} onClick={() => void save({ note: noteText.trim() })}>{t('updates.note_save')}</button>
                  <span className="hint-text">{t('updates.note_count', { used: noteText.length, max: NOTE_MAX })}</span>
                </div>
                <Switch checked={shown.good} label={t('updates.marked_good')} hint={t('updates.marked_good_hint')} onChange={(good) => void save({ good })} />
                {!info.local_build && info.can_install && !shown.running && shown.installable && (
                  <ActionRow info={info} v={shown} onGoBack={() => { setKeepToday(false); setAsk({ mode: 'go_back', version: shown.version }) }} onInstall={() => { setKeepToday(false); setAsk({ mode: 'update', version: shown.version }) }} />
                )}
              </section>
            )}
          </div>
        )}
    </div>
  )
}

/** When the box last looked, in words the person reads. */
function when(at: string | null): string {
  if (!at) return ''
  const d = new Date(at)
  const today = new Date()
  const same = d.toDateString() === today.toDateString()
  return same ? t('updates.when_today', { time: fmtTime(d) }) : t('updates.when_date', { date: fmtDate(d, { day: 'numeric', month: 'short' }), time: fmtTime(d) })
}

const KNOWN_ERRORS = ['bad_signature', 'no_source', 'busy', 'timed_out', 'helper_unavailable', 'no_request_dir', 'no_answer']

/** The box at the top of the page: one state, its words, and the button that looks again (board u01, u02, u10). */
function StateBox({ info, busy, onLook, onInstall }: { info: UpdatesInfo; busy: boolean; onLook: () => void; onInstall: () => void }) {
  const why = whyNot(info)
  const c = info.check
  const at = when(c.last_at)
  let tone: 'ok' | 'warn' | 'info' | 'bad' | 'run' = 'ok'
  let title: string
  let text: string | null = null
  if (info.local_build) { tone = 'warn'; title = t('updates.state_local_title'); text = t('updates.state_local_text', { version: info.version }) }
  else if (busy) { tone = 'run'; title = t('updates.state_looking_title'); text = t('updates.state_looking_text') }
  else if (c.last_result === 'failed' && !c.available) {
    tone = 'bad'; title = t('updates.state_failed_title')
    text = t(`updates.err_${c.last_error && KNOWN_ERRORS.includes(c.last_error) ? c.last_error : 'other'}`)
  }
  else if (info.state === 'available' && c.latest) { tone = 'info'; title = t('updates.state_available_title', { latest: c.latest }); text = t('updates.state_available_text', { version: info.version }) }
  else if (c.last_result === 'offline') { tone = 'warn'; title = t('updates.state_offline_title'); text = t('updates.state_offline_text', { when: at }) }
  else if (info.state === 'up_to_date') { title = t('updates.state_up_title', { version: info.version }); text = t('updates.state_up_text', { when: at }) }
  else if (!c.can) { tone = 'info'; title = t('updates.state_running_title', { version: info.version }); text = t('updates.state_cannot_text') }
  else { tone = 'info'; title = t('updates.state_running_title', { version: info.version }); text = t('updates.state_unknown_text') }
  return (
    <div className={`upd-state ${tone}`} data-testid="updates-state" data-tone={tone} role="status">
      <div className="upd-state-k"><span className={`upd-ico ${tone === 'run' ? 'info' : tone}`} aria-hidden="true" /><b>{title}</b></div>
      {text && <p>{text}</p>}
      {!info.local_build && info.state === 'available' && c.latest_notes && (c.latest_notes.in_short || c.latest_notes.before) && (
        <div className="upd-notes" data-testid="updates-latest-notes">
          {c.latest_notes.in_short && <><div className="upd-h">{t('updates.in_short')}</div><p className="upd-text">{markNote(c.latest_notes.in_short)}</p></>}
          {c.latest_notes.before && <><div className="upd-h warn">{t('updates.before')}</div><p className="upd-text">{markNote(c.latest_notes.before)}</p></>}
        </div>
      )}
      {!info.local_build && info.state === 'available' && info.can_install && c.latest && (
        <div className="btnrow">
          <button type="button" className="primary" data-testid="updates-install" disabled={!!why} aria-describedby={why ? 'updates-why' : undefined} onClick={onInstall}>{t('updates.install', { latest: c.latest })}</button>
        </div>
      )}
      {!info.local_build && info.state === 'available' && info.can_install && why && <p id="updates-why" className="hint-text gate-why" role="note" data-testid="updates-why">{why}</p>}
      {!info.local_build && c.can && (
        <div className="btnrow">
          <button type="button" data-testid="updates-look" disabled={busy} onClick={onLook}>{busy ? t('updates.looking') : c.last_at ? t('updates.look_again') : t('updates.look')}</button>
        </div>
      )}
    </div>
  )
}

/** Why Install, Go back and Pin are greyed now, in words (the box says what runs; pinned is ours). */
function whyNot(info: UpdatesInfo): string | null {
  if (info.pin.on) return t('updates.why_pinned')
  if (info.install && info.install.phase !== 'ended') return t('updates.why_installing')
  if (info.busy) return t('updates.busy_hint', { reason: info.busy.text })
  return null
}

const REASONS = ['no_answer', 'crashed', 'unstable', 'power_cut', 'apt_failed', 'offline', 'needs_removal', 'unknown_version', 'same_version', 'not_installed', 'download_failed', 'install_failed', 'copy_failed', 'restore_failed', 'no_copy', 'pinned', 'busy']
function reasonKey(r: string | undefined): string { return r && REASONS.includes(r) ? r : 'other' }

function ActionRow({ info, v, onGoBack, onInstall }: { info: UpdatesInfo; v: UpdateVersion; onGoBack: () => void; onInstall: () => void }) {
  const older = info.versions.findIndex((x) => x.version === v.version) > info.versions.findIndex((x) => x.running)
  const why = whyNot(info)
  return (
    <div className="upd-act">
      <div className="btnrow">
        <button type="button" data-testid="updates-go-back" disabled={!!why} aria-describedby={why ? 'updates-act-why' : undefined} onClick={older ? onGoBack : onInstall}>{t(older ? 'updates.go_back_to' : 'updates.install_this', { version: v.version })}</button>
        {v.kept && <span className="hint-text">{t('updates.kept_hint')}</span>}
      </div>
      {why && <p id="updates-act-why" className="hint-text gate-why" role="note" data-testid="updates-act-why">{why}</p>}
    </div>
  )
}

/** The steps of an install, in order (board u04), or how it ended (u05, u06). */
function InstallBox({ info, install, lost, onDismiss }: { info: UpdatesInfo; install: InstallInfo; lost: boolean; onDismiss: () => void }) {
  const order: InstallInfo['phase'][] = ['settings', 'keeping', 'restoring', 'installing', 'checking']
  const mode = install.mode ?? 'update'
  const target = install.to ?? ''
  if (install.phase === 'ended') {
    const done = install.result === 'done'
    const back = install.result === 'went_back'
    const tone = done ? 'ok' : 'bad'
    const title = done ? t(mode === 'go_back' ? 'updates.done_back_title' : 'updates.done_title', { version: target })
      : back ? t('updates.went_back_title', { version: target, from: install.from ?? info.version })
      : t('updates.failed_title', { version: target })
    const text = done ? t('updates.done_text') : t(back ? 'updates.went_back_text' : 'updates.failed_text', { version: target, from: install.from ?? info.version, why: t(`updates.why_${reasonKey(install.reason)}`) })
    return (
      <div className={`upd-state ${tone}`} data-testid="updates-install-box" data-tone={tone} data-result={install.result} role="status">
        <div className="upd-state-k"><span className={`upd-ico ${tone}`} aria-hidden="true" /><b>{title}</b></div>
        <p>{text}</p>
        {install.journal && install.journal.length > 0 && !done && (
          <details className="upd-journal"><summary>{t('updates.show_wrong')}</summary><pre data-testid="updates-journal">{install.journal.join('\n')}</pre></details>
        )}
        <div className="btnrow"><button type="button" data-testid="updates-dismiss" onClick={onDismiss}>{t('updates.dismiss')}</button></div>
      </div>
    )
  }
  const here = Math.max(0, order.indexOf(install.phase === 'reverting' ? 'checking' : install.phase))
  const steps = order.filter((p) => p !== 'restoring' || mode === 'go_back')
  return (
    <div className="upd-state run" data-testid="updates-install-box" data-tone="run" data-phase={install.phase} role="status">
      <div className="upd-state-k"><span className="upd-ico info" aria-hidden="true" /><b>{t(install.phase === 'reverting' ? 'updates.reverting_title' : mode === 'go_back' ? 'updates.going_back_title' : 'updates.installing_title', { version: target, from: install.from ?? info.version })}</b></div>
      {lost && <p data-testid="updates-reconnecting">{t('updates.reconnecting')}</p>}
      <ul className="upd-steps" data-testid="updates-steps">
        {steps.map((p) => {
          const i = order.indexOf(p)
          const st = install.phase === 'reverting' ? (p === 'checking' ? 'now' : 'done') : i < here ? 'done' : i === here ? 'now' : 'todo'
          return <li key={p} data-step={p} data-state={st}><span className={`upd-step ${st}`} aria-hidden="true" />{t(`updates.step_${p}`, { version: target, from: install.from ?? info.version })}</li>
        })}
      </ul>
      <h3 className="upd-h">{t('updates.meanwhile')}</h3>
      <p>{t('updates.lock_text', { version: target })}</p>
    </div>
  )
}

/** Install and Go back ask once, with what will happen (boards u03, u09). */
function ConfirmSheet({ info, ask, keepToday, setKeepToday, busy, onCancel, onConfirm }: { info: UpdatesInfo; ask: { mode: 'update' | 'go_back'; version: string }; keepToday: boolean; setKeepToday: (v: boolean) => void; busy: boolean; onCancel: () => void; onConfirm: () => void }) {
  const v = info.versions.find((x) => x.version === ask.version)
  const back = ask.mode === 'go_back'
  const undo = v?.undo
  const desktop = info.platform !== 'linux'
  const first = useRef<HTMLButtonElement>(null)
  useEffect(() => { first.current?.focus() }, [])
  const { status } = useStatus()
  const cooler = status?.camera?.cooler
  const coolerOn = !!cooler?.available && cooler.on // ADR 0099: the cooler is left alone by a restart; this line says what to expect
  return (
    <div className="confirm upd-ask" role="alertdialog" aria-label={t(back ? 'updates.ask_back_title' : 'updates.ask_title', { version: ask.version })} data-testid="updates-ask">
      <p>{t(back ? 'updates.ask_back_title' : 'updates.ask_title', { version: ask.version })}</p>
      {back && (
        <fieldset className="upd-choice" data-testid="updates-settings-choice">
          <legend className="upd-h">{t('updates.settings_h')}</legend>
          {undo ? (
            <label><input type="radio" name="upd-settings" checked={!keepToday} onChange={() => setKeepToday(false)} data-testid="updates-copy" />
              <span><b>{t('updates.choice_copy', { version: ask.version })}</b><small>{t('updates.choice_copy_hint', { files: undo.files.length, sections: undo.sections.length ? undo.sections.join(', ') : '-' })}</small></span></label>
          ) : (
            <p className="hint-text" data-testid="updates-no-copy">{t('updates.no_copy', { version: ask.version })}</p>
          )}
          <label><input type="radio" name="upd-settings" checked={keepToday || !undo} onChange={() => setKeepToday(true)} data-testid="updates-keep" />
            <span><b>{t('updates.choice_today')}</b><small>{t('updates.choice_today_hint', { version: ask.version })}</small></span></label>
        </fieldset>
      )}
      <ul className="upd-facts-list">
        <li className="ok">{t('updates.ask_copied')}</li>
        {!back && !desktop && <li className="ok">{t('updates.ask_kept', { version: info.version })}</li>}
        {desktop && <li className="ok">{t('updates.ask_desktop_download', { version: ask.version })}</li>}
        <li className="ok">{t('updates.ask_untouched')}</li>
        <li className="warn">{t(desktop ? 'updates.ask_desktop_restart' : 'updates.ask_restart')}</li>
        <li className="warn">{t('updates.ask_lock')}</li>
        {coolerOn && !desktop && <li className="warn" data-testid="updates-cooler">{t(status?.camera?.driver === 'qhy' ? 'updates.ask_cooler_qhy' : 'updates.ask_cooler')}</li>}
        <li className="ok">{t(desktop ? 'updates.ask_desktop_back' : 'updates.ask_auto_back', { version: info.version })}</li>
      </ul>
      <div className="btnrow tight">
        <button type="button" className="grow" ref={first} onClick={onCancel}>{t('confirm.cancel')}</button>
        <button type="button" className="primary grow" disabled={busy} data-testid="updates-confirm" onClick={onConfirm}>{t(back ? 'updates.go_back_restart' : 'updates.install_restart')}</button>
      </div>
    </div>
  )
}
