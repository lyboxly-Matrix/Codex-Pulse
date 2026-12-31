[CmdletBinding()]
param([string]$RustBin,[string]$WorkDir,[switch]$Offline,[switch]$CheckOnly)
$ErrorActionPreference = 'Stop'
$root = (Get-Item -LiteralPath $PSScriptRoot).FullName
if (-not [Environment]::Is64BitProcess -or $env:OS -ne 'Windows_NT') { throw '请用 Windows x64 PowerShell 构建。' }
if ($root -notlike 'D:\*') { throw '请将源码解压到 D 盘。' }
$parentDir = Split-Path -Parent $root
$local = Join-Path $parentDir 'work\rust-pulse\toolchain\rustc-1.101.0-x86_64-pc-windows-msvc\rustc\bin'
if (!$WorkDir) {
    if (Test-Path -LiteralPath "$local\cargo.exe") { $WorkDir = Join-Path $parentDir 'work\native' }
    else { $WorkDir = Join-Path $root 'work\native' }
}
$WorkDir = [IO.Path]::GetFullPath($WorkDir)
if ($WorkDir -notlike 'D:\*' -or $WorkDir.Length -lt 5) { throw '构建目录须为 D 盘独立目录。' }
if (!$RustBin -and (Test-Path -LiteralPath "$local\cargo.exe")) { $RustBin = $local }
if ($RustBin) {
    $RustBin = (Get-Item -LiteralPath $RustBin).FullName
    foreach ($name in 'cargo.exe','rustc.exe') {
        if (!(Test-Path -LiteralPath (Join-Path $RustBin $name) -PathType Leaf)) { throw "工具目录缺少 $name" }
    }
}
foreach ($file in 'src\main.rs','pulse.rc','build.rs','assets\Pulse.ico','Cargo.toml','Cargo.lock') {
    if (!(Test-Path -LiteralPath (Join-Path $root $file) -PathType Leaf)) { throw "缺少源码或资源文件 $file" }
}
$sdk = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Windows Kits\10\bin\*\x64\rc.exe'
if (!(Get-ChildItem -Path $sdk -ErrorAction SilentlyContinue)) { throw '请安装带 rc.exe 的 Windows SDK。' }
if ((Get-PSDrive -Name D).Free -lt 512MB) { throw 'D 盘可用空间不足 512 MB。' }
$before = @{}
foreach ($key in 'Path','TEMP','TMP','CARGO_HOME','CARGO_TARGET_DIR','CODEX_HOME','CODEX_PULSE_HOME','RUSTFLAGS','CARGO_ENCODED_RUSTFLAGS') {
    $before[$key] = [Environment]::GetEnvironmentVariable($key,'Process')
}
Push-Location -LiteralPath $root
try {
    if ($RustBin) { $env:Path = "$RustBin;$env:Path" }
    $env:TMP = $env:TEMP = $WorkDir
    $env:CODEX_PULSE_HOME = Join-Path $WorkDir 'profile'
    $env:CODEX_HOME = Join-Path $WorkDir 'codex'
    $env:CARGO_HOME = Join-Path $WorkDir 'cargo'
    $env:CARGO_TARGET_DIR = Join-Path $WorkDir 'target'
    $env:CARGO_ENCODED_RUSTFLAGS = $null
    $env:RUSTFLAGS = '-C target-feature=+crt-static'
    foreach ($folder in $WorkDir,$env:CODEX_PULSE_HOME,$env:CODEX_HOME,$env:CARGO_HOME,$env:CARGO_TARGET_DIR) {
        [void][IO.Directory]::CreateDirectory($folder)
        if ((Get-Item -LiteralPath $folder).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "请使用真实目录 $folder" }
    }
    Write-Host '[1/3] 核对本机 x64 MSVC 工具链'
    $compiler = Get-Command rustc.exe -CommandType Application -ErrorAction Stop | Select-Object -First 1
    $cargo = Get-Command cargo.exe -CommandType Application -ErrorAction Stop | Select-Object -First 1
    $version = & $compiler.Source -vV
    if ($LASTEXITCODE -ne 0 -or $version -notcontains 'host: x86_64-pc-windows-msvc') { throw '需要 x86_64-pc-windows-msvc 工具链。' }
    Write-Host $version[0]
    $options = @('--locked')
    if ($Offline) { $options += '--offline' }
    Write-Host '[2/3] 运行隔离测试'
    & $cargo.Source test @options -- --test-threads=1
    if ($LASTEXITCODE -ne 0) { throw '测试未通过，请检查依赖缓存、Windows SDK、VC++ 链接器及上方错误。' }
    if (!$CheckOnly) {
        $exe = Join-Path $env:CARGO_TARGET_DIR 'release\codex-pulse-native.exe'
        if (Test-Path -LiteralPath $exe) {
            try { $test = [IO.File]::Open($exe,'Open','ReadWrite','None'); $test.Dispose() }
            catch { throw "构建目标正在使用，请先关闭该副本 $exe" }
        }
        Write-Host '[3/3] 编译单文件 x64 EXE'
        & $cargo.Source build --release @options
        if ($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath $exe -PathType Leaf)) { throw '未生成可运行文件。' }
        Write-Host "构建成功  $exe"
        Write-Host "SHA256  $((Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash)"
    } else { Write-Host '[3/3] 仅检查，测试通过。' }
} finally {
    Pop-Location
    foreach ($key in $before.Keys) { [Environment]::SetEnvironmentVariable($key,$before[$key],'Process') }
}
