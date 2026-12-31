[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)][string]$Sdk,
    [Parameter(Mandatory=$true)][string]$Destination,
    [string]$ToolBin,
    [string]$BuildDir = (Join-Path $PSScriptRoot 'bin')
)
$ErrorActionPreference='Stop'
$Sdk=(Get-Item -LiteralPath $Sdk).FullName
$BuildDir=[IO.Path]::GetFullPath($BuildDir)
$folder=Join-Path ([IO.Path]::GetFullPath($Destination)) 'Pond'
foreach($dir in $BuildDir,$folder){[void][IO.Directory]::CreateDirectory($dir)}
$utf8=New-Object Text.UTF8Encoding($false)
$include=Join-Path $Sdk 'build\native\include'
$lib=Join-Path $Sdk 'build\native\x64\WebView2Loader.dll.lib'
if(!(Test-Path -LiteralPath $lib)){throw 'Expected extracted Microsoft.Web.WebView2 NuGet package'}
$compiler=if($ToolBin){Join-Path $ToolBin 'clang++.exe'}else{'clang++.exe'}
$rc=if($ToolBin){Join-Path $ToolBin 'x86_64-w64-mingw32-windres.exe'}else{'x86_64-w64-mingw32-windres.exe'}
function Read-Scene([string]$name){[IO.File]::ReadAllText((Join-Path $PSScriptRoot $name))}
$page=Read-Scene 'pond.in'
foreach($pair in @{'BED'='stones.png';'GLASS'='water.png';'FISH'='fish.png';'SILK'='silk.png'}.GetEnumerator()){
    $bytes=[IO.File]::ReadAllBytes((Join-Path $PSScriptRoot $pair.Value))
    $page=$page.Replace("@@$($pair.Key)@@",[Convert]::ToBase64String($bytes))
}
foreach($pair in @{'SIM'='swim.js';'WATER'='water.js';'RENDER'='render.js';'UI'='controls.js'}.GetEnumerator()){
    $page=$page.Replace("@@$($pair.Key)@@",(Read-Scene $pair.Value))
}
$page=$page.Replace('@@PULSEJS@@',(Read-Scene 'Pulse.js')).Replace('@@PULSECSS@@',(Read-Scene 'Pulse.css'))
if($page.Contains('@@')){throw 'Unresolved resource'}
Push-Location -LiteralPath $BuildDir
try {
    [IO.File]::WriteAllText("$BuildDir\Koi.html",$page,$utf8)
    [IO.File]::WriteAllText("$BuildDir\scene.rc",'101 RCDATA "Koi.html"',$utf8)
    & $rc scene.rc -O coff -o scene.o
    if($LASTEXITCODE){throw 'Resource compilation failed'}
    & $compiler -std=c++17 -fms-extensions -fno-exceptions -fno-rtti -O2 -Wall -shared -static -s -I $include "$PSScriptRoot\Pond.cpp" scene.o $lib -lshlwapi -lole32 -luuid -o PulsePond.dll
    if($LASTEXITCODE){throw 'Pond compilation failed'}
    Copy-Item -LiteralPath 'PulsePond.dll' -Destination $folder -Force
    Copy-Item -LiteralPath "$Sdk\runtimes\win-x64\native\WebView2Loader.dll" -Destination $folder -Force
    foreach($n in 'LICENSE','NOTICE'){Copy-Item -LiteralPath "$Sdk\$n.txt" -Destination "$folder\WebView2-$n.txt" -Force}
    Write-Host "Built $folder"
}finally{Pop-Location}
