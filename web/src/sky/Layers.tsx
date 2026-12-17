import { useId } from 'react'
import { t } from '../i18n'
import { GROUPS, LayerDef, LayerGroup, LAYER_NAMES, offeredLayers } from './mapLogic'

/**
 * Layers (milestone I6): switches only (`role="switch"`, 44 px or more), grouped Sky, Lines and Overlays, from the component's own `layerDefs`. A layer
 * that draws nothing yet is greyed with its reason. No presets. The choice is kept on this phone, per profile (the sheet does that); it is not a setting of the box.
 */
const GROUP_KEYS: Record<LayerGroup, string> = { sky: 'sky.layers.group_sky', lines: 'sky.layers.group_lines', overlays: 'sky.layers.group_overlays' }

export function LayersSheet({ defs, state, onChange, onClose }: { defs: LayerDef[]; state: Record<string, boolean>; onChange: (id: string, on: boolean) => void; onClose: () => void }) {
  const why = useId()
  const offered = offeredLayers(defs)
  const none = GROUPS.every((g) => offered[g].length === 0)
  return (
    <section className="sky-layers" aria-labelledby={`${why}-h`} data-testid="sky-layers">
      <header className="sky-layers-head">
        <h3 id={`${why}-h`}>{t('sky.layers.title')}</h3>
        <button type="button" className="sky-x" onClick={onClose} aria-label={t('sky.layers.close')} data-testid="sky-layers-close"><svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path d="M3 3l10 10M13 3L3 13" stroke="currentColor" strokeWidth="2" strokeLinecap="round" /></svg></button>
      </header>
      {none && <p className="hint-text" role="status" data-testid="sky-layers-none">{t('sky.layers.none')}</p>}
      {GROUPS.map((g) => offered[g].length > 0 && (
        <div key={g} className="sky-layers-group" role="group" aria-label={t(GROUP_KEYS[g])}>
          <h4 className="sky-h">{t(GROUP_KEYS[g])}</h4>
          {offered[g].map((d) => {
            const on = state[d.id] ?? d.default
            const id = `${why}-${d.id}`
            return (
              <div key={d.id} className="sky-layer">
                <label className={`switch ${d.later ? 'is-disabled' : ''}`}>
                  <input type="checkbox" role="switch" checked={on && !d.later} disabled={d.later} aria-describedby={d.later ? id : undefined} data-testid={`sky-layer-${d.id}`} onChange={(e) => onChange(d.id, e.target.checked)} />
                  <span className="sw-text"><span className="sw-label">{t(LAYER_NAMES[d.id])}</span>{d.later && <span className="hint-text" id={id}>{t('sky.layers.later')}</span>}</span>
                  <span className="sw-track" aria-hidden="true"><span className="sw-knob" /></span>
                </label>
              </div>
            )
          })}
        </div>
      ))}
    </section>
  )
}
