use crate::{Moment, Money};
use jiff::{
    Timestamp,
    civil::DateTime,
    tz::{AmbiguousOffset, TimeZone},
};

#[derive(Clone, Debug)]
pub struct Reader {
    pub language: String,
    zone: TimeZone,
    pub zone_name: String,
    named: bool,
    pub now: Moment,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Look {
    Usual,
    Date,
    Time,
    Day,
    Short,
    Ago,
    Iso,
}
impl Look {
    pub(crate) fn named(method: &str) -> Option<Look> {
        Some(match method {
            "usual" => Look::Usual,
            "date" => Look::Date,
            "time" => Look::Time,
            "day" => Look::Day,
            "short" => Look::Short,
            "ago" => Look::Ago,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unclear {
    Unreadable,
    Skipped,
    Twice,
}
impl std::fmt::Display for Unclear {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Unclear::Unreadable => "date and time could not be parsed",
            Unclear::Skipped => "local time was skipped by a daylight-saving jump",
            Unclear::Twice => "local time occurred twice during a daylight-saving fallback",
        })
    }
}
impl std::error::Error for Unclear {}

impl Reader {
    pub fn new(language: &str, site: &str, theirs: Option<&str>, now: Moment) -> Reader {
        let find = |n: &str| TimeZone::get(n).ok().map(|z| (z, n.to_string()));
        let own = theirs.and_then(find);
        let named = own.is_none();
        let (zone, zone_name) = own.or_else(|| find(site)).unwrap_or((TimeZone::UTC, "UTC".into()));
        Reader { language: language.into(), zone, zone_name, named, now }
    }
    pub fn later(&self, now: Moment) -> Reader {
        Reader { now, ..self.clone() }
    }
    pub fn at_place(&self, zone: &str, named: bool) -> Reader {
        Reader { named, ..Reader::new(&self.language, zone, Some(zone), self.now) }
    }
    pub fn today(&self) -> String {
        jiff::Timestamp::from_second(self.now.0).unwrap_or_default().to_zoned_datetime(self.zone.clone()).date().to_string()
    }
    pub fn day(&self, d: &str, end: bool) -> Option<Moment> {
        let d = d.parse::<jiff::civil::Date>().ok()?;
        let d = if end { d.tomorrow().ok()? } else { d };
        d.to_zoned_datetime(self.zone.clone()).ok().map(|z| Moment(z.timestamp().as_second()))
    }
    pub fn now() -> Moment {
        Moment(Timestamp::now().as_second())
    }

    pub fn moment(&self, m: Moment, look: Look) -> String {
        let Ok(t) = Timestamp::from_second(m.0) else { return String::new() };
        if look == Look::Iso {
            return t.to_string();
        }
        if look == Look::Ago {
            return self.ago(m);
        }
        let (z, now) =
            (t.to_zoned_datetime(self.zone.clone()), Timestamp::from_second(self.now.0).unwrap_or(t).to_zoned_datetime(self.zone.clone()));
        let day = if z.year() == now.year() { "%-d %B" } else { "%-d %B %Y" };
        let time = if self.named { "%-I:%M %P %Z" } else { "%-I:%M %P" };
        let form = match look {
            Look::Date => day.to_string(),
            Look::Time => time.into(),
            Look::Day => format!("%A {day}"),
            Look::Short => "%a %-d %b".into(),
            _ if z.date() == now.date() => format!("today, {time}"),
            _ => format!("{day}, {time}"),
        };
        z.strftime(&form).to_string()
    }
    fn ago(&self, m: Moment) -> String {
        let s = self.now.0.saturating_sub(m.0);
        let some = |n: i64, one: &str| format!("{} ago", self.count(n, one, &format!("{one}s")));
        match s {
            ..-60 => self.moment(m, Look::Usual),
            -60..60 => "just now".into(),
            60..3600 => some(s / 60, "minute"),
            3600..86400 => some(s / 3600, "hour"),
            86400..172800 => "yesterday".into(),
            172800..604800 => some(s / 86400, "day"),
            604800..1209600 => "last week".into(),
            _ => self.moment(m, Look::Date),
        }
    }
    pub fn number(&self, n: i64) -> String {
        let o = self.number_u64(n.unsigned_abs());
        if n < 0 { format!("-{o}") } else { o }
    }
    fn number_u64(&self, n: u64) -> String {
        let d = n.to_string();
        let mut o = String::with_capacity(d.len() + d.len() / 3);
        for (i, c) in d.chars().enumerate() {
            if i > 0 && (d.len() - i).is_multiple_of(3) {
                o.push(',')
            }
            o.push(c)
        }
        o
    }
    pub fn count(&self, n: i64, one: &str, many: &str) -> String {
        format!("{} {}", self.number(n), if n == 1 { one } else { many })
    }
    pub fn money(&self, m: &Money) -> String {
        let (sign, places) = match m.currency.as_str() {
            "AUD" => ("$", 2),
            "NZD" => ("NZ$", 2),
            "USD" => ("US$", 2),
            "GBP" => ("£", 2),
            "EUR" => ("€", 2),
            "JPY" => ("¥", 0),
            "BIF" | "CLP" | "DJF" | "GNF" | "ISK" | "KMF" | "KRW" | "PYG" | "RWF" | "UGX" | "UYI" | "VND" | "VUV" | "XAF" | "XOF"
            | "XPF" => ("", 0),
            "BHD" | "IQD" | "JOD" | "KWD" | "LYD" | "OMR" | "TND" => ("", 3),
            _ => ("", 2),
        };
        let unit = 10u64.pow(places);
        let mag = m.minor.unsigned_abs();
        let (whole, part) = (mag / unit, mag % unit);
        let small = if places == 0 { String::new() } else { format!(".{part:0w$}", w = places as usize) };
        let whole = self.number_u64(whole);
        format!(
            "{}{sign}{whole}{small}{}",
            if m.minor < 0 { "-" } else { "" },
            if sign.is_empty() { format!(" {}", m.currency) } else { String::new() }
        )
    }

