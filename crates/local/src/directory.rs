use super::*;
impl LocalService {
    pub(super) fn save_campus(
        &self,
        school: &str,
        old: &campus::Settings,
        new: campus::Settings,
    ) -> Result<campus::Page> {
        new.validate(old)?;
        {
            let mut value = self.campus_profile.lock().unwrap();
            if school != "school-1" || &*value != old {
                return Err("Profile changed. Refresh Campus.".into());
            }
            *value = new;
        }
        self.campus_page(campus::Query {
            tab: campus::Tab::Profile,
            ..Default::default()
        })?
        .ok_or("Campus unavailable".into())
    }
    pub(super) fn campus_page(&self, q: campus::Query) -> Result<Option<campus::Page>> {
        use campus::*;
        q.validate()?;
        let mut page = Page {
            id: "school-1".into(),
            school: "Blue Ridge University".into(),
            ..Default::default()
        };
        if q.school.as_ref().is_some_and(|id| id != &page.id) {
            return Err("School changed.".into());
        }
        match q.tab {
            Tab::Profile => {
                page.profile = Some(self.campus_profile.lock().unwrap().clone());
            }
            Tab::Groups => {
                page.groups = [
                    ("Outdoor Club", "Weekend hikes and gear swaps"),
                    ("Campus Radio", "Student DJs and live sessions"),
                    ("Film Society", "Thursday screenings in the arts center"),
                    ("Community Garden", "Volunteer shifts and seed exchanges"),
                ]
                .into_iter()
                .map(|(name, d)| Group {
                    name: name.into(),
                    description: d.into(),
                })
                .collect()
            }
            Tab::Students => {
                page.students = [
                    ("Avery Tate", "2028", "3702"),
                    ("Mina Carter", "2027", "5506"),
                    ("Kai Cruz", "2028", "3702"),
                    ("Riley Park", "2029", "1001"),
                ]
                .into_iter()
                .map(|(name, year, major)| Student {
                    user: user(name),
                    year: year.into(),
                    majors: vec![major.into()],
                })
                .filter(|s| s.matches(&q))
                .collect()
            }
        }
        Ok(Some(page))
    }
}
