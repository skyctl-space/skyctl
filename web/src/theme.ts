/** The three themes of the header button: day (light, for bright sun), night (dark, the default), red (one red ink, to keep dark-adapted eyes). */
export type Theme = 'night' | 'day' | 'red'

/** The order of the header button: day, night, red, and back to day. */
export function nextTheme(t: Theme): Theme { return t === 'day' ? 'night' : t === 'night' ? 'red' : 'day' }

/** The colour of the phone's browser bar for each theme (the page's own ground colour, never a bright one in the red theme). */
export const THEME_COLOR: Record<Theme, string> = { night: '#0E0C0B', day: '#f6f3ef', red: '#070101' }

/** Sets the theme on the page and on the `theme-color` meta; called before the first render and whenever the theme changes. */
export function applyTheme(t: Theme) {
  document.documentElement.dataset.theme = t
  document.querySelector('meta[name="theme-color"]')?.setAttribute('content', THEME_COLOR[t] ?? THEME_COLOR.night)
}
