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
    pub question: Option<String>,
}

#[derive(Clone, Default)]
pub struct DiscoveryPage {
    pub groups: Vec<Listing>,
    pub next: Option<usize>,
}
