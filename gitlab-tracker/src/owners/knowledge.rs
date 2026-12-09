//! Who knows each part of the code: by folder, the people who wrote, reviewed
//! or approved the MRs merged in the period that changed it. A folder only one
//! person knows is at risk when they are away; the page says who could learn
//! it (those who know the folder around it) and what `CODEOWNERS` declares.
//! Always by folder: never a ranking of people.

use super::*;

/// Folders deeper than this count as their ancestor at this depth:
/// `src/billing/invoices/pdf/` is `src/billing/invoices/`.
pub const DEPTH: usize = 3;

/// A folder changed by fewer merged MRs in the period says too little.
pub const MIN_MRS: usize = 3;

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
    /// The merged MRs of the period that changed it.
    pub mrs: usize,
    /// The most involved first.
    pub knowers: Vec<Knower>,
    pub spread: Spread,
    /// Its owners in `CODEOWNERS`, when there is one.
    pub declared: Vec<String>,
    /// People who know the folder around it (or the project) and not it:
    /// those who could review its next MRs.
    pub helpers: Vec<(String, String)>,
    /// The open MRs that change it (by id), when their files are known.
    pub open: Vec<String>,
}

/// The folders of the project, the least shared first.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Knowledge {
    pub areas: Vec<Area>,
    /// The merged MRs read (bots' included).
    pub merges: usize,
    /// Whether a `CODEOWNERS` was read.
    pub declared: bool,
}

impl Knowledge {
    pub fn count(&self, spread: Spread) -> usize {
        self.areas.iter().filter(|a| a.spread == spread).count()
    }
}

/// The folder a file counts in: its own, cut at [`DEPTH`], with a trailing `/`
/// (`""` at the root).
pub fn area_of(path: &str) -> String {
    let folder = suggest::folder(path);
    if folder.is_empty() {
        return String::new();
    }
    let parts: Vec<&str> = folder
        .split('/')
        .filter(|p| !p.is_empty())
        .take(DEPTH)
        .collect();
    format!("{}/", parts.join("/"))
}

/// The folder around `area` (`""` for a top-level one); none for the root.
fn parent(area: &str) -> Option<String> {
    let trimmed = area.trim_end_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    Some(match trimmed.rsplit_once('/') {
        Some((up, _)) => format!("{up}/"),
        None => String::new(),
    })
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
    /// login → (authored, reviewed).
    people: BTreeMap<String, (usize, usize)>,
    /// A file of it, for `CODEOWNERS`: the one changed most.
    files: BTreeMap<String, usize>,
}

/// Who knows each folder, from the merged MRs of the period.
pub fn knowledge(input: &KnowledgeInput) -> Knowledge {
    let mut areas: BTreeMap<String, Tally> = BTreeMap::new();
    // Every person's involvement by folder prefix, for the helpers.
    let mut everyone: BTreeMap<String, usize> = BTreeMap::new();
    for merge in input.history.merges.values() {
        let mut touched: BTreeSet<String> = BTreeSet::new();
        for path in &merge.paths {
            let area = area_of(path);
            *areas
                .entry(area.clone())
                .or_default()
                .files
                .entry(path.clone())
                .or_default() += 1;
            touched.insert(area);
        }
        let author = merge.author.as_str();
        let others: BTreeSet<&str> = merge
            .reviewers
            .iter()
            .chain(&merge.approvers)
            .map(String::as_str)
            .filter(|l| *l != author)
            .collect();
        for area in touched {
            let tally = areas.entry(area).or_default();
            tally.mrs += 1;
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
    // Who knows a folder and everything under it.
    let around = |folder: &str| -> BTreeMap<String, usize> {
        let mut out: BTreeMap<String, usize> = BTreeMap::new();
        for (area, tally) in &areas {
            if area.starts_with(folder) {
                for (login, (a, r)) in &tally.people {
                    *out.entry(login.clone()).or_default() += a + r;
                }
            }
        }
        out
    };
    let codeowners = match input.declared {
        Declared::Found(file) => Some(file),
        _ => None,
    };
    let mut out: Vec<Area> = Vec::new();
    for (folder, tally) in &areas {
        if tally.mrs < MIN_MRS || tally.people.is_empty() {
            continue;
        }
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
        let mut up = parent(folder);
        let pool = loop {
            let pool = match &up {
                Some(folder) => around(folder),
                None => everyone.clone(),
            };
            if up.is_none() || pool.keys().any(|l| !tally.people.contains_key(l)) {
                break pool;
            }
            up = up.as_deref().and_then(parent);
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
            .filter(|(_, files)| files.iter().any(|f| area_of(f) == *folder))
            .map(|(id, _)| id.clone())
            .collect();
        out.push(Area {
            folder: folder.clone(),
            mrs: tally.mrs,
            spread: Spread::of(knowers.len()),
            knowers,
            declared,
            helpers,
            open,
        });
    }
    // The least shared first, then the busiest.
    out.sort_by(|a, b| {
        a.spread
            .cmp(&b.spread)
            .then_with(|| b.mrs.cmp(&a.mrs))
            .then_with(|| a.folder.cmp(&b.folder))
    });
    Knowledge {
        areas: out,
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
