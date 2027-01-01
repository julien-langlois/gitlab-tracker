# Desktop window

`gitlab-tracker gui` opens the dashboard in a native window. It runs the same
state, actions and refresh cycle as the [terminal UI](terminal.md) and reads the
same `projects.toml`, state files and keyring, so both can be used on the same
projects.

- [Install and run](#install-and-run)
- [Projects in tabs](#projects-in-tabs)
- [Your rail: personas and the start page](#your-rail-personas-and-the-start-page)
- [How merge requests come in](#how-merge-requests-come-in)
- [Merge requests](#merge-requests)
- [MR page](#mr-page)
- [Today](#today)
- [Cockpit](#cockpit)
- [Promote](#promote)
- [Environments](#environments)
- [Milestones](#milestones)
- [Delivery](#delivery)
- [Releases](#releases)
- [CI / Pipelines](#ci--pipelines)
- [Team](#team)
- [Journal](#journal)
- [Overlaps](#overlaps)
- [Stacked MRs](#stacked-mrs)
- [Tracker](#tracker)
- [Stats](#stats)
- [Settings and columns](#settings-and-columns)
- [Dock icon and launcher (Linux)](#dock-icon-and-launcher-linux)

## Install and run

The [releases](https://github.com/julien-langlois/gitlab-tracker/releases)
install it the way each system does: a `.deb` or an AppImage on Linux, a `.dmg`
on macOS, an `.msi` on Windows. Each one adds the window to the applications
menu, with its icon. Opened from there — or by a double-click — it shows the
window; typed in a terminal, `gitlab-tracker` is the terminal UI and
`gitlab-tracker gui` the window.

The macOS app is not notarized yet (no Apple Developer ID), so macOS refuses
the first launch. Allow it once:

- **macOS 15 (Sequoia) and later:** open the app, close the warning, then go to
  **System Settings → Privacy & Security** and click **Open Anyway** next to
  "GitLab Tracker" (it asks for your password), and open the app again;
- **macOS 14 and earlier:** right click the app → **Open**, then **Open** in the
  dialog;
- **either, from a terminal:**
  `xattr -d com.apple.quarantine "/Applications/GitLab Tracker.app"`.

The Windows `.msi` installs for your user, without administrator rights, in
`%LOCALAPPDATA%\Programs\GitLab Tracker`. To install for every user of the
machine instead, run from an administrator's shell
`msiexec /i gitlab-tracker-<version>.msi ALLUSERS=1`. A version up to 0.6 was
installed for every user: uninstall it first (Settings → Apps), or upgrade it with
`ALLUSERS=1`, or both stay installed.

Windows SmartScreen may warn about an unknown publisher: **More info → Run
anyway**. Both warnings come back with each new version until the builds are
signed.

The window is in the default build of the crate (feature `gui`). Building it needs:

- Rust **1.95+** (required by the [`bevel`](https://crates.io/crates/bevel-widgets)
  UI crates);
- on Linux, the usual windowing libraries (Wayland and/or X11, OpenGL) — present
  on any desktop install.

```bash
cargo install --locked gitlab-tracker   # add --features stats,redmine as needed

gitlab-tracker gui            # the active project
gitlab-tracker --demo gui     # demo data, read-only
```

`--locked` builds with the dependency versions the release was tested with.

On Linux the window draws its own title bar and buttons, laid out as the desktop
sets them (`GITLAB_TRACKER_TITLEBAR=system` keeps the desktop's frame). The
window never prompts in the terminal: with no project configured it opens a
setup window, and a project whose token is not in the OS keyring (or
`GITLAB_TOKEN` / `REDMINE_TOKEN`) asks for it in the window, then saves it to
the keyring. Which token to create: [GitLab token](gitlab-token.md).

## Projects in tabs

Each project opens in its own title-bar tab and keeps refreshing while hidden
(notifications, state saves and automatic tracker transitions go on); a dot on a
hidden tab says something changed, red when a fetch failed.

`+` (or `W`) lists the projects of `projects.toml` and offers **New project…**:
GitLab URL, project (id or path), optional name and branches, the token and,
with Redmine, the tracker's URL and API key. A token already saved for the same
instance needs not be typed again. Everything is checked against GitLab and
Redmine before it is saved; an empty name or branch list takes GitLab's name and
default branch, and your username is read from the token. The open tabs come
back at the next launch.

Keys: `Ctrl+Tab` / `Ctrl+Shift+Tab`, `Ctrl+1…9`, `Ctrl+W` (or a middle click)
closes a tab.

### Edit or remove a project

In that list, the row under the pointer (or the keyboard) shows **Edit** and
**Remove**; `Ctrl+K` has *Edit this project…* and *Remove this project…* for the
one shown.

- **Edit** opens the project form with what is saved: the name, the tracked
  branches and the ticket tracker change, checked against GitLab (and the
  tracker) before they are saved, and the tab reloads with them. The instance
  and the project stay: the local history belongs to them; another project is
  added as a new one. Its other settings (Settings, `projects.toml`) are kept.
- **Remove** asks first. Its tab closes, it leaves `projects.toml`, and
  **everything this computer kept of it is deleted for good**: its tracked MRs,
  flags and notes and their history in `tracker.db`, its statistics in
  `stats.db`, and the JSON files of older versions. The databases are compacted
  afterwards, so the rows do not linger in the file. Adding it again starts from
  nothing. The GitLab token and the tracker's key stay in the keyring while
  another project uses them; for the last one, a box (off by default) deletes
  them too. A [team calendar](#availability) link, the project's own, is
  deleted with it. The project shown can only go once another tab is open to
  take its place.

![A project's Edit and Remove in the project list](assets/desktop/projects-edit-remove.png)

![Removing a project: what is deleted, and the keys](assets/desktop/project-remove.png)

### A token that stops working

When GitLab answers `401` (the token expired or was revoked), a banner over the
table says so with **Replace the token**: the timed refreshes and the sentinel
pause meanwhile (no point asking again with the same token), and what is shown
is from the last refresh. The form takes the new token (with a link to GitLab's
page that creates one, named and scoped `read_api`), checks it against GitLab,
then replaces the saved one in the keyring: every tab on that instance uses it at
once and refreshes. A ticket tracker refusing its API key gets the same banner,
**Replace the API key**; the tickets keep the copies read before until then, and
the tabs using that tracker reload with the new key. A manual refresh (`R`)
still tries the saved token, for one fixed outside the window (environment,
keyring).

![GitLab and the ticket tracker refusing their keys](assets/desktop/token-refused.png)

At the right of the title bar, two countdowns: the **Sentinel** (a ring: the
light check of what changed, every 2 minutes, see [sentinel](how-it-works.md#sentinel))
and the **next refresh** (a dot: the full read, green, amber under a minute, red
under 30 s). The ring turns into a spinner while a check runs. Each countdown
keeps a fixed width, so the line does not move as the seconds tick. Both
intervals are in **Settings › Sync**; a sentinel at `0` hides its countdown.

![Title bar countdowns](assets/desktop/sentinel-countdowns.png)

## Your rail: personas and the start page

The left rail shows the pages of your role, its **persona**; every other page
stays one `Ctrl+K` away. At the first launch, once the project is added, the
window asks *Who are you?*, then lists the pages that persona gives, group by
group: a click on one adds it to the rail or takes it out (the start page
stays).

| Persona | Pages in the rail | Opens on |
| :--- | :--- | :--- |
| Developer | Today, MRs, Journal, CI, Overlaps, Stacks | Today |
| Tech lead | Today, MRs, Cockpit, Stats, Team, Availability, Retro, Journal, CI, Overlaps, Delivery, Stacks | Today |
| Release manager | Today, MRs, Cockpit, Promote, Stats, Journal, Envs, CI, Plan, Delivery, Releases, Availability, Portfolio | Cockpit |
| Engineering manager | Today, MRs, Cockpit, Stats, Team, Journal, Plan, Delivery, Availability, Retro, Portfolio | Portfolio (Cockpit with a single project open) |
| Everything | every page | MRs |

![First launch: a card per persona, its pages group by group, a click adds or removes one](assets/desktop/persona-first-run.png)

**Groups.** The rail lists its pages in groups, a band between them: the
pages for everyone (Today, MRs, Tracker), then those of each role — *Developer*
(Journal, CI, Overlaps, Stacks), *Tech lead* (Team, Availability, Stats, Retro),
*Release manager* (Promote, Envs, Plan, Releases, Delivery), *Engineering
manager* (Portfolio, Cockpit). A page sits in the group of the role it serves
first; another persona that shows it shows it in the same place. The expanded
rail writes the role's name on its band; on the collapsed rail, hovering a band
names the role.

**Page names.** By default the rail shows the icons alone, each one named in its
tooltip (and for screen readers). *Show page names in the rail* puts a caption
under each icon while the window is tall enough; a shorter window drops the captions, then packs the icons tighter,
then lets the pages scroll between the home button and the settings, a fade
showing where more of them hide.

**Expanded rail.** The button at the bottom of the rail (or `Ctrl+B`)
widens it: each page's name beside its icon, each role's full name on its band,
and the marks at the end of the rows. The rail takes 132 points more from the
page, and keeps all its pages with their names on a window too short for the
narrow rail's captions. The same button, *Collapse*, brings back the narrow
rail of icons, the default; the choice is kept with the window's preferences.
*Show page names in the rail* only acts on the collapsed rail.

![The expanded rail: each page named beside its icon, each role on its band](assets/desktop/rail-expanded.png)

A persona only picks the rail's pages and the start page: the data, filters and
notifications are the same for everyone. The **Tracker** page shows whenever a
ticket tracker is linked, whatever the persona. Without a persona (a window set
up before personas), the rail shows every page and each tab opens where it was
left, as before.

**Settings › Pages** changes the persona, and shows or hides each page on top of
it, the switches grouped as in the rail: the persona then reads *Tech lead
(customised)*, with what changed and a way back to the persona's pages. The
start page's switch is greyed: it stays in the rail while it is the start page.
Two switches above them: *Show page names in the rail* (off by default; the
collapsed rail only) and
*Group the rail by role* (on; off, a single band under the pages for everyone).

![Settings › Pages: the persona, the rail's options, a switch per page grouped by role](assets/desktop/settings-pages.png)

**Settings › Startup** sets the page the window, and a project opened in a new
tab, opens on: the persona's, always the same page (among those of the rail), or
*where I left off*, each project's tab on the page it showed when the window
closed (the persona's page if that one has been hidden since).

![Settings › Startup: the persona's page, always one page, or where you left off](assets/desktop/settings-startup.png)

Both settings are yours, for every project, kept with the window's other
preferences.

**Marks on the rail.** Only **Today** carries a number: what waits for you, in
every tab. The other pages watch the project and show at most a grey dot, only
while what they flag is news (blocked MRs, reviews past the reminder delay, a
late milestone…); the dot is red when something is broken, a failed deployment
or an MR held back by a failed pipeline. The
dot goes once the page has been open, and comes back when what it flags
changes — after a restart too: what each page flagged when last open is kept
with the window's preferences. Its tooltip says what it counts. In `Ctrl+K`, a hidden page says so under its name, with a button to
show it in the rail again.

![A Release manager's rail with page names, grouped by role, and Overlaps found with Ctrl+K](assets/desktop/persona-rail-palette.png)

## How merge requests come in

The first launch then asks how the project's MRs should come in. Only what is
tracked is refreshed, notified and counted, so the choice shapes everything else:

| Choice | What happens |
| :--- | :--- |
| **Automatic** (recommended) | Every MR opened on GitLab from now on is tracked on its own, within a [sentinel](how-it-works.md#sentinel) check. The ones already open stay out until you add them. |
| **By hand** | Nothing is added for you: type `!42` in the search field, or `@` and a milestone to track all of its MRs. |
| **Everything open** | Every MR open today is tracked as the window opens (the step says how many), and by default the new ones after it. |

![First launch: three ways for merge requests to come in](assets/desktop/sync-first-run.png)

**Settings › Sync** changes it later, per project: *New merge requests*
(Automatic or By hand, the `discover_new_mrs` key) and *Track every open MR*,
which reads GitLab's open MRs once, at once (not on Save), and tracks those that
are not, the ones you removed included. The sentinel and refresh intervals sit
there too. None of this needs more token rights: it is the same MR list GitLab
already gives.

![Settings › Sync: how new MRs come in, every open MR, the intervals](assets/desktop/settings-sync.png)

## Merge requests

The tracked MRs, with their state, review, pipeline and presence on every
tracked branch (see [branch presence](terminal.md#branch-presence)), views in
the sidebar and an inspector on the right. The inspector also reads, on demand,
the MR's changed files with their patches (**Changes**) and, for a failed job,
the end of its log (**Log**, in Pipelines). A click on a desktop notification
brings the window forward on that MR, in its tab.

The bar over the table shares it out by status, a segment each: hovering one
names it and counts its MRs, a click lists them alone. **Statuses**, at its end,
unfolds the count of each; it stays as you leave it.

**Under the pointer**, a row offers its page (⤢), GitLab, its link to copy and a
snooze (out of [Today](#today) until a time you pick, or until it moves) at the
end of its title. The row's menu (right click, or `Shift+F10`) has them too,
with the rest.

**An MR's number or a person, hovered**, says what the project knows of them,
on every page: the MR's status, pipeline, author, next step and open threads;
the reviews waiting on the person, their open MRs and the threads to answer, and
until when they are away.

**Columns.** In the table's head, drag a name to move its column, or its left
edge to make it wider or narrower: the title gives the room, or takes it back. A
double click on the edge is the default width again. The head's menu (right
click, or `Shift+F10`) does the same from the keyboard, hides the column, and
puts every one back as it was. The order and the widths are the window's, for
every project; which columns show is the project's (`C`, see [Settings and
columns](#settings-and-columns)).

**Since your last visit.** A blue dot at the left of a row: something happened on
that MR since you last opened it. Hovering the dot says what, as the line at the
top of the [MR's page](#mr-page) does.

**Stop tracking, and undo.** An MR taken off the list (`Del`, or the bulk bar)
can be put back where it was, with its flag and its data: **Undo** in the
notice, or `Ctrl+Z` later on, until others are taken off.

**Filters add up.** A view of the sidebar (All, Flagged, CI failing…) shows one
set of MRs at a time; the **Filters** under it add up on top of it, every one to
pass: absent from staging *and* from production (several branch pills can be on),
with a label, of an effort (one at a time), merged between two days. Each filter
in use shows over the table as a chip with its ×, **Clear all** taking them all
off.

**Merged between** takes the merged MRs of some days, in your local time: a pill
per period the cockpit counts (today, this week from Monday, this month, the
last 7 or 30 days, today included), or two days picked on a calendar, either one
left open. **Sort → Merge date** and **Group → By merge day** list them the
latest first, each day under a heading with its count. A period stays the current
one: *This week* kept in a view is next week's once Monday comes, while days
picked on the calendar stay those days. *Merged by me* (a view)
keeps the ones you merged, whoever wrote them. *State: Merged*, *Merged by me*
and *Merged between* show merged MRs even when they are hidden.

**My views.** The table as it is set — the filters (the view, the filters on top
of it, the next-step view, the status picked, merged MRs hidden), the search, the sort
and grouping, the columns — can be kept under a name with **+** at the top of
the sidebar, choosing which of those parts the view keeps (a part it does not
keep is left as it is when it applies). The views are the project's: they are
saved with it in `projects.toml` (`[[project.views]]`, see
[configuration](configuration.md)), so they can be shared or written by hand. A
new view keeps its filters alone unless told otherwise: the columns, the order
and the search stay those of the table.
The keys `1` to `9` apply the first nine, and the palette (`Ctrl+K`) lists them
all. A view is laid over the table, and nothing it sets is saved for the project:
a click on *All* or another of the sidebar's views, or on the view again (or its
key), leaves it, and the table is back as it was, merged MRs hidden again if they
were. A filter, the order or a column changed while in the view (when it keeps
that part) makes it read **• modified**, with
**Save** (keep the table as it is now in the view) and **Restore**; a right
click on a view says what it keeps, and applies, leaves, updates or deletes it. The ⤓ button **imports** views from the
project's other entries in `projects.toml`: they are copied in (renamed when the
name is taken), and one filtering on a branch this project does not track is
pointed out.

**Export** writes the MRs picked, those of the view or every tracked MR as a CSV
file, a Markdown table or a list to paste in a chat: the columns shown (or all of
them), each tracked branch, and the links to GitLab (a URL column in CSV). A
preview shows the first lines; **Copy** puts it in the clipboard, **Save as…**
asks where to write it (the system's file dialog; the XDG portal on Linux).
`Ctrl+Shift+C` copies the MRs shown again in the last format used.

![The merge requests page: views and filters on the left, the MRs with their next step and branch presence, the inspector on the right](assets/desktop/merge-requests.png)

## MR page

A double click on a row (or `Enter`, or the inspector's ⤢ button) opens the MR
on a page of its own; `Esc` goes back, `J` / `K` move to the next or previous MR.

- **Since your last visit:** what the others did on the MR since you last opened
  its page (or opened it on GitLab from here): commits, new threads, replies,
  approvals, the pipeline that ended, the merge. Each is a link to where it is on
  the page; × marks it all as seen. It stays while the page is open, and an MR
  never opened has none. Nothing more is asked of GitLab: the dates come with the
  MR. The visits are kept on this machine, in `tracker.db`.
- **Tiles:** where it is (each tracked branch, and whether the environment
  deployed from it includes the MR), people, and the ticket (status, time spent
  against the estimate, Log time). A wrong ticket is [changed there](#wrong-ticket).
  A last one compares the MR with the other tracked ones: its wait for a first
  review, its **cycle time** (opening → merge, time in draft included; *Open so
  far* until it is merged), *Ready → merge* when it was a draft (the cycle time
  without the development) and its size, each against the median, in amber when
  half as long again (and half a day more). A hover says from when to when, and
  over how many MRs. The four are two by two in a narrower window.
- **Why it can't merge:** conflicts, pipeline, threads, approval rules, commits
  behind (a click lists the merges and pushes on the target the MR lacks), draft,
  [unsigned commits](signed-commits.md), and a [conflict to come](#overlaps).
- **Who could review** (open MRs): the people who know the files the MR
  changes — they changed, reviewed or approved them, or worked in their
  folders, in the MRs merged over the last 90 days — with their reviews
  waiting, and a button copying the `/assign_reviewer` quick action (the app
  only reads). Two people who together know more files than one alone are
  offered as a pair, and the files nobody but the author knows are listed.
- **Absences** (open MRs, from [Availability](#availability)): the banner says
  when the person the MR waits on is away, or leaves within 5 working days, and
  who else knows the files; *People* shows the absences of the next two working
  weeks; *Who could review* lists those without time left last; *Planning*
  counts the working days before the due date, and those left to the person
  awaited. A GitLab status that only says "Busy" does not count here. *Settings
  › This project › Availability › Take the absences into account on the other
  pages* turns all of it off.
- **Tabs:** the discussions in full (with the code each thread is about), the
  changes, the commits (where each one is, branch by branch) and the pipelines.
- **Pipelines, as a timeline:** each pipeline shows its jobs as stages, as in
  GitLab, or on a timeline (*Stages* / *Timeline*): each job where it ran, its
  wait for a runner before it, and the **critical path** lit — the chain of
  jobs that set the pipeline's duration. Under it, the path's jobs against
  their usual time (the median of their passed runs in the tracked MRs'
  pipelines), and what would give minutes back: each path job twice as fast,
  no wait for runners, and the longest job off the path, which gives nothing.
  The jobs' `needs:` are read over GraphQL; without it, the path follows the
  stage order, and the timeline says so.
- **Right column:** a timeline, approval rules and related MRs (same ticket,
  same branch, mentions).

Merge checks, approval rules (GitLab Premium; left out otherwise), threads and
deployments are read when the page opens, and again once the MR changes.

**Owners: `CODEOWNERS`, or deduced.** The project's `CODEOWNERS` (the first of
`CODEOWNERS`, `docs/CODEOWNERS`, `.gitlab/CODEOWNERS` on the MR's target
branch, matched as GitLab does: sections, default owners, `!` exclusions) is
applied whatever the GitLab tier — on Free GitLab enforces nothing, but the
file still says who answers for what. Each suggested person then says how the
file and the history agree: *Code owner* (declared, and knows the files),
*Code owner, not seen here* (declared, yet in none of the period's MRs on these
files: the file may be out of date), *Not in CODEOWNERS* (knows files the file
gives to others); a line sums it up per file. Without a `CODEOWNERS` (or when
the token may not read the repository's files), owners are **deduced** and
labelled so: in each folder, the one or two people who did the most (author
counted twice, reviewer or approver once, two merged MRs at least), looking up
to two folders higher when a folder has too few; the card gives the matching
`CODEOWNERS` lines to start one. The merged MRs are read once over GraphQL
(REST without it), kept on disk, and then only what merged since.

**Section bar.** When the page runs longer than the window, a bar under the
figures lists its sections: what blocks the merge, the description, the four
tabs (with their counts and the same dots), and, in a window too narrow for the
right column, that column's cards. A click scrolls there (a tab's also opens it)
and lights the section a moment; the bar shows the section in view. `[` / `]`
move to the previous or next section, `Home` goes back to the top. The figures
lead there too: a click on Pipeline, Threads, Approvals, Size or Effort scrolls
to its section. Delivery and CI / Pipelines have the same bar.

![An MR page: what holds it back, where it is, people, ticket, how it compares, lifecycle](assets/desktop/mr-page.png)

![The reviewer is away: the banner says until when, and who else knows the files](assets/desktop/mr-absence.png)

<a id="wrong-ticket"></a>
**A wrong ticket.** The ticket is read from the MR's title, then its
description: an explicit reference first (`Refs #1234`, `Fixes #1234`), then a
link to the tracker's own issue, then a bare `#1234`. Numbers in code (a fenced
block, `inline code`), escaped ones (`\#2`) and links to another site's issues
are left out, and a number the tracker cannot give gives way to the next one
the MR names. When none is left, the tile says *Not found* (no such ticket) or
*No access* (it exists, in a project your key may not read: ask for access, or
pick another ticket), and where the number was found.
*Change* (or *Change ticket…*, or `#` on the selected MR) lists the numbers found in the MR with what the
tracker says of each, *No ticket for this MR*, and *Another ticket* (its number
or its link), checked with the tracker before *Use* saves it. The choice is kept
on this computer only — GitLab and the tracker are not changed — and every page
follows it (Tracker, Releases, Delivery…). A *Chosen by hand* chip says what
detection would give, and a pin marks it in the table's Ticket column; *Back to
the detected ticket* undoes it. *No ticket* also
stops the app from asking the tracker for that number again.

![The ticket picker: the numbers found in the MR, no ticket, or another one](assets/desktop/mr-ticket.png)

**Tickets to check.** The MRs none of whose numbers is a ticket the tracker
gives are listed in two places. In the list, the *Tickets to check* view (with
an orange count, shown only while there is one) keeps them, and the Ticket
column says *Not found* or *No access*; its tooltip says where the number was
found. On the [Tracker](#tracker) page, a card shows each MR with the cause and
the excerpt, and fixes it in place: *Change ticket…* opens the same picker,
*Not a ticket* says the MR has none. Folded under it, *Set right by
themselves* lists the MRs where a later number stood in (`#7` not found →
`#4290`): worth a look only when the stand-in is wrong. The tracker's 404 and
403 answers are kept in `tracker.db`, so the list is there at startup without
asking the tracker again, and each is asked again once a day old. Nothing pops
up for this: the count and the card are the only signs.

**Merge queue.** An MR on a merge train (GitLab Premium) shows the train on its
page: the target branch, then each car from the first, the MR picked out; where
each car's pipeline stands, and when it should be on the target. On GitLab Free,
or a project without trains, the MRs set to auto-merge make a **simulated**
queue, labelled as such: GitLab merges each one when its own pipeline passes,
so the order and the times are the app's estimate. The MRs ready to merge but
not set to are listed below it. The times come from the median of the tracked
MRs' passed pipelines over the last two weeks. While some MR is in a queue, the
table gets a **Queue** column: its place, `2/4` (blue on a train, gray when
simulated, red when stuck).
Its next step is then **GitLab's**, "Merging by itself": nobody has to act, so it
leaves "Ready to merge" on Today and the "Approved, not merged" stage; it goes
back to its author if it gets stuck.

![The merge train of an MR: the cars, its place, when it should merge](assets/desktop/merge-queue.png)

## Today

Across every open tab: the reviews waiting for you, your MRs that need you (CI
failed, conflicts and conflicts to come, threads to answer, changes requested), those ready to merge,
those waiting on others, and the MRs you merged today, whoever wrote them. A
click shows the MR in its tab; a click on the **Merged today** count lists them
on the merge requests page (*Merged by me*, merged today). **Copy my stand-up**
puts what you did since the last working day, what is on today and what waits
on others in the clipboard. Each MR shows once, in the first of: **Merged** (yours),
**Reviewed & merged** (someone else's you merged, whatever else you did on it),
**Pushed to** (yours with new commits, or someone else's you pushed to, with
whose it is), **Reviewed** (someone else's you commented or approved), **Opened**. Its **▾** opens a panel to pick the period (last
working day, 24 h, 7 days, since the last copy), the sections and the format
(Markdown, Slack, plain text, with or without links), with a preview of what the
chat will show; the choices are kept for the next copies.

The moon button of a row **snoozes** the MR: in an hour, tomorrow at 09:00, next
Monday at 09:00, or until it changes. It leaves Today, the rail's badge and the
Cockpit's "Needs attention" until then, and comes back early on a push, a failed
pipeline, a new comment, or once merged or closed. The snoozed MRs wait folded at
the end of the page, with **Wake now**. The times are your computer's local time
(daylight saving included) and kept as an instant, so a snooze still wakes at the
right moment after a clock change or a trip; it is saved with the project's state,
and the terminal UI keeps it.

**Reviews by what they let go.** The reviews waiting for you come first by what
each lets go — the MRs stacked on it, the MRs changing the same lines that
should merge after it, then a milestone due within two weeks (or late) — each
said under its title, then by how long it has waited. *Oldest first* orders
them by the wait alone; the choice is kept.

**The days away are left out.** With [absences](#absences-in-the-waits) known, a
wait only counts the days the person it waits on was there; the days left out
show under it ("+ 3 d away"). An MR of yours waiting on someone away says until
when, and **See who could review** takes the place of *Copy a reminder*: it opens
the MR at its reviewers. While you are away yourself, no review reminder is
sent, and the delay starts again from the days you are there.

![Today: reviews waiting for you, your MRs that need you, ready to merge](assets/desktop/today.png)

## Cockpit

Where MRs wait (review, author, approved but not merged, between branches) with
the bottleneck (**Hide zeros**, on by default, leaves out the cards' rows at
zero); the headline counters (blocked, to review, next release, oldest);
the attention, delivery, quality and release cards, where only what is wrong is
in colour and the tiles' counters are not repeated; four weekly trends (merges,
time to first review — from ready for review —, lead time to production, CI
success), a week hovered in one being marked in the others; then the MRs that
need attention, most urgent first.
**Open MRs by label** gives, for each label, how many open MRs carry it, where
they wait (the next step, as the table's chips), their median age and the oldest;
sorted by count or by age. A click on a label lists its MRs in the table, a click
on the oldest opens it.

The **Flow** card's merged and closed counts (the clock) come from the stats'
history: every merge of the project since recording started, tracked or not. A
click on one lists the tracked MRs among them (the merged MRs of those days, by
merge day); its tooltip says how many, and when the stats count more, a banner
over the table says so: "Merged this week: 12 of the 18 MRs are tracked here".

![Cockpit: where MRs wait, the counters, the attention and delivery cards](assets/desktop/cockpit.png)

## Portfolio

Every project open in a tab, side by side, for whoever looks after several:
the one that needs attention most comes first (**Needs attention**), or the one
whose next date is nearest (**Next date**), or the tabs' order (**Tab order**).

Four figures sit on top: the projects open and how many need attention, what
waits for you across them (reviews and fixes), the releases due in the next 14
days (a late one named in red) and the next deploy freeze. Then a line per
project: what needs attention, worst first (a branch red for several pipelines,
a late release or one that may miss its date, blocked MRs, a freeze), the
latest pipeline of its first tracked branch, its open and blocked MRs, what
waits for you, the next release and what is left to merge, the version on its
last tracked branch, the last delivery note, and its merges of the last six
weeks. A project with no merge for three weeks says it is quiet. A click on a
line opens that project's tab on the Cockpit.

**Coming up** puts the next 14 days of every project on one lane each: the
releases' due dates (green, amber when at risk, red when late) and the deploy
freezes. **Copy as Markdown** copies the table, for a status mail or a chat.

The page reads only what each tab already reads for its own pages (the MRs,
the project's pipelines, deployments and freezes, kept for the refresh
interval): no other call to GitLab. With a single project open it suggests
opening another; the Engineering manager persona opens on it only from two
projects up, on the Cockpit otherwise.

![Portfolio: two projects side by side, the worst first, and their next two weeks](assets/desktop/portfolio.png)

## Promote

Between two tracked branches (the last two by default, e.g.
`staging → production`): what is ready to go, what is not on the first branch yet
and what holds it back, and what already went. The ready list copies as a release
checklist or shows in the table.

**What this promotion completes**, under the commands: each milestone the
ticked MRs move forward on the target branch (`v2.4.0: 5 → 8 of 14 on
production`), and each ticket whose every MR they bring there.

![Promote: what is ready to go from staging to production, with the commands](assets/desktop/promote.png)

## Environments

The tracked branches from feature to production as cards: the environment
deployed from each, its last deployment, its branch's latest pipeline, and what
it has that the next branch lacks; every gap between two branches (fixes to bring
back upstream included), two weeks of deployments, and a way into Promote.

**The version each runs.** A card's *Version* is the release its last
deployment is, when it deployed a tagged commit (`v2.3.3`); else the latest
release and the MRs that had reached the branch by that deployment and are not
on production yet (`v2.3.3 + 4 MRs`): what is deployed there beyond the release.

**Deploy freezes** are read from GitLab (Settings › CI/CD › Deploy freezes). A
project that declares none there can declare them in the app's settings (`,` ›
Delivery › Deploy freezes), in the same form: a start cron, `->`, an end cron and
a time zone, e.g. `0 18 * * 5 -> 0 7 * * 1 Europe/Paris`. GitLab's win when there
are some. Those of the app are a warning only: GitLab's set `$CI_DEPLOY_FREEZE`
in the pipelines, for the deploy jobs to check, the app's do not. While a freeze
holds, or starts within two days, a banner says until when on Promote,
Environments and Today. While it holds, the production card (the end of the flow)
turns blue, marked frozen, with its end, and the branch before it shows what
waits for the thaw. The Environments page shows the next two weeks, the
frozen hours in blue, and each period with when it comes next, in words
(*Friday 18:00 → Monday 07:00, every week*) over its crons. The crons are read
in the period's own zone, daylight saving included; the times shown are your
computer's.

![Deploy freezes: the banner, the next two weeks and the periods](assets/desktop/freezes.png)

![Environments: branches as cards, gaps between them, deployments](assets/desktop/environments.png)

**Delivery note.** *Delivery note*, at the top of Environments (and of
Tracker), writes what reached a branch over a period, by ticket, for the
client or the release ticket. Pick the branch (the one picked on the page
first; its environment, when GitLab deployed one from it, names the note) and
where it starts: *since the last note*, 7, 14 or 30 days, or *since the latest
tag*. The tickets every MR of which is there come grouped by GitLab milestone
or by the tracker's ticket type, each with its status in the tracker and,
if you want, its MRs and the time spent on it (off by default: the note often
goes to the client). Tickets only partly there are set apart with the MRs they
still lack; MRs without a ticket close each group. *Copy* puts it on the
clipboard as Markdown, *Save as…* writes a `.md` file. *Mark as delivered*
keeps the moment, per project and branch, with the window's preferences:
*since the last note* starts there next time. When an MR reached the branch is
read from the branch with the statistics (`stats` feature); without them, an MR
copied there counts from its merge.

![Delivery note: the branch, the period, the choices and the preview](assets/desktop/delivery-note.png)

## Milestones

For each milestone: its MRs by where they stand (on production, on the way, to
merge, in review, back on their author, drafts) and whether it makes its due
date — a Monte Carlo forecast replaying the project's merges of the last eight
weeks 2,000 times: the chance to make the date and the 50 / 85 / 95 % dates. Plus
a burn-up, its tickets' time and its people. Copies as release notes.

The forecast counts the days the team is there (see
[Availability](#availability)): each past week's merges are brought back to what
the whole team would have done, and each coming week counts for the part of the
team present, absences and public holidays taken out. The page says how many of
the team's days that takes, and the date without it. Everyone weighs the same:
nothing is worked out per person. **Team available** shows it week by week, up to
the date the milestone is 85 % sure or its due date, whichever is later: the
person-days there out of a full week's, and what takes the others out — who is
away and for how long, as on [Availability](#availability), and the public
holidays. The past is only partly known: the absences
added in the settings and the team calendar's, not the GitLab statuses, which
are not kept. The weekly report of Delivery uses the same forecast. Turned off
with *Take the absences into account on the other pages*.

A milestone named like a version (`v2.4.0`, `2.4.0`, `Release 2.4.0`) says
whether that release is tagged yet, with a button to it in **Releases**; there,
the **Next version** says how much of its milestone is delivered.

![Milestones: progress, due-date forecast, burn-up](assets/desktop/milestones.png)

**Present** (or `F5`) shows the milestone full screen, for a sprint demo. It
counts what reached the furthest branch of the flow where one of its tickets is
complete (staging, say, before the release); the opening slide can pick another
branch. That slide gives the tickets delivered there, the MRs merged, those
still under way and the median time from ready for review to that branch, then
the agenda by ticket type. Each ticket whose MRs are all on the branch gets a
slide: its tracker status and type, the first paragraph of its MR's
description, how long it spent in review and then on its way, its MRs and who
reviewed them. An MR without a ticket gets its own slide. Beside it, notes for
the presenter, typed in place and kept on this computer, never sent to GitLab.
`←` / `→` move, `N` shows or hides the notes, `O` opens the ticket, `Esc`
leaves.

![Presenting a milestone: a delivered ticket's slide with the presenter's notes](assets/desktop/present.png)

## Delivery

The four DORA measures (deployment frequency, lead time, change failure rate,
time to restore), each in its band from Elite to Low; where the time goes in each
merged MR's path; the review rounds; and the open MRs by step and age.

**Where the time goes** cuts each merged MR's path in five steps, coloured by
who has the MR: the team at work in cool hues (teal *In development*, blue *In
review*), the waits in warm ones (amber *Waiting for a review*, orange *Waiting
for the merge*), and purple after the merge (*Waiting for production*). The
development ends when the MR leaves draft, else at its first review request;
comments while a draft are the review along the way, not the first review nor
rounds. Under the steps: how many MRs were opened as drafts and reviewed along
the way, and, in amber, how many never were a draft (their development cannot
be told from their wait). See [the review timeline and
drafts](how-it-works.md#the-review-timeline-and-drafts).

When some of the wait for a review fell on days none of an MR's reviewers was
[there](#absences-in-the-waits), a line under the steps gives the median without
them. The steps, the DORA measures and the report keep every day.

**Reverts and hotfixes** lists what had to be undone or patched in the period:
each revert with the MR it undoes, how long after its merge, and how far that MR
had gone (in red when it reached production); each hotfix with a guess at what it
patches (the latest MR merged before it that changed the same files). A revert
finds its MR by the description GitLab's Revert button writes ("This reverts merge
request !12"), a reverted commit, or the quoted title. Hotfixes are the MRs
labelled hotfix or whose branch matches the project's **Hotfix branches** setting
(`hotfix/*` by default; see [configuration](configuration.md)). Those on
production in the period are the change failure rate's failures. The MR page
names the revert under **Related MRs**, both ways.

**Against the period before.** *Compare with* (on by default) sets each
figure against the period of the same length just before (the 30 days before
the last 30, say): under each DORA measure, ▲ or ▼ the way it went and from
what, in green when it is better, orange when worse, grey when either side has
fewer than five cases (too few to tell); in *Where the time goes*, a thin bar
under each step for the period before, with an arrow by the value; under the
review rounds, the share approved at the first round then. The period before
counts only what happened in it: an MR merged since is in the current one. It
reads the same data as the page, so a project tracked for less than two
periods has little to compare yet.

**Month by month.** *With the stats feature.* At the bottom of each DORA
tile, a line of its last 6 or 12 months (*Trend* in the side panel; *Off*
hides it), one point a month, the current month so far last; hovering a point
says the month's figure and on how many cases. Without *Compare with*, the line
under the caption says how it went since the first month with a point ("▼ from
14 d in Dec"), green when better. It is read from the stats database:
frequency and lead time from the merges and branch arrivals it keeps (the lead
time counts from the MR's opening there, the database not keeping commits);
change failure rate and time to restore from the deployments it keeps too, read
with the environments, with the reverts and hotfix-labelled MRs. A month before
the database's history has no point; so has a lead time or a failure rate on
fewer than three cases, and a time to restore without an incident: the line
goes dashed across. Deployments count from the month after the first one kept;
before, the MRs reaching production stand for them.

**Copy the weekly report** puts it all, with the CI and the milestones'
forecasts, in the clipboard as Markdown.

![Delivery: DORA measures, where the time goes, review rounds](assets/desktop/delivery.png)

## Releases

What shipped, and what the next release will hold. The releases are the
project's GitLab releases, else its tags named like a version (`v1.2.0`,
`3.8.0`).

What a release holds is read from git, not guessed from dates: the commits
between it and the release before (`v2.3.2..v2.3.3`), each tied to its MR by its
merge commit (`See merge request !N`), its SHA, or its `cherry picked from`
trailer. MRs the app does not track are listed too, by the title in their merge
commit. **Unreleased** is the same range from the latest release to the
integration branch (`main`, `develop`…), each MR with the furthest tracked branch
it reached; a fix already picked into a release is not listed again.

The figures give the latest release and where it was deployed, how many MRs wait
and for how long (in amber when longer than twice the usual cadence), the median
time between releases over 90 days, and the **next version**: major for a
breaking change (`feat!:`, `BREAKING CHANGE`), minor for a feature, patch
otherwise, from the MR titles. **Draft release notes** groups the unreleased MRs
by kind, to copy as Markdown and paste in GitLab when you tag. With a ticket
tracker, the **Tickets in release notes** setting (per project) starts each line
with the MR's ticket, linked: `- [Feature #1234](…) - New checkout (!42)`.
**Generate
changelog** runs the project's git-cliff config instead, when it has one. Pick a
release, in the list or the history, to see what it holds, where it was deployed
and its notes in GitLab.

Reading the releases needs **Release › Read** on the token; without it the
version tags stand in (see [GitLab token](gitlab-token.md)).

![Releases: the latest release, what waits, the draft notes, the history](assets/desktop/releases.png)

## CI / Pipelines

How often the tracked MRs' pipelines pass and how long they take, each job's last
20 runs with its failure rate and trend, the flaky jobs (a failure, then a pass on
the same commit), failures by stage, the MRs held back by the CI and the tracked
branches' latest pipeline. A tracked branch whose pipelines failed twice in a row or more
gets a banner: **red since** when, with the MRs that reached it between its last
green pipeline and the first red one — merged into it, or arrived on it — the
likely cause, not a verdict; with none, it is the infrastructure's or an older
change's, and the banner opens the first red pipeline. A branch that turns red
while the app is open also lands in the bell ("staging turned red since !214
arrived"), once; one red before it opened has the banner only. The branches' last 20
pipelines are read for it, in the same call as their latest. A **CI budget** adds up runner time, what failed
pipelines spent, the wait for a runner, and the costliest jobs.

**Pipeline schedules** (the nightly runs nobody watches) each show their cron in
words and as written, with its time zone; their last 14 runs as a strip, oldest
left (a click opens a run); when they run next; and their owner. A schedule that
fails two runs in a row or more gets a banner at the top of the page, with its
last green run. One that fails while the app is open lands in the bell. One
whose owner's account is blocked is flagged: GitLab no longer runs it.

![CI / Pipelines: pass rate, jobs and their last runs, flaky jobs, CI budget](assets/desktop/ci.png)

![Pipeline schedules: the failing nightly, the runs as a strip, the owner who left](assets/desktop/schedules.png)

## Team

Per person: the reviews waiting on them (red past the review reminder delay),
their open MRs and what each waits on, the threads they have to answer, how fast
they answer a review request (a comment, an approval or a pushed commit), and
their load; who reviews whom over 7, 30 or 90 days. The summary and a reminder
copy to paste in a chat. The inspector lists the others' open MRs a person
pushed to (**Helped on**): who already knows an MR, should its author be away.

![Team: reviews waiting on each person, load, who reviews whom](assets/desktop/team.png)

A double click on a person opens their page: twelve weeks of activity, who asks
them for reviews and whom they ask, where their MRs spend their time, and their
latest MRs. Their figures are compared with the team's median, never ranked.
`Esc` goes back, `J` / `K` move between people.

The waits, the response times and the load leave out the days each person was
[away](#absences-in-the-waits). Someone away says until when under their name, is
never told *Available*, and the signals say how many reviews wait on them.

![A person's page: what waits on them, twelve weeks of activity, who they work with](assets/desktop/person.png)

**Code knowledge** (Team › Code) shows the code by folder rather than by
person: who knows each folder, from the MRs merged in the last 90 days. Knowing
a folder means having written, reviewed or approved a merged MR that changed
something in it. Bots don't count; a top folder needs three merged MRs to show,
a folder inside it two.

The folders form a tree, down to each module: a chevron (or a double click)
unfolds one, and a chain of folders with a single child is one row
(`app/modules/custom/`). Folders known by one person come first, then those two
people know, then the shared ones. A folder that looks shared says what it
hides: a red **+n** for the folders inside it only one person knows, an amber
one for two (each counted once, at the module, not at every folder of it).
**Where to dig** keeps only those folders and the way to them, unfolded. What is
unfolded is kept for each project; **Fold everything** starts over.

The picked folder shows who knows it and their `CODEOWNERS` owners (an owner
who did not work on it is pointed out). It also shows who could review its next
MRs, taken from the people who know the code around it; without a `CODEOWNERS`
owner, it gives a line to start the file from. It reads the same history and
`CODEOWNERS` as the reviewer suggestions, with no call of its own, and says so
above the folders: only the last 90 days are read, so a folder changed less
often does not show, and someone who knew it before is not counted. It is
never a ranking of people.

![Team › Code knowledge: folders by how many people know them](assets/desktop/code-knowledge.png)

## Availability

Who of the project is away in the next weeks, and what waits on them meanwhile.
Only "away" and the days are kept: never a reason. The period is **2 weeks**,
**4 weeks** or **Until the milestone** (up to the next milestone's due date).

The calendar has a line per person of the project (those active in its MRs over
the last 90 days, as on Team), their absences as bars ("Away · back Mon 21/12"),
then the milestones' due dates and the deploy freezes. **Hide weekends**, at the
top right, leaves Saturdays and Sundays out of it, and stays so the next time
the window opens; a date that falls on a hidden weekend shows on the Friday
before, its real day in the tooltip. Under it, three cards:

* **Reviews waiting on someone away**: the reviews asked of someone away in the
  period, how long they have waited, and who else knows their files (from
  Code knowledge), to ask instead.
* **Code only someone away knows**: the folders only one person knows that an
  open MR changes, while that person is away, with who could learn them.
* **Before the next dates**: for the next milestones and the next deploy
  freeze, the team's working days left (weekends and public holidays left
  out, absences counted) and the public holidays before them,
  and how many of the open MRs wait on someone away — their author, or a
  reviewer who has not approved yet.

A click on an MR opens it. **Add an absence** opens *Settings › This project ›
Availability*: who, from which day to which (a calendar), and the list of the
absences added, each with its *Remove*. They are kept on this machine, in
`tracker.db`, for this project only, and saved as they are added.

The page also reads the people's **GitLab status**, every 30 minutes: "Busy",
or a status that says away (a palm tree or a plane, or a message with one of
the *Words that mean away*), from today until the status clears. Those absences
show in another tone and say where they come from; only the days are kept,
never the message. The settings say when the statuses were last read and how
many say away — or that the token may not read them (*Status*, in the token's
User tab, see [GitLab token](gitlab-token.md#user-tab-optional)): the source is
then skipped and the rest works.

A **team calendar** can be linked too (*Team calendar*, below, optional): the
ICS link of a shared Google Calendar, Outlook or Nextcloud calendar
(`webcal://` works). Its all-day events that name someone of the project — full
name, login, or an e-mail such as `alex.devries@…` in the title or among the
attendees — count as away, in a third tone; timed events (meetings) and
cancelled ones do not, and a repeating event counts once. Only the days are
kept, never the title. The link opens the calendar to whoever has it, so it is
kept in the OS keyring, for this project only, never in `projects.toml`, and
never shown back: *Replace the link* or *Remove the link*. A keyring that does
not answer (locked, not running) is said there, with a *Retry*, and so is a
link in `http://`, which crosses the network unencrypted. The calendar is read
every hour from its own server — the one call, with the update check below,
not made to your GitLab or your tracker. The settings say when it was last read
and how many absences it gave, and the days of the all-day events that name
nobody of the project, to spot a name written differently.

**Public holidays** are left out of the working days, like the weekends. They
are computed on this machine, from a bundled table — nothing is sent. *Settings
› This project › Availability › Public holidays* sets **Where the team works**:
a country and, where they differ (Swiss cantons, German Länder, Spanish
communities, Alsace-Moselle…), a region; *None* for weekends only. Left empty,
it follows this machine's region. The next ones are listed under it. People who
work from elsewhere (offshore, nearshore) get their own place in **Working from
elsewhere**: their country's holidays are theirs, not the team's. Those are
kept on this machine, in `tracker.db`, for this project only. On the calendar,
a holiday of the team colours the day's header, a holiday of one person their
cell, and someone working from elsewhere shows their country's code after their
name.

### Absences in the waits

The other pages take the absences into account, in every open project: the
[MR page](#mr-page) warns about them, the milestones' forecast counts the days the
team is there, and **a wait on someone leaves out the days they were away**,
public holidays on a weekday included, on Today, Team, a person's page and the MR
page. A wait on several people only stops while all of them are away. Weekends
count as before.

The past is only partly known: the absences added in the settings and the team
calendar's (the last 26 weeks) are, the GitLab statuses are not, as GitLab only
gives the current one. The pages say so. "Busy" alone in a GitLab status is not
an absence there. *Settings › This project › Availability › Take the absences into
account on the other pages* turns it all off. The terminal UI counts every day.

![Availability: who is away in the next four weeks, Christmas and New Year's Day left out for the team and for the person working from Morocco as their own calendar says, the reviews and the code that wait on them, the days left before the next dates](assets/desktop/availability.png)

## Retro

How a milestone went, in facts for the team's retrospective: figures of the
team, never of a person. It opens on the latest milestone that ended with all
its MRs merged or closed, compared with the one that ended before it; both are
picked at the top. A milestone's days run from its GitLab start date (else its
first MR's opening) to its due date (else its last merge); one GitLab no longer
lists as active counts as ended.

- **The figures:** what was delivered (tickets with a ticket tracker, else
  MRs merged, and those still open); the scope (MRs in it, those that joined
  in its last third — two weeks at most — and those moved out to another
  milestone, read from each MR's milestone history); the median time to a
  first review and from approval to merge, both from up for review
  ([drafts](how-it-works.md#the-review-timeline-and-drafts)) and compared with
  the other milestone; the reverts of its MRs and its hotfixes.
- **How it went · day by day:** the MRs in the milestone each day (dashed) and
  those merged, a dot where a revert was merged; hovering a day gives both.
- **Worth discussing:** the facts that stand out — reviews faster or slower
  than last time, merged MRs without a ticket, approved MRs waiting to be
  merged, late additions, MRs sent back three times or more, reverts, MRs still
  open or moved out, and how long MRs waited for their first review while none
  of their reviewers was [there](#absences-in-the-waits) (the figures keep those
  days).
- **MRs that came back** (reverted, or two review rounds and more) and the
  **longest waits**: each MR once, at its longest step from up for review.
- **Team notes:** what to keep, change and try, written during the
  retrospective: *+ Add* opens a field in its column, Enter keeps the note,
  Esc drops it; a click on a note edits it (emptied, it goes), its × removes
  it. They are kept on this machine, in `tracker.db`, for this project and
  milestone, and go with the project when it is removed.

**Copy as Markdown** puts it all in the clipboard, team notes included. It is
read from the MRs already loaded and Delivery's reverts: no call to GitLab. An
older milestone needs its MRs tracked to show (merged ones stay tracked).

![Retro: a milestone's figures compared with the one before, its day by day, the facts worth discussing, what came back, the longest waits and the team notes](assets/desktop/retro.png)

**Present** (or `F5`) shows the retro full screen, for the meeting, in four
slides: the milestone with its dates and figures, how it went day by day, the
facts worth discussing (what came back and the longest waits beside them),
then the team notes, written there as on the page. `←` / `→` move, `Home`
goes back to the first slide, `N` to the team notes, `Esc` leaves (while a
note is written, it first leaves the field).

![Retro presented: the facts worth discussing in large type, what came back and the longest waits beside them](assets/desktop/retro-present.png)

## Journal

What happened on the MRs of every open tab, newest first and by day: opened,
review asked, approved, threads, pipelines, merged, arrived on a branch (and
how). Rebuilt from what the MRs already carry, so it has a past from the first
launch; filters by type, tab, period, "only what concerns me", and "only my
flagged MRs" (the MRs starred in the table with Space; greyed while none is).
In *Activity by day*, a bracket under the dates marks each weekend: a landmark
of the calendar only, nothing is counted or flagged (some teams work then).

![Journal: what happened on the MRs, by day](assets/desktop/journal.png)

## Overlaps

The open MRs that change the same files, on the same lines, a few lines apart, or
only in the same file; a matrix of the pairs, the files changed by the most recent
MRs, and for the pair picked where the two meet and which one to merge first.

**A conflict to come.** GitLab compares a branch with its target as it was at
the branch's last push, so it shows no conflict yet when an MR merged since
changed the same lines. The app does see it: an open MR whose target took,
since its last push, a tracked MR changing the same lines gets a warning in
*Why it can't merge* (the merged MR, the file and the lines on each side, the
rebase commands, a button to the merged MR), and, when it is yours, a line in
Today's *My MRs that need me* — a merge train would stop on it. It is read from
the changes the app already has (no call of its own); lines only, so a rename or
a reformat may still surprise, and a merge the app does not track is not seen.

**The pair picked** spans the page under the counters, in the colour of how much
the two overlap (red on the same lines, orange a few lines apart, amber only in the
same file): its two MRs (a click shows one in the list), then the suggestion as
two steps — merge this one first, and why; then rebase the other on its target —
with **See the changes** and **Copy a message**. The inspector on the right keeps
where they meet, file by file.

**Bottlenecks**, next to the hot spots, ranks the folders (or files) where the
stuck open MRs meet: a path scores one per open MR changing it that is in conflict,
failing its CI, or quiet for the project's stale days, among two MRs or more. A
click unfolds it: its MRs and why each is stuck, the last change merged to it, and
the order to merge them in — ready ones first, then in review, drafts and the stuck
ones, the smallest change first in each — even when some must be fixed first (it
then says so). A button lists them in the table.

![Overlaps: MRs changing the same files and lines](assets/desktop/overlaps.png)

## Stacked MRs

The MRs opened on another MR's branch, as chains in merge order; flags a parent
merged while its child still targets its branch (retarget), a parent pushed to
after its child (rebase), a parent holding its children back, and a child ready
before its parent.

**Bring the stack back in step.** Under a stack with an MR to retarget or
rebase, the git commands to copy: each such MR, then every MR stacked on it,
moved in merge order, each with its own commits only (`git rebase --onto <new
base> HEAD~n`, n its commits as GitLab lists them), so it works whether the
parent's branch still exists or was deleted at its merge; one
`git push --force-with-lease` for them all at the end, and for a retarget, the
reminder to change the target branch in GitLab. The app only reads: you run
them.

![Stacked MRs: chains of MRs and what is out of step](assets/desktop/stacks.png)

## Tracker

*With a tracker plugin such as Redmine.* The tickets linked to the tracked MRs.
A ticket shows once, with every MR that references it.

**On top**, where the tickets stand: their statuses in one bar, then three
rings. **Time used** is the time spent against the estimate. **In step** counts
the tickets whose status agrees with their code. **On production** counts the
tickets whose every MR reached the last tracked branch. Links list the MRs
without a ticket and the tickets over their estimate. **Where the time went**,
beside it, adds up the time spent and estimated by ticket type (Feature, Bug…).
*Delivery note*, at the top, is the one of
[Environments](#environments): what reached a branch, by ticket. While an MR
names no ticket the tracker gives, [*Tickets to check*](#wrong-ticket) comes
first.

![Tickets to check on the Tracker page: the cause, where the number was found, and the way out](assets/desktop/tickets-to-check.png)

**A milestone** narrows the page to the tickets with an MR in it, or to those
with none. The milestones are GitLab's, read from the MRs, and so is the due
date shown under the title (the next one when every ticket shows): GitLab's
milestones are the ones teams keep up to date, so the tracker's versions are
not read.

**The journey** gives each ticket a line: its status in the tracker, its MRs
placed on their way (draft, in review, then each tracked branch, production
last), and its time spent against the estimate. A click on an MR picks it, a
click on the line picks the ticket's first MR, a double click opens the ticket,
and its **Log time** button (or <kbd>L</kbd>) logs time on it.

**Out of step with the code.** The tickets whose status says otherwise than
their MRs come first, tinted, with what is wrong under their subject: closed
while an MR of theirs is still open, closed while a merged MR is not on
production yet, or still open a week after every MR of theirs reached
production. "Closed" is the tracker's own word, Redmine's closed statuses
(Closed and Rejected by default; Resolved is not). Nothing is changed in the
tracker for this.

**The board** (the toggle beside the milestones) shows the tickets in a column
per status. With a tracker that can move tickets, dropping a card on another
column sets the ticket's status in the tracker, then refreshes the list; the
demo and a read-only setup leave the ticket where it is.

![Tracker: where the tickets stand, where the time went, and each ticket on its MRs' way to production](assets/desktop/tracker.png)

## Stats

*With `--features stats`.* Throughput, time to merge (by MR size too), pipeline
failure rate, backlog health and insights, then flow, quality, forecasts and
correlations, from the local stats database (see
[Analytics and velocity stats](terminal.md#analytics-and-velocity-stats)).

Two times to merge sit side by side: **Median time to merge**, from the opening
(the whole cycle, development included), and **Ready → merge**, from the move
out of draft (else the first review request): the time to merge without the
development, for MRs opened as drafts when the work starts.

Over 30 days, 90 days or a year, each figure of the overview and the review
signals is set against the period of the same length just before, as on
[Delivery](#delivery): ▲ or ▼ by how much, in green when it is better, orange
when worse, grey when either period has fewer than five MRs behind it (the
previous value on hover); the legend gives both periods' dates.

Under the merges, the throughput, both times to merge and the pipeline failure
rate, a line shows the window period by period: week by week over 30 or 90
days, month by month over a year and for all time (the last two years at
most), the first period taking the days the others leave so that the line
covers the whole window, as its card does. Each point reads in its card's
unit — the merges added up (the total as it grew), the merges per week, the
medians of the period's merges, the failure rate of its merged MRs — and says
on hover its dates and how many MRs it stands on; a period without any is a
gap. Under the backlog's **Open MRs**, a line gives how many were open at the
end of each period, from the statistics recorded. On **Quality**, the average
diff and the abandoned share have theirs (the MRs merged or closed in each
period), and on **Flow** each branch's median lead time from the merge, by
the arrival.

![Stats: throughput, time to merge and ready → merge, by size, backlog health](assets/desktop/stats.png)

## Settings and columns

**Settings** (`,`, or the gear at the bottom of the rail) has a tab per section
on the left: the window's own (language, theme, [pages and start
page](#your-rail-personas-and-the-start-page)) first, then the project's
(general, [sync](#how-merge-requests-come-in), signed commits, delivery,
releases, availability, stats). The search above the tabs
goes through every section's names and help at once, each tab counting what it
found. A dot marks what changed and is not saved yet, on the row and on its tab,
and the footer counts it; Save writes the project's to `projects.toml`, Cancel
or Esc leaves them as they were. Options that depend on another are greyed out
while it is off.

The window speaks English, German, Spanish, French, Polish, Brazilian
Portuguese, Ukrainian and Simplified Chinese. It follows the system's language;
Settings › Interface picks another one. The terminal UI stays in English.

![Settings: a tab per section, the search, the signed commits' options](assets/desktop/settings.png)

**Theme.** Settings › Interface shows a card per theme, each with a small
window in its colours: *GitLab Tracker Dark* (the default), *GitLab Tracker
Light*, and *Same as the system*, which follows the desktop's dark or light
appearance, also when it changes. Windows and macOS tell the window; on Linux it
asks the desktop portal (`org.freedesktop.appearance` over D-Bus, on your
machine: nothing leaves it). A desktop that doesn't say keeps the window dark,
and the card says *Not known here*.

Below them come ten well-known colour schemes, grouped by appearance: *Tokyo
Night*, *Catppuccin Mocha*, *Nord*, *Dracula*, *Gruvbox Dark*, *Rosé Pine* and
*One Dark* in dark; *Catppuccin Latte*, *Gruvbox Light* and *Solarized Light*
in light. Their palettes come from their authors (through
[bevel-schemes](https://crates.io/crates/bevel-schemes), MIT), adjusted where
needed so every text reads at WCAG AA. Status badges, label chips and chart
colours keep their own hues in every theme, made lighter or darker as needed
to read on it. The sun/moon button in the title bar
switches to the other appearance of the same family (Catppuccin Mocha ↔ Latte,
Gruvbox Dark ↔ Light), or to GitLab Tracker Dark or Light for a scheme that has
only one, and stops following the system.

![Settings › Interface: the theme cards, then the colour schemes](assets/desktop/settings-theme.png)

**Reduce motion** (Settings › Interface) turns the window's short transitions
off: the highlight of a row, a page coming in, a panel unfolding. Everything is
then at once in its final state, and what is still loading no longer pulses.

**New versions.** Once a day at most, the window reads the latest release of
gitlab-tracker on GitHub (`api.github.com`, without a token; with a linked
[team calendar](#availability), the only call not made to your GitLab or your
tracker). When a newer one is out, a pill with its
number appears left of the bell, and one notification in the bell; either opens
the release's page. Nothing is downloaded or installed: updating stays yours.
Settings › Interface › *New versions* turns the check off. The demo shows the
case with a made-up next version.

**About**, at the foot of the settings' tabs, shows the version under its name:
`0.6.0` for a release, `0.6.0-dev · e07eeac` for a build from a checkout after
that release (the last release, then the commit), with a `*` when the checkout
had uncommitted changes. Its page tells the build (commit and commits since the
last release, date, profile, target, Rust version, optional parts built in or
not), what the window runs on (system, Wayland or X11, the OpenGL renderer,
language) and the local data (settings folder, with a button to open it, the
size and schema of `tracker.db` and `stats.db`, crash reports). *Copy details*
puts it all on the clipboard as a Markdown table, ready to paste in an issue:
the home folder is written `~`, and it never holds a token, a GitLab address, a
project or a person's name. *Changelog* and *Report an issue* open GitHub in the
browser.

![Settings › About: the version and commit, Copy details, the build](assets/desktop/settings-about.png)

**Columns** (`C`, or *Columns…* in the table) previews the table's head as it is
drawn now: the columns picked in the accent, those the window has no room for
dashed. Below, a card per column to switch on or off: first those shared with
the terminal UI, then the window's own (next step, branches in one cell). The
changes apply at once and are kept for the project.

![Columns: the live preview of the table's head, a card per column](assets/desktop/columns.png)

## Dock icon and launcher (Linux)

The `.deb` and the AppImage install this already. GNOME (Ubuntu) and KDE take the
icon of a running window from a desktop entry named after its app id
(`gitlab-tracker`). With `cargo install`, install it once for the current user:

```bash
sh assets/linux/install-desktop-entry.sh
```

This copies the icon into `~/.local/share/icons/hicolor/` and a
`gitlab-tracker.desktop` launcher into `~/.local/share/applications/`. Then start
*GitLab Tracker* from the applications menu and pin it to the dock.

The icon is generated by `assets/icon/make_icons.py` (Pillow) in every format:
SVG and PNG (Linux, window icon), `.ico` (Windows) and `.icns` (macOS).
