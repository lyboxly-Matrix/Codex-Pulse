using System;
using System.Linq;
using System.Collections.Generic;
using System.Globalization;

namespace Pulse {
// A transparent comparison of outdoor playing conditions, not a warning service.
// For a 90-minute session include both overlapping end-of-hour precipitation totals.
internal sealed class MatchWindow {
    public int Start,Rank=3;
    public double Cost;
    public double Chance,Low,High,Gust;
    public bool Dark;
    public string Agreement="";
    public string Reason="预报不全",Detail="";
    public string Color {get{return new[]{"82FFBE","FFDD83","FFAD86","ABC4CA"}[Rank];}}
    public string Grade {get{return new[]{"适合","一般","不建议","待确认"}[Rank];}}
    public string Range {get{return String.Format("{0:00}:00 – {1:00}:30",Start%24,Start%24+1);}}
    static string N(double n){return n.ToString("0.#",CultureInfo.InvariantCulture);}
    public static MatchWindow Evaluate(Period a,int t){
        var m=new MatchWindow{Start=t};
        if(t<0||t+2>=a.time.Length)return m;
        int[] points={t,t+1,t+2};
        int[] periods={t+1,t+2};
        if(points.Any(i=>a.weather_code[i]>=95)){
            m.Rank=2;m.Reason="雷暴风险";m.Cost=10000;m.Detail="有雷暴预报，请改期。听到雷声立即进入安全建筑。";return m;
        }
        if(points.Any(i=>!a.weather_code[i].HasValue||!a.apparent_temperature[i].HasValue||!a.wind_speed_10m[i].HasValue)||
            periods.Any(i=>!a.precipitation_probability[i].HasValue||!a.precipitation[i].HasValue||!a.wind_gusts_10m[i].HasValue))return m;
        double hi=points.Max(i=>a.apparent_temperature[i].Value),lo=points.Min(i=>a.apparent_temperature[i].Value);
        double gust=periods.Max(i=>a.wind_gusts_10m[i].Value),wind=points.Max(i=>a.wind_speed_10m[i].Value);
        double chance=periods.Max(i=>a.precipitation_probability[i].Value),rain=periods.Max(i=>a.precipitation[i].Value);
        bool dark=points.Any(i=>a.is_day[i]!=1);
        bool ice=points.Any(i=>{int? c=a.weather_code[i];return c==56||c==57||(c>=66&&c<=77)||c==85||c==86;});
        bool wet=points.Any(i=>a.weather_code[i]>=51);
        bool fog=points.Any(i=>a.weather_code[i]==45||a.weather_code[i]==48);
        m.Rank=0;m.Reason="少雨微风";
        if(ice||gust>=14||wind>=10||hi>=32||lo<=-5||rain>=1||chance>=70||fog){
            m.Rank=2;
            m.Reason=ice?"雨雪易滑":gust>=14||wind>=10?"风力过大":hi>=32?"体感过热":lo<=-5?"体感严寒":fog?"有雾":rain>=1?"降水明显":"降水概率高";
        }else if(wet||rain>0||chance>=35||gust>=9||wind>=6||hi>=27||lo<5){
            m.Rank=1;
            m.Reason=wet||rain>0?"场地可能湿滑":chance>=35?"可能有雨":gust>=9||wind>=6?"风力偏大":hi>=27?"体感偏热":"体感偏冷";
        }
        m.Low=lo;m.High=hi;m.Chance=chance;m.Gust=gust;m.Dark=dark;
        m.Detail="降水 "+N(chance)+"%  ·  体感 "+N(lo)+"~"+N(hi)+"°  ·  阵风 "+N(gust)+" m/s"+(dark?"  ·  需照明":"");
        m.Cost=chance+rain*30+gust*2+Math.Abs((hi+lo)*.5-16)+(dark?18:0)+(wet?20:0);
        return m;
    }
    // Do not average away lightning or a high-risk outlier. A lone forecast cannot endorse a match.
    public static MatchWindow Compare(WeatherRecord r,int t){
        var votes=r.sources.Where(f=>f!=null).Select(f=>Evaluate(f.hourly,t)).Where(m=>m.Rank!=3).ToArray();
        var storm=votes.FirstOrDefault(v=>v.Reason=="雷暴风险");
        if(storm!=null){
            storm.Agreement=votes.Count(v=>v.Reason=="雷暴风险")+" 家报雷暴";
            return storm;
        }
        if(votes.Length<2)return new MatchWindow{Start=t,Reason="有效预报不足两家",Agreement=votes.Length+" 家可用"};
        var worst=votes.OrderByDescending(v=>v.Rank).ThenByDescending(v=>v.Cost).First();
        var min=votes.Min(v=>v.Chance);var max=votes.Max(v=>v.Chance);
        var match=new MatchWindow{Start=t,Rank=worst.Rank,Reason=worst.Reason,Cost=votes.Average(v=>v.Cost)+.35*(max-min)};
        bool split=votes.Any(v=>v.Rank!=worst.Rank)||max-min>=30;
        match.Agreement=split?votes.Length+" 家有分歧":votes.Length+" 家一致";
        if(split&&match.Rank==0){match.Rank=1;match.Reason="降水预报分歧";}
        match.Detail="降水 "+(min==max?"":N(min)+"–")+N(max)+"%  ·  体感 "+N(votes.Min(v=>v.Low))+"~"+N(votes.Max(v=>v.High))+
            "°  ·  阵风 ≤"+N(votes.Max(v=>v.Gust))+" m/s"+(votes.Any(v=>v.Dark)?"  ·  需照明":"");
        return match;
    }
    public static MatchWindow Best(WeatherRecord r,int day,DateTime now){
        Forecast d=r.data;
        int earliest=day*24+6;
        int next=(int)Math.Ceiling((now-d.Stamp().Date).TotalHours);
        return Enumerable.Range(earliest,16).Where(t=>t>=next)
            .Select(t=>Compare(r,t)).OrderBy(m=>m.Rank).ThenBy(m=>m.Cost).FirstOrDefault();
    }
}
}
