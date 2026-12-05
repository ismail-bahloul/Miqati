# Privacy Policy

Miqati is a local, offline-first desktop application. There is no account, no
telemetry, no analytics, no advertising and no tracking. The developer collects
no data about you.

## What is stored on your device

Your settings (city, coordinates, calculation method, language, time format,
reminders, window position) are saved **locally only**, in a plain JSON file:

- Windows: `%APPDATA%\Miqati\config.json`
- Linux: `~/.config/Miqati/config.json`

A backup copy (`config.bak.json`) is kept next to it. Nothing in this file
leaves your machine, except as described below.

A small diagnostic log (`%LOCALAPPDATA%\Miqati\miqati.log` on Windows,
`~/.local/share/Miqati/miqati.log` on Linux; rotated at 256 KB) records
technical errors such as a failed location lookup or a crash, so a problem can
be diagnosed from a bug report. It never leaves your machine on its own.

## Network access

Prayer times are computed locally, and the application never sends any data
about you. Two requests can leave your machine, and both are disabled by
**Offline mode** in the settings, after which the application makes no network
request at all:

- **Optional location lookup.** On first run, and when you press the magnifier
  in the settings, it asks a geolocation service to turn your IP address into a
  city, coordinates, timezone and country, so the app can guess your location.
  The lookup goes over **HTTPS**. Three services are tried in order —
  [`api.ip.sb`](https://ip.sb/api/), [`ipwho.is`](https://ipwho.is/) and
  [`ipinfo.io`](https://ipinfo.io/) — so an outage or a rate limit does not
  break first-run setup. In each case only your **IP address** is sent, to
  whichever service answers first, and that service's own privacy policy
  applies. Once a location is set the lookup is not repeated automatically,
  and no request is made at all in Offline mode.
- **Update check.** Once per launch, the app asks GitHub's public releases API
  (`api.github.com`) whether a newer version has been published. It only *reads*
  public release information — no data about you is sent. This happens over
  **HTTPS**, and the result is only used to show a discreet notice: nothing is
  ever downloaded or installed without you clicking it.

No data is sent to the developer or to any server operated by this project.

## Notifications

Reminders are generated and delivered locally by Windows. No content leaves your
device.

## Children

This application is not directed at children and collects no personal data.

## Changes

Any change to this policy is committed to this repository, and therefore
reflected in its history.

## Contact

Questions or concerns: open an issue at
<https://github.com/ismail-bahloul/Miqati/issues>.
