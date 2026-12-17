import React, { lazy, Suspense } from 'react'
import { createRoot } from 'react-dom/client'
import { App } from './App'
import { getSetting, loadSettings } from './settings'
import { applyTheme, type Theme } from './theme'
import { initLanguage } from './i18n'
import './styles.css'
import { wantsDeepSky } from './deepsky/flag'

// the deep-sky preview is a chunk of its own: the solar screen does not load it
const DeepSkyApp = lazy(() => import('./deepsky/DeepSkyApp').then((m) => ({ default: m.DeepSkyApp })))

// Saved preferences are loaded first so the UI starts with them (no flash of defaults).
Promise.all([loadSettings(), initLanguage()]).finally(() => {
  applyTheme(getSetting<Theme>('ui.theme', 'night')) // before the first paint: no flash of another theme
  createRoot(document.getElementById('root')!).render(
    <React.StrictMode>
      {wantsDeepSky() ? <Suspense fallback={null}><DeepSkyApp /></Suspense> : <App />}
    </React.StrictMode>,
  )
})
