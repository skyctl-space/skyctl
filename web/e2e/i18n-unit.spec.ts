import { expect, test } from '@playwright/test'
import { detectLanguage, formatNumber, interpolate, paramsOf, pluralCategory, pseudo, resolve } from '../src/i18n/core'
import { compareText, englishFor } from '../scripts/check-i18n.mjs'
import { contentEntries } from '../src/i18n/contentKeys.mjs'

// The translation layer's rules (ADR 0053), without a browser: lookup, plurals, interpolation, the fallback, the check of a translation.

const en = {
  'a.hello': 'Hello {name}, {count} left',
  'a.frames_one': '{count} frame',
  'a.frames_other': '{count} frames',
  'a.only_english': 'Only in English',
  'a.size': 'Free: {size} MB',
}
const es = { 'a.hello': 'Hola {name}, quedan {count}', 'a.frames_one': '{count} fotograma', 'a.frames_other': '{count} fotogramas' }
const fr = { 'a.frames_one': '{count} image', 'a.frames_other': '{count} images' }

test.describe('the lookup', () => {
  test('a key is read in the language, with its named parameters', () => {
    const r = resolve('es', es, en, 'a.hello')!
    expect(r.own).toBe(true)
    expect(interpolate('es', r.text, { name: 'Sol', count: 3 })).toBe('Hola Sol, quedan 3')
  })

  test('a key the language lacks falls back to English, and says so', () => {
    const r = resolve('es', es, en, 'a.only_english')!
    expect(r).toEqual({ text: 'Only in English', own: false })
    expect(resolve('es', es, en, 'a.nowhere')).toBeUndefined()
    expect(resolve('fr', undefined, en, 'a.only_english')!.text).toBe('Only in English') // a language file that has not loaded
  })

  test('plurals follow the language: English and Spanish say 1 frame, French says 0 and 1 the same way', () => {
    const pick = (lang: 'en' | 'es' | 'fr', d: Record<string, string>, n: number) => interpolate(lang, resolve(lang, d, en, 'a.frames', { count: n })!.text, { count: n })
    expect(pick('en', {}, 1)).toBe('1 frame')
    expect(pick('en', {}, 0)).toBe('0 frames')
    expect(pick('es', es, 1)).toBe('1 fotograma')
    expect(pick('es', es, 5)).toBe('5 fotogramas')
    expect(pick('fr', fr, 0)).toBe('0 image') // French: zero is singular
    expect(pick('fr', fr, 1)).toBe('1 image')
    expect(pick('fr', fr, 2)).toBe('2 images')
    expect(pluralCategory('fr', 0)).toBe('one')
    expect(pluralCategory('en', 0)).toBe('other')
  })

  test('a plural the language does not write falls back to its English variant, chosen by the English rule', () => {
    expect(interpolate('fr', resolve('fr', {}, en, 'a.frames', { count: 1 })!.text, { count: 1 })).toBe('1 frame')
    expect(interpolate('fr', resolve('fr', {}, en, 'a.frames', { count: 0 })!.text, { count: 0 })).toBe('0 frames')
  })

  test('numbers take the language\'s decimal separator, with no grouping; strings go in as they are; a missing parameter stays visible', () => {
    expect(formatNumber('en', 1234.5)).toBe('1234.5')
    expect(formatNumber('fr', 1234.5)).toBe('1234,5')
    expect(formatNumber('es', 0.25)).toBe('0,25')
    expect(interpolate('fr', 'Libre : {size} Mo', { size: 2.5 })).toBe('Libre : 2,5 Mo')
    expect(interpolate('en', 'Saved {name}', { name: 'a_{b}.ser' })).toBe('Saved a_{b}.ser')
    expect(interpolate('en', 'Saved {name} {other}', { name: 'x' })).toBe('Saved x {other}')
  })

  test('the browser\'s language: the first one we have, English otherwise', () => {
    expect(detectLanguage(['es-MX', 'en'])).toBe('es')
    expect(detectLanguage(['de-DE', 'fr-CA', 'en'])).toBe('fr')
    expect(detectLanguage(['de', 'ja'])).toBe('en')
    expect(detectLanguage([])).toBe('en')
  })

  test('the pseudo-locale is longer, accented and keeps the parameters', () => {
    const p = pseudo('Save {name} now')
    expect(p).toContain('{name}')
    expect(p.length).toBeGreaterThan('Save {name} now'.length) // the text outside the parameters is about 40 % longer
    expect(resolve('qps', undefined, en, 'a.hello', { count: 2 })!.text).toContain('{name}')
  })
})

test.describe('the check of a translation', () => {
  test('the same named parameters, numbers, units and markup are kept', () => {
    expect(compareText('Free: {size} MB of 4 GB', 'Libre : {size} MB sur 4 GB')).toEqual([])
    expect(compareText('Free: {size} MB', 'Libre : {taille} MB')).toEqual([expect.stringContaining('parameters')])
    expect(compareText('Stop after 30 s', 'Arrêter après 3 s')).toEqual([expect.stringContaining('numbers')])
    expect(compareText('Writes at 80 MB/s', 'Écrit à 80')).not.toEqual([])
    expect(compareText('Use <b>Save</b> now', 'Use Save now')).toEqual([expect.stringContaining('markup')])
    expect(compareText('Light is {pct}%', 'La lumière est {pct}')).toEqual([expect.stringContaining('%')])
  })

  test('a plural variant is compared with the same variant in English, else with its other form', () => {
    expect(englishFor(en, 'a.frames_one')).toBe('{count} frame')
    expect(englishFor(en, 'a.frames_many')).toBe('{count} frames')
    expect(englishFor(en, 'a.frames_few')).toBe('{count} frames')
    expect(englishFor(en, 'a.nowhere')).toBeUndefined()
    expect(paramsOf('{b} {a} {b}')).toEqual(['a', 'b'])
  })

  test('the tour and the glossary have keys derived from their ids', () => {
    const e = contentEntries({ intro: { title: 'T', choices: [{ id: 'x', label: 'L' }] }, levels: [{ id: 'l', title: 'LT', goal: 'G', needs: 'N', steps: [{ id: 's', title: 'ST', text: 'tx', needs: 'sn' }] }] }, [{ id: 'g', term: 'G', short: 'S' }])
    expect(Object.keys(e).sort()).toEqual(['glossary.g.short', 'glossary.g.term', 'tour.choice.x', 'tour.intro.title', 'tour.level.l.goal', 'tour.level.l.needs', 'tour.level.l.title', 'tour.step.l.s.needs', 'tour.step.l.s.text', 'tour.step.l.s.title'])
  })
})
