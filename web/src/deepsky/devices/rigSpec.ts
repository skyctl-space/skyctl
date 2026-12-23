// The drawing of the rig on Equipment (ADR 0091): the optical setup in use gives the built-in drawing (or the person's own), the devices give what is on it.
import { useEffect, useState } from 'react'
import { api, type Status } from '../../api'
import type { OpticalSetup } from '../../components/OpticalSetups'
import { builtin, type BuiltinType, guessType, isBuiltin, isGuiding, tubeSize, withGuiding } from '../../drawing/builtins'
import type { Mode } from '../../drawing/layout'
import type { Devices, Spec } from '../../drawing/schema'

export interface RigSpec { spec: Spec; mode: Mode; type: BuiltinType | 'own'; own: string | null; oag: boolean; devices: Devices; focal: number | null; aperture: number | null }

/** The saved setups, read again when the one in use changes and every few seconds (a drawing saved from the Inspector shows without a reload). */
function useSetups(status: Status | null): OpticalSetup[] {
  const [list, setList] = useState<OpticalSetup[]>([])
  const o = status?.optics
  useEffect(() => {
    let live = true
    const read = () => { api<{ setups: OpticalSetup[] }>('GET', '/optics/setups').then((r) => { if (live) setList(r.setups) }).catch(() => {}) }
    read()
    const h = setInterval(read, 5_000)
    return () => { live = false; clearInterval(h) }
  }, [o?.setup?.active, o?.setup?.modified, o?.effective_focal_mm])
  return list
}

export function useRigSpec(status: Status): RigSpec {
  const list = useSetups(status)
  const setup = list.find((s) => s.name === status.optics?.setup?.active) ?? null
  const focal = status.optics?.effective_focal_mm ?? null
  const aperture = setup?.aperture_mm ?? null
  const own = setup?.drawing ?? null
  const type: BuiltinType = isBuiltin(setup?.drawing_type) ? setup!.drawing_type as BuiltinType : guessType(setup?.name ?? '', aperture, setup?.focal_length_mm ?? focal)
  const guiding = isGuiding(setup?.guiding) ? setup!.guiding as 'guide_scope' | 'oag' | 'none' : isGuiding(own?.guiding?.kind) ? own!.guiding!.kind as 'guide_scope' | 'oag' | 'none' : 'guide_scope'
  const base = own ?? builtin(type, tubeSize(type, aperture, setup?.focal_length_mm ?? focal, setup?.drawing_size))
  return {
    spec: withGuiding(base, guiding), mode: own ? 'picture' : 'line', type: own ? 'own' : type, own: own?.name ?? null, oag: guiding === 'oag', focal, aperture,
    devices: { rotator: !!status.rotator, filterWheel: !!status.filter_wheel, focuser: !!status.focuser },
  }
}
