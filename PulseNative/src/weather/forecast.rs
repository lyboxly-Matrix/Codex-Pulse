//! Input normalization, three-model alignment and the compatible v2 cache.
//! All timestamps inside Forecast are absolute seconds. Offset is the local
//! UTC offset returned by the provider for the selected place.
use super::*;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

pub(super) const LABELS: [&str; 3] = ["ECMWF IFS", "NOAA GFS", "DWD ICON"];
const MODELS: [&str; 3] = ["ecmwf_ifs", "gfs_global", "icon_global"];
const BEIJING: i64 = 8 * 3600;
const DAY: i64 = 86400;
const CACHE: &str = "forecast-v2.json";
const MISSING: f64 = f64::NAN;

#[derive(Clone, PartialEq, Debug)]
pub(super) struct City {
    pub name: String,
    pub region: String,
    pub country: String,
    lat: f64,
    lon: f64,
}
impl City {
    pub fn wuxi() -> Self {
        Self {
            name: "无锡".into(),
            region: "江苏".into(),
            country: "中国".into(),
            lat: 31.57,
            lon: 120.30,
        }
    }
    pub fn shanghai() -> Self {
        Self {
            name: "上海".into(),
            region: String::new(),
            country: "中国".into(),
            lat: 31.23,
            lon: 121.47,
        }
    }
    pub fn is_wuxi(&self) -> bool {
        self.name.starts_with("无锡") || self.name.eq_ignore_ascii_case("wuxi")
    }
    pub fn label(&self) -> String {
        let mut words = Vec::new();
        for s in [&self.name, &self.region, &self.country] {
            if !s.is_empty() && !words.contains(&s.as_str()) {
                words.push(s.as_str())
            }
        }
        words.join(" · ")
    }
    fn parse(v: &Value) -> Option<Self> {
        let get = |key: &str| {
            v[key]
                .as_str()
                .unwrap_or("")
                .trim()
                .chars()
                .filter(|c| !c.is_control())
                .take(80)
                .collect::<String>()
        };
        let city = Self {
            name: get("name"),
            region: get("admin1"),
            country: get("country"),
            lat: v["latitude"].as_f64()?,
            lon: v["longitude"].as_f64()?,
        };
        (!city.name.is_empty() && city.lat.abs() <= 90.0 && city.lon.abs() <= 180.0).then_some(city)
    }
    fn value(&self) -> Value {
        json!({"name":self.name,"admin1":self.region,"country":self.country,"latitude":self.lat,"longitude":self.lon})
    }
}
pub(super) fn lookup(query: &str) -> Result<Vec<City>, String> {
    let escaped = query
        .trim()
        .as_bytes()
        .iter()
        .map(|b| format!("%{b:02X}"))
        .collect::<String>();
    let data = util::http(&format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={escaped}&count=6&language=zh"
    ))?;
    if data.len() > 256 * 1024 {
        return Err("城市响应过大".into());
    }
    let v: Value = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
    if v["error"] == true {
        return Err("城市请求失败".into());
    }
    Ok(v["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(City::parse)
        .take(6)
        .collect())
}

#[derive(Clone, Copy)]
pub(super) struct Day {
    pub low: f64,
    pub high: f64,
    pub code: i32,
    pub chance: f64,
}
pub(super) struct Forecast {
    pub timestamp: i64,
    pub midnight: i64,
    pub offset: i64,
    pub current: Hour,
    pub humidity: f64,
    pub days: Vec<Day>,
    pub hours: Vec<Hour>,
}
pub(super) struct Record {
    pub city: City,
    pub forecasts: [Option<Forecast>; 3],
    pub primary: usize,
    pub grid: Vec<Hour>,
}

