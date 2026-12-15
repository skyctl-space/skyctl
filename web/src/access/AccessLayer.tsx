import { useEffect } from 'react'
import type { Status } from '../api'
import { PairClaim } from './PairClaim'
import { SignInSheet } from './SignIn'
import { refreshAuth, setBoxLocked, showSheet } from './auth'

/**
 * Everything the page needs to know who is using it, in one place for `App.tsx`: asks the box at the start and again when its access mode changes
 * (a password set or reset elsewhere), shows the sign-in sheet over the page and the pairing page for a scanned QR code, and opens the reset page
 * from the link `#reset`.
 */
export function AccessLayer({ status }: { status: Status | null }) {
  const mode = status?.access?.mode
  useEffect(() => { void refreshAuth() }, [mode])
  const locked = !!status?.access?.locked
  useEffect(() => { setBoxLocked(locked) }, [locked])
  useEffect(() => {
    const reset = () => { if (window.location.hash === '#reset') { window.history.replaceState(window.history.state, '', window.location.pathname + window.location.search); showSheet('reset') } }
    reset()
    window.addEventListener('hashchange', reset)
    return () => window.removeEventListener('hashchange', reset)
  }, [])
  return (
    <>
      <PairClaim />
      <SignInSheet />
    </>
  )
}
