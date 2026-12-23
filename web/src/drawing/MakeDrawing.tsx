// "Make a drawing of my telescope" (ADR 0091; visual/13-drawing-prompt and 14-drawing-preview): the person copies a prompt into any AI
// assistant and pastes the answer back. The box checks it (it is the authority) and keeps it on Save. The app fetches nothing: the
// picture link is only written into the copied text. Everything from the answer is shown as text nodes (ADR 0070 T2).
import { useEffect, useId, useRef, useState } from 'react'
import { api, KeyedNote } from '../api'
import { copyText } from '../clipboard'
import { ErrorLine, ToneIcon, useAction } from '../components/ui'
import { t, tr } from '../i18n'
import { Drawing } from './Drawing'
import { GuidingKind, withGuiding } from './builtins'
import type { Mode } from './layout'
import type { Devices, Part, Spec } from './schema'
import './drawing.css'

interface Checked { drawing: Spec | null; problems: KeyedNote[]; ignored: KeyedNote[] }
const note = (n: KeyedNote) => tr(n.key, n.params, n.text)
const oneLine = (s: string) => s.replace(/\s+/g, ' ').trim()

const partName = (p: string) => ({
  dew_shield: t('drawingai.part_dew_shield'), lens_cell: t('drawingai.part_lens_cell'), corrector_cell: t('drawingai.part_corrector_cell'), tube: t('drawingai.part_tube'),
  rear_cell: t('drawingai.part_rear_cell'), focuser_body: t('drawingai.part_focuser_body'), helical_focuser: t('drawingai.part_helical_focuser'), drawtube: t('drawingai.part_drawtube'),
  adapter: t('drawingai.part_adapter'), spacer: t('drawingai.part_spacer'), field_flattener: t('drawingai.part_field_flattener'), reducer: t('drawingai.part_reducer'),
  coma_corrector: t('drawingai.part_coma_corrector'), visual_back: t('drawingai.part_visual_back'), rotation_ring: t('drawingai.part_rotation_ring'),
})[p] ?? p
const colourName = (c: string) => ({
  black: t('drawingai.colour_black'), white: t('drawingai.colour_white'), grey: t('drawingai.colour_grey'), silver: t('drawingai.colour_silver'), red: t('drawingai.colour_red'),
  orange: t('drawingai.colour_orange'), gold: t('drawingai.colour_gold'), blue: t('drawingai.colour_blue'), green: t('drawingai.colour_green'), carbon: t('drawingai.colour_carbon'), accent: t('drawingai.colour_accent'),
})[c] ?? c
const finishName = (f: string) => ({
  anodised: t('drawingai.finish_anodised'), matte: t('drawingai.finish_matte'), gloss: t('drawingai.finish_gloss'), knurled: t('drawingai.finish_knurled'),
  grooved: t('drawingai.finish_grooved'), painted: t('drawingai.finish_painted'), carbon: t('drawingai.finish_carbon'),
})[f] ?? f
const look = (p: Part) => (p.colour && p.finish ? t('drawingai.look', { colour: colourName(p.colour), finish: finishName(p.finish) }) : p.colour ? colourName(p.colour) : p.finish ? finishName(p.finish) : '–')

const guidingName = (k: string) => (k === 'oag' ? t('drawingform.oag') : k === 'none' ? t('drawingform.no_guiding') : t('drawingform.guide_scope'))
const motorLine = (m: NonNullable<Spec['focus_motor']>) => {
  const above = m.side === 'above'
  if (m.drive === 'belt') return above ? t('drawingai.motor_belt_above') : t('drawingai.motor_belt_below')
  if (m.drive === 'knob') return above ? t('drawingai.motor_knob_above') : t('drawingai.motor_knob_below')
  return above ? t('drawingai.motor_direct_above') : t('drawingai.motor_direct_below')
}
const guideLine = (g: NonNullable<Spec['guiding']>) => {
  if (g.kind === 'oag') return t('drawingai.guide_oag')
  if (g.kind === 'none') return t('drawingai.guide_none')
  const on = g.guide_scope?.on
  return on === 'shoe' ? t('drawingai.guide_shoe') : on === 'rings' ? t('drawingai.guide_rings') : t('drawingai.guide_handle')
}
const trainName = (k: string) => ({ rotator: t('drawingai.train_rotator'), oag: t('drawingai.train_oag'), filter_wheel: t('drawingai.train_filter_wheel'), camera: t('drawingai.train_camera') })[k] ?? k

