import { useEffect, useState } from 'react'
import { onDesktop } from '../platform'
import { t } from '../i18n'
import type { Ctx } from '../boxsettings/registry'
import { Segmented } from '../components/ui'
import { ColourDownload } from './ColourDownload'
import { locate, skyData } from './skyviewAssets'
import { readSlowSetting, SlowSetting, writeSlowSetting } from './jitProbe'
import { readStarDensity, StarDensity, writeStarDensity } from './starDensity'

/**
 * Settings > Sky (milestone I6): the place the sky uses (it lives in Site and clock: one row that goes there), and the credits of the data the map draws,
 * read from the data pack's own manifest (`manifest.json`: each source with its licence and its attribution, as the makers wrote them). The text of a
 * source is data: shown as text and never as markup. Pictures from the internet (milestone I11) will add their switch here.
 */
interface Source { id: string; name: string; spdx: string; attribution: string; non_commercial: boolean }
interface Manifest { notice: string; pack_version: string; sources: Source[] }
type Credits = { s: 'loading' } | { s: 'none' } | { s: 'ok'; v: string; m: Manifest }

const str = (v: unknown, n: number) => (typeof v === 'string' ? v.slice(0, n) : '')

function useCredits(): Credits {
  const [c, setC] = useState<Credits>({ s: 'loading' })
  useEffect(() => {
    const ctl = new AbortController()
    ;(async () => {
      try {
        const at = await locate(ctl.signal)
        const r = await fetch(`${at.pack}manifest.json`, { signal: ctl.signal })
        if (!r.ok) throw new Error('manifest')
        const j = await r.json() as Record<string, unknown>
        const sources = (Array.isArray(j.sources) ? j.sources : []).slice(0, 40).map((x: Record<string, unknown>) => ({ id: str(x.id, 60), name: str(x.name, 200), spdx: str(x.spdx, 60), attribution: str(x.attribution, 1000), non_commercial: x.non_commercial === true }))
        setC({ s: 'ok', v: at.version, m: { notice: str(j.notice, 2000), pack_version: str(j.pack_version, 40), sources } })
      } catch { if (!ctl.signal.aborted) setC({ s: 'none' }) }
    })()
    return () => ctl.abort()
  }, [])
  return c
}

/** The colour sky picture: installed (its version), not installed, or not known yet. A missing package is a normal state: one calm line, never an error. */
function useColour(): { s: 'loading' } | { s: 'missing' } | { s: 'ready'; v: string } {
  const [c, setC] = useState<{ s: 'loading' } | { s: 'missing' } | { s: 'ready'; v: string }>({ s: 'loading' })
  useEffect(() => {
    const ctl = new AbortController()
    skyData(ctl.signal).then((d) => setC(d.colour ? { s: 'ready', v: d.colour } : { s: 'missing' })).catch(() => { if (!ctl.signal.aborted) setC({ s: 'missing' }) })
    return () => ctl.abort()
  }, [])
  return c
}

export function SkyPage({ c }: { c: Ctx }) {
  const site = c.status?.site
  const credits = useCredits()
  const colour = useColour()
  const [slow, setSlow] = useState<SlowSetting>(readSlowSetting)
  const [density, setDensity] = useState<StarDensity>(readStarDensity)
  return (
    <div data-testid="sky-settings">
      <section aria-labelledby="ss-density" data-testid="sky-density-setting">
        <h2 className="subhead" id="ss-density">{t('settings.sky_density_title')}</h2>
        <p className="hint-text">{t('settings.sky_density_hint')}</p>
        <Segmented<StarDensity> label={t('settings.sky_density_title')} value={density} onChange={(v) => { setDensity(v); writeStarDensity(v) }}
          options={[{ id: 'fewer', label: t('settings.sky_density_fewer') }, { id: 'standard', label: t('settings.sky_density_standard') }, { id: 'more', label: t('settings.sky_density_more') }]} />
      </section>
      <section aria-labelledby="ss-slow" data-testid="sky-slow-setting">
        <h2 className="subhead" id="ss-slow">{t('settings.sky_slow_title')}</h2>
        <p className="hint-text">{t('settings.sky_slow_hint')}</p>
        <Segmented<SlowSetting> label={t('settings.sky_slow_title')} value={slow} onChange={(v) => { setSlow(v); writeSlowSetting(v) }}
          options={[{ id: 'auto', label: t('settings.sky_slow_auto') }, { id: 'always', label: t('settings.sky_slow_always') }, { id: 'never', label: t('settings.sky_slow_never') }]} />
      </section>
      <section aria-labelledby="ss-site">
        <h2 className="subhead" id="ss-site">{t('settings.sky_site_title')}</h2>
        <p className="hint-text">{site ? t('settings.sky_site_set', { lat: site.latitude.toFixed(2), lon: site.longitude.toFixed(2) }) : t('settings.sky_site_unset')}</p>
        <p className="hint-text">{t('settings.sky_site_hint')}</p>
        <div className="btnrow"><button type="button" onClick={() => c.openSettings('site')} data-testid="sky-settings-site">{t('settings.sky_site_open')}</button></div>
      </section>
      <section aria-labelledby="ss-data" data-testid="sky-credits">
        <h2 className="subhead" id="ss-data">{t('settings.sky_data_title')}</h2>
        {credits.s === 'loading' && <p className="hint-text" role="status">{t('settings.sky_data_loading')}</p>}
        {credits.s === 'none' && <p className="hint-text" role="status" data-testid="sky-credits-none">{t('settings.sky_data_none')}</p>}
        {credits.s === 'ok' && (
          <>
            <p className="hint-text">{t('settings.sky_pack_version', { version: credits.m.pack_version })}</p>
            <ul className="sky-credits">
              {credits.m.sources.map((s) => (
                <li key={s.id || s.name}>
                  <b>{s.name}</b>
                  <span className="hint-text">{s.spdx}{s.non_commercial ? ` · ${t('settings.sky_noncommercial')}` : ''}</span>
                  {s.attribution && <span className="hint-text">{s.attribution}</span>}
                </li>
              ))}
            </ul>
            {credits.m.notice && <p className="hint-text">{credits.m.notice}</p>}
          </>
        )}
        {colour.s === 'missing' && !onDesktop(c.status) && <p className="hint-text" role="status" data-testid="sky-colour-missing">{t('settings.sky_colour_missing')}</p>}
        {colour.s === 'ready' && !onDesktop(c.status) && <p className="hint-text" data-testid="sky-colour-ready">{t('settings.sky_colour_ready', { version: colour.v })}</p>}
        {onDesktop(c.status) && <ColourDownload recording={c.recording} />}
        <p className="hint-text">{t('settings.sky_disclaimer')}</p>
        {credits.s === 'ok' && <p className="hint-text">{t('settings.sky_component', { version: credits.v })}</p>}
      </section>
    </div>
  )
}
