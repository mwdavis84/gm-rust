//! Membership is always checked before a scoped search. Never cache directory rows.
use super::*;
use chat_service::campus::{Group, LIMIT, Page, Query, Settings, Student, Tab};
use std::collections::HashSet;

#[tokio::test]
async fn campus_writes_require_matching_membership_and_separate_confirmations() {
    const SCHOOL: (&str, u16, &str) = (
        "directories",
        200,
        r#"{"response":[{"id":7,"name":"Example","type":"school_directory"}]}"#,
    );
    const ME: (&str, u16, &str) = (
        "users/me",
        200,
        r#"{"response":{"id":"42","name":"Test","graduation_year":"2028","major_codes":[3702],"campus_profile_visibility":"major"}}"#,
    );
    let (s, worker) = super::tests::session_fixture(vec![
        ME,
        SCHOOL,
        ME,
        (
            r#"PUT directories/user/majors|{"codes":["5506"]}"#,
            201,
            r#"["5506"]"#,
        ),
        SCHOOL,
        ME,
        (
            r#"PUT directories/user/membership|{"graduation_year":null,"campus_profile_visibility":"hidden"}"#,
            200,
            r#"{"user_id":42,"directory_id":7,"graduation_year":null,"campus_profile_visibility":"hidden"}"#,
        ),
        SCHOOL,
        ME,
        (
            r#"PUT directories/user/membership|{"graduation_year":null,"campus_profile_visibility":"hidden"}"#,
            403,
            "{}",
        ),
        SCHOOL,
        ME,
        (
            r#"PUT directories/user/majors|{"codes":["5506"]}"#,
            202,
            r#"["5506"]"#,
        ),
        SCHOOL,
        ME,
        (
            r#"PUT directories/user/majors|{"codes":["5506"]}"#,
            500,
            "{}",
        ),
        SCHOOL,
        ME,
    ]);
    s.fetch_profile().await.unwrap();
    let old = Settings {
        year: "2028".into(),
        visibility: "major".into(),
        majors: vec!["3702".into()],
    };
    let majors = Settings {
        majors: vec!["5506".into()],
        ..old.clone()
    };
    let hidden = Settings {
        visibility: "hidden".into(),
        year: String::new(),
        ..old.clone()
    };
    assert!(
        s.save_campus("7", &old, majors.clone())
            .await
            .unwrap()
            .profile
            == Some(majors.clone())
    );
    assert!(
        s.save_campus("7", &old, hidden.clone())
            .await
            .unwrap()
            .profile
            == Some(hidden.clone())
    );
    assert!(s.save_campus("7", &old, hidden).await.is_err());
    for _ in 0..2 {
        assert!(
            s.save_campus("7", &old, majors.clone())
                .await
                .is_err_and(|e| e.contains("unconfirmed"))
        );
    }
    assert!(s.save_campus("7", &majors, old.clone()).await.is_err());
    worker.join().unwrap();
}
#[tokio::test]
async fn membership_and_each_scoped_read_are_independent() {
    const SCHOOL: (&str, u16, &str) = (
        "directories",
        200,
        r#"{"response":[{"id":7,"name":"Example","type":"school_directory"}]}"#,
    );
    let (s, server) = super::tests::session_fixture(vec![
        ("users/me", 200, r#"{"response":{"id":"42","name":"Test"}}"#),
        ("directories", 200, r#"{"response":[]}"#),
        (
            "directories",
            200,
            r#"{"type":"school_directory","id":7,"name":"Example","verified":false}"#,
        ),
        (
            "directories",
            200,
            r#"{"type":"school_directory","id":7,"name":"Example","membership_status":"pending"}"#,
        ),
        SCHOOL,
        (
            "v1/search/directories?per_page=20&from=0",
            200,
            r#"{"directories":[{"id":"1","name":"Club","directory_id":"7"},{"id":"2","name":"Other","directory_id":"8"}]}"#,
        ),
        SCHOOL,
        (
            "v1/search/directory/users?per_page=20&from=0&graduation_year=2028&majors=3702",
            200,
            r#"{"response":{"users":[
 {"id":"42","name":"Self","majors":["3702"],"graduation_year":"2028"},
 {"id":"51","campus_profile_visibility":"visible","name":"Sam","majors":[3702],"graduation_year":2028},
 {"id":"52","name":"Sam","majors":[3702],"graduation_year":2028},
 {"id":"52","hidden":true},
 {"id":"53","name":"Hidden","majors":[3702],"graduation_year":2028,"campus_profile_visibility":"hidden"},
 {"id":"54","name":"Other","majors":[3702],"graduation_year":2028,"directory_id":9},
 {"id":"55","name":"Blocked","majors":[3702],"graduation_year":2028,"blocked":true},
 {"id":"56","name":"Other year","majors":[3702],"graduation_year":2026}
 ]}}"#,
        ),
        SCHOOL,
        (
            "v1/search/directory/users?per_page=20&from=20",
            200,
            r#"{"users":[]}"#,
        ),
        SCHOOL,
        (
            "users/me",
            200,
            r#"{"response":{"id":"42","campus_profile_visibility":"hidden","major_codes":[3702],"graduation_year":"2028"}}"#,
        ),
        SCHOOL,
        ("v1/search/directories?per_page=20&from=0", 403, "{}"),
        SCHOOL,
    ]);
    s.fetch_profile().await.unwrap();
    for _ in 0..3 {
        assert!(s.directory(Query::default()).await.unwrap().is_none());
    }
    let g = s.directory(Query::default()).await.unwrap().unwrap();
    assert_eq!(g.groups.len(), 1);
    let page = s
        .directory(Query {
            school: Some(g.id),
            tab: Tab::Students,
            major: "3702".into(),
            year: "2028".into(),
            ..Default::default()
        })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(page.students.len(), 1);
    assert_eq!(page.students[0].user.id, "51");
    let empty = s
        .directory(Query {
            tab: Tab::Students,
            offset: 20,
            ..Default::default()
        })
        .await
        .unwrap()
        .unwrap();
    assert!(empty.students.is_empty() && !empty.more);
    let profile = s
        .directory(Query {
            tab: Tab::Profile,
            ..Default::default()
        })
        .await
        .unwrap()
        .unwrap();
    let saved = profile.profile.unwrap();
    assert_eq!(saved.visibility, "hidden");
    assert_eq!(saved.majors, ["3702"]);
    assert!(s.directory(Query::default()).await.is_err());
    assert!(
        s.directory(Query {
            school: Some("8".into()),
            ..Default::default()
        })
        .await
        .is_err()
    );
    server.join().unwrap();
}

