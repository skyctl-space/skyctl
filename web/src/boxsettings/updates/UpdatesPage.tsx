import { useCallback, useEffect, useRef, useState } from 'react'
import { Switch } from '../../components/ui'
import { fmtDate, t } from '../../i18n'
import { manualUrl } from '../../shell/helpTopics'
import type { Ctx } from '../registry'
import { getUpdates, putVersion, type UpdatesInfo, type UpdateVersion } from './api'
import { rememberUpdates } from './section'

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
  const [info, setInfo] = useState<UpdatesInfo | null>(null)
  const [sel, setSel] = useState<string | null>(null)
  const [draft, setDraft] = useState<{ version: string; text: string } | null>(null)
  const [err, setErr] = useState<string | null>(null)
  const alive = useRef(true)
  useEffect(() => { alive.current = true; return () => { alive.current = false } }, [])

  const take = useCallback((i: UpdatesInfo) => { setInfo(i); rememberUpdates(i) }, [])
  useEffect(() => { void getUpdates().then((i) => { if (alive.current && i) take(i) }) }, [take])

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
    <div data-testid="updates-page" data-state={info.local_build ? 'local' : 'running'} className="upd">
      {err && <p className="field-err" role="alert" data-testid="updates-error">{err}</p>}
      <div className={`upd-state ${info.local_build ? 'warn' : 'ok'}`} data-testid="updates-state">
        <div className="upd-state-k"><span className={`upd-ico ${info.local_build ? 'warn' : 'ok'}`} aria-hidden="true" />
          <b>{info.local_build ? t('updates.state_local_title') : t('updates.state_running_title', { version: info.version })}</b></div>
        <p>{info.local_build ? t('updates.state_local_text', { version: info.version }) : t('updates.state_running_text')}</p>
      </div>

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