    pub fn typed(at: &str, zone: &str) -> Result<Moment, Unclear> {
        let (Ok(d), Ok(z)) = (at.parse::<DateTime>(), TimeZone::get(zone)) else { return Err(Unclear::Unreadable) };
        let t = z.to_ambiguous_timestamp(d);
        match t.offset() {
            AmbiguousOffset::Unambiguous { .. } => t.unambiguous().map(|t| Moment(t.as_second())).map_err(|_| Unclear::Unreadable),
            AmbiguousOffset::Gap { .. } => Err(Unclear::Skipped),
            AmbiguousOffset::Fold { .. } => Err(Unclear::Twice),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const T: Moment = Moment(1_798_070_400);

    #[test]
    fn a_moment_follows_the_readers_zone() {
        let at = |z| Reader::new("en-AU", "Australia/Sydney", z, T).moment(Moment(T.0 - 3600), Look::Usual);
        assert_ne!(at(Some("Australia/Perth")), at(Some("Europe/London")));
        assert!(at(None).ends_with("AEDT"), "{}", at(None));
        assert_eq!(at(Some("Not/AZone")), at(None));
    }
    #[test]
    fn daylight_saving_is_never_guessed() {
        let z = "Australia/Sydney";
        assert_eq!(Reader::typed("2026-10-04T02:30", z), Err(Unclear::Skipped));
        assert_eq!(Reader::typed("2026-04-05T02:30", z), Err(Unclear::Twice));
        assert!(Reader::typed("2026-06-01T09:00", z).is_ok());
    }
    #[test]
    fn a_day_is_as_long_as_it_is_where_the_reader_is() {
        let r = Reader::new("en-AU", "Australia/Sydney", None, T);
        let long = |d| (r.day(d, true).unwrap().0 - r.day(d, false).unwrap().0) / 3600;
        assert_eq!([long("2026-10-04"), long("2026-06-01"), long("2026-04-05")], [23, 24, 25]);
        assert_eq!(r.day("2026-02-30", false), None);
    }
    #[test]
    fn money_keeps_its_own_currency_and_places() {
        let r = Reader::new("en-AU", "UTC", None, T);
        let m = |minor, c: &str| r.money(&Money { minor, currency: c.into() });
        assert_eq!([m(123456789, "AUD"), m(-5, "AUD"), m(1500, "JPY"), m(1000, "CHF")], ["$1,234,567.89", "-$0.05", "¥1,500", "10.00 CHF"]);
        assert_eq!([r.count(1, "service", "services"), r.count(1200, "service", "services")], ["1 service", "1,200 services"]);
    }
}
