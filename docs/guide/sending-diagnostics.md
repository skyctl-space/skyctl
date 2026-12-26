# Sending us what we need when something does not work

*This page is for Linux. The Windows and macOS apps make their own diagnostics zip: [Windows](windows.md#when-something-does-not-work-save-diagnostics), [macOS](macos.md#when-something-does-not-work).*

A camera that is not found, a mount that is not listed, an app that crashes: we cannot see your computer, so the app makes **one file** with everything we need and you email it to us. It takes about two minutes, changes nothing on your computer, and removes your site coordinates, passwords, Bluetooth tokens and serial numbers before it writes anything, and also the numbers that would give your place away: the Sun's and the mount's altitude, azimuth and hour angle, and the minutes to the meridian.

The version must be 0.20.0 or newer (the corner of the status bar shows it); on an older one, update first ([Updating](updating.md)).

## 1. Something does not work: make the file in the app

No terminal needed. With everything plugged in the way it fails (the camera or mount connected, and **switched on**):

1. Open **Settings** (the gear at the top right), then **Help and records**, and find **Send diagnostics**.
2. Leave **Also test the cameras (a camera in use is interrupted)** on if nothing is recording. The app stops for about a minute and starts again by itself (the page reconnects); it is stopped only so the test can have the cameras to itself. The test lists every camera, opens each one, reads its settings and takes ten short frames, in a separate program, so a camera that crashes the test cannot hurt anything and tells us exactly where it stopped. While a recording runs the switch is off and the file is made without it.
3. Press **Make the diagnostic file**. A line says what it is doing.
4. When it is done, press **Download** and **email that file to us**, with what you expected ("the ASI2600MC and the ASI120 are plugged in") and what you saw ("only the ASI120 is listed").

## 1b. The same from a terminal

With a terminal on the computer (over SSH, or on its own screen):

```sh
sudo skyctl-diag
```

It lists what it is doing, and asks one question: *"The app will be stopped for about a minute... may I stop the app?"* Answer `y` if nothing is recording. The app is stopped only so the **camera test** can have the cameras to itself; it is started again by the tool. The test lists every camera, opens each one, reads its settings and takes ten short frames, in a separate program, so a camera that crashes the test cannot hurt anything and tells us exactly where it stopped.

At the end it prints the path of one file, `skyctl-diag-<date>.tgz` in your home folder. **Email that file to us.** Copy it to your laptop first if you ran it over SSH:

```sh
scp <your-user>@<the-computer>:skyctl-diag-*.tgz .
```

If the app is recording and you cannot stop it, run `sudo skyctl-diag --no-camera-test` instead (we then miss the camera test, so tell us which cameras you expect).

## 2. The app crashes: nothing to turn on

A small recorder runs in the background from the moment the package is installed (it uses almost nothing). Use SkyCtl as you normally do. Each time the app ends in a way you did not ask for, the recorder saves how it ended (for example *signal 11, a crash inside a camera library*), the app's last 400 log lines, the kernel messages around it (a USB camera dropping off the bus, running out of memory), the USB devices, and the power and temperature readings. It also notes every time a USB device appears or disappears.

After a crash, make the file as in step 1 and send it: it contains everything the recorder caught. Settings, Help and records, Send diagnostics says how many crashes it has caught. In a terminal: `skyctl-diag status`; to stop the recorder: `sudo skyctl-diag watch-off`.

## Tell us too

- What you expected ("the ASI2600MC and the ASI120 are plugged in") and what you saw ("only the ASI120 is listed").
- Which cameras and mounts work and which do not, by model name, and whether it happens with one of them alone.
- What you were doing when the app crashed (changing a setting, starting a recording, unplugging).
- The USB cable and port: the blue ports of a Raspberry Pi 5 are USB 3.

## What is in the file

| File | What it is for |
|---|---|
| `manifest.json` | the table of contents: every file with its size and SHA-256, the section it belongs to, how many values each removal rule took out (a bundle with a camera and "0 serial numbers removed" would be a warning sign), what you left out and what was cut to fit the size cap |
| `summary.txt` | the short text you can paste into a mail or an issue: version, system and board, the cameras and mounts by model, the app's notices (by key), the last error line, the number of crashes caught, and a line of your own if you typed one |
| `usb/usb.txt` | `lsusb`, the USB tree with speeds, the permissions of every USB device (a camera the app is not allowed to open looks like a camera that is not found), the serial devices |
| `kernel/dmesg.txt` | the kernel's messages: a camera that resets, a USB controller that complains, a serial port that appears |
| `system/system.txt` | (on a small x86 computer, a laptop or a virtual machine also the maker, model and BIOS (never serial numbers), the processor, the **USB controller** chip and driver (`lspci`), **USB autosuspend** (the kernel powering a camera down) per device, the temperatures and whether it runs on mains or battery; on a Raspberry Pi 5 also the USB power: `usb_max_current_enable` (0 is the default 600 mA for all ports together, 1 is lifted: [Troubleshooting](troubleshooting.md#raspberry-pi-5-the-usb-current-limit)), the supply's own rating if it said one, the 5 V input voltage and the kernel's over-current lines) the computer, the versions of the app and of the camera libraries, which camera library the app can load, the udev rules, what else uses the serial ports |
| `camera-test/camera-test.txt` | the camera self-test, step by step |
| `journal/app-journal.txt`, `events/`, `mount-trace/` | the app's own log and its event and mount-command logs of the last days |
| `crashes/` (with `watch.jsonl`) | what the crash recorder caught |
| `settings/settings.json`, `api/app-api.json`, `health/health-check.txt` | the app's settings (the place removed), what it reports (or, if the collector could not reach the app, the address it tried and the error), the output of `skyctl-check` |

### Choosing, looking and the size (terminal)

The file is split into **sections** (`summary`, `system`, `usb`, `kernel`, `journal`, `events`, `mount-trace`, `settings`, `api`, `health`, `camera-test`, `crashes`). The summary is always there; `--sections` keeps only the ones you list, and the manifest says which were left out:

```sh
sudo skyctl-diag --sections usb,kernel,journal --note "the mount is not listed"   # a smaller file, and a line for the summary
sudo skyctl-diag --max-mb 5                                                         # a smaller size cap (20 MB compressed by default)
skyctl-diag show skyctl-diag-<date>.tgz                                             # what is in a file, as a table: sections, sizes, what was removed
skyctl-diag summary                                                                 # the summary text only, no file made
```

Over the size cap the oldest days of the event and mount logs go first, then the oldest lines of the app's log; never the summary, the camera test or the crashes. The manifest's `truncated` says what went. A file made before this version has no manifest (`show` says so); it is read the same way by us. The format of the manifest is [`docs/reference/diag-manifest.schema.json`](../reference/diag-manifest.schema.json).

### What is not in the file, and what is

- **Never in it**: your latitude and longitude, your place's name, passwords, Bluetooth tokens and addresses, camera and device serial numbers, MAC addresses, and the altitude, azimuth, hour angle and minutes to the meridian of the Sun or of the mount (with the time, those would give your place away, so they are removed rather than rounded).
- **In it, because we need it**: every time stamp (UTC), what happened in what order, the Sun's right ascension and declination (the same from anywhere), which side of the pier the mount was judged to be on, flags, errors and the model of each device.
- **Not hidden**: the time zone of your computer's clock (it shows the region at best) and the names of the cameras and mounts by model.

Open the `.tgz` yourself if you want to see it all before sending (`tar tzf skyctl-diag-*.tgz`, then `tar xzf`): it is plain text.
