use super::*;
use crate::markets::{pulse_gold_open, pulse_gold_time, pulse_market_session};
use serde_json::Value;
use std::collections::BTreeMap;
const EPOCH: i64 = 62_135_596_800;
const UNIT: i64 = 10_000_000;
fn ticks(t: i64) -> i64 {
    (t + EPOCH + 28800) * UNIT
}
pub(super) fn gold_open(t: i64) -> bool {
    pulse_gold_open(ticks(t)) != 0
}
fn gold_time(t: i64, sec: i64) -> i64 {
    pulse_gold_time(ticks(t), sec * UNIT) / UNIT - EPOCH - 28800
}
pub(super) fn session(i: usize, t: i64) -> i64 {
    let local = if i == 0 {
        t
    } else {
        let (y, ..) = util::date(t);
        let sunday = |m, h| {
            let first = util::stamp(y, m, 1, h, 0, 0);
            first + (3 - first.div_euclid(DAY)).rem_euclid(7) * DAY
        };
        let summer = t >= sunday(3, 15) + 7 * DAY && t < sunday(11, 14);
        t - if summer { 43200 } else { 46800 }
    };
    pulse_market_session(ticks(local), (i == 0) as i32) / UNIT - EPOCH - 28800
}
pub(crate) fn date_parts(raw: &str) -> Vec<i32> {
    raw.split(|ch: char| !ch.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse().ok())
        .collect()
}
pub(crate) fn checked_time(y: i32, m: i32, d: i32, h: i32, n: i32, s: i32) -> Option<i64> {
    if !(1900..=2200).contains(&y)
        || !(1..=12).contains(&m)
        || !(1..=31).contains(&d)
        || !(0..24).contains(&h)
        || !(0..60).contains(&n)
        || !(0..60).contains(&s)
    {
        return None;
    }
    let t = util::stamp(y, m, d, h, n, s);
    (util::date(t) == (y, m, d, h, n, s)).then_some(t)
}
fn timestamp(raw: &str) -> Option<i64> {
    let a = date_parts(raw);
    if !(3..=6).contains(&a.len()) {
        return None;
    }
    let v = |i: usize| a.get(i).copied().unwrap_or(0);
    checked_time(v(0), v(1), v(2), v(3), v(4), v(5))
}
fn value(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str()?.parse().ok())
}
const CODE: [&str; 5] = [
    "Au99.99",
    "XAUUSD.OTC",
    "DXY.OTC",
    "US10YR.OTC",
    "AU9999.SGE",
];
fn parse(i: usize, daily: bool, east: bool, q: &Value, now: i64) -> Option<Vec<Point>> {
    let mut points = BTreeMap::new();
    let mut put = |t: i64, x: f64| {
        if x > 0.0 && x < 1e6 && t <= now {
            points.insert(
                t,
                Point {
                    t,
                    x,
                    east,
                    wscn: i == 4,
                },
            );
        }
    };
    if east {
        let b = &q["data"];
        if q["rc"] != 0 || b["code"] != "AU9999" || b["market"] != 118 {
            return None;
        }
        for line in b["trends"].as_array()? {
            let Some(s) = line.as_str() else { continue };
            let mut cols = s.split(',');
            let Some(at) = cols.next().and_then(timestamp) else {
                continue;
            };
            if gold_open(at) {
                put(at, cols.nth(1).and_then(|p| p.parse().ok()).unwrap_or(0.0));
            }
        }
    } else if i == 0 && daily {
        for r in q["time"].as_array()? {
            if let Some(at) = r[0].as_str().and_then(timestamp) {
                put(midnight(at), value(&r[2]).unwrap_or(0.0));
            }
        }
    } else if i == 0 {
        if q["heyue"] != CODE[i] {
            return None;
        }
        let stamp = timestamp(q["delaystr"].as_str()?)?;
        let trade = midnight(stamp);
        let cutoff = gold_time(trade, stamp - trade);
        let times = q["times"].as_array()?;
        let data = q["data"].as_array()?;
        if cutoff > now + 180 || times.len() != data.len() {
            return None;
        }
        for (clock, v) in times.iter().zip(data) {
            let a = date_parts(clock.as_str().unwrap_or(""));
            if a.len() != 2 || a[0] >= 24 || a[1] >= 60 {
                continue;
            }
            let at = gold_time(trade, (a[0] * 3600 + a[1] * 60) as i64);
            if at <= cutoff && gold_open(at) {
                put(at, value(v).unwrap_or(0.0));
            }
        }
    } else {
        let b = &q["data"]["candle"][CODE[i]];
        if q["code"] != 20000
            || b["securities_type"] != ["", "commodity", "forex", "bond", "commodity"][i]
        {
            return None;
        }
        let fields = q["data"]["fields"].as_array()?;
        let ti = fields.iter().position(|v| v == "tick_at")?;
        let xi = fields.iter().position(|v| v == "close_px")?;
        for r in b["lines"].as_array()? {
            if let Some(t) = value(&r[ti])
                .map(|x| x as i64)
                .filter(|t| *t > 0 && *t < now + DAY)
            {
                put(
                    if daily { midnight(t) } else { t },
                    value(&r[xi]).unwrap_or(0.0),
                );
            }
        }
    }
    (points.len() > daily as usize).then(|| points.into_values().collect())
}
pub(super) fn fetch(i: usize, daily: bool, east: bool) -> Option<Vec<Point>> {
    let bytes=if east {
        util::http_extra("https://push2his.eastmoney.com/api/qt/stock/trends2/get?secid=118.AU9999&ndays=2&iscr=0&fields1=f1,f2,f3,f4,f5,f6,f7,f8,f9,f10,f11,f12,f13&fields2=f51,f52,f53",None,Some("https://quote.eastmoney.com/globalfuture/AU9999.html"))
    }else if i==0&&daily {
        util::http_extra("https://www.sge.com.cn/graph/Dailyhq",Some("instid=Au99.99"),None)
    }else if i==0{
        util::http("https://www.sge.com.cn/graph/quotations?instid=Au99.99")
    }else{
        util::http(&format!("https://api-ddc-wscn.awtmt.com/market/kline?prod_code={}&tick_count=310&period_type={}&fields=tick_at,close_px",CODE[i],if daily{86400}else{300}))
    }.ok()?;
    if bytes.len() > 1_048_576 {
        return None;
    }
    parse(
        i,
        daily,
        east,
        &serde_json::from_slice(&bytes).ok()?,
        util::now(),
    )
}
impl Feed {
    pub(super) fn apply(&mut self, mut a: Vec<Point>, daily: bool) {
        let target = if daily {
            &mut self.days
        } else {
            &mut self.bars
        };
        let fail = a.is_empty() || a.last().map(|p| p.t) < target.last().map(|p| p.t);
        if daily {
            self.hist_failed = fail;
            self.history_due = util::now() + if fail { 180 } else { 1800 }
        } else {
            self.failed = fail
        }
        if fail {
            return;
        }
        let end = target.partition_point(|p| p.t < a[0].t);
        let first = end.saturating_sub(310usize.saturating_sub(a.len()));
        target.drain(end..);
        target.drain(..first);
        target.append(&mut a);
    }
    pub(super) fn gold(&mut self, sge: Vec<Point>, east: Vec<Point>) {
        self.sge = sge.last().filter(|p| !p.wscn).map(|p| p.t);
        self.wscn = sge.last().filter(|p| p.wscn).map(|p| p.t);
        self.east = east.last().map(|p| p.t);
        let incoming = self.sge.max(self.east).max(self.wscn);
        let stored = self.bars.last().map(|p| p.t);
        self.cached = stored > incoming;
        self.failed = incoming.is_none();
        let Some(t) = incoming else { return };
        let first = stored.unwrap_or(0).max(t) - DAY;
        let mut merged: BTreeMap<_, _> = self
            .bars
            .drain(..)
            .filter(|p| p.t >= first)
            .map(|p| (p.t, p))
            .collect();
        for p in east {
            if p.t >= first && (p.t == t || merged.get(&p.t).is_none_or(|old| old.east || old.wscn))
            {
                merged.insert(p.t, p);
            }
        }
        for p in sge {
            if p.t >= first && (!p.wscn || merged.get(&p.t).is_none_or(|old| old.wscn)) {
                merged.insert(p.t, p);
            }
        }
        self.bars = merged.into_values().collect();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gold_filter() {
        let q = serde_json::json!({"heyue":"Au99.99","delaystr":"2026年12月28日 10:00:00","times":["20:00","09:00","11:00"],"data":[12,13,14]});
        let v = parse(0, false, false, &q, util::stamp(2026, 12, 28, 11, 0, 0)).unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].t, util::stamp(2026, 12, 25, 20, 0, 0));
        assert_eq!(session(0, v[0].t), util::stamp(2026, 12, 28, 0, 0, 0));
    }
    #[test]
    fn summer_session() {
        let t = util::stamp(2026, 7, 7, 5, 30, 0);
        assert_eq!(session(2, t), midnight(t));
        let t = util::stamp(2026, 1, 6, 5, 30, 0);
        assert_eq!(session(2, t), midnight(t) - DAY);
    }
}
