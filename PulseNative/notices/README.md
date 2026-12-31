# Codex Pulse · 第三方组件和素材说明

本目录对应 Windows x64 原生版的 Cargo.lock 和 assets。上游许可文本保留原文。分发时请一并保留本目录。

## Rust 依赖

当前 Windows 构建使用下列五个 crate。每个目录都附有对应版本随包提供的许可文件。对提供多种可选许可的组件，本次使用 MIT 许可。

| 组件 | 版本 | 上游许可 | 随附原文 |
| --- | --- | --- | --- |
| [serde_json](https://github.com/serde-rs/json) | 1.0.158 | MIT 或 Apache-2.0 | [MIT](serde_json-1.0.158/LICENSE-MIT) · [Apache](serde_json-1.0.158/LICENSE-APACHE) |
| [serde_core](https://github.com/serde-rs/serde) | 1.0.230 | MIT 或 Apache-2.0 | [MIT](serde_core-1.0.230/LICENSE-MIT) · [Apache](serde_core-1.0.230/LICENSE-APACHE) |
| [itoa](https://github.com/dtolnay/itoa) | 1.0.19 | MIT 或 Apache-2.0 | [MIT](itoa-1.0.19/LICENSE-MIT) · [Apache](itoa-1.0.19/LICENSE-APACHE) |
| [memchr](https://github.com/BurntSushi/memchr) | 2.8.4 | Unlicense 或 MIT | [说明](memchr-2.8.4/COPYING) · [MIT](memchr-2.8.4/LICENSE-MIT) · [Unlicense](memchr-2.8.4/UNLICENSE) |
| [zmij](https://github.com/dtolnay/zmij) | 1.0.23 | MIT | [MIT](zmij-1.0.23/LICENSE-MIT) |

锁文件还记录了 [proc-macro2 1.0.113](https://crates.io/crates/proc-macro2/1.0.113)、[quote 1.0.47](https://crates.io/crates/quote/1.0.47)、[serde 1.0.230](https://crates.io/crates/serde/1.0.230)、[serde_derive 1.0.230](https://crates.io/crates/serde_derive/1.0.230)、[syn 3.0.14](https://crates.io/crates/syn/3.0.14) 和 [unicode-ident 1.0.27](https://crates.io/crates/unicode-ident/1.0.27)。这些条目未参与本次 Windows 构建，未在此分发其源码或二进制。变更目标或特性时请按实际依赖更新本清单。

Rust 1.101.0 标准库的[版权说明](rust-1.101.0/COPYRIGHT)、[标准库组件及许可全文](rust-1.101.0/COPYRIGHT-library.html)、[MIT](rust-1.101.0/LICENSE-MIT) 和 [Apache-2.0](rust-1.101.0/LICENSE-APACHE) 取自构建工具链。Windows 原生接口、GDI+ 与系统字体由本机提供。

## 图标、背景和历法

- StudioIcons.txt 和 WeatherIcons.txt 的路径改编自 [Tabler Icons](https://tabler.io/icons)，天气图标采用 3.31.0 版。Copyright (c) 2020–2024 Paweł Kuna，详见 [MIT 许可全文](Tabler-LICENSE.txt)。
- Pulse.ico 为项目脉冲图标。jade.jpg、jade-tile.jpg 为项目程序生成的湖山与玉纹素材。prism.jpg、abyss.jpg 与 prism-logo.png 为项目生成的背景和晶体图标。
- Taihu.jpg、Bridge.jpg、Canal.jpg、Buns.jpg、Theatre.jpg 为原版无锡主题的 AI 艺术效果图。Skyline.jpg 沿用原版城市背景。所有图像均沿用项目资源，未使用桌面截图作为程序界面。
- CalendarData.txt 沿用原版离线历法表，由原项目通过 [sxtwl 2.0.7](https://pypi.org/project/sxtwl/2.0.7/) 预生成。运行时不需要 Python 或 sxtwl。

## 清溪锦鲤

鱼缸中的卵石、水面和锦鲤纹理为项目生成的图像素材。交互与动画在本地绘制。可选视图使用 Microsoft.Web.WebView2 1.0.2903.40 的 x64 加载器。对应的 WebView2-LICENSE.txt 和 WebView2-NOTICE.txt 随组件提供。

## 在线数据来源

- [Open-Meteo](https://open-meteo.com/) 提供 ECMWF IFS、NOAA GFS 和 DWD ICON 天气模式数据。原版地名数据来自 [GeoNames](https://www.geonames.org/)。数据署名见 [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)。应用对数据进行中文转换、单位换算和踢球时段评估。
- 市场页的行情来源包括上海黄金交易所、东方财富与华尔街见闻。持仓和指数报价来源为腾讯行情。报价时间、缺失或延迟以应用内显示为准。
