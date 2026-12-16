//! Resolve the user's regional preferences once, outside the message rendering loop.
use chrono::{NaiveDate, NaiveTime, Timelike};
use pure_rust_locales::{Locale, locale_match};
use std::sync::LazyLock;

pub static REGION: LazyLock<Region> = LazyLock::new(Region::system);
pub struct Region {
    pattern: String,
    pub twelve: bool,
    pad_hour: bool,
    separator: String,
    before: bool,
    pub periods: [String; 2],
    pub first: usize,
    pub days: &'static [&'static str],
    pub months: &'static [&'static str],
}
fn date_pattern(raw: &str) -> String {
    let mut fields = vec![];
    let mut sep = None;
    let mut previous = ' ';
    for ch in raw.chars() {
        if ch == previous {
            continue;
        }
        previous = ch;
        match ch {
            'd' | 'e' => fields.push("%d"),
            'M' | 'm' => fields.push("%m"),
            'y' | 'Y' => fields.push("%Y"),
            '.' | '/' | '-' if sep.is_none() => sep = Some(ch),
            _ => {}
        }
    }
    if fields.len() != 3
        || !fields.contains(&"%Y")
        || !fields.contains(&"%m")
        || !fields.contains(&"%d")
    {
        return "%Y-%m-%d".into();
    }
    fields.join(&sep.unwrap_or('/').to_string())
}
impl Region {
    fn for_locale(loc: Locale) -> Self {
        let clock = locale_match!(loc=>LC_TIME::T_FMT);
        let periods = locale_match!(loc=>LC_TIME::AM_PM);
        let twelve = clock.contains("%I") || clock.contains("%r") || clock.contains("%l");
        let week = locale_match!(loc=>LC_TIME::WEEK);
        let first = locale_match!(loc=>LC_TIME::FIRST_WEEKDAY).unwrap_or(1);
        let base = usize::from(week.and_then(|w| w.get(1)) == Some(&19971201));
        Self {
            pattern: date_pattern(locale_match!(loc=>LC_TIME::D_FMT)),
            twelve,
            pad_hour: !twelve,
            separator: if clock.contains('.') { "." } else { ":" }.into(),
            before: clock.starts_with("%p"),
            periods: std::array::from_fn(|i| {
                periods
                    .get(i)
                    .filter(|s| !s.is_empty())
                    .copied()
                    .unwrap_or(["AM", "PM"][i])
                    .into()
            }),
            first: (first as usize + base + 6) % 7,
            days: locale_match!(loc=>LC_TIME::ABDAY),
            months: locale_match!(loc=>LC_TIME::MON),
        }
    }
    fn system() -> Self {
        let tag = sys_locale::get_locale().unwrap_or_default();
        let mut parts = tag.split('-');
        let lang = parts.next().unwrap_or_default();
        let region = parts.find(|s| s.len() == 2 || s.len() == 3).unwrap_or(lang);
        let loc = format!("{lang}_{}", region.to_uppercase())
            .parse()
            .unwrap_or(Locale::en_US);
        let region = Self::for_locale(loc);
        #[cfg(windows)]
        {
            use winreg::{RegKey, enums::HKEY_CURRENT_USER};
            let mut region = region;
            if let Ok(k) =
                RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Control Panel\International")
            {
                let get = |name: &str| {
                    k.get_value::<String, _>(name)
                        .ok()
                        .filter(|s| !s.is_empty())
                };
                if let Some(d) = get("sShortDate") {
                    region.pattern = date_pattern(&d);
                }
                if let Some(t) = get("sShortTime") {
                    region.twelve = t.contains('h');
                    region.before = t.starts_with('t');
                    region.pad_hour = t.contains("HH") || t.contains("hh");
                }
                if let Some(s) = get("sTime") {
                    region.separator = s;
                }
                if let Some(d) = get("iFirstDayOfWeek").and_then(|d| d.parse::<u8>().ok()) {
                    region.first = (d as usize + 1) % 7;
                }
                for (i, key) in ["s1159", "s2359"].iter().enumerate() {
                    if let Some(s) = get(key) {
                        region.periods[i] = s;
                    }
                }
            }
            region
        }
        #[cfg(not(windows))]
        region
    }
    pub fn date(&self, d: NaiveDate) -> String {
        d.format(&self.pattern).to_string()
    }
    pub fn parse_day(&self, s: &str) -> Option<NaiveDate> {
        NaiveDate::parse_from_str(s.trim(), &self.pattern)
            .ok()
            .filter(|d| chrono::Datelike::year(d) >= 1000)
    }
    pub fn time(&self, t: NaiveTime) -> String {
        let h = if self.twelve { t.hour12().1 } else { t.hour() };
        let hour = if self.pad_hour {
            format!("{h:02}")
        } else {
            h.to_string()
        };
        let clock = format!("{hour}{}{:02}", self.separator, t.minute());
        if !self.twelve {
            return clock;
        }
        let period = &self.periods[usize::from(t.hour() >= 12)];
        if self.before {
            format!("{period} {clock}")
        } else {
            format!("{clock} {period}")
        }
    }
    pub fn parse_time(&self, s: &str) -> Option<NaiveTime> {
        let mut value = s.trim().to_lowercase();
        let mut pm = None;
        if self.twelve {
            for (n, p) in self.periods.iter().enumerate() {
                let mark = p.to_lowercase();
                if let Some(v) = value
                    .strip_suffix(&mark)
                    .or_else(|| value.strip_prefix(&mark))
                {
                    value = v.trim().into();
                    pm = Some(n == 1);
                    break;
                }
            }
        }
        let (h, m) = value
            .split_once(&self.separator)
            .or_else(|| value.split_once(':'))?;
        let mut h = h.parse::<u32>().ok()?;
        if let Some(pm) = pm {
            if !(1..=12).contains(&h) {
                return None;
            }
            h = h % 12 + 12 * u32::from(pm);
        }
        NaiveTime::from_hms_opt(h, m.parse().ok()?, 0)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn regional_inputs_round_trip() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 16).unwrap();
        for loc in [
            Locale::en_US,
            Locale::en_GB,
            Locale::de_DE,
            Locale::ja_JP,
            Locale::ar_EG,
        ] {
            let r = Region::for_locale(loc);
            assert_eq!(r.parse_day(&r.date(date)), Some(date));
            for h in [0, 9, 12, 23] {
                let t = NaiveTime::from_hms_opt(h, 7, 0).unwrap();
                assert_eq!(r.parse_time(&r.time(t)), Some(t));
            }
        }
        assert_eq!(date_pattern("M/d/yyyy"), "%m/%d/%Y");
        assert_eq!(date_pattern("dd.MM.yyyy"), "%d.%m.%Y");
        assert_eq!(date_pattern("yyyy/MM/dd"), "%Y/%m/%d");
    }
}
