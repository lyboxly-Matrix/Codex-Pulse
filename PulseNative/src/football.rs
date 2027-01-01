//! Forecast selection and football conditions. Each model has a contiguous row
//! of hourly observations. Keep missing observations distinct from measured zeros.

const COLD: f64 = -5.0;
const COOL: f64 = 5.0;
const WARM: f64 = 27.0;
const HOT: f64 = 32.0;
const DAY: usize = 24;
const OUTSIDE_GRID: i32 = -2;

#[derive(Clone, Copy)]
pub struct Hour {
    pub apparent: f64,
    pub wind: f64,
    pub gust: f64,
    pub chance: f64,
    pub rain: f64,
    pub temperature: f64,
    pub direction: f64,
    pub code: i32,
    pub daylight: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reason {
    Missing,
    Storm,
    Ice,
    Wind,
    Hot,
    Cold,
    Fog,
    Rain,
    LikelyRain,
    Slippery,
    PossibleRain,
    Breezy,
    Warm,
    Cool,
    AfterRain,
    Fair,
    FewSources,
    SplitRain,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Agreement {
    Single,
    Storm,
    Insufficient,
    Partial,
    Available,
    Split,
    Consistent,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Advice {
    Normal,
    Storm,
    Mixed,
    Cold,
    Hot,
    ColdRisk,
    HotRisk,
    Risk,
    Missing,
    Cool,
    Warm,
}

#[derive(Clone, Copy, Debug)]
pub struct Match {
    pub start: i32,
    pub rank: i32,
    pub reason: Reason,
    pub agreement: Agreement,
    pub votes: i32,
    pub complete: i32,
    pub dark: i32,
    pub advice: Advice,
    pub cost: f64,
    pub chance: f64,
    pub min_chance: f64,
    pub low: f64,
    pub high: f64,
    pub gust: f64,
    pub before: f64,
}

impl Match {
    fn unknown(start: i32) -> Self {
        Self {
            start,
            rank: 3,
            reason: Reason::Missing,
            agreement: Agreement::Single,
            votes: 0,
            complete: 0,
            dark: 0,
            advice: Advice::Missing,
            cost: 0.0,
            chance: 0.0,
            min_chance: 0.0,
            low: 0.0,
            high: 0.0,
            gust: 0.0,
            before: f64::NAN,
        }
    }

    fn worse_than(&self, other: &Self) -> bool {
        self.rank > other.rank || (self.rank == other.rank && self.cost > other.cost)
    }

    // Reminders are separate from the score. Preserve known extreme temperatures
    // even if another field in the same model is absent.
    fn advice_for(&self, lo: f64, hi: f64) -> Advice {
        if self.reason == Reason::Storm {
            return Advice::Storm;
        }
        if lo < COOL && hi >= WARM {
            return Advice::Mixed;
        }
        if lo <= COLD {
            return Advice::Cold;
        }
        if hi >= HOT {
            return Advice::Hot;
        }
        if self.rank == 2 {
            if lo < COOL {
                return Advice::ColdRisk;
            }
            if hi >= WARM {
                return Advice::HotRisk;
            }
            return Advice::Risk;
        }
        if self.complete == 0 || !lo.is_finite() || !hi.is_finite() {
            return Advice::Missing;
        }
        if self.low < COOL {
            return Advice::Cool;
        }
        if self.high >= WARM {
            return Advice::Warm;
        }
        Advice::Normal
    }
}

// Observations at t, t+1, t+2 cover both ends of a 90-minute match.
// Rain, gust and probability are end-stamped, so use ONLY t+1 and t+2.
fn evaluate(row: &[Hour], t: usize, start: i32) -> Match {
    let mut m = Match::unknown(start);
    let h = &row[t..=t + 2];
    if h.iter().any(|v| v.code == OUTSIDE_GRID) {
        return m;
    }
    if h.iter().any(|v| v.code >= 95) {
        m.rank = 2;
        m.reason = Reason::Storm;
        m.cost = 10000.0;
        return m;
    }
    let mut complete = true;
    let (mut ice, mut wet, mut fog, mut dark) = (false, false, false, false);
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut wind, mut gust, mut chance, mut rain) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
    for v in h {
        complete &= v.code >= 0 && v.apparent.is_finite() && v.wind.is_finite();
        lo = lo.min(v.apparent);
        hi = hi.max(v.apparent);
        wind = wind.max(v.wind);
        ice |= matches!(v.code, 56 | 57 | 66..=77 | 85 | 86);
        wet |= v.code >= 51;
        fog |= matches!(v.code, 45 | 48);
        dark |= v.daylight != 1;
    }
    for v in &h[1..] {
        complete &= v.gust.is_finite() && v.chance.is_finite() && v.rain.is_finite();
        gust = gust.max(v.gust);
        chance = chance.max(v.chance);
        rain = rain.max(v.rain);
    }
    if start >= 3 {
        let mm = row[t - 2].rain + row[t - 1].rain + row[t].rain;
        m.before = (mm * 1_000_000.0).round_ties_even() / 1_000_000.0;
    }
    m.complete = complete as i32;
    // Precedence is intentional. A known severe condition cannot be masked by
    // missing fields, but incomplete readings cannot establish a dry field.
    (m.rank, m.reason) = if ice {
        (2, Reason::Ice)
    } else if gust >= 14.0 || wind >= 10.0 {
        (2, Reason::Wind)
    } else if hi >= HOT {
        (2, Reason::Hot)
    } else if lo <= COLD {
        (2, Reason::Cold)
    } else if fog {
        (2, Reason::Fog)
    } else if rain >= 1.0 {
        (2, Reason::Rain)
    } else if chance >= 70.0 {
        (2, Reason::LikelyRain)
    } else if !complete {
        return m;
    } else if wet || rain > 0.0 {
        (1, Reason::Slippery)
    } else if chance >= 35.0 {
        (1, Reason::PossibleRain)
    } else if gust >= 9.0 || wind >= 6.0 {
        (1, Reason::Breezy)
    } else if hi >= WARM {
        (1, Reason::Warm)
    } else if lo < COOL {
        (1, Reason::Cool)
    } else if m.before >= 1.0 {
        (1, Reason::AfterRain)
    } else {
        (0, Reason::Fair)
    };
    if !complete {
        m.cost = 9000.0;
        return m;
    }
    m.low = lo;
    m.high = hi;
    m.chance = chance;
    m.min_chance = chance;
    m.gust = gust;
    m.dark = dark as i32;
    m.cost = chance
        + rain * 30.0
        + gust * 2.0
        + wind
        + ((hi + lo) * 0.5 - 16.0).abs()
        + if dark { 18.0 } else { 0.0 }
        + if wet { 20.0 } else { 0.0 }
        + if m.before >= 1.0 {
            30.0_f64.min(m.before * 8.0)
        } else {
            0.0
        };
    m
}

fn compare(all: &[Match], start: i32) -> Match {
    if let Some(mut storm) = all.iter().copied().find(|v| v.reason == Reason::Storm) {
        storm.agreement = Agreement::Storm;
        storm.votes = all.iter().filter(|v| v.reason == Reason::Storm).count() as i32;
        return storm;
    }
    let complete = || all.iter().filter(|v| v.complete != 0);
    let votes = complete().count() as i32;
    if let Some(mut risk) = all.iter().copied().find(|v| v.rank == 2) {
        if votes < 2 || !complete().any(|v| v.rank == 2) {
            risk.agreement = if votes < 2 {
                Agreement::Insufficient
            } else {
                Agreement::Partial
            };
            return risk;
        }
    }
    if votes < 2 {
        return Match {
            reason: Reason::FewSources,
            agreement: Agreement::Available,
            votes,
            ..Match::unknown(start)
        };
    }
    let mut worst = &all[0];
    let mut cost = 0.0;
    let mut m = Match {
        votes,
        complete: 1,
        low: f64::INFINITY,
        high: f64::NEG_INFINITY,
        min_chance: f64::INFINITY,
        ..Match::unknown(start)
    };
    for v in complete() {
        if worst.complete == 0 || v.worse_than(worst) {
            worst = v;
        }
        cost += v.cost;
        m.chance = m.chance.max(v.chance);
        m.min_chance = m.min_chance.min(v.chance);
        m.low = m.low.min(v.low);
        m.high = m.high.max(v.high);
        m.gust = m.gust.max(v.gust);
        m.dark |= v.dark;
        m.before = m.before.max(v.before);
    }
    m.rank = worst.rank;
    m.reason = worst.reason;
    let spread = m.chance - m.min_chance;
    m.cost = cost / votes as f64 + 0.35 * spread;
    let split = spread >= 30.0 || complete().any(|v| v.rank != worst.rank);
    m.agreement = if split {
        Agreement::Split
    } else {
        Agreement::Consistent
    };
    if split && m.rank == 0 {
        m.rank = 1;
        m.reason = Reason::SplitRain;
    }
    m
}

fn kickoff(rows: &[Hour], width: usize, t: usize, start: i32, single: bool) -> Match {
    let mut all = [Match::unknown(start); 3];
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for (i, row) in rows.chunks_exact(width).enumerate() {
        all[i] = evaluate(row, t, start);
        for h in &row[t..=t + 2] {
            lo = lo.min(h.apparent);
            hi = hi.max(h.apparent);
        }
    }
    let mut m = if single {
        all[0]
    } else {
        compare(&all[..rows.len() / width], start)
    };
    m.advice = m.advice_for(lo, hi);
    m
}

// Concatenate only complete time grids, retaining missing individual fields.
pub fn at(rows: &[Hour], width: usize, start: usize) -> Match {
    if width < 3
        || start > width - 3
        || rows.is_empty()
        || rows.len() % width != 0
        || rows.len() / width > 3
    {
        return Match::unknown(start as i32);
    }
    kickoff(rows, width, start, start as i32, false)
}
pub fn single(rows: &[Hour], start: usize) -> Match {
    if start.saturating_add(2) >= rows.len() {
        return Match::unknown(start as i32);
    }
    evaluate(rows, start, start as i32)
}
pub fn best(rows: &[Hour], width: usize, day: usize, next: usize) -> Option<Match> {
    let mut result: Option<Match> = None;
    for start in day * DAY + 6..=day * DAY + 21 {
        if start < next {
            continue;
        }
        let game = at(rows, width, start);
        if result.is_none_or(|old| old.worse_than(&game)) {
            result = Some(game);
        }
    }
    result
}

#[derive(Clone, Copy)]
pub struct Source {
    pub minute: i64, // Local wall time in minutes since 1970-01-01. Negative = absent.
    pub offset: i32,
    pub days: i32,
}

fn missing(row: &[Hour]) -> usize {
    row.windows(2)
        .filter(|pair| {
            let (now, end) = (pair[0], pair[1]);
            now.code < 0
                || !now.apparent.is_finite()
                || !now.wind.is_finite()
                || !now.temperature.is_finite()
                || !now.direction.is_finite()
                || !end.gust.is_finite()
                || !end.rain.is_finite()
                || !end.chance.is_finite()
        })
        .count()
}

// Select the largest coherent half-hour group. Break size ties in favor
// of the latest group, then choose its most complete 12-hour forecast.
pub fn align(sources: &[Source], observations: &[Hour]) -> Option<(i32, i32)> {
    let mut group = 0_i32;
    let mut latest = -1;
    for anchor in sources.iter().filter(|s| s.minute >= 0) {
        let mut mask = 0_i32;
        for (i, src) in sources.iter().enumerate() {
            if src.minute >= anchor.minute
                && src.minute - anchor.minute <= 30
                && src.minute / 1440 == anchor.minute / 1440
                && src.offset == anchor.offset
                && src.days == anchor.days
            {
                mask |= 1 << i;
            }
        }
        if (mask.count_ones(), anchor.minute) > (group.count_ones(), latest) {
            group = mask;
            latest = anchor.minute;
        }
    }
    observations
        .chunks_exact(13)
        .enumerate()
        .filter(|(i, _)| group & (1 << i) != 0)
        .min_by_key(|(_, row)| missing(row))
        .map(|(i, _)| (i as i32, group))
}

pub fn wind(speed: f64, direction: f64, compact: bool) -> String {
    if !speed.is_finite() || !direction.is_finite() {
        return "—".into();
    }
    let thresholds = [
        0.3, 1.6, 3.4, 5.5, 8.0, 10.8, 13.9, 17.2, 20.8, 24.5, 28.5, 32.7,
    ];
    let sector = (((direction + 382.5) / 45.0) as usize) % 8;
    let level = thresholds.iter().filter(|&&t| speed >= t).count();
    if level == 0 {
        return "静风".into();
    }
    let dir = ["北", "东北", "东", "东南", "南", "西南", "西", "西北"][sector];
    format!(
        "{}{}{}级{}",
        dir,
        if compact { "" } else { "风 " },
        level,
        if level == 12 { "+" } else { "" }
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    const CLEAR: Hour = Hour {
        apparent: 16.0,
        wind: 2.0,
        gust: 5.0,
        chance: 10.0,
        rain: 0.0,
        temperature: 16.0,
        direction: 90.0,
        code: 0,
        daylight: 1,
    };

    #[test]
    fn rain_windows_and_gaps() {
        let mut row = [CLEAR; 5];
        row[0].rain = 0.7;
        row[1].rain = 0.2;
        row[2].rain = 0.1;
        assert_eq!(evaluate(&row, 2, 18).reason, Reason::AfterRain);
        row[1].rain = f64::NAN;
        assert_eq!(evaluate(&row, 2, 18).reason, Reason::Fair);
        row[4].rain = 1.0;
        row[3].gust = f64::NAN;
        let m = evaluate(&row, 2, 18);
        assert_eq!((m.reason, m.complete, m.cost), (Reason::Rain, 0, 9000.0));
    }

    #[test]
    fn dissenting_model_with_missing_values() {
        let mut rows = [CLEAR; 15];
        rows[14].gust = f64::NAN;
        rows[14].apparent = 32.0;
        let m = kickoff(&rows, 5, 2, 18, false);
        assert_eq!(
            (m.rank, m.advice, m.agreement),
            (2, Advice::Hot, Agreement::Partial)
        );
        rows[4].apparent = 4.9;
        assert_eq!(kickoff(&rows, 5, 2, 18, false).advice, Advice::Mixed);
        rows[14].code = 95;
        assert_eq!(kickoff(&rows, 5, 2, 18, false).advice, Advice::Storm);
    }

    #[test]
    fn select_group_and_model() {
        let mut sources = [Source {
            minute: 1010,
            offset: 28800,
            days: 7,
        }; 3];
        sources[1].minute = 1025;
        sources[2].minute = 1055;
        let mut hours = [CLEAR; 39];
        assert_eq!(align(&sources, &hours), Some((1, 6)));
        hours[25].chance = f64::NAN;
        assert_eq!(align(&sources, &hours), Some((2, 6)));
        sources[2].days = 5;
        assert_eq!(align(&sources, &hours), Some((0, 3)));
    }

    #[test]
    fn late_kickoff_reads_next_day_within_each_model() {
        let mut rows = [CLEAR; 3 * 48];
        rows[2 * 48 + 25].code = 95;
        assert_eq!(at(&rows, 48, 22).rank, 0);
        assert_eq!(at(&rows, 48, 23).reason, Reason::Storm);
        assert_eq!(single(&rows[96..], 23).reason, Reason::Storm);
        assert_eq!(at(&rows, 48, 47).reason, Reason::Missing);
    }

    #[test]
    fn latest_session_and_wind_boundary() {
        let rows = [CLEAR; 504];
        let result = best(&rows, 168, 6, 165).unwrap();
        assert_eq!((result.start, result.rank), (165, 0));
        assert!(best(&rows, 168, 6, 166).is_none());
        assert_eq!(at(&rows, 168, 166).rank, 3);
        assert_eq!(wind(32.7, 337.5, false), "北风 12级+");
    }
}
