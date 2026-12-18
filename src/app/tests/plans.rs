use super::*;
#[tokio::test]
async fn compose_poll_vote_revote_and_confirm_end_in_local_mode() {
    use chat_service::{MessageKind, Phase, PlanData, Section::Polls};
    use planning::{Field, Op, Page, Toggle, msg};
    let mut app = local().await;
    let w = app.main;
    dispatch(&mut app, Msg::Desk(Command::Info(w, 0))).await;
    assert!(matches!(
        app.desktop.panel,
        Some((_, desktop::Panel::Info(0), _))
    ));
    dispatch(&mut app, Msg::Desk(Command::Close)).await;
    assert!(app.desktop.panel.is_none());
    dispatch(&mut app, msg(Op::Open(w, 0, Polls, Page::Form))).await;
    dispatch(&mut app, msg(Op::Submit)).await;
    assert!(!app.desktop.planner.error.is_empty());
    for (field, value) in [
        (Field::Title, "Lunch?"),
        (Field::Choice(0), "Pizza"),
        (Field::Choice(1), "Ramen"),
    ] {
        dispatch(&mut app, msg(Op::Input(field, value.into()))).await;
    }
    dispatch(&mut app, msg(Op::Toggle(Toggle::Public))).await;
    dispatch(&mut app, msg(Op::Toggle(Toggle::Multi))).await;
    dispatch(&mut app, msg(Op::Submit)).await;
    assert!(app.desktop.panel.is_none());
    let MessageKind::Plan(key) = app.chats[0].entries.back().unwrap().kind.clone() else {
        panic!("missing poll")
    };
    assert_eq!(key.0, Polls);
    for choice in ["1", "2", "1"] {
        dispatch(&mut app, msg(Op::Vote(0, key.clone(), choice.into()))).await;
    }
    dispatch(
        &mut app,
        msg(Op::Open(w, 0, Polls, Page::Detail(key.1.clone()))),
    )
    .await;
    let PlanData::Poll(q) = &app.chats[0].board.items[&key].data else {
        panic!()
    };
    assert_eq!(q.selected, ["2"]);
    assert_eq!(q.options[1].count, Some(1));
    assert!(q.options[1].voters.is_empty());
    dispatch(&mut app, msg(Op::Confirm(true))).await;
    dispatch(&mut app, Msg::Escape(w)).await;
    dispatch(&mut app, msg(Op::Submit)).await;
    assert_eq!(app.chats[0].board.items[&key].state, Phase::Active);
    dispatch(&mut app, msg(Op::Confirm(true))).await;
    dispatch(&mut app, msg(Op::Submit)).await;
    dispatch(&mut app, msg(Op::Open(w, 0, Polls, Page::List))).await;
    assert_eq!(app.chats[0].board.items[&key].state, Phase::Past);
    assert!(
        app.chats[0]
            .board
            .items
            .values()
            .any(|x| x.state == Phase::Cancelled)
    );
}

#[tokio::test]
async fn calendar_loaded_occurrences_and_local_reminders() {
    use calendar::{Filter, Op, entries, msg};
    use chat_service::{Phase, PlanKey, Section};
    let mut app = local().await;
    assert!(app.chats[2].board.items.is_empty());
    dispatch(&mut app, msg(Op::Open(true))).await;
    assert!(app.chats[2].board.pending.is_empty());
    app.chats[0].unread = 1;
    let _ = app.read(0);
    assert_eq!(app.chats[0].unread, 1);
    assert!(!app.quiet(0));
    dispatch(&mut app, msg(Op::Open(false))).await;
    assert!(app.quiet(0));
    app.preview_calendar();
    let key = PlanKey(Section::Calendar, "ride".into());
    let mut copy = app.chats[0].board.items[&key].clone();
    copy.key.1 = "duplicate".into();
    app.chats[0]
        .board
        .items
        .insert(copy.key.clone(), copy.clone());
    app.chats[1].board.items.insert(copy.key.clone(), copy);
    app.chats[1].archived = true;
    let rows = entries(&app.chats);
    let weekly: Vec<_> = rows
        .iter()
        .filter(|r| r.event.series.as_deref() == Some("weekly"))
        .collect();
    assert_eq!(weekly.len(), 3);
    assert_ne!(weekly[0].event.spec.zone, weekly[1].event.spec.zone);
    assert_eq!(weekly[2].item.state, Phase::Cancelled);
    let start = weekly[0].event.spec.start;
    let occurrence = weekly[0].occurrence();
    let cal = &mut app.desktop.calendar;
    cal.filter = Filter::Unanswered;
    assert!(cal.matches(weekly[0], &app.chats[0], "me", start - 1200));
    cal.search = "no match".into();
    assert!(!cal.matches(weekly[0], &app.chats[0], "me", start - 1200));
    dispatch(&mut app, msg(Op::Series(Some((0, "weekly".into()))))).await;
    let _ = app.view(app.main);
    dispatch(&mut app, msg(Op::Remind(0, occurrence.clone()))).await;
    for t in [start - 601, start - 600, start - 599] {
        app.desktop.calendar.tick(&app.chats, t);
    }
    assert_eq!(app.desktop.calendar.alerts.len(), 1);
    dispatch(&mut app, msg(Op::Remind(0, occurrence))).await;
    app.chats[0]
        .board
        .items
        .get_mut(&PlanKey(Section::Calendar, "duplicate".into()))
        .unwrap()
        .state = Phase::Cancelled;
    app.desktop.calendar.tick(&app.chats, start - 500);
    assert!(app.desktop.calendar.reminders.is_empty());
    assert_eq!(app.desktop.calendar.alerts.len(), 1);
    dispatch(&mut app, msg(Op::Visit(0, key, true))).await;
    let f = &app.desktop.planner.form;
    assert_eq!(f.title, "Sunset trail ride");
    assert!(f.editing.is_none() && f.spec.reminders.is_empty() && f.cadence.is_none());
    assert!(!app.desktop.calendar.open);
}

