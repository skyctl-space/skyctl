import { Field, Segmented } from './ui'
import { useSetting } from '../settings'
import { DARK_FRAMES_BYTES } from '../calframes'
import { fmtNumber, t } from '../i18n'

const QUICK = ['50', '100', '300']

/**
 * The frame count a person chose, or `def` while they never did (nothing is stored until they type or tap, so the default can change with the exposure). An emptied
 * box goes back to the default.
 */
export function useFrameCount(key: string, def: number) {
  const [stored, setText] = useSetting<string | null>(key, null)
  const text = stored ?? String(def)
  return { text, setText, def, count: Math.max(1, parseInt(text, 10) || def) }
}

/** The number of frames, in the open (never behind a disclosure): a box to type in and three quick choices. `byExposure` adds the sentence about the default. */
export function FrameCount({ label, frames, byExposure, capped }: { label: string; frames: ReturnType<typeof useFrameCount>; byExposure?: boolean; capped?: boolean }) {
  return (
    <div data-testid="frame-count">
      <Field label={label}>{(id) => <input id={id} inputMode="numeric" value={frames.text} placeholder={String(frames.def)} onChange={(e) => frames.setText(e.target.value)} />}</Field>
      <Segmented label={t('framecount.quick')} value={String(frames.count)} options={QUICK.map((v) => ({ id: v, label: fmtNumber(Number(v)) }))} onChange={(v) => frames.setText(v)} />
      {byExposure && <p className="hint-text">{t('framecount.follows_exposure')}</p>}
      {capped && <p className="hint-text" data-testid="frames-capped">{t('framecount.capped', { count: frames.def, gb: DARK_FRAMES_BYTES / 1e9 })}</p>}
    </div>
  )
}
