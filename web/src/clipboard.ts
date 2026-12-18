/**
 * Copy `text` to the clipboard, also on a plain `http://` page, where `navigator.clipboard` does not exist: the old `copy` command then takes it from a
 * textarea that lives for this call only. The textarea is put in `host` (beside the button that was tapped), so a dialog that keeps the focus to itself
 * does not take it away. False when the browser refused: the caller then selects the text and says so. Call it from a tap.
 */
export async function copyText(text: string, host: HTMLElement = document.body): Promise<boolean> {
  if (window.isSecureContext && navigator.clipboard?.writeText) {
    try {
      await navigator.clipboard.writeText(text)
      return true
    } catch { /* not allowed here: the old way below */ }
  }
  const area = document.createElement('textarea')
  area.value = text
  area.readOnly = true // no keyboard comes up on a phone
  area.setAttribute('aria-hidden', 'true')
  area.style.cssText = 'position:absolute;width:1px;height:1px;opacity:0'
  const before = document.activeElement
  host.appendChild(area)
  try {
    area.focus({ preventScroll: true })
    area.select()
    area.setSelectionRange(0, text.length) // iOS does not take select() alone
    return document.execCommand('copy')
  } catch {
    return false
  } finally {
    area.remove()
    if (before instanceof HTMLElement) before.focus({ preventScroll: true })
  }
}