#[tokio::test]
async fn calendar_rsvp_uses_source_without_switching_chats() {
    use chat_service::{PlanData, Rsvp, Section::Calendar};
    use planning::{Field, Op, Page, msg};
    let mut app = local().await;
    let w = app.main;
    dispatch(&mut app, Msg::Select(2)).await;
    for op in [
        Op::Open(w, 2, Calendar, Page::Form),
        Op::Input(Field::Title, "Dinner".into()),
        Op::Submit,
    ] {
        dispatch(&mut app, msg(op)).await;
    }
    let item = app.chats[2]
        .board
        .items
        .values()
        .find(|p| p.title == "Dinner")
        .unwrap()
        .clone();
    let key = item.key.clone();
    app.chats[0].board.items.insert(key.clone(), item.clone());
    dispatch(&mut app, Msg::Select(0)).await;
    dispatch(&mut app, calendar::msg(calendar::Op::Open(true))).await;
    dispatch(
        &mut app,
        msg(Op::Answer(2, key.clone(), Some(Rsvp::Maybe), false)),
    )
    .await;
    assert_eq!(app.current, 0);
    assert_eq!(app.chats[0].board.items[&key], item);
    let PlanData::Event(e) = &app.chats[2].board.items[&key].data else {
        panic!()
    };
    assert_eq!(e.answer(&app.active.me.id), Some(Rsvp::Maybe));
    dispatch(&mut app, calendar::msg(calendar::Op::Source(2))).await;
    assert_eq!(app.current, 2);
}

