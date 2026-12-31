# 清溪锦鲤主题

在调色板选择「清溪锦鲤」，即可在原有功能面板下方看到游鱼。按 **Ctrl+K** 在清溪锦鲤和上一主题之间切换。WPF 版也可从托盘切换。使用启动参数 `--koi` 可临时预览。

- 仅第七个主题显示水景。点击其余六个主题中的任意一项，水景会停止并恢复所选主题的原有外观。
- 网络、天气、日历、市场、持仓、同屏布局和快捷键继续工作。按钮、图表与滚动区域优先处理输入。锦鲤主题单独记住背景不透明度，默认 80%。
- 用 `--koi --calendar` 启动可直接打开锦鲤万年历，不更改已保存的布局。
- 在空白处轻点唤鱼，慢移让鱼跟随，快速划过惊动附近的鱼。长按约 0.6 秒撒下鱼食。默认 6 尾小锦鲤，光照随本机时间变化。动画静音。

## 文件和隐私

原生发布包内嵌 `PulsePond.dll`、`WebView2Loader.dll` 和随附许可，首次使用时解压到数据目录的 `Pond-native.9` 并校验。WPF 兼容包需保留程序旁的 `Pond` 目录。仅锦鲤主题需要 Microsoft Edge WebView2 运行时。

水景由隐藏的 WebView2 本地绘制，经共享内存传给主窗口。主窗口在水景上方绘制面板，并保留输入焦点。渲染页没有外部脚本，不读取网络监测或持仓。浏览器缓存在各自数据目录下的 `PondWeb` 内。切换到其他主题后释放渲染控制器。

## 构建可选组件

以下步骤使用含 x86_64-w64-mingw32-windres 和 clang++ 的 LLVM-MinGW。下载 NuGet 包 Microsoft.Web.WebView2 1.0.2903.40，解压到本地目录。以下命令在仓库根目录运行，按实际路径指定工具和目标文件夹。

```powershell
.\Pond\Build.ps1 -Sdk C:\SDK\Microsoft.Web.WebView2 -ToolBin C:\LLVM-MinGW\bin -Destination .\bin
```

构建脚本将页面、动画代码与鱼缸素材打包到资源段，生成 `bin\Pond`。WPF 版和未设置打包变量的原生版可以直接使用主程序旁的这个目录。构建带内嵌鱼缸的原生 EXE 时，先在当前 PowerShell 中执行以下命令，再按原生版说明构建。请同时保留第三方许可。

```powershell
$env:PULSE_POND_DIR = (Get-Item -LiteralPath .\bin\Pond).FullName
.\PulseNative\Build.ps1
```
