//! Notices when GroupMe stops accepting the access token.
//!
//! A single 401 can be transient, so the session ends only after
//! [`LIMIT`] consecutive 401 responses to requests made with the token, all
//! within [`WINDOW`]. Any successful response resets the streak. Other
//! failures neither count nor reset it: network errors, 5xx and 429 say nothing
//! about the token, and GroupMe uses 403 for permission denied on a group or
//! message, which a valid token can still receive.
use super::Session;
use std::{
    collections::VecDeque,
    sync::Mutex,
    time::{Duration, Instant},
};

pub(crate) const LIMIT: usize = 5;
pub(crate) const WINDOW: Duration = Duration::from_secs(10 * 60);

/// The 401 streak and whether it has ended the session.
pub(crate) struct Unauthorized {
    streak: Mutex<VecDeque<Instant>>,
    ended: tokio::sync::watch::Sender<bool>,
}

impl Default for Unauthorized {
    fn default() -> Self {
        Self {
            streak: Mutex::default(),
            ended: tokio::sync::watch::Sender::new(false),
        }
    }
}

impl Unauthorized {
    /// Record GroupMe's answer to a request made with the token. Returns
    /// `true` once, for the response that ends the session.
    pub(crate) fn record(&self, status: u16, now: Instant) -> bool {
        let Ok(mut streak) = self.streak.lock() else {
            return false;
        };
        match status {
            401 => {
                streak.push_back(now);
                while streak
                    .front()
                    .is_some_and(|first| now.saturating_duration_since(*first) > WINDOW)
                {
                    streak.pop_front();
                }
                streak.len() >= LIMIT && !self.ended.send_replace(true)
            }
            200..=299 | 304 => {
                streak.clear();
                false
            }
            _ => false,
        }
    }

    /// Resolves once GroupMe has ended the session.
    pub(crate) async fn ended(&self) {
        let _ = self.ended.subscribe().wait_for(|ended| *ended).await;
    }
}

/// Sends a request that carries the access token and records the response.
pub(crate) trait Authed {
    fn authed(
        self,
        session: &Session,
    ) -> impl Future<Output = reqwest::Result<reqwest::Response>> + Send + '_;
}

impl Authed for reqwest::RequestBuilder {
    async fn authed(self, session: &Session) -> reqwest::Result<reqwest::Response> {
        let response = self.send().await;
        if let Ok(response) = &response {
            session.record_status(response.status().as_u16()).await;
        }
        response
    }
}

impl Session {
    /// Count a response to a request made with the token. When the streak
    /// ends the session, forget the remembered token so the next launch
    /// starts signed out.
    pub(crate) async fn record_status(&self, status: u16) {
        if self.account.unauthorized.record(status, Instant::now())
            && let Some(store) = &self.store
        {
            crate::store::delete(store).await;
        }
    }

    /// Resolves once GroupMe has rejected the token [`LIMIT`] times in a row.
    pub(crate) async fn ended(&self) {
        self.account.unauthorized.ended().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);

    #[test]
    fn five_rejections_within_ten_minutes_end_the_session_once() {
        let t = Unauthorized::default();
        let start = Instant::now();
        for i in 0..4 {
            assert!(!t.record(401, start + i * MINUTE));
        }
        assert!(t.record(401, start + 9 * MINUTE));
        // It ends once, however many rejections follow.
        assert!(!t.record(401, start + 9 * MINUTE));
        assert!(*t.ended.borrow());
    }

    #[test]
    fn success_resets_the_streak() {
        let t = Unauthorized::default();
        let start = Instant::now();
        for i in 0..4 {
            t.record(401, start + i * MINUTE);
        }
        assert!(!t.record(304, start + 4 * MINUTE));
        for i in 5..9 {
            assert!(!t.record(401, start + i * MINUTE));
        }
        assert!(!*t.ended.borrow());
    }

    #[test]
    fn rejections_spread_over_more_than_ten_minutes_are_tolerated() {
        let t = Unauthorized::default();
        let start = Instant::now();
        // Three minutes apart, so no five fit inside one window.
        for i in 0..12 {
            assert!(!t.record(401, start + i * 3 * MINUTE));
        }
        // Then five quickly.
        let later = start + 60 * MINUTE;
        for i in 0..4 {
            assert!(!t.record(401, later + i * Duration::from_secs(1)));
        }
        assert!(t.record(401, later + 4 * Duration::from_secs(1)));
    }

    #[test]
    fn other_failures_neither_count_nor_reset() {
        let t = Unauthorized::default();
        let now = Instant::now();
        for _ in 0..3 {
            t.record(401, now);
        }
        for status in [403, 429, 500, 503] {
            for _ in 0..5 {
                assert!(!t.record(status, now));
            }
        }
        assert!(!t.record(401, now));
        assert!(t.record(401, now));
    }
}
