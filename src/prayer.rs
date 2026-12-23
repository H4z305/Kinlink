//! Prayer-time quiet windows, computed on this PC. No network, and nothing here is ever sent.
//!
//! Sun position and hour angles: the U.S. Naval Observatory low-precision formula as published at
//! https://praytimes.org/docs/calculation . Method angles (same page and https://praytimes.org/docs/methods):
//! Umm al-Qura 18.5 degrees with Isha 90 minutes after Maghrib and 120 in Ramadan, Muslim World League 18/17,
//! Egyptian Survey Authority 19.5/17.5, Karachi 18/18, ISNA 15/15.
//! Ramadan dates: the Umm al-Qura civil calendar, exported from .NET's System.Globalization.UmAlQuraCalendar.
//! A moon-sighting announcement can move the real month by a day, which moves one Isha window by 30 minutes.
//!
//! Times are kept as UTC instants from the coordinates alone, so the PC's time zone cannot shift a window.
use super::*;
use Method::*;
use chrono::{Datelike, NaiveDate};

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub(super) enum Method {
    UmmAlQura,
    Mwl,
    Egypt,
    Karachi,
    Isna,
}
impl Method {
    /// Fajr angle, and the Isha angle when Isha is not a fixed interval after Maghrib.
    fn angles(self) -> (f64, Option<f64>) {
        match self {
            UmmAlQura => (18.5, None),
            Mwl => (18., Some(17.)),
            Egypt => (19.5, Some(17.5)),
            Karachi => (18., Some(18.)),
            Isna => (15., Some(15.)),
        }
    }
}
type City = (&'static str, &'static str, &'static str, f64, f64, Method);
/// Id, English and Arabic name, latitude, longitude, and the method the window suggests for it.
const CITIES: &[City] = &[
    ("makkah", "Makkah", "مكة المكرمة", 21.4225, 39.8262, UmmAlQura),
    ("madinah", "Madinah", "المدينة المنورة", 24.4672, 39.6111, UmmAlQura),
    ("riyadh", "Riyadh", "الرياض", 24.6877, 46.7219, UmmAlQura),
    ("jeddah", "Jeddah", "جدة", 21.5433, 39.1728, UmmAlQura),
    ("taif", "Taif", "الطائف", 21.2703, 40.4158, UmmAlQura),
    ("dammam", "Dammam", "الدمام", 26.4207, 50.0888, UmmAlQura),
    ("khobar", "Khobar", "الخبر", 26.2794, 50.2083, UmmAlQura),
    ("jubail", "Jubail", "الجبيل", 27.0046, 49.6460, UmmAlQura),
    ("hofuf", "Hofuf", "الهفوف", 25.3647, 49.5876, UmmAlQura),
    ("buraydah", "Buraydah", "بريدة", 26.3260, 43.9750, UmmAlQura),
    ("unayzah", "Unayzah", "عنيزة", 26.0843, 43.9935, UmmAlQura),
    ("ar-rass", "Ar Rass", "الرس", 25.8694, 43.4973, UmmAlQura),
    ("hail", "Hail", "حائل", 27.5114, 41.7208, UmmAlQura),
    ("tabuk", "Tabuk", "تبوك", 28.3835, 36.5662, UmmAlQura),
    ("sakaka", "Sakaka", "سكاكا", 29.9697, 40.2064, UmmAlQura),
    ("arar", "Arar", "عرعر", 30.9753, 41.0381, UmmAlQura),
    ("hafar-al-batin", "Hafar Al Batin", "حفر الباطن", 28.4328, 45.9708, UmmAlQura),
    ("yanbu", "Yanbu", "ينبع", 24.0895, 38.0618, UmmAlQura),
    ("al-bahah", "Al Bahah", "الباحة", 20.0129, 41.4677, UmmAlQura),
    ("abha", "Abha", "أبها", 18.2164, 42.5053, UmmAlQura),
    ("khamis-mushait", "Khamis Mushait", "خميس مشيط", 18.3060, 42.7297, UmmAlQura),
    ("jazan", "Jazan", "جازان", 16.8892, 42.5511, UmmAlQura),
    ("najran", "Najran", "نجران", 17.4933, 44.1277, UmmAlQura),
    ("kuwait", "Kuwait City", "الكويت", 29.3759, 47.9774, Mwl),
    ("manama", "Manama", "المنامة", 26.2285, 50.5860, Mwl),
    ("doha", "Doha", "الدوحة", 25.2854, 51.5310, Mwl),
    ("dubai", "Dubai", "دبي", 25.2048, 55.2708, Mwl),
    ("muscat", "Muscat", "مسقط", 23.5880, 58.3829, Mwl),
    ("amman", "Amman", "عمّان", 31.9539, 35.9106, Mwl),
    ("jerusalem", "Jerusalem", "القدس", 31.7683, 35.2137, Mwl),
    ("cairo", "Cairo", "القاهرة", 30.0444, 31.2357, Egypt),
    ("istanbul", "Istanbul", "إسطنبول", 41.0082, 28.9784, Mwl),
    ("karachi", "Karachi", "كراتشي", 24.8607, 67.0011, Karachi),
    ("kuala-lumpur", "Kuala Lumpur", "كوالالمبور", 3.1390, 101.6869, Mwl),
    ("london", "London", "لندن", 51.5074, -0.1278, Mwl),
    ("new-york", "New York", "نيويورك", 40.7128, -74.0060, Isna),
];
/// First day and length of Ramadan, 1439 to 1481 AH.
const RAMADAN: &[(i32, u32, u32, u32)] = &[
    (2018, 5, 16, 30), (2019, 5, 6, 29), (2020, 4, 24, 30), (2021, 4, 13, 30),
    (2022, 4, 2, 30), (2023, 3, 23, 29), (2024, 3, 11, 30), (2025, 3, 1, 29),
    (2026, 2, 18, 30), (2027, 2, 8, 29), (2028, 1, 28, 29), (2029, 1, 16, 29),
    (2030, 1, 5, 30), (2030, 12, 26, 29), (2031, 12, 15, 30), (2032, 12, 4, 29),
    (2033, 11, 23, 30), (2034, 11, 12, 30), (2035, 11, 1, 30), (2036, 10, 20, 30),
    (2037, 10, 10, 29), (2038, 9, 30, 29), (2039, 9, 19, 30), (2040, 9, 7, 30),
    (2041, 8, 28, 29), (2042, 8, 17, 29), (2043, 8, 6, 29), (2044, 7, 26, 29),
    (2045, 7, 15, 30), (2046, 7, 5, 29), (2047, 6, 24, 30), (2048, 6, 12, 30),
    (2049, 6, 2, 29), (2050, 5, 22, 29), (2051, 5, 11, 30), (2052, 4, 30, 29),
    (2053, 4, 20, 29), (2054, 4, 9, 30), (2055, 3, 29, 30), (2056, 3, 17, 30),
    (2057, 3, 6, 30), (2058, 2, 24, 29), (2059, 2, 14, 29),
];
fn ramadan(d: NaiveDate) -> bool {
    RAMADAN.iter().any(|&(y, m, day, len)| {
        NaiveDate::from_ymd_opt(y, m, day)
            .is_some_and(|s| (0..i64::from(len)).contains(&(d - s).num_days()))
    })
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Prayer {
    pub on: bool,
    /// An id from CITIES, or "custom" for lat and lon below.
    pub city: String,
    pub lat: f64,
    pub lon: f64,
    pub method: Method,
    /// Later Asr (shadow twice the height).
    pub hanafi: bool,
    /// Quiet minutes before and after Fajr, Dhuhr, Asr, Maghrib and Isha.
    pub before: [u16; 5],
    pub after: [u16; 5],
}
impl Default for Prayer {
    fn default() -> Self {
        Self {
            on: false,
            city: "riyadh".into(),
            lat: 0.,
            lon: 0.,
            method: UmmAlQura,
            hanafi: false,
            before: [5; 5],
            after: [30, 20, 20, 20, 25],
        }
    }
}
impl Prayer {
    pub fn validate(&self) -> Result<()> {
        ensure!(self.place().is_some(), "unknown city");
        ensure!(
            (-90. ..=90.).contains(&self.lat) && (-180. ..=180.).contains(&self.lon),
            "coordinates"
        );
        ensure!(
            self.before.iter().chain(&self.after).all(|m| *m <= 120),
            "at most 120 minutes"
        );
        Ok(())
    }
    fn place(&self) -> Option<(f64, f64)> {
        if self.city == "custom" {
            return Some((self.lat, self.lon));
        }
        CITIES.iter().find(|c| c.0 == self.city).map(|c| (c.3, c.4))
    }
    /// Fajr, Dhuhr, Asr, Maghrib and Isha as unix seconds for one civil date at the chosen place. None
    /// when the sun does not rise or set there that day: a polar day has no window rather than a wrong one.
    fn times(&self, day: NaiveDate) -> Option<[i64; 5]> {
        let (lat, lon) = self.place()?;
        let (fajr, isha) = self.method.angles();
        let jd = f64::from(day.num_days_from_ce()) + 1721424.5;
        let noon = settle(12. - lon / 15., |h| Some(12. - lon / 15. - sun(jd + h / 24.).1))?;
        // Hours from noon until the sun stands `below` degrees under the horizon.
        let at = |below: f64, h: f64, side: f64| {
            let (dec, eqt) = sun(jd + h / 24.);
            let (s, c) = lat.to_radians().sin_cos();
            let cos = (-below.to_radians().sin() - s * dec.sin()) / (c * dec.cos());
            (-1. ..=1.)
                .contains(&cos)
                .then(|| 12. - lon / 15. - eqt + side * cos.acos().to_degrees() / 15.)
        };
        let rise = settle(noon - 6., |h| at(0.833, h, -1.))?;
        let set = settle(noon + 6., |h| at(0.833, h, 1.))?;
        // Where twilight never gets that deep, use the published angle-based share of the night.
        let share = |angle: f64| angle / 60. * (24. - (set - rise));
        let fajr = settle(noon - 7., |h| at(fajr, h, -1.)).unwrap_or(rise - share(fajr));
        let shadow = if self.hanafi { 2. } else { 1. };
        let asr = settle(noon + 3., |h| {
            let away = (lat.to_radians() - sun(jd + h / 24.).0).abs();
            at(-(1. / (shadow + away.tan())).atan().to_degrees(), h, 1.)
        })?;
        let isha = match isha {
            Some(a) => settle(noon + 7., |h| at(a, h, 1.)).unwrap_or(set + share(a)),
            None => set + if ramadan(day) { 2. } else { 1.5 },
        };
        let midnight = day.and_time(Default::default()).and_utc().timestamp();
        Some([fajr, noon, asr, set, isha].map(|h| midnight + (h * 3600.).round() as i64))
    }
    fn windows(&self, day: NaiveDate) -> Option<[[i64; 3]; 5]> {
        let t = self.times(day)?;
        Some(std::array::from_fn(|i| {
            [
                t[i] - 60 * i64::from(self.before[i]),
                t[i],
                t[i] + 60 * i64::from(self.after[i]),
            ]
        }))
    }
    /// When the quiet window covering `at` ends, or None outside every window. Windows that touch are one.
    pub fn held(&self, at: u64) -> Option<u64> {
        if !self.on {
            return None;
        }
        let at = at as i64;
        let today = chrono::DateTime::from_timestamp(at, 0)?.date_naive();
        let mut all: Vec<_> = (-1..=1)
            .filter_map(|d| self.windows(today + chrono::Duration::days(d)))
            .flatten()
            .collect();
        all.sort();
        let mut end = None;
        for [from, _, to] in all {
            let t = end.unwrap_or(at);
            if from <= t && t < to {
                end = Some(to);
            }
        }
        end.map(|e| e as u64)
    }
    /// For the settings page: the city list and today's windows for these unsaved choices.
    pub fn preview(&self) -> Value {
        let local = |t: i64| {
            chrono::DateTime::from_timestamp(t, 0)
                .map_or(String::new(), |t| t.with_timezone(&chrono::Local).format("%H:%M").to_string())
        };
        let today = self.windows(chrono::Local::now().date_naive());
        json!({
            "cities":CITIES.iter().map(|c| json!([c.0, c.1, c.2, c.5])).collect::<Vec<_>>(),
            "today":today.map(|w| w.map(|x| x.map(local))),
        })
    }
}
/// The sun moves while the hour is being solved, so repeat until it settles (well under a second).
fn settle(mut h: f64, f: impl Fn(f64) -> Option<f64>) -> Option<f64> {
    for _ in 0..5 {
        h = f(h)?;
    }
    Some(h)
}
/// Declination in radians and equation of time in hours.
fn sun(jd: f64) -> (f64, f64) {
    let d = jd - 2451545.;
    let g = (357.529 + 0.98560028 * d).to_radians();
    let q = (280.459 + 0.98564736 * d).rem_euclid(360.);
    let l = (q + 1.915 * g.sin() + 0.020 * (2. * g).sin()).to_radians();
    let e = (23.439 - 0.00000036 * d).to_radians();
    let ra = (e.cos() * l.sin()).atan2(l.cos()).to_degrees() / 15.;
    (
        (e.sin() * l.sin()).asin(),
        (q / 15. - ra + 12.).rem_euclid(24.) - 12.,
    )
}
#[cfg(test)]
mod tests;
