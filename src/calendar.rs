//! Calendar-aware availability from one local .ics file (RFC 5545). Free or busy only: titles, places,
//! attendees and descriptions are skipped while reading, so they are never kept, shown or sent.
//! Anything malformed, oversized or not understood means "no calendar", never a half-read one.
use super::*;
use chrono::{Datelike, Days, Local, Months, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, Weekday};
use std::{fs, io::Read, time::Duration};

const MAX_BYTES: u64 = 4 << 20;
const MAX_EVENTS: usize = 5000;
/// Candidate dates one file may cost across all its repeat rules.
const MAX_STEPS: usize = 500_000;
/// Busy times are kept for this long ahead and worked out again every quarter of an hour.
const AHEAD: i64 = 8 * 86400;
const REFRESH: u64 = 900;

#[derive(Default)]
pub(super) struct Calendar {
    /// Path, size, change time and refresh slot of the last read.
    stamp: Option<Stamp>,
    /// Merged busy times as unix seconds. In memory only.
    busy: Vec<(i64, i64)>,
    problem: Option<&'static str>,
}
type Stamp = (String, u64, Option<SystemTime>, u64);
impl Calendar {
    /// When the busy time covering `at` ends.
    pub fn busy(&self, at: u64) -> Option<u64> {
        let at = at as i64;
        self.busy
            .iter()
            .find(|(from, to)| *from <= at && at < *to)
            .map(|(_, to)| *to as u64)
    }
    pub fn view(&self) -> Value {
        json!({"on":self.stamp.is_some(),"problem":self.problem})
    }
}
/// Local drive files only: a network path would make Windows contact another machine.
pub(super) fn path(p: &str) -> Result<()> {
    let file = Path::new(p);
    ensure!(
        p.len() <= 1024
            && file.is_absolute()
            && file.extension().is_some_and(|e| e.eq_ignore_ascii_case("ics")),
        "choose a local .ics file"
    );
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
        const DRIVE_REMOTE: u32 = 4;
        let Some(Component::Prefix(prefix)) = file.components().next() else {
            bail!("choose a local .ics file")
        };
        let Prefix::Disk(letter) = prefix.kind() else {
            bail!("choose a local .ics file")
        };
        let drive = [u16::from(letter), u16::from(b':'), u16::from(b'\\'), 0];
        // SAFETY: a null-terminated drive root that outlives the call.
        ensure!(
            unsafe { GetDriveTypeW(drive.as_ptr()) } != DRIVE_REMOTE,
            "choose a file on this PC"
        );
    }
    Ok(())
}
fn stamp(p: &str) -> Stamp {
    let meta = fs::metadata(p).ok();
    (
        p.into(),
        meta.as_ref().map_or(0, fs::Metadata::len),
        meta.and_then(|m| m.modified().ok()),
        now() / REFRESH,
    )
}
fn load(p: &str) -> Result<Vec<(i64, i64)>, &'static str> {
    path(p).map_err(|_| "location")?;
    let mut data = vec![];
    fs::File::open(p)
        .and_then(|f| f.take(MAX_BYTES + 1).read_to_end(&mut data))
        .map_err(|_| "missing")?;
    if data.len() as u64 > MAX_BYTES {
        return Err("size");
    }
    let t = now() as i64;
    busy_times(&String::from_utf8_lossy(&data), t - 86400, t + AHEAD).map_err(|_| "format")
}
/// Follows the file the owner chose. Reading happens outside the state lock.
pub(super) async fn watch(state: Shared) {
    loop {
        let chosen = state.lock().unwrap().config.settings.calendar.clone();
        if chosen.is_empty() {
            state.lock().unwrap().calendar = Default::default();
        } else {
            let next = stamp(&chosen);
            if state.lock().unwrap().calendar.stamp.as_ref() != Some(&next) {
                let read = tokio::task::spawn_blocking(move || load(&chosen))
                    .await
                    .unwrap_or(Err("format"));
                let problem = read.as_ref().err().copied();
                let mut st = state.lock().unwrap();
                // The owner may have picked another file meanwhile; the next round reads that one.
                if st.config.settings.calendar == next.0 {
                    st.calendar = Calendar { stamp: Some(next), busy: read.unwrap_or_default(), problem };
                }
            }
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

/// One content line: name, parameters and value. Only names listed in `parse` get this far.
struct Line<'a> {
    params: Vec<(String, String)>,
    value: &'a str,
}
impl Line<'_> {
    fn param(&self, k: &str) -> Option<&str> {
        self.params.iter().find(|p| p.0 == k).map(|p| p.1.as_str())
    }
}
fn split(line: &str) -> Result<(String, Line<'_>)> {
    let mut quoted = false;
    let mut cuts = vec![];
    let mut colon = None;
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ';' if !quoted => cuts.push(i),
            ':' if !quoted => {
                colon = Some(i);
                break;
            }
            _ => {}
        }
    }
    let colon = colon.ok_or(anyhow!("line"))?;
    cuts.push(colon);
    let name = line[..cuts[0]].to_ascii_uppercase();
    let params = cuts
        .windows(2)
        .map(|w| {
            let (k, v) = line[w[0] + 1..w[1]].split_once('=').ok_or(anyhow!("parameter"))?;
            Ok((k.to_ascii_uppercase(), v.trim_matches('"').to_owned()))
        })
        .collect::<Result<_>>()?;
    Ok((name, Line { params, value: line[colon + 1..].trim() }))
}
#[derive(Clone, PartialEq, Debug)]
enum When {
    Date(NaiveDate),
    Floating(NaiveDateTime),
    Utc(NaiveDateTime),
    Zoned(NaiveDateTime, String),
}
impl When {
    fn naive(&self) -> NaiveDateTime {
        match self {
            Self::Date(d) => d.and_time(NaiveTime::MIN),
            Self::Floating(t) | Self::Utc(t) | Self::Zoned(t, _) => *t,
        }
    }
    fn with(&self, t: NaiveDateTime) -> Self {
        match self {
            Self::Date(_) => Self::Date(t.date()),
            Self::Floating(_) => Self::Floating(t),
            Self::Utc(_) => Self::Utc(t),
            Self::Zoned(_, z) => Self::Zoned(t, z.clone()),
        }
    }
}
fn moment(v: &str, zone: Option<&str>) -> Result<When> {
    ensure!(v.is_ascii(), "date");
    if v.len() == 8 {
        return Ok(When::Date(NaiveDate::parse_from_str(v, "%Y%m%d")?));
    }
    let (body, utc) = v.strip_suffix('Z').map_or((v, false), |b| (b, true));
    ensure!(body.len() == 15, "date");
    let t = NaiveDateTime::parse_from_str(body, "%Y%m%dT%H%M%S")?;
    Ok(match (utc, zone) {
        (true, _) => When::Utc(t),
        (false, Some(z)) => When::Zoned(t, z.into()),
        (false, None) => When::Floating(t),
    })
}
fn moments(l: &Line) -> Result<Vec<When>> {
    // A PERIOD in RDATE is rare enough to refuse rather than misread.
    l.value.split(',').map(|v| moment(v.trim(), l.param("TZID"))).collect()
}
fn duration(v: &str) -> Result<TimeDelta> {
    let v = v.strip_prefix('+').unwrap_or(v).strip_prefix('P').ok_or(anyhow!("duration"))?;
    let (mut n, mut total, mut any, mut time) = (None, 0i64, false, false);
    for c in v.chars() {
        if let Some(d) = c.to_digit(10) {
            n = Some(n.unwrap_or(0i64) * 10 + i64::from(d));
            ensure!(n < Some(10_000_000), "duration");
            continue;
        }
        if c == 'T' {
            ensure!(n.is_none() && !time, "duration");
            time = true;
            continue;
        }
        let unit = match (c, time) {
            ('W', false) => 604800,
            ('D', false) => 86400,
            ('H', true) => 3600,
            ('M', true) => 60,
            ('S', true) => 1,
            _ => bail!("duration"),
        };
        total += n.take().ok_or(anyhow!("duration"))? * unit;
        any = true;
    }
    ensure!(any && n.is_none(), "duration");
    Ok(TimeDelta::seconds(total))
}
#[derive(Clone, Copy, PartialEq)]
enum Freq {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}
#[derive(Clone)]
struct Rule {
    freq: Freq,
    every: u32,
    count: Option<usize>,
    until: Option<When>,
    days: Vec<(i32, Weekday)>,
    month_days: Vec<i32>,
    months: Vec<u32>,
    pick: Vec<i32>,
    week: Weekday,
}
fn weekday(s: &str) -> Result<Weekday> {
    Ok(match s {
        "MO" => Weekday::Mon,
        "TU" => Weekday::Tue,
        "WE" => Weekday::Wed,
        "TH" => Weekday::Thu,
        "FR" => Weekday::Fri,
        "SA" => Weekday::Sat,
        "SU" => Weekday::Sun,
        _ => bail!("weekday"),
    })
}
fn numbers(v: &str, low: i32, high: i32) -> Result<Vec<i32>> {
    v.split(',')
        .map(|n| {
            let n: i32 = n.parse()?;
            ensure!(n != 0 && (low..=high).contains(&n), "range");
            Ok(n)
        })
        .collect()
}
fn rule(v: &str) -> Result<Rule> {
    let mut freq = None;
    let mut r = Rule {
        freq: Freq::Daily,
        every: 1,
        count: None,
        until: None,
        days: vec![],
        month_days: vec![],
        months: vec![],
        pick: vec![],
        week: Weekday::Mon,
    };
    for part in v.split(';').filter(|p| !p.is_empty()) {
        let (k, v) = part.split_once('=').ok_or(anyhow!("rule"))?;
        match k {
            "FREQ" => {
                freq = Some(match v {
                    "DAILY" => Freq::Daily,
                    "WEEKLY" => Freq::Weekly,
                    "MONTHLY" => Freq::Monthly,
                    "YEARLY" => Freq::Yearly,
                    _ => bail!("unsupported repeat"),
                })
            }
            "INTERVAL" => r.every = v.parse()?,
            "COUNT" => r.count = Some(v.parse()?),
            "UNTIL" => r.until = Some(moment(v, None)?),
            "BYDAY" => {
                for d in v.split(',') {
                    ensure!(d.is_ascii() && d.len() >= 2, "weekday");
                    let (n, d) = d.split_at(d.len() - 2);
                    let n = if n.is_empty() { 0 } else { n.parse()? };
                    ensure!((-53..=53).contains(&n), "weekday");
                    r.days.push((n, weekday(d)?));
                }
            }
            "BYMONTHDAY" => r.month_days = numbers(v, -31, 31)?,
            "BYMONTH" => r.months = numbers(v, 1, 12)?.into_iter().map(|m| m as u32).collect(),
            "BYSETPOS" => r.pick = numbers(v, -366, 366)?,
            "WKST" => r.week = weekday(v)?,
            // BYHOUR, BYWEEKNO and the like: refuse the file rather than show wrong times.
            _ => bail!("unsupported repeat"),
        }
    }
    r.freq = freq.ok_or(anyhow!("rule"))?;
    ensure!((1..=1000).contains(&r.every) && r.count != Some(0), "rule");
    ensure!(r.count.is_none() || r.until.is_none(), "rule");
    ensure!(
        r.days.iter().all(|d| d.0 == 0) || matches!(r.freq, Freq::Monthly | Freq::Yearly),
        "rule"
    );
    Ok(r)
}
impl Rule {
    /// The dates one period offers, in order, before BYSETPOS.
    fn period(&self, first: NaiveDate, start: NaiveDate) -> Vec<NaiveDate> {
        let month_ok = |d: &NaiveDate| self.months.is_empty() || self.months.contains(&d.month());
        let last_of = |d: NaiveDate| d + Months::new(1) - Days::new(1);
        let md_ok = |d: &NaiveDate| {
            let end = last_of(d.with_day(1).unwrap()).day() as i32;
            self.month_days.is_empty()
                || self.month_days.iter().any(|n| {
                    d.day() as i32 == if *n < 0 { end + 1 + n } else { *n }
                })
        };
        let plain_day = |d: &NaiveDate| self.days.is_empty() || self.days.iter().any(|w| w.1 == d.weekday());
        // Every day in a span that matches BYDAY, counting "2TU" or "-1SU" within that span.
        let named = |from: NaiveDate, to: NaiveDate| -> Vec<NaiveDate> {
            from.iter_days()
                .take_while(|d| *d <= to)
                .filter(|d| {
                    self.days.iter().any(|(n, w)| {
                        *w == d.weekday()
                            && match n {
                                0 => true,
                                n if *n > 0 => (*d - from).num_days() / 7 + 1 == i64::from(*n),
                                n => (to - *d).num_days() / 7 + 1 == i64::from(-n),
                            }
                    })
                })
                .collect()
        };
        let month = |m: NaiveDate| -> Vec<NaiveDate> {
            if !self.days.is_empty() {
                return named(m, last_of(m)).into_iter().filter(md_ok).collect();
            }
            if !self.month_days.is_empty() {
                return m.iter_days().take_while(|d| *d <= last_of(m)).filter(md_ok).collect();
            }
            m.with_day(start.day()).into_iter().collect()
        };
        match self.freq {
            Freq::Daily => [first].into_iter().filter(|d| month_ok(d) && md_ok(d) && plain_day(d)).collect(),
            Freq::Weekly => first
                .iter_days()
                .take(7)
                .filter(|d| {
                    month_ok(d)
                        && if self.days.is_empty() { d.weekday() == start.weekday() } else { plain_day(d) }
                })
                .collect(),
            Freq::Monthly => if month_ok(&first) { month(first) } else { vec![] },
            Freq::Yearly => {
                let whole = !self.days.is_empty() && self.months.is_empty() && self.month_days.is_empty();
                if whole {
                    return named(first, first + Months::new(12) - Days::new(1));
                }
                (0..12)
                    .map(|i| first + Months::new(i))
                    .filter(|m| {
                        if self.months.is_empty() && self.month_days.is_empty() {
                            m.month() == start.month()
                        } else {
                            month_ok(m)
                        }
                    })
                    .flat_map(month)
                    .collect()
            }
        }
    }
    /// Occurrences from `start` that begin inside low..=high, all in the event's own wall-clock time.
    fn expand(
        &self,
        start: NaiveDateTime,
        until: Option<NaiveDateTime>,
        low: NaiveDateTime,
        high: NaiveDateTime,
        steps: &mut usize,
    ) -> Result<Vec<NaiveDateTime>> {
        let day = start.date();
        let origin = match self.freq {
            Freq::Daily => day,
            Freq::Weekly => day.week(self.week).first_day(),
            Freq::Monthly => day.with_day(1).unwrap(),
            Freq::Yearly => NaiveDate::from_ymd_opt(day.year(), 1, 1).unwrap(),
        };
        // Without COUNT the past need not be walked: jump close to the window.
        let mut n: u32 = 0;
        if self.count.is_none() && low > start {
            let gap = (low.date() - origin).num_days();
            let unit = match self.freq {
                Freq::Daily => 1,
                Freq::Weekly => 7,
                Freq::Monthly => 31,
                Freq::Yearly => 366,
            };
            n = u32::try_from(gap / unit / i64::from(self.every))?.saturating_sub(1);
        }
        let mut out = vec![];
        let mut seen = 0;
        loop {
            let k = n.checked_mul(self.every).ok_or(anyhow!("rule"))?;
            let first = match self.freq {
                Freq::Daily => origin.checked_add_days(Days::new(k.into())),
                Freq::Weekly => origin.checked_add_days(Days::new(u64::from(k) * 7)),
                Freq::Monthly => origin.checked_add_months(Months::new(k)),
                Freq::Yearly => k.checked_mul(12).and_then(|m| origin.checked_add_months(Months::new(m))),
            };
            // Past the calendar's own range there is nothing left to offer.
            let Some(first) = first.filter(|d| d.and_time(NaiveTime::MIN) <= high) else {
                return Ok(out);
            };
            let mut dates = self.period(first, day);
            *steps = steps.checked_sub(dates.len() + 1).ok_or(anyhow!("too much repetition"))?;
            if !self.pick.is_empty() {
                let len = dates.len() as i32;
                let mut chosen: Vec<_> = self
                    .pick
                    .iter()
                    .map(|p| if *p < 0 { len + p } else { p - 1 })
                    .filter(|i| (0..len).contains(i))
                    .map(|i| dates[i as usize])
                    .collect();
                chosen.sort();
                chosen.dedup();
                dates = chosen;
            }
            for t in dates.into_iter().map(|d| d.and_time(start.time())).filter(|t| *t >= start) {
                seen += 1;
                if t > high || until.is_some_and(|u| t > u) || self.count.is_some_and(|c| seen > c) {
                    return Ok(out);
                }
                if t >= low {
                    out.push(t);
                }
            }
            n += 1;
        }
    }
}
#[derive(Default)]
struct Raw {
    start: Option<When>,
    end: Option<When>,
    length: Option<TimeDelta>,
    rule: Option<Rule>,
    extra: Vec<When>,
    except: Vec<When>,
    replaces: Option<When>,
    uid: String,
    free: bool,
    // Time zone parts only.
    from: Option<i32>,
    to: Option<i32>,
}
fn offset(v: &str) -> Result<i32> {
    ensure!(v.is_ascii() && matches!(v.len(), 5 | 7), "offset");
    let n = |r: std::ops::Range<usize>| -> Result<i32> {
        ensure!(v[r.clone()].bytes().all(|b| b.is_ascii_digit()), "offset");
        Ok(v[r].parse()?)
    };
    let s = n(1..3)? * 3600 + n(3..5)? * 60 + if v.len() == 7 { n(5..7)? } else { 0 };
    ensure!(s <= 15 * 3600, "offset");
    match v.as_bytes()[0] {
        b'+' => Ok(s),
        b'-' => Ok(-s),
        _ => bail!("offset"),
    }
}
/// Clock changes of one VTIMEZONE around the window, as (local time it happens, offset after, offset before).
type Zones = HashMap<String, Vec<(NaiveDateTime, i32, i32)>>;