function Parts({ spec }: { spec: Spec }) {
  const rows = [...spec.optical_tube.map((p, i) => ({ n: String(i + 1), p })), ...(spec.side_focuser?.parts ?? []).map((p, i) => ({ n: t('drawingai.side_part', { n: i + 1 }), p }))]
  return (
    <table className="dwg-parts">
      <thead><tr><th scope="col">{t('drawingai.col_number')}</th><th scope="col">{t('drawingai.col_part')}</th><th scope="col">{t('drawingai.col_length')}</th><th scope="col">{t('drawingai.col_diameter')}</th><th scope="col">{t('drawingai.col_look')}</th></tr></thead>
      <tbody>{rows.map(({ n, p }) => <tr key={n}><td>{n}</td><td>{partName(p.part)}</td><td>{Math.round(p.length_mm)}</td><td>{Math.round(p.diameter_mm)}</td><td>{look(p)}</td></tr>)}</tbody>
    </table>
  )
}

/** A button that copies, and says whether it did (a plain http page may refuse: the text is then selected for the person). */
function Copy({ text, label, hint, select }: { text: () => string; label: string; hint: string; select: () => void }) {
  const [said, setSaid] = useState<'copied' | 'failed' | null>(null)
  return (
    <div className="dwg-copy">
      <button type="button" onClick={(e) => { const host = e.currentTarget.parentElement!; void copyText(text(), host).then((ok) => { setSaid(ok ? 'copied' : 'failed'); if (!ok) select() }) }}>{label}</button>
      <span className="hint-text" role="status">{said === 'copied' ? t('drawingai.copied') : said === 'failed' ? t('drawingai.copy_failed') : hint}</span>
    </div>
  )
}

