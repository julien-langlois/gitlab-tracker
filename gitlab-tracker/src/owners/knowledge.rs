//! Who knows each part of the code: by folder, at every depth, the people who
//! wrote, reviewed or approved the MRs merged in the period that changed
//! something under it. A folder only one person knows is at risk when they are
//! away; the page says who could learn it (those who know the folder around
//! it) and what `CODEOWNERS` declares. The folders form a tree, a chain of
//! folders with a single child shown as one (`app/modules/custom/`), and each
//! says how many folders under it few people know. Always by folder: never a
//! ranking of people.

use super::*;

/// A top-level folder changed by fewer merged MRs in the period says too little.
pub const MIN_MRS: usize = 3;

/// Under a top-level folder, a module touched twice in the period already
/// tells who keeps it.
pub const MIN_MRS_NESTED: usize = 2;

/// How many people could learn a folder, at most.
const HELPERS: usize = 2;

/// Someone who knows a folder: how many of its MRs they wrote, and how many
/// they reviewed or approved (without their own).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Knower {
    pub login: String,
    pub name: String,
    pub authored: usize,
    pub reviewed: usize,
}

/// How spread the knowledge of a folder is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Spread {
    One,
    Two,
    Shared,
}

impl Spread {
    fn of(knowers: usize) -> Self {
        match knowers {
            0 | 1 => Spread::One,
            2 => Spread::Two,
            _ => Spread::Shared,
        }
    }
}

/// A folder of the code, and who knows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Area {
    /// `src/billing/` (`""`: the files at the root).
    pub folder: String,
    /// The folder shown above it in the tree; none at the top.
    pub parent: Option<String>,
    /// 0 at the top.
    pub depth: usize,
    /// The folders shown under it, the least shared first.
    pub children: Vec<String>,
    /// The merged MRs of the period that changed something under it.
    pub mrs: usize,
    /// The most involved first.
    pub knowers: Vec<Knower>,
    pub spread: Spread,
    /// Folders under it only one person knows, and only two (each counted at
    /// the highest such folder: a module, not every folder of it).
    pub below_one: usize,
    pub below_two: usize,
    /// Its owners in `CODEOWNERS`, when there is one.
    pub declared: Vec<String>,
    /// People who know the folder around it (or the project) and not it:
    /// those who could review its next MRs.
    pub helpers: Vec<(String, String)>,
    /// The open MRs that change it (by id), when their files are known.
    pub open: Vec<String>,
}

impl Area {
    /// It, or a folder under it, is known by one or two people.
    pub fn at_risk(&self) -> bool {
        self.spread != Spread::Shared || self.below_one + self.below_two > 0
    }

    /// Its name under its parent: `invoices/` under `src/billing/`.
    pub fn name(&self) -> &str {
        match &self.parent {
            Some(up) => self
                .folder
                .strip_prefix(up.as_str())
                .unwrap_or(&self.folder),
            None => &self.folder,
        }
    }
}

/// The folders of the project as a tree.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Knowledge {
    /// Every folder shown, parents before their children.
    pub areas: Vec<Area>,
    /// The top-level folders, the least shared first.
    pub top: Vec<String>,
    by_folder: HashMap<String, usize>,
    /// The merged MRs read (bots' included).
    pub merges: usize,
    /// Whether a `CODEOWNERS` was read.
    pub declared: bool,
}

impl Knowledge {
    pub fn get(&self, folder: &str) -> Option<&Area> {
        self.by_folder.get(folder).map(|&i| &self.areas[i])
    }

    /// The folders known by one person, or by two, each counted once at the
    /// highest such folder; and the shared folders with none of those under
    /// them.
    pub fn count(&self, spread: Spread) -> usize {
        self.areas
            .iter()
            .filter(|a| a.spread == spread)
            .filter(|a| match spread {
                Spread::Shared => a.below_one + a.below_two == 0,
                _ => a
                    .parent
                    .as_deref()
                    .and_then(|p| self.get(p))
                    .is_none_or(|p| p.spread > spread),
            })
            .count()
    }
}

/// The folders a file counts in: each folder from the top down to its own,
/// with a trailing `/`; `[""]` for a file at the root.
pub fn folders_of(path: &str) -> Vec<String> {
    let folder = suggest::folder(path);
    if folder.is_empty() {
        return vec![String::new()];
    }
    let mut out = Vec::new();
    let mut at = String::new();
    for part in folder.split('/').filter(|p| !p.is_empty()) {
        at.push_str(part);
        at.push('/');
        out.push(at.clone());
    }
    out
}

/// The folder above `folder`; none for a top-level one or the root.
fn parent(folder: &str) -> Option<String> {
    let trimmed = folder.trim_end_matches('/');
    trimmed.rsplit_once('/').map(|(up, _)| format!("{up}/"))
}

