// The "Drawing" part of the optical setup form (deep sky; ADR 0091, visual/06-optical-setup): which drawing this train gets, the size
// of its tube, and the preview as Equipment will draw it.
import { t } from '../i18n'
import { Drawing } from './Drawing'
import { builtin, BUILTIN_TYPES, BuiltinType, GUIDING_KINDS, GuidingKind, tubeSize, withGuiding } from './builtins'
import type { Mode } from './layout'
import type { Devices, Spec } from './schema'

export interface DrawingChoice {
  /** what the tiles say: a built-in, or the person's own stored drawing */
  type: BuiltinType | 'own'
  /** false while the built-in type is the guess (nothing is stored) */
  chosen: boolean
  length: string
  diameter: string
  mode: Mode
  /** the setup's Guiding answer: the drawing follows it, the person's own drawing too */
  guiding: GuidingKind
}

const label = (k: BuiltinType) => ({ refractor: t('drawingform.refractor'), sct: t('drawingform.sct'), maksutov: t('drawingform.maksutov'), newtonian: t('drawingform.newtonian') })[k]
const hint = (k: BuiltinType) => ({ refractor: t('drawingform.refractor_hint'), sct: t('drawingform.sct_hint'), maksutov: t('drawingform.maksutov_hint'), newtonian: t('drawingform.newtonian_hint') })[k]
const number = (s: string): number | null => (s.trim() === '' || !Number.isFinite(Number(s)) ? null : Number(s))
export const sizeError = (s: string, min: number, max: number): boolean => s.trim() !== '' && !(Number(s) >= min && Number(s) <= max)

const guidingLabel = (k: GuidingKind) => ({ guide_scope: t('drawingform.guide_scope'), oag: t('drawingform.oag'), none: t('drawingform.no_guiding') })[k]

/** "Guiding: Guide scope / Off-axis guider / None", with what the choice draws and, for an off-axis guider, the focal length it guides at. */
export function GuidingChoice({ value, onChange }: { value: DrawingChoice; onChange: (v: DrawingChoice) => void }) {
  return (
    <div className="field" role="group" aria-labelledby="setup-guiding">
      <span id="setup-guiding">{t('drawingform.guiding')}</span>
      <span className="seg dwg-guiding">
        {GUIDING_KINDS.map((k) => <button key={k} type="button" className={value.guiding === k ? 'on' : ''} aria-pressed={value.guiding === k} onClick={() => onChange({ ...value, guiding: k })}>{guidingLabel(k)}</button>)}
      </span>
      <div className="hint-text">{value.guiding === 'oag' ? t('drawingform.oag_why') : value.guiding === 'none' ? t('drawingform.no_guiding_why') : t('drawingform.guide_scope_why')}</div>
    </div>
  )
}

