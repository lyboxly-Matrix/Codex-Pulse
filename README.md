# Codex Pulse

Windows 上的轻量级 Codex 网络监视器。查看连接卡在哪一层，追踪重连次数，并按相同请求量比较前后两个时段的稳定性。

**[下载 Windows x64 单文件程序](https://github.com/lyboxly-Matrix/Codex-Pulse/releases/latest/download/Codex-Pulse.exe)** · [版本与校验文件](https://github.com/lyboxly-Matrix/Codex-Pulse/releases/latest) · [使用与构建说明](使用与构建.md)

## 主题与页面

点击标题栏调色板即可在矩阵绿、黑金、经典蓝之间切换。黑金主题使用拉丝底板和金属刻度表盘，保留风险提示色和行情涨跌色。黑金天气页采用暖灰金色，逐小时预报直接标注毛毛雨等天气类型。

1.11.2 的 12 小时预报从所选城市的当前整点开始，每到整点自动滚动。手动翻页后，点击「今天」或时段标题即可恢复自动跟随。

![Codex Pulse 黑金主题和链路诊断，使用模拟数据](docs/black-gold.png)

通过标题栏切换页面，网络监测和重连统计继续运行。

| 页面 | 功能 |
| --- | --- |
| [市场 · F9](使用与构建.md#市场行情) | 上金所 Au99.99 人民币金价（元/克）、美元指数和美国 10 年期国债收益率。按日、周、月、年同步查看走势及区间涨跌。 |
| [持仓 · F8](使用与构建.md#我的持仓) | 关联本机资金股份导出，查看沪深行情、当日涨跌、持仓时间和盈亏估算。成交后需更新来源文件。 |
| [天气 · 踢球](使用与构建.md#天气与踢球) | 默认无锡，可切换城市。查看未来 12 小时风向、风力、体感及降水，比较三种预报模式下的踢球时段。 |

![Codex Pulse 矩阵主题和重连趋势，使用模拟数据](docs/preview.png)

*以上界面截图使用模拟连接事件和统计数据。项目由社区独立开发，与 OpenAI 无隶属关系。*

## 开始使用

1. 在 Windows 10 或 11 x64 上运行 `Codex-Pulse.exe`。需要 .NET Framework 4.8，程序未做代码签名。
2. 正常使用 Codex。点击链路节点可查看依据，点击「重连趋势」可切换 1 小时、6 小时、24 小时和 7 天。
3. 最小化后在托盘继续记录。点击底栏的探测按钮可切换到仅被动监测。标题栏支持切换主题、暂停动画和迷你窗口。

## 判断连接是否改善

同一会话从 1/5 重试到 5/5，通常计为 **1 轮重连、5 次尝试**。柱状图按开始时间统计轮数，右侧按每百条请求的重连轮数比较前后两个时段。历史覆盖不足或请求太少时，工具会提示样本不足。可导出分时段 CSV。

独立探测超时与现有会话仍在输出可以同时发生。蓝色「空闲待命」表示以前有成功记录，当前连接是否仍然在线需要新事件确认。首个输出间隔含推理时间。

## 数据与配置

- 市场页查询上金所和华尔街见闻，行情可能延迟。持仓页按证券代码向腾讯请求报价，持仓快照与文件路径使用 Windows 当前用户的 DPAPI 保护。发布包不含个人持仓。
- 天气页通过 Open-Meteo 查询所选城市的坐标和预报。天气数据仅供个人非商业使用，数据来源和图标许可见[天气与踢球](使用与构建.md#天气与踢球)。
- 程序只读访问本机 Codex 日志，优先使用 `CODEX_HOME`，未设置时使用 `%USERPROFILE%\.codex`。日志格式、保留时间及缺失记录会影响统计。
- 约 7 天的请求与重试元数据保存在 `%LOCALAPPDATA%\CodexPulse\reconnect-v1.csv`。记录使用会话代号，不保存对话正文。请勿在公开 issue 中附上个人日志、配置备份或未脱敏的截图。
- 默认自动探测会向 chatgpt.com 发出独立连接检查。「深度检测」会额外调用本机 Codex 网络诊断命令。
- 「一键优化」在对照验证通过后才会备份并修改 Codex 的 `respect_system_proxy` 设置。右键该按钮可尝试恢复。详见[优化与恢复说明](使用与构建.md#一键优化与恢复)。

## 从源码构建

在已安装 .NET Framework 4.8 的 Windows x64 电脑上，从仓库根目录运行以下命令。

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\Build.ps1
```

生成文件位于 `bin\Codex Pulse.exe`。使用系统自带 C# 编译器、WPF 和 WinSQLite，无需下载 NuGet 包。

以下检查使用本地测试数据。

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\Build.ps1 -Check
.\bin\Check.exe rate
.\bin\Check.exe socket
.\bin\Check.exe trends
.\bin\Check.exe weather
```
