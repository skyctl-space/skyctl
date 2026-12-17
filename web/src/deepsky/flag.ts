import { registerSection } from '../boxsettings/registry'
import { t } from '../i18n'
import { createElement } from 'react'

/**
 * The deep-sky screen is a preview the box switches on with `SKYCTL_DEEPSKY=1` (`status.deepsky`, absent otherwise). It lives at `?ui=deepsky`: a query, so that
 * the hash routes (Settings, the sky) work on it as on the solar screen. With the flag off nothing here shows.
 */
export const DEEPSKY_PARAM = 'deepsky'
export const wantsDeepSky = () => new URLSearchParams(window.location.search).get('ui') === DEEPSKY_PARAM
export const openDeepSky = () => window.location.assign(`${window.location.pathname}?ui=${DEEPSKY_PARAM}`)
export const openSolar = () => window.location.assign(window.location.pathname)

/** The way in from the solar screen: a section of Settings that exists only while the flag is on. */
export function registerDeepSkySection() {
  registerSection({
    id: 'deepsky', title: () => t('deepsky.section_title'), icon: 'sliders', group: 'help', order: 90, scope: 'device',
    when: (c) => (c.status?.deepsky ? 'show' : 'hide'),
    summary: () => ({ text: t('deepsky.section_summary') }),
    safeDuringRecording: true,
    render: (c) => createElement('div', null,
      createElement('p', { className: 'hint-text' }, t('deepsky.section_text')),
      c.mode === DEEPSKY_PARAM
        ? createElement('button', { type: 'button', className: 'wide', onClick: openSolar }, t('deepsky.solar_screen'))
        : createElement('button', { type: 'button', className: 'wide primary', onClick: openDeepSky }, t('deepsky.open'))),
  })
}
