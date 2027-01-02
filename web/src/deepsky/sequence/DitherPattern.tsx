import { useId } from 'react'
import { t } from '../../i18n'

export type DitherMode = 'walk' | 'random' | 'spiral'
export const DITHER_MODES: DitherMode[] = ['walk', 'random', 'spiral']

/** The offsets of ten dithers of each pattern, drawn the same in every language (M3 of the PHD2 parity mockups): the start is the ring. */
const DOTS: Record<DitherMode, [number, number][]> = {
  walk: [[37, 28], [38.3, 17], [49.7, 10.4], [38.3, 8], [46.3, 8], [59.4, 8], [47.8, 8], [60.2, 13.4], [63, 23.9], [63, 34.8], [63, 24]],
  random: [[23.3, 43.9], [31.6, 41.8], [14.5, 31.9], [58.7, 16], [50.8, 39.1], [38.9, 36.9], [20, 43.8], [22.1, 10.9], [54.1, 15.7], [52.6, 40.3], [27.1, 22.9]],
  spiral: [[37, 28], [50, 28], [50, 18], [37, 18], [24, 18], [24, 28], [24, 38], [37, 38], [50, 38], [63, 38], [63, 28], [63, 18], [63, 8]],
}
const LINKED: Record<DitherMode, boolean> = { walk: true, random: false, spiral: true }

function Picture({ mode }: { mode: DitherMode }) {
  const pts = DOTS[mode]
  return (
    <svg viewBox="0 0 74 56" aria-hidden="true" focusable="false" className="pat-pic">
      <rect x="1" y="1" width="72" height="54" rx="4" fill="none" stroke="var(--line-soft)" />
      {LINKED[mode] && <path d={pts.map((p, i) => `${i ? 'L' : 'M'}${p[0]} ${p[1]}`).join(' ')} fill="none" stroke="var(--faint, var(--muted))" />}
      {pts.map((p, i) => <circle key={i} cx={p[0]} cy={p[1]} r="2" fill="var(--info, var(--accent))" />)}
      <circle cx="37" cy="28" r="3" fill="none" stroke="var(--fg)" />
    </svg>
  )
}

/** Walk, Random or Spiral: three tiles with a picture, the name, and one sentence under them that says the chosen one. */
export function DitherPatternPicker({ value, disabled, onChange }: { value: DitherMode; disabled?: boolean; onChange: (m: DitherMode) => void }) {
  const uid = useId()
  return (
    <div data-testid="insp-field-dither_mode">
      <span className="pat-label" id={`${uid}-l`}>{t('seq.insp.dither_pattern')}</span>
      <div className="pat" role="radiogroup" aria-labelledby={`${uid}-l`} aria-describedby={`${uid}-n`}>
        {DITHER_MODES.map((m) => (
          <button key={m} type="button" role="radio" aria-checked={value === m} disabled={disabled} className={value === m ? 'po on' : 'po'} data-testid={`insp-dither-mode-${m}`} onClick={() => onChange(m)}>
            <Picture mode={m} />
            <b>{t(`seq.pattern.${m}`)}</b>
            {m === 'walk' && <span className="p2">{t('seq.pattern.walk_sub')}</span>}
          </button>
        ))}
      </div>
      <p className="hint-text" id={`${uid}-n`} data-testid="insp-dither-mode-note">{t(`seq.pattern.${value}_note`)}</p>
    </div>
  )
}
