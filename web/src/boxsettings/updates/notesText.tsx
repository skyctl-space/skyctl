import { Fragment, type ReactNode } from 'react'

/**
 * The small markdown a release note uses, as React nodes and never as HTML (the rule of `web/scripts/check-html-sinks.mjs`): `**bold**`, `_italic_`,
 * `` `code` `` and `[text](link)` (the words of a link, never the link: a note is text that somebody else wrote, ADR 0070). Anything else stays as written.
 */
const MARK = /\*\*([^*]+)\*\*|`([^`]+)`|\[([^\]]+)\]\([^)\s]*\)|(?<![\w])_([^_]+)_(?![\w])/g

export function noteText(text: string): ReactNode {
  const out: ReactNode[] = []
  let last = 0
  let n = 0
  for (const m of text.matchAll(MARK)) {
    if (m.index > last) out.push(<Fragment key={n++}>{text.slice(last, m.index)}</Fragment>)
    if (m[1] !== undefined) out.push(<strong key={n++}>{m[1]}</strong>)
    else if (m[2] !== undefined) out.push(<code key={n++}>{m[2]}</code>)
    else if (m[3] !== undefined) out.push(<Fragment key={n++}>{m[3]}</Fragment>)
    else out.push(<em key={n++}>{m[4]}</em>)
    last = m.index + m[0].length
  }
  if (last < text.length) out.push(<Fragment key={n++}>{text.slice(last)}</Fragment>)
  return <>{out}</>
}
