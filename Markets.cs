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
    readonly MarketRow[] rows=new MarketRow[4];
    readonly DispatcherTimer timer=new DispatcherTimer(DispatcherPriority.Background){Interval=TimeSpan.FromMinutes(1)};
    MarketAxis displayed;
    int period;
    bool busy;
    DateTime next;
    T Get<T>(string name) where T:FrameworkElement{return (T)ui.FindName(name);}
    public MarketsPage(){
        Restyle();
        timer.Tick+=(s,e)=>LoadQuotes(false);
        IsVisibleChanged+=(s,e)=>{
            timer.Stop();
            if(IsVisible){Display();if(DateTime.UtcNow>=next)LoadQuotes(false);timer.Start();}
        };
    }
    public void Restyle(){
        string status=ui==null?"":Get<TextBlock>("MarketStatus").Text;
        Children.Clear();ui=GoldSkin.Load("Markets.xaml");Children.Add(ui);
        GoldSkin.Trim(ui,null,"MarketRefresh");
        for(int i=0;i<rows.Length;i++)
            rows[i]=new MarketRow(Get<Grid>("Line"+(i+1)),i,rows[i]==null?new MarketFeed(i):rows[i].Feed,Hover);
        periods=new[]{"Day","Week","Month","Year","Detail"}.Select(s=>Get<Button>("Market"+s)).ToArray();
        for(int i=0;i<periods.Length;i++){int n=i;periods[i].Click+=(s,e)=>{period=n;Display();};}
        Get<Button>("MarketRefresh").Click+=(s,e)=>LoadQuotes(true);
        Get<Button>("MarketRefresh").IsEnabled=!busy;
        Get<TextBlock>("MarketStatus").Text=status;
    }
    public void ApplyTheme(){
        ui.Background=Brushes.Transparent;
        Display();
    }
    void Hover(DateTime? at){foreach(var row in rows)row.Plot.Highlight(at);}
    void Display(MarketRow changed=null){
        var end=rows.Max(row=>row.Feed.AxisEnd(period));
        if(end==DateTime.MinValue)end=MarketFeed.Beijing;
        var axis=new MarketAxis(period,end);
        if(changed!=null&&displayed!=null&&displayed.Period==period&&displayed.End==axis.End){
            changed.Display(displayed);
            return;
        }
        displayed=axis;
        var title=Get<TextBlock>("SpanTitle");
        title.Text=period==0?axis.Start.ToString("MM-dd")+" 至 "+axis.End.ToString("MM-dd"):new[]{"","近一周","近一个月","近一年","近 3 小时"}[period];
        string format=axis.Intraday?"yyyy-MM-dd HH:mm":"yyyy-MM-dd";
        title.ToolTip=axis.Start.ToString(format)+" 至 "+axis.End.ToString(format)+(axis.Intraday?"  北京时间":"  交易日");
        for(int i=0;i<periods.Length;i++){
            periods[i].Background=i==period?Glass.Accent:Brushes.Transparent;
            periods[i].Foreground=ColorKit.B(i==period?"08201A":"C9DEDB");
        }
        foreach(var row in rows)row.Display(axis);
    }
    async Task Update(int i,bool force){
        await rows[i].Feed.Refresh(force);
        Display(rows[i]);
    }
    async void LoadQuotes(bool force){
        if(busy||!IsVisible)return;
        busy=true;
        Get<Button>("MarketRefresh").IsEnabled=false;Get<TextBlock>("MarketStatus").Text="正在更新…";
        try{
            await Task.WhenAll(Enumerable.Range(0,rows.Length).Select(i=>Update(i,force)));
            var status=Get<TextBlock>("MarketStatus");
            bool fail=rows.Any(r=>r.Feed.MinuteFailed||r.Feed.HistoryFailed||r.Feed.GoldCached);
            bool single=rows[0].Feed.SingleSource;
            status.Foreground=ColorKit.B(fail||single?"F4BF75":"A1BFB8");
            status.Text=fail?"部分数据未更新 · 稍后自动重试":single?"国内黄金单源报价 · 稍后重试":"每分钟检查  ·  "+MarketFeed.Beijing.ToString("HH:mm:ss");
        }catch(Exception){Get<TextBlock>("MarketStatus").Text="更新失败 · 稍后自动重试";}
        finally{busy=false;Get<Button>("MarketRefresh").IsEnabled=true;next=DateTime.UtcNow.AddMinutes(1);}
    }
}

