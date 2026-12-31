using System;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Automation;
using System.Windows.Interop;
using Forms=System.Windows.Forms;

namespace Pulse {
public partial class PanelWindow {
    [Flags] enum Pages { Network=1,Weather=2,Calendar=4,Markets=8,Stocks=16,All=31 }
    static readonly Pages[] order={Pages.Network,Pages.Weather,Pages.Calendar,Pages.Markets,Pages.Stocks};
    static readonly string[] titles={"网络监控","天气与踢球","万年历","市场行情","我的持仓"};
    Pages visible=Pages.Network,saved=Pages.Network;
    bool fitAll=true;
    bool Has(Pages p){return (visible&p)!=0;}
    bool Multiple {get{return ((int)visible&((int)visible-1))!=0;}}
    string layoutFile;
    CalendarPage calendar;
    ScrollViewer board;
    Grid tiles;
    int tileColumns;
    Popup popup;
    void InitWorkspace(){
        layoutFile=System.IO.Path.Combine(System.IO.Path.GetDirectoryName(prefs),"layout.txt");
        int bits;
        try{
            if(File.Exists(layoutFile)&&int.TryParse(File.ReadAllText(layoutFile),out bits)&&bits>0&&bits<=63&&(bits&31)!=0){
                saved=(Pages)bits&Pages.All;fitAll=(bits&32)==0;
            }
        }catch{}
        visible=saved;
        var args=Environment.GetCommandLineArgs();
        if(args.Contains("--weather"))visible=Pages.Weather;
        if(args.Contains("--portfolio"))visible=Pages.Stocks;
        if(args.Contains("--markets"))visible=Pages.Markets;
        if(args.Contains("--calendar"))visible=Pages.Calendar;
        if(Multiple)Width=Math.Max(Width,Math.Min(1440,SystemParameters.WorkArea.Width-12));
        PreviewKeyDown+=(s,e)=>{
            if(e.IsRepeat||e.Handled)return;
            if(e.Key==Key.F7)FocusPage(Pages.Calendar);
            else if(e.Key==Key.F8)FocusPage(Pages.Stocks);
            else if(e.Key==Key.F9)FocusPage(Pages.Markets);
            else if(e.Key==Key.M&&Keyboard.Modifiers==ModifierKeys.Control){if(mini)ToggleMini();OpenOptions(true);}
            else return;
            e.Handled=true;
        };
    }
    void FocusPage(Pages page){
        ShowPages(visible==page?(saved!=page?saved:Pages.Network):page);
    }
    void ShowPages(Pages pages){
        if(mini)ToggleMini();
        visible=pages;
        if(Multiple&&WindowState==WindowState.Normal&&ActualWidth<1120&&IsLoaded){
            var area=Forms.Screen.FromHandle(new WindowInteropHelper(this).Handle).WorkingArea;
            var map=PresentationSource.FromVisual(this).CompositionTarget.TransformFromDevice;
            var left=map.Transform(new Point(area.Left,area.Top)).X;
            var right=map.Transform(new Point(area.Right,area.Top)).X;
            Width=Math.Max(Width,Math.Min(1440,right-left-12));
            Left=Math.Max(left,Math.Min(Left,right-Width));
        }
        ArrangePages();SyncCaption();Rate();if(machine!=null)Refresh();
    }
    FrameworkElement Page(Pages page){
        switch(page){
            case Pages.Network:return Get<Grid>("MainBody");
            case Pages.Weather:return weather??(weather=new WeatherPage());
            case Pages.Calendar:return calendar??(calendar=new CalendarPage(DateTime.Today));
            case Pages.Markets:return markets??(markets=new MarketsPage());
            case Pages.Stocks:return stocks??(stocks=new PortfolioPage());
            default:throw new ArgumentException();
        }
    }
    static void Detach(FrameworkElement element){
        if(element==null)return;
        var panel=element.Parent as Panel;
        if(panel!=null)panel.Children.Remove(element);
        var holder=element.Parent as Decorator;
        if(holder!=null)holder.Child=null;
    }
    void ArrangePages(){
        if(deck!=null)deck.ReleasePage();
        if(board!=null)Detach(board);
        board=null;tiles=null;
        foreach(var element in new FrameworkElement[]{Get<Grid>("MainBody"),markets,stocks,weather,calendar})Detach(element);
        if(deck!=null&&!Multiple){
            var content=Page(visible);
            if(visible==Pages.Markets)markets.ApplyTheme();
            deck.OpenPage(content);return;
        }
        if(Multiple){
            tiles=new Grid{VerticalAlignment=VerticalAlignment.Top};
            tileColumns=0;
            board=new ScrollViewer{Content=tiles,VerticalScrollBarVisibility=fitAll?ScrollBarVisibility.Disabled:ScrollBarVisibility.Auto,
                HorizontalScrollBarVisibility=ScrollBarVisibility.Disabled,CanContentScroll=false,Focusable=false};
            board.SizeChanged+=(s,e)=>SizeTiles();
            Grid.SetRow(board,1);root.Children.Add(board);
        }
        foreach(var page in order.Where(Has)){
            var content=Page(page);
            Grid.SetRow(content,1);content.Visibility=Visibility.Visible;
            if(page==Pages.Markets)markets.ApplyTheme();
            if(board==null)root.Children.Add(content);
            else{
                var holder=new Border{Child=content,Width=690,Height=606,Background=Glass.Wash(5),BorderBrush=Glass.Wash(49),
                    BorderThickness=new Thickness(1),CornerRadius=new CornerRadius(10),ClipToBounds=true};
                var scale=new Viewbox{Child=holder,Stretch=Stretch.Uniform,Margin=new Thickness(4)};
                tiles.Children.Add(scale);
            }
        }
        SizeTiles();
    }
    void SizeTiles(){
        if(board==null||board.ActualWidth<1||board.ActualHeight<1)return;
        int count=tiles.Children.Count;
        double w=board.ActualWidth,h=board.ActualHeight;
        int columns=Math.Min(count,Math.Max(1,(int)(w/560)));
        if(fitAll){
            // Choose the grid giving the largest common scale without cropping a panel.
            double best=0;
            for(int c=1;c<=count;c++){
                int r=(count+c-1)/c;
                double scale=Math.Min((w/c-8)/690,(h/r-8)/606);
                if(scale>best){best=scale;columns=c;}
            }
        }
        int rows=(count+columns-1)/columns;
        // Share the last row equally, including uneven selections such as 3 + 2.
        int last=count-(rows-1)*columns;
        if(tileColumns!=columns){
            tileColumns=columns;
            tiles.ColumnDefinitions.Clear();tiles.RowDefinitions.Clear();
            for(int i=0;i<columns*last;i++)tiles.ColumnDefinitions.Add(new ColumnDefinition());
            for(int i=0;i<rows;i++)tiles.RowDefinitions.Add(new RowDefinition{Height=GridLength.Auto});
            for(int i=0;i<count;i++){
                int span=i/columns==rows-1?columns:last;
                var box=tiles.Children[i];
                Grid.SetRow(box,i/columns);Grid.SetColumn(box,i%columns*span);Grid.SetColumnSpan(box,span);
            }
        }
        double available=Math.Floor(h/rows);
        double room=w-(!fitAll&&available<511?SystemParameters.VerticalScrollBarWidth:0);
        double height=Math.Max(fitAll?1:502,available-9);
        foreach(Viewbox box in tiles.Children){
            double width=room/(Grid.GetRow(box)==rows-1?last:columns)-8;
            double zoom=Math.Max(.01,Math.Min(1,Math.Min(width/690,height/606)));
            box.Height=height;
            var holder=(Border)box.Child;
            holder.Width=Math.Max(690,Math.Min(width/zoom,1550));
            holder.Height=Math.Max(606,Math.Min(height/zoom,900));
        }
    }
    void CaptionPages(){
        if(deck!=null){
            deck.Visibility=mini||Multiple?Visibility.Collapsed:Visibility.Visible;
            ShowElement("FrameTop",mini||Multiple);
        }
        ShowElement("Mini",mini);
        if(board!=null)board.Visibility=mini?Visibility.Collapsed:Visibility.Visible;
        else Page(visible).Visibility=mini?Visibility.Collapsed:Visibility.Visible;
        ShowElement("Motion",!mini&&Has(Pages.Network));
        var names=new[]{"WeatherSwitch","CalendarSwitch","MarketSwitch","StockSwitch","LayoutSwitch"};
        var labels=new[]{"天气","日历","市场","持仓","同屏"};
        for(int i=0;i<names.Length;i++){
            var b=Btn(names[i]);ShowElement(names[i],!mini);
            bool active=i==4?Multiple:Has(order[i+1]);
            b.Width=i==4?51:45;b.Margin=new Thickness(0,0,3,0);b.Padding=new Thickness(0);
            b.Content=labels[i];b.Background=active?Glass.Wash(48):Glass.Wash(12);
            b.Foreground=active?Glass.Accent:Glass.Text;
            b.BorderBrush=Glass.Wash((byte)(active?125:35));
            if(i<4)b.ToolTip=visible==order[i+1]?(saved!=visible&&saved!=Pages.Network?"返回已选布局":"返回网络监控"):titles[i+1]+(i==1?" · F7":i==2?" · F9":i==3?" · F8":"");
        }
        foreach(var key in new[]{"Pin","Shrink","Minimize","Quit","GlassSwitch","Zoom","Motion","Theme"})
            Btn(key).Width=mini?25:32;
        ShowElement("ThemeText",false);ShowElement("Zoom",!mini);ShowClock();
    }
    void ShowClock(){ShowElement("Clock",!mini&&ActualWidth>=732);}
    void SaveOption(string file,int value,string button){
        try{
            Directory.CreateDirectory(System.IO.Path.GetDirectoryName(file));
            File.WriteAllText(file,value.ToString(System.Globalization.CultureInfo.InvariantCulture));
        }catch{Btn(button).ToolTip="本次设置已生效，无法保存到本机";}
    }
    void OpenOptions(bool layout){
        if(popup!=null)popup.IsOpen=false;
        var anchor=StudioAnchor(layout?"LayoutSwitch":"GlassSwitch");
        var ui=GoldSkin.Load("Flyout.xaml");
        ui.Resources[typeof(Button)]=root.Resources[typeof(Button)];
        var fly=popup=new Popup{PlacementTarget=anchor,Placement=PlacementMode.Bottom,HorizontalOffset=-112,
            Child=ui,AllowsTransparency=true,StaysOpen=false,PopupAnimation=PopupAnimation.Fade};
        if(deck!=null&&!Multiple&&layout&&skin==Skin.Prism){fly.Placement=PlacementMode.Right;fly.HorizontalOffset=6;}
        ui.PreviewKeyDown+=(s,e)=>{if(e.Key==Key.Escape){fly.IsOpen=false;e.Handled=true;}};
        ((TextBlock)ui.FindName("Title")).Text=layout?"同屏显示":"背景不透明度";
        ((StackPanel)ui.FindName("Pages")).Visibility=layout?Visibility.Visible:Visibility.Collapsed;
        ((StackPanel)ui.FindName("Appearance")).Visibility=layout?Visibility.Collapsed:Visibility.Visible;
        var value=(TextBlock)ui.FindName("Value");
        if(layout){
            var choices=(StackPanel)ui.FindName("Choices");var apply=(Button)ui.FindName("Apply");
            Pages picked=Multiple?visible:saved!=Pages.Network?saved:visible;
            bool fit=fitAll;
            var overview=(Button)ui.FindName("FitAll");var scroll=(Button)ui.FindName("Readable");
            Action refresh=()=>{
                int count=0;
                for(int i=0;i<choices.Children.Count;i++){
                    var b=(Button)choices.Children[i];bool on=(picked&order[i])!=0;
                    if(on)count++;
                    b.Foreground=on?Glass.Accent:Glass.Muted;b.Background=Glass.Wash((byte)(on?28:7));
                    b.BorderBrush=Glass.Wash((byte)(on?80:16));b.Content=(on?"✓    ":"○    ")+titles[i];
                    AutomationProperties.SetName(b,titles[i]+(on?"，已选择":"，未选择"));
                }
                apply.IsEnabled=count>0;value.Text="已选 "+count+" 项";
                foreach(var b in new[]{overview,scroll}){
                    bool on=(b==overview)==fit;
                    b.IsEnabled=count>1;b.Foreground=on?Glass.Accent:Glass.Muted;
                    b.Background=Glass.Wash((byte)(on?35:7));b.BorderBrush=Glass.Wash((byte)(on?90:15));
                }
            };
            overview.Click+=(s,e)=>{fit=true;refresh();};
            scroll.Click+=(s,e)=>{fit=false;refresh();};
            foreach(var p in order){
                var b=new Button{Height=36,Margin=new Thickness(0,2,0,2)};
                b.Click+=(s,e)=>{picked^=p;refresh();};choices.Children.Add(b);
            }
            refresh();
            Action<Pages> accept=pages=>{
                if(pages==0)return;
                fly.IsOpen=false;saved=pages;fitAll=fit;
                SaveOption(layoutFile,(int)saved|(fit?0:32),"LayoutSwitch");ShowPages(saved);
            };
            apply.Click+=(s,e)=>accept(picked);
            ((Button)ui.FindName("Single")).Click+=(s,e)=>accept(Pages.Network);
            fly.Opened+=(s,e)=>choices.Children[0].Focus();
        }else{
            var file=System.IO.Path.Combine(Paths.Data,skin==Skin.Koi?"koi-opacity.txt":"opacity.txt");
            var slider=(Slider)ui.FindName("OpacitySlider");slider.Value=opacityPercent;
            var mode=(TextBlock)ui.FindName("Mode");
            Action update=()=>{
                value.Text=opacityPercent+"%";
                mode.Text=skin==Skin.Koi?"清溪锦鲤  ·  调低可看清水面和游鱼":
                    glassActive?"磨砂玻璃  ·  文字和图标保持清晰":opacityPercent==100?"纯色背景":"系统未启用透明效果，当前使用实色背景";
            };
            update();int initial=opacityPercent;
            slider.ValueChanged+=(s,e)=>{
                int before=opacityPercent;opacityPercent=(int)Math.Round(slider.Value);
                if(before==100||opacityPercent==100)ApplyGlass();else Tint();
                update();
            };
            ((Button)ui.FindName("Reset")).Click+=(s,e)=>slider.Value=80;
            fly.Opened+=(s,e)=>slider.Focus();
            fly.Closed+=(s,e)=>{
                int final=(int)Math.Round(slider.Value);
                if(initial!=final)SaveOption(file,final,"GlassSwitch");
            };
        }
        fly.IsOpen=true;
    }
}
}
