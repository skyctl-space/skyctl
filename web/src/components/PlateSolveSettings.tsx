import { useEffect, useState } from 'react'
import { api, Status } from '../api'
import { ErrorLine, useAction } from './ui'
import { t, rich } from '../i18n'
import { Term } from './Term'
import { onDesktop, onMac } from '../platform'

const gb = (b: number) => (b >= 1e9 ? t('platesolvesettings.b_gb', { b: (b / 1e9).toFixed(1) }) : t('platesolvesettings.b_mb', { b: Math.round(b / 1e6) }))
const band = (s: number) => `${s}`

/** Plate solving's index files: the longest focal length and the storage the user can give, what that comes to, and the background download. */
export function PlateSolveSettings({ status }: { status: Status | null }) {
  const sv = status?.solver
  const { err, busy, run } = useAction()
  const [fl, setFl] = useState('')
  const [st, setSt] = useState('')
  useEffect(() => { if (sv) { setFl(String(sv.settings.max_focal_length_mm)); setSt(String(sv.settings.max_storage_gb)) } }, [sv?.settings.max_focal_length_mm, sv?.settings.max_storage_gb]) // eslint-disable-line react-hooks/exhaustive-deps
  if (!sv) return null
  const optics = status?.optics
  // the active optical setup's focal length with its Barlow or reducer factor: what this telescope really needs, against the limit the person set for the downloads
  const eff = optics?.effective_focal_mm ?? (optics?.focal_length_mm ? optics.focal_length_mm * optics.focal_multiplier : null)
  const d = sv.download
  const dirty = parseFloat(fl) !== sv.settings.max_focal_length_mm || parseFloat(st) !== sv.settings.max_storage_gb
  const valid = parseFloat(fl) >= 100 && parseFloat(st) >= 0.1
  const save = () => run(() => api('PUT', '/solver/settings', { ...sv.settings, max_focal_length_mm: parseFloat(fl), max_storage_gb: parseFloat(st) }))
  const have = sv.installed.reduce((a, i) => a + i.bytes, 0)
  const missing = sv.plan.series.filter((s) => { const i = sv.installed.find((x) => x.series === s); return !i || i.files < i.of })
  const pct = d.bytes_total > 0 ? Math.min(100, Math.round((d.bytes_done / d.bytes_total) * 100)) : 0
  return (
    <div className="solver-settings">
      <p className="hint-text">{rich('platesolvesettings.plate_solving_finds_where_the')}</p>
      <p className="hint-text">{rich('platesolvesettings.index_help')}{' '}<Term id="plate-solving" />{' · '}<Term id="index-files" />{' · '}<Term id="focal-length" /></p>
      {eff != null && (
        <p className="hint-text" data-testid="solver-active-optics">
          {rich(optics?.setup?.active ? 'platesolvesettings.active_optics_named' : 'platesolvesettings.active_optics', { setup: optics?.setup?.active ?? '', effective: Math.round(eff), focal: optics?.focal_length_mm ?? '', multiplier: optics?.focal_multiplier ?? 1 })}
          {sv.settings.max_focal_length_mm < eff - 1 && <>{' '}{t('platesolvesettings.shorter_than_the_setup', { effective: Math.round(eff) })}{' '}<button type="button" className="small" onClick={() => setFl(String(Math.round(eff)))}>{t('platesolvesettings.use_effective', { effective: Math.round(eff) })}</button></>}
        </p>
      )}
      {!sv.program && <p className="gate-why hint-text" role="note">{rich(onDesktop(status) ? (onMac(status) ? 'macos.solver' : 'windows.solver') : 'platesolvesettings.the_solver_is_not_installed')}</p>}
      <div className="solver-fields">
        <label><span>{t('platesolvesettings.longest_focal_length_mm')}</span><input type="number" inputMode="decimal" min={100} max={20000} step={100} value={fl} onChange={(e) => setFl(e.target.value)} aria-label={t('platesolvesettings.longest_focal_length_for_plate')} /></label>
        <label><span>{t('platesolvesettings.storage_for_index_files_gb')}</span><input type="number" inputMode="decimal" min={0.1} max={200} step={1} value={st} onChange={(e) => setSt(e.target.value)} aria-label={t('platesolvesettings.storage_for_plate_solving_index')} /></label>
      </div>
      <div className="btnrow"><button type="button" disabled={!dirty || !valid || busy || onDesktop(status)} onClick={() => void save()}>{t('platesolvesettings.save')}</button></div>
      <p className="hint-text" role="status">
        {rich('platesolvesettings.at_max_focal_length_mm', { max_focal_length_mm: sv.settings.max_focal_length_mm, field_arcmin: sv.plan.field_arcmin.toFixed(1), bytes: gb(sv.plan.bytes) })}{sv.plan.series.length ? t('platesolvesettings.index_series', { series: sv.plan.series.map(band).join(', ') }) : t('platesolvesettings.nothing_fits')}).
        {sv.plan.limited && <>{' '}{rich('platesolvesettings.the_storage_limit_leaves_out', { recommended_bytes: gb(sv.plan.recommended_bytes) })}</>}
      </p>
      <p className="hint-text">{t('platesolvesettings.installed')}{' '}{sv.installed.length ? `${gb(have)}, index ${sv.installed.map((i) => `${i.series}${i.files < i.of ? ` (${i.files}/${i.of})` : ''}`).join(', ')}` : t('platesolvesettings.nothing_yet')}{rich('platesolvesettings.folder_dir', { dir: sv.dir })}</p>
      {d.running || missing.length > 0 ? (
        <div role="group" aria-label={t('platesolvesettings.download_of_the_index_files')}>
          {d.running && (
            <>
              <progress max={100} value={pct} aria-label={t('platesolvesettings.download_progress')} style={{ width: '100%' }} />
              <p className="hint-text" role="status">{d.paused ? t('platesolvesettings.paused_while_a_recording_runs') : ''}{t('platesolvesettings.files_done_of_files_total', { files_done: d.files_done, files_total: d.files_total, bytes_done: gb(d.bytes_done), bytes_total: gb(d.bytes_total) })}{d.file ? ` · ${d.file}` : ''}{t('platesolvesettings.it_goes_on_by_itself')}</p>
            </>
          )}
          {d.error && <p className="solve-fail" role="alert">{d.error}</p>}
          <div className="btnrow">
            {d.running
              ? <button type="button" disabled={busy} onClick={() => void run(() => api('POST', '/solver/download', { action: 'stop' }))}>{t('platesolvesettings.stop_the_download')}</button>
              : <button type="button" disabled={busy || !sv.program || sv.plan.series.length === 0 || dirty} onClick={() => void run(() => api('POST', '/solver/download', { action: 'start' }))}>{have > 0 ? t('platesolvesettings.continue_the_download') : t('platesolvesettings.download_the_index_files')}</button>}
          </div>
          {!d.running && dirty && <p className="hint-text">{t('platesolvesettings.save_the_numbers_first')}</p>}
        </div>
      ) : <p className="hint-text">{rich('platesolvesettings.everything_planned_is_installed')}</p>}
      <ErrorLine error={err} />
    </div>
  )
}
