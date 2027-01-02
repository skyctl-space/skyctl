# The remote control apps (iPhone, iPad and Android, beta)

SkyCtl has a small app for iPhone and iPad and another for Android. Both are in **beta**. They are the phone's own way to open a SkyCtl box: they find the box on your network, remember it and show its page. **They need a SkyCtl box** (a Raspberry Pi, a Linux computer, or SkyCtl on a Mac or a Windows PC) that is already running; on their own they do nothing.

Every control on the screen comes from the box, so the apps do not change when SkyCtl does, and a new SkyCtl version needs no app update. You can also open the same page in a browser; the apps only make that easier.

## Install the iPhone and iPad app

Needs iOS or iPadOS 17 or later. It is a public beta on TestFlight, Apple's own way to try an app before it is in the App Store.

1. Install **TestFlight** from the App Store (it is free).
2. Open the public beta link on the phone or iPad. The link is on the [install page](https://skyctl.app/install/#apps) of the site; until it is there, the page says so.
3. In TestFlight tap **Install** (or **Accept**, then **Install**).

TestFlight updates the app by itself when a new beta is out, and a beta build expires after 90 days, so install the next one when TestFlight says so. Apple's one-time review of the first public beta may delay the link.

## Install the Android app

Needs Android 13 or later. It is not in Google Play: you download a signed APK from the project's GitHub releases.

1. On the phone, open [github.com/skyctl-space/skyctl-android/releases/latest](https://github.com/skyctl-space/skyctl-android/releases/latest) and download `SkyCtl-<version>-Android.apk`. (Until the first beta is published, that page says there is no release.)
2. Open the downloaded file. If Android asks, allow **Install unknown apps** for the browser (or the files app) you opened it from, go back and tap **Install**.
3. Tap **Open**.

The app does not check for updates by itself. To update, download the newest APK the same way and open it: it installs over the old one and keeps your boxes. Every APK is signed with the same key, and `SHA256SUMS` on the release lets you check the file. You can switch *Install unknown apps* off again afterwards.

## Connect to a box

Open the app and pick the box from the list, or add one. The phone has to reach the box: on the same Wi-Fi, on the box's own hotspot (see [Field networking](hotspot.md)), or through Tailscale.

- **Found by itself.** A box on the network announces itself as `_skyctl._tcp`, and the app lists it. SkyCtl on a Mac or a Windows PC does not announce itself: add it by address or QR code.
- **Add a box** by its name (`astropi.local`), IP address, Tailscale name (`...ts.net`) or [Secure address](secure-address.md).
- **Scan a QR code.** In SkyCtl on another device open Settings, Security, to pair this phone, or Settings, Remote access, for the Tailscale address, and point the app at the code. Nobody types a password on the phone (see [Passwords, devices and who can do what](passwords-and-devices.md)).
- **Tailscale.** The Tailscale app on the phone must be connected (see [Remote access with Tailscale](remote-access.md)).

The app remembers every address of a box and opens the best one that answers: the Secure address, then the local name, the local IP and Tailscale. It offers to remember the Tailscale or Secure address when the box has one. The list holds no password and no pairing code. Plain `http` is used only on private networks; the Android app refuses it elsewhere.

## What is different from a browser

- The box's page is the same page. Everything in this guide applies.
- The app finds and remembers boxes, so you do not type `.local` names or keep bookmarks.
- Both apps keep the screen awake while a box is open (a switch in the app turns that off). On an iPhone held sideways, the app moves its two buttons into the empty margin so the page gets the whole screen.
- Files the page saves (a recording's frames, an export) go to the phone's Downloads on Android and are offered in a strip with a progress bar on iPhone.
- The Home Screen steps of [Phone setup](phone-setup.md) are not needed in the apps, because the page is already inside one.
- On a phone over plain `http`, a browser will not share its location. The iPhone and iPad app can: it shows the box's page from the app itself, which counts as secure, so *Use this device's location* works (iOS asks once for the app; from iOS 27 it asks in the box's name, before that it names `127.0.0.1`, which is the app's own door: answer Allow). The Android app does not change this: type the latitude and longitude in Settings (or use the Secure address).

## What they do not do yet

- They are betas: some things have not been tried on real equipment yet, for example a real QR code, signing in with a password, and a real iPad or an iPad with iOS 17.
- Android cannot save a file that the page makes itself (the horizon editor's export): the app says so; use a browser for that.
- They add nothing to the page itself and do not work without a box. If something works better in a browser, please tell us in [an issue](https://github.com/skyctl-space/skyctl/issues/new/choose).
- Not on Google Play and not yet on the App Store.

## Problems

| What you see | What to do |
|---|---|
| The box is not in the list | Check the phone is on the same Wi-Fi (not a guest network or mobile data) and add it by IP address; a Mac or Windows box never appears in the list |
| A Tailscale name does not open | Open the Tailscale app on the phone and connect it |
| Android: the install is blocked | Allow *Install unknown apps* for the app you opened the file from |
| Android: "app not installed" when updating | The old copy came from a different build (for example a debug build). Uninstall it once and install the beta again |

To report a problem, say which app and which version (the release name or the TestFlight build) and whether the same page works in a browser. See [Sending us diagnostics](sending-diagnostics.md) for the box's side.

See also [Phone setup](phone-setup.md) and [Installation](install.md). The apps' source is in [skyctl-ios](https://github.com/skyctl-space/skyctl-ios) and [skyctl-android](https://github.com/skyctl-space/skyctl-android).
