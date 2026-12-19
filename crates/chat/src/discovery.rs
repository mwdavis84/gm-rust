#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Directory {
    #[default]
    Search,
    Popular,
    Trending,
    Nearby,
}

#[derive(Clone, Default)]
pub struct DiscoveryQuery {
    pub directory: Directory,
    pub keyword: String,
    pub point: Option<(f64, f64)>,
    pub offset: usize,
}

#[derive(Clone, Default)]
pub struct Listing {
    pub id: String,
    pub name: String,
    pub description: String,
    pub photo: Option<String>,
    pub count: Option<u64>,
    pub category: &'static str,
    pub pending: bool,
    pub approval: bool,
    pub directory_id: Option<String>,
    pub question: Option<String>,
}

#[derive(Clone, Default)]
pub struct DiscoveryPage {
    pub groups: Vec<Listing>,
    pub next: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinStatus {
    Pending,
    Active,
}

impl Listing {
    pub fn validate_answer(&self, answer: &str) -> crate::Result<()> {
        if self.pending || !self.approval {
            return Err("This group is not accepting a new request.".into());
        }
        if self.question.is_some() == answer.trim().is_empty() {
            return Err("Check the membership question and your answer.".into());
        }
        Ok(())
    }
}
