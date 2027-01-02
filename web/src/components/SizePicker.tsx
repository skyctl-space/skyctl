import { t } from '../i18n'
import { type SizeChoice, resolveSize, useSizeChoice } from '../size'

const LABEL: Record<SizeChoice, () => string> = { auto: () => t('size.auto'), gloves: () => t('size.gloves'), standard: () => t('size.standard'), compact: () => t('size.compact') }
export const sizeLabel = (c: SizeChoice): string => LABEL[c]()
const CHOICES: SizeChoice[] = ['auto', 'gloves', 'standard', 'compact']

/**
 * The interface size of this device (size.ts): Automatic, Gloves, Standard, Compact, as cards with a line of what each is (mockup p01). The whole screen changes
 * as soon as one is picked; with `preview` a few real controls are drawn under the cards, so the person sees what they are choosing. Used by Settings > Display and by
 * the setup wizard.
 */
export function SizePicker({ preview }: { preview?: boolean }) {
  const [choice, setChoice] = useSizeChoice()
  const now = resolveSize(choice)
  const desc = (c: SizeChoice) => (c === 'auto' ? t('size.desc_auto', { size: sizeLabel(resolveSize('auto')) }) : t(`size.desc_${c}`))
  return (
    <div data-testid="size-picker" data-tour="settings-size">
      <div className="size-cards" role="radiogroup" aria-label={t('size.title')}>
        {CHOICES.map((c) => (
          <button key={c} type="button" role="radio" aria-checked={choice === c} aria-label={sizeLabel(c)} className={`size-card${choice === c ? ' on' : ''}`} onClick={() => setChoice(c)}>
            <span className="size-dot" aria-hidden="true" />
            <span className="size-text"><b>{sizeLabel(c)}</b><small>{desc(c)}</small></span>
          </button>
        ))}
      </div>
      <p className="hint-text" data-testid="size-hint">{t('size.this_device_only')}</p>
      {preview && (
        <div className="size-preview" data-testid="size-preview" role="group" aria-label={t('size.preview_of', { size: sizeLabel(now) })}>
          <p className="size-preview-head">{t('size.preview_of', { size: sizeLabel(now) })}</p>
          <div className="size-preview-row">
            <div className="seg mode-seg" aria-hidden="true"><button type="button" className="on" tabIndex={-1}>{t('size.sample_video')}</button><button type="button" tabIndex={-1}>{t('size.sample_still')}</button></div>
            <button type="button" className="primary grow" tabIndex={-1} aria-hidden="true">{t('size.sample_start')}</button>
            <button type="button" tabIndex={-1} aria-hidden="true">{t('size.sample_snap')}</button>
          </div>
          <div className="size-preview-exp" aria-hidden="true"><b>{t('size.sample_exposure')}</b><span>{t('size.sample_exposure_value')}</span></div>
          <div className="fine fine5" aria-hidden="true">
            {['size.sample_half', 'size.sample_minus', 'size.sample_now', 'size.sample_plus', 'size.sample_double'].map((k) => <button key={k} type="button" tabIndex={-1}>{t(k)}</button>)}
          </div>
        </div>
      )}
    </div>
  )
}
