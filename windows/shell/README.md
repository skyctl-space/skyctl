SkyCtl for Windows (experimental)
=================================

This is EXPERIMENTAL and UNTESTED ON REAL HARDWARE. SkyCtl is developed and tested on Linux (a Raspberry Pi and x86-64 Linux
computers). The Windows app is checked automatically on a build machine, with the simulated camera and mount only: no camera,
mount, drive or maker's driver has been tried with it. Do not rely on it for an event you cannot repeat.

Needs: Windows 10 or 11, 64 bit (x64).

Install
-------
1. Download SkyCtl-Windows-experimental_<version>_x64-setup.exe from the release page on GitHub.
2. The installer is NOT code signed, so Windows warns about an "unknown publisher":
   - the browser may ask you to "Keep" the file;
   - SmartScreen shows "Windows protected your PC": choose "More info", then "Run anyway";
   - if Windows 11 "Smart App Control" blocks it, there is no "Run anyway": Smart App Control has to be off for an unsigned program
     to run. Turning it off is your decision, and Windows may not let you turn it on again without a reset.
3. It installs for your user only (no administrator password). If WebView2 is missing, the installer downloads it (needs internet).
4. When Windows Firewall asks about skyctl-server, allow it on PRIVATE networks if a phone or tablet should reach it.

Use
---
- The SkyCtl window shows the same page as on the Linux box. A phone on the same network opens http://<computer-name>.local:8080
  (or the computer's address).
- Closing the window does NOT stop SkyCtl: it stays in the tray (near the clock). Click the icon to open it again.
- "Quit SkyCtl" in the tray menu stops it. It is refused while a recording, a run, a flip or a Go to is going on.
- "Start with Windows" in the tray menu is off unless you turn it on.
- Quit SkyCtl before you shut down or restart Windows: an end of the Windows session may not let it finish writing.
- Do not let the computer sleep while you record (Windows Settings > System > Power).
- Recordings go to the SkyCtl folder in your Pictures, unless you choose another folder in Settings. If OneDrive backs up your
  Pictures, choose another folder.
- Settings and the server's log: %LOCALAPPDATA%\app.skyctl.desktop ("Open the logs folder" in the tray menu).

Updates
-------
If this build was made with the project's update key, the tray menu has "Check for updates". SkyCtl looks once a day and installs
only when you say yes and nothing is running (no recording, run, flip, tracking or guiding). If there is no such menu item,
download the new installer and run it after quitting SkyCtl.

Cameras, mounts and drivers
---------------------------
- The makers' camera, filter wheel, focuser and rotator libraries are included (ZWO, Player One, ToupTek, QHY, SVBONY), in the
  lib folder where SkyCtl is installed; licences and notices are in the notices folder. NO DEVICE HAS BEEN TRIED with them.
- You install the maker's Windows DRIVER yourself, from the maker's website, before plugging the device in:
    ZWO         ZWO camera driver
    Player One  Player One camera driver
    ToupTek     ToupTek camera driver (it comes with ToupSky)
    QHY         QHY's "QHYCCD camera driver" package
    SVBONY      SVBONY camera driver
- You install Microsoft's runtimes yourself where SkyCtl says one is needed (they are NOT included):
    "Visual C++ 2008 Redistributable (x64)"        ZWO filter wheel (EFW) and rotator (CAA)
    "Visual C++ 2015-2022 Redistributable (x64)"   SVBONY cameras
- Mounts and serial accessories (Gemini focuser and flip-flat, QHY Q-Focuser and CFW3) connect over USB serial (a COM port);
  Windows may need the cable's driver (for example CH340, FTDI or Prolific, from its maker). Bluetooth mounts do not work.
- What works and what does not, device by device: https://github.com/skyctl-space/skyctl/blob/main/docs/guide/windows.md

Limits
------
- Recording and stacking have only been run on the build machine with the simulated camera.
- Wi-Fi and hotspot, the computer's name and clock, powering off, ejecting drives, remote access and the plate solver are not
  in the Windows version: use Windows' own settings.

Reports
-------
https://github.com/skyctl-space/skyctl/issues: say "Windows", the Windows version and the devices, and attach server.log.

Uninstall
---------
Quit SkyCtl, then remove it in Windows Settings > Apps. Your settings and recordings stay.
