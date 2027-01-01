# Codex Pulse

Windows x64 原生 Rust 桌面工具。打开后优先显示 Codex 重连趋势，可按请求量对比前后两个时段的稳定性。网络、天气、日历、市场、持仓和系统资源可按需同屏。

**[下载托盘版 ZIP](https://github.com/lyboxly-Matrix/Codex-Pulse/releases/latest/download/Codex-Pulse-windows-x64.zip)** · [下载单文件 EXE](https://github.com/lyboxly-Matrix/Codex-Pulse/releases/latest/download/Codex-Pulse.exe) · [发布记录与校验值](https://github.com/lyboxly-Matrix/Codex-Pulse/releases/latest) · [Rust 源码与构建说明](PulseNative/README.md)

## 清溪锦鲤主题

在调色板选择「清溪锦鲤」，小鱼会在深青色半透明面板下游动。水绿色标出选中项，暖金色突出「一键优化」。点击空白处唤鱼、慢移引鱼、快划惊鱼、长按投喂。按 **Ctrl+K** 与上一主题互换。切回其他六个主题时，游鱼停止，原有背景恢复。

ZIP 和 EXE 均含[锦鲤组件](Pond/README.md)。仅锦鲤主题需要 Microsoft Edge WebView2 运行时。启动参数 `--koi` 可临时预览，手动选择的主题会保存。

![清溪锦鲤主题下的网络监控与重连趋势，使用模拟数据](docs/koi-monitor.png)

锦鲤主题的背景不透明度单独保存，默认 80%。用 `--koi --calendar` 启动可直接打开[锦鲤万年历](docs/koi.png)。

## 运行与更新

- **托盘常驻**　将 ZIP 完整解压到自己可写的固定目录，保留 `outputs\Codex Pulse.exe` 的目录名和文件名。运行后点最小化进入通知区域，点托盘图标恢复，点关闭退出。需要登录时自动打开，可在标题栏打开「开机自启」。不要从压缩包内运行。
- **单文件运行**　直接运行 `Codex-Pulse.exe` 时，最小化会保留任务栏按钮。两个下载包内的程序相同，托盘行为取决于路径。常规页面无需安装 .NET、WebView2 或 Rust。
- **更新**　先退出旧进程，备份程序与数据，再在原路径替换 EXE。Rust 数据保存在程序旁的 `数据` 目录，更换目录前请先退出，并随程序复制完整数据目录。已在其他位置启用登录启动的用户，请先关闭旧开关，避免启动旧版。
- **从 WPF 迁移**　首次使用时，若新目录没有对应文件，程序会尝试读取当前 Windows 账户的旧偏好、天气、历史及加密持仓。两个版本不双向同步。保留原目录和程序备份，确认数据完整后再停用旧版。

## 同屏与趋势

点「同屏」或按 Ctrl+M 勾选页面并应用。横向窗口下，四项通常排成两行两列，五项通常排成上二下三。重连趋势和天气同时勾选时优先放在上排，持仓列可滚动、排序、隐藏和展开。小屏可切到「可读尺寸」滚动查看。

![五项同屏，模拟数据](docs/native-five.png)

[查看四项同屏示例](docs/native-four.png)　·　[查看第三方许可与数据来源](PulseNative/notices/README.md)

- 监测读取本机 Codex 日志，支持 1 小时、6 小时、24 小时及 7 天对比、会话筛选、链路诊断和 CSV 导出。没有可读样本时无法评价会话。独立 HTTPS 探测成功不代表模型正在响应。
- 天气显示 12 小时预报、未来七天及三套预报模型对照。点击任意小时可查看该时段的 90 分钟踢球条件，包括当前小时与跨午夜场次。再点一次回到自动推荐。踢球提示仅供参考。日历支持农历、节气和日期定位。
- 市场和持仓使用公开行情，可能存在延迟。持仓从本地文件导入，查询报价会发送证券代码，程序不提交交易。
- 资源页和同屏视图约每 0.5 秒刷新 CPU 与内存前五，曲线显示最近 60 秒的实测数据。资源页还可管理登录启动项。结束进程和修改启动项前请核对目标。最小化后暂停新的资源采样和行情请求，网络监测继续运行。

## 源码

当前 Rust 版位于 [PulseNative](PulseNative)。在 D 盘源码目录使用 PowerShell 运行 `.\PulseNative\Build.ps1`，需要 Windows x64 MSVC 工具链与 Windows SDK，详见[构建说明](PulseNative/README.md#重新构建)。开发和截图须使用隔离数据目录和 `--no-tray`。

根目录的 C#、XAML 和 `Build.ps1` 保留给 WPF 版。[WPF 文档](README-WPF.md) · [WPF 1.19.1 兼容包](https://github.com/lyboxly-Matrix/Codex-Pulse/releases/download/v2.0.0-native.9/Codex-Pulse-WPF-windows-x64.zip)
