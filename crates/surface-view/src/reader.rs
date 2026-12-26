use crate::{Moment, Money};
use jiff::{
  Timestamp,
  civil::{Date, DateTime},
  tz::{AmbiguousOffset, TimeZone},
};
use std::fmt::Write as _;

#[derive(Clone, Debug)]
pub struct Reader {
  pub language: String,
  zone: TimeZone,
  pub zone_name: String,
  named: bool,
  pub now: Moment,
  now_at: i64,
  now_date: Option<Date>,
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

fn moment_form(look: Look, same_year: bool, same_day: bool, named: bool) -> &'static str {
  match (look, same_year, named) {
    (Look::Date, true, _) => "%-d %B",
    (Look::Date, false, _) => "%-d %B %Y",
    (Look::Time, _, true) => "%-I:%M %P %Z",
    (Look::Time, _, false) => "%-I:%M %P",
    (Look::Day, true, _) => "%A %-d %B",
    (Look::Day, false, _) => "%A %-d %B %Y",
    (Look::Short, _, _) => "%a %-d %b",
    (Look::Usual, _, true) if same_day => "today, %-I:%M %P %Z",
    (Look::Usual, _, false) if same_day => "today, %-I:%M %P",
    (Look::Usual, true, true) => "%-d %B, %-I:%M %P %Z",
    (Look::Usual, true, false) => "%-d %B, %-I:%M %P",
    (Look::Usual, false, true) => "%-d %B %Y, %-I:%M %P %Z",
    (Look::Usual, false, false) => "%-d %B %Y, %-I:%M %P",
    (Look::Ago | Look::Iso, _, _) => unreachable!(),
  }
}

fn fmt_u64(mut n: u64, neg: bool, buf: &mut [u8; 27]) -> &str {
  let mut i = buf.len();
  let mut digits = 0usize;
  loop {
    if digits > 0 && digits.is_multiple_of(3) {
      i -= 1;
      buf[i] = b',';
    }
    i -= 1;
    buf[i] = b'0' + (n % 10) as u8;
    n /= 10;
    digits += 1;
    if n == 0 {
      break;
    }
  }
  if neg {
    i -= 1;
    buf[i] = b'-';
  }
  std::str::from_utf8(&buf[i..]).unwrap()
}

impl Reader {
  pub fn new(language: &str, site: &str, theirs: Option<&str>, now: Moment) -> Reader {
    let find = |n: &str| TimeZone::get(n).ok().map(|z| (z, n.to_string()));
    let own = theirs.and_then(find);
    let named = own.is_none();
    let (zone, zone_name) = own.or_else(|| find(site)).unwrap_or((TimeZone::UTC, "UTC".into()));
    let now_date = Timestamp::from_second(now.0).ok().map(|t| zone.to_datetime(t).date());
    Reader { language: language.into(), zone, zone_name, named, now, now_at: now.0, now_date }
  }
  pub fn later(&self, now: Moment) -> Reader {
    let now_date =
      if now.0 == self.now_at { self.now_date } else { Timestamp::from_second(now.0).ok().map(|t| self.zone.to_datetime(t).date()) };
    Reader { now, now_at: now.0, now_date, ..self.clone() }
  }
  pub fn at_place(&self, zone: &str, named: bool) -> Reader {
    Reader { named, ..Reader::new(&self.language, zone, Some(zone), self.now) }
  }
  fn now_date(&self) -> Option<Date> {
    if self.now.0 == self.now_at { self.now_date } else { Timestamp::from_second(self.now.0).ok().map(|t| self.zone.to_datetime(t).date()) }
  }
  pub fn today(&self) -> String {
    self.now_date().unwrap_or_else(|| self.zone.to_datetime(Timestamp::default()).date()).to_string()
  }
  pub fn day(&self, d: &str, end: bool) -> Option<Moment> {
    let d = d.parse::<Date>().ok()?;
    let d = if end { d.tomorrow().ok()? } else { d };
    d.to_zoned_datetime(self.zone.clone()).ok().map(|z| Moment(z.timestamp().as_second()))
  }
  pub fn now() -> Moment {
    Moment(Timestamp::now().as_second())
  }

