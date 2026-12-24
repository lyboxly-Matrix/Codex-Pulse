using System;
using System.Globalization;
using System.Linq;
using System.Reflection;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Markup;
using System.Windows.Media;
using System.Windows.Threading;

namespace Pulse {
internal sealed class MarketsPage:Grid {
    Grid ui;
    Button[] periods;
    readonly MarketRow[] rows=new MarketRow[3];
    readonly DispatcherTimer timer=new DispatcherTimer(DispatcherPriority.Background){Interval=TimeSpan.FromMinutes(1)};
    int period;
    bool busy;
    DateTime next;
    T Get<T>(string name) where T:FrameworkElement{return (T)ui.FindName(name);}
    public MarketsPage(){
        Restyle();
        timer.Tick+=(s,e)=>LoadQuotes(false);
        IsVisibleChanged+=(s,e)=>{
            timer.Stop();
            if(IsVisible){if(DateTime.UtcNow>=next)LoadQuotes(false);timer.Start();}
        };
    }
    public void Restyle(){
        string status=ui==null?"":Get<TextBlock>("MarketStatus").Text;
        Children.Clear();ui=GoldSkin.Load("Markets.xaml");Children.Add(ui);
        GoldSkin.Trim(ui,null,"MarketRefresh");
        for(int i=0;i<3;i++)rows[i]=new MarketRow(Get<Grid>("Line"+(i+1)),i,rows[i]==null?new MarketFeed(i):rows[i].Feed);
        periods=new[]{"Day","Week","Month","Year"}.Select(s=>Get<Button>("Market"+s)).ToArray();
        for(int i=0;i<4;i++){int n=i;periods[i].Click+=(s,e)=>{period=n;Display();};}
        Get<Button>("MarketRefresh").Click+=(s,e)=>LoadQuotes(true);
        Get<Button>("MarketRefresh").IsEnabled=!busy;
        Get<TextBlock>("MarketStatus").Text=status;
    }
    public void ApplyTheme(){
        ui.Background=Brushes.Transparent;
        Display();
    }
    void Display(){
        Get<TextBlock>("SpanTitle").Text=new[]{"交易日分时","近一周","近一个月","近一年"}[period];
        for(int i=0;i<4;i++){
            periods[i].Background=i==period?(GoldSkin.Enabled?GoldSkin.Metal:ColorKit.B(ColorKit.Matrix?"8DECC4":"92D5FF")):Brushes.Transparent;
            periods[i].Foreground=ColorKit.B(i==period?"08201A":"C9DEDB");
        }
        foreach(var row in rows)row.Display(period);
    }
    async Task Update(int i,bool force){
        await rows[i].Feed.Refresh(force);
        rows[i].Display(period);
    }
    async void LoadQuotes(bool force){
        if(busy||!IsVisible)return;
        busy=true;
        Get<Button>("MarketRefresh").IsEnabled=false;Get<TextBlock>("MarketStatus").Text="正在更新…";
        try{
            await Task.WhenAll(Enumerable.Range(0,rows.Length).Select(i=>Update(i,force)));
            var status=Get<TextBlock>("MarketStatus");
            bool fail=rows.Any(r=>r.Feed.MinuteFailed||r.Feed.HistoryFailed);
            status.Foreground=ColorKit.B(fail?"F4BF75":"A1BFB8");
            status.Text=fail?"部分数据未更新 · 稍后自动重试":"每分钟检查  ·  "+MarketFeed.Beijing.ToString("HH:mm:ss");
        }catch(Exception){Get<TextBlock>("MarketStatus").Text="更新失败 · 稍后自动重试";}
        finally{busy=false;Get<Button>("MarketRefresh").IsEnabled=true;next=DateTime.UtcNow.AddMinutes(1);}
    }
}

internal sealed class MarketRow {
    public readonly MarketFeed Feed;
    readonly int index;
    readonly string color,fmt;
    readonly TextBlock value,move,reference,stamp;
    readonly MarketPlot plot;
    static readonly CultureInfo inv=CultureInfo.InvariantCulture;
    static TextBlock Label(Panel parent,string text,string ink,double size,double top){
        var t=new TextBlock{Text=text,Foreground=ColorKit.B(ink),FontSize=size,Margin=new Thickness(0,top,0,0),VerticalAlignment=VerticalAlignment.Center};
        parent.Children.Add(t);return t;
    }
    public MarketRow(Grid grid,int i,MarketFeed feed){
        index=i;Feed=feed;
        color=new[]{"F1C87E","66E3C1","8EBFFF"}[i];
        fmt=i==0?"F2":i==1?"F4":"F3";
        grid.ColumnDefinitions.Add(new ColumnDefinition{Width=new GridLength(195)});
        grid.ColumnDefinitions.Add(new ColumnDefinition());
        var left=new StackPanel{VerticalAlignment=VerticalAlignment.Center,Margin=new Thickness(3,0,0,0)};
        grid.Children.Add(left);
        var title=new StackPanel{Orientation=Orientation.Horizontal};
        left.Children.Add(title);
        Label(title,new[]{"黄金","美元指数","10 年期美债"}[i],color,15,0).FontWeight=FontWeights.SemiBold;
        Label(title,new[]{"   Au99.99","   DXY","   收益率"}[i],"A4BABA",12,2);
        var price=new StackPanel{Orientation=Orientation.Horizontal};
        left.Children.Add(price);
        value=Label(price,"—","F2FAF9",31,0);value.FontWeight=FontWeights.SemiBold;
        Label(price,new[]{"  元/克","  点"," %"}[i],"C1D3D1",13,11);
        move=Label(left,"","A3BBBE",14,0);
        reference=Label(left,"","ACC0C1",12,7);
        stamp=Label(left,"","98ADB0",12,2);
        plot=new MarketPlot(color,fmt,new[]{" 元/克"," 点","%"}[i]);
        Grid.SetColumn(plot,1);grid.Children.Add(plot);
    }
    static string Signed(double n,string format){return (n>0?"+":"")+n.ToString(format,inv);}
    public void Display(int period){
        var data=Feed.Range(period);
        bool failed=Feed.MinuteFailed||Feed.HistoryFailed;
        var last=data.Latest;
        plot.Set(data.Points,period,failed?"暂无可用行情":last==null?"读取行情中…":"分时数据暂缺",data.CloseHistory);
        if(last==null){
            move.Text=failed?"获取失败":"正在读取…";return;
        }
        value.Text=last.Value.ToString(fmt,inv);
        if(index==0)stamp.ToolTip="上金所 Au99.99  ·  交易日 "+data.TradeDate.ToString("yyyy-MM-dd",inv)+
            "\n北京时间 09:00–15:30、20:00–次日 02:30，夜盘计入下一交易日。\n行情有延迟，节假日以交易所公告为准。";
        stamp.Text=last.At.ToString(data.DailyOnly?"MM-dd 收盘":"MM-dd  HH:mm")+
            (Feed.MinuteFailed?"  ·  分时未更新":Feed.HistoryFailed?"  ·  历史未更新":"");
        stamp.Foreground=ColorKit.B(failed?"E4BB76":"98ADB0");
        var basis=data.Reference;
        if(basis==null){
            move.Foreground=ColorKit.B("A4BABA");move.Text="涨跌暂缺";reference.Text=data.Partial?"区间历史不足":"缺少前收盘";reference.ToolTip=null;
        }else{
            double delta=Math.Round(last.Value-basis.Value,index==0?2:index==1?4:3);
            move.Text=index==2?Signed(delta*100,"F1")+" 基点":
                Signed(delta,fmt)+"   "+Signed(100*delta/basis.Value,"F2")+"%";
            move.Foreground=ColorKit.B(delta>0?"FF9087":delta<0?"61DCA9":"BDD1D1");
            reference.Text=(period==0?"前收  ":basis.At.ToString("yy-MM-dd")+"   ")+basis.Value.ToString(fmt,inv)+(index==2?"%":"");
            reference.ToolTip="比较基准  "+basis.At.ToString("yyyy-MM-dd")+" 收盘";
        }
    }
}

internal sealed class MarketPlot:FrameworkElement {
    static readonly CultureInfo inv=CultureInfo.InvariantCulture;
    static readonly Typeface face=new Typeface("Segoe UI, Microsoft YaHei UI");
    readonly string color,fmt,unit;
    MarketPoint[] points=new MarketPoint[0];
    int period,hover=-1;
    bool closeHistory;
    string message="";
    const double right=60,left=9;
    public MarketPlot(string ink,string format,string suffix){
        color=ink;fmt=format;unit=suffix;
        Cursor=Cursors.Cross;
        MouseMove+=(s,e)=>{
            if(points.Length<2)return;
            double fraction=(e.GetPosition(this).X-left)/Math.Max(1,ActualWidth-right-left);
            int i=Math.Max(0,Math.Min(points.Length-1,(int)Math.Round(fraction*(points.Length-1))));
            if(hover!=i){hover=i;InvalidateVisual();}
        };
        MouseLeave+=(s,e)=>{hover=-1;InvalidateVisual();};
    }
    public void Set(MarketPoint[] values,int mode,string empty,bool closes){
        points=values;closeHistory=closes;period=closes?1:mode;message=empty;hover=-1;InvalidateVisual();
    }
    FormattedText Text(string text,string ink,double size){
        return new FormattedText(text,inv,FlowDirection.LeftToRight,face,size,ColorKit.B(ink),VisualTreeHelper.GetDpi(this).PixelsPerDip);
    }
    protected override void OnRender(DrawingContext dc){
        double w=ActualWidth,h=ActualHeight,span=w-left-right,top=25,bottom=h-36;
        if(span<130||bottom<=top)return;
        dc.DrawRectangle(Brushes.Transparent,null,new Rect(0,0,w,h));
        if(closeHistory){
            dc.DrawText(Text("分时暂缺  ·  近 "+points.Length+" 个交易日收盘价","E4BB76",12),new Point(left,5));
            top+=10;
        }
        if(points.Length<2){
            var empty=Text(points.Length==1?"等待更多行情点":message,"AEC6C5",13);
            dc.DrawText(empty,new Point((w-empty.Width)/2,h/2-9));return;
        }
        double low=points.Min(p=>p.Value),high=points.Max(p=>p.Value);
        if(high==low){double tick=fmt=="F2"?.01:fmt=="F4"?.0001:.001;high+=tick;low-=tick;}
        var grid=ColorKit.Stroke("2295BAC2",1);
        for(int j=0;j<3;j++){
            double y=Math.Round(top+(bottom-top)*j/2)+.5;
            dc.DrawLine(grid,new Point(left,y),new Point(left+span,y));
            var axis=Text((high-(high-low)*j/2).ToString(fmt,inv),"99AFB3",11.5);
            dc.DrawText(axis,new Point(w-axis.Width,y-axis.Height/2));
        }
        double step=span/(points.Length-1);
        int ticks=Math.Min(points.Length,period==3?4:5);
        for(int j=0;j<ticks;j++){
            int k=(int)Math.Round((points.Length-1)*j/(ticks-1.0));
            var axis=Text(points[k].At.ToString(period==0?"HH:mm":period==3?"yy-MM-dd":"MM-dd"),"99AFB3",11.5);
            double x=left+step*k;
            dc.DrawText(axis,new Point(j==0?left:j==ticks-1?x-axis.Width:x-axis.Width/2,bottom+8));
        }
        var vertices=points.Select((p,i)=>new Point(left+i*step,top+(high-p.Value)*(bottom-top)/(high-low))).ToArray();
        var area=new StreamGeometry();
        using(var g=area.Open()){
            g.BeginFigure(new Point(left,bottom),true,false);
            g.LineTo(vertices[0],false,false);
            for(int i=1;i<vertices.Length;i++)g.LineTo(vertices[i],true,true);
            g.LineTo(new Point(left+span,bottom),false,false);
        }
        area.Freeze();
        var pen=new Pen(ColorKit.B(color),1.65){LineJoin=PenLineJoin.Round};
        dc.DrawGeometry(ColorKit.Blend("42"+color,"02"+color,90),pen,area);
        if(points.Length<=10)foreach(var p in vertices)dc.DrawEllipse(ColorKit.B(color),null,p,2.5,2.5);
        var pos=vertices[hover<0?vertices.Length-1:hover];
        dc.DrawEllipse(ColorKit.B("34"+color),null,pos,7,7);
        dc.DrawEllipse(ColorKit.B(color),null,pos,3.3,3.3);
        if(hover<0)return;
        dc.DrawLine(ColorKit.Stroke("A0"+color,1),new Point(pos.X,top),new Point(pos.X,bottom));
        var sample=points[hover];
        var hint=Text(sample.At.ToString(period==0?"MM-dd HH:mm":"yyyy-MM-dd")+"    "+sample.Value.ToString(fmt,inv)+unit,"F1FAF8",12);
        double hx=Math.Max(0,Math.Min(pos.X-hint.Width/2-8,w-hint.Width-17));
        double hy=pos.Y>(top+bottom)/2?top-6:bottom-20;
        dc.DrawRoundedRectangle(ColorKit.B("F412232D"),ColorKit.Stroke("66"+color,1),new Rect(hx,hy,hint.Width+16,26),5,5);
        dc.DrawText(hint,new Point(hx+8,hy+4));
    }
}
}
