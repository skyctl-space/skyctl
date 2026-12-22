import { useEffect, useRef, useState } from 'react'
import { api, reportError, Status } from '../api'
import { adoptMode, applySetting, cameraKey, remember, settingFor, useExposureMode } from '../exposureMode'
import { useStretch } from '../stretch'
import { ErrorLine, Segmented, useAction } from './ui'
import { t as tx, rich } from '../i18n'
import { Modal } from './Modal'

/** The presets of the long exposure; only those the camera can do are offered (an ASI goes to 2000 s, other makes less). */
const PRESETS = [2, 5, 10, 20, 30, 60, 120, 180, 300, 600]
const label = (s: number) => (s >= 1 ? `${Number.isInteger(s) ? s : s.toFixed(1)} s` : tx('longexposure.seconds_ms', { seconds: Math.round(s * 1000) }))

/** Video or long exposure: the presets of the long one, and what it is for. */
export function LongExposure({ status }: { status: Status | null }) {
  const [mode] = useExposureMode()
  const { err, run } = useAction()
  const cam = status?.camera
  const exp = cam?.controls.find((c) => c.id === 'exposure_us')
  if (!cam || !exp) return null
  const seconds = exp.value / 1e6
  const presets = PRESETS.filter((p) => p * 1e6 <= exp.max)
  const setExposure = (s: number) => run(() => api('PUT', '/camera/control', { id: 'exposure_us', value: Math.min(exp.max, Math.max(exp.min, s * 1e6)) }))
  return (
    <div className="longexp">
      {mode === 'long' ? (
        <>
          <Segmented<string> label={tx('longexposure.long_exposure_time')} value={presets.includes(Math.round(seconds * 10) / 10) ? String(Math.round(seconds * 10) / 10) : ''} onChange={(v) => void setExposure(parseFloat(v))}
            options={presets.map((p) => ({ id: String(p), label: label(p) }))} />
          <p className="hint-text">{rich('longexposure.press_expose_the_record_button', { seconds: label(seconds) })}</p>
        </>
      ) : (
        <p className="hint-text">{rich('longexposure.short_exposures_many_pictures_a')}</p>
      )}
      <ErrorLine error={err} />
    </div>
  )
}

/** How far into the exposure the camera is, while one runs (long exposure mode, after Expose): seconds in and the whole exposure; otherwise null. */
export function useExposureProgress(status: Status | null): { into: number; total: number } | null {
  const cam = status?.camera
  const exp = cam?.controls.find((c) => c.id === 'exposure_us')
  const exposing = !!cam?.exposing
  const since = useRef(Date.now())
  const was = useRef(false)
  const [, tick] = useState(0)
  if (exposing && !was.current) since.current = Date.now()
  was.current = exposing
  useEffect(() => { if (!exposing) return; const t = setInterval(() => tick((n) => n + 1), 250); return () => clearInterval(t) }, [exposing])
  if (!exposing || !exp) return null
  const total = exp.value / 1e6
  return { into: Math.min(total, (Date.now() - since.current) / 1000), total }
}

/** The bar's content, for the Exposure widget on the stage. */
export function ExposureBar({ p }: { p: { into: number; total: number } }) {
  return (
    <div className="exp-progress-body" role="status" aria-live="off" data-testid="exposure-progress">
      <div className="exp-bar"><div style={{ width: `${(100 * p.into) / p.total}%` }} /></div>
      <span>{p.into >= p.total ? tx('longexposure.waiting_for_the_picture') : tx('longexposure.exposing_into_of_total', { into: p.into.toFixed(0), total: label(p.total) })}</span>
    </div>
  )
}

