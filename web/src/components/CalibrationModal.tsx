import { useEffect, useState, useSyncExternalStore } from 'react'
import { darkView, darkDeltaText } from '../calline'
import { api, reportError, Status } from '../api'
import { ErrorLine, Segmented, Switch, useAction } from './ui'
import { Flats } from './Flats'
import { Darks } from './Darks'
import { t, rich } from '../i18n'

/** The settings a master was taken with, or the camera has now (the server's calibration key). */
export interface CalKeyJson { camera: string; roi: [number, number, number, number] | null; exposure_us: number | null; gain: number | null; offset: number | null; bit16: boolean | null; temp_c: number | null; setup: string | null; binning: number | null; filter?: string | null }
export interface LibraryFile {
  file: string
  kind: 'dark' | 'flat'
  written_utc: string
  frames: number | null
  /** The saved master (a 32-bit float picture of the average of the frames); null for an older entry that has only its frames. */
  master?: string | null
  master_bytes?: number | null
  /** The individual frames are still on the drive (an older entry, or the setting keeps them). */
  frames_kept?: boolean
  frame_bytes?: number
  settings: CalKeyJson
  /** A flat: the exposure it was taken at (its settings carry the imaging exposure restored afterwards) and the dark that goes with it. */
  flat_exposure_us?: number | null
  flat_dark?: { file: string | null; match: 'exact' | 'temperature' | 'nearest' | 'none'; differs: string[] } | null
  /** A dark at another exposure than the camera's, both under 2 ms: applied all the same. */
  short_exposure?: boolean
  /** A dark taken for one flat (its .ser). */
  flat_for?: string | null
  differs: string[]
  matches: boolean
  chosen: boolean
  in_live_view: boolean
}
/** What the recorder applies for one step under the plan: `skipped` (the person's choice), `pin_not_fitting` (the chosen master `chosen` differs in `differs`: nothing is applied) or `pin_missing`. */
export interface Pick { file: string | null; match: 'exact' | 'temperature' | 'nearest' | 'none' | 'skipped' | 'pin_not_fitting' | 'pin_missing'; differs: string[]; chosen?: string | null; exposure_us?: number | null }
/** What the person decided for a step (`PUT /calibration/plan`): the best fit, none, or one master of the library. */
export type PlanChoice = 'auto' | 'skip' | { file: string }
export interface Plan { dark: PlanChoice; flat: PlanChoice; flat_dark: PlanChoice; /** the steps that are only the profile's default (the planet's flat is skipped until Automatic is chosen) */ defaulted: ('dark' | 'flat' | 'flat_dark')[] }
export interface Library { camera: string | null; /** the camera's key now */ settings?: CalKeyJson; dark: Pick | null; flat: Pick | null; /** the flat dark the recorder applies under the plan */ flat_dark?: Pick | null; plan?: Plan; files: LibraryFile[]; keep_frames?: boolean }

/** The plan changed (here or by Choose / Skip): every part of the page that shows the library reads it again. */
let planVersion = 0
const planWatchers = new Set<() => void>()
export const calibrationPlanChanged = () => { planVersion++; planWatchers.forEach((f) => f()) }
const watchPlan = (f: () => void) => { planWatchers.add(f); return () => { planWatchers.delete(f) } }

const CAL_CONTROLS = ['exposure_us', 'gain', 'offset', 'high_bit_depth']
/** Parts of the page that ask for the same library at the same moment (the Record row, the status-bar signal, the sheet) share one reading. */
let recent: { key: string; at: number; p: Promise<Library> } | null = null
function readLibrary(key: string): Promise<Library> {
  if (recent && recent.key === key && Date.now() - recent.at < 2000) return recent.p
  const p = api<Library>('GET', '/calibration')
  recent = { key, at: Date.now(), p }
  p.catch(() => { if (recent?.p === p) recent = null })
  return p
}