fn bounded(v: &Value, min: f64, max: f64) -> f64 {
    v.as_f64()
        .filter(|v| (min..=max).contains(v))
        .unwrap_or(MISSING)
}
fn code(v: &Value) -> i32 {
    v.as_i64()
        .and_then(|v| i32::try_from(v).ok())
        .filter(|&n| condition(n) != "未知")
        .unwrap_or(-1)
}
fn observations<'a>(v: &'a Value, k: &str, i: usize, count: usize) -> &'a Value {
    if count == 0 {
        &v[k]
    } else {
        v[k].as_array()
            .filter(|a| a.len() == count)
            .and_then(|a| a.get(i))
            .unwrap_or(&Value::Null)
    }
}
fn hour(v: &Value, i: usize, count: usize) -> Hour {
    let get = |k: &str| observations(v, k, i, count);
    Hour {
        apparent: bounded(get("apparent_temperature"), -160., 140.),
        temperature: bounded(get("temperature_2m"), -120., 80.),
        wind: bounded(get("wind_speed_10m"), 0., 200.),
        direction: bounded(get("wind_direction_10m"), 0., 360.),
        gust: bounded(get("wind_gusts_10m"), 0., 200.),
        rain: bounded(get("precipitation"), 0., 1000.),
        chance: bounded(get("precipitation_probability"), 0., 100.),
        daylight: get("is_day")
            .as_i64()
            .filter(|n| *n == 0 || *n == 1)
            .unwrap_or(-1) as i32,
        code: code(get("weather_code")),
    }
}
fn ymd(display: i64) -> String {
    let (y, m, d, ..) = util::date(display);
    format!("{y:04}-{m:02}-{d:02}")
}
fn local_stamp(s: &str) -> Option<i64> {
    if s.len() != 16 || !s.is_ascii() {
        return None;
    }
    let read = |a, b| s.get(a..b)?.parse::<i32>().ok();
    let (y, m, d, h, min) = (
        read(0, 4)?,
        read(5, 7)?,
        read(8, 10)?,
        read(11, 13)?,
        read(14, 16)?,
    );
    if !(1971..=9998).contains(&y)
        || !(1..=12).contains(&m)
        || !(1..=31).contains(&d)
        || h > 23
        || min > 59
    {
        return None;
    }
    let t = util::stamp(y, m, d, h, min, 0);
    (util::date(t) == (y, m, d, h, min, 0) && s == format!("{}T{h:02}:{min:02}", ymd(t)))
        .then_some(t)
}
impl Forecast {
    fn parse(v: &Value, cache: bool) -> Option<Self> {
        let offset = v["utc_offset_seconds"].as_i64()?;
        if !(-50400..=50400).contains(&offset) {
            return None;
        }
        let now = &v["current"];
        let stamp = local_stamp(now["time"].as_str()?)?;
        let (y, m, d, ..) = util::date(stamp);
        let start = util::stamp(y, m, d, 0, 0, 0);
        let current = hour(now, 0, 0);
        if !current.temperature.is_finite() || current.code < 0 {
            return None;
        }
        let daily = &v["daily"];
        let dates = daily["time"].as_array()?;
        let n = dates.len();
        if !(n == 7 || cache && n == 5) {
            return None;
        }
        let mut days = Vec::with_capacity(n);
        for (i, date) in dates.iter().enumerate() {
            if date.as_str()? != ymd(start + i as i64 * DAY) {
                return None;
            }
            let get = |k: &str| observations(daily, k, i, n);
            let low = bounded(get("temperature_2m_min"), -120., 80.);
            let high = bounded(get("temperature_2m_max"), -120., 80.);
            if !low.is_finite() || !high.is_finite() || low > high {
                return None;
            }
            days.push(Day {
                low,
                high,
                code: code(get("weather_code")),
                chance: bounded(get("precipitation_probability_max"), 0., 100.),
            });
        }
        let hourly = &v["hourly"];
        let stamps = hourly["time"].as_array()?;
        if stamps.len() < n * 24 || stamps.len() > 8 * 24 {
            return None;
        }
        let mut hours = Vec::with_capacity(n * 24);
        for (i, time) in stamps.iter().enumerate() {
            let day = ymd(start + (i / 24) as i64 * DAY);
            if time.as_str()? != format!("{day}T{:02}:00", i % 24) {
                return None;
            }
            if i < n * 24 {
                hours.push(hour(hourly, i, stamps.len()))
            }
        }
        Some(Self {
            timestamp: stamp + BEIJING - offset,
            midnight: start + BEIJING - offset,
            offset,
            current,
            humidity: bounded(&now["relative_humidity_2m"], 0., 100.),
            days,
            hours,
        })
    }
    pub fn local(&self, utc: i64) -> i64 {
        utc + self.offset - BEIJING
    }
    pub fn fresh(&self, utc: i64) -> bool {
        (self.midnight..self.midnight + DAY).contains(&utc)
            && (-600..7200).contains(&(utc - self.timestamp))
    }
}
impl Record {
    pub fn data(&self) -> &Forecast {
        self.forecasts[self.primary]
            .as_ref()
            .expect("selected forecast")
    }
    pub fn fresh(&self, now: i64) -> bool {
        self.forecasts.iter().flatten().all(|v| v.fresh(now))
    }
    pub fn count(&self) -> usize {
        self.forecasts.iter().flatten().count()
    }
    fn align(city: City, mut forecasts: [Option<Forecast>; 3]) -> Option<Self> {
        let mut index = [football::Source {
            minute: -1,
            offset: 0,
            days: 0,
        }; 3];
        let mut samples = Vec::with_capacity(39);
        let any = forecasts.iter().flatten().next()?;
        for (i, opt) in forecasts.iter().enumerate() {
            let f = opt.as_ref().unwrap_or(any);
            let start = ((f.timestamp - f.midnight) / 3600) as usize;
            samples.extend_from_slice(&f.hours[start..start + 13]);
            if opt.is_some() {
                index[i] = football::Source {
                    minute: (f.timestamp + f.offset) / 60,
                    offset: f.offset as i32,
                    days: f.days.len() as i32,
                }
            }
        }
        let (primary, mask) = football::align(&index, &samples)?;
        let mut grid = Vec::new();
        for (i, opt) in forecasts.iter_mut().enumerate() {
            if mask & (1 << i) == 0 {
                *opt = None;
            }
            if let Some(f) = opt {
                grid.extend_from_slice(&f.hours)
            }
        }
        Some(Self {
            city,
            forecasts,
            primary: primary as usize,
            grid,
        })
    }
    fn from_cache(v: &Value) -> Option<Self> {
        let city = City::parse(&v["city"])?;
        let sources = v["sources"].as_array()?;
        if sources.len() != 3 {
            return None;
        }
        Self::align(
            city,
            std::array::from_fn(|i| Forecast::parse(&sources[i], true)),
        )
    }
}

