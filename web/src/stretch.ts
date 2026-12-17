import { useEffect, useState } from 'react'
import { api, reportError } from './api'
import { t } from './i18n'

/** The preview's auto-stretch is one setting for everyone watching; the overlay button and More > Screen show and change the same one. */
let value = false
let loaded = false
/** The faint-object stretch (deep sky), on top of `value`. */
let faint = false
/** The deep-sky screen is showing: only then does this page keep the faint stretch when it switches the stretch (the solar screen's switch drops it). */
let faintInUse = false
const listeners = new Set<() => void>()
const emit = () => listeners.forEach((l) => l())

function load() {
  api<{ stretch: boolean; faint?: boolean }>('GET', '/preview')
    .then((r) => { if (r.stretch !== value || !!r.faint !== faint || !loaded) { value = r.stretch; faint = !!r.faint; loaded = true; emit() } })
    .catch((e) => reportError(e, t('stretch.reading_the_auto_stretch_setting')))
}

function send(on: boolean, f: boolean) {
  value = on // shown at once; the server answer below confirms or puts it back
  faint = f
  emit()
  api('PUT', '/preview', { stretch: on, faint: f }).catch((e) => { reportError(e, t('stretch.changing_auto_stretch')); load() })
}

function useShared() {
  const [, force] = useState(0)
  useEffect(() => {
    const l = () => force((n) => n + 1)
    listeners.add(l)
    if (!loaded) load()
    window.addEventListener('focus', load)
    return () => { listeners.delete(l); window.removeEventListener('focus', load) }
  }, [])
}

export function useStretch(): [boolean, (on: boolean) => void] {
  useShared()
  return [value, (on) => send(on, faintInUse && faint)]
}

export type StretchMode = 'off' | 'auto' | 'faint'
/** The deep-sky screen's three choices: the picture as it is, the auto-stretch, or the stretch for faint objects. Display only. */
export function useStretchMode(): [StretchMode, (m: StretchMode) => void] {
  useShared()
  useEffect(() => { faintInUse = true; return () => { faintInUse = false } }, [])
  return [!value ? 'off' : faint ? 'faint' : 'auto', (m) => send(m !== 'off', m === 'faint')]
}
