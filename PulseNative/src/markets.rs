//! Time-series indices use DateTime ticks; quote values stay with the original
//! immutable records in the view. Convert to local market time before entry.
#[cfg(test)]
use std::slice;

const MIN: i64 = 600_000_000;
const HOUR: i64 = MIN * 60;
const DAY: i64 = HOUR * 24;

// The DateTime epoch starts on a Monday. The overseas trading date rolls
// forward at 17:00 New York time except after Friday's close.
pub fn pulse_market_session(local: i64, domestic: i32) -> i64 {
    let mut day = local / DAY;
    let hour = local % DAY / HOUR;
    let roll = if domestic != 0 {
        hour >= 20
    } else {
        hour >= 17 && day % 7 != 4
    };
    if roll {
        day += 1;
    }
    if day % 7 >= 5 {
        day += 7 - day % 7;
    }
    day * DAY
}

pub fn pulse_gold_open(at: i64) -> i32 {
    let day = at / DAY % 7;
    let minute = at % DAY / MIN;
    if minute <= 150 {
        return (1..=5).contains(&day) as i32;
    }
    (day < 5 && ((540..=930).contains(&minute) || minute >= 1200)) as i32
}

pub fn pulse_gold_time(trade: i64, clock: i64) -> i64 {
    let shift = if (3 * HOUR..20 * HOUR).contains(&clock) {
        0
    } else {
        let previous = if trade / DAY % 7 == 0 { -3 } else { -1 };
        previous + (clock < 3 * HOUR) as i64
    };
    trade + shift * DAY + clock
}

#[cfg(test)]
unsafe fn times<'a>(input: *const i64, count: i32) -> &'a [i64] {
    if count <= 0 || input.is_null() {
        return &[];
    }
    unsafe { slice::from_raw_parts(input, count as usize) }
}

// Midpoint ties prefer the later quote. A gap must be bounded by actual
// observations, never inferred from an overdue latest quote.
#[cfg(test)]
unsafe fn pulse_market_cursor(
    input: *const i64,
    count: i32,
    cursor: i64,
    intraday: i32,
    gap_end: *mut i64,
) -> i32 {
    let ticks = unsafe { times(input, count) };
    if gap_end.is_null() {
        return -1;
    }
    unsafe {
        gap_end.write(0);
    }
    if ticks.is_empty() {
        return -1;
    }
    let next = ticks.partition_point(|t| *t < cursor);
    if intraday != 0
        && next > 0
        && next < ticks.len()
        && ticks[next] > cursor
        && ticks[next] - ticks[next - 1] == 65 * MIN
        && cursor >= ticks[next] - HOUR
    {
        unsafe {
            gap_end.write(ticks[next]);
        }
    }
    let mut i = next.min(ticks.len() - 1);
    if i > 0 && cursor - ticks[i - 1] < ticks[i] - cursor {
        i -= 1;
    }
    let limit = if intraday != 0 {
        150 * MIN / 60
    } else {
        12 * HOUR
    };
    if (ticks[i] - cursor).abs() <= limit {
        i as i32
    } else {
        -1
    }
}

// Checked decimal arithmetic for regression comparisons against legacy quotes.
#[cfg(test)]
#[derive(Clone, Copy)]
struct Money(i128, u32);
#[cfg(test)]
impl Money {
    fn read(bits: &[u32]) -> Self {
        let x = bits[0] as i128 | (bits[1] as i128) << 32 | (bits[2] as i128) << 64;
        Self(
            if bits[3] >> 31 != 0 { -x } else { x },
            (bits[3] >> 16) & 255,
        )
    }
    fn bounded(n: i128, scale: u32) -> Option<Self> {
        (n.unsigned_abs() < (1u128 << 96) && scale <= 28).then_some(Self(n, scale))
    }
    fn times(self, shares: i32) -> Option<Self> {
        Self::bounded(self.0.checked_mul(shares as i128)?, self.1)
    }
    fn combine(self, rhs: Self, sign: i128) -> Option<Self> {
        let scale = self.1.max(rhs.1);
        let a = self.0.checked_mul(10_i128.checked_pow(scale - self.1)?)?;
        let b = rhs.0.checked_mul(10_i128.checked_pow(scale - rhs.1)?)?;
        Self::bounded(a.checked_add(b.checked_mul(sign)?)?, scale)
    }
    fn cents(self) -> Option<i64> {
        let n = if self.1 <= 2 {
            self.0 * 10_i128.pow(2 - self.1)
        } else {
            let unit = 10_i128.pow(self.1 - 2);
            // MidpointRounding.AwayFromZero, including negative ties.
            (self.0.abs() + unit / 2) / unit * self.0.signum()
        };
        i64::try_from(n).ok()
    }
}

#[cfg(test)]
fn daily_amount(bits: &[u32], shares: i32, opening: i32, mode: i32) -> Option<i64> {
    let price = Money::read(bits);
    let previous = Money::read(&bits[4..]);
    let amount = match mode {
        1 => Money::read(&bits[8..])
            .combine(price.times(shares)?, 1)?
            .combine(Money::read(&bits[12..]), -1)?,
        2 => price
            .times(shares)?
            .combine(previous.times(opening)?, -1)?
            .combine(Money::read(&bits[16..]), 1)?,
        _ => price.combine(previous, -1)?.times(shares)?,
    };
    amount.cents()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roll_weekend() {
        assert_eq!(pulse_market_session(4 * DAY + 20 * HOUR, 1), 7 * DAY);
        assert_eq!(pulse_market_session(4 * DAY + 17 * HOUR, 0), 4 * DAY);
        assert_eq!(pulse_gold_open(5 * DAY + 150 * MIN), 1);
        assert_eq!(pulse_gold_open(5 * DAY + 151 * MIN), 0);
        assert_eq!(pulse_gold_time(7 * DAY, HOUR), 5 * DAY + HOUR);
    }
    #[test]
    fn cursor_gap() {
        let ticks = [0, 5 * MIN, 70 * MIN];
        let mut gap = 0;
        unsafe {
            assert_eq!(
                pulse_market_cursor(ticks.as_ptr(), 3, 5 * MIN / 2, 1, &mut gap),
                1
            );
            assert_eq!(
                pulse_market_cursor(ticks.as_ptr(), 3, 11 * MIN, 1, &mut gap),
                -1
            );
            assert_eq!(gap, 70 * MIN);
            assert_eq!(
                pulse_market_cursor(ticks.as_ptr(), 3, 71 * MIN, 1, &mut gap),
                2
            );
            assert_eq!(gap, 0);
        }
    }
    #[test]
    fn rounded_profit() {
        let mut values = [0_u32; 20];
        values[0] = 10005;
        values[3] = 3 << 16;
        values[4] = 10;
        assert_eq!(daily_amount(&values, 1, 0, 3), Some(1));
        values[0] = 9995;
        assert_eq!(daily_amount(&values, 1, 0, 3), Some(-1));
        values[16] = 2;
        assert_eq!(daily_amount(&values, 1, 1, 2), Some(200));
        values[0..3].fill(u32::MAX);
        assert_eq!(daily_amount(&values, 2, 1, 2), None);
    }
}
