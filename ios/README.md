# HydraFE for iOS

HydraFE shows the web page of a Hydra running on a computer on the home
network. It lists the Hydras it hears on the network (each announces itself
as `_hydra._tcp` while its page is served) and those it has saved, pairs
with one once by scanning the code its hub shows, and keeps each pairing in
the Keychain. No Hydra runs on the phone yet: the app is SwiftUI around a
web view, with no Rust in it.

Names: **HydraFE** on the App Store and in TestFlight, **Hydra** under the
icon, bundle ID `dev.hydrafe`, on team `37YA6ZBNY2`.

## What the app and the page agree on

- The app loads `http://<address>:<port>/#app=1&pairing=<code>`. The page
  takes the pairing and the mark out of the address, and keeps the mark for
  the visit.
- The page's hub then shows **Hydras**, a link to `hydra://hydras`; the app
  catches it and shows its list again.
- Not paired, or refused, the page says to scan the Hydra's code from
  Hydras.
- The page follows the visible part of the screen (`--vvh`) for the
  keyboard; the app keeps the web view from scrolling under it.
- Shown again after a while away, the page connects again at once.

## Building on the Mac

Needs Xcode 26 (App Store Connect takes only builds made with the iOS 26
SDK) and XcodeGen:

```sh
brew install xcodegen
cd ios
xcodegen generate
open HydraFE.xcodeproj
```

Pick the iPhone as the destination and Run. Signing is automatic on the
team. After a change to `project.yml`, run `xcodegen generate` again: the
`.xcodeproj` and `app/Info.plist` are written from it and never edited by
hand.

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
