// "Before the night": the three tasks of an evening as tiles under the drawing. Each opens its sheet beside the live view; opening starts nothing.
import { useEffect, useState, type ReactNode } from 'react'
import { api, type PolarSaved, type Status } from '../../api'
import { ToneIcon, type Tone } from '../../components/ui'
import { t } from '../../i18n'
import { formatTime } from '../../timeofday'
import { activeRun } from '../plan/run'
import { autofocusState, calibrationState, polarState, type RowId, type TaskState } from './Equipment'

const hm = (unix: number) => formatTime(new Date(unix * 1000))

/** The badge of a tile: done, to do, running or failed, from the same task state as the list's row. */
function badge(st: TaskState, done: boolean): { tone: Tone; text: string } {
  if (st.key.endsWith('state_running')) return { tone: 'rec', text: t('deepsky.equipment.state_running') }
  if (st.key.endsWith('state_failed')) return { tone: 'bad', text: t('deepsky.equipment.state_failed') }
  if (st.key.endsWith('state_redo')) return { tone: 'warn', text: t('deepsky.rig.redo') }
  return done ? { tone: 'ok', text: t('deepsky.rig.done') } : { tone: 'warn', text: t('deepsky.rig.todo') }
}

const PICTURES: Partial<Record<RowId, ReactNode>> = {
  calibration: <svg viewBox="0 0 62 62" width="40" height="40">{[0, 1, 2].map((i) => <rect key={i} x={6 + i * 5} y={6 + i * 5} width="34" height="34" rx="2" />)}</svg>,
  polar: <svg viewBox="-30 -30 60 60" width="40" height="40"><circle r="26" /><circle r="14" /><circle r="4" /><path d="M-30 0H30M0 -30V30" /></svg>,
  autofocus: <svg viewBox="0 0 62 50" width="40" height="34"><path d="M4 6C18 44 44 44 58 6" strokeDasharray="3 3" /><path d="M4 46H58" /></svg>,
}

function usePolarSaved(status: Status | null, again: unknown = status?.polar?.state): PolarSaved | null {
  const [saved, setSaved] = useState<PolarSaved | null>(null)
  const asked = !!status // no status: nothing is shown, nothing is read
  useEffect(() => { if (asked) api<PolarSaved>('GET', '/polar/saved').then(setSaved).catch(() => {}) }, [asked, again])
  return saved
}
const calibrationDone = (s: Status) => calibrationState(s).key.endsWith('state_ready')
const polarDone = (s: Status, saved: PolarSaved | null) => s.polar?.measurement?.error.total_arcmin != null || !!saved?.last
const autofocusDone = (s: Status) => autofocusState(s).key.endsWith('state_done_today')

/** The badge of each task, the same word on the tiles and on the list's rows. */
export function useTaskBadges(status: Status | null): Partial<Record<RowId, { tone: Tone; text: string }>> {
  // read once for the list: a run's own result is in the status
  const saved = usePolarSaved(status, null)
  if (!status) return {}
  const cal = calibrationState(status)
  return {
    // a list row has room to say how many are missing; a tile says To do
    calibration: cal.key.endsWith('state_missing') ? { tone: 'warn', text: t(cal.key, cal.params) } : badge(cal, calibrationDone(status)),
    polar: badge(polarState(status), polarDone(status, saved)),
    autofocus: badge(autofocusState(status), autofocusDone(status)),
  }
}

export function BeforeNight({ status, open }: { status: Status; open: (id: RowId) => void }) {
  const saved = usePolarSaved(status)
  const running = !!activeRun(status)
  const d = status.darks, f = status.flats, sf = status.star_focus
  const measured = status.polar?.measurement?.error.total_arcmin
  const last = saved?.last
  const tiles: { id: RowId; title: string; lines: [string, string]; state: TaskState; done: boolean }[] = [
    {
      id: 'calibration', title: t('deepsky.equipment.darks_flats'), state: calibrationState(status), done: calibrationDone(status),
      lines: [
        d?.available && d.exposure_us != null ? (d.temp_c != null ? t('deepsky.rig.dark_at', { seconds: Number((d.exposure_us / 1e6).toFixed(1)), temp: Math.round(d.temp_c) }) : t('deepsky.rig.dark', { seconds: Number((d.exposure_us / 1e6).toFixed(1)) })) : t('deepsky.rig.no_dark'),
        f?.available ? t('deepsky.rig.flats_there') : t('deepsky.rig.flats_none'),
      ],
    },
    {
      id: 'polar', title: t('deepsky.p_polar'), state: polarState(status), done: polarDone(status, saved),
      lines: [
        measured != null ? t('deepsky.rig.polar_now', { error: measured.toFixed(1) }) : last ? t('deepsky.rig.polar_at', { error: last.total_arcmin.toFixed(1), time: hm(last.at_unix) }) : t('deepsky.rig.polar_none'),
        status.mount && status.camera && status.solver?.ready ? t('deepsky.rig.polar_stars') : t('deepsky.rig.polar_needs'),
      ],
    },
    {
      id: 'autofocus', title: t('deepsky.equipment.autofocus'), state: autofocusState(status), done: autofocusDone(status),
      lines: [
        sf?.phase === 'done' && sf.ended_unix != null && sf.best_hfr_px != null ? t('deepsky.rig.af_at', { time: hm(sf.ended_unix), hfr: sf.best_hfr_px.toFixed(1) }) : t('deepsky.rig.af_not_tonight'),
        status.focuser?.temperature_c != null ? t('deepsky.rig.focuser_temp', { temp: status.focuser.temperature_c.toFixed(1) }) : status.focuser ? '' : t('deepsky.focus_no_focuser'),
      ],
    },
  ]
  return (
    <section className="rig-before" aria-label={t('deepsky.rig.before')} data-testid="eq-before">
      <div className="rig-before-head"><h3>{t('deepsky.rig.before')}</h3><span id="rig-before-hint" className={running ? 'gate-why' : undefined}>{t(running ? 'deepsky.rig.before_running' : 'deepsky.rig.before_hint')}</span></div>
      <div className="rig-tiles">
        {tiles.map((x) => {
          const b = badge(x.state, x.done)
          return (
            <div key={x.id} className="rig-tile" data-testid={`eq-tile-${x.id}`}>
              <span className="rig-pv" aria-hidden="true">{PICTURES[x.id]}</span>
              <div className="rig-tt">
                <b>{x.title}</b>
                <span>{x.lines[0]}</span>
                <span>{x.lines[1] || '\u00a0'}</span>
                <div className="rig-act">
                  <button type="button" data-testid={`eq-open-${x.id}`} disabled={running} aria-describedby={running ? 'rig-before-hint' : undefined} aria-label={t(x.done ? 'deepsky.rig.open_task' : 'deepsky.rig.start_task', { task: x.title })} onClick={() => open(x.id)}>{t(x.done ? 'deepsky.rig.open' : 'deepsky.rig.start')}</button>
                  <span className={`badge ${b.tone}`} data-testid={`eq-tile-state-${x.id}`}><ToneIcon tone={b.tone} size={10} /> {b.text}</span>
                </div>
              </div>
            </div>
          )
        })}
      </div>
    </section>
  )
}
