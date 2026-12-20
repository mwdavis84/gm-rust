use super::*;
impl Default for LocalService {
    fn default() -> Self {
        let me = user("Jamie Taylor");
        let now = Utc::now().timestamp();
        let line = |name: &str, ago: i64, body: &str| Message {
            edited: None,
            source_guid: None,
            place: None,
            other_attachment: false,
            kind: MessageKind::Normal,
            reply: None,
            links: vec![],
            voice_notes: vec![],
            id: format!("seed-{ago}"),
            author: user(name),
            timestamp: now - 60 * ago,
            body: body.into(),
            media: None,
            reactions: vec![],
            mentions: vec![],
            extra_images: vec![],
        };
        let mut photo = line(
            "Maya Chen",
            6,
            "Made a little print of the view from last time.",
        );
        photo.media = Some(Media::Illustration(include_bytes!("../assets/ridge.svg")));
        photo.reactions = vec![
            Reaction {
                icon: Icon::default(),
                count: 3,
                mine: true,
                users: vec![me.id.clone(), user("Maya Chen").id, user("Noah Reed").id],
            },
            Reaction {
                icon: Icon::Unicode("🔥".into()),
                count: 2,
                mine: false,
                users: vec![user("Jules Rivera").id, user("Sam").id],
            },
        ];
        let trail = vec![
            line(
                "Noah Reed",
                18,
                "Are we still on for the ridge on Saturday?",
            ),
            line(
                &me.name,
                15,
                "Absolutely. Early start so we catch the sunrise?",
            ),
            photo,
            line("Noah Reed", 3, "Love those colors. I’ll bring the coffee."),
            line("Maya Chen", 0, "Meet at the trailhead at 6?"),
        ];
        let group = |count| Kind::Group {
            members: Some(count),
        };
        let mut threads: Vec<_> = [
            ("Blue Ridge Crew", group(8), trail, 0),
            (
                "Jules Rivera",
                Kind::Direct,
                vec![line("Jules Rivera", 24, "I found those concert tickets!")],
                2,
            ),
            (
                "Family",
                group(6),
                vec![line("Chris", 48, "Sunday lunch at our place?")],
                0,
            ),
            (
                "Pick-up Soccer",
                group(16),
                vec![line("Sam", 72, "Field 2 is open tonight.")],
                3,
            ),
            (
                "Maya Chen",
                Kind::Direct,
                vec![line("Maya Chen", 1440, "Just sent you the final version.")],
                0,
            ),
            (
                "Film Club",
                group(12),
                vec![line("Alex", 1450, "Let’s do the 7:30 showing.")],
                0,
            ),
            (
                "Noah Reed",
                Kind::Direct,
                vec![line(&me.name, 2880, "Thanks for the ride!")],
                0,
            ),
            (
                "Coffee Run",
                group(4),
                vec![line("Jules", 4320, "The new place has a patio.")],
                0,
            ),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (name, kind, messages, unread))| Thread {
            group: None,
            plans: vec![],
            former: vec![],
            info: Conversation {
                peer: (kind == Kind::Direct).then(|| user(name).id),
                id: if i == 0 {
                    "900001".to_owned()
                } else {
                    format!("local-{i}")
                },
                name: name.into(),
                kind,
                unread,
                photo: None,
                default_reaction: Icon::default(),
                avatar: (i == 0).then_some(include_bytes!("../assets/trail.svg").as_slice()),
                latest: None,
            },
            messages,
        })
        .collect();
        for n in 8..72 {
            let mut info = threads[3].info.clone();
            info.id = format!("local-{n}");
            info.name = format!(
                "{} · {}",
                [
                    "Weekend walks",
                    "Reading group",
                    "Travel plans",
                    "Neighbors",
                    "Sketch club"
                ][n % 5],
                n
            );
            info.unread = 0;
            threads.push(Thread {
                group: None,
                plans: vec![],
                former: vec![],
                info,
                messages: vec![line(
                    "Alex",
                    5000 + n as i64,
                    "Will everyone be around next week?",
                )],
            });
        }
        for (i, t) in threads.iter_mut().enumerate() {
            let start = (now - t.messages[0].timestamp) / 60;
            let mut past:Vec<_>=(1..=if i==0 {2000} else {80}).rev().map(|n|{
                let (name,body)=match n%6 {
                  0=>("Alex","What time should we meet?"),
                  1=>("Noah Reed","See you there!"),
                  2=>("Maya Chen","I’ll send the details this afternoon. We have a few options if the weather changes, so let me know what works best for you."),
                  3=>(&*me.name,"I can make it a little earlier if that helps."),
                  4=>("Sam","Sounds great to me."),
                  _=>("Jules","How about Saturday morning?"),
                };
                line(name,start+n*11,body)
            }).collect();
            if i < 2 {
                for (offset, file) in [(43, "route"), (57, "packing"), (66, "expired")] {
                    let n = past.len() - offset;
                    past[n].media = Some(Media::File {
                        source: FileSource::Remote(file.into()),
                        name: "Attachment".into(),
                        size: 0,
                    });
                }
                if i == 1 {
                    past[10].media =
                        Some(Media::Illustration(include_bytes!("../assets/trail.svg")));
                }
            }
            if i == 0 {
                for (n, m) in past.iter_mut().enumerate().step_by(18) {
                    m.media = Some(Media::Illustration(if n % 36 == 0 {
                        include_bytes!("../assets/ridge.svg")
                    } else {
                        include_bytes!("../assets/trail.svg")
                    }));
                }
            }
            if i == 0 {
                // An illustrated caption beyond the first page for history search.
                past[1944].body = "Look for the stone bridge on the ridge trail.".into();
            }
            past.append(&mut t.messages);
            if t.info.kind == Kind::Direct {
                for m in &mut past {
                    if m.author.id != me.id {
                        m.author = user(&t.info.name)
                    }
                }
            }
            if t.info.kind != Kind::Direct {
                let mut users = vec![me.clone()];
                for m in past.iter().rev() {
                    if !users.iter().any(|u| u.id == m.author.id) {
                        users.push(m.author.clone())
                    }
                    for uid in m.reactions.iter().flat_map(|r| &r.users) {
                        if let Some(name) = uid.strip_prefix("local:")
                            && !users.iter().any(|u| &u.id == uid)
                        {
                            users.push(user(name))
                        }
                    }
                }
                let owner = if i == 0 { 0 } else { 1 };
                let members = users
                    .into_iter()
                    .enumerate()
                    .map(|(j, user)| Member {
                        id: format!("m{i}-{j}"),
                        user,
                        role: if j == owner {
                            Role::Owner
                        } else if (i == 0 && j == 1) || (i == 2 && j == 0) {
                            Role::Admin
                        } else {
                            Role::Member
                        },
                        status: Status::Active,
                    })
                    .collect();
                t.group = Some(GroupInfo {
                    admin_delete: true,
                    self_delete: Some(true),
                    share_url: (i == 0)
                        .then(|| "https://groupme.com/join_group/900001/FixtureOnly".to_owned()),
                    name: t.info.name.clone(),
                    topic: if i == 0 {
                        "Trail plans, photos and weekend meetups".into()
                    } else {
                        String::new()
                    },
                    members,
                    admission: Admission {
                        searchable: Some(i == 2),
                        approval: Some(i == 0),
                        ask: Some(i == 0),
                        question: "What’s your favorite trail?".into(),
                        campus: false,
                    },
                    limit: Some(500),
                    locations: vec!["Asheville, NC".into()],
                    category: Some("Outdoors".into()),
                    actionable_requests: Some(if i == 0 {
                        vec![
                            JoinRequest {
                                membership: "pending-a".into(),
                                user: user("Erin Jones"),
                                answer: Some("I love the views from Craggy Pinnacle.".into()),
                                mutuals: Some(2),
                            },
                            JoinRequest {
                                membership: "pending-b".into(),
                                user: user("Lee Taylor"),
                                answer: Some("Looking for new routes near Asheville.".into()),
                                mutuals: Some(0),
                            },
                        ]
                    } else {
                        vec![]
                    }),
                    open: i % 3 == 0,
                    ..Default::default()
                });
                t.former = vec![
                    Member {
                        id: "past-1".into(),
                        user: user("Morgan Park"),
                        role: Role::Member,
                        status: Status::Left,
                    },
                    Member {
                        id: "past-2".into(),
                        user: user("Riley Adams"),
                        role: Role::Member,
                        status: Status::Banned,
                    },
                ];
                if i == 0 {
                    for (m, name) in past
                        .iter_mut()
                        .rev()
                        .skip(7)
                        .take(3)
                        .zip(["Sam", "Alex", "Jules"])
                    {
                        m.author = user("GroupMe");
                        m.body = format!("{name} joined the group");
                        m.kind = MessageKind::Joined;
                        m.media = None;
                    }
                }
            }
            if i == 0 {
                t.plans = plans::seed(&me, &mut past);
            }
            if i < 2 {
                let last = past.len() - 1;
                let index =
                    if cfg!(debug_assertions) && std::env::args().any(|a| a == "--voice-notes") {
                        last
                    } else {
                        last - 12
                    };
                let note = &mut past[index];
                note.body.clear();
                note.other_attachment = true;
                note.voice_notes.push(VoiceNote {
                    seconds: Some(3),
                    peaks: vec![
                        10, 24, 38, 65, 40, 19, 47, 79, 100, 75, 50, 28, 12, 22, 51, 33, 71, 54,
                        32, 66, 93, 77, 50, 24, 18, 40, 65, 57, 34, 19, 12, 5,
                    ],
                    audio: Some("fixture:voice".into()),
                    transcript_link: i == 0,
                });
                if index == last {
                    let missing = &mut past[last - 1];
                    missing.body.clear();
                    missing.other_attachment = true;
                    missing.voice_notes.push(VoiceNote::default());
                }
            }
            t.messages = past;
        }
        // Same label, independent destinations, read markers and parent permissions.
        for (index, parent, name, access) in [
            (68, 0, "Weekend plans", TopicAccess::Members),
            (69, 0, "Ride share", TopicAccess::Members),
            (70, 0, "Trail notices", TopicAccess::Admins),
            (71, 3, "Weekend plans", TopicAccess::Admins),
        ] {
            let parent_id = threads[parent].info.id.clone();
            let parent_name = threads[parent].info.name.clone();
            let t = &mut threads[index];
            t.info.kind = Kind::Topic(Topic {
                parent: parent_id,
                name: name.into(),
                access,
            });
            t.info.name = format!("{parent_name} › {name}");
            t.info.unread = if index == 68 { 2 } else { 1 };
            t.messages.last_mut().unwrap().body =
                format!("{parent_name} · {name} starts Saturday at 9.");
        }
        threads[2].info.default_reaction = Icon::Unicode("👍".into());
        let past_groups = [
            ("Book exchange", Eligibility::Left),
            ("Neighborhood walks", Eligibility::Pending),
            ("City volunteers", Eligibility::Removed),
            ("Summer league", Eligibility::Unavailable),
            ("Alumni network", Eligibility::Left),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (name, eligibility))| {
            let id = format!("past-{i}");
            let mut thread = threads[2].clone();
            thread.messages.clear();
            thread.plans.clear();
            thread.info.id = id.clone();
            thread.info.name = name.into();
            thread.info.unread = 0;
            thread.info.latest = None;
            let group = thread.group.as_mut().unwrap();
            group.name = name.into();
            group.topic.clear();
            (
                FormerGroup {
                    id,
                    name: name.into(),
                    eligibility,
                },
                thread,
            )
        })
        .collect();
        Self {
            outgoing: std::sync::Mutex::new(std::collections::BTreeMap::from([(
                "fixture-2".to_owned(),
                ("Neighborhood garden".to_owned(), String::new()),
            )])),
            featured_group: threads[0].info.id.clone(),
            user_id: me.id.clone(),
            pinned: Mutex::new(std::collections::HashMap::from([(
                threads[0].info.id.clone(),
                vec![
                    "seed-0".into(),
                    threads[0].messages[1940].id.clone(),
                    "removed".into(),
                ],
            )])),
            me: Mutex::new(me),
            group_counter: Default::default(),
            link_counter: Default::default(),
            showcase: Mutex::new(Showcase {
                can_toggle: true,
                bio: Some("Weekend hikes, trail maps and strong coffee.".into()),
                song: Some("https://open.spotify.com/track/1234567890123456789012".into()),
                gallery: Some(vec![
                    Media::Illustration(include_bytes!("../assets/ridge.svg")),
                    Media::Illustration(include_bytes!("../assets/trail.svg")),
                    Media::Illustration(include_bytes!("../assets/camp.svg")),
                ]),
                interest_count: Some(3),
                share: Some("https://groupme.com/contact/000000/FixtureOnly".into()),
            }),
            campus_profile: Mutex::new(campus::Settings {
                year: "2028".into(),
                majors: vec!["3702".into()],
                visibility: "major".into(),
            }),
            chat_pins: Mutex::new(vec![
                "local-4".into(),
                "unseen".into(),
                threads[0].info.id.clone(),
                "local-2".into(),
            ]),
            threads: Mutex::new(threads),
            blocked: Default::default(),
            photos: Default::default(),
            past_groups: Mutex::new(past_groups),
        }
    }
}
