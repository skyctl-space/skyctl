# Phone setup: the Home Screen app and the password

SkyCtl serves plain HTTP on port 80 and port 8080 and, by default, has no password. That works on your own Wi-Fi: open `http://<pi-name>.local` on the phone (with `:8080` it works too). This page covers what is worth doing on the phone and the optional password.

## The phone's own location

**This page is not a secure page, so the browser will not share this device's location: type the latitude and longitude.** Browsers share a location only with a secure page (HTTPS), and the plain address is not one, so the *Use this device's location* button is not offered and the Site fields ask for the coordinates instead. Open the computer on its [Secure address](secure-address.md) or its [Tailscale address](remote-access.md): both are secure pages and the button works there. The first-run setup has its own way round it (a small page of the project asks the phone and brings the numbers back).

## Add it to the Home Screen as an app

**iPhone and iPad** (use Safari):

1. Open `http://<pi-name>.local`, tap the **Share** button (the square with an arrow).
2. Scroll the sheet and tap **Add to Home Screen**.
3. Leave the name as *SkyCtl* (you can change it) and tap **Add**. If you see an **Open as Web App** switch, leave it on.

The SkyCtl icon is now on the Home Screen and opens full screen, with no address bar. iOS keeps a Home Screen app's data separate from Safari's, so the first-run questions can appear once more; that is normal. Set **Settings > Display & Brightness > Auto-Lock** to **Never** for the session, so the screen stays on while you observe (the app does not keep it awake).

**Android** (use Chrome): open the **menu** (three dots, top right) and tap **Add to Home screen**. On a plain `http://` page Chrome makes a shortcut and may not offer **Install app** (that needs a secure page), so the page can open with the browser bars. Keep the screen on while you observe: Settings > Display > **Screen timeout** to the longest, or use your phone's *keep screen on* setting.

**If `<pi-name>.local` does not open on your Android phone.** Some Android versions do not resolve `.local` names. Use the Pi's IP address instead (`http://<address>`, or `http://<address>:8080`) and give the Pi a fixed address in your router (a *DHCP reservation*), so the address does not change.

**In the SkyCtl app for iPhone, iPad or Android** ([how to install the beta](remote-control-apps.md)) the page is on the phone already, so the setup leaves out these Home Screen steps. Where the page names an address for another device, it is the computer's own.

**A computer:** Chrome and Edge can install the page as an app from the address bar's install icon only on a secure page; on plain `http://` just use the page in a browser tab.

## If something does not work

| What you see | What to do |
|---|---|
| `.local` does not open | Use the Pi's IP address (see above). Check you are on the same Wi-Fi, not the phone's guest network or mobile data |
| The location button is missing | The page is plain `http://`: type the latitude and longitude (see above) |
| The Home Screen app shows an old address | Delete the icon and add it again from the current address |
| The page opens but nothing responds | The service is not running on the Pi: `systemctl status skyctl`, and see [Troubleshooting](troubleshooting.md) |

## Password

Set it in the app: Settings (the gear), Security, **Set password**, or in the setup the first time the computer starts. See [Passwords, devices and who can do what](passwords-and-devices.md). A friend's phone is added with a code or a QR code from the same page: nobody types the password on it. **On a plain http page the password is not encrypted while it is typed: use it on a network you trust.** A computer that was already started with `SKYCTL_PASSWORD` in `/etc/default/skyctl` keeps that password the first time and moves it to the app's own file; remove the line afterwards. Scripts that sent the password as HTTP Basic still work for one more release; give them a token instead.

This is access control for a telescope on a LAN, not a hardened internet service. Do not expose the port to the internet.

See also [Installation](install.md), [Field networking](hotspot.md) (the Pi's own Wi-Fi, `http://10.42.0.1:8080`) and [Configuration](../reference/configuration.md).
