# Trying SkyCtl on Windows with an EQ6 and a NexStar 6SE

Thank you for trying this. **The Windows version is experimental** ([ADR 0094](../adr/0094-windows-is-experimental-and-never-costs-linux.md)). On real hardware only one PC with two cameras (a Player One Apollo-M MINI and a ZWO ASI462MM) and one mount (a ZWO AM3 over USB) has been tried, **never an EQ6 or a 6SE** ([first trial](2026-12-25-windows-first-hardware-trial.md)). Something will probably not work. That is what we want to learn. No programming is needed.

## Safety first

- **The Sun:** never point a telescope at or near the Sun without a proper full-aperture solar filter on the front (cover or remove the finder too). The easiest way to stay safe: do all of this **at night, or indoors with the Sun nowhere in reach**.
- **Keep a hand near the mount's power switch** whenever the mount may move. If it keeps moving or does something you did not expect, switch it off. Software stop buttons are not proven yet.
- Do not leave the telescope unattended during these tests.

## What you need

- A PC with Windows 10 or 11, 64-bit, with a USB port for each device.
- SkyCtl for Windows: `SkyCtl-Windows-experimental_<version>_x64-setup.exe` from the [releases page](https://github.com/skyctl-space/skyctl/releases), 0.34.0 or newer ([how to install it](../guide/windows.md#install-it)). Windows warns that the publisher is unknown: "More info", then "Run anyway". Only do that for a file from that page.
- **EQ6:** a USB cable to the mount if it has a USB port (EQ6-R). Older EQ6: an "EQDirect" cable to the hand controller's socket on the mount, or the SynScan hand controller's cable with the hand controller in **PC Direct Mode**.
- **Camera (if you have one):** ZWO, Player One, ToupTek, QHY or SVBONY. SkyCtl brings the makers' libraries; **you install the maker's Windows camera driver yourself** from the maker's website (ZWO's, Player One's, ToupTek's with ToupSky, QHY's camera driver package, SVBONY's) before you plug it in. Only a Player One Apollo-M MINI and a ZWO ASI462MM have been tried on Windows, on a PC that already had their drivers.
- **Microsoft runtimes**, only for a ZWO filter wheel or rotator, or an SVBONY camera: the installer offers Microsoft's download when one is missing ([details](../guide/windows.md#the-microsoft-runtimes)). Tell us whether it offered it, and whether the device appeared afterwards.
- What is supported, device by device: [SkyCtl on Windows](../guide/windows.md).
- **NexStar 6SE:** the USB cable to the hand control (NexStar+), or Celestron's RS-232 cable and a USB-serial adapter. SkyCtl's Celestron driver **has never moved a real mount** and does not guide.

## Steps

Note for each step: did it work, and if not, what did the screen say? A photo of the screen is perfect.

1. **Start.** Start SkyCtl. If Windows Firewall asks, allow it on private networks. Open `http://localhost:8080` in the browser on that PC (the app may open it for you). Set up a password if it asks.
2. **Without any hardware.** In the Camera tab open the simulated camera. In Record, make a short recording with "Video and stack". Do you see the recording and the stacked picture in the file list?
3. **The camera.** Plug it in. Is it listed? If a message says Windows has no driver, or a library is missing, copy the message. Then open it: does the picture move? Note the frames per second shown, at full frame and with a small region.
4. **Recording.** With the camera, record about 2000 frames to the PC's own disk, then to a USB drive if you have one. Were any frames dropped? Did the stack appear? Then use *Settings > Storage > Eject drive* before unplugging the drive (tried once, on one drive; wait for "Safe to remove the drive"). Also try it once with a file of the drive open in another program: does it refuse and say why? Does the drive really disappear from the taskbar's *Safely Remove Hardware* list after a successful eject?
5. **The EQ6.** Switch the mount on **at home** (counterweight down, telescope towards the pole). Plug in the cable and close other programs that use it (Stellarium, EQMOD, NINA, SharpCap). In SkyCtl, connect the mount with **Find my mount**, or choose Sky-Watcher and the `COM` port.
   - Does it connect?
   - With the slew pad at a **low speed**: press and hold North, then release. Does it move, and stop when you let go? Same for South, East and West.
   - Switch tracking on. Does the right ascension axis turn slowly?
   - Press STOP while the pad moves it. Does it stop at once?
   - With the mount connected and still (not moving), pull the USB cable out. Within about 10 seconds, does SkyCtl say it lost the mount, and does the page stay responsive? Plug it back in: does SkyCtl find it again by itself?
6. **The NexStar 6SE.** Follow the checks "Celestron mounts through the hand control" (C1 onwards) in the [hardware checklist](hardware-checklist.md), in order, at night or indoors. Start without aligning (C1), then align on the hand control before any Go to. Stop and switch the mount off if it does anything you did not expect. If the mount does not connect, also run `celestron-probe.exe` (release "celestron-probe" on the SkyCtl release page, read its `README.txt`) and send back `celestron-report.txt`.
7. **While it records**, use the PC for something else (a browser, a video). Were frames dropped?
8. **Diagnostics.** In the menu of the SkyCtl icon near the clock choose *Save diagnostics...*, save the zip, open it and look: is anything private in it (your place, your name, a serial number)? Keep this file for your report.
9. **Close.** Stop any recording, then close SkyCtl. In the Task Manager, is any `skyctl` program still running?

## What to send back

- Your notes and photos, the Windows version (Settings > System > About), and the camera and cable models.
- The diagnostics zip of step 8 ("Save diagnostics..."). Make another right after anything that went wrong; if SkyCtl or its server crashed, the zip has the record.
- `celestron-report.txt`, if you ran that tool.

Send them to whoever gave you the download, or open an issue on GitHub with "Windows" in the title.
