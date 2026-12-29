using System;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;

namespace Pulse {
public partial class PanelWindow {
    sealed partial class StudioDeck {
        Grid dashboard,lower;
        Grid analysis,analysisHost,analysisNodes,tabHost;
        readonly Grid[] nodeHosts=new Grid[8];
        readonly int[] nodeColumns=new int[8];
        StackPanel commands;
        DockPanel commandHome,analysisHeader;
        TextBlock analysisStatus;
        readonly TextBlock[] values=new TextBlock[4],hints=new TextBlock[4],counts=new TextBlock[4];
        readonly TextBlock[] nodeValues=new TextBlock[8],groupStatus=new TextBlock[3];
        readonly Border[] nodeDots=new Border[8],bars=new Border[3];
        readonly Button[] cards=new Button[4],nodes=new Button[8];
        readonly Grid[] badges=new Grid[4];
        readonly TextBlock[] names=new TextBlock[4];
        readonly int[] breaks={0,3,6,8};
        readonly string[] statusColors={"8FFBD7","FFDE89","FF9BB4","C2D3F5"};
        readonly string[] badgeColors={"D38DF8 9D4FDA","97C7FF 6868FF","75E7E9 169BC4","FFC4EC 9D6DDE"};
        readonly string[] labels={"网络质量","会话稳定性","首个输出","24 小时重连"};
        readonly string[] icons={"wifi","shield-check","activity","history"};
        sealed class ChartPanel {
            public PrismCurve Curve;
            public TextBlock Name,Value,Detail;
        }
        ChartPanel primary,secondary;
        Hit[] plotted;
        StackPanel events;
        PrismRing ring;
        TextBlock progress;
        bool handshake;
        Button optimize,test;
        Grid Badge(string symbol,int index,double size,bool round){
            var host=new Grid{Width=size,Height=size,VerticalAlignment=VerticalAlignment.Center};
            Add(host,new Border{Background=dark&&!round?Shimmer("CC11204F B5162861",43):Shimmer(badgeColors[index],65),
                CornerRadius=new CornerRadius(round?size/2:10),BorderThickness=new Thickness(1),
                BorderBrush=dark&&!round?Ink("222F4C8F"):Edge(),Opacity=dark&&!round?1:.83});
            Add(host,Icon(symbol,size*.55,dark&&!round?new[]{"7DBFFF","FFB39D","78EBEB","EFA2F9"}[index]:"FFFFFF",1.95));
            return host;
        }
        void MetricCard(Grid panel,int index,int col,bool lead=false){
            int i=index;
            var shell=dark&&!lead?new Grid():Sheet(dark?22:16);
            Add(panel,shell,0,col);
            string name=lead?"Codex 会话":labels[i];
            var data=Tracks(new double[]{0},0);
            var b=cards[i]=Add(shell,Action("Metric"+i,name,data,()=>{
                if(i==3)w.period=24;
                Open(i==0?1:i==1?8:i==2&&!lead?9:i==3?2:1);
            },dark?15:16));
            b.HorizontalContentAlignment=HorizontalAlignment.Stretch;b.VerticalContentAlignment=VerticalAlignment.Stretch;
            if(dark&&!lead){b.Background=Shimmer("BB364986 B92B3F77",69);b.BorderBrush=Ink("0FFFFFFF");}
            var item=Add(data,new DockPanel{VerticalAlignment=VerticalAlignment.Center});
            badges[i]=Add(item,Badge(lead?"terminal-2":icons[i],i,lead?55:dark?40:46,lead||!dark));
            var stack=Add(item,new StackPanel{VerticalAlignment=VerticalAlignment.Center});
            var caption=Add(stack,Line());
            names[i]=Add(caption,Text(name,dark?12.5:14,dark?muted:"F6F7FF"));
            Add(caption,Icon("chevron-right",12,muted)).Margin=new Thickness(4,0,0,0);
            values[i]=Add(stack,Text("—",dark?19:24,"FFFFFF",true));
            values[i].Margin=new Thickness(0,dark?2:3,0,0);
            hints[i]=Add(stack,Text("",dark?11.5:12,"ECF3FF"));hints[i].Margin=new Thickness(0,5,0,0);
            if(dark&&!lead)hints[i].Visibility=Visibility.Collapsed;
        }
        Button Optimize(){
            var b=Capsule("Optimize","一键优化","bolt",()=>ProxyClick("Optimize"),true);
            b.ContextMenu=w.Btn("Optimize").ContextMenu;
            if(dark){
                b.Height=54;
                b.Background=Shimmer("AA7F96FA 624870CA 582A3B8E 68513181",76);
                b.BorderThickness=new Thickness(1.7);b.Tag=new CornerRadius(28);
            }
            return optimize=b;
        }
        void Metrics(){
            if(!dark){
                var list=Add(dashboard,Tracks(new double[]{0,16,0,16,0,16,0}));
                for(int i=0;i<4;i++)MetricCard(list,i,2*i);
                return;
            }
            var strip=Add(dashboard,Tracks(new double[]{-1,16,-3.55}));
            MetricCard(strip,2,0,true);
            var bar=Add(strip,Sheet(22),0,2);
            var inside=Add(bar,Tracks(new double[]{0,12,0,12,0,15,-.8}));
            inside.Margin=new Thickness(15,14,17,14);
            MetricCard(inside,0,0);MetricCard(inside,1,2);MetricCard(inside,3,4);
            var glow=Add(inside,new Border{BorderBrush=Shimmer("704298F5 367564D9 375084B4",22),
                CornerRadius=new CornerRadius(33),BorderThickness=new Thickness(4),Height=62},0,6);
            Shadow(glow,true);
            Add(inside,Optimize(),0,6).Margin=new Thickness(4,0,4,0);
        }
        ChartPanel Chart(Grid target,int row,int style){
            var tile=Add(target,Sheet(dark?22:16,style==1),row);
            var g=Add(tile,Tracks(null,dark?56:74,0));
            g.Margin=dark?new Thickness(19,9,19,12):new Thickness(21,14,21,18);
            var head=Add(g,new DockPanel());
            var tail=Add(head,new StackPanel{VerticalAlignment=VerticalAlignment.Center,HorizontalAlignment=HorizontalAlignment.Right});
            DockPanel.SetDock(tail,Dock.Right);
            if(!dark){
                var switcher=Capsule("ChartSwitch","切换指标","switch-horizontal",()=>{
                    handshake=!handshake;plotted=null;UpdateCharts();
                });
                switcher.Height=31;switcher.ToolTip="切换首个输出间隔与 WebSocket 握手耗时";
                Add(tail,switcher).HorizontalAlignment=HorizontalAlignment.Right;
            }
            var c=new ChartPanel();
            c.Detail=Add(tail,Text("",11.5,muted));c.Detail.Margin=new Thickness(0,4,0,0);
            var stack=Add(head,new StackPanel{VerticalAlignment=VerticalAlignment.Center});
            c.Name=Add(stack,Text("",dark?14:16,"FFFFFF",true));
            c.Value=Add(stack,Text("—",dark?21:29,dark?"C8DCFF":"FFFFFF",!dark));
            c.Value.Margin=new Thickness(0,dark?1:4,0,0);
            c.Curve=Add(g,new PrismCurve{StyleIndex=style},1);
            return c;
        }
        void Plot(ChartPanel chart,Hit[] hits,bool socket){
            Write(chart.Name,socket?"WebSocket 握手":"首个输出间隔");
            chart.Name.ToolTip=socket?"实际会话配对的握手耗时":"从请求到首个输出，含服务端处理时间，不计入网络评分";
            Write(chart.Value,hits.Length==0?"—":View.Format(hits.Last().Duration));
            string detail="等待配对样本";
            if(hits.Length>0){
                var sorted=hits.Select(h=>h.Duration).OrderBy(x=>x).ToArray();
                detail="最近 "+hits.Length+" 次   ·   P95  "+View.Format(sorted[(int)Math.Ceiling(hits.Length*.95)-1]);
            }
            Write(chart.Detail,detail);chart.Curve.Set(hits);
        }
        void UpdateCharts(){
            if(plotted==w.chartEvents)return;
            plotted=w.chartEvents;
            if(!handshake)Plot(primary,plotted,false);
            if(dark||handshake){
                var tail=new System.Collections.Generic.List<Hit>(32);
                for(int i=w.rows.Count-1;i>=0&&tail.Count<32;i--){
                    Hit h=w.rows[i];if(h.Kind=="ok"&&h.Duration>=0)tail.Add(h);
                }
                tail.Reverse();Plot(dark?secondary:primary,tail.ToArray(),true);
            }
            if(!dark)Recent();
        }
        void Recent(){
            events.Children.Clear();
            foreach(var hit in w.recent.Take(3)){
                var line=Tracks(new double[]{40,0,74});
                var item=Add(events,Action("Event"+events.Children.Count,hit.Label,line,()=>Open(8),9));
                item.HorizontalContentAlignment=HorizontalAlignment.Stretch;item.Height=50;
                Add(line,Badge(hit.Level>=2?"alert-triangle":hit.Kind=="ok"?"link":"activity",hit.Level>=2?3:hit.Kind=="ok"?1:2,32,true));
                var labels=Add(line,new StackPanel{VerticalAlignment=VerticalAlignment.Center},0,1);
                Add(labels,Text(hit.Label,13,"FFFFFF",true));
                Add(labels,Text("#"+hit.ShortId,11,muted)).Margin=new Thickness(0,2,0,0);
                var right=Add(line,Text(hit.Stamp,12,muted),0,2);right.HorizontalAlignment=HorizontalAlignment.Right;
                item.ToolTip=hit.Label+"  "+hit.Detail;
            }
            if(events.Children.Count==0)Add(events,Text(w.error==""?"等待新的连接事件":w.error,13,muted)).Margin=new Thickness(0,16,0,0);
            FitEvents();
        }
        void FitEvents(){
            if(events==null)return;
            // A StackPanel can desire more space than the row actually offers.
            var pane=(Grid)events.Parent;
            double h=pane.RowDefinitions[1].ActualHeight-events.Margin.Top-events.Margin.Bottom;
            if(h<1)return;
            int limit=h<84?1:h<130?2:3;
            foreach(var item in events.Children.OfType<Button>()){
                item.Height=Math.Min(59,Math.Floor(h/limit));
                item.Visibility=events.Children.IndexOf(item)<limit?Visibility.Visible:Visibility.Collapsed;
            }
        }
        void SidePanels(Grid right){
            var top=Add(right,Sheet());
            var inside=Add(top,Tracks(null,28,0));inside.Margin=new Thickness(19,15,19,14);
            Add(inside,Text("链路状态",16,"FFFFFF",true));
            var body=Add(inside,Tracks(new double[]{-1.12,14,-1}),1);body.Margin=new Thickness(0,8,0,3);
            ring=Add(body,new PrismRing());
            var key=Add(body,Tracks(new double[]{19,0,27},0,0,0,0),0,2);key.MaxHeight=150;
            for(int i=0;i<4;i++){
                Add(key,Dot(i==0?"A8CEFF":statusColors[i],10),i).HorizontalAlignment=HorizontalAlignment.Left;
                Add(key,Text(new[]{"正常","注意","异常","未确认"}[i],13),i,1);
                counts[i]=Add(key,Text("0",14,"FFFFFF",true),i,2);
                counts[i].HorizontalAlignment=HorizontalAlignment.Right;
            }
            var bottom=Add(right,Sheet(),2);
            var pane=Add(bottom,Tracks(null,34,0));
            pane.Margin=new Thickness(19,11,19,12);
            Add(pane,Text("最近事件",16,"FFFFFF",true));
            var all=Add(pane,Action("All","查看全部事件",Text("全部  ›",13),()=>Open(8)));
            all.HorizontalAlignment=HorizontalAlignment.Right;all.Padding=new Thickness(9,4,4,4);
            events=Add(pane,new StackPanel{Margin=new Thickness(0,6,0,0)},1);
            pane.SizeChanged+=(s,e)=>FitEvents();
        }
        Button Test(){
            test=Capsule("Test","深度检测","radar",()=>ProxyClick("Test"));
            if(dark)test.Height=30;
            return test;
        }
        void Node(Grid group,int i,int column){
            nodeHosts[i]=group;nodeColumns[i]=column;
            var stack=new StackPanel{VerticalAlignment=VerticalAlignment.Center};
            var b=nodes[i]=Add(group,Action("Node"+i,View.Names[i],stack,()=>{
                Open(1,!Overview&&w.tab==0&&w.selected==i?-1:i);
            },8),0,column);
            b.HorizontalContentAlignment=HorizontalAlignment.Stretch;
            var line=Add(stack,Line());line.HorizontalAlignment=HorizontalAlignment.Center;
            nodeDots[i]=Add(line,Dot("92E6FE",6));nodeDots[i].Margin=new Thickness(0,0,5,0);
            Add(line,Text(View.Names[i],dark?12:11.5,muted));
            nodeValues[i]=Add(stack,Text("—",dark?13.5:12.5,"FFFFFF",true));nodeValues[i].TextAlignment=TextAlignment.Center;
            nodeValues[i].Margin=new Thickness(1,4,1,0);
        }
        void QuickTests(Grid parent){
            var tile=Add(parent,Sheet(),2);
            var inner=Add(tile,Tracks(null,36,0));inner.Margin=new Thickness(15,12,15,8);
            var head=commandHome=Add(inner,new DockPanel());
            var links=commands=Add(head,Line());DockPanel.SetDock(links,Dock.Right);
            Add(links,Test()).Height=32;
            Add(links,Optimize()).Height=32;optimize.Margin=new Thickness(9,0,0,0);
            var line=Add(head,Line());line.Margin=new Thickness(4,0,0,0);
            Add(line,Text("链路诊断",15,"FFFFFF",true));
            progress=Add(line,Text("",12,"C6FAFF"));progress.Margin=new Thickness(13,0,0,0);progress.MaxWidth=146;
            var grid=Add(inner,Tracks(new double[8]),1);
            for(int i=0;i<8;i++)Node(grid,i,i);
        }
        void Groups(Grid right){
            var list=Add(right,Tracks(null,39,0,12,0,12,0,35));list.Margin=new Thickness(15,10,15,9);
            var head=commandHome=Add(list,new DockPanel{Margin=new Thickness(4,0,1,6)});
            var buttons=commands=Add(head,Line());DockPanel.SetDock(buttons,Dock.Right);
            Add(buttons,Test());
            Add(head,Text("链路诊断",15,"FFFFFF",true));
            for(int i=0;i<3;i++){
                int n=breaks[i+1]-breaks[i];
                var plate=Add(list,new Border{Background=Shimmer("EF2C417B EF263868",22),
                    BorderBrush=Ink("155A8DEB"),BorderThickness=new Thickness(1),CornerRadius=new CornerRadius(16)},1+2*i);
                var inner=Tracks(null,0,3,0);plate.Child=inner;inner.Margin=new Thickness(16,4,16,4);
                var caption=Add(inner,new DockPanel());
                Add(caption,Badge(new[]{"device-desktop","lock","message-circle"}[i],new[]{0,1,3}[i],34,false));
                Add(caption,Text(new[]{"本机环境","安全连接","模型会话"}[i],13.5,"FFFFFF",true)).Margin=new Thickness(10,0,0,0);
                groupStatus[i]=Add(caption,Text("",12.5,muted));groupStatus[i].HorizontalAlignment=HorizontalAlignment.Right;
                var line=Add(inner,new Grid{Height=2,Background=Ink("384E629B")},1);
                bars[i]=Add(line,new Border{CornerRadius=new CornerRadius(2),Background=Shimmer(new[]{"64C3FF 91B0FF","F894DB FFC29B","9462EE F9A5F8"}[i],0),
                    RenderTransform=new ScaleTransform(0,1)});
                var children=Add(inner,Tracks(new double[n]),2);
                for(int k=0;k<n;k++)Node(children,breaks[i]+k,k);
            }
            var foot=Add(list,new DockPanel{Margin=new Thickness(6,6,2,0)},6);
            var mode=Line();liveLight=Add(mode,Dot("7AFFD5",7));autoMode=Add(mode,Text("",12,muted));autoMode.Margin=new Thickness(6,0,0,0);
            autoBtn=Add(foot,Action("Auto","切换自动或被动监测",mode,()=>ProxyClick("Auto")));
            autoBtn.Padding=new Thickness(6,0,6,0);DockPanel.SetDock(autoBtn,Dock.Right);
            progress=Add(foot,Text("",12,muted));
        }
        void BuildDashboard(){
            dashboard=Tracks(null,dark?101:120,12,47,12,0);
            Metrics();
            tabHost=Add(dashboard,Sheet(13),2);
            Add(tabHost,new Border{CornerRadius=new CornerRadius(13),Background=Ink("3816204D"),IsHitTestVisible=false});
            lower=Add(dashboard,Tracks(dark?new double[]{-1,18,-1}:new double[]{-1.64,16,-1}),4);
            var left=Add(lower,Tracks(null,0,dark?15:16,dark?0:130));
            primary=Chart(left,0,dark?1:0);
            if(dark){
                secondary=Chart(left,2,2);
                Groups(Add(lower,Sheet(22),0,2));
            }else{
                QuickTests(left);SidePanels(Add(lower,Tracks(null,-1.18,16,-1),0,2));
            }
        }
        void BuildAnalysis(){
            // Keep the top metrics mounted. Only the area below them changes.
            analysis=Add(dashboard,Sheet(18),4);
            analysis.Visibility=Visibility.Collapsed;
            var layout=Add(analysis,Tracks(null,0,45,56));
            layout.Margin=new Thickness(2,2,2,5);
            analysisHeader=Add(layout,new DockPanel{Margin=new Thickness(19,2,14,0)},1);
            Add(analysisHeader,Text("链路状态",14,"FFFFFF",true));
            analysisStatus=Add(analysisHeader,Text("",12.5,muted));
            analysisStatus.Margin=new Thickness(16,0,12,0);
            analysisNodes=Add(layout,Tracks(new double[8]),2);
            analysisNodes.Margin=new Thickness(12,0,12,2);
            analysisHost=Add(layout,new Grid{Background=Ink(dark?"29131D40":"65111A47")});
            analysisHost.SizeChanged+=(s,e)=>{
                var size=e.NewSize;
                analysisHost.Clip=new RectangleGeometry(new Rect(0,0,size.Width,size.Height+16),15,15);
            };
        }
        // The same four native tabs and session filter stay accessible even
        // when live curves replace the report. Multi-view owns them otherwise.
        void MountTabs(bool mount){
            var pane=w.Get<Grid>("NetworkAnalysis");
            var strip=w.Get<Grid>("AnalysisTabs");
            if(mount==(strip.Parent==tabHost))return;
            Detach(strip);
            Add(mount?tabHost:pane,strip);
            pane.RowDefinitions[0].Height=new GridLength(mount?0:45);
            w.ShowElement("LiveTab",mount);
            w.MarkTab("LiveTab",mount&&Overview);
            w.MarkTab(TabKeys[w.tab],!mount||!Overview);
        }
        public void ShowLive(){
            if(!w.StudioNetwork||Overview)return;
            Overview=true;
            ShowAnalysis(false);
            w.MarkTab(TabKeys[w.tab],false);
            w.MarkTab("LiveTab",true);
            w.Refresh();
        }
        public void ShowReport(){
            if(!Overview)return;
            Overview=false;
            ShowAnalysis(true);
            w.MarkTab("LiveTab",false);
        }
        void ShowAnalysis(bool show){
            if(show==(analysis.Visibility==Visibility.Visible))return;
            // These are the same controls in both layouts. Reattach the analysis
            // grid to the compact network page before entering a tiled workspace.
            var pane=w.Get<Grid>("NetworkAnalysis");
            Detach(pane);
            if(show)Add(analysisHost,pane);
            else Add(w.Get<Grid>("MainBody"),pane,3);
            w.Btn("Auto").Visibility=show&&!dark?Visibility.Collapsed:Visibility.Visible;
            Detach(commands);
            (show?analysisHeader:commandHome).Children.Insert(0,commands);
            for(int i=0;i<nodes.Length;i++){
                Detach(nodes[i]);
                Add(show?analysisNodes:nodeHosts[i],nodes[i],0,show?i:nodeColumns[i]);
            }
            lower.Visibility=show?Visibility.Collapsed:Visibility.Visible;
            analysis.Visibility=show?Visibility.Visible:Visibility.Collapsed;
            FitPanels();
        }
        void FitPanels(){
            dashboard.RowDefinitions[0].Height=new GridLength(ActualHeight<680?(dark?94:100):(dark?101:120));
            bool tight=dark?ActualWidth<1050:ActualWidth<1150;
            for(int i=0;i<4;i++){
                cards[i].Padding=new Thickness(tight?8:dark?13:16,0,tight?3:7,0);
                badges[i].Margin=new Thickness(0,0,tight?7:12,0);
                if(!dark||i!=2)badges[i].Height=badges[i].Width=tight?34:dark?40:46;
                values[i].FontSize=dark?(tight?16:19):(tight?20:24);
                names[i].FontSize=dark?12:tight?12.5:14;
            }
            if(!dark){
                tight=tight&&Overview;
                for(int i=0;i<8;i++){
                    var line=(StackPanel)((StackPanel)nodes[i].Content).Children[0];
                    ((TextBlock)line.Children[1]).FontSize=tight?10:11.5;
                    nodeValues[i].FontSize=tight?11:12.5;
                    nodeDots[i].Margin=new Thickness(0,0,tight?2:4,0);
                }
            }
        }
        void Display(int i,string value,string hint,string help){
            Write(values[i],value);Write(hints[i],hint);cards[i].ToolTip=labels[i]+"   "+value+"\n"+help;
        }
        void Status(){
            var totals=new int[4];
            for(int i=0;i<8;i++){
                var l=w.view.Nodes[i];int type=l.State==0?3:l.State-1;
                totals[type]++;
                Write(nodeValues[i],l.Value);
                nodeDots[i].Background=Ink(statusColors[type]);
                bool active=!Overview&&w.tab==0&&i==(w.selected<0?w.view.Focus:w.selected);
                nodes[i].Background=Ink(active?"2FFFFFFF":"00000000");
                nodes[i].BorderBrush=Ink(active?"77FFFFFF":"00000000");
                nodes[i].ToolTip=View.Names[i]+"  ·  "+l.Value+"\n"+l.Text+"\n"+l.Tip;
            }
            if(!dark){
                for(int i=0;i<4;i++)Write(counts[i],totals[i].ToString());
                ring.Set(totals[0],totals[1],totals[2],totals[3]);
            }else for(int k=0;k<3;k++){
                int n=breaks[k+1]-breaks[k],good=0,worst=0;
                for(int i=breaks[k];i<breaks[k+1];i++){
                    int state=w.view.Nodes[i].State;if(state==1)good++;worst=Math.Max(worst,state);
                }
                Write(groupStatus[k],worst==3?"异常":worst==2?"注意":good==0?"未确认":"正常   "+good+" / "+n);
                groupStatus[k].Foreground=Ink(worst>=2?statusColors[worst-1]:muted);
                ((ScaleTransform)bars[k].RenderTransform).ScaleX=(double)good/n;
            }
        }
        public void Update(){
            SetNavigation();
            Write(clockLine,DateTime.Now.ToString(dark?"HH:mm:ss":"M 月 d 日   dddd     HH:mm:ss",System.Globalization.CultureInfo.GetCultureInfo("zh-CN")));
            Write(autoMode,(w.Btn("Auto").Content as string??"").TrimEnd(' ','●','○'));
            liveLight.Background=Ink(!w.auto?"C0D4F4":DateTime.UtcNow<w.blockedUntil?"FFD092":"80FFD6");
            autoBtn.ToolTip=autoMode.Text+"\n"+w.Btn("Auto").ToolTip;
            if(!w.StudioNetwork)return;
            if(Overview)UpdateCharts();
            Status();
            var grade=w.grade;
            Display(0,grade.Label,grade.Basis,grade.Basis+"\n"+grade.Evidence);
            for(int i=0;i<2;i++){
                int score=i==0?grade.Score:grade.StableScore;
                values[i].Foreground=Ink(score==1||score==2?"FFFFC2":score==3?"FFE4AC":"FFFFFF");
            }
            Display(1,grade.Stability,w.view.Title,grade.StabilityInfo+"\n"+w.view.Sub);
            if(dark){
                Write(values[2],w.view.Title);
                var h=w.view.Activity??w.view.Last;
                Write(hints[2],h==null?"等待会话":"#"+h.ShortId+"   "+Paths.Age(h.Time));
                cards[2].ToolTip=w.view.Title+"\n"+w.view.Sub;
            }else{
                var h=w.chartEvents.LastOrDefault();
                Display(2,h==null?"—":View.Format(h.Duration),h==null?"等待输出":Paths.Age(h.Time),"请求到首个输出，含服务端处理时间");
            }
            Display(3,w.Get<TextBlock>("Retries").Text,w.Get<TextBlock>("RetryAt").Text,(string)w.Btn("TrendShortcut").ToolTip);
            bool cancel=w.running==2;
            Write((TextBlock)((StackPanel)optimize.Content).Children[1],cancel?"取消优化":"一键优化");
            optimize.IsEnabled=w.Btn("Optimize").IsEnabled;test.IsEnabled=w.Btn("Test").IsEnabled;
            string state=w.exitPending?"正在安全退出":w.queued>0?"等待当前检测完成":w.busy&&w.running>0?w.action:w.note!=""?w.note:w.error;
            if(w.doctor!=null){
                string result="官方对照 "+w.doctor.At.ToLocalTime().ToString("HH:mm:ss")+"   "+w.doctor.Result+"  "+w.doctor.Hint;
                test.ToolTip=result;
                if(state==""&&(DateTime.UtcNow-w.doctor.At).TotalSeconds<20)state=w.doctor.Result;
            }else test.ToolTip="深度检测";
            Write(progress,state==""?(dark?grade.Basis:w.view.Title):state);
            Write(analysisStatus,progress.Text);
            analysisStatus.ToolTip=state==""?w.view.Sub:state;
            progress.ToolTip=state==""?w.view.Sub:state;
            optimize.ToolTip=(state==""?"":state+"\n")+w.Btn("Optimize").ToolTip;
        }
    }
}
}
