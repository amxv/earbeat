# Guide

How earbeat works, and how it is built, released and deployed. `<cli>` stands for `earbeat`.

- [How it works](#how-it-works)
- [Development](#development)
- [Releases](#releases)
- [Direct distribution](#direct-distribution)
- [Mac menu bar app](#mac-menu-bar-app)
- [Website](#website)
- [GitHub secrets](#github-secrets)

## How it works

| Part | Where | Job |
| --- | --- | --- |
| Core | `src/core/` | The AirPods protocol: bytes in, bytes and readings out. No I/O and no clock, so it can be tested without AirPods and reused on other systems |
| Links | `src/link/` | Bluetooth, one file per system |
| Monitor | `src/monitor.rs` | Decides when to connect, retry, wait or give up |
| Engine | `src/commands/engine.rs` | Runs the monitor inside the Mac app and shares the readings |
| Helper | `apps/menubar/Bridge/` | Objective-C, for the private Bluetooth calls on macOS |
| App | `apps/menubar/Sources/` | The Swift menu bar app. Interface only |

On macOS, the app starts `earbeat engine`, and the engine starts `earbeat-bridge`. They talk in lines of text over stdin and stdout. `earbeat live` and the other commands use the same messages over a socket in `~/Library/Application Support/earbeat`. On Linux, `earbeat live` runs the monitor itself.

### Why it is built this way

- **Processes instead of linking Rust into Swift.** Only the first Bluetooth channel a process opens is reliable, so each attempt needs a new helper process anyway. When the app quits or crashes, the engine sees its input end and still gives the AirPods session back.
- **One long session.** Every start and stop can interrupt music, so the app stays connected, and leaving `earbeat live` doesn't stop monitoring.
- **No hidden connecting.** macOS and iPhones share AirPods. Only something the user just did, such as **Start Monitoring** or `earbeat live`, connects them to this Mac. In the background Earbeat waits until they are connected.
- **Five failures, then rest.** After that it waits for the AirPods to reconnect or for the user, because each attempt can disturb audio.

### Staying light

Measured on an M-series MacBook Air, in a release build. Keep it at least this good.

| | CPU | Memory |
| --- | --- | --- |
| Monitoring off | none measurable | 23 MB |
| Live, menu closed | about 0.5% of one core | 26 MB |

- **Nothing polls.** The engine sleeps until a packet, a command or the monitor's next deadline. The helper reports AirPods that connect or disconnect.
- **The menu bar number changes at most every five seconds.** macOS redraws the item for every screen on each change, and that is nearly all the CPU Earbeat uses.
- **The menu draws itself with AppKit** and exists only while it is open. SwiftUI took 6 MB more.

### Talking to the AirPods

1. Open the control channel, L2CAP PSM `0x1001`, and send the handshake. If macOS holds the session, the AirPods drop it but refuse us with `0x85`.
2. Send a release, then the handshake again.
3. Ask for a report. The AirPods answer at once with their settings, including whether the heart rate sensor is on, and usually whether they are worn.
4. If the sensor is on, which is normal, go on. If not, wait six seconds before switching it on. Switching it on needlessly while music played knocked the AirPods off Bluetooth in 4 of 12 test rounds.
5. Unless both AirPods are out, start sensor 20 with one value a second. The first five seconds or so are far off and marked as such.
6. To stop, end the stream and release the session. The AirPods reconnect to macOS about 10 seconds later.

From a start to the first good value takes about 7 seconds, and the sensor's warm-up is 5 of them.

**The sensor gets stuck** when an AirPod comes out and goes back in during our session. The two swap roles, and heart rate stays silent even though every request is accepted. Asking again, switching the sensor or ear detection off and on, claiming ownership and sending macOS's feature mask all did nothing. The only thing that helps is a moment with macOS. So the monitor:

- hands the AirPods back once when both come out, because the sensor works if they go back in during that time;
- then holds a quiet session with the sensor off until they return, which needs no polling;
- hands them back again when both are in but silent, for 12 seconds, then 1 minute, then 5, because each handover can interrupt music.

macOS has private in-ear values on `IOBluetoothDevice`, but they are always zero for other apps.

This is undocumented, so an update of macOS or the AirPods can break it. `EARBEAT_DEBUG=1` prints every step.

**Known problem:** in about 1 of 5 test rounds with sound playing (4 of 20 on 26 December 2026), the AirPods dropped off Bluetooth about 10 seconds after a stop and came back 2 to 4 seconds later. That is the moment they normally reconnect to macOS by themselves; the system log shows them ending the whole link instead. It also happens when they have confirmed the release. Starting caused no drops.

## Development

### Commands

| Command | What it does |
| --- | --- |
| `just check-fast` | Checks format, compiles and lints; quick, for while you work |
| `just check` | Checks format, lints and runs the tests |
| `cargo test --locked <name>` | Runs one test |
| `just run <args>` | Builds and runs the tool |
| `just build`, `just build-release` | Build it for development or for release |
| `just docs-install`, `just docs-dev` | Set up the website, preview it locally |
| `just docs-check`, `just docs-test` | Check the website, check its deployment rules |
| `dist plan` | Lists what a release will build |

### Where things are

```text
src/main.rs                  Entry point: prints errors, sets the exit code
src/lib.rs                   Runs the right command
src/cli.rs                   The commands and options users see
src/commands/                What each command does
src/core/, src/link/         The AirPods protocol, and Bluetooth for each system
src/monitor.rs               When to connect, retry and stop
tests/                       Tests that run the finished tool
Cargo.toml                   Package name, version and lint rules
Cargo.lock                   Exact dependency versions
rust-toolchain.toml          Rust channel: latest stable
Justfile                     Commands for development, the website and releases
dist-workspace.toml          What releases build and how they're distributed
docs/                        The website and, for direct distribution, the installers
apps/menubar/                Mac menu bar app and its Bluetooth helper
.github/workflows/           Checks, releases and website deployment
.agents/skills/release/      Release checklist
```

### Adding a command

1. Describe the command and its options in `src/cli.rs`.
2. Put what it does in its own file in `src/commands/`.
3. Connect the two in `src/lib.rs`.
4. Add a test in `tests/`.

Put help text on the command itself, where `clap` shows it. The version comes from `Cargo.toml`, so there's nothing else to update.

Lints forbid unsafe code and reject leftover `dbg!`, `todo!` and `unimplemented!`. Projects follow the latest stable Rust, so a new Rust release can bring new warnings that fail CI. Fix the warnings instead of pinning an older version.

## Releases

Follow the [release checklist](.agents/skills/release/SKILL.md) to make one. This is what happens when you push the tag:

1. GitHub Actions builds the tool for every platform.
2. It creates the GitHub Release with the downloads and their checksums.
3. A separate workflow adds [the Mac download](#releasing-it).

| Platform | Built for |
| --- | --- |
| macOS | Apple silicon |
| Linux | ARM64 and x64 |

There is no Windows version: Windows gives programs no way to open this Bluetooth channel without a driver.

`cargo-dist` does this work. `dist-workspace.toml` says what to build, and `dist generate` turns it into `.github/workflows/release.yml`. Never edit that workflow by hand: change `dist-workspace.toml`, run `dist generate` and commit both. Releases also carry GitHub attestations, which prove where each download was built.

Intel Macs aren't supported. The installers say so and stop.

The repository has to be public for normal installs. A private one blocks the downloads for anyone who isn't signed in.

## Direct distribution

### Installing

The website serves the install script, `docs/public/install.sh`:

```bash
curl -fsSL https://earbeat.ashray.xyz/install.sh | sh
```

On Linux it runs the installer that `cargo-dist` adds to each GitHub Release, which checks the archive before it installs anything. Because `upgrade` uses the same script, the website has to be online for updates too.

### Updating

```bash
<cli> upgrade --check      # is there a new version?
<cli> upgrade              # install it
<cli> auto-update on       # check every day and install new versions
<cli> auto-update status
<cli> auto-update off
```

Automatic updates are **off until the user turns them on**. Then:

- The system runs the check, so the tool doesn't have to be open: launchd on macOS, a systemd user timer on Linux.
- It checks at most once every 24 hours, looks only at stable releases, and skips a version that's already installed.
- The setting survives restarts and failed checks. After a failed check, for example offline, the next one runs a day later.

Linux needs a working systemd user session for the daily check.

## Mac menu bar app

`apps/menubar/` holds the native Swift app. Its menu shows the heart rate and the last ten minutes, and has **Start** or **Stop Monitoring** and **Quit**. The **Configure** submenu has **Automatic Updates (Daily)**, **Launch at Login**, **Check for Updates** and **Open Documentation**. The update items run your tool's own commands, so the app and the command always share one setting.

### Where it installs

The app goes in `~/Applications` with your tool inside it, and `~/.local/bin/<cli>` links to that copy. The two are always the same version and update together. An app that was open is reopened after an update. Linux users get just the command.

Scripts can turn opening at login on or off too:

```bash
~/Applications/<App>.app/Contents/MacOS/<cli>-menubar --launch-at-login on    # or off, or status
```

### Signing

macOS remembers permissions, such as Bluetooth access, by the app's signature. Without a certificate, the signature changes with every build, and macOS can ask for every permission again after an update. So each project has one certificate that never changes. `just signing-provision` creates it before the first release:

- **The public certificate** is in `apps/menubar/signing/release.pem`, and `install.sh` accepts only apps signed with it. Both files are committed, and the website has to serve the new `install.sh` before the first release.
- **The private key** is the `MACOS_SIGNING_KEY_BASE64` GitHub Actions secret. A copy is in the login Keychain of the Mac that created it, as `<owner>/<repo> release signing key`. It's never printed or committed.

**Never lose or replace this key.** Installed apps would refuse your updates, and users would have to allow every permission again.

To try the app locally, run `just menubar-build`. Those builds aren't signed with the certificate, so don't share them.

### Releasing it

The release tag also starts `release-macos.yml`. It adds `<cli>_darwin_arm64.tar.gz` and its `.sha256` checksum. It runs on its own, so Linux never waits for a Mac. Until the Mac download is out, Mac users stay on the version they have.

GitHub sometimes has no Mac available. Then publish the same tag from your own Mac:

```bash
just release-mac 0.2.0
```

It uses the same script and the key from your Keychain, stops the waiting GitHub run, and never replaces a download that's already published.

### Apple's warnings

The certificate is your own, not Apple's, so the app is **not notarized**. Files downloaded by `curl` and unpacked by `tar` don't get the mark that triggers macOS's usual warning, so installing with the command normally works without one. An app downloaded in a browser may still be blocked. Never turn off macOS's protection or remove that mark to get around it.

## Website

An [Astro](https://astro.build) site built with [ZueDocs](https://www.npmjs.com/package/zuedocs). Everything it needs is in `docs/`, separate from the tool, with its own dependencies.

| File | What it's for |
| --- | --- |
| `docs/src/content/docs/*.md` | The docs pages |
| `docs/src/pages/index.astro` | The landing page |
| `docs/src/pages/docs/index.astro` | The docs overview |
| `docs/src/data/docs.ts` | Name, description, install command, links, navigation, categories and colors |
| `docs/public/` | Files served as they are, such as the installers |
| `docs/vercel.json` | Deployment settings |

Each docs page needs a `category` that's listed in `docs/src/data/docs.ts`. `just docs-check` is enough before you commit. You don't need a production build on your computer.

### Deployments

`.github/workflows/docs.yml` runs only when something in `docs/` changes:

- **On a pull request** it checks the site and doesn't deploy.
- **On `main`** it checks the site, builds it in GitHub Actions and sends the finished files to Vercel.
- You can also start it by hand from the Actions tab to deploy again.

Changes to Rust code, release files or the Mac app never create a Vercel deployment, so they don't use up your Vercel quota.

### Settings to leave alone

| Setting | Why |
| --- | --- |
| Vercel stays connected to GitHub, with Root Directory `docs` | The deployment relies on it. New Vercel projects start with the repository root instead |
| `git.deploymentEnabled: false` in `docs/vercel.json` | Otherwise Vercel also deploys on every push |
| No `ignoreCommand` in `docs/vercel.json` | It cancels a deployment after creating it, and that still counts toward your quota |
| The workflow builds in `docs/` but deploys from the repository root | Vercel adds `docs` itself, so deploying from there would look for `docs/docs` |
| It sends finished files with `vercel deploy --prebuilt` | The project's limited token may not be allowed to read the settings a normal deployment needs |

`just docs-test` checks these rules. `docs/scripts/should-build.mjs` is only a helper for that test. Don't set it as Vercel's Ignored Build Step.

If Vercel asks for build settings, use the framework `astro`, the install command `bun install --frozen-lockfile`, the build command `bun run build` and the output folder `dist`.

### Your own domain

```bash
vercel domains add <subdomain.example.com> <project> --scope <team>
vercel domains verify <subdomain.example.com> --project <project> --scope <team> --json
```

Create the exact DNS record listed under `recommended.records`, then verify again. On Cloudflare, turn proxying off for it. `vercel domains inspect` can describe the parent domain instead, so don't take the record from there.

### The deployment token

`just vercel-provision` uses your Vercel login to create a token that works only for this project. It saves the token as a GitHub secret and the two Vercel IDs as GitHub variables. The token is never printed or committed.

- **Running it again** keeps the existing token. `node scripts/provision-vercel.mjs --rotate` replaces it.
- **After `just bootstrap-clean`** that script is gone. To replace the token then, create one for the project in your Vercel account settings and save it with `gh secret set VERCEL_TOKEN`.
- **Revoke the old token** in Vercel after you replace it. Changing the GitHub secret doesn't do that.
- **If your Vercel login isn't allowed to create tokens,** save a classic full-account token in your Mac's Keychain as `vercel bootstrap token`, or pass it as `VERCEL_BOOTSTRAP_TOKEN`. The script uses it only to create the project's token. It never goes to GitHub.
- **If the token or IDs are missing,** the workflow fails and tells you what to run.

## GitHub secrets

| Name | Kind | Needed for | Created by |
| --- | --- | --- | --- |
| `VERCEL_TOKEN` | Secret | The website | `just vercel-provision` |
| `VERCEL_ORG_ID`, `VERCEL_PROJECT_ID` | Variables | The website | `just vercel-provision` |
| `MACOS_SIGNING_KEY_BASE64` | Secret | The Mac menu bar app | `just signing-provision` |
