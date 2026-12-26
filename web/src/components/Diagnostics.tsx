import { useEffect, useRef, useState } from 'react'
import { api, Status } from '../api'
import { ErrorLine, Switch, useAction } from './ui'
import { InlineConfirm } from './InlineConfirm'
import { t, rich } from '../i18n'
import { onDesktop, onMac } from '../platform'

type Diag = {
  available: boolean
  reason?: string
  progress?: { state?: 'running' | 'done' | 'failed'; step?: string; error?: string | null; camera_test?: boolean }
  file?: { name: string; bytes: number } | null
  recorder?: boolean
  crashes?: number
  /** false on Windows: the server cannot stop itself to test the cameras. */
  camera_test?: boolean
}

const kb = (b: number) => (b >= 1e6 ? t('diagnostics.b_mb', { b: (b / 1e6).toFixed(1) }) : t('diagnostics.value_kb', { value: Math.max(1, Math.round(b / 1e3)) }))
/** "skyctl-diag-2026-12-08_143000.tgz" (a `.zip` on Windows) to "2026-12-08 14:30" (the name is local time). */
const madeAt = (n: string) => n.replace(/^skyctl-diag-/, '').replace(/\.(tgz|zip)$/, '').replace('_', ' ').replace(/(\d\d)(\d\d)(\d\d)$/, '$1:$2')

/** One button that makes the file we ask for when something does not work, and one that downloads it: no terminal needed. */
/** `ask`: making the file is confirmed in place first (the deep-sky screen: the route is tagged as one that moves). */
export function Diagnostics({ status, ask }: { status: Status | null; ask?: boolean }) {
  const [pending, setPending] = useState(false)
  const [d, setD] = useState<Diag | null>(null)
  const [cameraTest, setCameraTest] = useState(true)
  const [waiting, setWaiting] = useState(false) // the app is stopped for the camera test and comes back by itself
  const [started, setStarted] = useState(false)
  const { err, busy, run } = useAction()
  const timer = useRef<number | undefined>(undefined)
  const recording = !!status && status.capture.state !== 'idle'
  const running = d?.progress?.state === 'running' || started
  const noTest = d?.camera_test === false
  const desktop = onDesktop(status)
  const mac = onMac(status)

  useEffect(() => {
    let live = true
    const poll = async () => {
      try {
        const v = await api<Diag>('GET', '/diag')
        if (!live) return
        setD(v)
        setWaiting(false)
        if (v.progress?.state !== 'running') setStarted(false)
      } catch {
        if (live && started) setWaiting(true) // no answer while the app restarts for the camera test
      }
      if (live) timer.current = window.setTimeout(poll, running ? 2000 : 8000)
    }
    void poll()
    return () => { live = false; window.clearTimeout(timer.current) }
  }, [running, started])

  const make = () => run(async () => {
    setStarted(true)
    try { await api('POST', '/diag/collect', { camera_test: cameraTest && !recording && !noTest }) } catch (e) { setStarted(false); throw e }
  })

  if (d && !d.available) return <p className="hint-text">{d.reason ?? t('diagnostics.not_available_here')}</p>
  const p = d?.progress
  return (
    <div className="diag">
      <p className="hint-text">
        {rich(desktop ? (mac ? 'macos.diag_what' : 'windows.diag_what') : 'diagnostics.if_a_camera_or_a')}</p>
      <Switch label={t('diagnostics.also_test_the_cameras_interrupts')} checked={cameraTest && !recording && !noTest} disabled={recording || running || noTest} onChange={setCameraTest}
        hint={t(noTest ? (mac ? 'macos.diag_camera_test' : 'windows.diag_camera_test') : 'diagnostics.the_app_stops_for_about')} />
      {recording && !noTest && <p className="hint-text">{t('diagnostics.a_recording_is_running_so')}</p>}
      {pending ? (
        <InlineConfirm label={t('confirm.diag_label')} action={t('confirm.diag_do')} text={t('confirm.diag_text')} onCancel={() => setPending(false)} onConfirm={() => { setPending(false); void make() }} />
      ) : <button type="button" className="primary wide" disabled={busy || running} onClick={() => (ask ? setPending(true) : void make())}>{running ? t('diagnostics.making_the_file') : t('diagnostics.make_the_diagnostic_file')}</button>}
      {running && <p className="hint-text" role="status">{waiting ? t('diagnostics.the_app_is_restarting_after') : (p?.step ? t('diagnostics.working_step', { step: p.step }) : t('diagnostics.starting'))}</p>}
      {p?.state === 'failed' && !running && <p className="hint-text" role="alert">{t('diagnostics.failed_try_again', { reason: p.error ?? t('diagnostics.unknown_reason') })}</p>}
      {d?.file && !running && (
        <div className="diag-file">
          <a className="btn-link wide" href="/api/diag/download" download={d.file.name}>{t('diagnostics.download_name', { name: d.file.name })}</a>
          <p className="hint-text">{t(desktop ? (mac ? 'macos.diag_made' : 'windows.diag_made') : 'diagnostics.made_name_the_computer_s', { name: madeAt(d.file.name), bytes: kb(d.file.bytes) })}</p>
        </div>
      )}
      <p className="hint-text">
        {d?.recorder
          ? `A crash recorder is running in the background${d.crashes ? `, and it has caught ${d.crashes} crash${d.crashes === 1 ? '' : 'es'}: they are in the file` : t('diagnostics.if_the_app_crashes_make')}.`
          : t('diagnostics.the_crash_recorder_is_off')}
      </p>
      <ErrorLine error={err} />
    </div>
  )
}
