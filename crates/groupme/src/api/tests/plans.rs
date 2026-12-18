use super::*;
const POLL_ITEM: &str = r#"{"response":{"poll":{"data":{"id":"17","owner_id":"42","subject":"Lunch","expiration":4102444800,"status":"active","options":[{"id":"1","title":"Soup","votes":2,"voter_ids":["42","56"]},{"id":"2","title":"Salad","votes":0}],"type":"multi","visibility":"anonymous"},"user_votes":["1"]}}}"#;
const EVENT_ITEM: &str = r#"{"response":{"event":{"event_id":"abc-9","creator_id":"42","name":"Show","start_at":"2099-09-03T13:00:00-04:00","end_at":"2099-09-03T14:00:00-04:00","timezone":"America/New_York","maybe_going":["42"],"going":["58"],"capacity":2,"waitlist_enabled":true}}}"#;
#[tokio::test]
async fn poll_routes_hide_anonymous_voters_and_validate_choices() {
    use chat_service::{PlanChange, PlanData, Section};
    let get = ("poll/1/17", 200, POLL_ITEM);
    let (s, worker) = fixture(vec![
        PROFILE,
        get,
        ("POST poll/1/17|{\"votes\":[\"1\",\"2\"]}", 200, POLL_ITEM),
        get,
        get,
        (
            "POST poll/1/17/end",
            200,
            r#"{"response":{"poll":{"data":{"id":"17","subject":"Lunch","expiration":4102444800,"status":"past","options":[]}}}}"#,
        ),
    ]);
    let p = s
        .change_plan(
            "1",
            Some("17"),
            PlanChange::Vote(vec!["1".into(), "2".into()]),
        )
        .await
        .unwrap()
        .unwrap();
    let PlanData::Poll(q) = p.data else { panic!() };
    assert_eq!(q.options[0].count, Some(2));
    assert!(q.options[0].voters.is_empty());
    assert_eq!(q.selected, ["1"]);
    assert!(
        s.change_plan("1", Some("17"), PlanChange::Vote(vec!["../end".into()]))
            .await
            .is_err()
    );
    assert!(s.plans("1", Section::Polls, Some("../end")).await.is_err());
    assert_eq!(
        s.change_plan("1", Some("17"), PlanChange::End)
            .await
            .unwrap()
            .unwrap()
            .state,
        chat_service::Phase::Past
    );
    worker.join().unwrap();
}
#[tokio::test]
async fn create_poll_send_single_choice_and_reject_non_owner() {
    use chat_service::PlanChange;
    let end = chrono::Utc::now().timestamp() + 86400;
    let expected = format!(
        r#"POST poll/1|{{"subject":"Coffee","options":[{{"title":"Yes"}},{{"title":"No"}}],"expiration":{end},"type":"single","visibility":"public"}}"#
    );
    let single = r#"{"response":{"poll":{"data":{"id":"11","subject":"Coffee","owner_id":"7","status":"active","expiration":4102444800,"visibility":"public","type":"single","options":[{"id":"1","title":"Yes"},{"id":"2","title":"No"}]},"user_vote":"2"}}}"#;
    let get = ("poll/1/11", 200, single);
    let (s, worker) = fixture(vec![
        PROFILE,
        GROUP,
        (expected.leak(), 201, single),
        get,
        ("POST poll/1/11/1", 200, single),
        get,
    ]);
    s.change_plan(
        "1",
        None,
        PlanChange::Ask {
            title: "Coffee".into(),
            choices: vec!["Yes".into(), "No".into()],
            end,
            public: true,
            multi: false,
        },
    )
    .await
    .unwrap();
    s.change_plan("1", Some("11"), PlanChange::Vote(vec!["1".into()]))
        .await
        .unwrap();
    assert!(
        s.change_plan("1", Some("11"), PlanChange::End)
            .await
            .unwrap_err()
            .contains("creator")
    );
    worker.join().unwrap();
}
#[tokio::test]
async fn calendar_rsvp_clear_partial_edit_and_cancel() {
    use chat_service::{Phase, PlanChange, PlanData, Rsvp};
    let get = (
        "conversations/1/events/show?event_id=abc-9",
        200,
        EVENT_ITEM,
    );
    let (s, worker) = fixture(vec![
        PROFILE,
        get,
        (
            r#"PUT v4/conversations/1/events/abc-9/rsvp|{"status":"MAYBE","apply_to_series":false}"#,
            200,
            r#"{"response":{"rsvp_status":"MAYBE"}}"#,
        ),
        get,
        get,
        (
            "DELETE conversations/1/events/rsvp/delete?event_id=abc-9",
            204,
            "",
        ),
        get,
        get,
        (
            r#"POST conversations/1/events/update?event_id=abc-9|{"name":"New name"}"#,
            200,
            EVENT_ITEM,
        ),
        get,
        (
            "DELETE conversations/1/events/delete?event_id=abc-9",
            204,
            "",
        ),
    ]);
    let p = s
        .change_plan(
            "1",
            Some("abc-9"),
            PlanChange::Respond(Some(Rsvp::Maybe), false),
        )
        .await
        .unwrap()
        .unwrap();
    let PlanData::Event(e) = p.data else { panic!() };
    assert_eq!(e.answer("42"), Some(Rsvp::Maybe));
    assert_eq!(e.going_count, 1);
    assert!(e.spec.waitlist);
    s.change_plan("1", Some("abc-9"), PlanChange::Respond(None, false))
        .await
        .unwrap();
    s.change_plan(
        "1",
        Some("abc-9"),
        PlanChange::Schedule {
            title: "New name".into(),
            spec: Box::new(e.spec),
            cover: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        s.change_plan("1", Some("abc-9"), PlanChange::Cancel(false))
            .await
            .unwrap()
            .unwrap()
            .state,
        Phase::Cancelled
    );
    worker.join().unwrap();
}
#[test]
fn system_and_attachment_references_survive_cache_roundtrip() {
    use chat_service::{MessageKind, PlanKey, Section};
    for (extra, key) in [
        (
            json!({"event":{"type":"poll.created","data":{"poll":{"id":"1234"}}}}),
            PlanKey(Section::Polls, "1234".into()),
        ),
        (
            json!({"attachments":[{"type":"event","event_id":"abc123"}]}),
            PlanKey(Section::Calendar, "abc123".into()),
        ),
    ] {
        let mut data = json!({"id":"1","created_at":1234,"system":true});
        data.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let post: Post = serde_json::from_value(data).unwrap();
        let cached: Post = serde_json::from_value(serde_json::to_value(post).unwrap()).unwrap();
        assert_eq!(
            cached.message("42", &Icon::default()).kind,
            MessageKind::Plan(key)
        );
    }
}
#[tokio::test]
async fn calendar_create_includes_recurrence_reminders_and_offset() {
    use chat_service::{Cadence, EventSpec, PlanChange};
    use chrono::{Local, TimeZone};
    let start = Local
        .with_ymd_and_hms(2099, 9, 3, 13, 0, 0)
        .single()
        .unwrap();
    let end = start + chrono::Duration::hours(1);
    let until = Local
        .with_ymd_and_hms(2099, 9, 17, 23, 59, 59)
        .single()
        .unwrap()
        .to_utc();
    let rule = format!(
        "FREQ=WEEKLY;BYDAY=TH;UNTIL={}",
        until.format("%Y%m%dT%H%M%SZ")
    );
    let body = json!({"name":"Show","start_at":start.to_rfc3339(),"end_at":end.to_rfc3339(),"is_all_day":false,
        "timezone":"America/New_York","reminders":[900,86400],"scheduled_call":true,"rrule":rule});
    let expected = format!("POST conversations/1/events/create|{body}");
    let (s, worker) = fixture(vec![PROFILE, GROUP, (expected.leak(), 201, EVENT_ITEM)]);
    let spec = EventSpec {
        start: start.timestamp(),
        end: end.timestamp(),
        zone: "America/New_York".into(),
        reminders: vec![900, 86400],
        call: true,
        repeat: Some((Cadence::Weekly, 3)),
        ..Default::default()
    };
    let created = s
        .change_plan(
            "1",
            None,
            PlanChange::Schedule {
                title: "Show".into(),
                spec: Box::new(spec),
                cover: None,
            },
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(created.key.1, "abc-9");
    worker.join().unwrap();
}
