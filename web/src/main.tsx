import React from 'react'
import { createRoot } from 'react-dom/client'
import { App } from './App'
import { getSetting, loadSettings } from './settings'
import { applyTheme, type Theme } from './theme'
import { initLanguage } from './i18n'
import './styles.css'

// Saved preferences are loaded first so the UI starts with them (no flash of defaults).
Promise.all([loadSettings(), initLanguage()]).finally(() => {
  applyTheme(getSetting<Theme>('ui.theme', 'night')) // before the first paint: no flash of another theme
  createRoot(document.getElementById('root')!).render(
    <React.StrictMode>
      <App />
    </React.StrictMode>,
  )
})
