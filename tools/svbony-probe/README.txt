svbony-probe: a test tool for an SVBONY camera on Windows
=========================================================

What it does: opens the camera with the same code SkyCtl uses, takes a few short pictures and writes down what
happened, in a file called svbony-report.txt. That file tells the SkyCtl developers what the camera can do.
It is a diagnostic test tool. It has NEVER been run with a real SVBONY camera.

It changes exposure, gain, the picture size and the bit depth. It does not switch a cooler on, does not write
firmware, keeps no picture and does not use the network. It takes about a minute per camera.


What you need
-------------
1. A Windows PC (64-bit, Windows 10 or 11) and the camera on a USB cable.
2. SVBONY's Windows camera driver (from svbony.com, Support, Software & Driver). If the camera already works in
   another program on this PC, it is installed.
3. SVBONY's library SVBCameraSDK.dll, the 64-bit one. It is NOT part of this tool. It is in SVBONY's Windows SDK
   (svbony.com, same page; the folder lib\x64), and programs such as SharpCap or N.I.N.A. that support SVBONY
   cameras bring a copy. Put the file in the same folder as svbony-probe.exe.
4. The Microsoft Visual C++ Redistributable for x64 (most PCs have it; the DLL needs VCOMP140.DLL from it):
   https://aka.ms/vs/17/release/vc_redist.x64.exe


Steps
-----
1. Put svbony-probe.exe and SVBCameraSDK.dll in a new folder.
2. Plug the camera in. Close every other program that can use it (SharpCap, N.I.N.A., FireCapture).
3. Point the camera at something with a little light (a lamp-lit room is good). Never at the Sun.
4. Double-click svbony-probe.exe. Windows will warn that the publisher is unknown, because the program is not
   signed: "More info", then "Run anyway". Only do this for the file you got from the SkyCtl project.
5. When it says done, send back svbony-report.txt (next to the program). Also say which camera model it is.


What is in the report
---------------------
The camera's model name, sensor size and settings, the library's version, and for each picture its size, timing
and brightness numbers (no picture). No serial number, place, date or user name: folders are replaced before they
are written. With two cameras of the same model, the last four characters of each serial number tell them apart.
Open it in Notepad and read it before sending, if you like.


Source and licence
------------------
https://github.com/skyctl-space/skyctl/tree/main/tools/svbony-probe  (MIT licence)
