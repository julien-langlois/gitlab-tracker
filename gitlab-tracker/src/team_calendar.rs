//! A team calendar (an ICS link: Google Calendar, Outlook, Nextcloud…) read
//! for the Availability page. Its all-day events that name someone of the
//! project are absences; only their days are kept, never their title. The
//! link is a secret (whoever has it reads the calendar): it lives in the OS
//! keyring, per project, never in `projects.toml`. The only call this makes
//! goes to the calendar's server, not to GitLab.

use chrono::{Duration, NaiveDate};
use zeroize::Zeroizing;

/// The keyring service every link is kept under (the tokens' one).
const KEYRING_SERVICE: &str = "gitlab-tracker";

/// The largest calendar read; a bigger answer is refused.
const MAX_BYTES: usize = 5 * 1024 * 1024;

/// Why a calendar could not be read. It never holds the link.
#[derive(Debug, thiserror::Error)]
pub enum CalendarError {
    /// The keyring did not answer.
    #[error("keyring: {0}")]
    Keyring(#[from] gitlab_tracker_core::secrets::SecretStoreError),
    /// The server could not be reached, or the answer was cut.
    #[error("the calendar could not be read: {0}")]
    Http(#[source] reqwest::Error),
    /// The server answered with an error.
    #[error("the calendar's server answered {0}")]
    Status(u16),
    /// The answer is bigger than [`MAX_BYTES`].
    #[error("the calendar is bigger than 5 MiB")]
    TooBig,
    /// The answer is not an ICS calendar.
    #[error("the link does not lead to an ICS calendar")]
    NotCalendar,
}

impl From<reqwest::Error> for CalendarError {
    fn from(error: reqwest::Error) -> Self {
        // reqwest's error may hold the URL, which is the secret.
        CalendarError::Http(error.without_url())
    }
}

/// An all-day event: its days (`last` included) and the words that may name
/// someone (title, attendees, organizer), lower-cased and kept in memory only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub first: NaiveDate,
    pub last: NaiveDate,
    texts: Vec<String>,
}

/// The keyring account of a project's calendar link.
fn account(gitlab_url: &str, project_id: &str) -> String {
    format!(
        "team_calendar::{}::{}",
        gitlab_url.trim_end_matches('/'),
        project_id
    )
}

/// The project's calendar link, `None` when there is none; an error when the
/// keyring (locked, not running) cannot tell. Blocks on the keyring: off the
/// UI thread.
pub fn link(
    gitlab_url: &str,
    project_id: &str,
) -> Result<Option<Zeroizing<String>>, CalendarError> {
    kept(
        keyring::Entry::new(KEYRING_SERVICE, &account(gitlab_url, project_id))
            .and_then(|e| e.get_password()),
    )
}

/// What the keyring's answer says of the link: no entry is no link, any other
/// error is not.
fn kept(
    answer: Result<String, keyring::Error>,
) -> Result<Option<Zeroizing<String>>, CalendarError> {
    match answer.map(Zeroizing::new) {
        Ok(link) => {
            let link = Zeroizing::new(link.trim().to_string());
            Ok((!link.is_empty()).then_some(link))
        }
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(error) => Err(CalendarError::Keyring(error.into())),
    }
}

/// Keeps the project's calendar link in the keyring. Blocks.
pub fn store_link(gitlab_url: &str, project_id: &str, link: &str) -> Result<(), CalendarError> {
    Ok(gitlab_tracker_core::secrets::store_secret(
        KEYRING_SERVICE,
        &account(gitlab_url, project_id),
        link,
    )?)
}

/// Forgets the project's calendar link; one already gone is no error. Blocks.
pub fn delete_link(gitlab_url: &str, project_id: &str) -> Result<(), CalendarError> {
    Ok(gitlab_tracker_core::secrets::delete_secret(
        KEYRING_SERVICE,
        &account(gitlab_url, project_id),
    )?)
}

/// Whether `link` looks like a calendar link: http(s) or webcal.
pub fn is_link(link: &str) -> bool {
    let link = link.trim().to_ascii_lowercase();
    ["https://", "http://", "webcal://", "webcals://"]
        .iter()
        .any(|scheme| link.starts_with(scheme) && link.len() > scheme.len())
}

/// The address `link` is read at: a `webcal://` one over https.
fn address(link: &str) -> String {
    let link = link.trim();
    match link.split_once("://") {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("webcal") => format!("https://{rest}"),
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("webcals") => {
            format!("https://{rest}")
        }
        _ => link.to_string(),
    }
}

/// Whether reading `link` sends it unencrypted over the network (plain http,
/// but to this machine).
pub fn in_clear(link: &str) -> bool {
    is_link(link) && !gitlab_tracker_core::secrets::is_secure_url(&address(link))
}

/// The calendar behind `link`.
pub async fn fetch(link: &str) -> Result<String, CalendarError> {
    let url = address(link);
    if in_clear(link) {
        tracing::warn!(
            "the team calendar is read over plain http: its link can be seen on the way"
        );
    }
    let mut response = reqwest::Client::builder()
        .user_agent(concat!("gitlab-tracker/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(10))
        .timeout(std::time::Duration::from_secs(30))
        .build()?
        .get(&url)
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(CalendarError::Status(response.status().as_u16()));
    }
    if response
        .content_length()
        .is_some_and(|n| n > MAX_BYTES as u64)
    {
        return Err(CalendarError::TooBig);
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        body.extend_from_slice(&chunk);
        if body.len() > MAX_BYTES {
            return Err(CalendarError::TooBig);
        }
    }
    let text = String::from_utf8_lossy(&body).into_owned();
    if !text.contains("BEGIN:VCALENDAR") {
        return Err(CalendarError::NotCalendar);
    }
    Ok(text)
}

/// The calendar's all-day events (a timed one is a meeting, not an
/// absence; a cancelled one is left out; a repeating one counts once).
pub fn parse(ics: &str) -> Vec<Event> {
    // Lines folded by RFC 5545 go on with a space or a tab.
    let mut lines: Vec<String> = Vec::new();
    for raw in ics.lines() {
        let raw = raw.trim_end_matches('\r');
        match raw.strip_prefix([' ', '\t']) {
            Some(rest) if !lines.is_empty() => {
                if let Some(last) = lines.last_mut() {
                    last.push_str(rest);
                }
            }
            _ => lines.push(raw.to_string()),
        }
    }
    let mut events = Vec::new();
    let mut current: Option<Draft> = None;
    for line in &lines {
        let Some((head, value)) = line.split_once(':') else {
            continue;
        };
        let (name, params) = head.split_once(';').unwrap_or((head, ""));
        match (name.to_ascii_uppercase().as_str(), current.as_mut()) {
            ("BEGIN", _) if value.eq_ignore_ascii_case("VEVENT") => {
                current = Some(Draft::default())
            }
            ("END", Some(_)) if value.eq_ignore_ascii_case("VEVENT") => {
                if let Some(event) = current.take().and_then(Draft::finish) {
                    events.push(event);
                }
            }
            ("DTSTART", Some(draft)) => draft.start = all_day(value),
            ("DTEND", Some(draft)) => draft.end = all_day(value),
            ("STATUS", Some(draft)) => draft.cancelled = value.eq_ignore_ascii_case("CANCELLED"),
            ("SUMMARY", Some(draft)) => draft.texts.push(unescape(value).to_lowercase()),
            ("ATTENDEE" | "ORGANIZER", Some(draft)) => {
                let cn = params
                    .split(';')
                    .find_map(|p| p.strip_prefix("CN=").or_else(|| p.strip_prefix("cn=")))
                    .map(|cn| cn.trim_matches('"').to_lowercase());
                draft.texts.extend(cn);
                let mail = value.trim();
                let mail = mail
                    .get(..7)
                    .filter(|p| p.eq_ignore_ascii_case("mailto:"))
                    .map_or(mail, |_| &mail[7..]);
                draft.texts.push(mail.to_lowercase());
            }
            _ => {}
        }
    }
    events
}

/// An event being read.
#[derive(Default)]
struct Draft {
    start: Option<NaiveDate>,
    end: Option<NaiveDate>,
    cancelled: bool,
    texts: Vec<String>,
}

impl Draft {
    fn finish(self) -> Option<Event> {
        let first = self.start?;
        if self.cancelled {
            return None;
        }
        // DTEND is the day after the last one; without it, one day.
        let last = self
            .end
            .map(|end| end - Duration::days(1))
            .filter(|last| *last >= first)
            .unwrap_or(first);
        Some(Event {
            first,
            last,
            texts: self.texts,
        })
    }
}

/// The day of an all-day `DTSTART`/`DTEND` (`20261214`); `None` for a
/// time (`20261214T090000Z`), a meeting rather than an absence.
fn all_day(value: &str) -> Option<NaiveDate> {
    let value = value.trim();
    (value.len() == 8)
        .then(|| NaiveDate::parse_from_str(value, "%Y%m%d").ok())
        .flatten()
}

/// An ICS text value read back (`\,` `\;` `\n` `\\`).
fn unescape(value: &str) -> String {
    value
        .replace("\\n", " ")
        .replace("\\N", " ")
        .replace("\\,", ",")
        .replace("\\;", ";")
        .replace("\\\\", "\\")
}

/// Text compared without case nor accents (é → e), the separators as spaces.
fn plain(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'ç' => 'c',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ñ' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ý' | 'ÿ' => 'y',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether `words` (already plain) holds `name` (plain) as whole words.
fn holds(words: &str, name: &str) -> bool {
    !name.is_empty() && format!(" {words} ").contains(&format!(" {name} "))
}

impl Event {
    /// The people the event names, by login: their full name or their login
    /// in the title or an attendee's name, or an e-mail whose name part is
    /// their login or their name (`alex.devries@…`). `people` holds
    /// `(login, name)`.
    pub fn who<'a>(&self, people: &'a [(String, String)]) -> Vec<&'a str> {
        let texts: Vec<String> = self
            .texts
            .iter()
            .flat_map(|t| {
                let local = t.split_once('@').map(|(l, _)| plain(l));
                std::iter::once(plain(t)).chain(local)
            })
            .collect();
        people
            .iter()
            .filter(|(login, name)| {
                let (login, name) = (plain(login), plain(name));
                texts
                    .iter()
                    .any(|t| holds(t, &login) || (name.contains(' ') && holds(t, &name)))
            })
            .map(|(login, _)| login.as_str())
            .collect()
    }
}

/// The demo's team calendar: Sarah away next week, a team day, and an event
/// that names nobody of the project (dates from `today`).
pub fn demo(today: NaiveDate) -> String {
    let day = |n: i64| (today + Duration::days(n)).format("%Y%m%d").to_string();
    format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//demo//EN\r\n\
         BEGIN:VEVENT\r\nUID:1\r\nSUMMARY:Sarah Codewyn - leave\r\n\
         DTSTART;VALUE=DATE:{}\r\nDTEND;VALUE=DATE:{}\r\nEND:VEVENT\r\n\
         BEGIN:VEVENT\r\nUID:2\r\nSUMMARY:Sprint review\r\n\
         DTSTART:{}T140000Z\r\nDTEND:{}T150000Z\r\nEND:VEVENT\r\n\
         BEGIN:VEVENT\r\nUID:3\r\nSUMMARY:Off\r\nDTSTART;VALUE=DATE:{}\r\n\
         ATTENDEE;CN=Someone Else:mailto:someone@orbit-logistics.dev\r\nEND:VEVENT\r\n\
         END:VCALENDAR\r\n",
        day(5),
        day(8),
        day(1),
        day(1),
        day(2),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    const ICS: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\n\
        BEGIN:VEVENT\r\nSUMMARY:Cong\u{e9}s Ana\u{ef}s Ferr\u{e9}\r\n\
        DTSTART;VALUE=DATE:20261214\r\nDTEND;VALUE=DATE:20261219\r\nEND:VEVENT\r\n\
        BEGIN:VEVENT\r\nSUMMARY:Standup\r\nDTSTART:20261214T090000Z\r\nEND:VEVENT\r\n\
        BEGIN:VEVENT\r\nSUMMARY:Off\r\nDTSTART:20261221\r\nSTATUS:CANCELLED\r\nEND:VEVENT\r\n\
        BEGIN:VEVENT\r\nSUMMARY:Off\r\nDTSTART;VALUE=DATE:20261222\r\n\
        ATTENDEE;ROLE=REQ-PARTICIPANT;CN=\"Bob\r\n  Martin\":mailto:b.martin@example.org\r\nEND:VEVENT\r\n\
        BEGIN:VEVENT\r\nSUMMARY:RTT\r\nDTSTART;VALUE=DATE:20261223\r\n\
        ORGANIZER:mailto:cdupont@example.org\r\nEND:VEVENT\r\n\
        END:VCALENDAR\r\n";

    fn people() -> Vec<(String, String)> {
        [
            ("aferre", "Anaïs Ferré"),
            ("bmartin", "Bob Martin"),
            ("cdupont", "Claire Dupont"),
            ("ana", "Ana"),
        ]
        .iter()
        .map(|(l, n)| (l.to_string(), n.to_string()))
        .collect()
    }

    #[test]
    fn all_day_events_are_read_and_meetings_and_cancelled_ones_left_out() {
        let events = parse(ICS);
        let days: Vec<_> = events.iter().map(|e| (e.first, e.last)).collect();
        assert_eq!(
            days,
            [
                (day("2026-12-14"), day("2026-12-18")),
                (day("2026-12-22"), day("2026-12-22")),
                (day("2026-12-23"), day("2026-12-23")),
            ]
        );
    }

    #[test]
    fn an_event_names_people_by_name_without_accents_by_attendee_or_by_mail() {
        let people = people();
        let events = parse(ICS);
        // A full name in the title, accents or not; "Ana" alone is no full
        // name and "ana" is no whole word of "anais".
        assert_eq!(events[0].who(&people), ["aferre"]);
        // A folded attendee name.
        assert_eq!(events[1].who(&people), ["bmartin"]);
        // An organizer's mail whose name part is the login.
        assert_eq!(events[2].who(&people), ["cdupont"]);
    }

    #[test]
    fn the_demo_calendar_names_one_person_and_one_event_names_nobody() {
        let people = vec![("scodewyn".to_string(), "Sarah Codewyn".to_string())];
        let events = parse(&demo(day("2026-12-10")));
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].who(&people), ["scodewyn"]);
        assert_eq!(
            (events[0].first, events[0].last),
            (day("2026-12-15"), day("2026-12-17"))
        );
        assert!(events[1].who(&people).is_empty());
    }

    #[test]
    fn only_web_and_webcal_links_are_links() {
        assert!(is_link("https://calendar.example.org/x.ics"));
        assert!(is_link(" webcal://p01.icloud.com/x "));
        assert!(!is_link("https://"));
        assert!(!is_link("calendar.ics"));
    }

    #[test]
    fn a_keyring_that_does_not_answer_is_not_a_missing_link() {
        assert!(matches!(kept(Err(keyring::Error::NoEntry)), Ok(None)));
        assert!(matches!(kept(Ok("  ".into())), Ok(None)));
        let link = kept(Ok(" https://a.io/x.ics\n".into())).unwrap();
        assert_eq!(
            link.as_deref().map(String::as_str),
            Some("https://a.io/x.ics")
        );
        let locked = keyring::Error::NoStorageAccess("locked".into());
        assert!(matches!(kept(Err(locked)), Err(CalendarError::Keyring(_))));
    }

    #[test]
    fn only_plain_http_to_another_machine_is_in_clear() {
        assert!(in_clear("http://calendar.example.org/x.ics"));
        assert!(in_clear(" HTTP://calendar.example.org/x.ics "));
        for link in [
            "https://calendar.example.org/x.ics",
            "webcal://calendar.example.org/x.ics",
            "webcals://calendar.example.org/x.ics",
            "http://localhost:8080/x.ics",
            "http://",
            "",
        ] {
            assert!(!in_clear(link), "{link}");
        }
    }

    /// A one-shot local server answering `answer` to the first request.
    async fn serve(answer: &'static str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 2048];
            let _ = socket.read(&mut buf).await;
            let _ = socket.write_all(answer.as_bytes()).await;
        });
        format!("http://{addr}/team.ics")
    }

    #[tokio::test]
    async fn a_calendar_is_read_and_an_error_or_a_page_says_why_not() {
        let ok = serve("HTTP/1.1 200 OK\r\nContent-Length: 30\r\nConnection: close\r\n\r\nBEGIN:VCALENDAR\r\nEND:VCALENDAR").await;
        assert!(fetch(&ok).await.unwrap().contains("VCALENDAR"));
        let gone =
            serve("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
        assert!(matches!(
            fetch(&gone).await,
            Err(CalendarError::Status(404))
        ));
        let page =
            serve("HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\n<html>").await;
        assert!(matches!(
            fetch(&page).await,
            Err(CalendarError::NotCalendar)
        ));
    }
}
