// What each device of the rig says right now: one badge (tone, key) from fields of the status. Nothing here is remembered or sent.
import type { Status } from '../../api'
import type { Tone } from '../../components/ui'

export interface DeviceState { tone: Tone; key: string }
const s = (tone: Tone, key: string): DeviceState => ({ tone, key: `deepsky.rig.${key}` })
const off = () => s('off', 'not_connected')

export const exposing = (st: Status) => !!st.camera && (st.camera.exposing || st.capture.state === 'sequence' || st.capture.state === 'bursts')

export function deviceState(id: string, st: Status, tight = false): DeviceState | null {
  switch (id) {
    case 'optics': return st.optics?.setup?.active ? s('info', 'in_use') : s('warn', 'no_setup')
    case 'camera': return !st.camera ? off() : exposing(st) ? s('rec', 'exposing') : st.camera.cooler?.warmup ? s('warn', 'warming') : s('ok', 'ready')
    case 'guide_camera': return !st.guide_camera ? off() : st.guide?.state === 'guiding' ? s('rec', 'guiding') : s('ok', 'ready')
    case 'mount': return !st.mount ? off() : st.mount.slewing ? s('rec', 'slewing') : st.mount.park === 'parked' ? s('off', 'parked') : st.mount.tracking ? s('rec', 'tracking') : s('ok', 'ready')
    case 'focuser': return !st.focuser ? off() : st.focuser.moving ? s('rec', 'moving') : s('ok', 'ready')
    case 'filter_wheel': return !st.filter_wheel ? off() : st.filter_wheel.stuck ? s('bad', 'stuck') : st.filter_wheel.moving ? s('rec', 'moving') : s('ok', 'ready')
    case 'rotator': return !st.rotator ? off() : st.rotator.stuck ? s('bad', 'stuck') : st.rotator.moving ? s('rec', 'moving') : s('ok', 'ready')
    case 'flat_cover': return !st.flat_cover ? off() : s('ok', 'ready')
    case 'box': return tight ? s('warn', 'tight') : s('ok', 'ready')
    default: return null
  }
}