fn number(v: &Value) -> Option<String> {
    let s = v
        .as_str()
        .map(String::from)
        .or_else(|| v.as_u64().map(|i| i.to_string()))?;
    numeric(&s).ok()?;
    Some(s)
}
fn codes(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(number)
        .collect()
}
fn visible(v: &Value) -> bool {
    if ["status", "membership_status", "verification_status"]
        .iter()
        .any(|k| {
            v.get(k)
                .is_some_and(|x| !matches!(x.as_str(), Some("verified" | "active" | "member")))
        })
    {
        return false;
    }

    ["hidden", "blocked", "is_hidden", "pending", "is_blocked"]
        .iter()
        .all(|k| v.get(k).is_none_or(|x| x == false))
        && ["verified", "is_verified", "visible", "is_member"]
            .iter()
            .all(|k| v.get(k).is_none_or(|x| x == true))
        && ["visibility", "campus_profile_visibility"].iter().all(|k| {
            v.get(k).is_none_or(|x| {
                x.as_str().is_some_and(|s| {
                    matches!(
                        s.to_ascii_lowercase().as_str(),
                        "visible" | "major" | "graduation_year"
                    )
                })
            })
        })
}
fn school(v: &Value) -> Result<Option<Page>, String> {
    let invalid = "Cannot confirm school membership.";
    let row = match v {
        Value::Array(list) if list.is_empty() => return Ok(None),
        Value::Array(list) if list.len() == 1 => &list[0],
        Value::Object(_) => v,
        _ => return Err(invalid.into()),
    };
    if row["type"] != "school_directory" || !visible(row) {
        return Ok(None);
    }
    Ok(Some(Page {
        id: number(&row["id"]).ok_or(invalid)?,
        school: row["name"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or(invalid)?
            .to_owned(),
        ..Default::default()
    }))
}
fn student(v: &Value, me: &str, school: &str) -> Option<Student> {
    let id = number(&v["id"])?;
    if id == me
        || !visible(v)
        || v.get("directory_id")
            .is_some_and(|x| number(x).as_deref() != Some(school))
    {
        return None;
    }
    let name = v["name"].as_str()?.trim();
    if name.is_empty() {
        return None;
    }
    Some(Student {
        user: User {
            id,
            name: name.into(),
            photo: None,
        },
        year: number(&v["graduation_year"]).unwrap_or_default(),
        majors: codes(&v["majors"]),
    })
}
impl Session {
    pub(crate) async fn save_campus(
        &self,
        id: &str,
        old: &Settings,
        new: Settings,
    ) -> Result<Page, String> {
        new.validate(old)?;
        let _guard = self.account.profile.lock().await;
        let q = Query {
            school: Some(id.into()),
            tab: Tab::Profile,
            ..Default::default()
        };
        let mut page = self
            .directory(q)
            .await?
            .ok_or("Verify membership in GroupMe.")?;
        if page.profile.as_ref() != Some(old) {
            return Err("Profile changed. Refresh before saving.".into());
        }
        let majors = old.majors != new.majors;
        let (path, body) = if majors {
            ("majors", json!({"codes":new.majors}))
        } else {
            (
                "membership",
                json!({"campus_profile_visibility":new.visibility,"graduation_year":new.year.parse::<u32>().ok()}),
            )
        };
        let unknown = "Update unconfirmed. Refresh in GroupMe.";
        let v = self
            .http
            .put(format!("{}/directories/user/{path}", self.base))
            .header("X-Access-Token", self.token.clone())
            .json(&body)
            .authed(self)
            .await
            .map_err(|_| unknown)?;
        match v.status().as_u16() {
            200 | 201 => {}
            400 | 401 | 403 | 422 => return Err("GroupMe declined the change.".into()),
            _ => return Err(unknown.into()),
        }
        let v = v.json::<Value>().await.map_err(|_| unknown)?;
        let r = v.get("response").unwrap_or(&v);
        let valid = if majors {
            r == &body["codes"]
        } else {
            number(&r["user_id"]).as_ref() == self.account.user_id.get()
                && number(&r["directory_id"]).as_deref() == Some(id)
                && r["campus_profile_visibility"] == new.visibility
                && r.get("graduation_year").is_some_and(|y| {
                    if new.year.is_empty() {
                        y.is_null() || y == ""
                    } else {
                        number(y).as_ref() == Some(&new.year)
                    }
                })
        };
        if !valid {
            return Err(unknown.into());
        }
        page.profile = Some(new);
        Ok(page)
    }
    pub(crate) async fn directory(&self, q: Query) -> Result<Option<Page>, String> {
        q.validate()?;
        let me = self.account.user_id.get().ok_or("Sign in first.")?;
        let response = self
            .http
            .get(format!("{}/directories", self.base))
            .header("X-Access-Token", self.token.clone())
            .authed(self)
            .await
            .map_err(|_| "Could not check Campus.")?;
        if response.status() == 204 {
            return Ok(None);
        }
        let value = response
            .error_for_status()
            .map_err(|_| "Campus membership unavailable. Check GroupMe.")?
            .json::<Value>()
            .await
            .map_err(|_| "Invalid school response.")?;
        let Some(mut page) = school(value.get("response").unwrap_or(&value))? else {
            return Ok(None);
        };
        if q.school.as_ref().is_some_and(|id| id != &page.id) {
            return Err("School changed. Reopen Campus.".into());
        }
        if q.tab == Tab::Profile {
            let v = self
                .get::<Value>("users/me")
                .await?
                .ok_or("Campus profile unavailable.")?;
            if v["id"] != me.as_str() {
                return Err("Account changed.".into());
            }
            if let Some(year) = v.get("graduation_year")
                && (year.is_null() || year == "" || number(year).is_some())
                && let Some(majors) = v["major_codes"].as_array()
                && majors.iter().all(|c| number(c).is_some())
                && let Some(visibility) = v["campus_profile_visibility"]
                    .as_str()
                    .filter(|s| matches!(*s, "visible" | "hidden" | "major" | "graduation_year"))
            {
                page.profile = Some(Settings {
                    year: number(year).unwrap_or_default(),
                    majors: codes(&v["major_codes"]),
                    visibility: visibility.into(),
                });
            }
            return Ok(Some(page));
        }
        let (path, key) = if q.tab == Tab::Students {
            ("directory/users", "users")
        } else {
            ("directories", "directories")
        };
        let mut request = self
            .http
            .get(format!("{}/search/{path}", self.api_host("v1")))
            .header("X-Access-Token", self.token.clone())
            .query(&[("per_page", LIMIT), ("from", q.offset)]);
        if q.tab == Tab::Students {
            for (name, s) in [("graduation_year", &q.year), ("majors", &q.major)] {
                if !s.is_empty() {
                    request = request.query(&[(name, s)]);
                }
            }
        }
        let v = request
            .authed(self)
            .await
            .map_err(|_| "Cannot reach Campus.")?
            .error_for_status()
            .map_err(|_| "GroupMe did not allow this directory search.")?
            .json::<Value>()
            .await
            .map_err(|_| "Invalid directory response.")?;
        let list = v.get("response").unwrap_or(&v)[key]
            .as_array()
            .ok_or("Directory unavailable.")?;
        page.more = list.len() >= LIMIT;
        let mut seen = HashSet::new();
        let denied: HashSet<_> = list
            .iter()
            .filter(|v| !visible(v))
            .filter_map(|v| number(&v["id"]))
            .collect();
        for v in list.iter().take(LIMIT) {
            let Some(id) = number(&v["id"]) else { continue };
            if denied.contains(&id) || !seen.insert(id) {
                continue;
            }
            if q.tab == Tab::Students {
                if let Some(s) = student(v, me, &page.id)
                    && s.matches(&q)
                {
                    page.students.push(s);
                }
            } else if number(&v["directory_id"]).as_ref() == Some(&page.id)
                && let Some(name) = v["name"].as_str()
            {
                page.groups.push(Group {
                    name: name.to_owned(),
                    description: v["description"].as_str().unwrap_or_default().into(),
                });
            }
        }
        Ok(Some(page))
    }
}
