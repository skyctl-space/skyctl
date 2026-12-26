SkyCtl for Windows (experimental)
=================================

This is EXPERIMENTAL and HARDLY TESTED ON REAL HARDWARE. SkyCtl is developed and tested on Linux (a Raspberry Pi and x86-64 Linux
computers). The Windows app is checked automatically on a build machine, with the simulated camera and mount. On real hardware
only one PC with two cameras (a Player One Apollo-M MINI and a ZWO ASI462MM) and one mount (a ZWO AM3 over USB: no guiding or flip) has been tried: no
filter wheel, focuser, rotator or flat panel, no other camera or mount. Do not rely on it for an event you cannot repeat.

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
4. When Windows Firewall asks about skyctl-server, tick PRIVATE networks only and leave PUBLIC unticked (check both boxes: they may not be set that way). This lets a phone or tablet on your own network reach it. If it cannot, set your Wi-Fi to "Private" in Windows' network settings.

Sky map
-------
The installer brings the sky map's data, and updates replace it. When you run the installer by hand it also asks whether to download the
colour sky picture (about 80 MB, for non-commercial use); a silent install or an update asks nothing. Settings > Sky has Download,
Cancel and Remove for it. It is kept in %LOCALAPPDATA%\app.skyctl.desktop\sky\colour, so updates keep it.

Use
---
- The SkyCtl window shows the same page as on the Linux box. A phone on the same network opens
  http://<the computer's address>:8080.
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
  lib folder where SkyCtl is installed; licences and notices are in the notices folder. Only Player One's and ZWO's camera libraries have been used with a device.
- You install the maker's Windows DRIVER yourself, from the maker's website, before plugging the device in:
    ZWO         ZWO camera driver
    Player One  Player One camera driver
    ToupTek     ToupTek camera driver (it comes with ToupSky)
    QHY         QHY's "QHYCCD camera driver" package
    SVBONY      SVBONY camera driver
- Microsoft runtimes, ONLY for some devices. SkyCtl does NOT include them: Microsoft lets only licensed Visual Studio users
  redistribute them. Get them from Microsoft and accept Microsoft's terms there:
    ZWO filter wheel (EFW) and rotator (CAA): "Visual C++ 2008 Redistributable (x64)" (no longer supported by Microsoft)
      https://download.microsoft.com/download/5/D/8/5D8C65CB-C849-4025-8E95-C3966CAFD8AE/vcredist_x64.exe
    SVBONY cameras: "Visual C++ Redistributable (x64)", 2015 or later (many computers have it already)
      https://aka.ms/vc14/vc_redist.x64.exe
  The installer offers to open the download when one is missing. Their installers ask for an administrator password; SkyCtl's
  does not. Without it, SkyCtl runs; that device is not listed and the status bar says which runtime to install.
- Mounts (ZWO AM3/AM5, iOptron, OnStep, Sky-Watcher, and Celestron through its hand control: Go to and tracking only) and serial
  accessories (Gemini focuser and flip-flat, QHY Q-Focuser and CFW3) connect over USB serial (a COM port);
  Windows may need the cable's driver (for example CH340, FTDI or Prolific, from its maker). Bluetooth mounts do not work.
- What works and what does not, device by device: https://github.com/skyctl-space/skyctl/blob/main/docs/guide/windows.md

Limits
------
- On real hardware, recording and stacking have only been run with one Player One and one ZWO camera on one PC.
- Wi-Fi and hotspot, the computer's name and clock, powering off, remote access and the plate solver are not
  in the Windows version: use Windows' own settings.

Ejecting a drive
----------------
Settings > Storage > "Eject drive" removes a USB stick, disk or card, without administrator rights. It refuses while a recording
runs or while a file on the drive is open. One removable drive has been ejected this way on one PC; the refusals have not been tried.

Reports
-------
Choose "Save diagnostics..." in the menu of the tray icon (it works even when the server does not start) and attach the zip to an
issue at https://github.com/skyctl-space/skyctl/issues: say "Windows" and what went wrong. Your site, passwords, serial numbers and
Windows account name are removed from it.

Uninstall
---------
Quit SkyCtl, then remove it in Windows Settings > Apps. Your settings and recordings stay.
