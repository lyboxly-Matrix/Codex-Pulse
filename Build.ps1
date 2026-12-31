param([string]$Destination = '',[switch]$Check)
$ErrorActionPreference = 'Stop'
$fx=Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319'
$csc=Join-Path $fx 'csc.exe'
if(-not (Test-Path -LiteralPath $csc)){throw 'Windows x64 .NET Framework 4.8 compiler missing.'}
if (!$Destination){ $Destination = Join-Path $PSScriptRoot 'bin' }
$Destination=[IO.Path]::GetFullPath($Destination)
[void][IO.Directory]::CreateDirectory($Destination)
$leaf=if($Check){'Check.exe'}else{'Codex Pulse.exe'}
$target=Join-Path $Destination $leaf
$stage=Join-Path $Destination ("stage-"+[guid]::NewGuid().ToString('N')+'.exe')
if(Test-Path -LiteralPath $target){$stream=[IO.File]::Open($target,'Open','Read','None');$stream.Dispose()}
Push-Location -LiteralPath $PSScriptRoot
try{
 Write-Host "Building $leaf (x64) ..."
 $params=@('/nologo','/codepage:65001','/optimize+','/platform:x64',"/out:$stage")
 if($Check){
    $params+=@('/define:TEST','Check.cs','Football.cs','Positions.cs','/r:System.Security.dll','/r:Microsoft.VisualBasic.dll')
    $params+=@('Tests\FinanceTests.cs','Tests\WeatherTests.cs','Tests\TrendTests.cs','Tests\MonitorTests.cs')
 }else{
  $params+=@('/target:winexe','/win32icon:Pulse.ico','/resource:Panel.xaml,Panel.xaml','/resource:Classic.xaml,Classic.xaml','/resource:Classic.ico,Classic.ico','/resource:Pulse.ico,Pulse.ico','Classic.cs','/r:System.Xaml.dll','/r:System.Windows.Forms.dll','/r:System.Drawing.dll',"/r:$fx\WPF\WindowsBase.dll","/r:$fx\WPF\PresentationCore.dll","/r:$fx\WPF\PresentationFramework.dll",'App.cs','Art.cs','TrendPanel.cs')
 }
 if(!$Check){
   $params+='PondView.cs'
   $params+=@('Workspace.cs','Glass.cs','CalendarPage.cs','/resource:Flyout.xaml,Flyout.xaml','GoldSkin.cs','Markets.cs','/resource:Markets.xaml,Markets.xaml')
   $params+=@('Portfolio.cs','Positions.cs','/resource:Portfolio.xaml,Portfolio.xaml','/r:System.Security.dll','/r:Microsoft.VisualBasic.dll')
   $params+=@('Weather.cs','Football.cs')
   $params+=@('Themes.cs','MaterialSkin.cs','WeatherBanner.cs','/resource:Materials/NOTICE.md,Materials.NOTICE.md')
   $params+=@('Studio.cs','StudioDeck.cs','StudioPanels.cs','PrismCharts.cs','/resource:Studio.xaml,Studio.xaml','/resource:StudioIcons.txt,StudioIcons.txt')
   foreach($img in 'prism.jpg','abyss.jpg','prism-logo.png'){$params+="/resource:Materials/$img,Materials.$img"}
   $params+=@('/resource:Materials/jade.jpg,Materials.jade.jpg','/resource:Materials/jade-tile.jpg,Materials.jade-tile.jpg')
   foreach($res in 'Weather.xaml','WeatherIcons.txt','Tabler-LICENSE.txt','Taihu.jpg','Skyline.jpg','Bridge.jpg','Buns.jpg','Canal.jpg','Theatre.jpg'){$params+="/resource:$res,$res"}
 }
 $params+=@('Almanac.cs','/resource:CalendarData.txt,CalendarData.txt','Journal.cs','Trends.cs','Network.cs','Model.cs','Optimize.cs','MarketData.cs','WeatherData.cs','/r:System.Net.Http.dll','/r:System.Web.Extensions.dll')
 $params+='Observation.cs'
 & $csc @params
 if($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath $stage)){throw 'Compilation failed'}
 $id=[Reflection.AssemblyName]::GetAssemblyName($stage)
 if(!$id){throw 'Assembly validation failed'}
 if([IO.File]::Exists($target)){
    [IO.File]::Replace($stage,$target,($target+'.'+[guid]::NewGuid().ToString('N')+'.bak'))
 }else{[IO.File]::Move($stage,$target)}
 Write-Host "Ready: $target" (Get-Item -LiteralPath $target).Length "bytes"
}finally{Pop-Location}
