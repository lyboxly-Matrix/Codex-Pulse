using System;
using System.Linq;
using System.Collections.Generic;
using System.Reflection;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Markup;
using System.Windows.Media;
using System.Windows.Media.Effects;
using System.Windows.Shell;
using System.Windows.Shapes;

namespace Pulse {
public partial class PanelWindow {
    // The full-size workspace and the compact network panel use the same
    // journal, probes, selection, commands and theme preference.
    sealed partial class StudioDeck:Grid {
        readonly PanelWindow w;
        readonly bool dark;
        readonly List<Button> navigation=new List<Button>();
        readonly List<TextBlock> navLabels=new List<TextBlock>();
        readonly string[] sections={"网络监控","天气与踢球","万年历","市场行情","我的持仓","同屏显示"};
        readonly string[] sectionIcons={"activity","cloud","calendar","chart-line","wallet","layout-grid"};
        readonly Dictionary<string,Button> controls=new Dictionary<string,Button>();
        public Dictionary<string,Button> Controls{get{return controls;}}
        public bool Overview;
        Grid body,stage,right;
        Border content;
        TextBlock word,title,clockLine,autoMode;
        Button autoBtn;
        Grid navCard;
        Border liveLight;
        bool compact;
        int navIndex=-1;
        readonly Style actionStyle;
        readonly string muted;
        static Brush Ink(string code){return ColorKit.Raw(code);}
        static LinearGradientBrush Shimmer(string colors,double angle=90){
            var a=colors.Split(' ');
            var b=new LinearGradientBrush(ColorKit.Raw(a[0]).Color,ColorKit.Raw(a[a.Length-1]).Color,angle);
            for(int i=1;i<a.Length-1;i++)b.GradientStops.Add(new GradientStop(ColorKit.Raw(a[i]).Color,(double)i/(a.Length-1)));
            b.Freeze();return b;
        }
        static Grid Tracks(double[] columns,params double[] rows){
            var g=new Grid();
            Func<double,GridLength> size=n=>n>0?new GridLength(n):new GridLength(n==0?1:-n,GridUnitType.Star);
            if(columns!=null)foreach(double x in columns)g.ColumnDefinitions.Add(new ColumnDefinition{Width=size(x)});
            foreach(double x in rows)g.RowDefinitions.Add(new RowDefinition{Height=size(x)});
            return g;
        }
        static T Add<T>(Panel p,T child,int row=0,int column=0) where T:FrameworkElement {
            Grid.SetColumn(child,column);Grid.SetRow(child,row);p.Children.Add(child);return child;
        }
        static StackPanel Line(){return new StackPanel{Orientation=Orientation.Horizontal,VerticalAlignment=VerticalAlignment.Center};}
        static TextBlock Text(string s,double size,string color="FFFFFF",bool bold=false){
            return new TextBlock{Text=s,Foreground=Ink(color),FontSize=size,VerticalAlignment=VerticalAlignment.Center,
                FontFamily=new FontFamily("Segoe UI Variable Text, Segoe UI, Microsoft YaHei UI"),
                TextTrimming=TextTrimming.CharacterEllipsis,TextWrapping=TextWrapping.NoWrap,
                FontWeight=bold?FontWeights.SemiBold:FontWeights.Normal};
        }
        static void Write(TextBlock label,string s){if(label.Text!=s)label.Text=s;}
        static Viewbox Icon(string name,double size,string color="FFFFFF",double stroke=1.65){
            var path=new System.Windows.Shapes.Path{Data=StudioSkin.Symbol(name),Width=24,Height=24,Stroke=Ink(color),
                StrokeThickness=stroke,StrokeLineJoin=PenLineJoin.Round,StrokeStartLineCap=PenLineCap.Round,StrokeEndLineCap=PenLineCap.Round};
            return new Viewbox{Width=size,Height=size,Child=path,VerticalAlignment=VerticalAlignment.Center,HorizontalAlignment=HorizontalAlignment.Center};
        }
        static Border Dot(string color,double size){
            return new Border{Width=size,Height=size,CornerRadius=new CornerRadius(size),Background=Ink(color),VerticalAlignment=VerticalAlignment.Center};
        }
        static Brush Edge(){return Shimmer("EBFFF5FF 70FFFFFF 43D5EEFF 99F8EAFF",58);}
        static Brush Neon(){return Shimmer("4DBAFF 8095FF FFADF0 FFB499",15);}
        static void Shadow(Border surface,bool night){
            var shade=new DropShadowEffect{Color=ColorKit.Raw(night?"030822":"111040").Color,Opacity=night?.49:.31,
                Direction=270,ShadowDepth=night?6:5,BlurRadius=night?20:17,RenderingBias=RenderingBias.Performance};
            shade.Freeze();surface.Effect=shade;
        }
        Grid Sheet(double radius=16,bool highlight=false){
            var grid=new Grid();
            var b=Add(grid,new Border{CornerRadius=new CornerRadius(radius),BorderThickness=new Thickness(dark?(highlight?1.45:.65):1),
                IsHitTestVisible=false});
            b.Background=dark?Shimmer(highlight?"F5314C91 EF253977 E71D305F":"E220346E EF182956 F2162656",84):
                Shimmer("46E8DEFF 243A3375 1F424987 33CCE4FF",62);
            b.BorderBrush=dark?(highlight?(Brush)Neon():Shimmer("32D9DBFF 066D77BF 131C2768",72)):Edge();
            // This border paints only the surface. Keep controls and chart labels opaque.
            if(StudioSkin.Koi)b.Opacity=.38;
            Shadow(b,dark);
            if(dark&&highlight){
                Add(grid,new Border{BorderThickness=new Thickness(4),CornerRadius=new CornerRadius(radius+3),
                    Margin=new Thickness(-4),BorderBrush=Shimmer("384CB3FF 28497AFF 29EA81F9",20),IsHitTestVisible=false});
            }
            return grid;
        }
        Button Action(string id,string name,object contents,Action click,double radius=10){
            var b=new Button{Content=contents,Style=actionStyle,Tag=new CornerRadius(radius),ToolTip=name,FocusVisualStyle=null};
            AutomationProperties.SetName(b,name);AutomationProperties.SetAutomationId(b,"Studio"+id);
            WindowChrome.SetIsHitTestVisibleInChrome(b,true);
            if(click!=null)b.Click+=(s,e)=>click();
            controls[id]=b;return b;
        }
        Button Capsule(string id,string name,string symbol,Action click,bool main=false){
            var line=Line();
            Add(line,Icon(symbol,17,"FFFFFF",1.8));
            var label=Add(line,Text(name,13,"FFFFFF",main));label.Margin=new Thickness(7,0,0,0);
            var b=Action(id,name,line,click,dark?21:11);
            b.Padding=new Thickness(main?15:13,0,main?15:13,0);b.Height=38;
            b.BorderBrush=main?(dark?(Brush)Neon():Edge()):Ink("54FFFFFF");
            b.BorderThickness=new Thickness(main&&dark?1.5:1);
            b.Background=main?Shimmer(dark?"98546DEA 505A71BB 7D854590":"756CC8FF 689882FF 72CF8BFD",16):
                Shimmer("23FCFCFF 153C558B",70);
            return b;
        }
        void ProxyClick(string name){
            var b=w.Btn(name);
            if(b.IsEnabled)b.RaiseEvent(new RoutedEventArgs(Button.ClickEvent,b));
        }
        void Open(int index,int node=-1){
            if(index==7){w.OpenOptions(true);return;}
            if(index<=2||index>=8){
                if(!w.StudioNetwork)w.ShowPages(Pages.Network);
                if(index==1)w.selected=node;
                w.ShowTab(index==0||index==2?3:index==8?1:index==9?2:0);
            }else w.ShowPages(order[index-2]);
        }
        void Navigation(Panel host,bool horizontal){
            string[] shortNames={"网络监控","天气","日历","市场","持仓","同屏"};
            for(int k=0;k<sections.Length;k++){
                // Keep existing automation IDs for the remaining destinations.
                int index=k==0?0:k+2;
                var line=Line();
                var icon=Add(line,Icon(sectionIcons[k],horizontal?16:20));
                var label=Add(line,Text(horizontal?shortNames[k]:sections[k],horizontal?12.5:14));
                navLabels.Add(label);
                label.Margin=new Thickness(horizontal?6:14,0,0,0);
                var b=Action(index==7?"LayoutSwitch":"Nav"+index,sections[k],line,()=>Open(index),horizontal?13:12);
                navigation.Add(b);
                if(horizontal){
                    b.Height=34;b.Padding=new Thickness(10,0,10,0);b.Margin=new Thickness(1,0,1,0);
                    icon.Visibility=Visibility.Collapsed;
                }else{
                    if(index==7)Add(host,new Border{Background=Ink("3CFFFFFF"),Height=1,Margin=new Thickness(13,10,13,10)});
                    b.Margin=new Thickness(0,2,0,2);b.Height=44;b.Padding=new Thickness(16,0,0,0);
                    b.HorizontalContentAlignment=HorizontalAlignment.Left;
                }
                Add(host,b);
            }
        }
        void SetNavigation(){
            if(w.Multiple)return;
            int active=Array.IndexOf(order,w.visible);
            if(active==navIndex)return;
            navIndex=active;
            if(title!=null)Write(title,sections[active]);
            for(int i=0;i<navigation.Count;i++){
                bool hot=i==active;
                var b=navigation[i];
                b.Background=hot?(Brush)Shimmer(dark?"504B83F8 294767DA":"68FFFFFF 39FCF0FF",36):Brushes.Transparent;
                b.BorderBrush=hot?Ink(dark?"617998FF":"64FFFFFF"):Brushes.Transparent;
                b.Opacity=hot?1:.87;
                navLabels[i].FontWeight=hot?FontWeights.SemiBold:FontWeights.Normal;
                if(!dark&&hot)navLabels[i].Foreground=Ink("FFFFFF");
            }
        }
        FrameworkElement Brand(bool tiny){
            var line=Line();
            var image=Add(line,new Image{Source=StudioSkin.Texture("prism-logo.png"),Height=tiny?31:38,Width=tiny?29:35,
                Stretch=Stretch.Uniform,VerticalAlignment=VerticalAlignment.Center});
            RenderOptions.SetBitmapScalingMode(image,BitmapScalingMode.HighQuality);
            word=Add(line,Text("Codex Pulse",tiny?17:18,"FFFFFF",true));word.Margin=new Thickness(10,0,0,0);
            return line;
        }
        void ControlsBar(Panel strip){
            var keys=new[]{"Theme","GlassSwitch","Pin","Shrink","Minimize","Zoom","Quit"};
            var names=new[]{"切换主题","背景不透明度","窗口置顶","迷你窗口","最小化到托盘","最大化或还原","关闭"};
            var symbols=new[]{"palette","layers-intersect","pin","minimize","minus","square","x"};
            for(int i=0;i<keys.Length;i++){
                var key=keys[i];
                var b=Action(key,names[i],Icon(symbols[i],i>=4?16:18),()=>ProxyClick(key),dark?18:10);
                b.Margin=new Thickness(i==4?10:4,0,0,0);b.Width=b.Height=32;
                b.Background=Ink(i<4?(dark?"197C9CFF":"1FFFFFFF"):"00000000");
                if(!dark&&i<4)b.BorderBrush=Ink("48FFFFFF");
                Add(strip,b);
            }
        }
        void Sidebar(Panel owner){
            navCard=Add(owner,Sheet(19));
            var nav=Add(navCard,Tracks(null,90,0,84));
            Add(nav,Brand(false)).HorizontalAlignment=HorizontalAlignment.Center;
            var links=Add(nav,new StackPanel{Margin=new Thickness(13,3,13,0)},1);
            Navigation(links,false);
            var status=Line();liveLight=Add(status,Dot("7AFFD5",8));
            var copy=Add(status,new StackPanel{Margin=new Thickness(11,0,0,0),VerticalAlignment=VerticalAlignment.Center});
            autoMode=Add(copy,Text("",13,"FFFFFF",true));
            Add(copy,Text("探测模式",11,"D3DDDEFF")).Margin=new Thickness(0,3,0,0);
            autoBtn=Add(nav,Action("Auto","切换自动或被动监测",status,()=>ProxyClick("Auto"),13),2);
            autoBtn.Background=Shimmer("29BBBAFF 10D7ECFF",72);autoBtn.BorderBrush=Ink("30FFFFFF");
            autoBtn.Margin=new Thickness(13,5,13,15);
        }
        void Header(Panel parent){
            var line=Add(parent,new DockPanel{VerticalAlignment=VerticalAlignment.Center});
            var actions=Add(line,Line());DockPanel.SetDock(actions,Dock.Right);
            ControlsBar(actions);
            if(dark){
                Add(line,Brand(true)).Margin=new Thickness(2,0,25,0);
                var menu=Add(line,Line());Navigation(menu,true);
                clockLine=Add(line,Text("",12,muted));clockLine.HorizontalAlignment=HorizontalAlignment.Right;
                clockLine.Margin=new Thickness(4,0,12,0);
            }else{
                var hero=Add(line,new StackPanel{VerticalAlignment=VerticalAlignment.Center,Margin=new Thickness(2,0,2,0)});
                title=Add(hero,Text(sections[0],23,"FFFFFF",true));
                clockLine=Add(hero,Text("",12.5,"F3F1FBFF"));clockLine.Margin=new Thickness(0,5,0,0);
            }
        }
        public StudioDeck(PanelWindow owner){
            w=owner;dark=StudioSkin.Dark;muted=dark?"C0CDEF":"E7E9FF";
            using(var s=Assembly.GetExecutingAssembly().GetManifestResourceStream("Studio.xaml"))
                actionStyle=(Style)((ResourceDictionary)XamlReader.Load(s))["StudioAction"];
            TextOptions.SetTextFormattingMode(this,TextFormattingMode.Ideal);
            TextOptions.SetTextRenderingMode(this,TextRenderingMode.Grayscale);
            Add(this,new Border{Background=Shimmer(dark?"443A3377 1414204A 11351A5E":"171D1958 1E231E58 38181943",27),IsHitTestVisible=false});
            if(dark){
                Add(this,new Border{BorderBrush=Shimmer("CAA5B0EA 285976D5 0A6AA7DC 245FB6FA",85),
                    BorderThickness=new Thickness(1.25,2.5,1.25,1),CornerRadius=new CornerRadius(10),IsHitTestVisible=false});
                Add(this,new Border{Height=78,VerticalAlignment=VerticalAlignment.Top,
                    Background=Shimmer("85FFFFFF 34473289 0018193A",90),IsHitTestVisible=false});
            }
            body=Add(this,Tracks(dark?new double[]{0}:new double[]{191,23,0}));
            body.Margin=dark?new Thickness(23,4,23,21):new Thickness(21,19,24,21);
            if(!dark)Sidebar(body);
            right=Add(body,Tracks(null,dark?65:82,0),0,dark?0:2);
            var header=Add(right,new Grid{Margin=new Thickness(0,0,0,dark?0:11)});
            Header(header);
            stage=Add(right,new Grid(),1);
            content=new Border{Background=Ink(StudioSkin.Koi?"45102338":dark?"C6122052":"61232859"),CornerRadius=new CornerRadius(18),BorderThickness=new Thickness(1),
                BorderBrush=Ink(dark?"54556FAE":"64FFFFFF"),Padding=new Thickness(2)};
            stage.SizeChanged+=(s,e)=>FitContent();
            content.SizeChanged+=(s,e)=>content.Clip=new RectangleGeometry(new Rect(e.NewSize),17,17);
            BuildDashboard();
            BuildAnalysis();
            KeyDown+=(s,e)=>{
                if(e.Key==System.Windows.Input.Key.Escape&&w.StudioNetwork&&(Overview||w.tab!=3)&&w.popup==null){
                    Open(0);w.Btn("TrendTab").Focus();e.Handled=true;
                }
            };
            SizeChanged+=(s,e)=>Fit();
        }
        void Fit(){
            if(ActualWidth<100||ActualHeight<100)return;
            compact=ActualWidth<1070;
            if(!dark){
                body.ColumnDefinitions[0].Width=new GridLength(compact?72:191);
                body.ColumnDefinitions[1].Width=new GridLength(compact?15:23);
                word.Visibility=compact?Visibility.Collapsed:Visibility.Visible;
                foreach(var l in navLabels)l.Visibility=compact?Visibility.Collapsed:Visibility.Visible;
                foreach(var b in navigation){
                    b.Height=ActualHeight<690?39:44;
                    b.HorizontalContentAlignment=compact?HorizontalAlignment.Center:HorizontalAlignment.Left;
                    b.Padding=compact?new Thickness(0):new Thickness(16,0,0,0);
                }
                ((StackPanel)autoMode.Parent).Visibility=compact?Visibility.Collapsed:Visibility.Visible;
            }else{
                clockLine.Visibility=ActualWidth<1070?Visibility.Collapsed:Visibility.Visible;
                foreach(var b in navigation)b.Padding=new Thickness(ActualWidth<1000?8:11,0,ActualWidth<1000?8:11,0);
            }
            FitPanels();
            FitContent();
        }
        void FitContent(){
            bool dense=content.Child!=null&&ActualHeight<715;
            right.RowDefinitions[0].Height=new GridLength(dense?55:dark?65:82);
            if(!dark){
                clockLine.Visibility=dense?Visibility.Collapsed:Visibility.Visible;
                title.FontSize=dense?18:23;
            }
            if(content.Child==null||stage.ActualHeight<1)return;
            // Preserve the minimum working height of the detailed views, including
            // the seven forecast rows. Keep text at native size when space permits.
            double zoom=Math.Min(1,stage.ActualHeight/612);
            content.LayoutTransform=zoom==1?Transform.Identity:new ScaleTransform(zoom,zoom);
        }
        public void ReleasePage(){ShowAnalysis(false);MountTabs(false);content.Child=null;stage.Children.Clear();}
        public void OpenPage(FrameworkElement page){
            if(w.visible==Pages.Network){
                stage.Children.Add(dashboard);
                MountTabs(true);
                ShowAnalysis(!Overview);
            }
            else{
                page.Visibility=Visibility.Visible;content.Child=page;stage.Children.Add(content);
            }
            FitContent();SetNavigation();
        }
        public void SyncFrame(){
            controls["Pin"].Background=Ink(w.Topmost?"5CAAABFF":dark?"197C9CFF":"1FFFFFFF");
            controls["Theme"].ToolTip="切换主题 · "+Themes.Title(w.skin)+"  /  清溪锦鲤 (Ctrl+K)";
            controls["Zoom"].Content=Icon(w.WindowState==WindowState.Maximized?"copy":"square",16);
            SetNavigation();
        }
    }
}
}
