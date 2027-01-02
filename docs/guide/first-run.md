# The first minutes: the setup

The first time you open SkyCtl on a computer that has never been set up, a sheet asks a few questions. It takes about two minutes, every step can be skipped, and the computer remembers where you stopped: close the page, lose the Wi-Fi or switch to another phone and it opens at the same step. A computer that was already in use before the setup existed counts as set up and never shows it.

On a phone the sheet is full screen; on a computer it is a centred panel with the list of steps at its left. The screen behind it is not changed.

## The steps

1. **Welcome.** Says you are in the right place (the address you are connected to) and that anyone on this network can open the page until a password is set. *Start setup*, or *Not now* to close the sheet on this phone (the computer keeps its state; *Settings, Computer, Finish setup* opens it again).
2. **Size of the controls.** How big the buttons and text are on this device, with a live preview: *Automatic* (preselected), *Gloves*, *Standard* or *Compact*. The whole sheet changes as you pick. It is kept on this device only and can be changed later in *Settings, Display*.
3. **Name this computer.** The name shows on every phone. *Also use it as the network name* offers the same name as the address phones find the computer at (`garden-scope.local`); it is on by default only when the computer still has the factory name `raspberrypi`. *Other ways to reach this computer* lists the name, the address and the computer number. If the name does not open on a phone, use the address.
4. **What do you image?** *Solar and planetary* is the default. *Deep sky* (Beta) is the other card: the first time you pick it, SkyCtl says in a few words that it is tested on simulators only and asks you to confirm. You can see the mode again in *Settings, Computer*.
5. **Where are you observing?** Go to Sun and the eclipse times need your position.
    - **Use this phone's location.** A phone shares its location only with a secure page, and the computer's page is plain `http`. So a small page on the project's site asks for it and brings you back with the numbers; you see them, and nothing is stored until you press *Use this site*. It needs the internet for a moment; if the phone cannot reach the page the button is greyed and says so. The coordinates go from the phone to the computer only. On a computer reached by a secure address there is no detour.
    - In the window of the **Mac app** the button is greyed: macOS does not give that window the computer's location. Type it in, or open the computer on your phone.
    - **Type it in.** Latitude and longitude as `45.7640`, `45 45.8 N` or `45° 45′ 48″ N`. East and North are positive; West and South are negative, or write W and S.
    - **I'll do it later.** *Skip*; Go to Sun stays greyed, with its reason, until a position is set.

    When this phone is in another time zone than the computer, or the computer's clock is wrong and not synchronised to a time server, this step offers to set them from the phone.
6. **Protect it with a password** (*Protect this computer*). Optional. A password keeps other people on your network from moving the telescope, and you need one before you can use the computer away from home. Without one, anyone on the network can use the computer. *Skip for now* leaves it for later. See [Passwords, devices and who can do what](passwords-and-devices.md).
7. **Put it on your phone.** How to add the page to the Home Screen so it opens like an app, and how to pair another phone. *Skip, I will do it later* is there too. See [Phone setup](phone-setup.md).
    On a Mac or a Windows computer that does not have it yet, one more step follows: **Colour sky picture** (about 80 MB, for non-commercial use). Nothing is downloaded unless you press the button, the download goes on while you finish the setup, and *Skip* or *Next* leaves it for [Settings, Sky](macos.md#the-sky-map).
8. **Done.** What was set and what to do next: open the Camera tab and choose what you point at, connect your camera and mount, set your optics. *Show me around* starts the guided tour; *Open the Camera tab* leaves it for later.

## Running it again

*Settings, Computer, Run setup again* goes through the same steps on a computer that is done. Nothing is erased, and what you change is saved as you go.