pub(super) fn save(name: &str, data: &[u8]) -> bool {
    let folder = util::home().join("Weather");
    if fs::create_dir_all(&folder).is_err() {
        return false;
    }
    let temp = folder.join(format!("{name}.{}.tmp", std::process::id()));
    fs::write(&temp, data)
        .and_then(|_| fs::rename(&temp, folder.join(name)))
        .is_ok()
}
fn read(root: &Path, key: &str) -> Option<Vec<u8>> {
    let path = root.join("Weather").join(key);
    let meta = fs::symlink_metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > 1_000_000 {
        return None;
    }
    fs::read(path).ok()
}
pub(super) fn restore() -> (Option<Record>, String) {
    let mut data = None;
    let mut gallery = None;
    for root in [util::home(), util::legacy()] {
        if data.is_none() {
            if let Some(bytes) = read(&root, CACHE) {
                if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
                    data = Record::from_cache(&v);
                }
            }
        }
        if gallery.is_none() {
            gallery = read(&root, "gallery.txt").and_then(|v| String::from_utf8(v).ok());
        }
    }
    (data, gallery.unwrap_or_default())
}

fn load_model(city: &City, model: &str) -> Option<(Forecast, Value)> {
    let url=format!(concat!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.4}&longitude={:.4}",
        "&current=temperature_2m,relative_humidity_2m,apparent_temperature,weather_code,wind_speed_10m,wind_direction_10m,is_day",
        "&hourly=temperature_2m,weather_code,precipitation_probability,precipitation,is_day,apparent_temperature,wind_gusts_10m,wind_speed_10m,wind_direction_10m",
        "&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max&wind_speed_unit=ms&timezone=auto&forecast_days=7&models={}"
    ),city.lat,city.lon,model);
    let bytes = util::http(&url).ok()?;
    if bytes.len() > 2 * 1024 * 1024 {
        return None;
    }
    let raw: Value = serde_json::from_slice(&bytes).ok()?;
    let forecast = Forecast::parse(&raw, false)?;
    forecast.fresh(util::now()).then_some((forecast, raw))
}
pub(super) fn fetch(city: City) -> Option<(Record, bool)> {
    let mut models = std::thread::scope(|scope| {
        let place = &city;
        let handles = MODELS.map(|model| scope.spawn(move || load_model(place, model)));
        handles.map(|job| job.join().ok().flatten())
    });
    let mut raw: [Value; 3] = std::array::from_fn(|_| Value::Null);
    let sources = std::array::from_fn(|i| {
        let (f, v) = models[i].take()?;
        raw[i] = v;
        Some(f)
    });
    let record = Record::align(city, sources)?;
    if !record.fresh(util::now()) {
        return None;
    }
    for (i, source) in record.forecasts.iter().enumerate() {
        if source.is_none() {
            raw[i] = Value::Null
        }
    }
    let json = json!({"city":record.city.value(),"sources":raw});
    let saved = serde_json::to_vec(&json)
        .ok()
        .is_some_and(|b| b.len() < 200000 && save(CACHE, &b));
    Some((record, saved))
}

