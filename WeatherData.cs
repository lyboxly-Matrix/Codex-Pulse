using System;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.Http;
using System.Text;
using System.Threading.Tasks;
using System.Web.Script.Serialization;

namespace Pulse {
internal sealed class Place {
    public string name {get;set;}
    public string admin1 {get;set;}
    public string country {get;set;}
    public double latitude {get;set;}
    public double longitude {get;set;}
    public bool Valid(){return !String.IsNullOrWhiteSpace(name)&&Math.Abs(latitude)<=90&&Math.Abs(longitude)<=180;}
    public string Label(){return String.Join(" · ",new[]{name,admin1,country}.Where(x=>!String.IsNullOrWhiteSpace(x)).Distinct());}
}
internal sealed class PlaceResult { public Place[] results {get;set;} }
internal sealed class NowData {
    public string time {get;set;}
    public double? temperature_2m {get;set;}
    public double? apparent_temperature {get;set;}
    public double? relative_humidity_2m {get;set;}
    public double? wind_speed_10m {get;set;}
    public double? wind_direction_10m {get;set;}
    public int? weather_code {get;set;}
    public int? is_day {get;set;}
}
internal sealed class Period {
    public string[] time {get;set;}
    public int?[] weather_code {get;set;}
    public double?[] temperature_2m {get;set;}
    public double?[] apparent_temperature {get;set;}
    public double?[] wind_speed_10m {get;set;}
    public double?[] wind_direction_10m {get;set;}
    public double?[] wind_gusts_10m {get;set;}
    public int?[] is_day {get;set;}
    public double?[] precipitation_probability {get;set;}
    public double?[] precipitation {get;set;}
    public double?[] temperature_2m_min {get;set;}
    public double?[] temperature_2m_max {get;set;}
    public double?[] precipitation_probability_max {get;set;}
    // The provider time-stamps these values at the END of each interval.
    // The hourly table and 90-minute match assessment both use its START.
    static double? Interval(double?[] values,int hour){
        return values!=null&&hour>=0&&hour<values.Length-1?values[hour+1]:null;
    }
    public double? Rain(int hour){return Interval(precipitation,hour);}
    public double? Chance(int hour){return Interval(precipitation_probability,hour);}
    public double? Gust(int hour){return Interval(wind_gusts_10m,hour);}
}
internal sealed class Forecast {
    public NowData current {get;set;}
    public Period hourly {get;set;}
    public Period daily {get;set;}
    public int utc_offset_seconds {get;set;}
    public string timezone {get;set;}
    public DateTime LocalNow(){return DateTime.UtcNow.AddSeconds(utc_offset_seconds);}
    public DateTime Stamp(){return DateTime.ParseExact(current.time,"yyyy-MM-dd'T'HH:mm",CultureInfo.InvariantCulture);}
    public const int Days=7;
    public int LastStart(){return daily.time.Length*24-12;}
    public int WindowStart(DateTime localNow){
        // Cached forecasts can start on a previous date. Keep all 12 columns in range.
        int index=(localNow.Date-Stamp().Date).Days*24+localNow.Hour;
        return Math.Max(0,Math.Min(LastStart(),index));
    }
    static bool Valid(double? n,double min,double max){return n>=min&&n<=max;}
    static double?[] Values(double?[] values,int size,double min,double max){
        // A model can omit a variable. Keep its other observations and hazard
        // reports, without interpreting a missing or invalid value as zero.
        if(values==null||values.Length!=size)return new double?[size];
        for(int i=0;i<size;i++)if(!Valid(values[i],min,max))values[i]=null;
        return values;
    }
    static int?[] Codes(int?[] values,int size,bool day){
        if(values==null||values.Length!=size)return new int?[size];
        for(int i=0;i<size;i++)
            if(day?values[i]!=0&&values[i]!=1:WeatherService.Condition(values[i])=="未知")values[i]=null;
        return values;
    }
    public void Validate(bool fromCache=false){
        if(current==null||!Valid(current.temperature_2m,-120,80)||WeatherService.Condition(current.weather_code)=="未知"||hourly==null||daily==null||
           hourly.time==null||daily.time==null||Math.Abs((long)utc_offset_seconds)>50400)throw new InvalidDataException();
        var t=Stamp();int h=hourly.time.Length,n=daily.time.Length;
        // Keep the previous five-day cache usable offline until a full week arrives.
        if((n!=Days&&!(fromCache&&n==5))||h<n*24)throw new InvalidDataException();
        foreach(var a in new Array[]{daily.temperature_2m_min,daily.temperature_2m_max})
            if(a==null||a.Length!=daily.time.Length)throw new InvalidDataException();
        for(int i=0;i<n;i++)if(daily.time[i]!=t.AddDays(i).ToString("yyyy-MM-dd",CultureInfo.InvariantCulture)||
            !Valid(daily.temperature_2m_min[i],-120,80)||!Valid(daily.temperature_2m_max[i],-120,80)||
            daily.temperature_2m_min[i]>daily.temperature_2m_max[i])throw new InvalidDataException();
        for(int i=0;i<h;i++)if(hourly.time[i]!=t.Date.AddHours(i).ToString("yyyy-MM-dd'T'HH:00",CultureInfo.InvariantCulture))throw new InvalidDataException();
        if(!Valid(current.apparent_temperature,-160,140))current.apparent_temperature=null;
        if(!Valid(current.relative_humidity_2m,0,100))current.relative_humidity_2m=null;
        if(!Valid(current.wind_speed_10m,0,200))current.wind_speed_10m=null;
        if(!Valid(current.wind_direction_10m,0,360))current.wind_direction_10m=null;
        daily.weather_code=Codes(daily.weather_code,n,false);
        daily.precipitation_probability_max=Values(daily.precipitation_probability_max,n,0,100);
        hourly.weather_code=Codes(hourly.weather_code,h,false);
        hourly.is_day=Codes(hourly.is_day,h,true);
        hourly.temperature_2m=Values(hourly.temperature_2m,h,-120,80);
        hourly.apparent_temperature=Values(hourly.apparent_temperature,h,-160,140);
        hourly.precipitation=Values(hourly.precipitation,h,0,1000);
        hourly.precipitation_probability=Values(hourly.precipitation_probability,h,0,100);
        hourly.wind_gusts_10m=Values(hourly.wind_gusts_10m,h,0,200);
        hourly.wind_speed_10m=Values(hourly.wind_speed_10m,h,0,200);
        hourly.wind_direction_10m=Values(hourly.wind_direction_10m,h,0,360);
    }
    public int MissingHours(){
        // Prefer a model with complete values for the visible 12 hours.
        int missing=0,first=Stamp().Hour;
        for(int i=first;i<first+12;i++){
            if(!hourly.weather_code[i].HasValue||!hourly.temperature_2m[i].HasValue||
               !hourly.apparent_temperature[i].HasValue||!hourly.wind_speed_10m[i].HasValue||
               !hourly.wind_direction_10m[i].HasValue||!hourly.Rain(i).HasValue||
               !hourly.Chance(i).HasValue||!hourly.Gust(i).HasValue)missing++;
        }
        return missing;
    }
}
internal sealed class WeatherRecord {
    public Place city {get;set;}
    public Forecast data {get;set;}
    public Forecast[] sources {get;set;}
    public string Model(){return WeatherService.Labels[Array.IndexOf(sources,data)];}
    public int Count(){return sources.Count(f=>f!=null);}
}
internal static class WeatherService {
    public static readonly string[] Labels={"ECMWF IFS","NOAA GFS","DWD ICON"};
    static readonly string[] models={"ecmwf_ifs","gfs_global","icon_global"};
    static readonly HttpClient client=Create();
    internal static readonly string Folder=Path.Combine(Paths.Data,"Weather");
    static readonly string cache=Path.Combine(Folder,"forecast-v2.json");
    static HttpClient Create(){
        // .NET Framework's DeflateWrapperStream rejects zlib-wrapped HTTP deflate.
        var h=new HttpClientHandler{AutomaticDecompression=DecompressionMethods.GZip,
            SslProtocols=System.Security.Authentication.SslProtocols.Tls12,UseCookies=false};
        var c=new HttpClient(h){Timeout=TimeSpan.FromSeconds(14),MaxResponseContentBufferSize=2097152};
        c.DefaultRequestHeaders.UserAgent.ParseAdd("CodexPulse/"+typeof(WeatherService).Assembly.GetName().Version.ToString(2)+" (+https://github.com/lyboxly-Matrix/Codex-Pulse)");
        return c;
    }
    public static Task<byte[]> Bytes(string url){return client.GetByteArrayAsync(url);}
    public static async Task<T> Fetch<T>(string url){
        byte[] b=await Bytes(url).ConfigureAwait(false);
        return new JavaScriptSerializer().Deserialize<T>(Encoding.UTF8.GetString(b));
    }
    public static async Task<Place[]> Find(string name){
        var r=await Fetch<PlaceResult>("https://geocoding-api.open-meteo.com/v1/search?name="+Uri.EscapeDataString(name)+"&count=6&language=zh").ConfigureAwait(false);
        return (r.results??new Place[0]).Where(p=>p!=null&&p.Valid()).ToArray();
    }
    static async Task<Forecast> ReadOne(Place city,string model){
        var url=String.Format(CultureInfo.InvariantCulture,"https://api.open-meteo.com/v1/forecast?latitude={0:0.####}&longitude={1:0.####}",city.latitude,city.longitude)
            +"&current=temperature_2m,relative_humidity_2m,apparent_temperature,weather_code,wind_speed_10m,wind_direction_10m,is_day"
            +"&hourly=temperature_2m,weather_code,precipitation_probability,precipitation,is_day,apparent_temperature,wind_gusts_10m,wind_speed_10m,wind_direction_10m"
            +"&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max&wind_speed_unit=ms&timezone=auto&forecast_days="+Forecast.Days;
        try{
            var d=await Fetch<Forecast>(url+"&models="+model).ConfigureAwait(false);
            d.Validate();
            var age=d.LocalNow()-d.Stamp();
            if(age.TotalMinutes< -10||age.TotalMinutes>=120||d.Stamp().Date!=d.LocalNow().Date)return null;
            return d;
        }catch(Exception){return null;}
    }
    public static async Task<WeatherRecord> Read(Place city){
        Forecast[] src=await Task.WhenAll(models.Select(m=>ReadOne(city,m))).ConfigureAwait(false);
        return Align(city,src);
    }
    internal static WeatherRecord Align(Place city,Forecast[] src){
        // Every member has a validated time grid. Pick the largest common
        // 30-minute window, so a lagging first feed cannot veto two newer ones.
        var groups=src.Where(f=>f!=null).Select(start=>src.Where(f=>f!=null&&
            f.utc_offset_seconds==start.utc_offset_seconds&&f.daily.time.Length==start.daily.time.Length&&f.daily.time[0]==start.daily.time[0]&&
            f.Stamp()>=start.Stamp()&&(f.Stamp()-start.Stamp()).TotalMinutes<=30).ToArray());
        var group=groups.OrderByDescending(g=>g.Length).ThenByDescending(g=>g.Min(f=>f.Stamp())).FirstOrDefault();
        if(group==null)throw new InvalidDataException();
        var main=group.OrderBy(f=>f.MissingHours()).First();
        return new WeatherRecord{city=city,data=main,sources=src.Select(f=>group.Contains(f)?f:null).ToArray()};
    }
    internal static WeatherRecord ParseCache(string json){
        var r=new JavaScriptSerializer().Deserialize<WeatherRecord>(json);
        if(r==null||r.city==null||!r.city.Valid()||r.sources==null||r.sources.Length!=models.Length)throw new InvalidDataException();
        for(int i=0;i<r.sources.Length;i++){
            try{if(r.sources[i]!=null)r.sources[i].Validate(true);}
            catch(InvalidDataException){r.sources[i]=null;}
            catch(FormatException){r.sources[i]=null;}
            catch(ArgumentException){r.sources[i]=null;}
        }
        return Align(r.city,r.sources);
    }
    public static WeatherRecord Restore(){
        try{
            if(File.Exists(cache)&&new FileInfo(cache).Length<200000)return ParseCache(File.ReadAllText(cache));
        }catch{}
        return new WeatherRecord{city=Wuxi()};
    }
    public static Place Wuxi(){return new Place{name="无锡",admin1="江苏",country="中国",latitude=31.57,longitude=120.30};}
    public static bool Save(WeatherRecord r){
        try{
            Directory.CreateDirectory(Folder);
            // data already exists inside sources. Older v2 readers reconstruct it.
            File.WriteAllText(cache+".tmp",new JavaScriptSerializer().Serialize(new {city=r.city,sources=r.sources}));
            if(File.Exists(cache))File.Replace(cache+".tmp",cache,null);else File.Move(cache+".tmp",cache);
            return true;
        }catch{return false;}
    }
    public static bool IsDrizzle(int? code){return code==51||code==53||code==55;}
    public static string Condition(int? code){
        if(IsDrizzle(code))return "毛毛雨";
        switch(code){
            case 0:return "晴";case 1:return "晴间多云";case 2:return "多云";case 3:return "阴";
            case 45:case 48:return "雾";
            case 56:case 57:case 66:case 67:return "冻雨";
            case 61:return "小雨";case 63:return "中雨";case 65:return "大雨";
            case 71:return "小雪";case 73:return "中雪";case 75:return "大雪";case 77:return "雪粒";
            case 80:case 81:case 82:return "阵雨";case 85:case 86:return "阵雪";
            case 95:return "雷雨";case 96:case 99:return "雷暴冰雹";default:return "未知";
        }
    }
    public static string Icon(int? code,bool night){
        if(code==0)return night?"moon":"sun";
        if(code==1||code==2)return night?"haze-moon":"haze";
        if(code==3||!code.HasValue)return "cloud";
        if(code<=48)return "cloud-fog";
        if(IsDrizzle(code))return "cloud-drizzle";
        if(code>=95)return "cloud-storm";
        if((code>=71&&code<=77)||code==85||code==86)return "cloud-snow";
        return "cloud-rain";
    }
    public static string Wind(NowData d){
        return Wind(d.wind_speed_10m,d.wind_direction_10m,false);
    }
    public static string Wind(double? speed,double? direction,bool compact){
        if(!speed.HasValue||!direction.HasValue)return "—";
        var threshold=new[]{.3,1.6,3.4,5.5,8,10.8,13.9,17.2,20.8,24.5,28.5,32.7};
        int level=threshold.Count(t=>speed>=t);
        string dir=new[]{"北","东北","东","东南","南","西南","西","西北"}[(int)((direction.Value+382.5)/45)%8];
        return level==0?"静风":dir+(compact?"":"风 ")+level+(level==12?"级+":"级");
    }
}
}
