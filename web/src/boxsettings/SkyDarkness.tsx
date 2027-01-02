import { useEffect, useState } from 'react'
import { ErrorLine, useAction } from '../components/ui'
import { t } from '../i18n'
import { LEVELS, saveDarkness, useDarkness, type Level } from '../sky/darkness'

/**
 * Sky darkness (#1391, approved 2026-12-31): how dark the sky is at the site on a clear, moonless night, in four levels a person can judge by eye (and an optional
 * SQM reading that replaces the level). Tonight uses it to rank faint galaxies and nebulae lower under a bright sky. Not set ranks as it always did. Box-level,
 * beside the site: the same page in Settings > Site and clock and in the first-time setup (where it can be left as it is).
 */
export function SkyDarkness({ compact }: { compact?: boolean }) {
  const { d, loaded } = useDarkness()
  const { err, run } = useAction()
  const [sqm, setSqm] = useState('')
  const range = d.sqm_range ?? [15, 23]
  // what the box says goes into the box, unless the person is typing in it
  useEffect(() => { if (document.activeElement?.id !== 'sd-sqm-in') setSqm(d.sqm != null ? String(d.sqm) : '') }, [d.sqm])
  const pick = (level: Level) => run(() => saveDarkness(level, level === 'unknown' ? null : d.sqm))
  const commit = () => {
    const v = sqm.trim() === '' ? null : Number(sqm.replace(',', '.'))
    if (v !== null && !Number.isFinite(v)) return
    if (v === d.sqm) return
    void run(() => saveDarkness(d.level, v))
  }
  const bars = (l: Level) => LEVELS.indexOf(l)
  return (
    <section className="sd" aria-labelledby="sd-title" data-testid="sky-darkness" data-compact={compact ? '' : undefined}>
      <h2 className={compact ? 'wiz-sub' : 'subhead'} id="sd-title">{t('sky.darkness.title')}</h2>
      <p className="hint-text">{t('sky.darkness.hint')}</p>
      <div className="sd-cards" role="radiogroup" aria-labelledby="sd-title">
        {LEVELS.map((l) => (
          <button key={l} type="button" role="radio" aria-checked={loaded && d.level === l} className="sd-card" data-testid={`sky-darkness-${l}`} data-on={loaded && d.level === l ? '' : undefined} onClick={() => pick(l)}>
            <b>{t(`sky.darkness.name.${l}`)}</b>
            <span>{t(`sky.darkness.desc.${l}`)}</span>
            {l !== 'unknown' && <small>{t(`sky.darkness.sqm.${l}`)}</small>}
            <i className="sd-bars" aria-hidden="true">{[1, 2, 3, 4].map((n) => <u key={n} data-on={n <= bars(l) ? '' : undefined} />)}</i>
          </button>
        ))}
      </div>
      <div className="sd-sqm">
        <label htmlFor="sd-sqm-in">{t('sky.darkness.measured')}</label>
        <input id="sd-sqm-in" inputMode="decimal" placeholder={t('sky.darkness.sqm_placeholder')} value={sqm} data-testid="sky-darkness-sqm"
          onChange={(e) => setSqm(e.target.value)} onBlur={commit} onKeyDown={(e) => { if (e.key === 'Enter') commit() }} />
        <span className="hint-text">{t('sky.darkness.sqm_hint', { min: String(range[0]), max: String(range[1]) })}</span>
      </div>
      <ErrorLine error={err} />
    </section>
  )
}
