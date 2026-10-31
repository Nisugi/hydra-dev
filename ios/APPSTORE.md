# HydraFE on the App Store

What the App Store version page asks for beyond TestFlight, ready to paste.
The review information (demo account, review notes), the privacy policy
address and the export-compliance answer are the same as in `TESTFLIGHT.md`.

Apple's limits and screenshot sizes change; the page in App Store
Connect is the last word on each.

## Version page (Distribution → iOS App → version)

**Name** (30 characters): `HydraFE`

**Subtitle** (30): `GemStone IV on your phone`

**Promotional text** (170, editable without a new review):

> Play GemStone IV on the phone itself, or attach to Hydra at home and play
> every character it runs from the couch. Hotbars, a touch command wheel,
> push banners.

**Keywords** (100, comma-separated, no spaces after commas):

```
gemstone,gs4,simutronics,mud,text game,rpg,client,frontend,wrayth,lich,roleplay,multiplayer
```

Do not name Simutronics' products as if they were this app's. "gemstone"
and "simutronics" are accurate keywords for a client of their game; the
description says plainly that HydraFE is not theirs.

**Description** (4000):

> HydraFE is a player-made client for GemStone IV, the long-running text
> role-playing game from Simutronics. It is not made by or affiliated with
> Simutronics. You need your own GemStone IV account.
>
> TWO WAYS TO PLAY
>
> • Play on this phone. Log in with your account on the phone itself and
>   play: the story, your vitals and hands, the room, the compass and the
>   command line, laid out for a phone or tablet. Your password stays in the
>   iPhone's Keychain, and only if you ask.
>
> • Attach to Hydra at home. Hydra is a program for your computer that runs
>   every one of your characters at once. HydraFE finds it on your home
>   network, pairs once by scanning a code, and plays any of those
>   characters from the couch, with the same screens.
>
> MADE FOR A SMALL SCREEN
>
> • Hotbars of your own commands, and a touch command wheel
> • Highlights and colours for the lines you care about
> • The room, the compass and your injuries drawn as you play
> • A keyboard that stays out of the way, and a game that picks up where it
>   was when you come back to the app
> • Push banners: when a trigger on your computer fires, the banner reaches
>   your phone, and a tap opens that character. The alert is sealed on your
>   computer and opened only on your phone.
>
> PRIVATE
>
> HydraFE has no account of its own, no analytics, no advertising and no
> tracking. Your account name and password go to Simutronics' login service
> and nowhere else. The privacy policy is linked below.
>
> HydraFE is free. GemStone IV is a game run by Simutronics, with its own
> account and subscription terms.

**What's New** (this version; change per release):

> The first App Store release of HydraFE.

**Support URL**: `https://nisugi.github.io/hydra/`

**Marketing URL**: none needed.

**Privacy Policy URL**: `https://nisugi.github.io/hydra/privacy.html`

**Copyright**: `2026 Nisugi`

**Category**: Primary *Games* → subcategory *Role Playing*; or *Utilities*.
*Games* matches what it is, but an app that only runs another publisher's
game is easier to defend under *Utilities*; pick the one you would rather
explain to a reviewer.

**Pricing**: Free, every region (or the regions Simutronics serves).

## Age rating

Apple's questionnaire changes; these are the answers that fit, for the
questions as asked at the time of writing:

| Question | Answer |
|---|---|
| Violence, fantasy or cartoon | Yes: text descriptions of fantasy combat, frequent |
| Realistic violence, blood, gore | None |
| Sexual or suggestive content | None |
| Profanity or crude humour | Infrequent (other players' speech) |
| Alcohol, tobacco, drugs | Infrequent mentions in the game's world |
| Simulated gambling, contests | None |
| Horror or fear themes | Infrequent |
| Messaging and chat | Yes: the game has player-to-player speech |
| User-generated content | Yes: the same speech, from other players |
| Unrestricted web access | No: the app loads only Hydra's own page |
| Medical or wellness | None |

Expect a rating of 12+ or 13+; Apple computes it from the answers.

## App Privacy ("nutrition label")

Same as `PRIVACY.md`: **Data Not Collected**. Push is processed only as it
passes through the relay and nothing of it is stored, which Apple counts as
not collected. If Apple's form asks about the device token in particular,
the relay only forwards it.

## Screenshots

Needed: the largest iPhone size (6.9", 1320 × 2868 or 1290 × 2796) and,
because the app runs on iPad, the largest iPad size (13", 2064 × 2752).
Smaller sizes are scaled from these. Up to ten per size; four to six are
plenty.

Take them on the phone in **Play on this phone**, with the demo character
(never a real one: the story shows names). No Simutronics logos, and no
mention of other apps.

1. **The story, in play**: a room description and a few lines of combat.
2. **The hub**: the characters listed to log in, or attached to a computer.
3. **Hotbars**: a hotbar of commands open over the story.
4. **The command wheel** in use.
5. **Highlights**: a coloured line or two, from a trigger.
6. **A push banner** on the lock screen (take it from a TestFlight build;
   a screenshot of a notification works).
7. **Landscape**: the story and the room side by side.

The iPad set is the same scenes taken on an iPad or the iPad simulator
(the simulator gets no pushes, so skip 6 there).

## Before pressing submit

- Raise `CURRENT_PROJECT_VERSION` for the upload (and `MARKETING_VERSION`
  for a new version) in `project.yml`.
- The build selected on the version page is the one that passed TestFlight.
- Review notes and the demo account are filled in (App Review reads the
  same fields as Beta App Review, filled in again for the version).
- **Release**: choose *Manually release* so approval does not publish it
  before you are ready.
- Nothing in the app shows a way to buy a subscription: an account is made
  and paid for on play.net, outside the app.
