# 清溪锦鲤

在原生版或 WPF 版的主窗口点调色板下方的「清溪锦鲤」，或按 **Ctrl+K** 进入。WPF 版还可以从托盘打开。启动时加 `--koi` 可以直接观鱼。

- 轻点水面会有鱼靠近，慢移让一两尾跟随，快速划过会惊动附近的鱼。长按约 0.6 秒撒下鱼食。
- 顶部按钮自动淡出。移动鼠标或轻触顶栏可唤醒。拖动顶栏空白处可以移动窗口。按 F 最大化或还原，空格暂停，M 切换水声。
- 点击左上角返回、按 Ctrl+K 或 Esc 可返回之前的页面。设置展开时，第一次 Esc 只收起设置。右上角的关闭键退出应用。
- 网络监测继续运行。六种主题、同屏选择和鱼缸设置分别保存。鱼缸默认 6 尾、大小 60%、本机时钟自动光线、静音。

## 文件和隐私

原生发布包内嵌 `PulsePond.dll`、`WebView2Loader.dll` 和随附许可，首次观鱼时提取到数据目录的 `Pond-native.8`，加载前比对内嵌内容。如果之前提取的文件损坏，退出程序并将该子目录改名，再打开鱼缸即可重新提取。WPF 兼容包需保留程序旁的 `Pond` 目录。两版观鱼都需要 Microsoft Edge WebView2 运行时，常规页面无需加载这些组件。

鱼缸是主窗口中的原生子窗口。宿主将内嵌页面作为本地 WebView2 响应返回，拦截其他资源访问，页面无外部脚本，也不读取网络监测或持仓。偏好与浏览器缓存保存在各自数据目录下的 `PondWeb` 内。离开鱼缸后释放控制器。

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
