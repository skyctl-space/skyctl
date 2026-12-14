import { LANGUAGES, Lang, Pref, t, useLanguage } from './index'

/** The small control on the first screen: the two-letter code of the language in use, a list of the languages (always overridable). */
export function LanguageSwitch() {
  const { lang, setPref } = useLanguage()
  const shown: Exclude<Lang, 'qps'> = lang === 'qps' ? 'en' : lang
  return (
    <select className="langsel" data-testid="lang-switch" data-tour="language" value={shown} aria-label={t('lang.switch')} title={t('lang.switch')} onChange={(e) => { void setPref(e.target.value as Pref) }}>
      {LANGUAGES.map((l) => <option key={l.id} value={l.id}>{l.id.toUpperCase()}</option>)}
    </select>
  )
}

/** The languages as buttons, by their own names: in the first-run guide, so a person who cannot read English finds theirs on the first screen of all. */
export function LanguageButtons() {
  const { lang, setPref } = useLanguage()
  return (
    <div className="btnrow tight lang-buttons" role="group" aria-label={t('lang.switch')}>
      {LANGUAGES.map((l) => <button key={l.id} type="button" lang={l.id} className="quiet" aria-pressed={lang === l.id} onClick={() => { void setPref(l.id) }}>{l.name}</button>)}
    </div>
  )
}

/** The list in More: Automatic (the browser's language) or one of the languages, by its own name. */
export function LanguageSetting() {
  const { pref, lang, setPref } = useLanguage()
  const name = LANGUAGES.find((l) => l.id === (lang === 'qps' ? 'en' : lang))?.name ?? ''
  return (
    <div>
      <div className="field">
        <label htmlFor="lang-pick">{t('lang.label')}</label>
        <select id="lang-pick" data-testid="lang-pick" value={pref === 'qps' ? 'en' : pref} onChange={(e) => { void setPref(e.target.value as Pref) }}>
          <option value="auto">{t('lang.auto', { name })}</option>
          {LANGUAGES.map((l) => <option key={l.id} value={l.id}>{l.name}</option>)}
        </select>
        <div className="hint-text">{t('lang.hint')}</div>
      </div>
    </div>
  )
}
