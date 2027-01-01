use super::*;
use render::{alpha, hot};

// CJK-aware line breaks for the compact WPF-compatible dialog width.
fn paragraph(
    c: &mut Canvas,
    x: f32,
    top: f32,
    w: f32,
    text: &str,
    size: f32,
    spacing: f32,
    color: u32,
) -> f32 {
    let mut y = top;
    let mut line = String::new();
    let mut width = 0.;
    for ch in text.chars().chain(std::iter::once('\n')) {
        let advance = if ch.is_ascii() {
            if ch == ' ' {
                0.32
            } else {
                0.6
            }
        } else {
            1.
        } * size;
        if ch == '\n' || width + advance > w - 4. {
            c.text(x, y, w, spacing, &line, size, color, false, -1);
            y += spacing;
            line.clear();
            width = 0.;
        }
        if ch != '\n' {
            line.push(ch);
            width += advance;
        }
    }
    y
}

impl Page {
    pub(super) fn popup(&self, c: &mut Canvas, v: Option<&View<'_>>, w: f32, h: f32) {
        let p = c.p;
        c.rect(
            0.,
            0.,
            w,
            h,
            0.,
            if c.theme == Theme::Jade {
                0x70365447
            } else {
                alpha(p.bg, 178)
            },
            0,
        );
        c.hit(0., 0., w, h, "overlay");
        let has_slot = v.is_some_and(|v| v.game.is_some());
        let compact_slot = has_slot && h < 491.;
        let (title, dh) = match self.dialog {
            Dialog::None => return,
            Dialog::Heart => ("踢球 · 心血管提示", 350.),
            Dialog::Comparison => (
                "预报对照",
                if compact_slot {
                    437.
                } else if has_slot {
                    475.
                } else {
                    335.
                },
            ),
            Dialog::Rules => ("露天踢球  ·  90 分钟", 436.),
            Dialog::City => ("切换城市", 156. + self.cities.len() as f32 * 40.),
        };
        let x = ((w - 435.) * 0.5).round();
        let y = ((h - dh) * 0.5).round();
        let bg = match c.theme {
            Theme::Abyss | Theme::Prism => 0xff202f5d,
            Theme::Matrix => 0xff0b2824,
            _ => p.panel,
        };
        c.rect(x, y, 435., dh, 17., bg, alpha(p.accent, 147));
        let left = x + 20.;
        c.text(left, y + 17., 328., 30., title, 17., p.fg, true, -1);
        hot(c, x + 364., y + 18., 50., 28., "dismiss");
        c.text(x + 364., y + 18., 50., 28., "关闭", 13., p.fg, false, 0);
        let top = y + 51.;
        match self.dialog {
            Dialog::City => {
                c.rect(left, top, 319., 33., 5., p.bg, p.accent);
                c.text(
                    left + 8.,
                    top,
                    300.,
                    33.,
                    if self.query.is_empty() {
                        "城市名称或拼音".into()
                    } else {
                        format!("{}│", self.query)
                    },
                    13.,
                    if self.query.is_empty() { p.muted } else { p.fg },
                    false,
                    -1,
                );
                c.button(left + 328., top, 67., 33., "find", "搜索", false);
                c.text(
                    left,
                    top + 45.,
                    394.,
                    23.,
                    &self.search_info,
                    13.,
                    p.muted,
                    false,
                    -1,
                );
                for (i, city) in self.cities.iter().enumerate() {
                    let yy = top + 77. + i as f32 * 40.;
                    hot(c, left, yy, 395., 36., &format!("city:{i}"));
                    c.text(left + 8., yy, 378., 36., city.label(), 13., p.fg, false, 0);
                }
            }
            Dialog::Comparison => {
                if let Some(v) = v {
                    let slot = v
                        .slot()
                        .map(|range| format!("  {range}  踢球对照"))
                        .unwrap_or_default();
                    c.text(
                        left,
                        top,
                        395.,
                        23.,
                        format!("{}  ·  {}{slot}", v.r.city.name, v.label(v.day)),
                        13.,
                        p.fg,
                        false,
                        -1,
                    );
                    let sub = if let Some(why) = v.unavailable {
                        why.to_owned()
                    } else if v.ok {
                        format!("逐时采用 {}，降水为随后一小时。", LABELS[v.r.primary])
                    } else {
                        "历史缓存，仅供查看。".into()
                    };
                    c.text(left, top + 23., 395., 23., sub, 13., p.fg, false, -1);
                    for (i, model) in v.r.forecasts.iter().enumerate() {
                        let yy = if compact_slot {
                            top + 57. + i as f32 * 82.
                        } else {
                            top + 69. + i as f32 * if has_slot { 92. } else { 46. }
                        };
                        let name = LABELS[i];
                        let Some(f) = model else {
                            c.text(
                                left,
                                yy,
                                395.,
                                23.,
                                format!("{name}    未取得有效预报"),
                                13.,
                                p.muted,
                                false,
                                -1,
                            );
                            continue;
                        };
                        let d = f.days[v.day];
                        let summary = format!(
                            "{name}    {}  {} ~ {}  日降水概率 {}",
                            condition(d.code),
                            num(d.low, "°"),
                            num(d.high, "°"),
                            num(d.chance, "%")
                        );
                        c.text(left, yy, 395., 23., summary, 13., p.fg, false, -1);
                        if let Some(game) = v.game {
                            let start = game.start as usize;
                            let single = football::single(&f.hours, start);
                            let h = f.hours[start];
                            let conditions = format!(
                                "{}  ·  {}  ·  {}",
                                grade(Some(single)),
                                reason(single),
                                wind(h.wind, h.direction, false)
                            );
                            c.text(left, yy + 23., 395., 23., conditions, 13., p.fg, false, -1);
                            let detail = detail(single);
                            let compact = detail.chars().count() > 45;
                            c.text(
                                left,
                                yy + 46.,
                                395.,
                                23.,
                                detail,
                                if compact { 11. } else { 13. },
                                p.fg,
                                false,
                                -1,
                            );
                        }
                    }
                    c.text(
                        left,
                        y + dh - 79.,
                        395.,
                        23.,
                        "三种模式均来自 Open-Meteo，分歧时从严判断。",
                        13.,
                        p.fg,
                        false,
                        -1,
                    );
                    hot(c, left, y + dh - 47., 395., 30., "rules");
                    c.text(
                        left,
                        y + dh - 47.,
                        395.,
                        30.,
                        "查看踢球判断依据",
                        13.,
                        p.fg,
                        false,
                        0,
                    );
                }
            }
            Dialog::Heart => {
                let (summary, description) = v.map(View::advice).unwrap_or((
                    "查看运动前注意事项",
                    "暂无有效预报，无法判断场次的冷热影响。",
                ));
                let slot = v
                    .and_then(|v| {
                        v.slot()
                            .map(|range| format!("{}  {range}  ·  ", v.label(v.day)))
                    })
                    .unwrap_or_default();
                c.text(
                    left,
                    top,
                    395.,
                    23.,
                    format!("{slot}{summary}"),
                    13.,
                    p.fg,
                    false,
                    -1,
                );
                paragraph(c, left, top + 23., 395., description, 13., 23., p.fg);
                paragraph(
                    c,
                    left,
                    top + 80.,
                    395.,
                    "已确诊心血管疾病，或曾在运动中出现胸痛、晕厥，请先让医生评估是否适合踢球。",
                    13.,
                    22.,
                    p.fg,
                );
                c.rect(left, top + 137., 395., 88., 9., p.wash, 0);
                c.text(
                    left + 12.,
                    top + 146.,
                    368.,
                    22.,
                    "立即停踢并求助",
                    14.,
                    p.bad,
                    true,
                    -1,
                );
                paragraph(c,left+12.,top+169.,371.,"出现胸痛、胸闷、异常气短或晕厥时，立即停止运动，拨打当地急救电话（中国大陆 120）。",13.,22.,p.fg);
                paragraph(
                    c,
                    left,
                    top + 237.,
                    395.,
                    "仅按天气提醒，不评估个人心血管风险。体感分档沿用踢球规则，无医学诊断意义。",
                    13.,
                    19.,
                    p.muted,
                );
            }
            Dialog::Rules => {
                let rules=concat!(
                    "自动推荐 06–21 时，其他整点可手动选择。逐时降水指随后一小时，90 分钟场次取覆盖全场的两小时最高值。\n\n",
                    "不建议   雷暴、雨雪结冰风险、雾、降水概率 ≥70%、小时降水 ≥1 mm、阵风 ≥14 m/s、风速 ≥10 m/s 或体感 ≤−5°、≥32°。\n",
                    "一般   有降水、概率 ≥35%、阵风 ≥9 m/s、风速 ≥6 m/s 或体感低于 5°、达到 27°。赛前 3 小时预计累计降水 ≥1 mm 也会提示湿滑。\n\n",
                    "至少两种完整预报才推荐。单一模式的明显风险仍会提示。\n\n",
                    "仅作选时参考。预报无法判断积水、草皮与照明，请核对现场和当地预警。听到雷声立即停踢并进入安全建筑。\n\n",
                    "天气  Open-Meteo    城市  GeoNames    图标  Tabler"
                );
                paragraph(c, left, top, 395., rules, 13., 21., p.fg);
            }
            Dialog::None => {}
        }
    }
}
