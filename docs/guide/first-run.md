# The first minutes: the setup

The first time you open SkyCtl on a box that has never been set up, a sheet asks a few questions. It takes about two minutes, every step can be skipped, and the box remembers where you stopped: close the page, lose the Wi-Fi or switch to another phone and it opens at the same step. A box that was already in use before the setup existed counts as set up and never shows it.

On a phone the sheet is full screen; on a computer it is a centred panel with the list of steps at its left. The screen behind it is not changed.

## The steps

1. **Welcome.** Says you are in the right place (the address you are connected to) and that anyone on this network can open the page until a password is set. *Start setup*, or *Not now* to close the sheet on this phone (the box keeps its state; *Settings, Box, Finish setup* opens it again).
2. **Name this box.** The name shows on every phone. *Also use it as the network name* offers the same name as the address phones find the box at (`garden-scope.local`); it is on by default only when the box still has the factory name `raspberrypi`. *Other ways to reach this box* lists the name, the address and the box number. If the name does not open on a phone, use the address.
3. **What do you image?** *Solar and planetary* is the one mode today. *Deep sky* is shown greyed, with *Not supported yet*, and a link to the project's releases page, which says when it arrives. You can see the mode again in *Settings, Box*.
4. **Where are you observing?** Go to Sun and the eclipse times need your position.
    - **Use this phone's location.** A phone shares its location only with a secure page, and the box's page is plain `http`. So a small page on the project's site asks for it and brings you back with the numbers; you see them, and nothing is stored until you press *Use this site*. It needs the internet for a moment; if the phone cannot reach the page the button is greyed and says so. The coordinates go from the phone to the box only. On a box reached by a secure address there is no detour.
    - In the window of the **Mac app** the button is greyed: macOS does not give that window the computer's location. Type it in, or open the box on your phone.
    - **Type it in.** Latitude and longitude as `45.7640`, `45 45.8 N` or `45° 45′ 48″ N`. East and North are positive; West and South are negative, or write W and S.
    - **I'll do it later.** *Skip*; Go to Sun stays greyed, with its reason, until a position is set.

    When this phone is in another time zone than the box, or the box's clock is wrong and not synchronised to a time server, this step offers to set them from the phone.
5. **Protect it with a password** (*Protect this box*). Optional. A password keeps other people on your network from moving the telescope, and you need one before you can use the box away from home. Without one, anyone on the network can use the box. *Skip for now* leaves it for later. See [Passwords, devices and who can do what](passwords-and-devices.md).
6. **Put it on your phone.** How to add the page to the Home Screen so it opens like an app, and how to pair another phone. *Skip, I will do it later* is there too. See [Phone setup](phone-setup.md).
    On a Mac or a Windows computer that does not have it yet, one more step follows: **Colour sky picture** (about 80 MB, for non-commercial use). Nothing is downloaded unless you press the button, the download goes on while you finish the setup, and *Skip* or *Next* leaves it for [Settings, Sky](macos.md#the-sky-map).
7. **Done.** What was set and what to do next: open the Camera tab and choose what you point at, connect your camera and mount, set your optics. *Show me around* starts the guided tour; *Open the Camera tab* leaves it for later.

## Running it again

*Settings, Box, Run setup again* goes through the same steps on a box that is done. Nothing is erased, and what you change is saved as you go.
