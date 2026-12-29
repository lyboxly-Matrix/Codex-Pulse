using System;
using System.IO;
using System.Linq;
using System.Web.Script.Serialization;
namespace Pulse {
class WeatherTests {
    static int cases;
    static void Check(bool pass,string name){
        if(!pass)throw new Exception(name);
        cases++;
    }
    static T?[] Filled<T>(T value,int count=Forecast.Days*24) where T:struct {
        return Enumerable.Repeat((T?)value,count).ToArray();
    }
    static Forecast Model(string stamp){
        DateTime start=new DateTime(2026,12,31);
        var f=new Forecast{
            utc_offset_seconds=28800,current=new NowData{time="2026-12-31T"+stamp,temperature_2m=16,weather_code=0},
            hourly=new Period{time=Enumerable.Range(0,Forecast.Days*24).Select(i=>start.AddHours(i).ToString("yyyy-MM-dd'T'HH:00")).ToArray(),
                weather_code=Filled(0),temperature_2m=Filled(16.0),apparent_temperature=Filled(16.0),
                wind_speed_10m=Filled(2.0),wind_gusts_10m=Filled(5.0),wind_direction_10m=Filled(90.0),
                precipitation_probability=Filled(10.0),precipitation=Filled(0.0),is_day=Filled(1)},
            daily=new Period{time=Enumerable.Range(0,Forecast.Days).Select(i=>start.AddDays(i).ToString("yyyy-MM-dd")).ToArray(),
                temperature_2m_min=Filled(13.0,Forecast.Days),temperature_2m_max=Filled(19.0,Forecast.Days),weather_code=Filled(0,Forecast.Days)}
        };
        f.Validate();
        return f;
    }
    static WeatherRecord All(params Forecast[] models){return WeatherService.Align(WeatherService.Wuxi(),models);}
    public static int RunAll(){
        try{Run();return 0;}
        catch(Exception ex){Console.Error.WriteLine("Case "+(cases+1)+": "+ex.GetType().Name+" "+ex.Message);return 1;}
    }
    static void CheckHeart(){
        var a=Model("17:15");var b=Model("17:15");var c=Model("17:15");
        var r=All(a,b,c);
        Func<int,string> summary=i=>HeartAdvice.For(r,MatchWindow.Compare(r,i),true).Summary;
        var temp=c.hourly.apparent_temperature;
        temp[20]=5;
        Check(summary(18).Contains("热身")&&!summary(18).Contains("偏冷"),"comfort threshold");
        temp[20]=2.7;
        Check(summary(18).Contains("偏冷")&&!summary(17).Contains("偏冷"),"last endpoint only in 90 min window");
        a.hourly.precipitation[19]=1.5;
        Check(summary(18).Contains("偏冷")&&summary(18).Contains("改期"),"cold rain still advises postponement");
        a.hourly.precipitation[19]=0;
        Check(!HeartAdvice.For(r,MatchWindow.Compare(r,18),false).Summary.Contains("偏冷"),"ignore stale cold");
        Check(HeartAdvice.For(null,null,false).Detail.Contains("暂无")&&HeartAdvice.For(r,null,true).Detail.Contains("其他日期"),"no data / no kickoff");
        temp[20]=-5;
        Check(summary(18).Contains("严寒"),"cold extreme in only one model");
        temp[20]=27;
        Check(summary(18).Contains("偏热"),"warm threshold");
        temp[20]=32;
        c.hourly.wind_gusts_10m=null;
        Check(summary(18).Contains("酷热"),"known heat without gust reading");
        a.hourly.apparent_temperature[19]=2;
        Check(summary(18).Contains("分歧"),"conflicting temperature forecasts");
        c.hourly.weather_code[20]=95;
        Check(summary(18).Contains("雷暴"),"storm overrides heat advice");
        b.hourly.apparent_temperature=null;
        Check(summary(26).Contains("不足"),"no cold implied by missing data");
    }
    static void Run(){
        CheckHeart();
        var a=Model("17:15");var b=Model("17:15");var c=Model("17:15");
        var h=a.hourly;
        Check(MatchWindow.Evaluate(h,18).Rank==0,"dry");
        h.precipitation[19]=1;h.precipitation_probability[19]=87;
        Check(h.Rain(18)==1&&h.Chance(18)==87&&h.Rain(17)==0,"forward interval");
        Check(MatchWindow.Evaluate(h,18).Rank==2,"rain from kickoff");
        Check(MatchWindow.Evaluate(h,17).Rank==2,"rain second interval");
        Check(MatchWindow.Evaluate(h,16).Rank==0,"later rain excluded");
        Check(MatchWindow.Evaluate(h,19).Rank==1&&MatchWindow.Evaluate(h,19).Reason.Contains("雨后"),"rain prior");
        Check(MatchWindow.Evaluate(h,21).BeforeRain==1&&MatchWindow.Evaluate(h,22).BeforeRain==0,"3h boundary");
        Check(MatchWindow.Compare(All(a,b,c),19).Rank==1,"wet minority");
        Check(MatchWindow.Compare(All(a,b,c),19).Detail.Contains("赛前"),"wet explanation");
        Check(h.Rain(119)==0&&h.Rain(167)==null&&h.Chance(-1)==null,"precipitation across days five and six and end of week");
        h.precipitation[24]=0.3;
        Check(h.Rain(23)==0.3&&MatchWindow.Evaluate(h,23).Rank==1,"cross midnight");
        h.precipitation[25]=0.5;h.precipitation[26]=0.2;
        Check(MatchWindow.Evaluate(h,26).Rank==1,"wet across midnight");
        h.precipitation[26]=null;
        Check(!MatchWindow.Evaluate(h,26).BeforeRain.HasValue,"partial history");
        h.precipitation[24]=0.7;h.precipitation[25]=0.2;h.precipitation[26]=0.1;
        Check(MatchWindow.Evaluate(h,26).Rank==1,"wet threshold with binary rounding");
        h.wind_gusts_10m=null;h.precipitation_probability[33]=-1;h.wind_speed_10m[34]=Double.NaN;a.Validate();
        Check(!h.Chance(32).HasValue&&!h.wind_speed_10m[34].HasValue,"invalid readings");
        Check(MatchWindow.Evaluate(h,38).Rank==3,"gust absent");
        Check(MatchWindow.Compare(All(a,b,c),18).Rank==2,"known hazard with gust missing");
        Check(All(a,b,c).Model()=="NOAA GFS","fallback completeness");
        Check(MatchWindow.Compare(All(a,b,null),38).Rank==3,"single complete dry model");
        h.weather_code[40]=95;
        Check(MatchWindow.Compare(All(a,b,c),38).Reason=="雷暴风险","storm with missing field");
        a=Model("16:00");
        Check(All(a,b,c).Count()==2&&All(a,b,c).data==b,"lagging first model");
        a=Model("17:00");c=Model("17:45");
        Check(All(a,b,c).Count()==2&&All(a,b,c).data==b,"coherent non-transitive window");
        a=Model("17:15");c=Model("17:15");
        Check(All(a,b,c).Count()==3&&All(a,b,c).data==a,"first on tie");
        b.hourly.precipitation_probability[19]=34;a.hourly.precipitation_probability[19]=a.hourly.precipitation_probability[20]=1;
        Check(MatchWindow.Compare(All(a,b,c),18).Rank==1,"30 percentage point spread");
        Check(MatchWindow.Best(All(a,b,c),0,a.Stamp()).Start>=18,"only future kickoff");
        Check(MatchWindow.Best(All(a,b,c),0,a.Stamp().Date.AddHours(21).AddMinutes(1))==null,"no late kickoff");
        Check(MatchWindow.Best(All(a,b,c),5,a.Stamp()).Start==126,"sixth day kickoff");
        Check(MatchWindow.Best(All(a,b,c),6,a.Stamp()).Start==150,"seventh day kickoff");
        c.hourly.apparent_temperature[167]=2;
        var latest=MatchWindow.Compare(All(a,b,c),165);
        Check(latest.Complete&&latest.Rank==1&&HeartAdvice.For(All(a,b,c),latest,true).Summary.Contains("偏冷"),"last 21:00 kickoff uses 23:00");
        Check(MatchWindow.Compare(All(a,b,c),166).Rank==3,"no kickoff past available hours");
        var serializer=new JavaScriptSerializer();var r=All(a,b,c);
        var old=Model("17:15");
        old.daily.time=old.daily.time.Take(5).ToArray();
        old.daily.temperature_2m_min=Filled(10.0,5);old.daily.temperature_2m_max=Filled(18.0,5);
        old.hourly.time=old.hourly.time.Take(120).ToArray();
        var restored=WeatherService.ParseCache(serializer.Serialize(new {city=r.city,sources=new[]{old,null,null}}));
        Check(restored.data.WindowStart(old.Stamp().AddDays(6))==108,"legacy offline cache retains five safe days");
        bool incomplete=false;
        try{old.Validate();}catch(InvalidDataException){incomplete=true;}
        Check(incomplete,"reject partial live week");
        var shortWeek=Model("17:15");
        shortWeek.hourly.time=shortWeek.hourly.time.Take(167).ToArray();
        Check(WeatherService.ParseCache(serializer.Serialize(new {city=r.city,sources=new[]{a,b,shortWeek}})).Count()==2,"exclude truncated seventh day");
        a.hourly.time[5]="broken";
        Check(WeatherService.ParseCache(serializer.Serialize(r)).Count()==2,"partial v2 cache recovery");
        Check(WeatherService.ParseCache(serializer.Serialize(new {city=r.city,sources=r.sources})).Count()==2,"without data copy");
        bool invalid=false;
        try{WeatherService.ParseCache("{\"city\":null}");}catch(InvalidDataException){invalid=true;}
        Check(invalid,"bad cache");
        Console.WriteLine("Weather tests passed: "+cases);
    }
}
}
