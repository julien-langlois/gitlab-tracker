use super::*;

fn route(path: &str, _body: &str) -> String {
    match path {
        "/api/v4/users/ann/status" => {
            include_str!("../../../tests/fixtures/user-status/away.json").to_string()
        }
        "/api/v4/users/bob/status" => {
            include_str!("../../../tests/fixtures/user-status/not-set.json").to_string()
        }
        "/api/v4/users/gone/status" => NOT_FOUND.to_string(),
        _ => FORBIDDEN.to_string(),
    }
}

#[tokio::test]
async fn the_statuses_read_by_login_and_a_missing_person_is_left_out() {
    let (url, seen) = fake_gitlab(route).await;
    let logins = ["ann", "gone", "bob"].map(String::from);
    let read = user_statuses(&url, "t", &logins).await;
    let StatusRead::Read(read) = read else {
        panic!("read")
    };
    assert_eq!(read.len(), 2);
    assert_eq!(read[0].0, "ann");
    assert_eq!(read[0].1.emoji.as_deref(), Some("palm_tree"));
    assert_eq!(read[0].1.availability.as_deref(), Some("busy"));
    assert_eq!(
        read[0].1.clear_status_at.as_deref(),
        Some("2026-12-14T00:00:00.000Z")
    );
    assert_eq!(
        read[1].1,
        UserStatus {
            availability: Some("not_set".into()),
            ..UserStatus::default()
        }
    );
    assert_eq!(seen.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn a_token_without_the_permission_skips_the_whole_read() {
    let (url, seen) = fake_gitlab(route).await;
    let logins = ["eve", "ann"].map(String::from);
    assert_eq!(user_statuses(&url, "t", &logins).await, StatusRead::Refused);
    assert_eq!(seen.lock().unwrap().len(), 1, "stops at the first refusal");
}
