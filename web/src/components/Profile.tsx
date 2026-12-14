import { useState } from 'react'
import { api, Status } from '../api'
import { PROFILES, profileOf } from '../profile'
import { useAction, ErrorLine } from './ui'
import { useSetting } from '../settings'
import { setupLine } from './OpticalSetups'
import { t, rich } from '../i18n'

/** The reason a control is greyed, shown as a line under it (a phone has no hover). Pair it with `aria-describedby={id}` on the control. */
export function Why({ id, text, subject }: { id: string; text: string | null; /** what is off, said first: "Prominence view is off: ..." */ subject?: string }) {
  return text ? <div className="gate-why hint-text" id={id} role="note">{subject ? <>{rich('profile.subject_is_off', { subject })}{' '}</> : null}{text}</div> : null
}

/** Step 1 of a session: what is being imaged. One compact row (the choice), one line of what it means, and the long sentence only on request. */
export function ProfilePicker({ status }: { status: Status | null }) {
  const { err, run } = useAction()
  const [what, setWhat] = useState(false)
  // the set-up count only believes a profile the user chose or confirmed: never one that merely happened to be the default
  const [, setConfirmed] = useSetting('ui.profile_confirmed', false)
  const p = profileOf(status)
  const cur = PROFILES.find((x) => x.id === p)
  return (
    <div className="profile-pick">
      <div className="profile-row">
        <select aria-label={t('profile.what_are_you_imaging')} value={p} onChange={(e) => { setConfirmed(true); run(() => api('PUT', '/profile', { id: e.target.value })) }}>
          {PROFILES.map((x) => <option key={x.id} value={x.id}>{x.label}</option>)}
        </select>
        <button type="button" className="quiet" aria-expanded={what} aria-controls="profile-what" onClick={() => setWhat(!what)}>{t('profile.what_is_this')}</button>
      </div>
      <p className="profile-short">{cur?.short}{setupLine(status) ? <> · <span aria-label={t('profile.optical_setup_in_use_status', { status: setupLine(status) })}>{t('profile.in_use_status', { status: setupLine(status) })}</span></> : null}</p>
      {what && (
        <p className="hint-text" id="profile-what">{t('profile.blurb_the_words_and_the', { blurb: cur?.blurb })}</p>
      )}
      <ErrorLine error={err} />
    </div>
  )
}