#[tokio::test]
async fn calendar_inline_rsvp_create_edit_cancel_and_reopen() {
    use chat_service::{MessageKind, Phase, PlanData, Rsvp, Section::Calendar};
    use planning::{Field, Op, Page, Toggle, msg};
    let mut app = local().await;
    let w = app.main;
    for op in [
        Op::Open(w, 0, Calendar, Page::Form),
        Op::Input(Field::Title, "Game night".into()),
        Op::Toggle(Toggle::AllDay),
        Op::Reminder(0, Some(900)),
        Op::Input(Field::Capacity, "10".into()),
        Op::Toggle(Toggle::Waitlist),
        Op::Submit,
    ] {
        dispatch(&mut app, msg(op)).await;
    }
    assert!(app.desktop.panel.is_none(), "{}", app.desktop.planner.error);
    let MessageKind::Plan(key) = app.chats[0].entries.back().unwrap().kind.clone() else {
        panic!("missing event")
    };
    for a in [
        Some(Rsvp::Declined),
        None,
        Some(Rsvp::Going),
        Some(Rsvp::Maybe),
    ] {
        dispatch(&mut app, msg(Op::Answer(0, key.clone(), a, false))).await;
        let PlanData::Event(e) = &app.chats[0].board.items[&key].data else {
            panic!()
        };
        assert_eq!(e.answer(&app.active.me.id), a);
        assert!(e.spec.all_day && e.spec.waitlist);
        assert_eq!(e.spec.reminders, [900]);
        assert!(e.spec.end > e.spec.start);
    }
    for op in [
        Op::Open(w, 0, Calendar, Page::Detail(key.1.clone())),
        Op::Edit,
        Op::Input(Field::Title, "Games and tacos".into()),
        Op::Submit,
        Op::Confirm(true),
        Op::Submit,
        Op::Open(w, 0, Calendar, Page::List),
    ] {
        dispatch(&mut app, msg(op)).await;
    }
    let v = &app.chats[0].board.items[&key];
    assert_eq!(v.title, "Games and tacos");
    assert_eq!(v.state, Phase::Cancelled);
    assert!(
        app.active
            .service
            .change_plan(
                &app.chats[0].id,
                Some(&key.1),
                chat_service::PlanChange::Respond(Some(Rsvp::Going), false)
            )
            .await
            .is_err()
    );
}
#[tokio::test]
async fn recurring_event_distinguishes_one_occurrence_from_the_series() {
    use chat_service::{Cadence, Phase, PlanData, Rsvp, Section::Calendar};
    use planning::{Field, Op, Page, Toggle, msg};
    let mut app = local().await;
    let w = app.main;
    for op in [
        Op::Open(w, 0, Calendar, Page::Form),
        Op::Input(Field::Title, "Weekly ride".into()),
        Op::Repeat(Some(Cadence::Weekly)),
        Op::Input(Field::Count, "3".into()),
        Op::Submit,
        Op::Open(w, 0, Calendar, Page::List),
    ] {
        dispatch(&mut app, msg(op)).await;
    }
    let keys = app.chats[0]
        .board
        .items
        .values()
        .filter(|p| p.title == "Weekly ride")
        .map(|p| p.key.clone())
        .collect::<Vec<_>>();
    assert_eq!(keys.len(), 3);
    dispatch(
        &mut app,
        msg(Op::Answer(0, keys[0].clone(), Some(Rsvp::Maybe), false)),
    )
    .await;
    for (i, key) in keys.iter().enumerate() {
        let PlanData::Event(e) = &app.chats[0].board.items[key].data else {
            panic!()
        };
        assert_eq!(
            e.answer(&app.active.me.id),
            Some(if i == 0 { Rsvp::Maybe } else { Rsvp::Going })
        );
    }
    dispatch(
        &mut app,
        msg(Op::Answer(0, keys[1].clone(), Some(Rsvp::Declined), true)),
    )
    .await;
    for key in &keys {
        let PlanData::Event(e) = &app.chats[0].board.items[key].data else {
            panic!()
        };
        assert_eq!(e.answer(&app.active.me.id), Some(Rsvp::Declined));
    }
    for op in [
        Op::Open(w, 0, Calendar, Page::Detail(keys[1].1.clone())),
        Op::Toggle(Toggle::Series),
        Op::Confirm(true),
        Op::Submit,
    ] {
        dispatch(&mut app, msg(op)).await;
    }
    for k in keys {
        assert_eq!(app.chats[0].board.items[&k].state, Phase::Cancelled);
    }
}
#[tokio::test]
async fn schedule_picker_back_and_reminders() {
    use planning::{Field, Op, Page, msg};
    let mut app = local().await;
    let w = app.main;
    dispatch(
        &mut app,
        msg(Op::Open(w, 0, chat_service::Section::Calendar, Page::Form)),
    )
    .await;
    let original = app.desktop.planner.form.start_day.clone();
    for op in [
        Op::Picker(Field::StartDay),
        Op::Month(true),
        Op::Dismiss,
        Op::Reminder(0, Some(900)),
        Op::Reminder(1, Some(900)),
        Op::Reminder(1, Some(3600)),
        Op::Reminder(0, None),
    ] {
        dispatch(&mut app, msg(op)).await;
    }
    assert_eq!(app.desktop.planner.form.start_day, original);
    assert_eq!(app.desktop.planner.form.spec.reminders, [3600]);
    let day = chrono::NaiveDate::from_ymd_opt(2040, 2, 29).unwrap();
    for op in [
        Op::Picker(Field::StartDay),
        Op::Day(day),
        Op::Picker(Field::StartTime),
        Op::Time(Some(23), Some(45)),
        Op::AcceptTime,
    ] {
        dispatch(&mut app, msg(op)).await;
    }
    let f = &app.desktop.planner.form;
    assert_eq!(crate::regional::REGION.parse_day(&f.start_day), Some(day));
    assert_eq!(
        crate::regional::REGION.parse_day(&f.end_day),
        day.succ_opt()
    );
}

#[tokio::test]
async fn calendar_escape_closes_filter_before_calendar() {
    use calendar::{Filter, Op, Selector, msg};
    let mut app = local().await;
    let id = app.main;
    for op in [
        Op::Open(true),
        Op::Filter(Filter::Unanswered),
        Op::Expand(Selector::Status),
    ] {
        dispatch(&mut app, msg(op)).await;
    }
    let _ = app.view(id);
    dispatch(&mut app, Msg::Escape(id)).await;
    let cal = &app.desktop.calendar;
    assert!(cal.open && cal.selector.is_none() && cal.filter == Filter::Unanswered);
    app.preview_calendar();
    let key = chat_service::PlanKey(chat_service::Section::Calendar, "ride".into());
    dispatch(&mut app, msg(Op::Expand(Selector::Event(0, key.clone())))).await;
    let _ = app.view(id);
    assert!(matches!(&app.desktop.calendar.selector,Some(Selector::Event(0,k)) if k==&key));
    dispatch(&mut app, Msg::Escape(id)).await;
    assert!(app.desktop.calendar.open && app.desktop.calendar.selector.is_none());
    dispatch(&mut app, Msg::Escape(id)).await;
    assert!(!app.desktop.calendar.open);
}
