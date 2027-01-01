import { useState } from 'react'
import { api, Status } from '../api'
import { PROFILES, profileOf } from '../profile'
import { useAction, ErrorLine } from './ui'
import { setupLine } from './OpticalSetups'
import { t, rich } from '../i18n'
import { PlanetHelperButton, PlanetHelperWhy } from './PlanetHelperCard'
import { betaAsked, DeepSkyBetaAsk } from '../boxsettings/DeepSkyBetaAsk'

/** The reason a control is greyed, shown as a line under it (a phone has no hover). Pair it with `aria-describedby={id}` on the control. */
export function Why({ id, text, subject }: { id: string; text: string | null; /** what is off, said first: "Prominence view is off: ..." */ subject?: string }) {
  return text ? <div className="gate-why hint-text" id={id} role="note">{subject ? <>{rich('profile.subject_is_off', { subject })}{' '}</> : null}{text}</div> : null
}

/** The profile says Deep sky and the box still opens the solar screen (two switches for one intent): the box's mode is offered in one tap, never changed by itself. */
function DeepSkyScreenOffer({ recording, asked }: { recording: boolean; asked: boolean }) {
  const { err, busy, run } = useAction()
  const [ask, setAsk] = useState(false)
  const go = () => run(() => api('PUT', '/box', { mode: 'deepsky', deepsky_beta_ack: true }))
  return (
    <div className="hint-text" data-testid="deepsky-screen-offer" role="note">
      {t('profile.offer_deep_sky_screen')}{' '}
      <button type="button" className="quiet" data-testid="deepsky-screen-switch" disabled={busy || recording} aria-describedby={recording ? 'why-deepsky-screen' : undefined} onClick={() => { if (asked) void go(); else setAsk(true) }}>{t('profile.offer_deep_sky_screen_switch')}</button>
      {ask && !asked && <DeepSkyBetaAsk busy={busy || recording} onOk={() => { void go() }} onCancel={() => setAsk(false)} />}
      {recording && <div className="gate-why" id="why-deepsky-screen">{t('settings.box_recording')}</div>}
      <ErrorLine error={err} />
    </div>
  )
}

/**
 * What is being imaged. Without a camera it is the first thing on the tab: one row (the choice), one line of what it means, the long sentence on request.
 * With a camera it is the FIRST ROW of the Camera tab's Setup group (decision 5 of the 2026-12-18 review): a closed section whose summary names the choice,
 * and the planet helper's button sits beside the picker inside it.
 */
export function ProfilePicker({ status, helper = false }: { status: Status | null; /** the Setup group's row, with the planet helper's button (Camera tab, a camera open) */ helper?: boolean }) {
  const { err, run } = useAction()
  const [what, setWhat] = useState(false)
  const p = profileOf(status)
  const cur = PROFILES.find((x) => x.id === p)
  const body = (
    <>
      <div className="profile-row">
        <select aria-label={t('profile.what_are_you_imaging')} value={p} onChange={(e) => { run(() => api('PUT', '/profile', { id: e.target.value })) }}>
          {PROFILES.map((x) => <option key={x.id} value={x.id}>{x.label}</option>)}
        </select>
        <button type="button" className="quiet" aria-expanded={what} aria-controls="profile-what" onClick={() => setWhat(!what)}>{t('profile.what_is_this')}</button>
        {helper && <PlanetHelperButton status={status} />}
      </div>
      {helper && <PlanetHelperWhy status={status} />}
      <p className="profile-short">{cur?.short}{setupLine(status) && !status?.camera ? <> · <span aria-label={t('profile.optical_setup_in_use_status', { status: setupLine(status) })}>{t('profile.in_use_status', { status: setupLine(status) })}</span></> : null}</p>
      {p === 'deep_sky' && !!status?.deepsky && status.box?.mode === 'solar' && <DeepSkyScreenOffer recording={status.capture.state !== 'idle'} asked={betaAsked(status)} />}
      {what && (
        <p className="hint-text" id="profile-what">{t('profile.blurb_the_words_and_the', { blurb: cur?.blurb })}</p>
      )}
      <ErrorLine error={err} />
    </>
  )
  if (!helper) return <div className="profile-pick">{body}</div>
  return (
    <details className="disc profile-pick profile-setup">
      <summary>
        <span className="disc-title">{t('profile.imaging')}</span>
        <span className="disc-sum">{cur?.label}</span>
        <svg className="chev" viewBox="0 0 12 12" width="14" height="14" aria-hidden="true"><path d="M2 4l4 4 4-4" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" /></svg>
      </summary>
      <div className="disc-body">{body}</div>
    </details>
  )
}
