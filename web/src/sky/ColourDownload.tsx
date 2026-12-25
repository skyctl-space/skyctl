import { useCallback, useEffect, useId, useState } from 'react'
import { api, KeyedNote } from '../api'
import { ErrorLine, useAction } from '../components/ui'
import { t, tr } from '../i18n'
import { forgetSkyview } from './skyviewAssets'

/**
 * Settings > Sky on Windows: the colour sky picture is not a package there (the installer offers it, updates ask nothing), so it is downloaded here
 * (`/api/sky/colour`, crates/server/src/skycolour.rs). Linux shows its own line about the package.
 */
interface State { available: boolean; installed: string | null; latest: boolean; total_bytes: number; done_bytes: number; phase: 'idle' | 'downloading' | 'unpacking'; paused: boolean; error: KeyedNote | null }

const mb = (bytes: number) => Math.round(bytes / 1e6)

export function ColourDownload({ recording }: { recording: boolean }) {
  const [s, setS] = useState<State | null>(null)
  const act = useAction()
  const why = useId()
  const load = useCallback(() => api<State>('GET', '/sky/colour').then(setS).catch(() => {}), [])
  useEffect(() => { void load() }, [load])
  const running = s != null && s.phase !== 'idle'
  useEffect(() => {
    if (!running) return
    const id = window.setInterval(() => void load(), 1000)
    return () => window.clearInterval(id)
  }, [running, load])
  useEffect(() => { forgetSkyview() }, [s?.installed])
  if (!s?.available) return null
  const call = (method: 'POST' | 'DELETE', path: string) => act.run(async () => setS(await api<State>(method, path)))
  return (
    <div data-testid="sky-colour-download">
      {s.installed != null && <p className="hint-text" data-testid="sky-colour-ready">{t('settings.sky_colour_ready', { version: s.installed })}</p>}
      {s.installed == null && !running && <p className="hint-text" data-testid="sky-colour-missing">{t('settings.sky_colour_win_missing', { size: mb(s.total_bytes) })}</p>}
      {running && (
        <>
          <progress max={s.total_bytes} value={s.done_bytes} aria-label={t('settings.sky_colour_download_progress')} style={{ width: '100%' }} />
          <p className="hint-text" role="status" data-testid="sky-colour-progress">
            {s.phase === 'unpacking' ? t('settings.sky_colour_unpacking') : s.paused ? t('settings.sky_colour_paused') : t('settings.sky_colour_downloading', { done: mb(s.done_bytes), total: mb(s.total_bytes) })}
          </p>
        </>
      )}
      <div className="btnrow">
        {!running && !s.latest && <button type="button" disabled={recording || act.busy} aria-describedby={recording ? why : undefined} onClick={() => void call('POST', '/sky/colour/download')}>{t('settings.sky_colour_download', { size: mb(s.total_bytes) })}</button>}
        {running && <button type="button" disabled={act.busy} onClick={() => void call('POST', '/sky/colour/cancel')}>{t('settings.sky_colour_cancel')}</button>}
        {!running && s.installed != null && <button type="button" disabled={recording || act.busy} aria-describedby={recording ? why : undefined} onClick={() => void call('DELETE', '/sky/colour')}>{t('settings.sky_colour_remove')}</button>}
      </div>
      {recording && !running && <p className="hint-text" id={why}>{t('settings.sky_colour_recording')}</p>}
      <ErrorLine error={s.error ? tr(s.error.key, s.error.params, s.error.text) : act.err} />
    </div>
  )
}
