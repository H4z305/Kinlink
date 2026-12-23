use super::*;

/// Printed tables. Al-Mowaten newspaper, quoting the Umm al-Qura calendar, both in Ramadan:
/// 9 Ramadan 1439 (25 May 2018)  https://www.almowaten.net/2018/05/ "إمساكية اليوم التاسع من رمضان ومواقيت الصلاة"
/// 15 Ramadan 1441 (8 May 2020)  https://www.almowaten.net/2020/05/ "موعد أذان المغرب يوم الجمعة 15 رمضان ومواقيت الصلاة"
/// Fajr, Dhuhr, Asr, Maghrib, Isha in UTC+3. Sunrise is printed too but Kinlink has no sunrise window.
const PRINTED: &[(i32, u32, u32, &str)] = &[
    (
        2018,
        5,
        25,
        "makkah 04:14 12:18 15:33 18:57 20:57
madinah 04:06 12:19 15:42 19:03 21:03
riyadh 03:37 11:51 15:14 18:35 20:35
buraydah 03:43 12:02 15:29 18:50 20:50
dammam 03:18 11:37 15:05 18:25 20:25
abha 04:11 12:07 15:25 18:40 20:40
tabuk 04:05 12:31 16:04 19:23 21:23
hail 03:48 12:11 15:41 19:01 21:01
arar 03:38 12:13 15:52 19:11 21:11
jazan 04:15 12:07 15:26 18:38 20:38
najran 04:06 12:01 15:19 18:32 20:32
al-bahah 04:11 12:12 15:27 18:48 20:48
sakaka 03:45 12:17 15:53 19:12 21:12",
    ),
    (
        2020,
        5,
        8,
        "makkah 04:23 12:18 15:37 18:50 20:50
madinah 04:16 12:18 15:45 18:55 20:55
riyadh 03:48 11:50 15:17 18:27 20:27
buraydah 03:54 12:01 15:31 18:41 20:41
dammam 03:29 11:37 15:07 18:16 20:16
abha 04:19 12:07 15:18 18:34 20:34
tabuk 04:18 12:31 16:05 19:14 21:14
hail 04:00 12:10 15:42 18:52 20:52
arar 03:52 12:13 15:52 19:00 21:00
jazan 04:22 12:07 15:17 18:32 20:32
najran 04:14 12:00 15:10 18:26 20:26
al-bahah 04:20 12:11 15:27 18:41 20:41
sakaka 03:59 12:16 15:53 19:02 21:02",
    ),
];
/// An independent calculator, for the seasons and methods the printed tables do not cover. Aladhan
/// (Islamic Network) API, https://api.aladhan.com/v1/timings/DD-MM-YYYY , read on 22 December 2026.
/// Date, city, method, Hanafi Asr, UTC offset, then the five times.
const CALCULATED: &str = "2026-01-15 makkah umm_al_qura 0 3 05:41 12:30 15:37 17:59 19:29
2026-01-15 riyadh umm_al_qura 0 3 05:17 12:02 15:05 17:26 18:56
2026-01-15 buraydah umm_al_qura 0 3 05:30 12:13 15:13 17:34 19:04
2026-03-01 makkah umm_al_qura 0 3 05:25 12:33 15:54 18:25 20:25
2026-03-01 riyadh umm_al_qura 0 3 04:58 12:05 15:25 17:55 19:55
2026-03-01 buraydah umm_al_qura 0 3 05:09 12:16 15:36 18:05 20:05
2026-06-21 makkah umm_al_qura 0 3 04:11 12:22 15:42 19:06 20:36
2026-06-21 riyadh umm_al_qura 0 3 03:33 11:55 15:16 18:45 20:15
2026-06-21 buraydah umm_al_qura 0 3 03:38 12:06 15:31 19:00 20:30
2026-10-05 makkah umm_al_qura 0 3 04:57 12:09 15:33 18:05 19:35
2026-10-05 riyadh umm_al_qura 0 3 04:29 11:42 15:05 17:36 19:06
2026-10-05 buraydah umm_al_qura 0 3 04:39 11:53 15:16 17:46 19:16
2026-01-15 cairo egypt 0 2 05:21 12:04 14:57 17:17 18:39
2026-06-21 cairo egypt 0 3 04:08 12:57 16:32 19:59 21:33
2026-10-05 karachi karachi 1 5 05:10 12:20 16:36 18:15 19:31
2026-10-05 kuala-lumpur mwl 0 8 05:51 13:02 16:15 19:04 20:09
2026-01-15 new-york isna 0 -5 05:58 12:06 14:34 16:53 18:14";