internal sealed class MarketRow {
    public readonly MarketFeed Feed;
    readonly int index;
    readonly string fmt;
    readonly TextBlock value,move,reference,stamp,source;
    MarketSeries gold;
    public readonly MarketPlot Plot;
    static readonly CultureInfo inv=CultureInfo.InvariantCulture;
    static TextBlock Label(Panel parent,string text,string ink,double size,double top){
        var t=new TextBlock{Text=text,Foreground=ColorKit.B(ink),FontSize=size,Margin=new Thickness(0,top,0,0),VerticalAlignment=VerticalAlignment.Center};
        parent.Children.Add(t);return t;
    }
    public MarketRow(Grid grid,int i,MarketFeed feed,Action<DateTime?> hover){
        index=i;Feed=feed;
        fmt=i<=1?"F2":i==2?"F4":"F3";
        string unit=new[]{"元/克","美元/盎司","点","%"}[i];
        grid.ColumnDefinitions.Add(new ColumnDefinition{Width=new GridLength(184)});
        grid.ColumnDefinitions.Add(new ColumnDefinition());
        var left=new StackPanel{VerticalAlignment=VerticalAlignment.Center,Margin=new Thickness(3,0,0,0)};
        grid.Children.Add(left);
        var title=new StackPanel{Orientation=Orientation.Horizontal};
        left.Children.Add(title);
        Label(title,new[]{"国内黄金","国际现货黄金","美元指数","10 年期美债"}[i],MarketPlot.Accent,14,0).FontWeight=FontWeights.SemiBold;
        Label(title,new[]{"   Au99.99","   XAU/USD","   DXY","   收益率"}[i],"A4BABA",11.5,2);
        if(i==0)source=Label(title,"","A4BABA",11.5,2);
        var price=new StackPanel{Orientation=Orientation.Horizontal};
        left.Children.Add(price);
        value=Label(price,"—","F2FAF9",25,0);value.FontWeight=FontWeights.SemiBold;
        Label(price,"  "+unit,"C1D3D1",12,7);
        move=Label(left,"","A3BBBE",13,0);
        reference=Label(left,"","ACC0C1",11.5,3);
        stamp=Label(left,"","98ADB0",11.5,1);
        if(i==1)stamp.ToolTip="国际现货黄金 XAU/USD，美元/金衡盎司。分时为 5 分钟报价，休市或缺报时留空。";
        Plot=new MarketPlot(i,fmt,(i==3?"":" ")+unit,hover);
        Grid.SetColumn(Plot,1);grid.Children.Add(Plot);
    }
    static string Signed(double n,string format){return (n>0?"+":"")+n.ToString(format,inv);}
    static string SourceTime(DateTime? at){return at.HasValue?at.Value.ToString("MM-dd HH:mm",inv):"未取到";}
    public void UpdateGoldStamp(){
        if(gold==null||gold.Latest==null)return;
        var last=gold.Latest;
        var now=MarketFeed.Beijing;
        bool cached=!gold.DailyOnly&&Feed.GoldCached;
        var name=last.FromEastMoney?"东方财富":"上金所";
        source.Text="   "+(cached?"缓存报价":name);
        source.Foreground=ColorKit.B(cached||Feed.SingleSource?"E4BB76":"A4BABA");
        string age=MarketFeed.QuoteAge(last.At,now);
        bool closed=!MarketFeed.GoldOpen(now);
        stamp.Text=gold.DailyOnly?last.At.ToString("MM-dd",inv)+" 收盘  ·  分时暂缺":
            last.At.ToString("MM-dd HH:mm",inv)+"  ·  "+(closed?"休市":"延迟 "+age);
        stamp.Foreground=ColorKit.B(cached||gold.DailyOnly||(!closed&&now-last.At>=TimeSpan.FromMinutes(5))?"E4BB76":"98ADB0");
        source.ToolTip=stamp.ToolTip="Au99.99  ·  交易日 "+gold.TradeDate.ToString("yyyy-MM-dd",inv)+
            "\n上金所  "+SourceTime(Feed.SgeTime)+"    东方财富  "+SourceTime(Feed.EastMoneyTime)+
            (gold.DailyOnly?"\n当前显示上金所收盘价。":"\n"+(cached?"缓存报价":"当前报价")+"来自"+name+"，距今"+age+"。")+
            "\n按北京时间比较报价分钟，同一分钟优先上金所。"+
            "\n常规交易时间 09:00–15:30、20:00–次日 02:30，夜盘计入下一交易日。"+
            (Feed.HistoryFailed?"\n上金所日线未更新。":"");
    }
    public void Display(MarketAxis axis){
        var data=Feed.Range(axis);
        bool failed=Feed.MinuteFailed||Feed.HistoryFailed;
        var last=data.Latest;
        Plot.Set(data,axis,failed?"本时段行情暂缺":last==null?"读取行情中…":"本时段暂无报价");
        if(last==null){
            move.Text=failed?"获取失败":"正在读取…";return;
        }
        value.Text=last.Value.ToString(fmt,inv);
        if(index==0){
            gold=data;
            UpdateGoldStamp();
        }else{
            var now=MarketFeed.Beijing;
            bool old=!data.DailyOnly&&now-last.At>=TimeSpan.FromMinutes(15);
            string age=MarketFeed.QuoteAge(last.At,now);
            stamp.Text=last.At.ToString(data.DailyOnly?"MM-dd 收盘":"MM-dd HH:mm")+
                (Feed.MinuteFailed?"  ·  分时未更新":Feed.HistoryFailed?"  ·  历史未更新":old?"  ·  "+age+"前":"");
            stamp.Foreground=ColorKit.B(failed||old||data.DailyOnly?"E4BB76":"98ADB0");
            stamp.ToolTip=(index==1?"国际现货黄金 XAU/USD，美元/金衡盎司。\n":"")+
                (data.DailyOnly?"当前只取得收盘价。":"5 分钟线，最新报价距今 "+age+"。休市或数据延迟均会产生间隔。")+
                (Feed.MinuteFailed?"\n分时请求失败或时间早于已有报价，已保留原数据。":"")+
                (Feed.HistoryFailed?"\n日线未更新。":"");
        }
        var basis=data.Reference;
        if(basis==null){
            move.Foreground=ColorKit.B("A4BABA");move.Text="涨跌暂缺";reference.Text=data.Partial?"区间历史不足":"缺少前收盘";reference.ToolTip=null;
        }else{
            double delta=Math.Round(last.Value-basis.Value,index<=1?2:index==2?4:3);
            move.Text=index==3?Signed(delta*100,"F1")+" 基点":
                Signed(delta,fmt)+"   "+Signed(100*delta/basis.Value,"F2")+"%";
            move.Foreground=ColorKit.B(delta>0?"FF9087":delta<0?"61DCA9":"BDD1D1");
            reference.Text=(axis.Intraday?"前收  ":basis.At.ToString("yy-MM-dd")+"   ")+basis.Value.ToString(fmt,inv)+(index==3?"%":"");
            reference.ToolTip="比较基准  "+basis.At.ToString("yyyy-MM-dd")+" 收盘";
        }
    }
}

