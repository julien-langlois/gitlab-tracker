use super::*;

#[tokio::test]
async fn every_mr_lands_in_one_stage_by_its_branches() {
    let app = crate::demo::demo_app(crate::config::AppConfig::default()).await;
    let (from, to) = ("staging", "production");
    for r in rows(&app, from, to) {
        let arrived = |p: Option<BranchPresence>| p.is_some_and(|p| !p.is_missing());
        match r.stage {
            Stage::Done => assert!(arrived(r.on_to), "!{}", r.id),
            Stage::Ready => assert!(arrived(r.on_from) && !arrived(r.on_to), "!{}", r.id),
            Stage::Upstream => assert!(!arrived(r.on_from) && !arrived(r.on_to), "!{}", r.id),
        }
        // Only what is not on the first branch yet says what holds it.
        if r.stage != Stage::Upstream {
            assert!(r.blockers.is_empty());
        }
    }
}

#[test]
fn a_status_reads_in_sentence_case_with_its_acronyms() {
    assert_eq!(sentence_case("CHANGES REQ."), "Changes req.");
    assert_eq!(sentence_case("CI RUNNING"), "CI running");
    assert_eq!(sentence_case("CI MUST PASS"), "CI must pass");
    assert_eq!(sentence_case("SYNC FAILED"), "Sync failed");
    assert_eq!(sentence_case(""), "");
}

#[tokio::test]
async fn the_promotion_says_what_it_completes() {
    let app = crate::demo::demo_app(crate::config::AppConfig::default()).await;
    let all = rows(&app, "staging", "production");
    let ready: Vec<&Row> = all.iter().filter(|r| r.stage == Stage::Ready).collect();
    let done = completes(&app, &ready, "production");
    // The v2.4.0 milestone moves forward by the three ready MRs.
    let step = done.milestones.iter().find(|m| m.name.contains("v2.4.0"));
    assert!(
        step.is_some_and(|m| m.after == ready.len() + 5 && m.after - m.before == ready.len()),
        "{:?}",
        done.milestones
    );
    // #4310's only MR goes: the ticket is all there. #4188 keeps !214 open.
    let ids: Vec<&str> = done.tickets.iter().map(|t| t.id.as_str()).collect();
    assert!(ids.contains(&"4310"), "{ids:?}");
    assert!(!ids.contains(&"4188"), "{ids:?}");
    // Nothing picked, nothing completed.
    assert!(completes(&app, &[], "production").is_empty());
}
