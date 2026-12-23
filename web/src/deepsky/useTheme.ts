import { useEffect, useState } from 'react'

/** The page's theme (`data-theme`), for the pictures that are drawn in it. */
export const useTheme = () => {
  const [v, setV] = useState(() => document.documentElement.dataset.theme ?? 'night')
  useEffect(() => {
    const mo = new MutationObserver(() => setV(document.documentElement.dataset.theme ?? 'night'))
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] })
    return () => mo.disconnect()
  }, [])
  return v
}
