import type { Status } from './api'
import { t } from './i18n'

/** The maker of a camera driver, in words ("asi" is ZWO's driver name); an unknown driver is shown as it is. */
const cameraMaker = (driver: string): string => {
  switch (driver) {
    case 'asi': return 'ZWO'
    case 'qhy': return 'QHY'
    case 'playerone': return 'Player One'
    case 'toupcam': return 'ToupTek'
    case 'simulator': return t('startuptext.simulated')
    default: return driver
  }
}
const mountMaker = (driver: string): string => {
  switch (driver) {
    case 'zwo': return 'ZWO'
    case 'celestron': return 'Celestron'
    case 'skywatcher': return 'Sky-Watcher'
    case 'onstep': return 'OnStep'
    case 'ioptron': return 'iOptron'
    case 'simulator': return t('startuptext.simulated')
    default: return driver
  }
}

/**
 * What the box is doing while it reconnects the camera and the mount it had at the last start, in plain words ("Reconnecting the ZWO camera (USB)").
 * The status carries "driver id" and "driver device" strings; the device path and the camera id are not for the normal screen (they are in the diagnostics).
 * A camera that is open or a mount that is connected is not named: only the one that is missing.
 */
export function reconnectingText(status: Status): string | null {
  const st = status.startup
  if (!st.retrying) return null
  const cam = st.camera && !status.camera ? st.camera.split(' ')[0] : null
  const mnt = st.mount && !status.mount ? st.mount.split(' ')[0] : null
  // a mount address that is not a serial path is a Bluetooth address (the ZWO mounts have both)
  const device = st.mount ? st.mount.slice(st.mount.indexOf(' ') + 1).trim() : ''
  const mountLink = mnt === 'simulator' ? t('startuptext.simulated') : mnt === 'zwo' && device !== '' && !device.startsWith('/') && !/^COM\d/i.test(device) ? t('startuptext.bluetooth') : t('startuptext.usb')
  const camLink = cam === 'simulator' ? t('startuptext.simulated') : t('startuptext.usb')
  if (cam && mnt) return t('startuptext.reconnecting_both', { camera: cameraMaker(cam), camera_link: camLink, mount: mountMaker(mnt), mount_link: mountLink })
  if (cam) return t('startuptext.reconnecting_camera', { camera: cameraMaker(cam), link: camLink })
  if (mnt) return t('startuptext.reconnecting_mount', { mount: mountMaker(mnt), link: mountLink })
  return t('startuptext.reconnecting')
}
