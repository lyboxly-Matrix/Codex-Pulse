using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.Http;
using System.Threading.Tasks;
using System.Web.Script.Serialization;

namespace Pulse {
internal sealed class MarketPoint {
    public readonly DateTime At;
    public readonly double Value;
    public MarketPoint(DateTime at,double value){At=at;Value=value;}
}

// A single interval for every row, including when a market was closed or the
// feeds have different sampling rates. Never infer time from an array index.
internal sealed class MarketAxis {
    public const int Detail=4;
    public static bool IsIntraday(int period){return period==0||period==Detail;}
    public bool Intraday {get{return IsIntraday(Period);}}
    public readonly int Period;
    public readonly DateTime Start,End;
    public MarketAxis(int period,DateTime end){
        Period=period;
        End=Intraday?end:end.Date;
        Start=period==Detail?End.AddHours(-3):period==0?End.AddDays(-1):period==1?End.AddDays(-7):period==2?End.AddMonths(-1):End.AddYears(-1);
    }
    public double Fraction(DateTime at){return (at-Start).TotalSeconds/(End-Start).TotalSeconds;}
    public DateTime At(double fraction){
        return Start.AddTicks((long)Math.Round((End-Start).Ticks*Math.Max(0,Math.Min(1,fraction))));
    }
    public DateTime Tick(int i){
        var d=At(i/4.0);
        return Intraday?d:d.AddHours(12).Date;
    }
    public bool Contains(MarketPoint p){return p.At>=Start&&p.At<=End;}
    // Report only a bounded gap in the supplied bars. A trailing delay is
    // not evidence of a scheduled pause, and DST changes the hour in Beijing.
    public string SpotGap(MarketPoint[] points,DateTime cursor){
        if(!Intraday)return null;
        int next=Array.FindIndex(points,p=>p.At>cursor);
        if(next<=0)return null;
        var from=points[next-1].At.AddMinutes(5);
        var until=points[next].At;
        if(cursor<from||until-from!=TimeSpan.FromHours(1))return null;
        return "暂停报价  "+from.ToString("HH:mm")+"–"+until.ToString("HH:mm");
    }
    public int Nearest(MarketPoint[] points,DateTime cursor){
        if(points.Length==0)return -1;
        int lo=0,hi=points.Length-1;
        while(lo<hi){
            int mid=(lo+hi)/2;
            if(points[mid].At<cursor)lo=mid+1;else hi=mid;
        }
        if(lo>0&&cursor-points[lo-1].At<points[lo].At-cursor)lo--;
        var distance=(points[lo].At-cursor).Duration();
        return distance<=(Intraday?TimeSpan.FromMinutes(2.5):TimeSpan.FromHours(12))?lo:-1;
    }
}

internal sealed class MarketSeries {
    public MarketPoint[] Points=new MarketPoint[0];
    public MarketPoint[] Closes=new MarketPoint[0];
    public MarketPoint Latest,Reference;
    public bool DailyOnly,Partial;
    public DateTime TradeDate;
}

internal sealed class MarketFeed {
    static readonly HttpClient http=new HttpClient(new HttpClientHandler {
        AutomaticDecompression=DecompressionMethods.GZip,UseCookies=false,
        SslProtocols=System.Security.Authentication.SslProtocols.Tls12
    }){Timeout=TimeSpan.FromSeconds(12),MaxResponseContentBufferSize=1024*1024};
    static readonly CultureInfo inv=CultureInfo.InvariantCulture;
    static readonly DateTime epoch=new DateTime(1970,1,1,8,0,0);
    readonly int index;
    readonly TimeZoneInfo eastern=TimeZoneInfo.FindSystemTimeZoneById("Eastern Standard Time");
    readonly string symbol;
    MarketPoint[] minutes=new MarketPoint[0],daily=new MarketPoint[0];
    DateTime historyDue,backfillDue,backfillSession;
    public bool MinuteFailed,HistoryFailed,BackfillFailed;
    static readonly string[] symbols={"Au99.99","XAUUSD.OTC","DXY.OTC","US10YR.OTC"};
    static readonly string[] types={"","commodity","forex","bond"};
    public MarketFeed(int i){index=i;symbol=symbols[i];}
    public static DateTime Beijing {get{return DateTime.UtcNow.AddHours(8);}}
    static double Price(object obj){
        double v;
        return double.TryParse(Convert.ToString(obj,inv),NumberStyles.Float,inv,out v)&&v>0&&v<1000000?v:0;
    }
    // Keep trade dates distinct from the Beijing timestamps shown on the intraday axis.
    internal DateTime Session(DateTime at){
        DateTime date;
        if(index==0)date=at.Date.AddDays(at.Hour>=20?1:0);
        else {
            var ny=TimeZoneInfo.ConvertTimeFromUtc(DateTime.SpecifyKind(at.AddHours(-8),DateTimeKind.Utc),
                eastern);
            date=ny.Date.AddDays(ny.Hour>=17?1:0);
            if(ny.DayOfWeek==DayOfWeek.Friday&&ny.Hour>=17)date=ny.Date;
        }
        while(date.DayOfWeek==DayOfWeek.Saturday||date.DayOfWeek==DayOfWeek.Sunday)date=date.AddDays(1);
        return date;
    }
    sealed class Gold {
        public string heyue{get;set;} public string delaystr{get;set;}
        public string[] times{get;set;} public object[] data{get;set;} public object[][] time{get;set;}
    }
    sealed class GoldHistory {
        public int rc{get;set;} public Body data{get;set;}
        public sealed class Body {
            public string code{get;set;} public int market{get;set;} public string[] trends{get;set;}
        }
    }
    internal static bool GoldOpen(DateTime at){
        var day=at.DayOfWeek;
        int m=at.Hour*60+at.Minute;
        if(m<=150)return day!=DayOfWeek.Sunday&&day!=DayOfWeek.Monday;
        return day!=DayOfWeek.Saturday&&day!=DayOfWeek.Sunday&&((m>=540&&m<=930)||m>=1200);
    }
    internal static MarketPoint[] ParseGoldHistory(string json,DateTime now){
        var q=new JavaScriptSerializer().Deserialize<GoldHistory>(json);
        if(q==null||q.rc!=0||q.data==null||q.data.market!=118||q.data.code!="AU9999"||q.data.trends==null)
            throw new InvalidDataException();
        var rows=new SortedDictionary<DateTime,double>();
        foreach(string line in q.data.trends){
            if(String.IsNullOrEmpty(line))continue;
            var cells=line.Split(',');
            DateTime at;
            if(cells.Length<3||!DateTime.TryParseExact(cells[0],"yyyy-MM-dd HH:mm",inv,DateTimeStyles.None,out at)
                ||at>now||!GoldOpen(at))continue;
            double close=Price(cells[2]);
            if(close>0)rows[at]=close;
        }
        if(rows.Count==0)throw new InvalidDataException();
        return rows.Select(r=>new MarketPoint(r.Key,r.Value)).ToArray();
    }
    sealed class Quote {
        public int code{get;set;} public Body data{get;set;}
        public sealed class Body {
            public string[] fields{get;set;}
            public Dictionary<string,Lines> candle{get;set;}
        }
        public sealed class Lines {public object[][] lines{get;set;} public string securities_type{get;set;}}
    }
    // Au99.99 labels the whole session with its trading date. Monday's night
    // session runs from Friday evening into Saturday, followed by Monday's day session.
    static DateTime GoldTime(DateTime tradeDate,TimeSpan clock){
        if(clock.Hours>=20||clock.Hours<3){
            var evening=tradeDate.AddDays(tradeDate.DayOfWeek==DayOfWeek.Monday?-3:-1);
            return evening.AddDays(clock.Hours<3?1:0)+clock;
        }
        return tradeDate+clock;
    }
    internal MarketPoint[] Parse(string json,bool dayBars){return ParseAt(json,dayBars,Beijing);}
    internal MarketPoint[] ParseAt(string json,bool dayBars,DateTime now){
        var js=new JavaScriptSerializer();
        var rows=new SortedDictionary<DateTime,double>();
        if(index==0){
            var gold=js.Deserialize<Gold>(json);
            if(dayBars){
                foreach(var row in gold.time){
                    DateTime date;
                    if(row==null||row.Length<3||!DateTime.TryParseExact(row[0] as string,"yyyy-MM-dd",inv,DateTimeStyles.None,out date))continue;
                    double close=Price(row[2]);
                    if(close>0&&date<=now.Date)rows[date]=close;
                }
            }else{
                DateTime stamp;
                if(gold.heyue!=symbol||!DateTime.TryParseExact(gold.delaystr,"yyyy年M月d日 H:mm:ss",inv,DateTimeStyles.AllowWhiteSpaces,out stamp)
                    ||gold.times==null||gold.data==null||gold.times.Length!=gold.data.Length)throw new InvalidDataException();
                DateTime cutoff=GoldTime(stamp.Date,stamp.TimeOfDay);
                if(cutoff>now.AddMinutes(3))throw new InvalidDataException();
                // The exchange pre-fills the rest of the day. Never chart those placeholders.
                for(int i=0;i<gold.times.Length;i++){
                    TimeSpan time;
                    if(!TimeSpan.TryParseExact(gold.times[i],@"hh\:mm",inv,out time))continue;
                    var at=GoldTime(stamp.Date,time);
                    if(at>cutoff||at>now||!GoldOpen(at))continue;
                    double v=Price(gold.data[i]);
                    if(v>0)rows[at]=v;
                }
            }
        }else{
            var q=js.Deserialize<Quote>(json);
            Quote.Lines bars;
            if(q.code!=20000||!q.data.candle.TryGetValue(symbol,out bars)||bars.securities_type!=types[index])throw new InvalidDataException();
            int t=Array.IndexOf(q.data.fields,"tick_at"),c=Array.IndexOf(q.data.fields,"close_px");
            if(t<0||c<0)throw new InvalidDataException();
            foreach(var row in bars.lines){
                if(row==null||row.Length<=Math.Max(t,c))continue;
                var at=epoch.AddSeconds(Convert.ToInt64(row[t],inv));
                if(dayBars)at=at.Date;
                double v=Price(row[c]);
                if(v>0&&at<=(dayBars?now.Date:now))rows[at]=v;
            }
        }
        if(rows.Count<(dayBars?2:1))throw new InvalidDataException();
        return rows.Select(r=>new MarketPoint(r.Key,r.Value)).ToArray();
    }
    async Task<MarketPoint[]> Fetch(bool dayBars,bool backfill){
        bool post=index==0&&dayBars;
        string url=backfill?"https://push2his.eastmoney.com/api/qt/stock/trends2/get?secid=118.AU9999&ndays=2&iscr=0&fields1=f1,f2,f3,f4,f5,f6,f7,f8,f9,f10,f11,f12,f13&fields2=f51,f52,f53":
            index==0?"https://www.sge.com.cn/graph/"+(post?"Dailyhq":"quotations?instid=Au99.99"):
            "https://api-ddc-wscn.awtmt.com/market/kline?prod_code="+symbol+"&tick_count=310&period_type="+(dayBars?"86400":"300")+"&fields=tick_at,close_px";
        using(var req=new HttpRequestMessage(post?HttpMethod.Post:HttpMethod.Get,url)){
            req.Headers.UserAgent.ParseAdd("Mozilla/5.0 (Windows NT 10.0; Win64; x64)");
            if(backfill)req.Headers.Referrer=new Uri("https://quote.eastmoney.com/globalfuture/AU9999.html");
            if(post)req.Content=new StringContent("instid=Au99.99",System.Text.Encoding.UTF8,"application/x-www-form-urlencoded");
            using(var res=await http.SendAsync(req).ConfigureAwait(false)){
                res.EnsureSuccessStatusCode();
                var json=await res.Content.ReadAsStringAsync().ConfigureAwait(false);
                return backfill?ParseGoldHistory(json,Beijing):Parse(json,dayBars);
            }
        }
    }
    async Task<MarketPoint[]> TryFetch(bool dayBars,bool backfill=false){
        try{return await Fetch(dayBars,backfill).ConfigureAwait(false);}catch(Exception){return null;}
    }
    public async Task Refresh(bool force){
        var recent=TryFetch(false);
        var history=force||Beijing>=historyDue?TryFetch(true):null;
        var ticks=await recent;
        if(history==null&&ticks!=null&&(minutes.Length==0||Session(ticks.Last().At)!=Session(minutes.Last().At)))history=TryFetch(true);
        var past=index==0&&ticks!=null&&(force||ticks[0].At!=backfillSession||Beijing>=backfillDue)
            ?TryFetch(false,true):null;
        if(history!=null){
            var bars=await history;
            HistoryFailed=bars==null;
            if(bars!=null){daily=bars;historyDue=Beijing.AddMinutes(30);}
            else historyDue=Beijing.AddMinutes(3);
        }
        MinuteFailed=ticks==null;
        if(ticks!=null)minutes=index==0?MergeGold(minutes,ticks):ticks;
        if(past!=null){
            var older=await past;
            backfillSession=ticks[0].At;
            BackfillFailed=older==null||older[0].At>=backfillSession;
            backfillDue=Beijing.AddMinutes(BackfillFailed?3:30);
            if(!BackfillFailed)minutes=BackfillGold(minutes,older,backfillSession);
        }
    }
    internal static MarketPoint[] BackfillGold(MarketPoint[] official,MarketPoint[] older,DateTime sessionStart){
        // Never replace a cached exchange quote or extend past the delayed SGE cutoff.
        var start=official.Last().At.AddDays(-1);
        var extra=older.Where(p=>p.At>=start&&p.At<sessionStart);
        return official.Concat(extra).Where(p=>p.At>=start).GroupBy(p=>p.At)
            .Select(g=>g.First()).OrderBy(p=>p.At).ToArray();
    }
    internal static MarketPoint[] MergeGold(MarketPoint[] old,MarketPoint[] current){
        // The exchange returns only the active trading date. Retain the previous
        // session's actual observations across a 20:00 rollover in this process.
        if(old.Length==0)return current;
        if(current.Last().At<old.Last().At)return old;
        var start=current.Last().At.AddDays(-1);
        return old.Where(p=>p.At>=start&&p.At<current[0].At).Concat(current).ToArray();
    }
    public DateTime AxisEnd(int period){
        var tick=minutes.LastOrDefault();
        if(MarketAxis.IsIntraday(period))return tick==null?DateTime.MinValue:tick.At;
        DateTime date=tick==null?DateTime.MinValue:Session(tick.At);
        return daily.Length>0&&daily.Last().At>date?daily.Last().At:date;
    }
    public MarketSeries Range(MarketAxis axis){return Range(axis,minutes,daily);}
    internal MarketSeries Range(MarketAxis axis,MarketPoint[] minutes,MarketPoint[] daily){
        var chart=new MarketSeries();
        var last=minutes.LastOrDefault();
        if(last==null&&daily.Length==0)return chart;
        var date=last==null?DateTime.MinValue:Session(last.At);
        if(daily.Length>0&&daily.Last().At>date){
            chart.DailyOnly=true;last=daily.Last();date=last.At;
        }
        chart.Latest=last;chart.TradeDate=date;
        var previous=daily.Where(p=>p.At<date).ToList();
        if(axis.Intraday){
            chart.Reference=previous.LastOrDefault();
            chart.Points=minutes.Where(axis.Contains).ToArray();
            if(index==0&&chart.Points.Length==0&&daily.Length>=2)
                chart.Closes=daily.Skip(Math.Max(0,daily.Length-5)).ToArray();
        }else{
            var cutoff=axis.Start;
            var start=previous.LastOrDefault(p=>p.At<=cutoff);
            chart.Partial=date<=cutoff||start==null||start.At<cutoff.AddDays(-12);
            if(!chart.Partial)chart.Reference=start;
            previous.Add(new MarketPoint(date,last.Value));
            chart.Points=previous.Where(axis.Contains).ToArray();
        }
        return chart;
    }
}
}
