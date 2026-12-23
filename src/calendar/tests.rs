use super::*;

const RIYADH: &str = "BEGIN:VTIMEZONE\r\nTZID:Riyadh\r\nBEGIN:STANDARD\r\nDTSTART:19700101T000000\r\nTZOFFSETFROM:+0300\r\nTZOFFSETTO:+0300\r\nEND:STANDARD\r\nEND:VTIMEZONE\r\n";
const LONDON: &str = "BEGIN:VTIMEZONE\r\nTZID:Europe/London\r\nBEGIN:DAYLIGHT\r\nTZOFFSETFROM:+0000\r\nTZOFFSETTO:+0100\r\nDTSTART:19700329T010000\r\nRRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU\r\nEND:DAYLIGHT\r\nBEGIN:STANDARD\r\nTZOFFSETFROM:+0100\r\nTZOFFSETTO:+0000\r\nDTSTART:19701025T020000\r\nRRULE:FREQ=YEARLY;BYMONTH=10;BYDAY=-1SU\r\nEND:STANDARD\r\nEND:VTIMEZONE\r\n";

fn cal(body: &str) -> String {
    format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{RIYADH}{LONDON}{body}END:VCALENDAR\r\n")
}
fn event(body: &str) -> String {
    let lines = body.replace('|', "\r\n");
    cal(&format!("BEGIN:VEVENT\r\nUID:u1\r\nSUMMARY:CANARY-TITLE\r\n{lines}\r\nEND:VEVENT\r\n"))
}
fn utc(s: &str) -> i64 {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap().and_utc().timestamp()
}
/// Starts inside the window as "MM-DD HH:MM" in UTC, plus each length in minutes.
fn read(text: &str, from: &str, to: &str) -> Result<Vec<(String, i64)>> {
    Ok(busy_times(text, utc(from), utc(to))?
        .into_iter()
        .map(|(a, b)| {
            let t = chrono::DateTime::from_timestamp(a, 0).unwrap();
            (t.format("%m-%d %H:%M").to_string(), (b - a) / 60)
        })
        .collect())
}
fn starts(text: &str, from: &str, to: &str) -> Vec<String> {
    read(text, from, to).unwrap().into_iter().map(|x| x.0).collect()
}
#[test]
fn recurrence_and_exceptions() {
    // Riyadh is UTC+3, so 09:00 there is 06:00 UTC.
    let weekly = event("DTSTART;TZID=Riyadh:20260104T090000|DTEND;TZID=Riyadh:20260104T100000|RRULE:FREQ=WEEKLY;BYDAY=SU,TU;UNTIL=20260120T055959Z|EXDATE;TZID=Riyadh:20260111T090000");
    assert_eq!(
        starts(&weekly, "2026-01-01 00:00", "2026-02-01 00:00"),
        ["01-04 06:00", "01-06 06:00", "01-13 06:00", "01-18 06:00"]
    );
    let nth = |r: &str| {
        starts(
            &event(&format!("DTSTART:20250114T080000Z|DURATION:PT45M|RRULE:{r}")),
            "2026-01-01 00:00",
            "2026-04-01 00:00",
        )
    };
    assert_eq!(nth("FREQ=MONTHLY;BYDAY=2TU"), ["01-13 08:00", "02-10 08:00", "03-10 08:00"]);
    // The last working day of each month, the usual Outlook form.
    assert_eq!(nth("FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1"), ["01-30 08:00", "02-27 08:00", "03-31 08:00"]);
    assert_eq!(nth("FREQ=MONTHLY;BYMONTHDAY=-1;INTERVAL=2"), ["01-31 08:00", "03-31 08:00"]);
    assert_eq!(nth("FREQ=YEARLY;BYMONTH=3;BYDAY=1MO"), ["03-02 08:00"]);
    assert_eq!(nth("FREQ=DAILY;INTERVAL=30;COUNT=13"), ["01-09 08:00"]);
    // The 31st simply does not exist in short months.
    let day31 = event("DTSTART:20250131T080000Z|DURATION:PT1H|RRULE:FREQ=MONTHLY");
    assert_eq!(starts(&day31, "2026-01-01 00:00", "2026-04-01 00:00"), ["01-31 08:00", "03-31 08:00"]);
    // One moved and one cancelled occurrence of a series.
    let moved = cal("BEGIN:VEVENT\r\nUID:s\r\nDTSTART:20260105T080000Z\r\nDTEND:20260105T090000Z\r\nRRULE:FREQ=DAILY;COUNT=4\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:s\r\nRECURRENCE-ID:20260106T080000Z\r\nDTSTART:20260106T150000Z\r\nDTEND:20260106T153000Z\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:s\r\nRECURRENCE-ID:20260107T080000Z\r\nDTSTART:20260107T080000Z\r\nDTEND:20260107T090000Z\r\nSTATUS:CANCELLED\r\nEND:VEVENT\r\n");
    assert_eq!(starts(&moved, "2026-01-01 00:00", "2026-02-01 00:00"), ["01-05 08:00", "01-06 15:00", "01-08 08:00"]);
    println!("PASS ICS recurrence: weekly, nth weekday, last working day, month end, COUNT, UNTIL, EXDATE, moved and cancelled");
}
#[test]
fn zones_and_all_day() {
    // 09:00 in London is 09:00 UTC in winter and 08:00 UTC after 29 March 2026.
    let london = event("DTSTART;TZID=\"Europe/London\":20250106T090000|DTEND;TZID=Europe/London:20250106T093000|RRULE:FREQ=WEEKLY");
    assert_eq!(
        read(&london, "2026-03-22 00:00", "2026-04-07 00:00").unwrap(),
        [("03-23 09:00".to_string(), 30), ("03-30 08:00".into(), 30), ("04-06 08:00".into(), 30)]
    );
    let midnight = |d: u32| {
        NaiveDate::from_ymd_opt(2026, 1, d).unwrap().and_time(NaiveTime::MIN).and_local_timezone(Local).unwrap().timestamp()
    };
    let span = (midnight(1), midnight(28));
    let days = |b: &str| busy_times(&event(b), span.0, span.1).unwrap();
    // All-day events follow this PC's midnight. The end date is not included.
    assert_eq!(days("DTSTART;VALUE=DATE:20260110|DTEND;VALUE=DATE:20260112"), [(midnight(10), midnight(12))]);
    assert_eq!(days("DTSTART;VALUE=DATE:20260110"), [(midnight(10), midnight(11))]);
    assert_eq!(days("DTSTART;VALUE=DATE:20260110|TRANSP:TRANSPARENT"), []);
    assert_eq!(days("DTSTART;VALUE=DATE:20260110|X-MICROSOFT-CDO-BUSYSTATUS:FREE"), []);
    assert_eq!(
        days("DTSTART;VALUE=DATE:20260110|RRULE:FREQ=DAILY;COUNT=5|EXDATE;VALUE=DATE:20260112"),
        [(midnight(10), midnight(12)), (midnight(13), midnight(15))]
    );
    // Floating times are this PC's clock.
    assert_eq!(days("DTSTART:20260110T090000|DTEND:20260110T100000"), [(midnight(10) + 32400, midnight(10) + 36000)]);
    println!("PASS ICS time zones across a clock change, all-day events, free events and floating times");
}
#[test]
fn malformed_means_no_calendar() {
    let good = "DTSTART:20260110T090000Z|DTEND:20260110T100000Z";
    assert_eq!(read(&event(good), "2026-01-01 00:00", "2026-02-01 00:00").unwrap().len(), 1);
    let whole = event(good);
    let mut bad = vec![
        String::new(),
        "hello".into(),
        "\0\u{1}\u{2}PK".into(),
        whole[..whole.len() - 20].into(),
        whole.replace("END:VEVENT\r\n", ""),
        whole.clone() + "BEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n",
        cal("BEGIN:VEVENT\r\nUID:x\r\nEND:VEVENT\r\n"),
        format!("BEGIN:VCALENDAR\r\n{}", "BEGIN:VEVENT\r\n".repeat(40)),
    ];
    for b in [
        "DTSTART:20261399T090000Z",
        "DTSTART:2026",
        "DTSTART:\u{662}\u{660}\u{662}\u{666}",
        "DTSTART;TZID=Nowhere/Place:20260110T090000",
        "DTSTART:20260110T090000Z|DTEND:20260109T090000Z",
        "DTSTART:20260110T090000Z|DTEND;VALUE=DATE:20260111",
        "DTSTART:20260110T090000Z|DURATION:PT",
        "DTSTART:20260110T090000Z|DURATION:P99999999999999D",
        "DTSTART:20260110T090000Z|RRULE:FREQ=SECONDLY",
        "DTSTART:20260110T090000Z|RRULE:FREQ=DAILY;BYHOUR=9",
        "DTSTART:20260110T090000Z|RRULE:FREQ=DAILY;INTERVAL=0",
        "DTSTART:20260110T090000Z|RRULE:FREQ=WEEKLY;BYDAY=XX",
        "DTSTART:20260110T090000Z|RRULE:FREQ=WEEKLY;BYDAY=\u{e9}\u{e9}",
        "DTSTART:20260110T090000Z|RRULE:nonsense",
        "DTSTART:20260110T090000Z|RECURRENCE-ID;RANGE=THISANDFUTURE:20260110T090000Z",
    ] {
        bad.push(event(b));
    }
    for b in &bad {
        assert!(busy_times(b, utc("2026-01-01 00:00"), utc("2026-02-01 00:00")).is_err(), "{b:.300}");
    }
    // Repetition that would cost too much work is refused, quickly.
    let t = std::time::Instant::now();
    let heavy = "BEGIN:VEVENT\r\nUID:h\r\nDTSTART:00010101T000000Z\r\nDURATION:PT1M\r\nRRULE:FREQ=DAILY;COUNT=999999999\r\nEND:VEVENT\r\n".repeat(4000);
    assert!(busy_times(&cal(&heavy), utc("2026-01-01 00:00"), utc("2026-02-01 00:00")).is_err());
    let many = "BEGIN:VEVENT\r\nDTSTART:20260110T090000Z\r\nEND:VEVENT\r\n".repeat(MAX_EVENTS + 1);
    assert!(busy_times(&cal(&many), utc("2026-01-01 00:00"), utc("2026-02-01 00:00")).is_err());
    assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
    println!("PASS {} malformed files and two oversized ones mean no calendar", bad.len());
}
#[test]
fn file_limits_and_places() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("work.ics");
    let p = file.to_str().unwrap();
    assert_eq!(load(p), Err("missing"));
    let soon = |m: i64| (chrono::Utc::now() + TimeDelta::minutes(m)).format("%Y%m%dT%H%M%SZ").to_string();
    fs::write(&file, event(&format!("DTSTART:{}|DTEND:{}", soon(-5), soon(25))))?;
    let c = Calendar { stamp: None, busy: load(p).unwrap(), problem: None };
    let end = c.busy(now()).unwrap();
    assert!((1490..=1500).contains(&(end - now())) && c.busy(end).is_none());
    assert!(!format!("{:?}", c.busy).contains("CANARY"));
    fs::write(&file, "x".repeat(MAX_BYTES as usize + 1))?;
    assert_eq!(load(p), Err("size"));
    for bad in ["work.ics", r"C:\x\work.txt", r"\\server\share\work.ics", r"\\?\UNC\s\x\a.ics", r"\\.\pipe\a.ics", ""] {
        assert!(path(bad).is_err(), "{bad}");
    }
    println!("PASS calendar file: local .ics only, 4 MiB cap, missing file, busy until its end");
    Ok(())
}
