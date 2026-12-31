using System;
using System.IO;
using System.Text;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Shapes;
using System.Windows.Markup;
using System.Windows.Shell;
using System.Windows.Threading;
using System.Threading;
using System.Threading.Tasks;
using System.Reflection;
using System.Collections.Generic;
using System.Diagnostics;
using Forms=System.Windows.Forms;

[assembly:AssemblyTitle("Codex Pulse")]
[assembly:AssemblyDescription("Codex 网络监视器、天气、万年历、持仓与市场行情")]
[assembly:AssemblyVersion("1.19.1.0")]
namespace Pulse {
internal static class Program {
    [System.Runtime.InteropServices.DllImport("user32.dll")] static extern bool SetProcessDPIAware();
    [STAThread] static int Main(){
        SetProcessDPIAware();
        bool owner;
        // Isolated profile launches must not signal the desktop's regular instance.
        string profile="";
        try{
            string data=Paths.Data.TrimEnd('\\','/');
            string standard=System.IO.Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"CodexPulse");
            if(!String.Equals(standard,data,StringComparison.OrdinalIgnoreCase))
                profile="_"+ReconnectBook.Hash(data.ToUpperInvariant());
        }catch{MessageBox.Show("无法使用指定的数据目录，请检查 CODEX_PULSE_HOME。","Codex Pulse");return 1;}
        string signal=@"Local\CodexPulse_Show_v1"+profile;
        using(var mutex=new Mutex(true,@"Local\CodexPulse_monitor_v1"+profile,out owner)){
            if(!owner){try{using(var existing=EventWaitHandle.OpenExisting(signal))existing.Set();}catch{MessageBox.Show("Codex Pulse 已运行，可在系统托盘中打开。");}return 0;}
            try{
                var app=new Application();
                var win=new PanelWindow();
                using(var show=new EventWaitHandle(false,EventResetMode.AutoReset,signal)){
                    var token=ThreadPool.RegisterWaitForSingleObject(show,(o,t)=>win.Dispatcher.BeginInvoke(new Action(win.Reveal)),null,-1,false);
                    int rc=app.Run(win);token.Unregister(null);return rc;
                }
            }catch(Exception e){MessageBox.Show(e.GetBaseException().Message,"Codex Pulse · 启动失败",MessageBoxButton.OK,MessageBoxImage.Error);return 1;}
        }
    }
}
public partial class PanelWindow:Window {
    [System.Runtime.InteropServices.DllImport("dwmapi.dll")]
    static extern int DwmSetWindowAttribute(IntPtr hwnd,int attribute,ref int value,int size);
    void Corners(){
        IntPtr hwnd=new System.Windows.Interop.WindowInteropHelper(this).Handle;
        if(hwnd!=IntPtr.Zero){
            int prefer=matrix?2:0;
            try{DwmSetWindowAttribute(hwnd,33,ref prefer,4);}catch(DllNotFoundException){}
        }
    }
    Grid root;
    readonly Journal journal=new Journal();
    readonly Observation observation;
    string observationText="";
    bool awaitingRestart;
    readonly string[] displayedNodes=new string[8];
    DateTime nextSummary;
    int addressChanged;
    volatile bool changedPath,cancelCheck;
    void AddressChanged(object sender,EventArgs args){Interlocked.Exchange(ref addressChanged,1);}
    Machine machine;
    Probe probe=new Probe();
    readonly Samples samples=new Samples();
    DateTime nextPing=DateTime.MinValue,blockedUntil=DateTime.MinValue;
    bool pinging,needsPaint;
    int badTests;
    bool Active{
        get{return all.Count>0&&(DateTime.UtcNow-all[all.Count-1].Time).TotalSeconds<90;}
    }
    Doctor doctor;
    View view;
    SocketHistory sockets=new SocketHistory(new List<Hit>());
    Quality grade;
    List<Hit> all=new List<Hit>(),rows=new List<Hit>(),history=new List<Hit>();
    List<Hit> recent=new List<Hit>();
    string scope="",error="",action="",status="",note="",prefs;
    DateTime nextProbe=DateTime.MinValue,lastTest=DateTime.MinValue,readAt=DateTime.MinValue;
    int rev=-1,tab=3,selected=-1,page,pageSize=5,ticks,running=-1,queued;
    bool still,mini,busy,auto=true,filter,closed,paused,exitPending;
    Forms.NotifyIcon tray;
    System.Drawing.Icon appIcon;
    Button[] buttons=new Button[8];TextBlock[] values=new TextBlock[8],names=new TextBlock[8];
    readonly Brush[] marker=new Brush[ColorKit.Ink.Length];
    Hit lastHandshake;
    SignalVisual wave,small;
    Skin skin=Skin.Matrix;
    bool matrix {get{return skin!=Skin.Classic;}}
    MarketsPage markets;
    PortfolioPage stocks;
    WeatherPage weather;
    string themeFile;
    Spark plot;
    LevelMeter qualityMeter,stabilityMeter;
    Hit[] chartEvents=new Hit[0];
    string chartTitle="";
    readonly DispatcherTimer animation=new DispatcherTimer(DispatcherPriority.Background);
    Rect normal;
    public PanelWindow(){
        WindowStartupLocation=WindowStartupLocation.CenterScreen;Title="Codex Pulse";Width=740;Height=Math.Min(698,SystemParameters.WorkArea.Height-12);MinWidth=666;MinHeight=632;
        WindowChrome.SetWindowChrome(this,new WindowChrome{CaptionHeight=43,ResizeBorderThickness=new Thickness(6),GlassFrameThickness=new Thickness(0),CornerRadius=new CornerRadius(0),UseAeroCaptionButtons=false});
        prefs=System.IO.Path.Combine(Paths.Data,"passive.txt");
        journal.Trends=new ReconnectBook(System.IO.Path.Combine(System.IO.Path.GetDirectoryName(prefs),"reconnect-v1.csv"));
        observation=new Observation(System.IO.Path.Combine(System.IO.Path.GetDirectoryName(prefs),"observation-v1.txt"));
        auto=!File.Exists(prefs);
        try{if(File.Exists(prefs))auto=File.ReadAllText(prefs)!="passive";}catch{}
        themeFile=System.IO.Path.Combine(System.IO.Path.GetDirectoryName(prefs),"theme.txt");
        try{
            string saved=File.Exists(themeFile)?File.ReadAllText(themeFile).Trim():"matrix";
            skin=Themes.Read(saved);
        }catch{skin=Skin.Matrix;}
        bool savedKoi=skin==Skin.Koi;
        if(savedKoi)skin=PreviousTheme();
        bool startGold=Environment.GetCommandLineArgs().Contains("--gold");
        if(startGold)skin=Skin.Gold;
        var flags=Environment.GetCommandLineArgs();
        if(flags.Contains("--prism"))skin=Skin.Prism;
        if(flags.Contains("--abyss"))skin=Skin.Abyss;
        // Glass setup may dispatch Loaded while SourceInitialized is still
        // running. Install the window hook before making any calls into DWM.
        InitPond();InitGlass();InitWorkspace();
        if(StudioSkin.Is(skin))FitStudio(true);
        LoadSkin();
        bool forceSkin=startGold||flags.Contains("--prism")||flags.Contains("--abyss");
        if(forceSkin)SaveTheme();
        animation.Tick+=(s,e)=>{SignalVisual tr=mini?small:wave;tr.Phase+=animation.Interval.TotalSeconds*1.18;tr.Paint();};
        Loaded+=(s,e)=>{
            Corners();UpdateIcon();
            tray=new Forms.NotifyIcon{Icon=appIcon,Text="Codex Pulse",Visible=true};
            tray.MouseClick+=(a,b)=>{if(b.Button==Forms.MouseButtons.Left)Reveal();};
            var cm=new Forms.ContextMenu();
            cm.MenuItems.Add("打开监视器",(a,b)=>{Reveal();ShowPages(Pages.Network);});
            cm.MenuItems.Add("天气与踢球",(a,b)=>{Reveal();ShowPages(Pages.Weather);});
            cm.MenuItems.Add("万年历",(a,b)=>{Reveal();ShowPages(Pages.Calendar);});
            cm.MenuItems.Add("我的持仓",(a,b)=>{Reveal();ShowPages(Pages.Stocks);});
            cm.MenuItems.Add("市场行情",(a,b)=>{Reveal();ShowPages(Pages.Markets);});
            pondMenu=cm.MenuItems.Add("清溪锦鲤主题",(a,b)=>{Reveal();TogglePond();});
            cm.MenuItems.Add("深度检测",(a,b)=>{Reveal();ShowPages(Pages.Network);Start(1);});
            cm.MenuItems.Add("退出",(a,b)=>Close());tray.ContextMenu=cm;
            try{System.Net.NetworkInformation.NetworkChange.NetworkAddressChanged+=AddressChanged;}catch{}
            ShowTab(tab);Rate();Loop();
            if(flags.Contains("--koi")||(!forceSkin&&savedKoi))
                Dispatcher.BeginInvoke(DispatcherPriority.Loaded,new Action(()=>OpenPond()));
        };
        SizeChanged+=(s,e)=>ShowClock();
        StateChanged+=(s,e)=>{
            if(WindowState==WindowState.Minimized)Hide();
            Btn("Zoom").Content=WindowState==WindowState.Maximized?"\uE923":"\uE922";
            root.Margin=WindowState==WindowState.Maximized?new Thickness(SystemParameters.ResizeFrameVerticalBorderWidth+4):new Thickness();
            if(deck!=null)deck.SyncFrame();
            Rate();
        };
        IsVisibleChanged+=(s,e)=>Rate();Activated+=(s,e)=>Rate();Deactivated+=(s,e)=>Rate();
        Closed+=(s,e)=>{if(popup!=null)popup.IsOpen=false;closed=true;probe.Dispose();animation.Stop();if(tray!=null){tray.Visible=false;tray.Dispose();}if(appIcon!=null)appIcon.Dispose();};
        Closed+=(s,e)=>{try{System.Net.NetworkInformation.NetworkChange.NetworkAddressChanged-=AddressChanged;}catch{}};
        Closing+=(s,e)=>{if(running>=2){e.Cancel=true;exitPending=true;cancelCheck=true;Txt("Official","正在完成配置检查，随后自动退出。");}};
    }
    void UpdateIcon(){
        using(var s=Assembly.GetExecutingAssembly().GetManifestResourceStream(matrix?"Pulse.ico":"Classic.ico"))
        using(var source=new System.Drawing.Icon(s)){
            var next=GoldSkin.Enabled||MaterialSkin.Active?GoldSkin.AppIcon():(System.Drawing.Icon)source.Clone();
            var previous=appIcon;appIcon=next;
            if(tray!=null)tray.Icon=appIcon;
            var image=System.Windows.Interop.Imaging.CreateBitmapSourceFromHIcon(next.Handle,Int32Rect.Empty,BitmapSizeOptions.FromEmptyOptions());
            image.Freeze();Icon=image;
            if(previous!=null)previous.Dispose();
        }
    }
    void SyncCaption(){
        CaptionPages();
        Btn("Theme").ToolTip="切换主题 · "+Themes.Title(skin)+"  /  清溪锦鲤 (Ctrl+K)";
        Btn("Motion").ToolTip=still?"继续动效，监测保持运行":skin==Skin.Gold?"暂停金色波形，监测继续":skin==Skin.Matrix?"暂停数字雨和光效，监测继续":"暂停波形，监测继续";
        Get<TextBlock>("Wordmark").FontSize=mini?13:matrix?16:15;
        Btn("Shrink").Content=mini?"\uE8A9":"\uE8A7";
        Btn("Zoom").Content=WindowState==WindowState.Maximized?"\uE923":"\uE922";
        Btn("Motion").Content=still?"\uE768":"\uE769";
        Btn("Motion").Foreground=ColorKit.B(still?(ColorKit.Matrix?"63FF8D":"5FF0CC"):(ColorKit.Matrix?"ACC5B3":"B5C5D9"));
        Btn("Pin").Foreground=ColorKit.B(Topmost?(ColorKit.Matrix?"63FF8D":"5FF0CC"):(ColorKit.Matrix?"ACC5B3":"B5C5D9"));
        if(MaterialSkin.Active)MaterialSkin.Caption(root,Topmost,still);
        if(deck!=null)deck.SyncFrame();
    }
    void SwitchTheme(Skin next){
        if(next==Skin.Koi){OpenPond(true);return;}
        if(pondOpen)ClosePond();
        SetSkin(next);SaveTheme();
    }
    void SetSkin(Skin next){
        if(skin==next)return;
        animation.Stop();
        double phase=wave.Phase,tinyPhase=small.Phase;
        bool wasWide=StudioSkin.Is(skin);
        skin=next;
        if(wasWide!=StudioSkin.Is(skin))FitStudio(false);
        LoadSkin();
        wave.Phase=phase;small.Phase=tinyPhase;
        Corners();ApplyGlass();grade=null;
        Apply();ShowTab(tab,true);UpdateIcon();Rate();
    }
    void SaveTheme(){
        try{Directory.CreateDirectory(System.IO.Path.GetDirectoryName(themeFile));File.WriteAllText(themeFile,skin.ToString().ToLowerInvariant());}
        catch{Btn("Theme").ToolTip="主题已切换，当前无法保存偏好。";}
    }
    void LoadSkin(){
        Array.Clear(displayedNodes,0,displayedNodes.Length);
        bool changeMaterial=root!=null;
        bool overview=deck!=null&&deck.Overview;
        if(popup!=null)popup.IsOpen=false;
        GoldSkin.Enabled=skin==Skin.Gold;
        MaterialSkin.Select(skin);
        deck=null;
        ColorKit.Matrix=matrix;
        wave=matrix?(SignalVisual)new Trace():new ClassicTrace();
        small=matrix?(SignalVisual)new Trace{Compact=true}:new ClassicTrace{Compact=true};
        plot=new Spark();

        root=GoldSkin.Load(matrix?"Panel.xaml":"Classic.xaml");
        if(GoldSkin.Enabled)GoldSkin.Finish(root);
        if(MaterialSkin.Active)MaterialSkin.Finish(root);
        FinishFrame();
        Content=root;WindowChrome.SetIsHitTestVisibleInChrome(Get<StackPanel>("Caption"),true);
        if(changeMaterial){
            if(calendar!=null)calendar=new CalendarPage(calendar.Selected);
            if(weather!=null)weather.Restyle();
            if(stocks!=null)stocks.Restyle();
            if(markets!=null)markets.Restyle();
        }
        TextOptions.SetTextFormattingMode(this,TextFormattingMode.Display);
        Get<Grid>("Wave").Children.Add(wave);Get<Grid>("MiniWave").Children.Add(small);Get<Grid>("Plot").Children.Add(plot);
        if(matrix){
            for(int n=0;n<marker.Length;n++){
                string color=ColorKit.Ink[n];
                var wash=new LinearGradientBrush{StartPoint=new Point(0,0),EndPoint=new Point(0,1)};
                wash.GradientStops.Add(new GradientStop(ColorKit.B("00"+color).Color,.15));
                wash.GradientStops.Add(new GradientStop(ColorKit.B("21"+color).Color,.71));
                wash.GradientStops.Add(new GradientStop(ColorKit.B("10"+color).Color,1));
                wash.Freeze();marker[n]=wash;
            }
            qualityMeter=new LevelMeter{IsHitTestVisible=false};
            stabilityMeter=new LevelMeter{IsHitTestVisible=false};
            Get<Grid>("Meter").Children.Insert(0,qualityMeter);
            Get<Grid>("StableMeter").Children.Insert(0,stabilityMeter);
            var chart=Get<Grid>("Plot");
            chart.MouseMove+=(s,e)=>InspectChart(plot.Nearest(e.GetPosition(plot).X),false);
            chart.MouseLeave+=(s,e)=>InspectChart(-1,false);
            chart.GotKeyboardFocus+=(s,e)=>InspectChart(chartEvents.Length-1,false);
            chart.LostKeyboardFocus+=(s,e)=>InspectChart(-1,false);
            chart.PreviewKeyDown+=(s,e)=>{
                int count=chartEvents.Length;if(count==0)return;
                int cursor=plot.CursorIndex;
                if(e.Key==Key.Left)cursor=cursor<0?count-1:Math.Max(0,cursor-1);
                else if(e.Key==Key.Right)cursor=Math.Min(cursor+1,count-1);
                else if(e.Key==Key.Home)cursor=0;
                else if(e.Key==Key.End)cursor=count-1;
                else if(e.Key==Key.Escape)cursor=-1;
                else return;
                e.Handled=true;
                InspectChart(cursor,false);
            };
            Click("Locate",()=>{selected=-1;ShowTab(0);});
            Click("ViewAll",()=>{filter=false;ShowTab(1);});
            Get<Grid>("Evidence").SizeChanged+=(s,e)=>{
                bool compact=e.NewSize.Height<123;
                var box=Get<Border>("ProofBox");
                box.Padding=compact?new Thickness(8,3,8,3):new Thickness(11,8,11,8);
                var proof=Get<TextBlock>("Proof");
                proof.LineHeight=compact?17:19;proof.MaxHeight=compact?35:39;proof.FontSize=compact?12:13;
                var tip=Get<TextBlock>("Tip");
                tip.FontSize=compact?12:13;
                tip.LineHeight=compact?17:20;
                tip.Margin=new Thickness(1,compact?3:9,0,0);
            };
        }
        for(int i=0;i<8;i++){
            int id=i;
            var stack=new StackPanel();
            stack.Children.Add(new Border{Height=matrix?66:80});
            stack.Children.Add(names[i]=new TextBlock{Text=View.Names[i],HorizontalAlignment=HorizontalAlignment.Center,FontSize=12,Foreground=ColorKit.B((ColorKit.Matrix?"D0E9D7":"D0DDEE"))});
            values[i]=new TextBlock{HorizontalAlignment=HorizontalAlignment.Center,Margin=new Thickness(0,5,0,0),FontSize=13,FontFamily=new FontFamily("Bahnschrift, Microsoft YaHei UI"),Text="—"};
            stack.Children.Add(values[i]);
            var b=buttons[i]=new Button{Content=stack,Padding=new Thickness(0),Height=matrix?118:138,VerticalAlignment=VerticalAlignment.Top};
            if(matrix)b.Style=(Style)root.Resources["node"];
            b.Click+=(s,e)=>{selected=matrix&&selected==id?-1:id;ShowTab(0);};
            Get<System.Windows.Controls.Primitives.UniformGrid>("Buttons").Children.Add(b);
        }
        HookTrends();
        Click("Summary",()=>ShowTab(0));Click("History",()=>ShowTab(1));Click("Stats",()=>ShowTab(2));
        Click("Minimize",()=>WindowState=WindowState.Minimized);
        Click("Quit",Close);Click("Zoom",()=>WindowState=WindowState==WindowState.Maximized?WindowState.Normal:WindowState.Maximized);
        Click("Theme",OpenThemes);
        Click("WeatherSwitch",()=>FocusPage(Pages.Weather));
        Click("StockSwitch",()=>FocusPage(Pages.Stocks));
        Click("MarketSwitch",()=>FocusPage(Pages.Markets));
        Click("CalendarSwitch",()=>FocusPage(Pages.Calendar));
        Click("LayoutSwitch",()=>OpenOptions(true));
        Click("GlassSwitch",()=>OpenOptions(false));
        Click("Motion",()=>{still=!still;SyncCaption();Rate();PausePond();});
        Click("Pin",()=>{Topmost=!Topmost;SyncCaption();});
        Click("Shrink",ToggleMini);Click("Follow",()=>{selected=-1;Refresh();});
        Click("Scope",Pick);Click("Copy",Copy);
        Click("Test",()=>Start(1));Click("Optimize",()=>{
            if(running==2){cancelCheck=true;action="正在安全取消";Refresh();}else Start(2);
        });
        var undo=new MenuItem{Header="撤销上次优化"};undo.Click+=(s,e)=>Start(3);
        var menu=DarkMenu();menu.Items.Add(undo);Btn("Optimize").ContextMenu=menu;
        menu.Opened+=(s,e)=>undo.IsEnabled=!busy&&new Tuner(Paths.Home).Restorable()!=null;
        Click("Filter",()=>{filter=!filter;page=0;paused=false;Replay(true);});
        Click("Latest",()=>{page=0;paused=false;Replay(true);});
        Click("Next",()=>{page++;paused=true;Replay(false);});
        Click("Prev",()=>{page--;Replay(false);});
        Click("Auto",()=>{auto=!auto;if(!auto)probe.Dispose();
            try{Directory.CreateDirectory(System.IO.Path.GetDirectoryName(prefs));File.WriteAllText(prefs,auto?"auto":"passive");}
            catch{note="本次设置仅对当前进程有效";}nextProbe=DateTime.UtcNow;Refresh();});
        Get<StackPanel>("Events").SizeChanged+=(s,e)=>{if(tab==1)Replay(false);};
        Get<StackPanel>("Recent").SizeChanged+=(s,e)=>{if(tab==0)RenderRecent();};
        Get<StackPanel>("Table").SizeChanged+=(s,e)=>{if(tab==2)Statistics();};
        if(StudioSkin.Active){
            deck=new StudioDeck(this){Overview=overview};
            Click("LiveTab",()=>deck.ShowLive());
            Grid.SetRowSpan(deck,2);root.Children.Add(deck);
        }
        ArrangePages();SyncCaption();
        root.Margin=WindowState==WindowState.Maximized?new Thickness(SystemParameters.ResizeFrameVerticalBorderWidth+4):new Thickness();
    }
    T Get<T>(string name) where T:FrameworkElement{return (T)root.FindName(name);}
    Button Btn(string name){return Get<Button>(name);}
    void Click(string n,Action act){Btn(n).Click+=(s,e)=>act();}
    void Txt(string n,string v){var x=Get<TextBlock>(n);if(x.Text!=v)x.Text=v;}
    void ShowElement(string n,bool vis){Get<FrameworkElement>(n).Visibility=vis?Visibility.Visible:Visibility.Collapsed;}
    void Rate(){
        if(still||closed||(!Has(Pages.Network)||StudioNetwork)&&!mini||!IsVisible||WindowState==WindowState.Minimized||!SystemParameters.ClientAreaAnimation){animation.Stop();return;}
        animation.Interval=TimeSpan.FromMilliseconds(!IsActive?320:mini?130:76);animation.Start();
    }
    public void Reveal(){Show();if(WindowState==WindowState.Minimized)WindowState=WindowState.Normal;Activate();Refresh();}
    void ToggleMini(){
        if(WindowState!=WindowState.Normal)WindowState=WindowState.Normal;
        mini=!mini;
        if(mini){
            normal=new Rect(Left,Top,Width,Height);
            // Collapse the full dashboard and navigation before resizing the
            // HWND. WPF otherwise tries to lay out the trend grid at 326 DIP.
            SyncCaption();UpdateLayout();
            MinWidth=309;MinHeight=105;Width=326;Height=108;MaxWidth=460;MaxHeight=122;
        }else{
            MaxWidth=Double.PositiveInfinity;MaxHeight=Double.PositiveInfinity;MinWidth=StudioSkin.Active?910:666;MinHeight=632;
            Width=normal.Width;Height=normal.Height;
            var area=Forms.Screen.FromHandle(new System.Windows.Interop.WindowInteropHelper(this).Handle).WorkingArea;
            var transform=PresentationSource.FromVisual(this).CompositionTarget.TransformFromDevice;
            var a=transform.Transform(new Point(area.Left,area.Top));var b=transform.Transform(new Point(area.Right,area.Bottom));
            Left=Math.Max(a.X,Math.Min(Left,b.X-Width));Top=Math.Max(a.Y,Math.Min(Top,b.Y-Height));
            SyncCaption();
        }
        Rate();Refresh();
    }
    async void Loop(){
        var sw=new Stopwatch();
        while(!closed){
            sw.Restart();
            try{
                bool newAddress=Interlocked.Exchange(ref addressChanged,0)!=0;
                if(newAddress&&busy)changedPath=true;
                bool snapshot=ticks++%(Active||busy?2:6)==0||machine==null||newAddress;
                Machine fresh=null;
                await Task.Run(()=>{
                    journal.Read();
                    if(snapshot){
                        fresh=Machine.Sample();
                        observation.Inspect(DateTime.UtcNow,fresh.ClientSince,()=>new Tuner(Paths.Home).Restorable(),
                            journal.Error==""?journal.All:null);
                    }
                });
                if(closed)return;
                DateTime now=DateTime.UtcNow;
                if(fresh!=null){
                    if(newAddress||fresh.ChangedFrom(machine)){
                        samples.Reset(now);probe.Dispose();probe=new Probe();doctor=null;
                        sockets=new SocketHistory(rows,samples.Since);
                        nextProbe=now;badTests=0;changedPath=busy;
                    }else if(machine==null&&fresh.ClientSince>now.AddMinutes(-2)){
                        samples.Reset(fresh.ClientSince);
                    }
                    machine=fresh;
                }
                readAt=now;error=journal.Error;
                currentSeries=journal.Trends.Series;trendWarning=journal.Trends.Warning;
                if(rev!=journal.Revision){
                    rev=journal.Revision;all=new List<Hit>(journal.All);Apply();
                    for(int k=all.Count-1;k>=0&&(now-all[k].Time).TotalSeconds<3;k--){
                        if(all[k].Level>=2&&!(all[k].Detail??"").StartsWith("HTTP ")&&(now-lastTest).TotalSeconds>10){nextProbe=now;break;}
                    }
                }
                bool active=Active;
                if(now>=nextSummary){
                    nextSummary=now.AddSeconds(15);
                    observationText=observation.Describe(now,currentSeries,error!=""?error:trendWarning);
                    if(awaitingRestart&&observationText.StartsWith("优化观察")){
                        note="已检测到 Codex 重启，悬停一键优化查看对比。";awaitingRestart=false;
                    }
                }
                if(!active&&(now-probe.At).TotalSeconds>25)probe.Dispose();
                if(!busy&&!pinging&&auto&&machine!=null&&machine.Count>0&&machine.Online!=false&&machine.Listening!=false&&now>=blockedUntil){
                    if(active&&nextProbe>now.AddSeconds(46))nextProbe=now;
                    if(now>=nextProbe)Start(0);
                    else if(active&&probe.Connected&&now>=nextPing)Quick();
                }
                Refresh();
            }catch(Exception ex){error="监测暂不可用 · "+ex.GetType().Name;Txt("Source",error);}
            await Task.Delay(Math.Max(100,1000-(int)sw.ElapsedMilliseconds));
        }
    }
    async void Quick(){
        if(pinging||busy)return;
        pinging=true;var target=probe;
        try{
            int? ms=await Task.Run(()=>target.Ping());
            if(closed||!auto||target!=probe)return;
            DateTime now=DateTime.UtcNow;
            if(ms.HasValue)samples.RecordHeader(now,ms.Value);
            if(target.Restricted)blockedUntil=now.AddMinutes(5);
            else if(!ms.HasValue){
                // A closed keep-alive is not a network outage. Only count
                // actual timeouts, and confirm on a fresh, rate-limited socket.
                if(target.HeaderTimeout)samples.RecordTimeout(now);
                var due=lastTest.AddSeconds(10);
                if(nextProbe>due)nextProbe=due;
            }
            nextPing=now.AddSeconds(samples.Interval(now));
        }catch{target.Dispose();}
        finally{
            pinging=false;
            if(!closed&&queued!=0){int next=queued;queued=0;Start(next);}
        }
    }
    async void Start(int mode){
        if(pinging){
            if(mode>0&&queued==0){queued=mode;Txt("Official","正在完成轻量检测…");}
            return;
        }
        if(busy){
            if(running==0&&queued==0&&(mode==1||mode==2)){
                queued=mode;selected=-1;ShowTab(0);
            }
            return;
        }
        running=mode;changedPath=false;cancelCheck=false;
        busy=true;status=mode==0?"自动探测":mode==1?"深度检测":mode==2?"优化检查":"恢复配置";
        action=status;lastTest=DateTime.UtcNow;
        if(mode>0){note="";awaitingRestart=false;selected=-1;ShowTab(0);}
        string exe=machine==null?"":machine.Exe;
        Probe fresh=null;Doctor official=null;Tuner tuner=null;
        bool keep=auto&&Active&&DateTime.UtcNow>=blockedUntil;
        bool reuse=mode==1&&(DateTime.UtcNow-probe.At).TotalSeconds<5;
        Func<bool> interrupted=()=>changedPath||cancelCheck||Volatile.Read(ref addressChanged)!=0;
        if(mode==2&&DateTime.UtcNow<blockedUntil){
            busy=false;running=-1;note="对照请求仍在退避，稍后再试。未改配置。";Refresh();return;
        }
        if(!reuse&&mode!=3)probe.Dispose();
        Action<string> report=msg=>{if(!closed)Dispatcher.BeginInvoke(new Action(()=>{if(busy&&!cancelCheck){action=msg;Refresh();}}));};
        Refresh();
        try{
            await Task.Run(async ()=>{
                if(mode==3){tuner=new Tuner(Paths.Home);tuner.Undo();observation.Register(tuner);return;}
                fresh=reuse?probe:new Probe();
                Task<Doctor> check=null;
                if(mode==1)check=Task.Run(()=>Doctor.Run(exe));
                if(!reuse)await fresh.Run(report,null,keep);
                if(mode==1){report("验证官方握手");official=await check;}
                if(mode==2){
                    if(interrupted())return;
                    tuner=new Tuner(Paths.Home);
                    tuner.Run(fresh,flag=>Doctor.Run(exe,flag,interrupted),report,
                        ()=>!interrupted()&&fresh.SameProxy());
                    observation.Register(tuner);
                    official=tuner.Final;
                }
            });
            if(tuner!=null){note=tuner.Note;awaitingRestart=tuner.Applied;nextSummary=DateTime.MinValue;}
            if(closed||interrupted()){
                if(fresh!=null)fresh.Dispose();
                if(mode==2&&(tuner==null||tuner.Backup==""))
                    note=cancelCheck?"已取消优化，未改配置。":"网络已变化，未改配置。";
                else if(mode==1)note="网络已变化，对照结果已丢弃。";
                return;
            }
            if(fresh!=null&&fresh!=probe){
                probe=fresh;
                if(!auto)probe.Dispose();
                var previousBoundary=samples.Since;
                samples.Record(probe);
                if(samples.Since!=previousBoundary){sockets=new SocketHistory(rows,samples.Since);doctor=null;}
                if(probe.Restricted)blockedUntil=DateTime.UtcNow.AddMinutes(5);
                badTests=probe.Failure>=0||probe.HeaderTimeout?badTests+1:0;
                nextPing=DateTime.UtcNow.AddSeconds(samples.Interval(DateTime.UtcNow));
            }
            if(official!=null)doctor=official;
            if(mode==1)selected=probe.Failure>=0?probe.Failure:6;
            if(mode==2)selected=6;
        }catch(Exception ex){
            if(fresh!=null&&fresh!=probe)fresh.Dispose();
            note="操作中止 · "+ex.GetType().Name+"。请检查配置锁或权限。";
            if(tuner!=null&&tuner.Backup!="")note="写入后校验异常，请检查同目录 .pulse 备份。";
        }finally{
            busy=false;running=-1;nextProbe=DateTime.UtcNow.AddSeconds(changedPath?0:!Active?90:badTests==1?10:badTests==2?20:40);
            if(!closed){
                if(exitPending)Close();
                if(tab==2)Statistics();
                if(queued!=0){int next=queued;queued=0;Start(next);}
                else Refresh();
            }
        }
    }
    void InspectChart(int index,bool force){
        if(index<0||index>=chartEvents.Length)index=-1;
        if(!force&&plot.CursorIndex==index)return;
        plot.CursorIndex=index;
        plot.InvalidateVisual();
        Hit hit=index<0?null:chartEvents[index];
        var title=Get<TextBlock>("PlotTitle");
        title.Text=hit==null?chartTitle:hit.Stamp+"    #"+hit.ShortId+"    "+View.Format(hit.Duration);
        if(!matrix)return;
        title.Foreground=ColorKit.B(hit==null?"C5E6DD":"A9FFDA");
        Txt("PointCount",hit==null?(chartEvents.Length==0?"":"最近 "+chartEvents.Length+" 次"):(index+1)+" / "+chartEvents.Length);
        var chart=Get<Grid>("Plot");
        chart.ToolTip=hit==null?"请求到首个输出的间隔，包含推理时间。":hit.Time.ToLocalTime().ToString("MM-dd HH:mm:ss")+"  #"+hit.ShortId+"  首个输出 "+View.Format(hit.Duration)+"（含推理时间）";
        chart.Cursor=chartEvents.Length==0?Cursors.Arrow:Cursors.Cross;
        System.Windows.Automation.AutomationProperties.SetName(chart,title.Text+"，左右方向键查看各次输出间隔");
    }
    void Metric(string name,double? milliseconds){
        string value=milliseconds.HasValue?View.Format(milliseconds.Value):"—";
        if(!matrix){Txt(name,value);return;}
        var block=Get<TextBlock>(name);
        if((string)block.Tag==value)return;
        block.Tag=value;
        block.Inlines.Clear();
        int split=value.LastIndexOf(' ');
        if(split<0)block.Text=value;
        else{
            block.Inlines.Add(new System.Windows.Documents.Run(value.Substring(0,split)){FontSize=split>=5?21:25});
            block.Inlines.Add(new System.Windows.Documents.Run(value.Substring(split)){FontSize=14,Foreground=ColorKit.B("9FC7BE")});
        }
    }
    void Apply(){
        rows=scope==""?all:all.Where(x=>x.Key==scope).ToList();
        sockets=new SocketHistory(rows,samples.Since);
        if((!IsVisible||mini||!Has(Pages.Network))&&IsLoaded){needsPaint=true;return;}
        needsPaint=false;
        Btn("Scope").Content=(scope==""?"全部会话":"会话 #"+scope.Substring(Math.Max(0,scope.Length-5)))+"  ▾";
        Hit reading=matrix&&Get<Grid>("Plot").IsKeyboardFocused&&plot.CursorIndex>=0&&plot.CursorIndex<chartEvents.Length?chartEvents[plot.CursorIndex]:null;
        // The main panel only needs a bounded tail, not two reversed buffers
        // of every event in the last day on each output.
        var points=new List<Hit>(32);
        recent=new List<Hit>(7);lastHandshake=null;
        for(int i=rows.Count-1;i>=0;i--){
            var h=rows[i];
            if(recent.Count<7&&VisibleEvent(h))recent.Add(h);
            if(h.Kind=="data"&&h.Duration>=0&&points.Count<32)points.Add(h);
            if(lastHandshake==null&&h.Kind=="ok"&&h.Duration>=0)lastHandshake=h;
            if(points.Count==32&&lastHandshake!=null)break;
        }
        points.Reverse();chartEvents=points.ToArray();
        var handshake=lastHandshake;
        Metric("Handshake",handshake==null?(double?)null:handshake.Duration);
        Get<TextBlock>("Handshake").ToolTip=handshake==null?"当前日志内没有完成配对的握手":handshake.Time.ToLocalTime().ToString("MM-dd HH:mm:ss")+"  #"+handshake.ShortId;
        Metric("First",chartEvents.Length==0?(double?)null:chartEvents.Last().Duration);

        plot.Values=chartEvents.Select(x=>x.Duration).ToArray();
        chartTitle=plot.Values.Length==0?"等待配对样本":"最近 "+plot.Values.Length+" 次输出间隔   ·   峰值 "+View.Format(plot.Values.Max());
        if(matrix){

            chartTitle=plot.Values.Length==0?"暂无配对的输出记录":"首个输出间隔 · 含推理";
            ShowElement("PlotLegend",plot.Values.Length>0);
            if(plot.Values.Length>0){
                double[] valuesBySize=plot.Values.OrderBy(x=>x).ToArray();
                int n=valuesBySize.Length;
                plot.Median=(valuesBySize[(n-1)/2]+valuesBySize[n/2])*.5;
                Txt("MedianText","中位 "+View.Format(plot.Median));
                Txt("PeakText","峰值 "+View.Format(valuesBySize[n-1]));
            }
        }
        int sample=reading==null?-1:Array.IndexOf(chartEvents,reading);
        InspectChart(matrix&&Get<Grid>("Plot").IsMouseOver?plot.Nearest(Mouse.GetPosition(plot).X):sample,true);
        if(tab==0)RenderRecent();if(tab==1&&!paused)Replay(true);if(tab==2)Statistics();
    }
    static bool VisibleEvent(Hit x){return x.Level>1||x.Kind=="ok"||(x.Kind=="data"&&x.Duration>=0);}
    static string MeterColor(int score,string normal){
        return score==5?"72FFAC":score==4?"7EF5D3":normal;
    }
    static string Stamp(Hit hit){
        if(hit==null)return "暂无记录";
        var time=hit.Time.ToLocalTime();
        return time.Date==DateTime.Today?hit.Stamp:"昨日 "+time.ToString("HH:mm");
    }
    string SourceFor(int index){
        if(index==3&&machine!=null&&machine.Listening==false)return "本机端口";
        return index<2?"本机环境":index<6?"独立探测":"会话日志";
    }
    void UpdateIssue(){
        int id=view.Focus;
        var layer=view.Nodes[id];
        bool official=doctor!=null&&doctor.Success==false&&(DateTime.UtcNow-doctor.At).TotalSeconds<90&&id==6&&view.State<2;
        // A passive output or old WebSocket failure alone is not a current alert.
        bool issue=official||layer.State>=2&&(id<2||id>=6&&view.State>=2||id==3&&machine!=null&&machine.Listening==false||probe.Failure==id);
        ShowElement("Locate",issue);
        if(!issue)return;
        string detail=official?"官方对照 · 握手失败":SourceFor(id)+" · "+View.Names[id]+" "+layer.Value;
        string color=ColorKit.Ink[official?2:layer.State];
        var locate=Btn("Locate");
        Txt("Issue",detail);
        locate.Foreground=ColorKit.B(color);
        locate.Background=ColorKit.B("12"+color);
        locate.BorderBrush=ColorKit.B("68"+color);
        bool here=tab==0&&selected<0;
        ShowElement("LocateAction",!here);
        locate.Cursor=here?Cursors.Arrow:Cursors.Hand;
        locate.Focusable=!here;
        locate.ToolTip=(official?doctor.Result+"  "+doctor.Hint:layer.Text)+(here?"":"\n定位并恢复自动跟随");
        System.Windows.Automation.AutomationProperties.SetName(locate,detail+(here?"":"，定位并恢复自动跟随"));
    }
    void Refresh(){
        int first=rows.Count;
        var cutoff=DateTime.UtcNow.AddSeconds(-120);
        while(first>0&&rows[first-1].Time>=cutoff)first--;
        first=Math.Max(0,first-1);
        while(first<rows.Count&&rows[first].Time<samples.Since)first++;
        var liveRows=first==0?rows:rows.GetRange(first,rows.Count-first);
        view=new View(machine,probe,liveRows,error,doctor,sockets);
        var oldGrade=grade;
        grade=samples.Rate(machine,liveRows,error,doctor,DateTime.UtcNow);
        wave.States=small.States=view.Nodes.Select(x=>x.Tint).ToArray();wave.Selected=selected<0?view.Focus:selected;
        wave.Moving=small.Moving=view.State==1||busy;
        string trayText="网络 "+grade.Label+" · 稳定性 "+grade.Stability+" · "+view.Title;
        if(tray!=null&&tray.Text!=trayText)tray.Text=trayText;
        if(!IsVisible)return;
        Txt("Clock",DateTime.Now.ToString("HH:mm:ss"));
        if(deck!=null&&!mini&&!Multiple&&!StudioNetwork)deck.Update();
        if(mini){
            Txt("MiniGrade",grade.Label);Get<TextBlock>("MiniGrade").Foreground=ColorKit.B(matrix?MeterColor(grade.Score,grade.Color):grade.ClassicColor);
            Txt("MiniTitle",view.Title);Get<TextBlock>("MiniTitle").Foreground=ColorKit.B(ColorKit.Ink[view.State]);
            Txt("MiniSub","稳定性 "+grade.Stability+"  ·  "+(busy?action:grade.Basis));
            if(!animation.IsEnabled)small.Paint();
            return;
        }
        if(!Has(Pages.Network))return;
        if(needsPaint){Apply();oldGrade=null;}
        RefreshTrends();
        Txt("Heading",view.Title);
        Txt("Stability",matrix?grade.Stability:"稳定性  "+grade.Stability);
        if(!matrix)Get<TextBlock>("Stability").Foreground=ColorKit.B(grade.StableColor(false));
        Get<TextBlock>("Stability").ToolTip=grade.StabilityInfo;
        Get<TextBlock>("Heading").ToolTip=view.Title+"  "+view.Sub;
        string lastSeen=view.Last==null?"等待会话":"#"+view.Last.ShortId+"  "+Paths.Age(view.Last.Time);
        Txt("Sub",matrix?grade.Basis:grade.Basis+"   ·   "+lastSeen);
        if(matrix){
            Hit activity=view.Activity;
            if(activity!=null)lastSeen="#"+activity.ShortId+"  "+(view.State>=2&&view.Focus>=6?activity.Stamp:Paths.Age(activity.Time));
            if(view.Nodes[6].Idle&&view.State==0&&view.Nodes[7].Value=="空闲")
                lastSeen="上次成功 "+Stamp(sockets.Success);
            Txt("LastSeen",lastSeen);
            Txt("HandshakeAt",Stamp(lastHandshake));
            Txt("FirstAt",Stamp(chartEvents.LastOrDefault()));

            UpdateIssue();
            Get<TextBlock>("LastSeen").ToolTip=view.Nodes[6].Idle?view.Nodes[6].Text+"\n"+view.Sub:view.Sub;
            Get<TextBlock>("Heading").Foreground=ColorKit.B(view.State>1?ColorKit.Ink[view.State]:"EDFFF8");
            Get<Ellipse>("LiveLamp").Fill=ColorKit.B(ColorKit.Ink[view.State]);
            qualityMeter.Set(grade.Score,MeterColor(grade.Score,grade.Color));
            string stableColor=grade.StableScore==5?"96FF95":MeterColor(grade.StableScore,grade.StableColor(true));
            stabilityMeter.Set(grade.StableScore,stableColor);
            Get<TextBlock>("Stability").Foreground=ColorKit.B(stableColor);
            Get<TextBlock>("Stability").FontSize=grade.StableScore==0?16:20;
            Get<TextBlock>("Quality").FontSize=grade.Score==0?16:20;
            Get<TextBlock>("Heading").FontSize=view.Title.Length>7?14:17;
            bool full=grade.Basis.Length>16||grade.Basis.Contains(" · ");
            Grid.SetColumnSpan(Get<TextBlock>("Sub"),full?2:1);
            ShowElement("StableNote",!full);
            if(!full){
                int retries=liveRows.Count(x=>x.Kind=="retry"&&x.Time>=cutoff);
                string stableHint=grade.StabilityInfo.StartsWith("HTTP ")?grade.StabilityInfo.Split('·')[0]+"· 请求受阻":grade.StableScore==0?"等待会话样本":"2 分钟内重试 "+retries+" 次";
                if(grade.StableScore>0&&retries==0){
                    if(machine!=null&&machine.Online==false)stableHint="网络接口不可用";
                    else if(grade.StableScore<4||grade.StableScore==4&&liveRows.Any(h=>h.Time>=cutoff&&h.Level>=2&&!(h.Detail??"").StartsWith("HTTP ")))
                        stableHint="近期有连接异常";
                }
                Txt("StableNote",stableHint);
                Get<TextBlock>("StableNote").ToolTip=grade.StabilityInfo;
            }
            Get<StackPanel>("StabilityGroup").ToolTip=grade.StabilityInfo;
        }
        Get<TextBlock>("Sub").ToolTip=(matrix?grade.Basis:view.Sub)+Environment.NewLine+grade.Evidence;
        if(oldGrade==null||oldGrade.Basis!=grade.Basis||oldGrade.Evidence!=grade.Evidence||oldGrade.Score!=grade.Score||Get<TextBlock>("Quality").Text!=grade.Label){
            string accent=matrix?MeterColor(grade.Score,grade.Color):grade.ClassicColor;var brush=ColorKit.B(accent);
            Txt("Quality",grade.Label);Txt("MiniGrade",grade.Label);
            Get<TextBlock>("Quality").Foreground=Get<TextBlock>("MiniGrade").Foreground=brush;
            var badge=Get<Border>("GradeBadge");
            if(!matrix){badge.BorderBrush=ColorKit.B("64"+accent);badge.Background=ColorKit.B("18"+accent);}
            badge.ToolTip="网络质量估计  ·  "+grade.Basis+"\n"+grade.Evidence+"\n优先采用 2 分钟内的实际握手，其次为同一连接的 HTTPS 响应或独立建连。\n连续异常可提前降级。模型处理耗时不计入。";
            int bar=0;
            foreach(Rectangle r in Get<StackPanel>("Bars").Children)r.Fill=bar++<grade.Score?brush:ColorKit.B((ColorKit.Matrix?"2C4B37":"425465"));
        }
        Btn("Test").IsEnabled=!busy||(running==0&&queued==0);
        Btn("Optimize").IsEnabled=Btn("Test").IsEnabled||running==2&&!cancelCheck;
        Btn("Optimize").ToolTip=running==2?"再次点击取消，已写入时会尝试安全还原。":
            "原配置连续失败且代理连续通过才备份并应用，右键可撤销。"+(observationText==""?"":"\n"+observationText);
        Txt("TestLabel",busy&&running>0?(matrix?status+"中":action):"深度检测");
        Btn("Auto").Content=!auto?"仅被动监测  ○":DateTime.UtcNow<blockedUntil?"探测退避  ●":Active?"自适应探测  ●":"空闲低频  ●";
        Btn("Auto").ToolTip="每秒评估，本机端口活跃时约 2 秒、空闲时约 6 秒检查。活跃时约 5～10 秒复用 HTTPS，完整探测约 40 秒。点击切换探测方式。";
        if(StudioNetwork){deck.Update();if(deck.Overview)return;}
        for(int i=0;i<8;i++){
            Layer l=view.Nodes[i];bool active=i==wave.Selected;
            var key=String.Concat(l.Value,"|",l.Text,"|",l.Tint,active,i==selected,SourceFor(i));
            if(displayedNodes[i]==key)continue;
            displayedNodes[i]=key;
            values[i].Text=l.Value;values[i].Foreground=ColorKit.B(ColorKit.Ink[l.Tint]);
            var btn=buttons[i];
            if(matrix){
                string ink=ColorKit.Ink[l.Tint];
                btn.ToolTip=SourceFor(i)+"  ·  "+l.Text+(i==selected?"\n再次点击恢复自动跟随":"");
                names[i].FontWeight=active?FontWeights.SemiBold:FontWeights.Normal;
                names[i].Foreground=ColorKit.B(active||l.State>1?ink:"C1DFD6");
                btn.Background=active?marker[l.Tint]:Brushes.Transparent;
                btn.BorderBrush=active?ColorKit.B("46"+ink):Brushes.Transparent;
                btn.Foreground=active?ColorKit.B(ink):Brushes.Transparent;
                System.Windows.Automation.AutomationProperties.SetName(btn,SourceFor(i)+" "+View.Names[i]+" "+l.Value+(active?" 当前查看":""));
            }else{
                btn.ToolTip=l.Text;
                btn.Background=ColorKit.B(active?"122AC7C3":"00000000");
                btn.BorderBrush=ColorKit.B(active?"3846C7C8":"00000000");
            }
        }
        int id=wave.Selected;var focus=view.Nodes[id];
        Txt("DetailName",View.Names[id]+(matrix?"  ·  ":"   /   ")+focus.Value);
        Get<TextBlock>("DetailName").Foreground=ColorKit.B(ColorKit.Ink[focus.Tint]);
        if(matrix){
            Get<Ellipse>("FocusLamp").Fill=ColorKit.B(ColorKit.Ink[focus.Tint]);
            Get<Border>("ProofBox").Background=ColorKit.B("11"+ColorKit.Ink[focus.Tint]);
            Get<Border>("ProofBox").BorderBrush=ColorKit.B("92"+ColorKit.Ink[focus.Tint]);
        }
        Btn("Follow").Content=selected<0?"自动跟随  ●":"恢复自动跟随";
        if(matrix)Btn("Follow").ToolTip=selected<0?"点击节点可固定查看该层":"已固定"+View.Names[id]+"，点击恢复自动跟随";
        Txt("Proof",focus.Text);
        string tip=focus.Tip.StartsWith("官方对照 ")?"对照检测独立建立连接，现有会话可以复用先前的连接。":focus.Tip;
        if(matrix&&id==6&&doctor!=null&&doctor.Success==false&&view.State<2&&(DateTime.UtcNow-doctor.At).TotalSeconds<90)
            tip="官方对照握手失败。已有会话可继续使用先前的连接。";
        Txt("Tip",tip);
        if(matrix){
            Get<TextBlock>("Proof").ToolTip=focus.Text;
            Get<TextBlock>("Tip").ToolTip=Get<TextBlock>("Tip").Text;
        }
        string test=doctor==null?"官方握手尚未检测":"官方对照 "+doctor.At.ToLocalTime().ToString("HH:mm:ss")+"   "+doctor.Result+"  "+doctor.Hint;
        string label=busy?status+"  ·  "+action+"…"+(queued>0?(queued==2?"   完成后执行优化":"   完成后深度检测"):""):note!=""?note:test;
        Txt("Official",exitPending?"正在完成配置检查，随后自动退出。":label);Get<TextBlock>("Official").ToolTip=label+Environment.NewLine+test+(observationText==""?"":"\n"+observationText);
        Get<TextBlock>("Official").Foreground=ColorKit.B(busy?(ColorKit.Matrix?"8CF99A":"64CDE7"):note!=""?"FFD399":doctor!=null&&doctor.Success==true?(ColorKit.Matrix?"65EC89":"62DBC3"):(ColorKit.Matrix?"99BCA4":"A9BAD0"));
        string source=(error!=""?error:readAt==DateTime.MinValue?"日志读取中":"日志 "+readAt.ToLocalTime().ToString("HH:mm:ss"))+"    ·    "+probe.Route+(probe.At==DateTime.MinValue?"":"    ·    对照 "+probe.At.ToLocalTime().ToString("HH:mm:ss"));
        Txt("Source",source);Get<TextBlock>("Source").ToolTip=source+"  "+probe.Http;
        if(matrix){
            Get<Ellipse>("SourceLed").Fill=ColorKit.B(error!=""?"FF9C7A":readAt==DateTime.MinValue?"8BA6A2":"68E596");
            if(!busy&&note==""&&doctor!=null&&doctor.Success==false)
                Get<TextBlock>("Official").Foreground=ColorKit.B("FFD08B");
        }
        if(!animation.IsEnabled&&(mini||Has(Pages.Network)))(mini?small:wave).Paint();
    }
    static readonly string[] TabKeys={"Summary","History","Stats","TrendTab"};
    void MarkTab(string key,bool active){
        var b=Btn(key);
        b.BorderBrush=ColorKit.B(active?"67EFB7":"00000000");
        b.Foreground=ColorKit.B(active?"95FFD0":"99B9B1");
        b.FontWeight=active?FontWeights.SemiBold:FontWeights.Normal;
    }
    void ShowTab(int id,bool retain=false){
        if(StudioNetwork&&!retain)deck.ShowReport();
        tab=id;string[] panels={"Details","Timeline","Numbers","Trends"};
        for(int i=0;i<TabKeys.Length;i++){
            ShowElement(panels[i],i==id);
            if(matrix){
                MarkTab(TabKeys[i],i==id&&!(deck!=null&&deck.Overview&&!Multiple));
                continue;
            }
            Btn(TabKeys[i]).BorderThickness=new Thickness(1);
            Btn(TabKeys[i]).BorderBrush=ColorKit.B("00000000");
            Btn(TabKeys[i]).Background=ColorKit.B(i==id?"1B3342":"00000000");Btn(TabKeys[i]).Foreground=ColorKit.B(i==id?"7AF5D9":"ADBED2");
        }
        if(id==1){if(!retain){page=0;paused=false;}Replay(!retain||!paused);}if(id==2)Statistics();
        Refresh();if(id==0)RenderRecent();
    }
    static ContextMenu DarkMenu(){
        var menu=new ContextMenu{Background=ColorKit.B((ColorKit.Matrix?"08160D":"101B29")),BorderBrush=ColorKit.B((ColorKit.Matrix?"235836":"314860")),Foreground=ColorKit.B((ColorKit.Matrix?"DBFFE2":"E9F2FC")),Padding=new Thickness(2)};
        var style=new Style(typeof(MenuItem));
        style.Setters.Add(new Setter(Control.ForegroundProperty,ColorKit.B((ColorKit.Matrix?"D1F9DD":"D3DFEC"))));
        style.Setters.Add(new Setter(Control.BackgroundProperty,ColorKit.B((ColorKit.Matrix?"08160D":"101B29"))));
        var hilite=new Trigger{Property=MenuItem.IsHighlightedProperty,Value=true};
        hilite.Setters.Add(new Setter(Control.ForegroundProperty,ColorKit.B((ColorKit.Matrix?"61FF87":"65ECDF"))));
        hilite.Setters.Add(new Setter(Control.BackgroundProperty,ColorKit.B((ColorKit.Matrix?"143921":"1B3342"))));style.Triggers.Add(hilite);
        var disabled=new Trigger{Property=UIElement.IsEnabledProperty,Value=false};
        disabled.Setters.Add(new Setter(Control.ForegroundProperty,ColorKit.B((ColorKit.Matrix?"748D7A":"788DA1"))));style.Triggers.Add(disabled);
        var tpl=new ControlTemplate(typeof(MenuItem));var border=new FrameworkElementFactory(typeof(Border));
        border.SetValue(Border.PaddingProperty,new Thickness(12,6,14,6));
        border.SetBinding(Border.BackgroundProperty,new System.Windows.Data.Binding("Background"){RelativeSource=System.Windows.Data.RelativeSource.TemplatedParent});
        var header=new FrameworkElementFactory(typeof(ContentPresenter));header.SetValue(ContentPresenter.ContentSourceProperty,"Header");
        border.AppendChild(header);tpl.VisualTree=border;style.Setters.Add(new Setter(Control.TemplateProperty,tpl));
        menu.ItemContainerStyle=style;return menu;
    }
    void Pick(){
        var menu=DarkMenu();menu.MaxHeight=375;menu.PlacementTarget=StudioAnchor("Scope");menu.Placement=System.Windows.Controls.Primitives.PlacementMode.Bottom;
        Action<string,string> item=(key,name)=>{
            var m=new MenuItem{Header=(key==scope?"✓   ":"     ")+name,IsChecked=key==scope};
            m.Click+=(s,e)=>{scope=key;page=0;paused=false;selected=-1;Apply();Refresh();};menu.Items.Add(m);
        };
        item("","全部会话");
        foreach(var h in all.AsEnumerable().Reverse().GroupBy(x=>x.Key).Select(g=>g.First())){
            item(h.Key,"#"+h.ShortId+"    "+h.Time.ToLocalTime().ToString("MM-dd  HH:mm:ss")+"    "+h.Label);
        }
        menu.IsOpen=true;
    }
    static TextBlock Label(string text,string color,double size,double width=Double.NaN){
        return new TextBlock{Text=text,FontFamily=new FontFamily("Segoe UI, Microsoft YaHei UI"),Foreground=ColorKit.B(color),Width=width,FontSize=size,VerticalAlignment=VerticalAlignment.Center,TextTrimming=TextTrimming.CharacterEllipsis};
    }
    static Grid Line(Hit h,bool longTime){
        Grid g=new Grid{Height=27};
        foreach(int v in new[]{longTime?119:81,15,0,88,72}){
            g.ColumnDefinitions.Add(new ColumnDefinition{Width=v==0?new GridLength(1,GridUnitType.Star):new GridLength(v)});
        }
        var key=longTime?h.Time.ToLocalTime().ToString("MM-dd HH:mm:ss"):h.Stamp;
        string result=h.Duration>=0?View.Format(h.Duration):h.Detail;
        var t=Label(key,(ColorKit.Matrix?"8FB59E":"8EA6BD"),12);t.FontFamily=new FontFamily("Consolas");
        Shape mark=new Ellipse();mark.Fill=ColorKit.B(ColorKit.Ink[h.Level]);mark.Width=mark.Height=5;mark.HorizontalAlignment=HorizontalAlignment.Left;
        var elements=new FrameworkElement[]{t,mark,Label(h.Label,(ColorKit.Matrix?"C7E1CE":"C0D1E2"),12),Label(result,ColorKit.Ink[h.Level],12),Label("#"+h.ShortId,(ColorKit.Matrix?"84AE91":"8BA2BC"),12)};
        for(int i=0;i<elements.Length;i++){Grid.SetColumn(elements[i],i);if(i>=3)elements[i].HorizontalAlignment=HorizontalAlignment.Right;g.Children.Add(elements[i]);}
        g.ToolTip=h.Time.ToLocalTime().ToString("MM-dd HH:mm:ss")+"   "+View.Names[h.Layer]+"   "+h.Label+"  "+h.Detail+"   #"+h.ShortId;
        return g;
    }
    Grid CompactLine(Hit hit,bool first,bool last,double height,double peak){
        Grid row=new Grid{Height=height,Background=Brushes.Transparent};
        foreach(int width in new[]{17,63,0,hit.Level>1?77:65,52})
            row.ColumnDefinitions.Add(new ColumnDefinition{Width=width==0?new GridLength(1,GridUnitType.Star):new GridLength(width)});
        string color=ColorKit.Ink[hit.Level];
        var rail=new Grid{Width=10,HorizontalAlignment=HorizontalAlignment.Left};
        rail.Children.Add(new Border{Background=ColorKit.B("28493E"),Width=1,Margin=new Thickness(0,first?13:0,0,last?13:0)});
        rail.Children.Add(new Ellipse{Width=first?8:7,Height=first?8:7,Fill=ColorKit.B(first?color:"061210"),Stroke=ColorKit.B(color),StrokeThickness=1.25});
        row.Children.Add(rail);
        var time=Label(hit.Stamp,first?"C1DCD2":"8AB0A7",12);time.FontFamily=new FontFamily("Consolas");
        var desc=hit.Kind=="data"?"模型输出":hit.Kind=="ok"?"握手成功":hit.Label=="WebSocket 建连失败"?"建连失败":hit.Label;
        if(hit.Kind=="data"&&hit.Duration>=0&&peak>0){
            int index=Array.IndexOf(chartEvents,hit);
            if(index>=0){
                var guide=new Grid{Width=34,Height=3,Margin=new Thickness(0,1,3,0),HorizontalAlignment=HorizontalAlignment.Right};
                guide.Children.Add(new Border{CornerRadius=new CornerRadius(2),Background=ColorKit.B("22463E")});
                guide.Children.Add(new Border{CornerRadius=new CornerRadius(2),Background=ColorKit.B(hit.Duration==peak?"B9E389":"57C5AC"),Width=Math.Max(1,34*hit.Duration/peak),HorizontalAlignment=HorizontalAlignment.Left});
                Grid.SetColumn(guide,2);row.Children.Add(guide);
                row.MouseEnter+=(s,e)=>{
                    if(!matrix||index>=chartEvents.Length||chartEvents[index]!=hit)return;
                    row.Background=ColorKit.B("101AF3BC");InspectChart(index,false);
                };
                row.MouseLeave+=(s,e)=>{
                    row.Background=Brushes.Transparent;
                    if(matrix&&plot.CursorIndex==index)InspectChart(-1,false);
                };
            }
        }
        var value=hit.Duration>=0?View.Format(hit.Duration):hit.Detail;
        var items=new[]{time,Label(desc,hit.Level>1?color:"C8E0D7",12),Label(value,hit.Level>1?color:"8BECC4",12),Label("#"+hit.ShortId,"789F94",11)};
        for(int i=0;i<items.Length;i++){
            Grid.SetColumn(items[i],i+1);
            if(i>1)items[i].TextAlignment=TextAlignment.Right;
            row.Children.Add(items[i]);
        }
        row.ToolTip=hit.Time.ToLocalTime().ToString("MM-dd HH:mm:ss")+"   "+View.Names[hit.Layer]+"   "+hit.Label+"  "+value+"   #"+hit.ShortId;
        return row;
    }
    void RenderRecent(){
        var host=Get<StackPanel>("Recent");host.Children.Clear();
        if(recent.Count==0)host.Children.Add(Label("等待新的连接事件",(ColorKit.Matrix?"98B9A1":"91A7BE"),12));
        else{
            double height=matrix&&host.ActualHeight<82?24:27;
            int count=Math.Min(recent.Count,(int)(host.ActualHeight/height));
            double peak=matrix&&plot.Values.Length>0?plot.Values.Max():0;
            for(int i=0;i<count;i++)host.Children.Add(matrix?CompactLine(recent[i],i==0,i==count-1,height,peak):Line(recent[i],false));
        }
    }
    void Replay(bool rebuild){
        if(rebuild)history=rows.Where(x=>filter?x.Level>1:VisibleEvent(x)).Reverse().ToList();
        var host=Get<StackPanel>("Events");host.Children.Clear();
        pageSize=Math.Max(1,(int)(host.ActualHeight/27));
        int pages=Math.Max(1,(int)Math.Ceiling((double)history.Count/pageSize));
        page=Math.Max(0,Math.Min(page,pages-1));
        foreach(var h in history.Skip(page*pageSize).Take(pageSize))host.Children.Add(Line(h,true));
        Txt("Count","24 小时内可读事件  ·  "+history.Count+" 条"+(paused?"   /   暂停滚动":""));
        Txt("Page",(page+1)+" / "+pages);Btn("Filter").Content=filter?"显示全部":"只看异常";
        Btn("Prev").IsEnabled=page>0;Btn("Next").IsEnabled=page+1<pages;
    }
    void Statistics(){
        var t=Get<StackPanel>("Table");t.Children.Clear();
        Txt("StatsTitle","近 24 小时可读日志   /   当前会话范围");
        Action<string,string> line=(a,b)=>{var row=new DockPanel{Height=Math.Max(18,Math.Min(28,Math.Floor(t.ActualHeight/5)))};row.Children.Add(Label(a,(ColorKit.Matrix?"A5C3AD":"A5B9CD"),12,177));row.Children.Add(Label(b,(ColorKit.Matrix?"DEF6E4":"D9EAF8"),13));t.Children.Add(row);};
        foreach(string k in new[]{"ok","data"}){
            var ar=rows.Where(x=>x.Kind==k&&x.Duration>=0).Select(x=>x.Duration).OrderBy(x=>x).ToArray();
            line(k=="ok"?"成功握手耗时":"请求至首个输出事件",ar.Length==0?"暂无配对样本":ar.Length+" 次      P50   "+View.Format(ar[(ar.Length-1)/2])+"      P95   "+View.Format(ar[(int)Math.Ceiling(.95*ar.Length)-1]));
        }
        line("WebSocket 明确结果","成功 "+rows.Count(x=>x.Kind=="ok")+" 次      失败 "+rows.Count(x=>x.Kind=="fail")+" 次");
        line("重试与回退","重试 "+rows.Count(x=>x.Kind=="retry")+" 次      转 HTTP "+rows.Count(x=>x.Kind=="fallback")+" 次");
        line("最近独立对照",probe.Total.HasValue?"入口至 TLS 合计 "+probe.Total+" ms      "+probe.Http:"没有完成的握手");
        string statsHelp="仅统计带会话标识的可读日志。缺失日志与未配对事件不计入耗时。P50 为中位值，P95 表示 95% 的样本不超过该值。输出间隔包含推理时间。";
        Txt("StatsNote",matrix?"P50 为中位数，95% 的样本不超过 P95。输出间隔包含推理时间。":statsHelp);
        if(matrix)Get<TextBlock>("StatsNote").ToolTip=statsHelp;
    }
    async void Copy(){
        var s=new StringBuilder("Codex Pulse   "+DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss")+Environment.NewLine+"网络 "+grade.Label+" · 稳定性 "+grade.Stability+" · "+view.Title+Environment.NewLine+grade.Basis+" · "+grade.StabilityInfo+Environment.NewLine+grade.Evidence);
        for(int i=0;i<8;i++)s.AppendLine().Append(View.Names[i]+"  "+view.Nodes[i].Value);
        if(doctor!=null)s.AppendLine().Append("官方对照 "+doctor.Result+" "+doctor.Hint);
        if(observationText!="")s.AppendLine().Append(observationText);
        foreach(var e in recent)s.AppendLine().Append(e.Stamp+"  "+e.Label+" "+e.Detail);
        try{Clipboard.SetText(s.ToString());Btn("Copy").Content="已复制";}catch{Btn("Copy").Content="剪贴板忙";}
        await Task.Delay(2000);Btn("Copy").Content="复制诊断";
    }
}
}
