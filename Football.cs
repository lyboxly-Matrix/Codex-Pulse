using System;
using System.Linq;
using System.Globalization;

namespace Pulse {
// A transparent comparison of outdoor playing conditions, not a warning service.
// For a 90-minute session include both overlapping end-of-hour precipitation totals.
internal sealed class MatchWindow {
    // Outdoor comfort cutoffs, shared with the weather reminder. Not clinical limits.
    public const double Cold=-5, Cool=5, Warm=27, Hot=32;
    public int Start,Rank=3;
    public double Cost;
    public double Chance,Low,High,Gust;
    public double? BeforeRain;
    public bool Dark,Complete;
    public string Agreement="";
    public string Reason="预报不全",Detail="";
    public string Color {get{return new[]{"82FFBE","FFDD83","FFAD86","ABC4CA"}[Rank];}}
    public string Grade {get{return new[]{"适合","一般","不建议","待确认"}[Rank];}}
    public string Range {get{return String.Format("{0:00}:00 – {1:00}:30",Start%24,Start%24+1);}}
    static string N(double n){return n.ToString("0.#",CultureInfo.InvariantCulture);}
    static T? Point<T>(T?[] input,int i) where T:struct {
        return input!=null&&i>=0&&i<input.Length?input[i]:null;
    }
    static string Before(double? mm,bool multiple){
        return mm>=1?"  ·  赛前 3h "+(multiple?"最高 ":"")+N(mm.Value)+" mm":"";
    }
    public static MatchWindow Evaluate(Period a,int t){
        var m=new MatchWindow{Start=t};
        if(a==null||a.time==null||t<0||t>=a.time.Length-2)return m;
        bool ice=false,wet=false,fog=false,dark=false,complete=true;
        double lo=Double.MaxValue,hi=Double.MinValue,wind=0,gust=0,chance=0,rain=0;
        for(int i=t;i<=t+2;i++){
            int? c=Point(a.weather_code,i);
            if(c>=95){
                m.Rank=2;m.Reason="雷暴风险";m.Cost=10000;m.Detail="有雷暴预报，请改期。听到雷声立即进入安全建筑。";return m;
            }
            var temp=Point(a.apparent_temperature,i);var speed=Point(a.wind_speed_10m,i);
            if(!c.HasValue||!temp.HasValue||!speed.HasValue)complete=false;
            if(temp.HasValue){lo=Math.Min(lo,temp.Value);hi=Math.Max(hi,temp.Value);}
            if(speed.HasValue)wind=Math.Max(wind,speed.Value);
            ice|=c==56||c==57||(c>=66&&c<=77)||c==85||c==86;
            wet|=c>=51;fog|=c==45||c==48;dark|=Point(a.is_day,i)!=1;
            if(i==t+2)continue;
            var g=a.Gust(i);var p=a.Chance(i);var mm=a.Rain(i);
            if(!g.HasValue||!p.HasValue||!mm.HasValue)complete=false;
            if(g.HasValue)gust=Math.Max(gust,g.Value);
            if(p.HasValue)chance=Math.Max(chance,p.Value);
            if(mm.HasValue)rain=Math.Max(rain,mm.Value);
        }
        // Missing observations neither establish a dry field nor permit a
        // reassuring grade. A known high-risk value remains informative.
        m.BeforeRain=a.Rain(t-3)+a.Rain(t-2)+a.Rain(t-1);
        if(m.BeforeRain.HasValue)m.BeforeRain=Math.Round(m.BeforeRain.Value,6);
        m.Complete=complete;
        m.Rank=0;m.Reason="少雨微风";
        if(ice||gust>=14||wind>=10||hi>=Hot||lo<=Cold||rain>=1||chance>=70||fog){
            m.Rank=2;
            m.Reason=ice?"雨雪易滑":gust>=14||wind>=10?"风力过大":hi>=Hot?"体感过热":lo<=Cold?"体感严寒":fog?"有雾":rain>=1?"降水明显":"降水概率高";
            if(!complete){m.Cost=9000;m.Detail="已有不利预报，其他指标不全";return m;}
        }else if(!complete){
            m.Rank=3;m.Reason="预报不全";return m;
        }else if(wet||rain>0||chance>=35||gust>=9||wind>=6||hi>=Warm||lo<Cool){
            m.Rank=1;
            m.Reason=wet||rain>0?"场地可能湿滑":chance>=35?"可能有雨":gust>=9||wind>=6?"风力偏大":hi>=Warm?"体感偏热":"体感偏冷";
        }else if(m.BeforeRain>=1){
            m.Rank=1;m.Reason="雨后可能湿滑";
        }
        m.Low=lo;m.High=hi;m.Chance=chance;m.Gust=gust;m.Dark=dark;
        m.Detail="降水 "+N(chance)+"%  ·  体感 "+N(lo)+"~"+N(hi)+"°  ·  阵风 "+N(gust)+" m/s"+Before(m.BeforeRain,false)+(dark?"  ·  需照明":"");
        m.Cost=chance+rain*30+gust*2+wind+Math.Abs((hi+lo)*.5-16)+(dark?18:0)+(wet?20:0)+
            (m.BeforeRain>=1?Math.Min(30,m.BeforeRain.Value*8):0);
        return m;
    }
    // Do not average away lightning or a high-risk outlier. A lone forecast cannot endorse a match.
    public static MatchWindow Compare(WeatherRecord r,int t){
        var all=r.sources.Where(f=>f!=null).Select(f=>Evaluate(f.hourly,t)).ToArray();
        var storm=all.FirstOrDefault(v=>v.Reason=="雷暴风险");
        if(storm!=null){
            storm.Agreement=all.Count(v=>v.Reason=="雷暴风险")+" 家报雷暴";
            return storm;
        }
        var votes=all.Where(m=>m.Complete).ToArray();
        var risk=all.FirstOrDefault(m=>m.Rank==2);
        if(risk!=null&&(votes.Length<2||!votes.Any(m=>m.Rank==2))){
            risk.Agreement=votes.Length<2?"完整预报不足":"部分指标缺测";
            return risk;
        }
        if(votes.Length<2)return new MatchWindow{Start=t,Reason="有效预报不足两家",Agreement=votes.Length+" 家可用"};
        var worst=votes.OrderByDescending(v=>v.Rank).ThenByDescending(v=>v.Cost).First();
        var min=votes.Min(v=>v.Chance);var max=votes.Max(v=>v.Chance);
        var match=new MatchWindow{Start=t,Rank=worst.Rank,Reason=worst.Reason,Cost=votes.Average(v=>v.Cost)+.35*(max-min),
            Complete=true,Chance=max,Low=votes.Min(v=>v.Low),High=votes.Max(v=>v.High),Gust=votes.Max(v=>v.Gust),
            Dark=votes.Any(v=>v.Dark),BeforeRain=votes.Max(v=>v.BeforeRain)};
        bool split=votes.Any(v=>v.Rank!=worst.Rank)||max-min>=30;
        match.Agreement=split?votes.Length+" 家有分歧":votes.Length+" 家一致";
        if(split&&match.Rank==0){match.Rank=1;match.Reason="降水预报分歧";}
        match.Detail="降水 "+(min==max?"":N(min)+"–")+N(max)+"%  ·  体感 "+N(match.Low)+"~"+N(match.High)+
            "°  ·  阵风 ≤"+N(match.Gust)+" m/s"+Before(match.BeforeRain,true)+(match.Dark?"  ·  需照明":"");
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

// Only the visible kickoff needs a reminder. Keep it separate from the match ranking.
internal sealed class HeartAdvice {
    public readonly string Summary,Detail,Color;
    HeartAdvice(string summary,string detail,string color="93DAC6"){
        Summary=summary;Detail=detail;Color=color;
    }
    public static HeartAdvice For(WeatherRecord record,MatchWindow game,bool fresh){
        if(!fresh||game==null)
            return new HeartAdvice("查看运动前注意事项",fresh?"今天没有可选场次，请选择其他日期。":"暂无有效预报，无法判断场次的冷热影响。","ABC4CA");
        if(game.Reason=="雷暴风险")
            return new HeartAdvice("雷暴风险，取消露天场次","听到雷声立即停踢，进入安全建筑。","FFAD86");

        // Keep a known extreme from a model missing another field (e.g. gust).
        // Never interpret an unpopulated MatchWindow.Low or High as 0 degrees.
        double? lo=null,hi=null;
        foreach(var f in record.sources){
            if(f==null||f.hourly==null)continue;
            var values=f.hourly.apparent_temperature;
            if(values==null)continue;
            for(int i=game.Start;i<=game.Start+2&&i<values.Length;i++){
                var value=values[i];
                if(!value.HasValue)continue;
                if(!lo.HasValue||value<lo)lo=value;
                if(!hi.HasValue||value>hi)hi=value;
            }
        }
        if(lo<MatchWindow.Cool&&hi>=MatchWindow.Warm)
            return new HeartAdvice("冷热预报分歧大，建议改期","各模式或时段的体感温度相差很大，暂缓高强度运动，待预报稳定后再选时。","FFAD86");
        if(lo<=MatchWindow.Cold)
            return new HeartAdvice("严寒，建议改期","寒冷可能增加心脏负担。避开严寒时段，尤其要避免突然剧烈运动。","FFAD86");
        if(hi>=MatchWindow.Hot)
            return new HeartAdvice("酷热，建议改期","高温会加重心脏负担。避开炎热时段，改选较凉爽的时间。","FFAD86");
        if(game.Rank==2){
            if(lo<MatchWindow.Cool)
                return new HeartAdvice("偏冷，建议改期并注意保暖","冷空气可能加重心脏负担。本场还有其他不利天气，建议改期。","FFAD86");
            if(hi>=MatchWindow.Warm)
                return new HeartAdvice("偏热，建议改期并注意防暑","炎热时心脏负担可能加重。本场还有其他不利天气，建议改期。","FFAD86");
            return new HeartAdvice("不宜开踢，建议改期","本场有不利天气。请另选时段，避免在恶劣天气下剧烈运动。","FFAD86");
        }
        if(!game.Complete||!lo.HasValue||!hi.HasValue)
            return new HeartAdvice("预报不足，暂不判断","缺少完整的场次预报，请更新天气后再选时。","ABC4CA");
        // Use the same complete models and range shown on the football strip for comfort.
        if(game.Low<MatchWindow.Cool)
            return new HeartAdvice("偏冷 · 充分热身，避免突然冲刺","冷空气可能加重心脏负担。注意防风保暖，先慢走、慢跑，再逐步增加强度。","FFDD83");
        if(game.High>=MatchWindow.Warm)
            return new HeartAdvice("偏热 · 降低强度，增加休息","炎热时心脏负担可能加重。优先选凉爽时段，缩短连续上场时间，在阴凉处休息并适时补水。","FFDD83");
        return new HeartAdvice("循序热身，胸闷立即停踢","先从低强度活动开始，逐步提速。身体不适时不要勉强上场。");
    }
}
}