/// Busy times between two instants, merged and sorted.
fn busy_times(text: &str, from: i64, to: i64) -> Result<Vec<(i64, i64)>> {
    let utc = |t: i64| chrono::DateTime::from_timestamp(t, 0).map(|t| t.naive_utc()).ok_or(anyhow!("window"));
    let (low, high) = (utc(from)?, utc(to)?);
    let mut stack: Vec<String> = vec![];
    let mut events: Vec<Raw> = vec![];
    let mut zones: Zones = HashMap::new();
    let mut zone = (String::new(), Vec::<Raw>::new());
    let mut cur = Raw::default();
    let mut done = false;
    let mut steps = MAX_STEPS;

    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).peekable();
    while let Some(first) = lines.next() {
        if first.is_empty() {
            continue;
        }
        ensure!(!done, "text after the calendar");
        // Titles, places and people stop here: a line whose name is not used is never copied or joined.
        let name = first.split([':', ';']).next().unwrap_or_default().to_ascii_uppercase();
        let wanted = matches!(
            name.as_str(),
            "BEGIN" | "END" | "DTSTART" | "DTEND" | "DURATION" | "RRULE" | "RDATE" | "EXDATE" | "EXRULE"
                | "RECURRENCE-ID" | "UID" | "STATUS" | "TRANSP" | "X-MICROSOFT-CDO-BUSYSTATUS" | "TZID"
                | "TZOFFSETFROM" | "TZOFFSETTO"
        );
        ensure!(!first.starts_with([' ', '\t']), "line");
        let mut line = if wanted { first.to_owned() } else { String::new() };
        while let Some(more) = lines.next_if(|l| l.starts_with([' ', '\t'])) {
            if wanted {
                line.push_str(&more[1..]);
                ensure!(line.len() <= 65536, "line");
            }
        }
        if !wanted {
            ensure!(!stack.is_empty(), "not a calendar");
            continue;
        }
        let (name, l) = split(&line)?;
        let inside = stack.last().map(String::as_str);
        match (name.as_str(), inside) {
            ("BEGIN", _) => {
                let kind = l.value.to_ascii_uppercase();
                ensure!((kind == "VCALENDAR") == stack.is_empty() && stack.len() < 5, "nesting");
                match kind.as_str() {
                    "VEVENT" | "STANDARD" | "DAYLIGHT" => cur = Raw::default(),
                    "VTIMEZONE" => zone = Default::default(),
                    _ => {}
                }
                stack.push(kind);
            }
            ("END", _) => {
                let kind = stack.pop().ok_or(anyhow!("nesting"))?;
                ensure!(kind == l.value.to_ascii_uppercase(), "nesting");
                match kind.as_str() {
                    "VEVENT" => {
                        ensure!(events.len() < MAX_EVENTS, "too many events");
                        events.push(std::mem::take(&mut cur));
                    }
                    "STANDARD" | "DAYLIGHT" => {
                        ensure!(zone.1.len() < 200, "time zone");
                        zone.1.push(std::mem::take(&mut cur));
                    }
                    "VTIMEZONE" => {
                        ensure!(!zone.0.is_empty() && !zone.1.is_empty() && zones.len() < 200, "time zone");
                        let (id, parts) = std::mem::take(&mut zone);
                        zones.insert(id, changes(&parts, low, high, &mut steps)?);
                    }
                    "VCALENDAR" => done = true,
                    _ => {}
                }
            }
            ("TZID", Some("VTIMEZONE")) => zone.0 = l.value.into(),
            ("TZOFFSETFROM", Some("STANDARD" | "DAYLIGHT")) => cur.from = Some(offset(l.value)?),
            ("TZOFFSETTO", Some("STANDARD" | "DAYLIGHT")) => cur.to = Some(offset(l.value)?),
            (_, Some("VEVENT" | "STANDARD" | "DAYLIGHT")) => {
                let one = || moment(l.value, l.param("TZID"));
                match name.as_str() {
                    "DTSTART" => cur.start = Some(one()?),
                    "DTEND" => cur.end = Some(one()?),
                    "DURATION" => cur.length = Some(duration(l.value)?),
                    "RRULE" => {
                        ensure!(cur.rule.is_none(), "two rules");
                        cur.rule = Some(rule(l.value)?);
                    }
                    "RDATE" => cur.extra.extend(moments(&l)?),
                    "EXDATE" => cur.except.extend(moments(&l)?),
                    "RECURRENCE-ID" => {
                        ensure!(l.param("RANGE").is_none(), "unsupported repeat");
                        cur.replaces = Some(one()?);
                    }
                    "UID" => cur.uid = l.value.into(),
                    "STATUS" => cur.free |= l.value.eq_ignore_ascii_case("CANCELLED"),
                    "TRANSP" => cur.free |= l.value.eq_ignore_ascii_case("TRANSPARENT"),
                    "X-MICROSOFT-CDO-BUSYSTATUS" => cur.free |= l.value.eq_ignore_ascii_case("FREE"),
                    "EXRULE" => bail!("unsupported repeat"),
                    _ => {}
                }
                ensure!(cur.extra.len() + cur.except.len() <= MAX_EVENTS, "too many dates");
            }
            _ => {}
        }
    }
    ensure!(done, "cut short");

    let instant = |w: &When| -> Result<i64> {
        let local = |t: NaiveDateTime| {
            // A clock change can skip midnight; the next existing hour is when that day starts.
            t.and_local_timezone(Local)
                .earliest()
                .or((t + TimeDelta::hours(1)).and_local_timezone(Local).earliest())
                .map(|t| t.timestamp())
                .ok_or(anyhow!("local time"))
        };
        Ok(match w {
            When::Date(d) => local(d.and_time(NaiveTime::MIN))?,
            When::Floating(t) => local(*t)?,
            When::Utc(t) => t.and_utc().timestamp(),
            When::Zoned(t, z) => {
                let list = zones.get(z).ok_or(anyhow!("unknown time zone"))?;
                let shift = list
                    .iter()
                    .rev()
                    .find(|c| c.0 <= *t)
                    .map_or(list[0].2, |c| c.1);
                t.and_utc().timestamp() - i64::from(shift)
            }
        })
    };
    // Single changed occurrences replace the same slot of their series, even when they are free or cancelled.
    let mut moved: std::collections::HashSet<(&str, i64)> = Default::default();
    for e in &events {
        if let Some(r) = &e.replaces {
            moved.insert((&e.uid, instant(r)?));
        }
    }
    let mut busy = vec![];
    for e in &events {
        let start = e.start.as_ref().ok_or(anyhow!("event without a start"))?;
        let length = match (&e.end, e.length) {
            (Some(end), None) => {
                ensure!(matches!(start, When::Date(_)) == matches!(end, When::Date(_)), "event end");
                match (start, end) {
                    (When::Date(a), When::Date(b)) => *b - *a,
                    _ => TimeDelta::seconds(instant(end)? - instant(start)?),
                }
            }
            (None, Some(d)) => d,
            (None, None) if matches!(start, When::Date(_)) => TimeDelta::days(1),
            (None, None) => TimeDelta::zero(),
            _ => bail!("event end"),
        };
        ensure!((TimeDelta::zero()..=TimeDelta::days(400)).contains(&length), "event length");
        if e.free {
            continue;
        }
        // A day of slack on both sides covers every UTC offset.
        let (a, b) = (low - length - TimeDelta::days(1), high + TimeDelta::days(1));
        let first = start.naive();
        let mut slots = match &e.rule {
            Some(r) if e.replaces.is_none() => {
                let until = match &r.until {
                    // UNTIL is usually UTC while the event is not: compare in the event's own clock.
                    Some(u @ When::Utc(_)) => Some(u.naive() + (first - utc(instant(start)?)?)),
                    Some(When::Date(d)) => Some(d.and_hms_opt(23, 59, 59).unwrap()),
                    Some(u) => Some(u.naive()),
                    None => None,
                };
                r.expand(first, until, a, b, &mut steps)?.into_iter().map(|t| start.with(t)).collect()
            }
            _ => vec![],
        };
        // DTSTART always counts, whether or not the rule would produce it.
        if !slots.contains(start) {
            slots.push(start.clone());
        }
        slots.extend(e.extra.iter().cloned());
        let except = e
            .except
            .iter()
            .filter(|w| !matches!(w, When::Date(_)))
            .map(&instant)
            .collect::<Result<Vec<_>>>()?;
        let whole: Vec<NaiveDate> = e.except.iter().filter_map(|w| if let When::Date(d) = w { Some(*d) } else { None }).collect();
        for s in slots {
            if s.naive() < a || s.naive() > b || whole.contains(&s.naive().date()) {
                continue;
            }
            let t = instant(&s)?;
            if except.contains(&t) || e.replaces.is_none() && moved.contains(&(e.uid.as_str(), t)) {
                continue;
            }
            // All-day events end at a local midnight, which is not always a multiple of 24 hours away.
            let end = match &s {
                When::Date(d) => instant(&When::Date(*d + length))?,
                _ => t + length.num_seconds(),
            };
            if end > t && end > from && t < to {
                busy.push((t, end));
            }
        }
    }
    busy.sort();
    let mut merged: Vec<(i64, i64)> = vec![];
    for (a, b) in busy {
        match merged.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    Ok(merged)
}
fn changes(
    parts: &[Raw],
    low: NaiveDateTime,
    high: NaiveDateTime,
    steps: &mut usize,
) -> Result<Vec<(NaiveDateTime, i32, i32)>> {
    let (a, b) = (low - TimeDelta::days(800), high + TimeDelta::days(400));
    let mut out = vec![];
    for p in parts {
        let start = p.start.as_ref().ok_or(anyhow!("time zone"))?.naive();
        let (to, from) = (p.to.ok_or(anyhow!("time zone"))?, p.from.ok_or(anyhow!("time zone"))?);
        out.push((start, to, from));
        if let Some(r) = &p.rule {
            let until = r.until.as_ref().map(|u| u.naive() + TimeDelta::seconds(from.into()));
            out.extend(r.expand(start, until, a, b, steps)?.into_iter().map(|t| (t, to, from)));
        }
        out.extend(p.extra.iter().map(|w| (w.naive(), to, from)));
    }
    out.sort();
    Ok(out)
}
#[cfg(test)]
mod tests;