export function MakeDrawing({ name, hasOwn, guiding, devices, onCancel, onSaved, onReset }: { /** the saved optical setup the drawing is for */ name: string; hasOwn: boolean; guiding: GuidingKind; devices?: Devices; onCancel: () => void; onSaved: () => Promise<void>; onReset: () => Promise<void> }) {
  const uid = useId()
  const [telescope, setTelescope] = useState(name)
  const [accessories, setAccessories] = useState('')
  const [picture, setPicture] = useState('')
  const [answer, setAnswer] = useState('')
  const [checked, setChecked] = useState<{ for: string; result: Checked } | null>(null)
  const [mode, setMode] = useState<Mode>('picture')
  const { err, busy, run } = useAction()
  const promptBox = useRef<HTMLTextAreaElement>(null)
  const problemsBox = useRef<HTMLTextAreaElement>(null)
  const [showProblems, setShowProblems] = useState(false)

  const prompt = t('drawingai.prompt', {
    telescope: oneLine(telescope) || name, accessories: oneLine(accessories) || t('drawingai.not_given'), picture: oneLine(picture) || t('drawingai.not_given'),
  })

  // the check follows the paste; an answer for older text is dropped
  const [checkErr, setCheckErr] = useState<string | null>(null)
  useEffect(() => {
    setCheckErr(null); setShowProblems(false)
    if (!answer.trim()) { setChecked(null); return }
    let live = true
    const timer = window.setTimeout(() => {
      api<Checked>('POST', '/optics/drawing/check', { text: answer })
        .then((result) => { if (live) setChecked({ for: answer, result }) })
        .catch((e) => { if (live) setCheckErr((e as Error).message) })
    }, 300)
    return () => { live = false; window.clearTimeout(timer) }
  }, [answer])
  const result = checked && checked.for === answer ? checked.result : null
  const spec = result?.drawing ?? null
  const problems = result?.problems ?? []
  const followUp = () => [t('drawingai.followup'), ...problems.map((p) => `- ${note(p)}`), t('drawingai.followup_end')].join('\n')
  const total = spec?.optical_tube.reduce((n, p) => n + p.length_mm, 0) ?? 0
  const train = (spec?.train ?? []).map(trainName).join(', ')
  const why = !answer.trim() ? t('drawingai.save_waits_paste') : problems.length ? t('drawingai.save_waits', { count: problems.length }) : !spec ? t('drawingai.checking') : null

  const field = (id: string, label: string, control: React.ReactNode) => <div className="field"><label htmlFor={`${uid}-${id}`}>{label}</label>{control}</div>
  return (
    <div className="modal-view dwg-make" data-testid="make-drawing">
      <div className="modal-body">
        <div className="dwg-make-cols">
          <section>
            <h3 className="modal-sub">{t('drawingai.step_tell')}</h3>
            {field('tel', t('drawingai.telescope'), <input id={`${uid}-tel`} value={telescope} onChange={(e) => setTelescope(e.target.value)} autoComplete="off" />)}
            {field('acc', t('drawingai.accessories'), <textarea id={`${uid}-acc`} rows={2} value={accessories} onChange={(e) => setAccessories(e.target.value)} placeholder={t('drawingai.accessories_example')} />)}
            {field('pic', t('drawingai.picture'), <input id={`${uid}-pic`} inputMode="url" value={picture} onChange={(e) => setPicture(e.target.value)} autoComplete="off" aria-describedby={`${uid}-pic-h`} />)}
            <p className="hint-text" id={`${uid}-pic-h`}>{t('drawingai.picture_hint')}</p>
            <textarea ref={promptBox} className="dwg-code" rows={3} readOnly value={prompt} aria-label={t('drawingai.prompt_label')} />
            <Copy text={() => prompt} label={t('drawingai.copy_prompt')} hint={t('drawingai.copy_prompt_hint')} select={() => promptBox.current?.select()} />
            <h3 className="modal-sub">{t('drawingai.step_paste')}</h3>
            <textarea className="dwg-code" rows={7} value={answer} onChange={(e) => setAnswer(e.target.value)} aria-label={t('drawingai.answer_label')} spellCheck={false} />
          </section>
          <section aria-live="polite">
            <h3 className="modal-sub">{t('drawingai.step_check')}{' '}
              {result && (problems.length
                ? <span className="tag warn"><ToneIcon tone="warn" size={12} />{' '}{t('drawingai.problems', { count: problems.length })}</span>
                : <span className="tag ok"><ToneIcon tone="ok" size={12} />{' '}{t('drawingai.no_problems')}</span>)}
            </h3>
            {answer.trim() && !result && !checkErr && <p className="hint-text">{t('drawingai.checking')}</p>}
            <ErrorLine error={checkErr} />
            {result?.ignored.map((n, i) => <p key={i} className="hint-text">{note(n)}</p>)}
            {problems.length > 0 && (
              <>
                <ul className="dwg-problems" data-testid="drawing-problems">{problems.map((p, i) => <li key={i}><ToneIcon tone="warn" size={12} /><span>{note(p)}</span></li>)}</ul>
                <Copy text={followUp} label={t('drawingai.copy_problems')} hint={t('drawingai.copy_problems_hint')} select={() => { setShowProblems(true); window.setTimeout(() => problemsBox.current?.select()) }} />
                {showProblems && <textarea ref={problemsBox} className="dwg-code" rows={4} readOnly value={followUp()} aria-label={t('drawingai.copy_problems')} />}
              </>
            )}
            <div className="dwg-plot dwg-make-plot" data-testid="make-drawing-preview">
              {spec ? <Drawing spec={withGuiding(spec, guiding)} mode={mode} devices={devices} label={t('drawingform.preview_label', { drawing: spec.name || t('drawingform.own') })} />
                : <p className="hint-text">{t('drawingai.preview_waits')}</p>}
            </div>
            {spec && (
              <div className="dwg-result">
                <Parts spec={spec} />
                <div className="hint-text">
                  <p>{t('drawingai.total', { mm: Math.round(total) })}{' '}{spec.focus_motor && motorLine(spec.focus_motor)}{' '}{spec.guiding && guideLine(spec.guiding)}{' '}{train && t('drawingai.train', { list: train })}</p>
                  {spec.guiding && spec.guiding.kind !== guiding && <p>{t('drawingai.guiding_differs', { answer: guidingName(spec.guiding.kind), setup: guidingName(guiding) })}</p>}
                  <p>{t('drawingai.palette_note')}</p>
                  {spec.schema === 'skyctl.drawing/2' && (
                    <span className="seg" role="group" aria-label={t('drawingform.style')}>
                      {(['picture', 'line'] as const).map((m) => <button key={m} type="button" className={mode === m ? 'small on' : 'small'} aria-pressed={mode === m} onClick={() => setMode(m)}>{m === 'picture' ? t('drawingform.picture') : t('drawingform.line')}</button>)}
                    </span>
                  )}
                </div>
              </div>
            )}
          </section>
        </div>
      </div>
      <div className="modal-foot">
        <ErrorLine error={err} />
        <div className="btnrow tight wrap dwg-make-foot">
          <button type="button" disabled={busy || !hasOwn} aria-describedby={hasOwn ? undefined : `${uid}-r`} onClick={() => run(async () => { await api('DELETE', `/optics/setups/${encodeURIComponent(name)}/drawing`); await onReset() })}>{t('drawingai.reset')}</button>
          <button type="button" onClick={onCancel}>{t('opticalsetups.cancel')}</button>
          <button type="button" className="primary" disabled={busy || !spec} aria-describedby={why ? `${uid}-s` : undefined} onClick={() => run(async () => { await api('PUT', `/optics/setups/${encodeURIComponent(name)}/drawing`, spec); await onSaved() })}>{t('drawingai.save')}</button>
        </div>
        {!hasOwn && <p className="gate-why hint-text" id={`${uid}-r`} role="note">{t('drawingai.reset_why')}</p>}
        {why && <p className="gate-why hint-text" id={`${uid}-s`} role="note">{why}</p>}
      </div>
    </div>
  )
}