internal sealed class MarketPlot:FrameworkElement {
    // Mapped once by ColorKit to green, champagne or ice blue for every instrument.
    internal const string Accent="75F6A2";
    static readonly CultureInfo inv=CultureInfo.InvariantCulture;
    static readonly Typeface face=new Typeface("Segoe UI, Microsoft YaHei UI");
    readonly string fmt,unit;
    readonly int instrument;
    MarketPoint[] points=new MarketPoint[0];
    MarketAxis axis;
    DateTime? cursor;
    string message="";
    const double right=59,left=7;
    public MarketPlot(int instrument,string format,string suffix,Action<DateTime?> hover){
        this.instrument=instrument;fmt=format;unit=suffix;
        Cursor=Cursors.Cross;
        MouseMove+=(s,e)=>{
            if(axis==null)return;
            double fraction=(e.GetPosition(this).X-left)/Math.Max(1,ActualWidth-right-left);
            hover(axis.At(fraction));
        };
        MouseLeave+=(s,e)=>hover(null);
    }
    public void Highlight(DateTime? at){
        if(cursor==at)return;
        cursor=at;InvalidateVisual();
    }
    public void Set(MarketSeries data,MarketAxis scale,string empty){
        points=data.Points;axis=scale;message=empty;cursor=null;ToolTip=null;
        if(data.Closes.Length>0){
            message="分时暂缺  ·  近期收盘价见悬浮提示";
            ToolTip=String.Join("\n",data.Closes.Select(p=>p.At.ToString("yyyy-MM-dd")+"    "+p.Value.ToString(fmt,inv)+unit));
        }
        InvalidateVisual();
    }
    FormattedText Text(string text,string ink,double size){
        return new FormattedText(text,inv,FlowDirection.LeftToRight,face,size,ColorKit.B(ink),VisualTreeHelper.GetDpi(this).PixelsPerDip);
    }
    void DrawRun(DrawingContext dc,Point[] v,int start,int end,double bottom,Pen pen,Brush fill){
        if(start==end){dc.DrawEllipse(pen.Brush,null,v[start],2,2);return;}
        var area=new StreamGeometry();
        using(var g=area.Open()){
            g.BeginFigure(new Point(v[start].X,bottom),true,false);
            g.LineTo(v[start],false,false);
            for(int i=start+1;i<=end;i++)g.LineTo(v[i],true,true);
            g.LineTo(new Point(v[end].X,bottom),false,false);
        }
        area.Freeze();dc.DrawGeometry(fill,pen,area);
    }
    protected override void OnRender(DrawingContext dc){
        double w=ActualWidth,h=ActualHeight,span=w-left-right,top=16,bottom=h-28;
        if(axis==null||span<130||bottom<=top)return;
        dc.DrawRectangle(Brushes.Transparent,null,new Rect(0,0,w,h));
        var grid=ColorKit.Stroke("2295BAC2",1);
        bool intraday=axis.Intraday;
        for(int j=0;j<=4;j++){
            var at=axis.Tick(j);
            string pattern=intraday?((j==0||j==4)&&span>=360?"MM-dd HH:mm":"HH:mm"):axis.Period==3?"yy-MM-dd":"MM-dd";
            var label=Text(at.ToString(pattern,inv),"99AFB3",11);
            double x=left+span*axis.Fraction(at);
            dc.DrawLine(grid,new Point(x,top),new Point(x,bottom));
            dc.DrawText(label,new Point(j==0?left:j==4?x-label.Width:x-label.Width/2,bottom+6));
        }
        double guide=cursor.HasValue?left+span*axis.Fraction(cursor.Value):0;
        if(cursor.HasValue)dc.DrawLine(ColorKit.Stroke("A0"+Accent,1),new Point(guide,top),new Point(guide,bottom));
        if(points.Length==0){
            var empty=Text(message,"AEC6C5",12);
            dc.DrawText(empty,new Point(left+(span-empty.Width)/2,(top+bottom-empty.Height)/2));return;
        }
        double low=points.Min(p=>p.Value),high=points.Max(p=>p.Value);
        if(high==low){double tick=fmt=="F2"?.01:fmt=="F4"?.0001:.001;high+=tick;low-=tick;}
        for(int j=0;j<3;j++){
            double y=Math.Round(top+(bottom-top)*j/2)+.5;
            dc.DrawLine(grid,new Point(left,y),new Point(left+span,y));
            var label=Text((high-(high-low)*j/2).ToString(fmt,inv),"99AFB3",11.5);
            dc.DrawText(label,new Point(w-label.Width,y-label.Height/2));
        }
        var vertices=points.Select(p=>new Point(left+span*axis.Fraction(p.At),top+(high-p.Value)*(bottom-top)/(high-low))).ToArray();
        if(intraday&&!cursor.HasValue&&vertices[0].X-left>175){
            var note=Text(points[0].At.ToString("HH:mm",inv)+" 起有分时数据","99AFB3",11.5);
            dc.DrawText(note,new Point(left+12,top+(bottom-top)/4-note.Height/2));
        }
        var pen=new Pen(ColorKit.B(Accent),1.6){LineJoin=PenLineJoin.Round};
        var fill=ColorKit.Blend("42"+Accent,"02"+Accent,90);
        int start=0;
        for(int i=1;i<=points.Length;i++){
            // Keep market closures and missing intraday bars visible as gaps.
            if(i<points.Length&&(!intraday||(points[i].At-points[i-1].At).TotalMinutes<=5))continue;
            DrawRun(dc,vertices,start,i-1,bottom,pen,fill);start=i;
        }
        if(points.Length<=10)foreach(var p in vertices)dc.DrawEllipse(pen.Brush,null,p,2.4,2.4);
        string gap=null;
        if(cursor.HasValue&&intraday){
            if(instrument==1)gap=axis.SpotGap(points,cursor.Value);
            if(instrument==0&&!MarketFeed.GoldOpen(cursor.Value))gap="休市";
        }
        int index=gap!=null?-1:cursor.HasValue?axis.Nearest(points,cursor.Value):points.Length-1;
        if(index>=0){
            var pos=vertices[index];
            dc.DrawEllipse(ColorKit.B("34"+Accent),null,pos,6,6);
            dc.DrawEllipse(pen.Brush,null,pos,3,3);
        }
        if(!cursor.HasValue)return;
        DateTime time=index<0?cursor.Value:points[index].At;
        string value=index<0?(gap??"无报价"):points[index].Value.ToString(fmt,inv)+unit;
        var hint=Text(time.ToString(intraday?"MM-dd HH:mm":"yyyy-MM-dd",inv)+"    "+value,"F1FAF8",12);
        double hx=Math.Max(0,Math.Min(guide-hint.Width/2-8,w-hint.Width-17));
        double hy=index<0||vertices[index].Y>(top+bottom)/2?top-6:bottom-20;
        dc.DrawRoundedRectangle(ColorKit.B("F412232D"),ColorKit.Stroke("66"+Accent,1),new Rect(hx,hy,hint.Width+16,26),5,5);
        dc.DrawText(hint,new Point(hx+8,hy+4));
    }
}
}
