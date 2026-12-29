using System;
using System.IO;
using System.Text;
using System.Linq;
using System.Globalization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Input;

namespace Pulse {
internal sealed class RetryBars:FrameworkElement {
    public ReconnectSummary Data;
    public int Hover=-1;
    readonly bool matrix=ColorKit.Matrix;
    readonly Typeface face=new Typeface("Segoe UI");
    void Text(DrawingContext dc,string value,double x,double y,Brush ink){
        var t=new FormattedText(value,CultureInfo.InvariantCulture,FlowDirection.LeftToRight,face,11,ink,VisualTreeHelper.GetDpi(this).PixelsPerDip);
        dc.DrawText(t,new Point(x-t.Width/2,y));
    }
    public int Nearest(double x){
        if(Data==null||ActualWidth<=1)return -1;
        return Math.Max(0,Math.Min(Data.Bars.Length-1,(int)(x*Data.Bars.Length/ActualWidth)));
    }
    protected override void OnRender(DrawingContext dc){
        double w=ActualWidth,h=ActualHeight;
        if(Data==null||h<22||w<80)return;
        var a=Data.Bars;
        double step=w/a.Length,bw=Math.Max(3,Math.Min(27,step*.60));
        int max=Math.Max(1,a.Max(x=>x.Rounds));
        var grid=ColorKit.Stroke(matrix?"203F39":"26384D",1);
        var middle=ColorKit.Stroke(matrix?"406158":"40607B",1);
        var first=ColorKit.Blend(matrix?"90B6C3":"91A7E5",matrix?"393A7390":"454169AC",90);
        var second=ColorKit.Blend(matrix?"5BFABC":"54EBED",matrix?"4621BB9C":"474698FF",90);
        for(int j=0;j<3;j++){
            double y=h-4-(h-21)*j/2;
            dc.DrawLine(grid,new Point(0,y),new Point(w,y));
        }
        dc.DrawLine(middle,new Point(w/2,8),new Point(w/2,h-1));
        for(int i=0;i<a.Length;i++){
            var b=a[i];double x=(i+.5)*step,baseY=h-4;
            bool prev=i<a.Length/2,active=i==Hover;
            var ink=ColorKit.B(prev?(matrix?"ABCAD4":"ADBFF1"):(matrix?"72F7CB":"6DE7F7"));
            if(active)dc.DrawRoundedRectangle(ColorKit.B("2058F3CE"),null,new Rect(x-step*.47,0,step*.94,h),4,4);
            if(b.Rounds==0){
                if(b.Requests>0||b.Attempts>0||b.Fallbacks>0)dc.DrawRoundedRectangle(ink,null,new Rect(x-bw/2,baseY-1,bw,2),1,1);
                else dc.DrawEllipse(ColorKit.B("68849398"),null,new Point(x,baseY),1.5,1.5);
                continue;
            }
            double height=Math.Max(3,(h-21)*b.Rounds/max);
            dc.DrawRoundedRectangle(prev?first:second,null,new Rect(x-bw/2,baseY-height,bw,height),3,3);
            dc.DrawRoundedRectangle(ink,null,new Rect(x-bw/2,baseY-height,bw,2),1,1);
            if(step>14&&b.Rounds<100||active||b.Rounds==max)Text(dc,b.Rounds.ToString(),x,baseY-height-16,ink);
        }
    }
}

public partial class PanelWindow {
    ReconnectSeries currentSeries,shownSeries;
    ReconnectSummary trend;
    string shownScope,trendWarning="",shownWarning="",shownError="";
    int period=24,shownPeriod;
    long shownMinute=-1;
    RetryBars bars;
    static readonly string[] PeriodKeys={"Hour1","Hour6","Hour24","Week"};
    static readonly int[] Hours={1,6,24,168};
    const string Rules="同会话连续递增的重试合为一轮。编号重置、回退 HTTP 后或相隔超过 2 分钟另计。\n按首条重试的时间与证据归类。传输含超时，不能单独证明本机故障。旧记录缺少证据时归入未明。";
    static string Reasons(ReconnectCounts c){
        return "传输 "+c.TransportRounds+" 轮（含超时 "+c.TimeoutRounds+"）  ·  HTTP "+c.ServiceRounds+" 轮  ·  未明 "+c.UnknownRounds+" 轮"+
            "\n401 认证 "+c.AuthRounds+"  ·  403 拒绝 "+c.ForbiddenRounds+"  ·  429 限流 "+c.LimitedRounds+
            "\n5xx 服务或网关 "+c.ServerRounds+"  ·  其他 HTTP "+c.OtherHttpRounds+"  ·  回退 "+c.Fallbacks+" 次";
    }
    void HookTrends(){
        shownMinute=-1;
        bars=new RetryBars();
        var host=Get<Grid>("TrendBars");
        host.Children.Add(bars);
        Click("TrendTab",()=>ShowTab(3));
        Click("TrendShortcut",()=>{period=24;ShowTab(3);});
        Click("ExportTrend",ExportTrend);
        for(int i=0;i<Hours.Length;i++){
            int range=Hours[i];
            Click(PeriodKeys[i],()=>{period=range;RefreshTrends();});
        }
        host.MouseMove+=(s,e)=>{int index=bars.Nearest(e.GetPosition(bars).X);if(index!=bars.Hover)HighlightBin(index);};
        host.MouseLeave+=(s,e)=>HighlightBin(-1);
        host.GotKeyboardFocus+=(s,e)=>{if(trend!=null)HighlightBin(trend.Bars.Length-1);};
        host.LostKeyboardFocus+=(s,e)=>HighlightBin(-1);
        host.PreviewKeyDown+=(s,e)=>{
            if(trend==null)return;
            int end=trend.Bars.Length-1;
            if(e.Key==Key.Left)HighlightBin(bars.Hover<0?end:Math.Max(0,bars.Hover-1));
            else if(e.Key==Key.Right)HighlightBin(Math.Min(end,bars.Hover+1));
            else if(e.Key==Key.Home)HighlightBin(0);
            else if(e.Key==Key.End)HighlightBin(end);
            else if(e.Key==Key.Escape)HighlightBin(-1);
            else return;
            e.Handled=true;
        };
        Get<StackPanel>("TrendHelp").ToolTip=Rules;
        Get<System.Windows.Controls.Border>("CompareBox").BorderBrush=ColorKit.B(matrix?"26473F":"294157");
        Get<System.Windows.Controls.Border>("CompareBox").ToolTip="前半段与后半段分别按每 100 条请求记录的重连轮数比较。任一段不足 10 条请求或日志覆盖不完整时不判改善。";
    }
    string WhenTrend(DateTime dt){
        return dt.ToLocalTime().ToString(period>=24?"MM-dd HH:mm":"HH:mm");
    }
    void HighlightBin(int n){
        if(trend==null)return;
        if(n!=bars.Hover){bars.Hover=n;bars.InvalidateVisual();}
        string hint;
        if(n>=0){
            var b=trend.Bars[n];
            hint=WhenTrend(trend.Edge(n))+" – "+WhenTrend(trend.Edge(n+1))+"     "+b.Rounds+" 轮重连  ·  "+b.Attempts+" 次尝试  ·  "+b.Requests+" 条请求";
            if(trend.Edge(n)<trend.Since)hint+="   覆盖不全";
        }else if(error!="")hint=error+"，当前仅展示已有记录";
        else if(trendWarning!="")hint=trendWarning;
        else if(!trend.Full)hint="可用记录始于 "+trend.Since.ToLocalTime().ToString("MM-dd HH:mm")+"，仅统计已覆盖部分";
        else{
            string span=period==1?"5 分钟":period==6?"15 分钟":period==24?"1 小时":"12 小时";
            hint="每柱 "+span+"    ";
            if(trend.LastRetry!=DateTime.MinValue)
                hint+="上次重试 "+StampTime(trend.LastRetry)+"    此后 "+trend.RequestsSince+" 条请求记录";
            else hint+=trend.Total.Requests>0?"该时段 "+trend.Total.Requests+" 条请求记录，未见重试":"该时段未见请求或重试";
        }
        var counts=n>=0?trend.Bars[n]:trend.Total;
        string detail=hint+"\n"+Reasons(counts);
        if(counts.Rounds>0&&(n>=0||trend.Full&&error==""&&trendWarning==""))
            hint+="    传输 "+counts.TransportRounds+"  ·  HTTP "+counts.ServiceRounds+"  ·  未明 "+counts.UnknownRounds;
        Txt("TrendHint",hint);Get<TextBlock>("TrendHint").ToolTip=detail+"\n短线表示有记录但没有新一轮重连，圆点表示未见请求、重试或回退。";
        Get<Grid>("TrendBars").ToolTip=detail;
        System.Windows.Automation.AutomationProperties.SetName(Get<Grid>("TrendBars"),detail);
    }
    static string StampTime(DateTime t){
        return t.ToLocalTime().ToString(t.ToLocalTime().Date==DateTime.Today?"HH:mm:ss":"MM-dd HH:mm");
    }
    void RefreshTrends(){
        var now=DateTime.UtcNow;long minute=now.Ticks/TimeSpan.TicksPerMinute;
        if(shownSeries==currentSeries&&shownScope==scope&&shownMinute==minute&&shownPeriod==period&&shownWarning==trendWarning&&shownError==error)return;
        shownSeries=currentSeries;shownScope=scope;shownMinute=minute;shownPeriod=period;shownWarning=trendWarning;shownError=error;
        bool ready=currentSeries!=null&&currentSeries.Since!=DateTime.MinValue;
        Btn("ExportTrend").IsEnabled=ready;
        if(!ready){
            Txt("Retries","—");Txt("RetryAt","等待记录");Txt("RoundCount","等待读取记录");
            Txt("TrendHint",error==""?"正在读取 Codex 日志…":error);
            return;
        }
        string key=scope==""?"":ReconnectBook.Hash(scope);
        var day=currentSeries.Read(now,24,key);
        Txt("Retries",day.Total.Rounds+" 轮");
        Get<TextBlock>("Retries").FontSize=day.Total.Rounds>=100?17:21;
        Txt("RetryAt",day.Total.Attempts+" 次尝试");
        Btn("TrendShortcut").ToolTip="打开 24 小时重连趋势"+(day.LastRetry==DateTime.MinValue?"":" · 上次重试 "+StampTime(day.LastRetry))+"\n"+Reasons(day.Total)+"\n"+Rules;
        trend=period==24?day:currentSeries.Read(now,period,key);
        var t=trend;
        string accent=matrix?"72F4C3":"6AD9FF";
        for(int i=0;i<Hours.Length;i++){
            bool chosen=period==Hours[i];var b=Btn(PeriodKeys[i]);
            b.Background=ColorKit.B(chosen?"20"+accent:"00000000");
            b.BorderBrush=ColorKit.B(chosen?"55"+accent:"00000000");
            b.Foreground=ColorKit.B(chosen?accent:matrix?"9DBFB6":"A6BBDA");
        }
        Txt("RoundCount",t.Total.Rounds+" 轮重连");
        Get<TextBlock>("RoundCount").ToolTip=Reasons(t.Total)+"\n"+Rules;
        Get<TextBlock>("EarlyCount").ToolTip=Reasons(t.Earlier);
        Get<TextBlock>("LateCount").ToolTip=Reasons(t.Later);
        Txt("RoundFrequency",t.Total.Attempts+" 次尝试   ·   "+(t.Full?t.Frequency+" 轮/小时":"部分记录"));
        Txt("RateChange",error!=""?"日志中断":t.Comparison);
        Get<TextBlock>("RateChange").Foreground=ColorKit.B(error!=""||!t.Comparable||Math.Abs(t.Change)<.005?"A0B7BF":t.Change<0?accent:"FFC070");
        Get<TextBlock>("RateChange").FontSize=t.Comparable?16:14;
        string half=period==1?"30 分":period==168?"3.5 天":period/2+" h";
        Txt("EarlyCount","前 "+half+"   "+(t.Edge(t.Bars.Length/2)<=t.Since&&t.Earlier.Requests+t.Earlier.Attempts==0?"暂无记录":t.Earlier.Rounds+" 轮 / "+t.Earlier.Requests+" 请求"));
        Txt("LateCount","后 "+half+"   "+t.Later.Rounds+" 轮 / "+t.Later.Requests+" 请求");
        Txt("EarlyRate",t.Earlier.Rate);Txt("LateRate",t.Later.Rate);
        Get<TextBlock>("LateRate").Foreground=Get<TextBlock>("LateCount").Foreground=ColorKit.B(accent);
        Get<TextBlock>("EarlyRate").Foreground=Get<TextBlock>("EarlyCount").Foreground=ColorKit.B(matrix?"ACCBD7":"ABBBEB");
        Txt("CompareNote",!t.Full?"仅展示可读记录":!t.Comparable?"前后各需至少 10 条请求":"按每百条请求的重连轮数比较");
        Txt("FromTime",WhenTrend(t.From));Txt("MidTime",WhenTrend(t.Edge(t.Bars.Length/2)));Txt("ToTime",WhenTrend(t.To));
        bars.Data=t;bars.InvalidateVisual();
        HighlightBin(bars.IsMouseOver?bars.Nearest(Mouse.GetPosition(bars).X):-1);
    }
    internal static string ExportRows(ReconnectSummary t){
        var s=new StringBuilder("开始时间,结束时间,重连轮数,重试次数,请求记录数,每百请求重连轮数,记录覆盖,传输轮数,其中超时轮数,HTTP轮数,其中401轮数,其中403轮数,其中429轮数,其中5xx轮数,其他HTTP轮数,原因未明轮数,回退HTTP次数\r\n");
        for(int i=0;i<t.Bars.Length;i++){
            var b=t.Bars[i];
            s.AppendLine(String.Format(CultureInfo.InvariantCulture,"{0:yyyy-MM-dd HH:mm:ss zzz},{1:yyyy-MM-dd HH:mm:ss zzz},{2},{3},{4},{5},{6},{7},{8},{9},{10},{11},{12},{13},{14},{15},{16}",
                t.Edge(i).ToLocalTime(),t.Edge(i+1).ToLocalTime(),b.Rounds,b.Attempts,b.Requests,b.Requests==0?"":b.PerHundred.ToString("0.##",CultureInfo.InvariantCulture),t.Edge(i)<t.Since?"不完整":"在记录范围内",
                b.TransportRounds,b.TimeoutRounds,b.ServiceRounds,b.AuthRounds,b.ForbiddenRounds,b.LimitedRounds,b.ServerRounds,b.OtherHttpRounds,b.UnknownRounds,b.Fallbacks));
        }
        return s.ToString();
    }
    void ExportTrend(){
        if(trend==null)return;
        var snapshot=trend;
        var dialog=new Microsoft.Win32.SaveFileDialog{FileName="Codex Pulse 重连趋势 "+snapshot.To.ToLocalTime().ToString("yyyyMMdd-HHmmss")+".csv",Filter="CSV 文件|*.csv",DefaultExt=".csv",AddExtension=true,OverwritePrompt=true};
        if(dialog.ShowDialog(this)!=true)return;
        try{
            string archive=System.IO.Path.Combine(System.IO.Path.GetDirectoryName(prefs),"reconnect-v1.csv");
            if(String.Equals(dialog.FileName,archive,StringComparison.OrdinalIgnoreCase)||String.Equals(dialog.FileName,archive+".v1.bak",StringComparison.OrdinalIgnoreCase))
                throw new IOException("不能覆盖监测记录文件。");
            File.WriteAllText(dialog.FileName,ExportRows(snapshot),new UTF8Encoding(true));
            Txt("TrendHint","已导出到 "+dialog.FileName);
        }catch(Exception ex){Txt("TrendHint","导出失败 · "+ex.Message);}
    }
}
}
