//! Convert a validated Gregorian day to the matching lunar year/month,
//! solar term, and festival labels using the original 1900–2100 table.
use std::sync::OnceLock;

struct Year {
    first: usize,
    leap: usize,
    lengths: Vec<usize>,
    terms: [usize; 24],
}
fn table() -> &'static [Year] {
    static YEARS: OnceLock<Vec<Year>> = OnceLock::new();
    YEARS.get_or_init(|| {
        include_str!("../assets/CalendarData.txt")
            .lines()
            .enumerate()
            .map(|(i, line)| {
                let mut row = line.split_whitespace();
                let new_year = row.next().unwrap().trim_start_matches('\u{feff}');
                assert_eq!(new_year[..4].parse::<usize>().unwrap(), 1900 + i);
                let first = if &new_year[5..7] == "02" { 31 } else { 0 }
                    + new_year[8..].parse::<usize>().unwrap();
                let leap = row.next().unwrap().parse::<usize>().unwrap();
                let mut lengths = row.map(|n| n.parse::<usize>().unwrap()).collect::<Vec<_>>();
                let terms = lengths.split_off(lengths.len() - 24).try_into().unwrap();
                Year {
                    first,
                    leap,
                    lengths,
                    terms,
                }
            })
            .collect()
    })
}
fn festival(date: usize, lunar: bool) -> &'static str {
    if lunar {
        match date {
            101 => "春节",
            115 => "元宵节",
            202 => "龙抬头",
            505 => "端午节",
            707 => "七夕",
            715 => "中元节",
            815 => "中秋节",
            909 => "重阳节",
            1208 => "腊八节",
            _ => "",
        }
    } else {
        match date {
            101 => "元旦",
            214 => "情人节",
            308 => "妇女节",
            312 => "植树节",
            501 => "劳动节",
            504 => "青年节",
            601 => "儿童节",
            701 => "建党节",
            801 => "建军节",
            910 => "教师节",
            1001 => "国庆节",
            1225 => "圣诞节",
            _ => "",
        }
    }
}
pub fn calendar(
    year: usize,
    month: usize,
    day: usize,
    ordinal: usize,
) -> Option<([i32; 4], String)> {
    if !(1901..=2100).contains(&year) || !(1..=12).contains(&month) || !(1..=366).contains(&ordinal)
    {
        return None;
    }
    let current = table().get(year - 1900)?;
    let prior = ordinal < current.first;
    let lunar_year = year - usize::from(prior);
    let y = table().get(lunar_year - 1900)?;
    let mut offset = if prior {
        y.lengths
            .iter()
            .sum::<usize>()
            .checked_sub(current.first - ordinal)?
    } else {
        ordinal - current.first
    };
    let mut i = 0;
    while offset >= *y.lengths.get(i)? {
        offset -= y.lengths[i];
        i += 1;
    }
    let d = offset + 1;
    let leap = y.leap != 0 && i == y.leap;
    let m = i + 1 - usize::from(y.leap != 0 && i >= y.leap);
    let cycle = lunar_year - 4;
    let name = format!(
        "{}{}{}年",
        "甲乙丙丁戊己庚辛壬癸".chars().nth(cycle % 10)?,
        "子丑寅卯辰巳午未申酉戌亥".chars().nth(cycle % 12)?,
        "鼠牛虎兔龙蛇马羊猴鸡狗猪".chars().nth(cycle % 12)?
    );
    let mon = format!(
        "{}{}月",
        if leap { "闰" } else { "" },
        "正二三四五六七八九十冬腊".chars().nth(m - 1)?
    );
    let date="初一 初二 初三 初四 初五 初六 初七 初八 初九 初十 十一 十二 十三 十四 十五 十六 十七 十八 十九 二十 廿一 廿二 廿三 廿四 廿五 廿六 廿七 廿八 廿九 三十".split(' ').nth(d-1)?;
    let t = (month - 1) * 2;
    let term=(t..=t+1).find(|&j|current.terms[j]==day).and_then(|j|
        "小寒 大寒 立春 雨水 惊蛰 春分 清明 谷雨 立夏 小满 芒种 夏至 小暑 大暑 立秋 处暑 白露 秋分 寒露 霜降 立冬 小雪 大雪 冬至".split(' ').nth(j)).unwrap_or("");
    let lunar = if i == y.lengths.len() - 1 && d == y.lengths[i] {
        "除夕"
    } else if leap {
        ""
    } else {
        festival(m * 100 + d, true)
    };
    let entries = [lunar, festival(month * 100 + day, false), term]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>();
    let label = entries
        .first()
        .copied()
        .unwrap_or(if d == 1 { &mon } else { date });
    Some((
        [lunar_year as i32, m as i32, d as i32, leap as i32],
        [name.as_str(), &mon, date, term, &entries.join(" · "), label].join("\n"),
    ))
}
#[test]
fn calendar_boundaries() {
    assert_eq!(calendar(2026, 2, 17, 48).unwrap().0, [2026, 1, 1, 0]);
    assert!(calendar(2026, 2, 16, 47).unwrap().1.ends_with("除夕"));
    assert_eq!(calendar(2025, 7, 25, 206).unwrap().0, [2025, 6, 1, 1]);
    assert!(calendar(1901, 1, 1, 1).is_some() && calendar(2100, 12, 31, 365).is_some());
}