  pub(crate) fn write_moment(&self, m: Moment, look: Look, o: &mut String) {
    let Ok(t) = Timestamp::from_second(m.0) else { return };
    if look == Look::Iso {
      let _ = write!(o, "{t}");
      return;
    }
    if look == Look::Ago {
      self.write_ago(m, o);
      return;
    }
    if self.named && matches!(look, Look::Time | Look::Usual) {
      let z = t.to_zoned_datetime(self.zone.clone());
      let now = self.now_date().unwrap_or_else(|| z.date());
      let form = moment_form(look, z.year() == now.year(), z.date() == now, true);
      let _ = write!(o, "{}", z.strftime(form));
    } else {
      let dt = self.zone.to_datetime(t);
      let now = self.now_date().unwrap_or_else(|| dt.date());
      let form = moment_form(look, dt.year() == now.year(), dt.date() == now, false);
      let _ = write!(o, "{}", dt.strftime(form));
    }
  }
  pub fn moment(&self, m: Moment, look: Look) -> String {
    let mut o = String::new();
    self.write_moment(m, look, &mut o);
    o
  }
  fn write_ago(&self, m: Moment, o: &mut String) {
    let s = self.now.0.saturating_sub(m.0);
    match s {
      ..-60 => self.write_moment(m, Look::Usual, o),
      -60..60 => o.push_str("just now"),
      60..3600 => {
        self.write_count(s / 60, "minute", "minutes", o);
        o.push_str(" ago");
      }
      3600..86400 => {
        self.write_count(s / 3600, "hour", "hours", o);
        o.push_str(" ago");
      }
      86400..172800 => o.push_str("yesterday"),
      172800..604800 => {
        self.write_count(s / 86400, "day", "days", o);
        o.push_str(" ago");
      }
      604800..1209600 => o.push_str("last week"),
      _ => self.write_moment(m, Look::Date, o),
    }
  }
  pub(crate) fn write_number(&self, n: i64, o: &mut String) {
    let mut buf = [0u8; 27];
    o.push_str(fmt_u64(n.unsigned_abs(), n < 0, &mut buf));
  }
  pub fn number(&self, n: i64) -> String {
    let mut buf = [0u8; 27];
    fmt_u64(n.unsigned_abs(), n < 0, &mut buf).to_owned()
  }
  pub(crate) fn write_count(&self, n: i64, one: &str, many: &str, o: &mut String) {
    self.write_number(n, o);
    o.push(' ');
    o.push_str(if n == 1 { one } else { many });
  }
  pub fn count(&self, n: i64, one: &str, many: &str) -> String {
    let word = if n == 1 { one } else { many };
    let mut o = String::with_capacity(word.len() + 8);
    self.write_count(n, one, many, &mut o);
    o
  }
  pub(crate) fn write_money(&self, minor: i64, currency: &str, o: &mut String) {
    let (sign, places) = match currency {
      "AUD" => ("$", 2),
      "NZD" => ("NZ$", 2),
      "USD" => ("US$", 2),
      "GBP" => ("£", 2),
      "EUR" => ("€", 2),
      "JPY" => ("¥", 0),
      "BIF" | "CLP" | "DJF" | "GNF" | "ISK" | "KMF" | "KRW" | "PYG" | "RWF" | "UGX" | "UYI" | "VND" | "VUV" | "XAF" | "XOF" | "XPF" => {
        ("", 0)
      }
      "BHD" | "IQD" | "JOD" | "KWD" | "LYD" | "OMR" | "TND" => ("", 3),
      _ => ("", 2),
    };
    let unit = 10u64.pow(places);
    let mag = minor.unsigned_abs();
    let (whole, part) = (mag / unit, mag % unit);
    if minor < 0 {
      o.push('-');
    }
    o.push_str(sign);
    let mut buf = [0u8; 27];
    o.push_str(fmt_u64(whole, false, &mut buf));
    if places > 0 {
      o.push('.');
      let mut frac = [b'0'; 3];
      let mut rem = part;
      for slot in frac[..places as usize].iter_mut().rev() {
        *slot = b'0' + (rem % 10) as u8;
        rem /= 10;
      }
      o.push_str(std::str::from_utf8(&frac[..places as usize]).unwrap());
    }
    if sign.is_empty() {
      o.push(' ');
      o.push_str(currency);
    }
  }
  pub fn money(&self, m: &Money) -> String {
    let mut o = String::with_capacity(16);
    self.write_money(m.minor, &m.currency, &mut o);
    o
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
    let mut r = Reader::new("en-AU", "UTC", None, T);
    assert_eq!(r.moment(T, Look::Date), "24 December");
    r.now = Moment(T.0 + 40 * 86_400);
    assert_eq!(r.moment(T, Look::Date), "24 December 2026");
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
    assert_eq!(
      [m(123456789, "AUD"), m(-5, "AUD"), m(1500, "JPY"), m(1000, "CHF"), m(-5, "KWD")],
      ["$1,234,567.89", "-$0.05", "¥1,500", "10.00 CHF", "-0.005 KWD"]
    );
    assert_eq!(r.number(i64::MIN), "-9,223,372,036,854,775,808");
    assert_eq!([r.count(1, "service", "services"), r.count(1200, "service", "services")], ["1 service", "1,200 services"]);
  }
}
