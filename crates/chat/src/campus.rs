//! Results are scoped to one account, school and page. No directory cache.
use super::User;
pub const LIMIT: usize = 20;
#[derive(Clone, Copy, PartialEq, Default)]
pub enum Tab {
    #[default]
    Groups,
    Students,
    Profile,
}
#[derive(Clone, Default)]
pub struct Query {
    pub school: Option<String>,
    pub tab: Tab,
    pub offset: usize,
    pub year: String,
    pub major: String,
}
impl Query {
    pub fn validate(&self) -> Result<(), String> {
        if !self.year.is_empty()
            && (self.year.len() != 4 || !self.year.bytes().all(|c| c.is_ascii_digit()))
        {
            return Err("Use a four-digit graduation year.".into());
        }
        if !self.major.is_empty()
            && (self.major.len() > 9 || !self.major.bytes().all(|c| c.is_ascii_digit()))
        {
            return Err("Enter a numeric major code.".into());
        }
        Ok(())
    }
}
#[derive(Clone)]
pub struct Student {
    pub user: User,
    pub year: String,
    pub majors: Vec<String>,
}
impl Student {
    pub fn matches(&self, q: &Query) -> bool {
        (q.year.is_empty() || self.year == q.year)
            && (q.major.is_empty() || self.majors.contains(&q.major))
    }
}
#[derive(Clone)]
pub struct Group {
    pub name: String,
    pub description: String,
}
#[derive(Clone, Default)]
pub struct Page {
    pub id: String,
    pub school: String,
    pub groups: Vec<Group>,
    pub students: Vec<Student>,
    pub more: bool,
    pub profile: Option<Settings>,
}
#[derive(Clone, PartialEq)]
pub struct Settings {
    pub year: String,
    pub majors: Vec<String>,
    pub visibility: String,
}
impl Settings {
    pub fn validate(&self, old: &Self) -> Result<(), String> {
        use chrono::Datelike;
        if self == old {
            return Err("No changes.".into());
        }
        if self.majors != old.majors {
            if self.year != old.year || self.visibility != old.visibility {
                return Err("Save majors separately from year and visibility.".into());
            }
            if self.majors.is_empty()
                || self.majors.iter().enumerate().any(|(i, m)| {
                    m.is_empty()
                        || m.len() > 9
                        || !m.bytes().all(|b| b.is_ascii_digit())
                        || self.majors[..i].contains(m)
                })
            {
                return Err("Enter distinct numeric major codes.".into());
            }
        }
        if !self.year.is_empty()
            && (self.year.len() != 4
                || !self
                    .year
                    .parse::<i32>()
                    .is_ok_and(|y| (1900..=chrono::Utc::now().year() + 10).contains(&y)))
        {
            return Err("Enter a valid graduation year or leave it blank.".into());
        }
        match self.visibility.as_str() {
            "visible" | "hidden" => Ok(()),
            "major" if !self.majors.is_empty() => Ok(()),
            "graduation_year" if !self.year.is_empty() => Ok(()),
            _ => Err("Choose a visibility that matches your profile.".into()),
        }
    }
}
