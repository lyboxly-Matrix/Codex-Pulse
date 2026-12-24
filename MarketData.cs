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

internal sealed class MarketSeries {
    public MarketPoint[] Points=new MarketPoint[0];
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
    DateTime historyDue;
    public bool MinuteFailed,HistoryFailed;
    public MarketFeed(int i){index=i;symbol=new[]{"Au99.99","DXY.OTC","US10YR.OTC"}[i];}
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
    sealed class Quote {
        public int code{get;set;} public Body data{get;set;}
        public sealed class Body {
            public string[] fields{get;set;}
            public Dictionary<string,Lines> candle{get;set;}
        }
        public sealed class Lines {public object[][] lines{get;set;} public string securities_type{get;set;}}
    }
    internal MarketPoint[] Parse(string json,bool dayBars){
        var js=new JavaScriptSerializer();
        var rows=new SortedDictionary<DateTime,double>();
        var now=Beijing;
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
                    ||stamp>now.AddMinutes(3)||gold.times.Length!=gold.data.Length)throw new InvalidDataException();
                // The exchange pre-fills the rest of the day. Never chart those placeholders.
                var evening=stamp.Hour>=20?stamp.Date:stamp.Date.AddDays(-1);
                for(int i=0;i<gold.times.Length;i++){
                    TimeSpan time;
                    if(!TimeSpan.TryParseExact(gold.times[i],@"hh\:mm",inv,out time))continue;
                    var at=evening.AddDays(time.Hours<20?1:0)+time;
                    if(at>stamp)continue;
                    double v=Price(gold.data[i]);
                    if(v>0)rows[at]=v;
                }
            }
        }else{
            var q=js.Deserialize<Quote>(json);
            Quote.Lines bars;
            if(q.code!=20000||!q.data.candle.TryGetValue(symbol,out bars)||bars.securities_type!=(index==1?"forex":"bond"))throw new InvalidDataException();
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
    async Task<MarketPoint[]> Fetch(bool dayBars){
        bool post=index==0&&dayBars;
        string url=index==0?"https://www.sge.com.cn/graph/"+(post?"Dailyhq":"quotations?instid=Au99.99"):
            "https://api-ddc-wscn.awtmt.com/market/kline?prod_code="+symbol+"&tick_count=310&period_type="+(dayBars?"86400":"300")+"&fields=tick_at,close_px";
        using(var req=new HttpRequestMessage(post?HttpMethod.Post:HttpMethod.Get,url)){
            req.Headers.UserAgent.ParseAdd("Mozilla/5.0 (Windows NT 10.0; Win64; x64)");
            if(post)req.Content=new StringContent("instid=Au99.99",System.Text.Encoding.UTF8,"application/x-www-form-urlencoded");
            using(var res=await http.SendAsync(req).ConfigureAwait(false)){
                res.EnsureSuccessStatusCode();
                return Parse(await res.Content.ReadAsStringAsync().ConfigureAwait(false),dayBars);
            }
        }
    }
    async Task<MarketPoint[]> TryFetch(bool dayBars){
        try{return await Fetch(dayBars).ConfigureAwait(false);}catch(Exception){return null;}
    }
    public async Task Refresh(bool force){
        var recent=TryFetch(false);
        var history=force||Beijing>=historyDue?TryFetch(true):null;
        var ticks=await recent;
        if(history==null&&ticks!=null&&(minutes.Length==0||Session(ticks.Last().At)!=Session(minutes.Last().At)))history=TryFetch(true);
        if(history!=null){
            var bars=await history;
            HistoryFailed=bars==null;
            if(bars!=null){daily=bars;historyDue=Beijing.AddMinutes(30);}
            else historyDue=Beijing.AddMinutes(3);
        }
        MinuteFailed=ticks==null;
        if(ticks!=null)minutes=ticks;
    }
    public MarketSeries Range(int period){
        var chart=new MarketSeries();
        var last=minutes.LastOrDefault();
        if(last==null&&daily.Length==0)return chart;
        var date=last==null?DateTime.MinValue:Session(last.At);
        if(daily.Length>0&&daily.Last().At>date){
            chart.DailyOnly=true;last=daily.Last();date=last.At;
        }
        chart.Latest=last;chart.TradeDate=date;
        var previous=daily.Where(p=>p.At<date).ToList();
        if(period==0){
            chart.Reference=previous.LastOrDefault();
            if(!chart.DailyOnly)chart.Points=minutes.Where(p=>Session(p.At)==date).ToArray();
        }else{
            var cutoff=period==1?date.AddDays(-7):period==2?date.AddMonths(-1):date.AddYears(-1);
            var start=previous.LastOrDefault(p=>p.At<=cutoff);
            chart.Partial=start==null||start.At<cutoff.AddDays(-12);
            if(!chart.Partial)chart.Reference=start;
            previous.Add(new MarketPoint(date,last.Value));
            chart.Points=previous.Where(p=>p.At>cutoff||p==chart.Reference).ToArray();
        }
        return chart;
    }
}
}
