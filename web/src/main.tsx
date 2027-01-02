// first: the way back to another box's All scopes is taken out of the address before anything reads or rewrites it, signed in or not
import './fleet/home'
// next, before anything calls the box: with another scope managed, this is what sends each call the right way (ADR 0093)
import './fleet/managed'
import React, { lazy, Suspense } from 'react'
import { createRoot } from 'react-dom/client'
import { App } from './App'
import { getSetting, loadSettings } from './settings'
import { applyTheme, type Theme } from './theme'
import { initLanguage } from './i18n'
import './styles.css'
import './size.css'
import { applySize } from './size'
import { useEntry } from './entry'

// the deep-sky screen is a chunk of its own: a solar box does not load it
const DeepSkyApp = lazy(() => import('./deepsky/DeepSkyApp').then((m) => ({ default: m.DeepSkyApp })))

/** The screen of the box's mode. */
function Root() {
  return useEntry() === 'deepsky' ? <Suspense fallback={null}><DeepSkyApp /></Suspense> : <App />
}

// the size of the interface is on the page before anything is drawn (it is in localStorage: no flash of another size)
applySize()

// Saved preferences are loaded first so the UI starts with them (no flash of defaults).
Promise.all([loadSettings(), initLanguage()]).finally(() => {
  applyTheme(getSetting<Theme>('ui.theme', 'night')) // before the first paint: no flash of another theme
  createRoot(document.getElementById('root')!).render(
    <React.StrictMode>
      <Root />
    </React.StrictMode>,
  )
})
