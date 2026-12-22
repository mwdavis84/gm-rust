use super::*;

impl App {
    #[cfg(test)]
    pub fn boot(
        active: Account,
        list: Vec<Conversation>,
        connect: Option<Connect>,
    ) -> (Self, Task<Msg>) {
        Self::boot_with(active, list, connect, None)
    }
    /// Boot, then reopen a remembered sign-in when starting signed out. The
    /// welcome screen stays up, busy, until GroupMe answers.
    pub fn boot_with(
        active: Account,
        mut list: Vec<Conversation>,
        connect: Option<Connect>,
        reopen: Option<Reopen>,
    ) -> (Self, Task<Msg>) {
        if cfg!(debug_assertions)
            && std::env::args().any(|a| a == "--local")
            && std::env::args().any(|a| a == "--voice-dm")
            && let Some(i) = list.iter().position(|c| c.kind == Kind::Direct)
        {
            list.swap(0, i);
        }
        let mut initial = settings(true);
        let preferences = crate::preferences::Preferences::load(&mut initial);
        if cfg!(debug_assertions) && std::env::args().any(|s| s == "--narrow") {
            initial.size = initial.min_size.unwrap();
        }
        if cfg!(debug_assertions) && std::env::args().any(|s| s == "--wide") {
            initial.size = (1250., 690.).into();
        }
        if cfg!(debug_assertions) && std::env::args().any(|s| s == "--compact") {
            initial.size = (600., 560.).into();
        }
        let look = preferences
            .as_ref()
            .map(|p| p.appearance)
            .unwrap_or_default();
        if let Some(min) = &mut initial.min_size {
            min.width *= look.zoom();
            min.height *= look.zoom();
        }
        let compact_header = initial.size.width < 805.;
        let wide = initial.size.width >= 1200.;
        let narrow = initial.size.width < 600.;
        let (main, open) = branding::open(initial);
        let capture = cfg!(debug_assertions) && std::env::args().any(|s| s == "--preview");
        let show = (capture && !std::env::args().any(|s| s == "--empty"))
            || std::env::args().any(|s| s == "--bench-ui");
        let mut app = Self {
            startup_invite: std::env::args()
                .skip(1)
                .find_map(|a| invites::Link::parse(&a)),
            confirm_logout: false,
            welcome: active.me.id.is_empty(),
            legal: None,
            agreed: false,
            desktop: Desktop {
                open: show && !list.is_empty(),
                narrow,
                wide,
                compact_header,
                notifier: (!cfg!(test) && !capture && connect.is_some()).then(|| {
                    crate::notifications::Queue::new(crate::notifications::Native::default())
                }),
                ..Default::default()
            },
            fx: Default::default(),
            layers: Default::default(),
            pool: Pool::default(),
            scales: HashMap::new(),
            picker: None,
            pack: 0,
            packs: vec![],
            catalog_pending: false,
            sidebar: Sidebar {
                offset: 0.,
                height: 760.,
            },
            benchmark: crate::benchmark::Benchmark::configure(&mut list),
            main,
            windows: HashMap::new(),
            current: 0,
            look,
            system_dark: true,
            theme_override: preferences.as_ref().and_then(|p| p.dark),
            dark: preferences
                .as_ref()
                .and_then(|p| p.dark)
                .unwrap_or_else(|| !std::env::args().any(|s| s == "--light")),
            organization: organization::Organization::load(preferences.is_some()),
            preferences,
            chats: list
                .into_iter()
                .map(|c| Chat::from_info(c, &active.me.id))
                .collect(),
            search: String::new(),
            busy: false,
            status: String::new(),
            active,
            pending: None,
            connect,
            epoch: 0,
            previous: None,
        };
        app.organization.activate(&app.active.me.id, &app.chats);
        if capture
            && std::env::args().any(|s| s == "--local")
            && std::env::args().any(|s| s == "--powerups")
        {
            for (entry, body) in app
                .chats
                .iter_mut()
                .skip(1)
                .filter_map(|c| c.entries.back_mut())
                .zip([":gm_0_0:", "Great :gm_0_1::gm_0_0: view!"])
            {
                entry.body = body.into();
            }
        }
        if capture && std::env::args().any(|s| s == "--inbox") && app.chats.len() > 4 {
            use organization::Change;
            app.chats[4].draft = "See you tomorrow".into();
            for (i, change) in [(4, Change::Pin), (1, Change::Archive), (0, Change::Pin)] {
                app.organization.menu = Some((i, iced::Point::new(128., 234.)));
                let _ = app.organize(change);
            }
            if std::env::args().any(|s| s == "--options") {
                app.organization.menu = Some((0, iced::Point::new(128., 234.)));
            }
        }
        let capture_delay = if capture
            && std::env::args().any(|a| {
                matches!(
                    a.as_str(),
                    "--discover"
                        | "--moderation"
                        | "--profile"
                        | "--requests"
                        | "--admission"
                        | "--members"
                        | "--new-group"
                        | "--new-chat"
                        | "--request-queue"
                        | "--inbox-tools"
                )
            }) {
            2000
        } else {
            600
        };
        let task = open.then(move |id| {
            if capture {
                Task::perform(
                    tokio::time::sleep(std::time::Duration::from_millis(
                        if std::env::args()
                            .any(|s| matches!(s.as_str(), "--video-test" | "--trim-test" | "--pin"))
                        {
                            3100
                        } else if std::env::args().any(|s| s == "--invitation") {
                            1800
                        } else {
                            capture_delay
                        },
                    )),
                    |_| Msg::Capture,
                )
            } else {
                window::scale_factor(id).map(move |s| Msg::Scale(id, s))
            }
        });
        let mode = if app.preferences.is_some() {
            iced::system::theme().map(appearance::system)
        } else {
            Task::none()
        };
        if capture
            && std::env::args().any(|s| s == "--local")
            && std::env::args().any(|s| s == "--appearance")
            && !app.chats.is_empty()
        {
            app.preview_appearance();
        }
        let task = Task::batch([task, mode]);
        if capture && std::env::args().any(|a| a == "--catch-up") && !app.chats.is_empty() {
            app.chats[0].unread = 3;
            app.desktop
                .seeking
                .insert(main, (0, desktop::Target::Unread));
        }
        if capture
            && std::env::args().any(|a| a == "--topic-chat")
            && let Some(i) = app.chats.iter().position(|c| {
                c.topic
                    .as_ref()
                    .is_some_and(|t| t.access == chat_service::TopicAccess::Admins)
                    && c.name.starts_with("Pick-up")
            })
        {
            app.current = i;
        }
        let load = if !app.desktop.open {
            Task::none()
        } else {
            Task::batch([app.refresh(app.current), app.roster(app.current)])
        };
        let load = if capture
            && std::env::args().any(|s| s == "--local")
            && std::env::args().any(|s| s == "--moderation")
            && let Some(e) = app.chats.get(app.current).and_then(|c| c.entries.back())
        {
            // Wait for both the history and the permission snapshot.
            load.chain(Task::done(if std::env::args().any(|s| s == "--review") {
                Msg::Desk(Command::DeleteAndKick(main, app.current, e.id.clone()))
            } else {
                Msg::MenuAt(main, e.id.clone(), iced::Point::new(560., 320.))
            }))
        } else {
            load
        };
        let tab = if capture
            && std::env::args().any(|s| s == "--local")
            && std::env::args().any(|s| s == "--new-group")
        {
            let open = app.create_group(creation::Op::Open);
            if std::env::args().any(|s| s == "--named") {
                use creation::Op;
                let mut task = open.chain(Task::done(Msg::CreateGroup(Op::Name(
                    "Weekend hikers".into(),
                ))));
                if std::env::args().any(|s| s == "--setup") {
                    for op in [Op::Customize, Op::Discover, Op::Approve] {
                        task = task.chain(Task::done(Msg::CreateGroup(op)));
                    }
                }
                if std::env::args().any(|s| s == "--add-people") {
                    task = task.chain(Task::done(Msg::CreateGroup(Op::Submit)));
                }
                task
            } else {
                open
            }
        } else if capture && std::env::args().any(|s| s == "--request-queue") {
            app.request_action(requests::Op::Open)
        } else if capture && std::env::args().any(|s| s == "--inbox-tools") {
            app.desktop_action(Command::Tools)
        } else if capture && std::env::args().any(|s| s == "--former-groups") {
            let task = app.update(Msg::Former(former::Op::Open));
            if std::env::args().any(|s| s == "--review") {
                task.chain(Task::done(Msg::Former(former::Op::Review(Some(
                    "past-0".into(),
                )))))
            } else {
                task
            }
        } else if capture && std::env::args().any(|s| s == "--tab") {
            Task::perform(
                tokio::time::sleep(std::time::Duration::from_millis(300)),
                move |_| Msg::Tab(main, false),
            )
        } else {
            Task::none()
        };
        if capture
            && std::env::args().any(|s| s == "--local")
            && std::env::args().any(|s| s == "--my-calendar")
            && app.chats.len() > 2
        {
            app.preview_calendar();
        }
        let preview = if capture
            && std::env::args().any(|a| a == "--local")
            && std::env::args().any(|a| a == "--discover")
        {
            app.discover(discovery::Op::Open)
        } else if capture && std::env::args().any(|s| s == "--picker") {
            app.update(Msg::Picker(main, None))
        } else if capture
            && std::env::args().any(|s| s == "--local")
            && std::env::args().any(|s| s == "--campus")
        {
            let tab = if std::env::args().any(|s| s == "--school-profile") {
                chat_service::campus::Tab::Profile
            } else if std::env::args().any(|s| s == "--students") {
                chat_service::campus::Tab::Students
            } else {
                chat_service::campus::Tab::Groups
            };
            app.campus(campus::Op::Browse(tab))
        } else if capture
            && std::env::args().any(|s| s == "--local")
            && std::env::args().any(|s| s == "--new-chat")
        {
            app.desktop.open = !app.desktop.narrow;
            window::size(main).map(|_| Msg::Desk(Command::NewChat))
        } else if capture && std::env::args().any(|s| s == "--new-dm") {
            let load = app.update(Msg::Recipient(recipient::Edit::Open));
            if std::env::args().any(|s| s == "--dm-group") {
                Task::batch([
                    load,
                    app.update(Msg::Recipient(recipient::Edit::Browse(
                        recipient::Source::Roster(0),
                    ))),
                ])
            } else {
                load
            }
        } else {
            Task::none()
        };
        if capture && std::env::args().any(|a| a == "--alerts") {
            let chat = std::env::args().any(|a| a == "--chat-alerts").then_some(0);
            let _ = app.alert_settings(alerts::Edit::Open(chat));
            let _ = app.alert_settings(alerts::Edit::Preview(alerts::Preview::Private));
            let _ = app.alert_settings(alerts::Edit::Start(
                crate::regional::REGION.time(chrono::NaiveTime::from_hms_opt(22, 0, 0).unwrap()),
            ));
            let _ = app.alert_settings(alerts::Edit::End(
                crate::regional::REGION.time(chrono::NaiveTime::from_hms_opt(7, 0, 0).unwrap()),
            ));
            if chat.is_some() {
                let _ = app.alert_settings(alerts::Edit::Mode(alerts::Mode::Direct));
            }
            if std::env::args().any(|a| a == "--show-choices") {
                let _ = app.alert_settings(alerts::Edit::Expand(alerts::Selector::Delivery));
            }
        }
        let extra = if capture && std::env::args().any(|s| s == "--unread" || s == "--history") {
            Task::perform(
                tokio::time::sleep(std::time::Duration::from_millis(100)),
                |_| Msg::BenchScroll("thread", 330.),
            )
        } else if capture && std::env::args().any(|s| s == "--account") {
            let _ = app.update(Msg::AccountEdit(profile::Edit::Open));
            if std::env::args().any(|s| s == "--local")
                && std::env::args().any(|s| s == "--details")
            {
                app.update(profile::details::msg(profile::details::Op::Open(
                    std::env::args().any(|s| s == "--share-profile"),
                )))
            } else if std::env::args().any(|s| s == "--changed") {
                app.desktop.account.photo = Some(Media::Encoded(
                    "fixture-account".into(),
                    Bytes::from_static(include_bytes!("../../assets/branding/app-icon-128.png")),
                ));
                app.update(Msg::AccountEdit(profile::Edit::Name("Jamie Morgan".into())))
            } else {
                Task::none()
            }
        } else if capture
            && std::env::args().any(|s| s == "--local")
            && std::env::args().any(|s| s == "--pin-sync")
        {
            app.desktop.open = !app.desktop.narrow;
            if std::env::args().any(|s| s == "--unpin") {
                app.organization.menu = Some((4, iced::Point::new(128., 234.)));
                let _ = app.organize(organization::Change::Pin);
            }
            app.organize(organization::Change::ComparePins)
        } else if capture && std::env::args().any(|s| s == "--wrap") {
            let line = "A message with several lines of text :gm_0_0: and a longer thought that wraps around. ";
            let _ = app.update(Msg::Draft(0, line.repeat(5)));
            focus_at(0, false, compose::Display::new(&app.chats[0].draft).len())
        } else if capture
            && !app.chats.is_empty()
            && std::env::args().any(|a| a == "--local")
            && std::env::args().any(|a| a == "--message-pins")
        {
            app.pin_messages(if std::env::args().any(|a| a == "--list-pins") {
                message_pins::Op::Open(main, 0)
            } else {
                message_pins::Op::Refresh(0)
            })
        } else if capture && std::env::args().any(|s| s == "--emoji") {
            app.update(Msg::Draft(0, ":gm_0_0:".into()))
        } else if capture && std::env::args().any(|s| s == "--gallery") {
            let task = app.update(Msg::View(viewer::Action::Gallery(main)));
            if std::env::args().any(|s| s == "--files") {
                let _ = app.update(Msg::View(viewer::Action::Files(
                    main,
                    Some(if std::env::args().any(|s| s == "--filtered") {
                        "route".into()
                    } else {
                        String::new()
                    }),
                )));
            }
            task
        } else if capture
            && std::env::args().any(|s| s == "--photo-editor")
            && std::env::args().any(|s| s == "--local")
            && !app.chats.is_empty()
        {
            app.preview_editor()
        } else if capture && std::env::args().any(|s| s == "--cards") {
            if let Some(art) = app.chats[0].avatar {
                app.chats[0].attachments = vec![Media::Illustration(art); 3]
            }
            app.update(Msg::Draft(
                0,
                "Sunrise :gm_0_0: on the ridge :gm_0_1: @ma".into(),
            ))
        } else {
            Task::none()
        };
        let resume = match reopen {
            Some(reopen) if app.welcome && !capture => {
                app.busy = true;
                app.status = "Signing in…".into();
                Task::perform(reopen(), Msg::Resumed)
            }
            _ => Task::none(),
        };
        let invitation = if capture
            && std::env::args().any(|a| a == "--local")
            && std::env::args().any(|a| a == "--invitation")
        {
            if std::env::args().any(|a| a == "--share") {
                app.invite(invites::Op::Share(0))
            } else {
                app.invite(invites::Op::Open(invites::Link::parse(
                    "https://groupme.com/join_group/900002/FixtureOnly",
                )))
            }
        } else {
            app.open_startup_invite()
        };
        let requests = app.refresh_requests();
        (
            app,
            Task::batch([
                task, load, preview, extra, tab, resume, invitation, requests,
            ]),
        )
    }
}
