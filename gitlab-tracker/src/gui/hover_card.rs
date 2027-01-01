//! What a tooltip adds on a merge request or a person, wherever one is named:
//! the MR's author, status, next step and threads; what waits on the person.
//!
//! A [`Tip`](super::tip::Tip) is built without the app at hand. The facts of
//! the project shown are kept aside for them, worked out when a tooltip asks
//! (once per change of the data), never while nothing is hovered.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use bevel_theme::Tone;
use chrono::Utc;

use super::tip::Stat;
use super::{board, table, team, tones, GuiApp};
use crate::i18n::{tf, tl};

/// An MR's facts.
pub struct MrCard {
    title: String,
    /// Its status and its latest pipeline.
    pub chips: Vec<(String, Tone)>,
    pub facts: Vec<Stat>,
}

/// A person's facts.
pub struct PersonCard {
    pub away: Option<(String, Tone)>,
    pub facts: Vec<Stat>,
}

/// The facts of one project.
#[derive(Default)]
pub struct Cards {
    mrs: HashMap<String, MrCard>,
    /// By login, and by name where one person alone has it: some lists know only
    /// that.
    people: HashMap<String, Rc<PersonCard>>,
}

thread_local! {
    static CARDS: RefCell<Option<Rc<Cards>>> = const { RefCell::new(None) };
    static ASKED: Cell<bool> = const { Cell::new(false) };
}

/// Runs `read` on the facts kept; asks for them (again) for the next frame.
fn with<R>(read: impl FnOnce(&Cards) -> Option<R>) -> Option<R> {
    ASKED.set(true);
    CARDS.with_borrow(|cards| cards.as_deref().and_then(read))
}

/// The facts of `!id`, when it is the MR called `title`: the same number is
/// another MR in another project's tab.
pub fn mr<R>(id: &str, title: &str, read: impl FnOnce(&MrCard) -> R) -> Option<R> {
    with(|cards| {
        let card = cards.mrs.get(id.trim_start_matches('!'))?;
        (card.title == title).then(|| read(card))
    })
}

/// The facts of the person `display` ("Name (@login)", or either alone).
pub fn person(display: &str) -> Option<Rc<PersonCard>> {
    let (name, login) = super::widgets::split_person(display);
    let key = login.unwrap_or(name.trim_start_matches('@'));
    with(|cards| cards.people.get(key).cloned())
}

/// Keeps the facts of the project shown up to date while a tooltip asks for them.
pub fn refresh(g: &GuiApp, ctx: &egui::Context) {
    if !ASKED.take() {
        return;
    }
    let cards = g
        .memo
        .hover_cards
        .get(&g.app.project_id, g.theme_id, || build(g));
    let first = CARDS.with_borrow_mut(|kept| {
        let same = kept.as_ref().is_some_and(|k| Rc::ptr_eq(k, &cards));
        *kept = Some(cards);
        !same
    });
    if first {
        ctx.request_repaint();
    }
}

fn build(g: &GuiApp) -> Cards {
    let app = &g.app;
    let theme = &g.theme;
    let muted = theme.palette.text_secondary;
    let steps = g
        .memo
        .next_steps
        .get(&app.project_id, (), || crate::next_step::all(app));
    let mrs = app
        .mrs
        .iter()
        .filter(|mr| !mr.title.is_empty())
        .map(|mr| {
            let (status, tone) = tones::status(mr.state, &mr.mergeability, theme);
            let mut chips = vec![(status.to_string(), tone)];
            if let Some(p) = mr.pipelines.first() {
                let (label, tone) = tones::pipeline(p.status, &theme.tones);
                chips.push((format!("{} · {label}", tl("CI")), tone));
            }
            let author = super::widgets::split_person(&mr.author).0;
            let mut facts = vec![Stat::new(tl("Author"), author).color(muted)];
            let next = steps
                .get(&mr.id)
                .and_then(|step| table::NextView::of(step, theme));
            if let Some(next) = next {
                let what = if next.what.is_empty() {
                    next.who
                } else {
                    format!("{} · {}", next.who, next.what)
                };
                let mut stat = Stat::new(tl("Next step"), what).note(next.since);
                if next.mine {
                    stat = stat.color(next.tone.fg);
                }
                facts.push(stat);
            }
            let open = mr.threads.iter().filter(|t| !t.resolved).count();
            if open > 0 {
                facts.push(
                    Stat::new(tl("Open threads"), open.to_string()).color(theme.tones.amber.fg),
                );
            }
            if let Some(at) = mr.updated_at.as_deref() {
                let when = crate::utils::format_relative_date(at);
                facts.push(Stat::new(tl("Updated"), when).color(muted));
            }
            if let Some(news) = app.news(mr) {
                facts.extend(super::since_visit::facts(&news, theme));
            }
            let card = MrCard {
                title: mr.title.clone(),
                chips,
                facts,
            };
            (mr.id.clone(), card)
        })
        .collect();

    let now = Utc::now();
    let mut people = HashMap::new();
    let analysis = team::analysis(g, now);
    let team = &analysis.people;
    for p in team {
        let waits: Vec<f64> = p.reviews.iter().filter_map(|r| r.waited(now)).collect();
        let oldest = waits.iter().copied().reduce(f64::max);
        let mut reviews = Stat::new(tl("Reviews waiting"), p.reviews.len().to_string());
        if let Some(oldest) = oldest {
            let time = board::duration_text(oldest);
            reviews = reviews.note(tf("the oldest for {time}", &[("time", &time)]));
        }
        let card = Rc::new(PersonCard {
            away: team::away_text(p).map(|text| (text, theme.tones.amber)),
            facts: vec![
                reviews,
                Stat::new(tl("Open MRs"), p.mrs.len().to_string()),
                Stat::new(tl("Threads to answer"), p.threads.to_string()),
            ],
        });
        let alone = !p.name.is_empty() && team.iter().filter(|q| q.name == p.name).count() == 1;
        if alone {
            people.entry(p.name.clone()).or_insert_with(|| card.clone());
        }
        people.insert(p.login.clone(), card);
    }
    Cards { mrs, people }
}
