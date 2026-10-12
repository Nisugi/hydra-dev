# Install Hydra

Every release is on the [releases page](https://github.com/Nisugi/hydra/releases),
a file for each system. The phone app, HydraFE, comes through TestFlight
instead.

These beta builds are not signed yet, so the first time you start Hydra
your system warns that it does not know who made it. Each section below
says how to let it run.

## Where Hydra keeps its files

Hydra makes two folders **beside where it starts**: `data`, for your
settings, layouts, highlights and the characters it knows, and `logs`, for
what each character read. Give Hydra a folder of its own and start it from
there. To move Hydra, move the folder: everything goes with it.

Passwords are not in either folder. Hydra keeps one only when you ask, in
your computer's own keyring.

## Windows

1. Download `hydra-windows-x86_64.zip`.
2. Extract it into a folder of your own, such as `Documents\Hydra`. Not into
   `Program Files`: Hydra writes its folders beside `hydra.exe`, and cannot
   write there.
3. Double-click `hydra.exe`. If Windows says *Windows protected your PC*,
   choose **More info**, then **Run anyway**.

The hub opens, and Hydra's icon appears in the tray.

If Windows says `VCRUNTIME140.dll` was not found, install Microsoft's
[Visual C++ Redistributable for x64](https://aka.ms/vs/17/release/vc_redist.x64.exe),
then start Hydra again.

A shortcut to `hydra.exe` works as well: it starts Hydra in the folder
`hydra.exe` is in, unless you change its *Start in*.

## macOS

Hydra for macOS runs on Macs with Apple silicon (M1 and later).

1. Download `hydra-macos.dmg`, open it, and drag Hydra into Applications.
2. Open Terminal and let it run, since it is not signed:

   ```sh
   xattr -dr com.apple.quarantine /Applications/Hydra.app
   ```

3. In this beta, start Hydra from Terminal, in the folder you want its files
   kept in. Opened from Finder, it has no folder of its own to keep them in.

   ```sh
   mkdir -p ~/Hydra
   cd ~/Hydra
   /Applications/Hydra.app/Contents/MacOS/hydra
   ```

The hub opens. Hydra has no menu bar icon on a Mac: with every window
closed it rests in the background, and starting it again the same way
opens its windows.

## Linux

Hydra for Linux runs on x86-64 with glibc 2.39 or newer: Ubuntu 24.04 and
later, Debian 13, Fedora 40 and later, or another distribution as recent.

1. Download `hydra-linux-x86_64.tar.gz`.
2. Make Hydra a folder, unpack it there, and start it from there:

   ```sh
   mkdir -p ~/Hydra
   cd ~/Hydra
   tar -xzf ~/Downloads/hydra-linux-x86_64.tar.gz
   ./hydra
   ```

Hydra needs ALSA for sound (`libasound.so.2`), speech-dispatcher for spoken
highlights (`libspeechd.so.2`) and udev for game controllers (`libudev.so.1`).
Most desktops have them; on Ubuntu or Debian, any missing are installed
with:

```sh
sudo apt install libasound2t64 libspeechd2
```

Kept passwords go into your desktop's keyring, GNOME Keyring or KDE Wallet.
Like on a Mac, Hydra has no tray icon: start it again to open its windows.

## Updating

Shut Hydra down first, from the hub's **Shut down** or the tray. Then
replace `hydra.exe`, the app, or `hydra` with the new release's. Your
`data` and `logs` folders stay as they are.