// Deterministic WPF regression fixture. Never used as a fallback for real data.
pub(super) fn sample(fresh: bool) -> Record {
    let day = util::stamp(2026, 12, 31, 0, 0, 0);
    let stamp = day + if fresh { 18 * 3600 + 4 * 60 } else { 12 * 3600 };
    let forecasts = std::array::from_fn(|model| {
        let adjust = [0.0, 0.2, -0.2][model];
        let days: Vec<_> = (0..7)
            .map(|i| Day {
                low: [-1., 3., 1., -5., -3., 0., 2.][i],
                high: [11., 12., 5., 1., 3., 8., 13.][i],
                code: [3, 3, 51, 0, 0, 1, 2][i],
                chance: [0., 0., 6., 10., 0., 14., 4.][i],
            })
            .collect();
        let hours: Vec<_> = (0..168)
            .map(|i| {
                let d = days[i / 24];
                let h = i % 24;
                let f = (1. + ((h as f64 - 14.) * std::f64::consts::PI / 12.).cos()) * 0.5;
                let round = |x: f64| (x * 10.).round_ties_even() / 10.;
                let t = if i < 24 {
                    [
                        3., 3., 2., 1., 1., 0., -1., 0., 1., 3., 5., 7., 8., 9., 11., 10., 9., 7.,
                        6., 5., 5., 4., 4., 3.,
                    ][i]
                } else {
                    round(d.low + (d.high - d.low) * f)
                };
                let apparent = if i < 24 {
                    [
                        -1., -1., -2., -2., -3., -4., -4., -4., -3., -1., 1., 3., 4., 4.4, 5., 4.8,
                        4.5, 3.8, 2.9, 2., 1.3, 0.6, 0.3, -0.4,
                    ][i]
                } else {
                    t - 2.8
                };
                Hour {
                    apparent: round(apparent + adjust),
                    wind: 1.4 + (h % 4) as f64 * 0.2,
                    gust: 5.4,
                    chance: d.chance,
                    rain: 0.,
                    temperature: t,
                    direction: if h <= 16 { 180. } else { 145. },
                    code: d.code,
                    daylight: (7..18).contains(&h) as i32,
                }
            })
            .collect();
        let current = Hour {
            wind: 2.,
            direction: 180.,
            ..hours[((stamp - day) / 3600) as usize]
        };
        Some(Forecast {
            timestamp: stamp,
            midnight: day,
            offset: 28800,
            current,
            humidity: 46.,
            days,
            hours,
        })
    });
    Record::align(City::wuxi(), forecasts).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn source(days: usize) -> Value {
        let start = util::stamp(2026, 12, 31, 0, 0, 0);
        let stamps = (0..days * 24)
            .map(|i| format!("{}T{:02}:00", ymd(start + (i / 24) as i64 * DAY), i % 24))
            .collect::<Vec<_>>();
        json!({"utc_offset_seconds":28800,
               "current":{"time":"2026-12-31T12:15","weather_code":51,"temperature_2m":7},
               "daily":{"time":(0..days).map(|i|ymd(start+i as i64*DAY)).collect::<Vec<_>>(),
                        "temperature_2m_min":vec![1;days],"temperature_2m_max":vec![12;days]},
               "hourly":{"time":stamps,"weather_code":vec![2;days*24],"precipitation":vec![0.1;days*24]}})
    }
    #[test]
    fn cache_recovers_partially_without_inventing_fields() {
        let old = source(5);
        assert!(Forecast::parse(&old, false).is_none());
        let mut invalid = old.clone();
        invalid["hourly"]["time"][1] = json!("2027-02-29T01:00");
        let record =
            Record::from_cache(&json!({"city":City::wuxi().value(),"sources":[invalid,null,old]}))
                .unwrap();
        assert_eq!(
            (record.primary, record.count(), record.data().hours.len()),
            (2, 1, 120)
        );
        assert!(record.data().hours[42].wind.is_nan());
        assert_eq!(football::at(&record.grid, 120, 42).rank, 3);
    }
    #[test]
    fn freshness_and_kickoff_cutoffs() {
        let mut v = source(7);
        let f = Forecast::parse(&v, false).unwrap();
        assert!(f.fresh(f.timestamp - 600) && f.fresh(f.timestamp + 7199));
        assert!(!f.fresh(f.timestamp + 7200));
        v["daily"]["temperature_2m_min"][0] = json!(13);
        assert!(Forecast::parse(&v, false).is_none());
        let rec = sample(true);
        assert_eq!(football::best(&rec.grid, 168, 6, 19).unwrap().start, 157);
        assert_eq!(football::at(&rec.grid, 168, 165).rank, 1);
    }
}