/** The camera's calibration library with what differs from the camera now (`GET /calibration`: the matcher the recorder uses). */
export function useLibrary(status: Status | null, live = true, reload = 0): Library | null {
  const [lib, setLib] = useState<Library | null>(null)
  const key = `${status?.camera?.name ?? ''}|${status?.darks?.name ?? ''}|${status?.flats?.name ?? ''}|${status?.capture.state ?? ''}|${status?.roi ? [status.roi.x, status.roi.y, status.roi.width, status.roi.height].join('x') : ''}|${status?.camera?.binning ?? ''}|${status?.optics?.setup?.active ?? ''}|${status?.filter_wheel?.filter ?? ''}`
  // only the controls a master depends on: a reading that changes by itself must not read the library again and again (the library is scanned by the engine)
  const exp = status?.camera?.controls?.filter((c) => CAL_CONTROLS.includes(c.id)).map((c) => c.value).join(',') ?? ''
  const plans = useSyncExternalStore(watchPlan, () => planVersion)
  useEffect(() => {
    if (!live || !status?.camera) { setLib(null); return }
    let on = true
    readLibrary(`${key}|${exp}|${reload}|${plans}`).then((l) => on && setLib(l)).catch((e) => reportError(e, t('calibrationmodal.reading_the_calibration_library')))
    return () => { on = false }
  }, [live, key, exp, reload, plans]) // eslint-disable-line react-hooks/exhaustive-deps
  return lib
}

const baseName = (p: string) => p.split('/').slice(-1)[0].replace(/(_master\.fits|\.ser)$/, '')
const mb = (b: number) => t('calibrationmodal.b_mb', { b: (b / 1e6).toFixed(b < 1e7 ? 1 : 0) })
const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1)
const ms = (us: number | null) => (us == null ? null : t('calibrationmodal.us_ms', { us: (us / 1000).toFixed(us < 10000 ? 2 : 0) }))

/** The one line of the Camera tab's row: what is applied to the live view and whether it fits the camera now. */
export function calibrationLine(status: Status | null): string {
  const f = status?.flats, d = status?.darks
  const dv = darkView(status)
  const parts: string[] = []
  parts.push(f?.available ? (f.applied ? (status?.filter_wheel?.filter ? t('calibrationmodal.flat_applied_for', { filter: status.filter_wheel.filter }) : t('calibrationmodal.flat_applied')) : t('calibrationmodal.flat_off')) : t('calibrationmodal.no_flat'))
  // an uncooled camera whose dark differs only in temperature: applied, the difference stated (the green tone is the row's, in the Camera tab)
  parts.push(d?.available ? (d.applied ? (dv.temp ? t('calibrationmodal.dark_applied_temp', { difference: darkDeltaText(dv.temp.delta) }) : t('calibrationmodal.dark_applied')) : t('calibrationmodal.dark_off')) : t('calibrationmodal.no_dark'))
  const bad: string[] = []
  if (f?.available && f.applied && f.differs.length) bad.push(t('calibrationmodal.flat_differs_differs', { differs: f.differs.join(', ') }))
  if (d?.available && d.applied && !d.matches_camera && !dv.temp) bad.push(t('calibrationmodal.dark_differs_differs', { differs: d.differs.join(', ') || t('calibrationmodal.a_setting') }))
  if (bad.length) return `${parts.join(' · ')} · ${bad.join(' · ')}`
  if (dv.temp) return parts.join(' · ')
  if (f?.available && d?.available && f.applied && d.applied) return t('calibrationmodal.parts_both_match', { parts: parts.join(' · ') })
  return parts.join(' · ')
}

/** What a flat row says about its flat dark: the dark at the flat's own exposure, or that the flat carries its dark current. */
function FlatDarkLine({ f }: { f: LibraryFile }) {
  const d = f.flat_dark
  if (d?.file && d.match === 'exact') return <div className="hint-text" data-testid="flat-dark-line">{t('calibrationmodal.flat_dark_matches_file_it', { file: baseName(d.file) })}</div>
  if (d?.file) return (
    <div className="hint-text" data-testid="flat-dark-line">
      {t('calibrationmodal.flat_dark_none_that_fits', { file: baseName(d.file), differs: d.differs.join(', ') })}
      {d.differs.includes('exposure') && <span data-testid="flat-dark-hint"> {t('calibrationmodal.flat_dark_take_some')}</span>}
    </div>
  )
  return <div className="hint-text" data-testid="flat-dark-line">{t('calibrationmodal.flat_dark_none_the_flat')}</div>
}

