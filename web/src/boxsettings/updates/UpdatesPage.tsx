import { useCallback, useEffect, useRef, useState } from 'react'
import { Switch } from '../../components/ui'
import { fmtDate, fmtTime, t } from '../../i18n'
import { manualUrl } from '../../shell/helpTopics'
import type { Ctx } from '../registry'
import { postCheck, putSettings, putVersion, type UpdatesInfo, type UpdateVersion } from './api'
import { refreshUpdates, rememberUpdates, useUpdates } from './store'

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
      <StateBox info={info} busy={looking || checking} onLook={() => void look()} />
      {!info.local_build && (
        <Switch checked={info.check.auto} disabled={!info.check.can} label={t('updates.auto')} hint={t('updates.auto_hint')} onChange={(on) => void setAuto(on)} />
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
                      {v.running && <span className="upd-badge run">{t('updates.badge_running')}</span>}
                      {v.good && <span className="upd-badge ok">{t('updates.badge_good')}</span>}
                    </span>
                  </button>
                </li>
              ))}
              <li className="upd-older" data-testid="updates-older">{t('updates.older', { floor: info.floor })} <a href={manualUrl('updating.md#going-back-from-a-terminal')} target="_blank" rel="noreferrer noopener">{t('updates.older_link')}</a></li>
            </ul>

            {shown && (
              <section className="upd-editor" data-testid="updates-editor" aria-label={t('updates.editor_title', { version: shown.version })}>
                <div className="upd-h">{t('updates.editor_h')}</div>
                <div className="upd-vt"><b>{shown.version}</b>{shown.good && <span className="upd-badge ok">{t('updates.badge_good')}</span>}</div>
                <dl className="upd-facts">
                  <dt>{t('updates.fact_first')}</dt><dd>{shown.first_seen ? fmtDate(new Date(shown.first_seen), { dateStyle: 'medium' }) : t('updates.fact_none')}</dd>
                  <dt>{t('updates.fact_ran')}</dt><dd>{t('updates.fact_hours', { hours: shown.hours, count: shown.starts })}</dd>
                  <dt>{t('updates.fact_left')}</dt><dd>{shown.running ? t('updates.fact_running') : shown.left ? fmtDate(new Date(shown.left), { dateStyle: 'medium' }) : t('updates.fact_none')}</dd>
                </dl>
                {(shown.in_short || shown.before) && (
                  <div className="upd-notes" data-testid="updates-release-notes">
                    {shown.in_short && <><div className="upd-h">{t('updates.in_short')}</div><p className="upd-text">{shown.in_short}</p></>}
                    {shown.before && <><div className="upd-h warn">{t('updates.before')}</div><p className="upd-text">{shown.before}</p></>}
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
function StateBox({ info, busy, onLook }: { info: UpdatesInfo; busy: boolean; onLook: () => void }) {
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
          {c.latest_notes.in_short && <><div className="upd-h">{t('updates.in_short')}</div><p className="upd-text">{c.latest_notes.in_short}</p></>}
          {c.latest_notes.before && <><div className="upd-h warn">{t('updates.before')}</div><p className="upd-text">{c.latest_notes.before}</p></>}
        </div>
      )}
      {!info.local_build && c.can && (
        <div className="btnrow">
          <button type="button" data-testid="updates-look" disabled={busy} onClick={onLook}>{busy ? t('updates.looking') : c.last_at ? t('updates.look_again') : t('updates.look')}</button>
        </div>
      )}
    </div>
  )
}
