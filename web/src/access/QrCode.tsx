import { useMemo } from 'react'
import qrcode from 'qrcode-generator'

/**
 * A QR code drawn here, in the page (qrcode-generator, MIT, no network): the address with its pairing secret never goes to a third party.
 * Always dark on white with a quiet zone, in every theme: a phone's camera needs the contrast, so it is a bright island even at night.
 */
export function QrCode({ text, size = 220, label }: { text: string; size?: number; label: string }) {
  const rects = useMemo(() => {
    const q = qrcode(0, 'M')
    q.addData(text)
    q.make()
    const n = q.getModuleCount()
    const cells: string[] = []
    for (let r = 0; r < n; r++) {
      let run = -1
      for (let c = 0; c <= n; c++) {
        const dark = c < n && q.isDark(r, c)
        if (dark && run < 0) run = c
        if (!dark && run >= 0) { cells.push(`M${run + 4} ${r + 4}h${c - run}v1h-${c - run}z`); run = -1 }
      }
    }
    return { d: cells.join(''), n }
  }, [text])
  const side = rects.n + 8 // four modules of quiet zone on every side
  return (
    <svg className="qr" role="img" aria-label={label} width={size} height={size} viewBox={`0 0 ${side} ${side}`} shapeRendering="crispEdges" data-testid="qr-code">
      <rect width={side} height={side} fill="#ffffff" />
      <path d={rects.d} fill="#000000" />
    </svg>
  )
}
