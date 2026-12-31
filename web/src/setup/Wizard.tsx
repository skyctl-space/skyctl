import { useEffect, useRef, useState } from 'react'
import { api, Status } from '../api'
import { Modal } from '../components/Modal'
import { t } from '../i18n'
import { ColourStep } from './steps/Colour'
import { Done } from './steps/Done'
import { Mode } from './steps/Mode'
import { Name } from './steps/Name'
import { PasswordStep } from './steps/Password'
import { PhoneStep } from './steps/Phone'
import { Place } from './steps/Place'
import { SizeStep } from './steps/Size'
import { Welcome } from './steps/Welcome'
import { HopReturn, takeReturn } from './location'
import { dismissWizard, isFinished, openWizard, setFinished, useWizardOpen } from './state'
import type { BoxInfo, ServerStep, StepId } from './types'

/**
 * The first-run wizard (ADR 0060 to 0063): a full-screen sheet on a phone, a centred panel with the list of steps at its left on a wide screen (the
 * `Modal` of Files and Settings). The state is on the box (`status.setup.step`): closing the page, the location hop or a power cut resumes at the same
 * step on any device; everything can be skipped; a box that is `done` never shows it (unless the person asks: Settings > Box > Run setup again).
 * The password and the phone steps (ADR 0064, 0065) come after the place: a box that does not move the setup step to them yet (an older server) is still
 * walked through them, only its step stays where it was.
 */
const RANK: Record<string, number> = { name: 0, mode: 1, location: 2, password: 3, phone: 4, done: 5 }
const LISTED: { id: StepId; label: () => string }[] = [
  { id: 'size', label: () => t('setup.step_size') },
  { id: 'name', label: () => t('setup.step_name') },
  { id: 'mode', label: () => t('setup.step_mode') },
  { id: 'location', label: () => t('setup.step_place') },
  { id: 'password', label: () => t('setup.step_password') },
  { id: 'phone', label: () => t('setup.step_phone') },
  { id: 'colour', label: () => t('setup.step_colour') },
  { id: 'done', label: () => t('setup.step_done') },
]

export function Wizard({ status, onTour, onCamera }: { status: Status | null; onTour: () => void; onCamera: () => void }) {
  const open = useWizardOpen(status)
  // the numbers a phone brought back from the location page are taken out of the address once, when the page loads
  const [ret, setRet] = useState<HopReturn | null>(takeReturn)
  // The numbers alone keep the sheet up while the box checks the nonce, and the sheet is dropped the moment they are used up (`setRet(null)`): on a box that
  // is done (Run setup again, then the hop) or that this phone dismissed, nothing else says "open", so the person never saw the confirmation. Coming back
  // from the hop is the person opening the wizard by hand.
  useEffect(() => { if (ret) openWizard() }, []) // eslint-disable-line react-hooks/exhaustive-deps
  if (!status?.setup || !(open || ret)) return null
  return <Sheet status={status} ret={ret} setRet={setRet} onTour={onTour} onCamera={onCamera} />
}

function Sheet({ status, ret, setRet, onTour, onCamera }: { status: Status; ret: HopReturn | null; setRet: (r: HopReturn | null) => void; onTour: () => void; onCamera: () => void }) {
  const start = status.setup?.step ?? 'name'
  // "Run setup again" on a box that is done: nothing moves the setup step
  const [rerun] = useState(() => start === 'done' && !isFinished())
  const [step, setStep] = useState<StepId>(() => (ret ? 'location' : isFinished() ? 'done' : rerun ? 'name' : start === 'mode' ? 'mode' : start === 'location' ? 'location' : start === 'password' ? 'password' : start === 'phone' ? 'phone' : 'welcome'))
  const [box, setBox] = useState<BoxInfo | null>(null)
  // asked once: the step stays in the list after its download ends
  const [offerColour, setOfferColour] = useState(false)
  useEffect(() => { api<{ available: boolean; installed: string | null }>('GET', '/sky/colour').then((c) => setOfferColour(c.available && c.installed == null)).catch(() => { /* no step */ }) }, [])
  const server = useRef(start)
  const panel = useRef<HTMLDivElement>(null)
  const first = useRef(true)
  useEffect(() => { api<BoxInfo>('GET', '/box').then(setBox).catch(() => { /* the status has the name and the mode; the lists stay short */ }) }, [])
  // a new step: a screen reader hears its heading, and the focus is there (not on the close button of the sheet)
  useEffect(() => {
    if (first.current) { first.current = false; return }
    panel.current?.querySelector<HTMLElement>('[data-wiz-heading]')?.focus({ preventScroll: true })
  }, [step])

  const save = async (patch: { name?: string; mode?: string; deepsky_beta_ack?: boolean }, to?: ServerStep) => {
    const body: Record<string, unknown> = { ...patch }
    if (to && !rerun && RANK[to] > RANK[server.current]) body.setup = { step: to }
    if (to === 'done' && !rerun) setFinished(true) // the box says done a moment before the last screen is drawn: the sheet stays
    if (!Object.keys(body).length) return
    try {
      let r: BoxInfo
      try {
        r = await api<BoxInfo>('PUT', '/box', body)
      } catch (e) {
        // a server that does not know the password and phone steps yet refuses to move to them: the wizard still goes on, the step stays where it was
        if ((to !== 'password' && to !== 'phone') || !body.setup) throw e
        delete body.setup
        if (!Object.keys(body).length) return
        r = await api<BoxInfo>('PUT', '/box', body)
      }
      setBox(r)
      server.current = r.setup.step
    } catch (e) {
      if (to === 'done' && !rerun) setFinished(false)
      throw e
    }
  }
  const close = () => {
    setRet(null)
    if (isFinished() || rerun || step === 'done') setFinished(false)
    else dismissWizard(status.box?.id)
  }
  const finish = (to: 'tour' | 'camera') => { setRet(null); setFinished(false); if (to === 'tour') onTour(); else onCamera() }
  const listed = LISTED.filter((s) => s.id !== 'colour' || offerColour)
  const at = listed.findIndex((s) => s.id === step)
  const steps = listed.length - 1 // the last screen is the summary, not a step
  const progress = at >= 0 && at < steps ? <p className="wiz-progress" data-testid="setup-progress">{t('setup.progress', { n: at + 1, total: steps })}</p> : null
  const props = { status, box, rerun, save, go: setStep, progress, ret, onRetDone: () => setRet(null), onClose: close, offerColour }

  return (
    <Modal title={t('setup.title')} onClose={close} className="wizard">
      <div className="wiz" data-testid="setup-wizard" data-step={step} data-rerun={rerun ? 'true' : undefined}>
        <ol className="wiz-steps" aria-label={t('setup.steps')}>
          {listed.map((s, i) => (
            <li key={s.id} aria-current={s.id === step ? 'step' : undefined} className={i < at ? 'is-done' : ''}>
              <span className="wiz-n" aria-hidden="true">{i < at ? '✓' : i + 1}</span>
              <span>{s.label()}</span>
            </li>
          ))}
        </ol>
        <div className="modal-view" ref={panel}>
          {step === 'welcome' && <Welcome {...props} />}
          {step === 'size' && <SizeStep {...props} />}
          {step === 'name' && <Name {...props} />}
          {step === 'mode' && <Mode {...props} />}
          {step === 'location' && <Place {...props} />}
          {step === 'password' && <PasswordStep {...props} />}
          {step === 'phone' && <PhoneStep {...props} />}
          {step === 'colour' && <ColourStep {...props} />}
          {step === 'done' && <Done {...props} onFinish={finish} />}
        </div>
      </div>
    </Modal>
  )
}