function Rows({ kind, lib }: { kind: 'dark' | 'flat'; lib: Library | null }) {
  const pick = kind === 'dark' ? lib?.dark : lib?.flat
  const files = (lib?.files ?? []).filter((f) => f.kind === kind)
  const word = kind === 'dark' ? 'dark' : 'flat'
  return (
    <div>
      <div className="cal-auto" role="status">
        <b>{kind === 'flat' ? t('calibrationmodal.automatic_newest_flat_that_fits') : t('calibrationmodal.automatic_best_match')}</b>
        <div className="hint-text">
          {!lib ? t('calibrationmodal.reading_the_library')
            : pick?.match === 'skipped' ? t('calibrationmodal.skipped_by_choice', { word })
            : pick?.match === 'pin_not_fitting' ? t('calibrationmodal.chosen_not_fitting', { word })
            : pick?.file ? <>{rich('calibrationmodal.the_recorder_uses_file', { file: baseName(pick.file) })}{pick.match === 'exact' ? t('calibrationmodal.settings_match') : pick.match === 'temperature' ? t('calibrationmodal.taken_at_another_sensor_temperature') : t('calibrationmodal.nearest_differs_in_differs_so', { differs: pick.differs.join(', ') })}.</>
            : <>{t('calibrationmodal.no_word_in_this_camera', { word })}</>}
        </div>
      </div>
      {files.length > 0 && (
        <ul className="setup-list cal-list" aria-label={t('calibrationmodal.word_s_in_the_library', { word: cap(word) })}>
          {files.map((f) => (
            <li key={f.file} className="setup-row">
              <div className="setup-row-head">
                <b>{baseName(f.file)}</b>
                <span className={`tag ${f.matches ? 'ok' : 'warn'}`}>{f.matches ? t('calibrationmodal.matches') : t('calibrationmodal.differs_differs', { differs: f.differs.join(', ') })}</span>
                {f.chosen && <span className="tag">{kind === 'flat' ? t('calibrationmodal.newest_that_fits') : t('calibrationmodal.automatic_pick')}</span>}
                {f.in_live_view && <span className="tag">{t('calibrationmodal.in_the_live_view')}</span>}
                {kind === 'dark' && f.flat_for && <span className="tag">{t('calibrationmodal.flat_dark')}</span>}
              </div>
              <div className="hint-text">{f.written_utc ? f.written_utc.slice(0, 10) : ''}{f.frames != null ? (f.master ? t('calibrationmodal.master_of_frames_frames', { frames: f.frames }) : t('calibrationmodal.frames_frames_not_yet_saved', { frames: f.frames })) : ''}{f.master && f.frames_kept ? t('calibrationmodal.the_frames_are_kept_too', { frame_bytes: mb(f.frame_bytes ?? 0) }) : ''}{kind === 'dark' && ms(f.settings.exposure_us) ? ` · ${ms(f.settings.exposure_us)}` : ''}{f.settings.gain != null ? t('calibrationmodal.gain_gain', { gain: Math.round(f.settings.gain) }) : ''}{kind === 'flat' && f.settings.setup ? ` · ${f.settings.setup}` : ''}{kind === 'flat' ? (f.settings.filter ? t('calibrationmodal.through_filter', { filter: f.settings.filter }) : t('calibrationmodal.no_filter_recorded')) : ''}{kind === 'flat' && ms(f.flat_exposure_us ?? null) ? t('calibrationmodal.taken_at_flat_exposure_us', { flat_exposure_us: ms(f.flat_exposure_us ?? null) }) : ''}</div>
              {kind === 'flat' && <FlatDarkLine f={f} />}
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}

interface Report { dry_run: boolean; items: { action: string; remove_frames: boolean }[]; converted: number; already_masters: number; skipped: number; frames_removed: number; frame_bytes: number; master_bytes_new: number; freed: number }

/** How the library is stored: only the stacked master of a flat or dark is kept (the frames are deleted once it is saved and read back),
 *  unless this is switched on. Older entries that still have their frames can be converted: look first, then do. */
function Storage({ lib, onChanged }: { lib: Library | null; onChanged: () => void }) {
  const { err, busy, run } = useAction()
  const [report, setReport] = useState<Report | null>(null)
  const [confirm, setConfirm] = useState(false)
  const old = (lib?.files ?? []).filter((f) => f.frames_kept)
  const oldBytes = old.reduce((n, f) => n + (f.frame_bytes ?? 0), 0)
  const convert = (remove: boolean) => run(async () => { await api('POST', '/calibration/masters', { dry_run: false, remove_frames: remove }); setReport(null); setConfirm(false); onChanged() })
  return (
    <div data-testid="cal-storage">
      <h3 className="cal-h">{t('calibrationmodal.storage')}</h3>
      <Switch label={t('calibrationmodal.keep_the_individual_frames_of')} checked={!!lib?.keep_frames} disabled={!lib}
        onChange={(on) => run(async () => { await api('PUT', '/calibration/keep-frames', { enabled: on }); onChanged() })}
        hint={t('calibrationmodal.off_a_new_flat_or')} />
      {old.length > 0 && (
        <div>
          <p className="hint-text">{old.length} {old.length === 1 ? t('calibrationmodal.entry_still_has') : t('calibrationmodal.entries_still_have')}{' '}{t('calibrationmodal.its_individual_frames_oldbytes_converting', { oldBytes: mb(oldBytes) })}</p>
          <div className="btnrow tight">
            <button type="button" className="grow" disabled={busy} onClick={() => run(async () => { setReport(await api<Report>('POST', '/calibration/masters', { dry_run: true, remove_frames: true })) })}>{t('calibrationmodal.check_what_converting_would_free')}</button>
          </div>
          {report && (
            <p className="hint-text" role="status" data-testid="cal-convert-report">
              {t('calibrationmodal.converted_to_convert_already_masters', { converted: report.converted, already_masters: report.already_masters })}{report.skipped ? t('calibrationmodal.skipped_left_alone', { skipped: report.skipped }) : ''}{t('calibrationmodal.deleting_the_frames_would_free', { value: mb(Math.max(0, report.freed)), frame_bytes: mb(report.frame_bytes), master_bytes_new: mb(report.master_bytes_new) })}</p>
          )}
          {report && !confirm && (
            <div className="btnrow tight">
              <button type="button" className="grow" disabled={busy} onClick={() => convert(false)}>{t('calibrationmodal.make_masters_keep_the_frames')}</button>
              <button type="button" className="grow" disabled={busy} onClick={() => setConfirm(true)}>{t('calibrationmodal.make_masters_and_delete_the')}</button>
            </div>
          )}
          {confirm && (
            <div className="confirm" role="alertdialog" aria-label={t('calibrationmodal.delete_the_frames')}>
              <p>{t('calibrationmodal.each_master_is_saved_and')}</p>
              <div className="btnrow tight">
                <button type="button" className="grow" onClick={() => setConfirm(false)}>{t('calibrationmodal.cancel')}</button>
                <button type="button" className="primary grow" disabled={busy} onClick={() => convert(true)}>{t('calibrationmodal.delete_the_frames')}</button>
              </div>
            </div>
          )}
        </div>
      )}
      <ErrorLine error={err} />
    </div>
  )
}

/** The library level of the Darks and flats sheet: every master of the open camera with a match tag, the live-view switches, taking new ones the old way, and Storage. */
export function LibraryView({ status, lib, onChanged }: { status: Status | null; lib: Library | null; onChanged: () => void }) {
  const [seg, setSeg] = useState<'flat' | 'dark'>('flat')
  return (
    <>
      <p className="hint-text" role="status">{calibrationLine(status)}</p>
      <Segmented label={t('calibrationmodal.flats_or_darks')} value={seg} options={[{ id: 'flat', label: t('calibrationmodal.flats') }, { id: 'dark', label: t('calibrationmodal.darks') }]} onChange={setSeg} />
      <Rows kind={seg} lib={lib} />
      <h3 className="cal-h">{t('calibrationmodal.live_view_and_new_ones')}</h3>
      {seg === 'flat' ? <Flats status={status} /> : <Darks status={status} />}
      <Storage lib={lib} onChanged={onChanged} />
      <p className="hint-text">{t('calibrationmodal.recordings_stay_raw_stacking_picks')}</p>
    </>
  )
}