/** Video or Still, beside the record control on every tab. Switching sets the exposure and the stretch of the mode (see exposureMode.ts). */
export function ModeSwitch({ status }: { status: Status | null }) {
  const [mode, setMode] = useExposureMode()
  const [stretch] = useStretch()
  const exp = status?.camera?.controls.find((c) => c.id === 'exposure_us')
  const idle = status?.capture.state === 'idle'
  // Still needs the camera free of the tracker and the guider (they read the live picture): Still stays available, and the press asks first (what it stops
  // and that Video does not bring them back); nothing is stopped by itself and nothing is started again by itself (the mount is never moved silently).
  const blocked = !!status?.tracking || (status?.guiding?.state ?? 'off') !== 'off'
  const [stopping, setStopping] = useState(false)
  const [ask, setAsk] = useState(false)
  // The server has one mode. This page sends its own when it loads (or a camera is opened: the server starts in Video) and when the user presses a
  // button; any other difference means another page changed it, and this page follows (sending it back made two pages in different modes take
  // turns every 2 s, #358).
  const want = mode === 'long'
  const have = status?.camera?.manual_exposure
  const sent = useRef<boolean | null>(null)
  const tries = useRef(0)
  const pushWanted = useRef(false)
  const inflight = useRef(false)
  const wantRef = useRef(want)
  wantRef.current = want
  const pushedAt = useRef(0)
  const acked = useRef<{ v: boolean; at: number } | null>(null)
  const synced = useRef<string | null>(null)
  const [retry, setRetry] = useState(0)
  const camId = cameraKey(status?.camera)
  useEffect(() => {
    if (!status?.camera || have === undefined) return
    // Still cannot start while tracking or guiding runs: the page does not show a mode the server will refuse (it would hide Snap and Expose)
    if (blocked && want && have === false && !stopping) { adoptMode('video'); return }
    // The status can lag behind a push the server has just answered (#474): it still shows the mode before it, which may be the one the user pressed in the
    // meantime. Then it is not "in agreement": the server has what the push said, and the user's press is sent.
    const ack = acked.current && Date.now() - acked.current.at < 2500 ? acked.current.v : null
    if (have === want && (ack === null || ack === want)) { sent.current = null; pushWanted.current = false; synced.current = camId; return }
    if (!idle) return
    // a push is on its way: what the status shows now is not the server's last word (#474); when the push is answered the page's mode is sent again
    // if the user changed it meanwhile, and the status is judged after that
    if (inflight.current) return
    // just sent: the status has not caught up yet (and if the other page then overrides it, this page follows once the wait is over)
    if (!pushWanted.current && Date.now() - pushedAt.current < 2500) return
    if (synced.current !== camId) { synced.current = camId; pushWanted.current = true }
    if (!pushWanted.current) { adoptMode(have ? 'long' : 'video'); return }
    if (sent.current === want) return
    // The user's last press is the last word (#474): a push still on its way when the user presses the other button must not be the one that
    // stays on the server, so when a push is answered and the page wants something else by now, that is sent at once, until the server has it.
    const send = (v: boolean) => {
      pushedFor.current = camId
      sent.current = v
      inflight.current = true
      // a refusal (the camera busy while the page reloads) is not a change of mind: the mode stays what the user chose, and the server is asked again
      // a few times; if it stays refused the screen says so (the choice is still kept)
      api('PUT', '/camera/manual-exposure', { enabled: v }).then(() => {
        if (wantRef.current !== v) { send(wantRef.current); return }
        inflight.current = false
        acked.current = { v, at: Date.now() }
        tries.current = 0; pushWanted.current = false; pushedAt.current = Date.now(); setTimeout(() => setRetry((n) => n + 1), 2600)
      }).catch((e) => {
        inflight.current = false
        sent.current = null
        if (tries.current++ >= 4) {
          // given up: the page follows the server again (it stays in the mode it has) instead of showing a mode the camera is not in
          reportError(e, wantRef.current ? tx('longexposure.switching_to_still_the_camera') : tx('longexposure.switching_to_video'))
          tries.current = 0; pushWanted.current = false
          adoptMode(have ? 'long' : 'video')
          return
        }
        setTimeout(() => setRetry((n) => n + 1), 2000)
      })
    }
    send(want)
  }, [want, have, idle, camId, retry, blocked]) // eslint-disable-line react-hooks/exhaustive-deps
  // each mode keeps its own exposure and stretch for this camera: a change made while in the mode is remembered. The page puts a mode's setting on the
  // box only when it has just changed the box's mode itself (a press, or its push after a camera was opened); a page that loads while the box already
  // is in its mode follows the box and never sends what it remembers (it reset the exposure of a running box to an old value, 2026-12-17)
  const camKey = cameraKey(status?.camera)
  const inSync = have === want
  const put = useRef<string | null>(null)
  const justPut = useRef(false)
  const pressed = useRef<string | null>(null)
  const pushedFor = useRef<string | null>(null) // the camera whose box mode this page changed (its push): only then is a remembered setting put back
  useEffect(() => {
    if (!camKey || !exp || !inSync || !idle) return
    const k = `${camKey}|${mode}`
    if (put.current === k) return
    put.current = k
    justPut.current = true // the exposure shown now is the one before this was put back: not what to remember
    const s = settingFor(camKey, mode)
    // a press already put the mode's setting back (setMode): doing it again here, when the server has followed, would overwrite what was set
    // in between (by the user or through the API, #474)
    const pressedNow = pressed.current === k
    pressed.current = null
    const pushedNow = pushedFor.current === camKey
    pushedFor.current = null
    if (s && pressedNow) return
    if (s && pushedNow) applySetting(s, { exposureUs: exp.value, stretch })
    else remember(camKey, mode, { exposureUs: exp.value, stretch })
  }, [camKey, mode, inSync, idle]) // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    // what is set while in a mode is that mode's setting (not before its own has been put back above)
    if (justPut.current) { justPut.current = false; return }
    if (camKey && exp && inSync && idle && put.current === `${camKey}|${mode}`) remember(camKey, mode, { exposureUs: exp.value, stretch })
  }, [camKey, mode, exp?.value, stretch, inSync, idle]) // eslint-disable-line react-hooks/exhaustive-deps
  if (!exp) return null
  const opt = (id: 'video' | 'long', text: string, name: string) => (
    <button type="button" role="radio" aria-checked={mode === id} aria-label={name} className={mode === id ? 'on' : ''} disabled={!idle || stopping} onClick={() => { if (id === 'long' && blocked && mode !== 'long') { setAsk(true); return } pushWanted.current = true; if (camKey && id !== mode) pressed.current = `${camKey}|${id}`; setMode(id, { exposureUs: exp.value, stretch }, camKey) }}>{text}</button>
  )
  const stopAndSwitch = async () => {
    setAsk(false)
    setStopping(true)
    try {
      if (status?.guiding && status.guiding.state !== 'off') await api('POST', '/guiding/stop')
      if (status?.tracking) await api('POST', '/tracking/stop')
      pushWanted.current = true
      if (camKey) pressed.current = `${camKey}|long`
      setMode('long', { exposureUs: exp.value, stretch }, camKey)
      window.setTimeout(() => setStopping(false), 4000) // the status catches up (tracking off) before the page may follow the server again
    } catch (e) { reportError(e, tx('longexposure.switching_to_still_the_camera')); setStopping(false) }
  }
  return (
    <div className="mode-wrap">
      <div className="seg mode-seg" role="radiogroup" aria-label={tx('longexposure.exposure_mode')} data-tour="exposure-mode">
        {opt('video', tx('longexposure.video'), tx('longexposure.video'))}
        {opt('long', tx('longexposure.still'), tx('longexposure.still'))}
      </div>
      {ask && (
        <Modal title={tx('longexposure.confirm_title')} onClose={() => setAsk(false)} className="still-ask">
          <div className="modal-view" data-testid="still-ask">
            <div className="modal-body"><p>{tx('longexposure.confirm_text')}</p></div>
            <div className="modal-foot">
              <div className="btnrow">
                <button type="button" className="grow" data-testid="still-keep-video" onClick={() => setAsk(false)}>{tx('longexposure.keep_video')}</button>
                <button type="button" className="primary grow" data-testid="still-proceed" disabled={!idle || stopping} onClick={() => void stopAndSwitch()}>{tx('longexposure.confirm_proceed')}</button>
              </div>
            </div>
          </div>
        </Modal>
      )}
    </div>
  )
}
