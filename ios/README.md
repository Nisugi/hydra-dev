# HydraFE for iOS

HydraFE shows the web page of Hydra running on a computer on the home
network, or runs Hydra on the phone itself. Its connections are the
computers it hears on the network (each announces itself as `_hydra._tcp`
while its page is served) and those it has saved; it pairs with one once by
scanning the code its hub shows, and keeps each pairing in the Keychain. **Play on this phone**
starts Hydra inside the app (`crates/hydra-ios`, linked as
`libhydra_ios.a`): its page is served to the phone alone, on `127.0.0.1`,
where a character is logged in with its account and password. No Lich runs
on the phone.

Names: **HydraFE** on the App Store and in TestFlight, **Hydra** under the
icon, bundle ID `dev.hydrafe`, on team `37YA6ZBNY2`.

## What the app and the page agree on

- The app loads `http://<address>:<port>/#app=1&pairing=<code>`. The page
  takes the pairing and the mark out of the address, and keeps the mark for
  the visit.
- The page's hub then shows **Connections**, a link to `hydra://hydras`;
  the app catches it and shows its list again.
- Not paired, or refused, the page says to scan the hub's code from
  Connections.
- The phone's own buttons, wheel and page layout are the app's files, in
  Application Support/phone (`PhoneFiles.swift`): handed to every page as
  `window.hydraPhone` when it starts, and written as the page posts a save
  to the `hydra` message handler. So the same buttons serve attached to a
  computer and on the phone's own Hydra.
- The page follows the visible part of the screen (`--vvh`) for the
  keyboard; the app keeps the web view from scrolling under it.
- Shown again after a while away, the page connects again at once.
- A page on the device Hydra runs on (the app's own Hydra) offers **Log
  in**: an account's characters listed, and one logged in with a tap, its
  password kept in the Keychain when asked. A page on another device never
  logs in: a password would cross the home network in the clear.
- **Push to phone** (`Push.swift`, `shared/PushSeal.swift`, `notify/`): the
  app asks to show notifications once a connection is opened, and hands
  each page Apple's device token and the phone's sealing key as
  `window.hydraPush`. The page pairs them with its desktop
  (`push_pair`) each time it connects, and posts the desktop's id back to
  the `hydraPush` handler. The app keeps each id's address. A trigger's
  push comes sealed; the notification extension (`HydraNotify`) opens it
  with the key, from the Keychain group the two share, and shows the
  character and the words. A tap opens that desktop's page with
  `open=GAME:Name`, and the page attaches that character once the hub
  lists it.

## Hydra on the phone

`include/hydra.h` (in `crates/hydra-ios`) has the calls; `HydraCore.swift`
makes them:

- `hydra_start(folder)`: Hydra started once, keeping its data and logs in
  Application Support/hydra; it answers the page's address once served.
- `hydra_asleep()`, `hydra_awake()`: as the app leaves the screen and
  comes back. On waking Hydra dials its page and listens again if nothing
  answers; the text it catches up on is shown but fires no trigger send,
  sound or rumble for three seconds; and it logs how long the app was away,
  each character's connection, and how many lines each caught up on.
- Hydra's messages go to Xcode's console while it runs the app, and to
  `hydra.log` in Hydra's folder (the one before kept as `hydra.log.1`). Not
  to the system log: under a debugger it copies what it is given back to
  standard error, which is where Hydra's lines come from.
- `hydra_status()`, `hydra_stop()`, `hydra_string_free(s)`.

## Building on the Mac

Needs Xcode 26 (App Store Connect takes only builds made with the iOS 26
SDK), XcodeGen, and Rust with the iOS targets. Hydra's library is built
first, from the repository's top, then the app:

```sh
brew install xcodegen
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
cargo build --release -p hydra-ios --target aarch64-apple-ios       # a phone
cargo build --release -p hydra-ios --target aarch64-apple-ios-sim   # the simulator
cd ios
xcodegen generate
open HydraFE.xcodeproj
```

The library is a static archive, so no Apple linker makes it: it can be
built on Windows as well (the same `cargo build` lines) and copied to
`target/aarch64-apple-ios/release/libhydra_ios.a` on the Mac. Built again
after any change to Hydra's Rust or its page.

Pick the iPhone as the destination and Run. Signing is automatic on the
team; the first build registers the notification extension
(`dev.hydrafe.notify`) and turns on push for both. After a change to
`project.yml`, run `xcodegen generate` again: the `.xcodeproj`, the
`Info.plist`s and the `.entitlements` are written from it and never edited
by hand.

Push to phone needs the simulator's exception in mind: the simulator gets
no pushes from Apple; try it on the iPhone. A build run from Xcode is
Apple's sandbox, and says so as it pairs; `.push test` in Hydra sends one.

To try it: on the computer, Hydra's page must be served (the hub's Web page
setting, or a team started in web mode). The phone on the same Wi-Fi asks
once whether Hydra may look on the local network; allow it. Windows asks
once whether Hydra may be reached on private networks; allow that too.

## Debugging

The page in the app: Safari on the Mac, Develop menu, the iPhone, the
Hydra page (a Debug build only).

## TestFlight

Once, in App Store Connect: a new app named HydraFE with bundle ID
`dev.hydrafe` (the App ID is registered by Xcode's automatic signing the
first time it archives for the team, or by hand in the developer portal).

Each build:

1. Raise `CURRENT_PROJECT_VERSION` in `project.yml` (App Store Connect
   refuses a build number it has seen), and `MARKETING_VERSION` for a new
   version; then `xcodegen generate`.
2. In Xcode: Any iOS Device as the destination, Product → Archive, then
   Distribute App → App Store Connect → Upload.
3. After Apple's processing, add the build to the internal testers' group
   in TestFlight.

From the command line instead, the archive is sent with
`ExportOptions.plist`:

```sh
xcodebuild -project HydraFE.xcodeproj -scheme HydraFE -configuration Release \
  -destination 'generic/platform=iOS' -archivePath build/HydraFE.xcarchive \
  -allowProvisioningUpdates archive
xcodebuild -exportArchive -archivePath build/HydraFE.xcarchive \
  -exportOptionsPlist ExportOptions.plist -allowProvisioningUpdates
```

The first upload may bring an ITMS-91053 mail naming a privacy category;
add what it names to `app/PrivacyInfo.xcprivacy`.