fn at(city: &str, method: Method) -> Prayer {
    Prayer { on: true, city: city.into(), method, ..Default::default() }
}
/// Largest difference in seconds against "HH:MM" words. Tables print whole minutes and may round either way.
fn worst(p: &Prayer, day: NaiveDate, offset: i64, words: &[&str]) -> i64 {
    let midnight = day.and_time(Default::default()).and_utc().timestamp() - offset * 3600;
    let got = p.times(day).unwrap();
    assert_eq!(words.len(), 5);
    words
        .iter()
        .zip(got)
        .map(|(w, g)| {
            let t = chrono::NaiveTime::parse_from_str(w, "%H:%M").unwrap();
            let want = midnight + i64::from(chrono::Timelike::num_seconds_from_midnight(&t));
            (g - want).abs()
        })
        .max()
        .unwrap()
}
#[test]
fn published_reference_times() {
    let mut n = 0;
    let mut most = 0;
    for (y, m, d, table) in PRINTED {
        let day = NaiveDate::from_ymd_opt(*y, *m, *d).unwrap();
        for line in table.lines() {
            let w: Vec<_> = line.split(' ').collect();
            let off = worst(&at(w[0], UmmAlQura), day, 3, &w[1..]);
            assert!(off <= 90, "{day} {line}: {off} s");
            most = most.max(off);
            n += 1;
        }
    }
    println!("PASS printed Umm al-Qura tables: {n} city days, largest difference {most} s");
    (n, most) = (0, 0);
    for line in CALCULATED.lines() {
        let w: Vec<_> = line.split(' ').collect();
        let mut p = at(w[1], serde_json::from_value(json!(w[2])).unwrap());
        p.hanafi = w[3] == "1";
        let off = worst(&p, w[0].parse().unwrap(), w[4].parse().unwrap(), &w[5..]);
        assert!(off <= 90, "{line}: {off} s");
        most = most.max(off);
        n += 1;
    }
    println!("PASS independent calculator: {n} city days, five methods, largest difference {most} s");
}
#[test]
fn quiet_windows() {
    let day = NaiveDate::from_ymd_opt(2026, 3, 1).unwrap();
    let mut p = at("riyadh", UmmAlQura);
    p.before = [5, 0, 0, 10, 0];
    p.after = [30, 20, 20, 120, 25];
    for (y, m, d) in [(2026, 1, 15), (2026, 3, 1), (2026, 6, 21), (2026, 10, 5)] {
        let day = NaiveDate::from_ymd_opt(y, m, d).unwrap();
        for ([from, t, to], mins) in p.windows(day).unwrap().into_iter().zip(p.before) {
            assert_eq!(t - from, 60 * i64::from(mins));
            // Maghrib runs into Isha here, so those two are one window that ends with the later of them.
            let w = p.windows(day).unwrap();
            let last = w[3][2].max(w[4][2]);
            let end = if from >= w[3][0] { last } else { to };
            assert_eq!(p.held(from as u64), Some(end as u64));
            assert_eq!(p.held(end as u64 - 1), Some(end as u64));
            assert_eq!(p.held(end as u64), None);
            assert!(from >= w[4][0] || p.held(from as u64 - 1).is_none());
        }
    }
    // 1 March 2026 is in Ramadan: Isha is 120 minutes after Maghrib. A month later it is 90.
    let gap = |d: NaiveDate| p.times(d).map(|t| t[4] - t[3]);
    assert_eq!(gap(day), Some(7200));
    assert_eq!(gap(day + chrono::Duration::days(31)), Some(5400));
    p.on = false;
    assert_eq!(p.held(p.times(day).unwrap()[1] as u64), None);
    // Places whose evening falls on the next UTC date still get their window.
    let la = Prayer { on: true, city: "custom".into(), lat: 34.05, lon: -118.24, method: Isna, ..Default::default() };
    let t = la.times(day).unwrap();
    assert!(chrono::DateTime::from_timestamp(t[4], 0).unwrap().date_naive() > day);
    assert!(la.held(t[4] as u64).is_some());
    // Polar night: no window rather than a wrong one. White nights: the published fallback, in order.
    let mut far = la.clone();
    (far.lat, far.lon) = (78.2, 15.6);
    assert!(far.times(NaiveDate::from_ymd_opt(2026, 12, 21).unwrap()).is_none());
    (far.lat, far.lon, far.method) = (59.33, 18.07, Mwl);
    let t = far.times(NaiveDate::from_ymd_opt(2026, 6, 21).unwrap()).unwrap();
    assert!(t.windows(2).all(|w| w[0] < w[1]));
    println!("PASS quiet windows: edges, merged Maghrib and Isha, Ramadan Isha rule, UTC date change, polar day");
}
#[test]
fn bad_choices_are_refused() {
    let ok = Prayer::default();
    assert!(ok.validate().is_ok());
    for bad in [
        Prayer { city: "atlantis".into(), ..ok.clone() },
        Prayer { city: "custom".into(), lat: 91., ..ok.clone() },
        Prayer { lon: f64::NAN, ..ok.clone() },
        Prayer { after: [0, 0, 0, 0, 121], ..ok.clone() },
    ] {
        assert!(bad.validate().is_err());
    }
}
