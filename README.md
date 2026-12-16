# 🚀 GitLab MR Tracker

[![CI Quality Gate](https://github.com/julien-langlois/gitlab-tracker/actions/workflows/ci.yml/badge.svg)](https://github.com/julien-langlois/gitlab-tracker/actions)
[![Crates.io Version](https://img.shields.io/crates/v/gitlab-tracker)](https://crates.io/crates/gitlab-tracker)
[![Crates.io Total Downloads](https://img.shields.io/crates/d/gitlab-tracker)](https://crates.io/crates/gitlab-tracker)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![Built with Rust](https://img.shields.io/badge/Built_with-Rust_1.95+-orange.svg)](https://www.rust-lang.org/)

**GitLab MR Tracker** follows your team's GitLab merge requests across your environment branches (`main`, `staging`, `production`…): whether each MR reached each branch — by merge, cherry-pick, rebase or a partial copy — what holds the others back, and who has the next move. It runs as a desktop window, or in the terminal.

![The merge requests page: views and filters, each MR with its next step and its presence on every branch, the inspector](https://github.com/julien-langlois/gitlab-tracker/raw/HEAD/docs/assets/desktop/merge-requests.png)

<details>
<summary>A tour of the window, on the demo data (animated, 3 MB)</summary>

![The window's pages one after the other: merge requests, cockpit, tracker, statistics, settings, shortcuts, the board, the palette](https://github.com/julien-langlois/gitlab-tracker/raw/HEAD/assets/gui.gif)

</details>

## ✨ Key Features

* 🔍 **Branch presence** — on which branch each MR landed, even cherry-picked, rebased or partly copied.
* 👉 **Next step** — who has the ball on each MR, and what to do: review, fix the CI, answer threads, merge, deploy.
* 🗂️ **MR page** — why it can't merge, where it is, its place in the merge train (simulated on GitLab Free), its discussions, changes, commits, pipelines and timeline.
* ☀️ **Today** — your reviews, your MRs that need you, and your stand-up in one click.
* 🚀 **Promote & Environments** — what is ready to go to the next branch, the commands to bring it there, the deploy freezes, and a delivery note by ticket for the client.
* 📅 **Milestones** — will the release make its date? A forecast from your team's real pace, and a full-screen presentation for the sprint demo.
* 🌴 **Availability** — who is away in the next weeks, the reviews and the code only they know that wait on them, and the team's days left before the next dates, public holidays left out (per country and region, per person); absences added by hand, read from GitLab statuses or from a team calendar (ICS).
* 🔁 **Retro** — how a milestone went, in facts for the team's retrospective: scope and how it moved, delivery, review and merge times compared with the milestone before, what came back; Keep / Change / Try team notes, presented full screen (F5) and copied as Markdown.
* 🗺️ **Portfolio** — every project open in a tab side by side, the one that needs you first, and their next two weeks on one lane.
* 🏷️ **Releases** — what each release holds, read from git, what waits for the next one, its version and draft notes.
* 📈 **Delivery, CI, Team** — DORA measures, flaky jobs, CI budget and scheduled pipelines, review load, who reviews whom, and the folders only one person knows.
* 🧭 **Journal, Overlaps, Stacked MRs** — what happened, MRs about to conflict, chains of MRs out of step.
* ✍️ **Signed commits** *(optional)* — warns about unsigned commits, forgives GitLab rebases.
* 🔐 **Read-only and secure** — tokens in the OS keyring; a read-only fine-grained token is enough.
* 🧑‍💻 **Personas** — a rail with the pages of your role (developer, tech lead, release or engineering manager) and the start page you want; every page stays one `Ctrl+K` away.
* ⌨️ **Terminal UI** — the same dashboard from the keyboard, for terminals and SSH sessions.

![An MR page: why it can't merge, where it is on each branch, people, ticket and lifecycle](https://github.com/julien-langlois/gitlab-tracker/raw/HEAD/docs/assets/desktop/mr-page.png)

| Page | What it covers |
| :--- | :--- |
| [Desktop window](docs/desktop-window.md) | Every page of the window, with a screenshot. |
| [Terminal UI](docs/terminal.md) | The terminal dashboard: table, filters, inspector, cockpit, stats, shortcuts. |
| [Configuration](docs/configuration.md) | `projects.toml` annotated, first run, token storage, environment variables. |
| [GitLab token](docs/gitlab-token.md) | Which read-only token to create and why. |
| [How it works](docs/how-it-works.md) | Branch presence and its limits, tracked branches, the local state and its history, notifications, drafts in the review metrics. |
| [Command line](docs/cli.md) | `--project`, `checklist`, `tracker-statuses`. |
| [Signed commits](docs/signed-commits.md) | Checking that every commit of the open MRs is signed. |
| [Stability and upgrades](docs/stability.md) | What 1.x guarantees, upgrading from 0.x. |

## 🚀 Quick start

### Desktop window

From the [Releases](https://github.com/julien-langlois/gitlab-tracker/releases) page, every feature included:

| System | Install |
| :--- | :--- |
| Debian, Ubuntu | `.deb` (x86_64, ARM64) — `sudo apt install ./gitlab-tracker_*.deb` |
| Any Linux | `.AppImage` (x86_64, ARM64) — `chmod +x`, then double-click or run it |
| macOS | `.dmg` (Apple Silicon, Intel) — drag the app to Applications; not notarized yet, so the first launch [needs one confirmation](docs/desktop-window.md#install-and-run) |
| Windows | `.msi` — for your user, no administrator rights; Start menu entry, `gitlab-tracker` on `PATH`; SmartScreen: **More info → Run anyway** |

Or build it (Rust **1.95+**):

```bash
cargo install --locked gitlab-tracker   # add --features stats,redmine as needed

gitlab-tracker --demo gui     # try it on demo data, no GitLab needed
gitlab-tracker gui            # your projects
```

On first launch the window asks for the GitLab URL, the project and the token, checks them against GitLab, and keeps the token in the OS keyring (GNOME Keyring / KWallet, macOS Keychain, Windows Credential Manager) — never in a file. More projects open in tabs. Details: [docs/desktop-window.md](docs/desktop-window.md).

### Terminal UI (optional)

The same binary runs in the terminal — for SSH sessions and keyboard-only use:

```bash
gitlab-tracker --demo             # demo data
gitlab-tracker                    # prompts for the project and token on first launch
```

A terminal-only build, without the window's dependencies: `cargo install --locked gitlab-tracker --no-default-features --features notifications`. Keys and views: [docs/terminal.md](docs/terminal.md).

### Linux prerequisites

Building from source on Linux needs the D-Bus and OpenSSL headers, for the OS keyring and desktop notifications (macOS and Windows need nothing; the pre-built binaries need nothing to build):

| Distribution | Command |
| :--- | :--- |
| Debian / Ubuntu | `sudo apt install libdbus-1-dev libssl-dev pkg-config` |
| Fedora / RHEL | `sudo dnf install dbus-devel openssl-devel pkgconf` |
| Arch | `sudo pacman -S dbus openssl pkgconf` |

## 🔑 Which token to create

`gitlab-tracker` only reads. Create a [fine-grained personal access token](https://docs.gitlab.com/auth/tokens/fine_grained_access_tokens/) (GitLab 19.2+) limited to the projects you track, and give **Read** — nothing else — to:

* **Group and project** tab: Deployment, Freeze Period, Job, Merge Train, Pipeline Schedule, Pipeline, Label, Work Item, Event, Project, Release, Commit, Merge Request, Repository, Repository Tag.
* **User** tab *(optional)*: User — or set `gitlab_username` in `projects.toml` instead —, and Status, for the GitLab statuses on the Availability page.

Step-by-step creation, what each permission is used for, a script to check the token, replacing it and older GitLab versions: **[docs/gitlab-token.md](docs/gitlab-token.md)**.

## ⚙️ Configuration

Projects and their settings live in `projects.toml` (`~/.config/gitlab-tracker/` on Linux, `~/Library/Application Support/gitlab-tracker/` on macOS, `%APPDATA%\gitlab-tracker\` on Windows). The app writes it on first run, and most settings can be changed from its settings dashboard:

```toml
[[project]]
name             = "My Company — Backend"
gitlab_url       = "https://gitlab.my-company.com"
project_id       = "12345678"
active           = true
tracked_branches = ["develop", "staging", "production"]
gitlab_username  = "jdoe"          # enables the "me" views (Today, To review: me)
```

Every setting, the `.env` file, environment variables and which one wins: [docs/configuration.md](docs/configuration.md).

## 🧩 Optional features

| Feature | Default | What it adds |
| :--- | :--- | :--- |
| `gui` | off | The desktop window — source builds only for now |
| `notifications` | on | Desktop notifications (`--no-default-features` drops them) |
| `stats` | off | Local SQLite history: throughput, cycle time, forecasts — [`gitlab-tracker-stats`](gitlab-tracker-stats/README.md) |
| `redmine` | off | Linked Redmine tickets, their time, status transitions — [`gitlab-tracker-redmine`](gitlab-tracker-redmine/README.md) |

Contributors: [`ARCHITECTURE.md`](ARCHITECTURE.md).

## 📄 License

Distributed under the MIT License. See `LICENSE` for details. The licences of the
crates and fonts built into the binary come with every package, in
`THIRD-PARTY-LICENSES.html`.
