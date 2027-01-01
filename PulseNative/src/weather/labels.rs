use super::*;

pub(super) fn weekday(display: i64) -> &'static str {
    let day = (display + 28800).div_euclid(86400);
    ["周日", "周一", "周二", "周三", "周四", "周五", "周六"][(day + 4).rem_euclid(7) as usize]
}
pub(super) fn clock(display: i64) -> String {
    let (_, _, _, h, m, _) = util::date(display);
    format!("{h:02}:{m:02}")
}
pub(super) fn num(n: f64, unit: &str) -> String {
    if !n.is_finite() {
        return "—".into();
    }
    format!("{}{unit}", n.round() as i32)
}
pub(super) fn decimal(n: f64, places: usize) -> String {
    if !n.is_finite() {
        return "—".into();
    }
    let s = format!("{n:.places$}");
    let clean = s.trim_end_matches('0').trim_end_matches('.');
    if clean == "-0" {
        "0".into()
    } else {
        clean.into()
    }
}
pub(super) fn condition(code: i32) -> &'static str {
    match code {
        0 => "晴",
        1 => "晴间多云",
        2 => "多云",
        3 => "阴",
        45 | 48 => "雾",
        51 | 53 | 55 => "毛毛雨",
        56 | 57 | 66 | 67 => "冻雨",
        61 => "小雨",
        63 => "中雨",
        65 => "大雨",
        71 => "小雪",
        73 => "中雪",
        75 => "大雪",
        77 => "雪粒",
        80..=82 => "阵雨",
        85 | 86 => "阵雪",
        95 => "雷雨",
        96 | 99 => "雷暴冰雹",
        _ => "未知",
    }
}
pub(super) fn icon(code: i32, night: bool) -> &'static str {
    match code {
        0 => {
            if night {
                "moon"
            } else {
                "sun"
            }
        }
        1 | 2 => {
            if night {
                "haze-moon"
            } else {
                "haze"
            }
        }
        45 | 48 => "cloud-fog",
        51 | 53 | 55 => "cloud-drizzle",
        95.. => "cloud-storm",
        71..=77 | 85 | 86 => "cloud-snow",
        51.. => "cloud-rain",
        _ => "cloud",
    }
}
pub(super) fn advice(a: Advice) -> (&'static str, &'static str) {
    match a {
        Advice::Normal => (
            "循序热身，胸闷立即停踢",
            "先从低强度活动开始，逐步提速。身体不适时不要勉强上场。",
        ),
        Advice::Storm => ("雷暴风险，取消露天场次", "听到雷声立即停踢，进入安全建筑。"),
        Advice::Mixed => (
            "冷热预报分歧大，建议改期",
            "各模式或时段的体感温度相差很大，暂缓高强度运动，待预报稳定后再选时。",
        ),
        Advice::Cold => (
            "严寒，建议改期",
            "寒冷可能增加心脏负担。避开严寒时段，尤其要避免突然剧烈运动。",
        ),
        Advice::Hot => (
            "酷热，建议改期",
            "高温会加重心脏负担。避开炎热时段，改选较凉爽的时间。",
        ),
        Advice::ColdRisk => (
            "偏冷，建议改期并注意保暖",
            "冷空气可能加重心脏负担。本场还有其他不利天气，建议改期。",
        ),
        Advice::HotRisk => (
            "偏热，建议改期并注意防暑",
            "炎热时心脏负担可能加重。本场还有其他不利天气，建议改期。",
        ),
        Advice::Risk => (
            "不宜开踢，建议改期",
            "本场有不利天气。请另选时段，避免在恶劣天气下剧烈运动。",
        ),
        Advice::Missing => (
            "预报不足，暂不判断",
            "缺少完整的场次预报，请更新天气后再选时。",
        ),
        Advice::Cool => (
            "偏冷 · 充分热身，避免突然冲刺",
            "冷空气可能加重心脏负担。注意防风保暖，先慢走、慢跑，再逐步增加强度。",
        ),
        Advice::Warm => (
            "偏热 · 降低强度，增加休息",
            "炎热时心脏负担可能加重。优先选凉爽时段，缩短连续上场时间，在阴凉处休息并适时补水。",
        ),
    }
}
pub(super) fn time_range(start: usize) -> String {
    let h = start % 24;
    let next = if h == 23 { "次日 " } else { "" };
    format!("{h:02}:00 – {next}{:02}:30", (h + 1) % 24)
}
pub(super) fn reason(game: Match) -> &'static str {
    match game.reason {
        Reason::Missing => "预报不全",
        Reason::Storm => "雷暴风险",
        Reason::Ice => "雨雪易滑",
        Reason::Wind => "风力过大",
        Reason::Hot => "体感过热",
        Reason::Cold => "体感严寒",
        Reason::Fog => "有雾",
        Reason::Rain => "降水明显",
        Reason::LikelyRain => "降水概率高",
        Reason::Slippery => "场地可能湿滑",
        Reason::PossibleRain => "可能有雨",
        Reason::Breezy => "风力偏大",
        Reason::Warm => "体感偏热",
        Reason::Cool => "体感偏冷",
        Reason::AfterRain => "雨后可能湿滑",
        Reason::Fair => "少雨微风",
        Reason::FewSources => "有效预报不足两家",
        Reason::SplitRain => "降水预报分歧",
    }
}
pub(super) fn agreement(game: Match) -> String {
    let n = game.votes;
    match game.agreement {
        Agreement::Single => String::new(),
        Agreement::Storm => format!("{n} 家报雷暴"),
        Agreement::Insufficient => "完整预报不足".into(),
        Agreement::Partial => "部分指标缺测".into(),
        Agreement::Available => format!("{n} 家可用"),
        Agreement::Split => format!("{n} 家有分歧"),
        Agreement::Consistent => format!("{n} 家一致"),
    }
}
pub(super) fn grade(game: Option<Match>) -> &'static str {
    match game.map(|g| g.rank) {
        Some(0) => "适合",
        Some(1) => "一般",
        Some(2) => "不建议",
        _ => "待确认",
    }
}
pub(super) fn detail(m: Match) -> String {
    if m.reason == Reason::Storm {
        return "有雷暴预报，请改期。听到雷声立即进入安全建筑。".into();
    }
    if m.complete == 0 {
        return if m.rank == 2 {
            "已有不利预报，其他指标不全".into()
        } else {
            String::new()
        };
    }
    let n = |x| decimal(x, 1);
    let multiple = matches!(m.agreement, Agreement::Split | Agreement::Consistent);
    let range = if m.min_chance == m.chance {
        String::new()
    } else {
        format!("{}–", n(m.min_chance))
    };
    let mut line = format!(
        "降水 {range}{}%  ·  体感 {}~{}°  ·  阵风 {}{} m/s",
        n(m.chance),
        n(m.low),
        n(m.high),
        if multiple { "≤" } else { "" },
        n(m.gust)
    );
    if m.before >= 1. {
        line.push_str(&format!(
            "  ·  赛前 3h {}{} mm",
            if multiple { "最高 " } else { "" },
            n(m.before)
        ));
    }
    if m.dark != 0 {
        line.push_str("  ·  需照明");
    }
    line
}
pub(super) fn strip(v: &View<'_>) -> (String, String) {
    let title = v.label(v.day);
    let Some(g) = v.game else {
        if let (Some(i), Some(why)) = (v.chosen, v.unavailable) {
            return (format!("{title}  {}", v.manual_slot(i)), why.into());
        }
        return if v.ok {
            (
                format!("{title}  自动推荐时段已结束"),
                "点选后续整点查看 90 分钟踢球条件".into(),
            )
        } else {
            (
                format!("{title}  暂无可靠的开球建议"),
                "请刷新天气后再查看".into(),
            )
        };
    };
    let slot = match (v.chosen, g.rank) {
        (None, 3) => "缺少完整预报".into(),
        (None, 2) => "无推荐场次".into(),
        (None, _) => format!("优选 {}", time_range(g.start as usize)),
        (Some(i), _) => v.manual_slot(i),
    };
    let subtitle = if g.rank == 3 {
        "请稍后刷新".into()
    } else if v.chosen.is_none() && g.rank == 2 && g.reason != Reason::Storm {
        format!("{:02}:00  {}", g.start % 24, detail(g))
    } else {
        detail(g)
    };
    (
        format!("{title}  {slot}   {}  ·  {}", reason(g), agreement(g)),
        subtitle,
    )
}
