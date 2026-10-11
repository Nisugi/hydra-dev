# HydraFE on external TestFlight

What App Store Connect asks for before people outside the team can test
HydraFE, ready to paste. Internal testing (the team's own Apple IDs) needs
none of it; external testers, and the public link, need Apple's Beta App
Review once per version.

## Before the first external build

1. **A privacy policy at a public address.** The text is `PRIVACY.md`, with
   a contact email to fill in. Hydra's repository is private, so it needs a
   public home of its own: a public gist, or a page beside another of your
   published sites. Put the address in Test Information below.
2. **A demo account for Apple's reviewer.** A free-to-play GemStone IV
   account with one character on Prime, its password not used anywhere
   else. Apple logs in with it on the phone ("Play on this phone"), since a
   reviewer has no computer running Hydra.
3. **A build that has run on a phone**: Play on this phone logs the demo
   character in, and the page plays.

## App Store Connect: TestFlight → Test Information

**Beta App Description**

> HydraFE plays GemStone IV, Simutronics' text game, on your iPhone and
> iPad. Play on the phone itself, or attach to Hydra running on your
> computer at home and play every character it runs from the couch: the
> story, your vitals and hands, the room, the compass, hotbars and a touch
> command wheel, laid out for a phone.

**Feedback Email**: your address.

**Privacy Policy URL**: where `PRIVACY.md` is published.

**Marketing URL**: none needed.

**Beta App Review Information**

- Contact: your name, email and phone.
- Sign-in required: yes. User name and password: the demo account's.
- Review notes:

> HydraFE is a client for GemStone IV, a text game run by Simutronics
> (play.net). It is player-made and not affiliated with Simutronics.
>
> To review it on its own, with no computer: open the app, tap **Play on
> this phone**, then under **Log in** enter the demo account and password
> above, keep GemStone IV as the game, and tap **List characters**. Tap
> **Log in** beside the character listed. The character's story, vitals and
> command line appear; type a command such as `look` or `inventory` and
> press return. **Connections** at the top of the hub returns to the app's list.
>
> The app's other mode attaches to Hydra, a program the player runs on
> their own computer: computers running it on the same Wi-Fi are listed
> under "On this network", and are paired once by scanning a code Hydra
> shows on the computer's screen. That needs the player's own computer, so
> it cannot be shown here; the phone mode above is the same game and the
> same screens.
>
> Local network access is asked for to find Hydra on the player's
> computers; the camera only to scan that pairing code. The app collects
> nothing. The password is kept in the Keychain only when the player asks,
> and is sent only to Simutronics' login service.

**Export compliance**: answered already by the app (`ITSAppUsesNonExemptEncryption`
false): it uses only the system's own encryption, for the game's secure
login.

## Each build

**What to Test** (the build's notes for testers; change it per build):

> Play on this phone: log in, play a while, lock the phone for a few
> minutes and come back; does the story pick up where it was? On a
> computer running Hydra with its web page on: does the computer appear
> under "On this network", does its code pair, and does the page play?
> Tell us when the keyboard covers anything, or when the page loses its
> place.

## The external group and the public link

1. TestFlight → External Testing → **+** to make a group (for example
   "Players").
2. Add the build to the group. The first build of a version goes to Beta
   App Review; it usually takes a day.
3. Once approved, the group's **Public Link** can be turned on, with a cap
   on testers if you want one. Anyone with the link installs TestFlight and
   then HydraFE.
4. Later builds of the same version usually need no new review; a new
   version (`MARKETING_VERSION`) does.