/// What the page reads.
pub struct KnowledgeInput<'a> {
    pub history: &'a History,
    pub declared: &'a Declared,
    /// The open MRs and the files each changes (those not read yet: none).
    pub open: &'a [(String, Vec<String>)],
    pub is_bot: &'a dyn Fn(&str) -> bool,
}

#[derive(Default)]
struct Tally {
    mrs: usize,
    /// MRs that changed a file right in it, not deeper.
    direct: usize,
    /// login → (authored, reviewed).
    people: BTreeMap<String, (usize, usize)>,
    /// A file under it, for `CODEOWNERS`: the one changed most.
    files: BTreeMap<String, usize>,
}

/// Who knows each folder, from the merged MRs of the period.
pub fn knowledge(input: &KnowledgeInput) -> Knowledge {
    let mut tallies: BTreeMap<String, Tally> = BTreeMap::new();
    let mut everyone: BTreeMap<String, usize> = BTreeMap::new();
    for merge in input.history.merges.values() {
        let mut touched: BTreeSet<String> = BTreeSet::new();
        let mut direct: BTreeSet<String> = BTreeSet::new();
        for path in &merge.paths {
            let folders = folders_of(path);
            if let Some(own) = folders.last() {
                direct.insert(own.clone());
            }
            for folder in folders {
                *tallies
                    .entry(folder.clone())
                    .or_default()
                    .files
                    .entry(path.clone())
                    .or_default() += 1;
                touched.insert(folder);
            }
        }
        let author = merge.author.as_str();
        let others: BTreeSet<&str> = merge
            .reviewers
            .iter()
            .chain(&merge.approvers)
            .map(String::as_str)
            .filter(|l| *l != author)
            .collect();
        for folder in touched {
            let tally = tallies.entry(folder.clone()).or_default();
            tally.mrs += 1;
            tally.direct += usize::from(direct.contains(&folder));
            if !author.is_empty() && !(input.is_bot)(author) {
                tally.people.entry(author.to_string()).or_default().0 += 1;
            }
            for login in &others {
                if !(input.is_bot)(login) {
                    tally.people.entry(login.to_string()).or_default().1 += 1;
                }
            }
        }
        for login in std::iter::once(author).chain(others.iter().copied()) {
            if !login.is_empty() && !(input.is_bot)(login) {
                *everyone.entry(login.to_string()).or_default() += 1;
            }
        }
    }
    let name = |login: &str| {
        input
            .history
            .people
            .get(login)
            .cloned()
            .unwrap_or_else(|| login.to_string())
    };
    // The folders under each, as read.
    let mut raw_children: BTreeMap<Option<String>, Vec<String>> = BTreeMap::new();
    for folder in tallies.keys() {
        let up = if folder.is_empty() {
            None
        } else {
            parent(folder)
        };
        raw_children.entry(up).or_default().push(folder.clone());
    }
    let kids = |folder: &str| raw_children.get(&Some(folder.to_string()));
    // A folder with nothing of its own and a single folder under it is shown
    // as that folder: `app/` › `modules/` › `custom/` is `app/modules/custom/`.
    let compact = |mut folder: String| loop {
        match (kids(&folder).map(Vec::as_slice), tallies.get(&folder)) {
            (Some([only]), Some(t)) if t.direct == 0 && !folder.is_empty() => folder = only.clone(),
            _ => break folder,
        }
    };
    let shown = |folder: &str, depth: usize| {
        tallies.get(folder).is_some_and(|t| {
            !t.people.is_empty() && t.mrs >= if depth == 0 { MIN_MRS } else { MIN_MRS_NESTED }
        })
    };
    let codeowners = match input.declared {
        Declared::Found(file) => Some(file),
        _ => None,
    };

    // The tree, top down: each folder with its parent and depth.
    let mut order: Vec<(String, Option<String>, usize)> = Vec::new();
    let mut queue: std::collections::VecDeque<(String, Option<String>, usize)> = raw_children
        .get(&None)
        .into_iter()
        .flatten()
        .map(|f| compact(f.clone()))
        .filter(|f| shown(f, 0))
        .map(|f| (f, None, 0))
        .collect();
    while let Some((folder, up, depth)) = queue.pop_front() {
        if !folder.is_empty() {
            for child in kids(&folder).into_iter().flatten() {
                let child = compact(child.clone());
                if shown(&child, depth + 1) {
                    queue.push_back((child, Some(folder.clone()), depth + 1));
                }
            }
        }
        order.push((folder, up, depth));
    }

    let mut areas: Vec<Area> = Vec::with_capacity(order.len());
    let mut by_folder: HashMap<String, usize> = HashMap::new();
    for (folder, up, depth) in order {
        let Some(tally) = tallies.get(&folder) else {
            continue;
        };
        let mut knowers: Vec<Knower> = tally
            .people
            .iter()
            .map(|(login, (authored, reviewed))| Knower {
                login: login.clone(),
                name: name(login),
                authored: *authored,
                reviewed: *reviewed,
            })
            .collect();
        knowers.sort_by(|a, b| {
            (b.authored + b.reviewed)
                .cmp(&(a.authored + a.reviewed))
                .then_with(|| a.name.cmp(&b.name))
        });
        let declared = match (codeowners, tally.files.iter().max_by_key(|(_, n)| **n)) {
            (Some(file), Some((path, _))) => file.owners_of(path),
            _ => Vec::new(),
        };
        // Those who know the folder around it, else further up, else the project.
        let mut around = up.clone();
        let pool = loop {
            let pool = match around.as_deref().and_then(|f| tallies.get(f)) {
                Some(t) => t
                    .people
                    .iter()
                    .map(|(l, (a, r))| (l.clone(), a + r))
                    .collect(),
                None => everyone.clone(),
            };
            if around.is_none() || pool.keys().any(|l| !tally.people.contains_key(l)) {
                break pool;
            }
            around = around
                .as_deref()
                .and_then(|f| by_folder.get(f))
                .and_then(|&i| areas[i].parent.clone());
        };
        let mut helpers: Vec<(&String, &usize)> = pool
            .iter()
            .filter(|(login, _)| !tally.people.contains_key(*login))
            .collect();
        helpers.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
        let helpers = helpers
            .into_iter()
            .take(HELPERS)
            .map(|(login, _)| (login.clone(), name(login)))
            .collect();
        let open = input
            .open
            .iter()
            .filter(|(_, files)| {
                files.iter().any(|f| {
                    if folder.is_empty() {
                        suggest::folder(f).is_empty()
                    } else {
                        f.starts_with(folder.as_str())
                    }
                })
            })
            .map(|(id, _)| id.clone())
            .collect();
        if let Some(&i) = up.as_deref().and_then(|u| by_folder.get(u)) {
            areas[i].children.push(folder.clone());
        }
        by_folder.insert(folder.clone(), areas.len());
        areas.push(Area {
            folder,
            parent: up,
            depth,
            children: Vec::new(),
            mrs: tally.mrs,
            spread: Spread::of(knowers.len()),
            knowers,
            below_one: 0,
            below_two: 0,
            declared,
            helpers,
            open,
        });
    }
    // Bottom up: what each folder hides, counted at its highest folder.
    for i in (0..areas.len()).rev() {
        let (mut one, mut two) = (0, 0);
        for child in &areas[i].children {
            let c = &areas[by_folder[child]];
            one += c.below_one
                + usize::from(c.spread == Spread::One && areas[i].spread != Spread::One);
            two += c.below_two
                + usize::from(c.spread == Spread::Two && areas[i].spread == Spread::Shared);
        }
        areas[i].below_one = one;
        areas[i].below_two = two;
    }
    // The least shared first, then those hiding the most, then the busiest.
    let rank = |a: &Area| {
        (
            a.spread,
            std::cmp::Reverse(a.below_one),
            std::cmp::Reverse(a.below_two),
            std::cmp::Reverse(a.mrs),
            a.folder.clone(),
        )
    };
    let keys: HashMap<String, _> = areas.iter().map(|a| (a.folder.clone(), rank(a))).collect();
    for area in &mut areas {
        area.children.sort_by(|a, b| keys[a].cmp(&keys[b]));
    }
    let mut top: Vec<String> = areas
        .iter()
        .filter(|a| a.parent.is_none())
        .map(|a| a.folder.clone())
        .collect();
    top.sort_by(|a, b| keys[a].cmp(&keys[b]));
    Knowledge {
        areas,
        top,
        by_folder,
        merges: input.history.merges.len(),
        declared: codeowners.is_some(),
    }
}

/// A `CODEOWNERS` line giving `area` to its two main knowers and one who
/// could learn it: `/src/billing/ @sarah @alex`.
pub fn codeowners_line(area: &Area) -> String {
    let owners: Vec<String> = area
        .knowers
        .iter()
        .take(2)
        .map(|k| format!("@{}", k.login))
        .chain(
            area.helpers
                .iter()
                .take(1)
                .map(|(login, _)| format!("@{login}")),
        )
        .collect();
    let path = if area.folder.is_empty() {
        "/*".to_string()
    } else {
        format!("/{}", area.folder)
    };
    format!("{path} {}", owners.join(" "))
}
