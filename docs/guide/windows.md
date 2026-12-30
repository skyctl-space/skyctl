# SkyCtl on Windows

SkyCtl is made and tested on Linux (a Raspberry Pi and x86-64 computers). There is also a **Windows app** for Windows 10 or 11, 64-bit. **Only two cameras (a Player One Apollo-M MINI and a ZWO ASI462MM) and one mount (a ZWO AM3 over USB) on one PC have been tried with it** ([what happened](../project/2026-12-25-windows-first-hardware-trial.md), 2026-12-25). Do not rely on it for an event you cannot repeat. [How to install it](#install-it) is below.

## What to expect

- **No promise of parity or testing.** A feature of the Linux version may be missing, or present and broken, on Windows. Windows is only improved as far as somebody takes it on ([why](../adr/0094-windows-is-experimental-and-never-costs-linux.md)).
- **What has been checked:** on an automatic Windows build machine, with no equipment, the installed app records and stacks on the simulated camera, stops cleanly, and loads the makers' libraries listed below. On one Windows 10 PC, installing, updating from 0.34.0 to 0.35.0, live view and recording with those two cameras, stacking from disk, and moving that one mount (slew pad, Go to Sun, Stop, Send home) have worked.

The words used here:

- **Works:** checked on the Windows build machine. That alone is not a check with a real device.
- **Tried:** seen working on one real PC, with one real device where one is needed.
- **Included:** built and included, not tried on Windows with real equipment.
- **Not supported:** not there.

## Install it

!!! warning "First install your camera's Windows driver"
    SkyCtl does not include it. Install it **before you plug the camera in**, and before you install SkyCtl, from the maker's own site:

    | Camera | Maker's download page | What to take |
    |---|---|---|
    | ZWO ASI | [ZWO camera driver](https://www.zwoastro.com/software/camera-driver/) | The native camera driver (ZWO says Windows needs it) |
    | Player One | [Player One software](https://player-one-astronomy.com/service/software/) | The camera native driver (Player One says Windows needs it) |
    | ToupTek and compatible brands | [ToupTek downloads](https://www.touptek-astro.com/downloads/) | The Windows driver, which comes with ToupSky (not checked on a PC) |
    | QHY | [QHY downloads](https://www.qhyccd.com/download/) | The All-in-One pack or the camera driver; it also brings the camera firmware (not checked on a PC) |
    | SVBONY | [SVBONY software and drivers](https://www.svbony.com/downloads/software-driver) | The driver for your model; which item of that page a camera needs under SkyCtl is not confirmed |

    Only the ZWO and Player One drivers have been used with SkyCtl, with one camera each. The pages were checked on 2026-12-26.

1. **Download** `SkyCtl-Windows_<version>_x64-setup.exe` from the [releases page](https://github.com/skyctl-space/skyctl/releases) (version 0.34.0 or newer), with `SkyCtl-Windows-README.txt` beside it. The Windows files are added after a release is published, once the Windows build has passed its check: if they are not there yet, look again later.
2. **Unknown publisher.** The installer is not code signed, so Windows warns you. The browser may ask you to *Keep* the file. SmartScreen shows *Windows protected your PC*: choose *More info*, then *Run anyway*. If Windows 11's *Smart App Control* blocks it there is no *Run anyway*: an unsigned program only runs with Smart App Control off, which is your decision, and Windows may not let you turn it on again without a reset.
3. **Run it.** It installs for your user only, with no administrator password. If WebView2 is missing, the installer downloads it (needs internet).
4. **The colour sky picture.** At the end the installer asks *Also download the colour sky picture (about 80 MB)?* It is what the sky map shows when you zoom in, for non-commercial use. It needs internet; a window shows the progress, and closing it skips the download. A failed or skipped download never fails the installation. A silent install and an update ask and download nothing: get it in *Settings > Sky* ([below](#the-sky-map)).
5. **Runtimes.** The installer offers Microsoft's download if a [runtime](#the-microsoft-runtimes) is missing (this has worked on one PC); only some devices need one.
6. **Start SkyCtl.** Its window shows the same page as on Linux. When Windows Firewall asks about `skyctl-server`, tick **Private networks** only and leave **Public networks** unticked (check both boxes before you allow: they may not be set that way when the question appears). The page is then open to phones and tablets on your own network or hotspot, at `http://<the computer's address>:8080`, and not to others on a café or hotel network. If a phone cannot connect, Windows may have your home Wi-Fi marked as *Public*: change that network to *Private* in Windows' network settings. On the computer itself SkyCtl works whatever you answer.

Closing the window does not stop SkyCtl: it stays in the tray near the clock. *Quit SkyCtl* there stops it, and is refused while a recording, a run, a flip or a Go to is going on. *Start with Windows* is off unless you turn it on. Quit SkyCtl before you shut Windows down or restart it.

**A lost password:** open a Command Prompt, run `"%LOCALAPPDATA%\SkyCtl\skyctl-server.exe" --reset-password` and type the code it prints under *Forgot the password?*.

**Where things are:** recordings in the `SkyCtl` folder of your Pictures (choose another in Settings, also if OneDrive backs up your Pictures); settings and logs in `%LOCALAPPDATA%\app.skyctl.desktop` (*Open the logs folder* in the tray menu).

### Updating

In a build made with the project's update key, **Settings > Updates** is the same page as on Linux: the version you run, what the new one changes, **Install**, and the list of versions from 1.0.0-beta5 on with your notes and "good" marks. Install copies your settings first, downloads that version and checks its signature, closes SkyCtl, installs and starts it again; nothing is installed while a recording, run, flip, Go to, tracking or guiding is going, and the page says which. **Go back** to an older version works the same way (choose the settings from when you left it, or today's) but needs internet, because the desktop app keeps no installer. If the new version does not start within 4 minutes, SkyCtl asks whether to go back. **Stay on this version (pin)** makes the app refuse every other version until you turn it off. The tray menu's *Check for updates* is still there and obeys the pin. This has not been tried on a real Windows install yet (simulators and tests only); for a version before 1.0.0-beta5, download its installer from the releases page and run it.

The tray menu has *Check for updates*. SkyCtl also looks once a day, and installs only when you say yes and nothing is running (no recording, run, flip, tracking or guiding). An update from 0.34.0 to 0.35.0 this way has worked on one PC. With no such menu item, quit SkyCtl, download the new installer and run it.

To remove it: quit SkyCtl, then *Windows Settings > Apps*. Settings and recordings stay.

## The sky map

The installer brings the map's data (the stars and objects, the deep star pack and the map itself, with their licence texts in the `sky` folder where SkyCtl is installed), and every update replaces it. Parts of it are for non-commercial use ([NOTICE](https://github.com/skyctl-space/skyctl/blob/main/NOTICE.md)).

The **colour sky picture** is a separate download of about 80 MB, from this project's GitHub release, checked before it is used. It goes into `%LOCALAPPDATA%\app.skyctl.desktop\sky\colour`, so updates keep it. In *Settings > Sky*: **Download** (with the progress, and **Cancel**), and **Remove the colour picture** to free the space. It is not downloaded or removed while a recording runs; a download already running waits for the recording to end. Without it the map is the same, with a plainer picture of the sky when you zoom in.

## What you install yourself

| For | Install |
|---|---|
| Any camera | The maker's Windows **camera driver**, before you plug the camera in: [links](#install-it) |
| ZWO filter wheel or rotator, SVBONY cameras | A Microsoft runtime, [see below](#the-microsoft-runtimes) |
| Mounts and accessories on a serial cable | The cable's driver (CH340, FTDI, Prolific ...) if Windows does not bring it |
| A phone or tablet as the screen | Nothing; when Windows Firewall asks, allow **private** networks only, not public |

The makers' libraries themselves (the `.dll` files) come with the installer, in the `lib` folder.

## The Microsoft runtimes

Two kinds of device need a Microsoft runtime that **SkyCtl does not include**. Microsoft allows only licensed Visual Studio users to redistribute it ([Microsoft's page](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist): "Redistribution is permitted only for licensed Visual Studio users"), so you get it from Microsoft and accept Microsoft's terms yourself.

| Only if you have | Install | From Microsoft |
|---|---|---|
| A ZWO filter wheel (EFW) or rotator (CAA) | Visual C++ 2008 Redistributable (x64). Microsoft no longer supports it | [vcredist_x64.exe](https://download.microsoft.com/download/5/D/8/5D8C65CB-C849-4025-8E95-C3966CAFD8AE/vcredist_x64.exe) |
| An SVBONY camera | Visual C++ Redistributable (x64), 2015 or later (many computers have it) | [vc_redist.x64.exe](https://aka.ms/vc14/vc_redist.x64.exe) |

- When you run the SkyCtl installer by hand and one is missing, it says so and offers to open Microsoft's download. A silent install or an update asks nothing.
- SkyCtl itself installs for your user only and asks for no administrator password. **Microsoft's runtime installer does ask for one**, so a computer where you are not an administrator needs somebody who is, for these devices only.
- **Without the runtime** SkyCtl runs and everything else works. The wheel, rotator or SVBONY camera is not listed, and the status bar says that the maker's library would not load and which runtime to install. Install it, then quit and start SkyCtl again.

## Cameras

| Maker | State | Note |
|---|---|---|
| Simulated camera | Works | |
| ZWO ASI | Tried with one camera, the ASI462MM | Live view, binning, region, FITS still and SER recording, with ZWO's driver already installed. Apparently on a USB 2 link (about 10 fps full frame 16-bit). Other models: not tried |
| Player One | Tried with one camera, the Apollo-M MINI | Live view, binning, stills and SER recording, with Player One's driver already installed. Other models: not tried |
| ToupTek and compatible brands | Included | Library loads |
| QHY | Included | Library loads. The camera firmware comes from QHY's driver package, not from SkyCtl |
| SVBONY | Included | Library loads. The library is a copy published by a third party, not by SVBONY |
| Webcams and other makers | Not supported | |

## Mounts

A mount connects over a serial (`COM`) port: its USB socket or a serial cable.

| Mount | State |
|---|---|
| Simulated mount | Works |
| ZWO AM3 / AM5 over USB | AM3 tried once: connect, slew pad, Go to Sun, Stop, Send home. No guiding, flip, park or sync, and pointing not checked with a camera. AM5: not tried |
| iOptron (CEM70 series, HAE69C) | Included |
| OnStep and OnStepX controllers | Included |
| Sky-Watcher (EQ6 and others) | Included |
| Any mount over Bluetooth | Not supported |
| Celestron, through the hand control (NexStar, SLT, CPC, Evolution; equatorial models even less certain) | Included: Go to, the slew pad and tracking; **no guiding**. Connect to the hand control's `COM` port and align on the hand control first. It has never moved a real Celestron mount |
| Mounts not listed | Not supported |
| ST4 guide cable | Not supported (as on Linux) |

## Filter wheels, focusers, rotators, flat panels

| Device | How it connects | State |
|---|---|---|
| ZWO EFW filter wheel | ZWO's library | Included; needs Visual C++ 2008 |
| Player One filter wheel | Player One's library | Included |
| ToupTek filter wheel | ToupTek's library | Included |
| QHY wheel on the camera's port | through the QHY camera | Included |
| QHY CFW3 on its own cable | `COM` port | Included. Not listed on its own unless its adapter names itself QHY: set `SKYCTL_QHY_CFW3_PORT=COM5` (your port) |
| ZWO EAF focuser | ZWO's library | Included |
| Gemini focuser | `COM` port (CH340) | Included |
| QHY Q-Focuser | `COM` port | Included. Set `SKYCTL_QHY_FOCUSER_PORT=COM5` if it is not listed |
| ZWO CAA rotator | ZWO's library | Included; needs Visual C++ 2008 |
| Gemini flip-flat | `COM` port (CH340) | Included |

Gemini devices are offered on every CH340 port, because the adapter does not say what is behind it: pick the right `COM` number.

## Features

| Feature | State | On Windows |
|---|---|---|
| Recording (SER, FITS) and stacking | Works | SER bursts, a FITS still and stacking from disk tried with an Apollo-M MINI and an ASI462MM on one PC |
| Sun, Moon and planet tracking and guiding, meridian flip, focus, calibration frames, cooler | Included | The same code as on Linux; guiding, the meridian flip, tracking with a camera and a cooled camera have not been tried on Windows |
| The web page, also from a phone or tablet on the same network | Tried | Windows must have the network marked *Private* ([Install it](#install-it), step 5) |
| Password, pairing a phone | Included | |
| Choosing the recording folder or drive | Included | Recordings go to `Pictures\SkyCtl` unless you choose another |
| Ejecting a drive | Included | *Eject drive* in Settings > Storage, [below](#ejecting-the-drive). One removable exFAT drive ejected on one PC; the refusals and re-plugging have not been tried |
| Wi-Fi and hotspot, computer name, clock and time zone | Not supported | Use Windows Settings |
| Reaching it by a `.local` name | Included | `http://<computer-name>.local:8080` worked from another computer on the same network (one PC). SkyCtl shows it beside the computer's number (first-run setup, *Settings > Computer*, *Settings > Wi-Fi*). A phone may need the number: phones are untested, and the pairing code uses the number |
| The network now, and whether a phone can get in | Included | *Settings > Wi-Fi > Network status* (read only). A warning when the network is marked Public or the firewall keeps phones out, [below](#a-phone-cannot-connect) |
| Writing recordings directly to the drive | Not supported | |
| Power off, stopping on a low battery | Not supported | Use Windows' power settings. Do not let the PC sleep while you record |
| Remote access (Tailscale) and the Secure address | Not supported | |
| Plate solving | Not supported | |
| The sky map | Included | Its data is in the installer; the colour picture is a [separate download](#the-sky-map) |
| Deep sky (experimental on Linux, off by default) | Included | Never run with a device on Windows |
| Diagnostics file and crash record | Included | [Below](#when-something-does-not-work-save-diagnostics). Saving it from the web page and from the tray has worked on one PC |
| Updates | Included | The tray menu has *Check for updates* only in builds signed with the project's update key; otherwise download the new installer |

## A phone cannot connect

The usual reason is that Windows marks your network as **Public**, so nothing else on it can reach SkyCtl (the phone waits and gives up). In *Windows Settings > Network & internet*, open the network's properties and choose **Private network**. SkyCtl on the computer itself works either way.

SkyCtl says so by itself, in the status bar and where you set up a phone, when Windows Firewall does not let other devices in on the network you are on. It only reads Windows' settings and never changes them. If the network is Private and it still warns: *Windows Security > Firewall & network protection > Allow an app through firewall*, tick **Private** for `skyctl-server`. A firewall of another maker is not looked at.

## Ejecting the drive

*Settings > Storage > Eject drive* removes the USB stick, USB disk or memory card that recordings are written to, as *Safely Remove Hardware* does, without administrator rights. Wait for the message that it is safe before you pull it.

- It is off while a recording or stacking runs.
- If a file on the drive is open (an Explorer window on it may be enough, or a viewer), Windows refuses and SkyCtl says so: close it and try again.
- A disk inside the computer is never ejected (the button is greyed, with the reason).
- A USB card reader may disappear together with its card: plug the reader in again to use it.

## When something does not work: save diagnostics

Choose **Save diagnostics...** in the menu of the SkyCtl icon near the clock (right click). It works also when the server did not start, hangs or crashed. It asks where to save **one zip file**: attach that to your report. The web page offers the same file in *Settings* (without the camera test).

In the zip: SkyCtl's logs (also the previous ones) and what a server that died last said, with its exit code; the versions of SkyCtl and Windows; the `COM` ports and USB devices with their maker and product ids, and whether Windows has a driver; which makers' libraries load, and why one does not; what SkyCtl reports about cameras and the mount; its settings and recent mount commands. When the server is **not** running, it also tries each camera (a few seconds each, up to two minutes); to get that test, quit SkyCtl first and run `"%LOCALAPPDATA%\SkyCtl\SkyCtl.exe" --diagnostics "%USERPROFILE%\Desktop\diag.zip"` from a command prompt, or save from the tray when the server has failed.

Removed before it is written: your site's coordinates and what would give the place away, passwords and tokens, device serial numbers, Bluetooth and network addresses, e-mail addresses, and the Windows account and computer names. Names you typed yourself (a session, a folder) stay: look inside before you send it.

## Telling us what happened

Open an issue at <https://github.com/skyctl-space/skyctl/issues>, say "Windows", what you did and the devices, and attach the diagnostics zip. Volunteers can follow the [volunteer checklist](../project/windows-volunteer-checklist.md).