/** The tiles and the size fold. */
export function DrawingTiles({ value, onChange, own, guess, aperture, focal, onMake }: { value: DrawingChoice; onChange: (v: DrawingChoice) => void; own: Spec | null; guess: BuiltinType; aperture: number | null; focal: number | null; /** null: the setup is not saved yet */ onMake: (() => void) | null }) {
  const type = value.type === 'own' ? guess : value.type
  const size = tubeSize(type, aperture, focal, { length_mm: number(value.length), diameter_mm: number(value.diameter) })
  const typed = value.length.trim() !== '' || value.diameter.trim() !== ''
  const tile = (k: BuiltinType | 'own', spec: Spec, name: string, sub: string) => (
    <button key={k} type="button" className="dwg-tile" aria-pressed={value.type === k} onClick={() => onChange({ ...value, type: k, chosen: true })}>
      <span><Drawing spec={withGuiding(spec, value.guiding)} mode={k === 'own' ? value.mode : 'line'} /></span>
      <b>{name}</b>
      <small>{sub}</small>
    </button>
  )
  return (
    <div className="field" role="group" aria-labelledby="setup-drawing">
      <span id="setup-drawing">{t('drawingform.drawing')}</span>
      <div className="dwg-tiles">
        {BUILTIN_TYPES.map((k) => tile(k, builtin(k, tubeSize(k, k === type ? aperture : null, k === type ? focal : null)), label(k), hint(k)))}
        {own && tile('own', own, t('drawingform.own'), own.name ?? '')}
        {!own && (
          <button type="button" className="dwg-tile dwg-tile-make" disabled={!onMake} aria-describedby={onMake ? undefined : 'setup-make-why'} onClick={() => onMake?.()}>
            <span aria-hidden="true">+</span>
            <b>{t('drawingform.own')}</b>
            <small>{t('drawingai.with_assistant')}</small>
          </button>
        )}
      </div>
      {!own && !onMake && <p className="gate-why hint-text" id="setup-make-why" role="note">{t('drawingai.save_first')}</p>}
      {own && onMake && <button type="button" className="quiet" onClick={onMake}>{t('drawingai.make_again')}</button>}
      <div className="hint-text">{value.type === 'own' ? t('drawingform.own_why') : value.chosen ? t('drawingform.chosen_why') : t('drawingform.guessed_why')}</div>
      {value.type !== 'own' && (
        <details className="dwg-size">
          <summary>{t('drawingform.size')}{' '}<span className="hint-text">{typed ? t('drawingform.size_entered', { diameter: size.diameter, length: size.length }) : t('drawingform.size_from_aperture', { diameter: size.diameter, length: size.length })}</span></summary>
          <div className="grid2">
            {([['length', 'drawingform.tube_length', 60, 3000], ['diameter', 'drawingform.tube_diameter', 10, 600]] as const).map(([k, key, min, max]) => (
              <div className="field" key={k}>
                <label htmlFor={`setup-f-tube_${k}`}>{t(key)}</label>
                <input id={`setup-f-tube_${k}`} inputMode="decimal" value={value[k]} aria-invalid={sizeError(value[k], min, max)} onChange={(e) => onChange({ ...value, [k]: e.target.value })} placeholder="mm" />
                {sizeError(value[k], min, max) && <div className="field-err">{t('drawingform.size_range', { min, max })}</div>}
              </div>
            ))}
          </div>
        </details>
      )}
    </div>
  )
}

/** "Preview, as Equipment will draw it", with the numbers the drawing comes from. */
export function DrawingPreview({ value, onChange, own, guess, aperture, focal, devices, effective, facts }: { value: DrawingChoice; onChange: (v: DrawingChoice) => void; own: Spec | null; guess: BuiltinType; aperture: number | null; focal: number | null; devices?: Devices; effective: number | null; facts: string }) {
  const type = value.type === 'own' ? guess : value.type
  const spec = withGuiding(value.type === 'own' && own ? own : builtin(type, tubeSize(type, aperture, focal, { length_mm: number(value.length), diameter_mm: number(value.diameter) })), value.guiding)
  return (
    <div className="dwg-preview">
      <div className="dwg-preview-head">
        <span className="hint-text">{t('drawingform.preview')}</span>
        {value.type === 'own' && own?.schema === 'skyctl.drawing/2' && (
          <span className="seg" role="group" aria-label={t('drawingform.style')}>
            {(['picture', 'line'] as const).map((m) => <button key={m} type="button" className={value.mode === m ? 'small on' : 'small'} aria-pressed={value.mode === m} onClick={() => onChange({ ...value, mode: m })}>{m === 'picture' ? t('drawingform.picture') : t('drawingform.line')}</button>)}
          </span>
        )}
      </div>
      <div className="dwg-plot" data-testid="setup-drawing-preview">
        <Drawing spec={spec} mode={value.type === 'own' ? value.mode : 'line'} devices={devices} selected="optics" label={t('drawingform.preview_label', { drawing: value.type === 'own' ? own?.name || t('drawingform.own') : label(type) })} />
      </div>
      {effective != null && <p className="dwg-numbers"><b>{Math.round(effective)} mm</b>{' '}<span>{facts}</span></p>}
      <p className="hint-text">{t('drawingform.proportions')}</p>
    </div>
  )
}
