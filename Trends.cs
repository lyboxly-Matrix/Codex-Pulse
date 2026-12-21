using System;
using System.IO;
using System.Linq;
using System.Text;
using System.Globalization;
using System.Security.Cryptography;
using System.Collections.Generic;

namespace Pulse {
internal sealed class ReconnectEvent {
    public readonly DateTime Time;
    public readonly long Id;
    public readonly string Session,Kind;
    public readonly int Attempt;
    public ReconnectEvent(DateTime time,long id,string session,string kind,int attempt){
        Time=time;Id=id;Session=session;Kind=kind;Attempt=attempt;
    }
    public string Csv(){
        return Time.ToString("o",CultureInfo.InvariantCulture)+","+Session+","+Id+","+Kind+","+Attempt;
    }
    public static ReconnectEvent Parse(string row){
        string[] f=row.Split(',');
        long id;int n;DateTime time;
        if(f.Length!=5||!DateTime.TryParseExact(f[0],"o",CultureInfo.InvariantCulture,DateTimeStyles.RoundtripKind,out time)||
           time.Kind!=DateTimeKind.Utc||!Int64.TryParse(f[2],out id)||!Int32.TryParse(f[4],out n)||
           (f[3]!="retry"&&f[3]!="req"&&f[3]!="fallback"&&f[3]!="coverage"))throw new InvalidDataException();
        return new ReconnectEvent(time,id,f[1],f[3],n);
    }
}

// Only the journal worker writes. The UI receives immutable arrays, never a live collection.
internal sealed class ReconnectBook {
    public const int LookbackSeconds=7*86400+600;
    const string Header="utc,session_token,log_id,event,attempt";
    readonly string path;
    readonly Dictionary<string,string> tokens=new Dictionary<string,string>();
    readonly List<ReconnectEvent> records=new List<ReconnectEvent>();
    readonly HashSet<Tuple<long,long>> keys=new HashSet<Tuple<long,long>>();
    DateTime since=DateTime.MinValue,compacted,retryAfter;
    bool loaded,blocked,rewrite;
    public string Warning="";
    public ReconnectSeries Series=new ReconnectSeries(new ReconnectEvent[0],DateTime.MinValue);
    public ReconnectBook(string location){path=location;}
    public static string Hash(string key){
        using(var h=SHA256.Create())
            return "s"+BitConverter.ToString(h.ComputeHash(Encoding.UTF8.GetBytes(key)),0,10).Replace("-","");
    }
    public string Token(string key){
        string t;
        if(!tokens.TryGetValue(key,out t))tokens[key]=t=Hash(key);
        return t;
    }
    bool Add(ReconnectEvent e){
        if(!keys.Add(Tuple.Create(e.Time.Ticks,e.Id)))return false;
        records.Add(e);return true;
    }
    void Load(DateTime cutoff){
        loaded=true;
        if(path==null||!File.Exists(path)){rewrite=true;return;}
        try{
            if((File.GetAttributes(path)&FileAttributes.ReparsePoint)!=0)throw new IOException();
            using(var r=new StreamReader(path,Encoding.UTF8)){
                if(r.ReadLine()!=Header)throw new InvalidDataException();
                string line;
                while((line=r.ReadLine())!=null){
                    var item=ReconnectEvent.Parse(line);
                    if(item.Kind=="coverage")since=item.Time;
                    else if(item.Time>=cutoff)Add(item);
                    else rewrite=true;
                }
            }
        }catch{
            blocked=true;Warning="本地记录不可读，已保留原文件";
            records.Clear();keys.Clear();since=DateTime.MinValue;
        }
    }
    public void Restore(DateTime now){
        if(loaded)return;
        Load(now.AddSeconds(-LookbackSeconds));compacted=now.Date;
        if(records.Count>0){
            SortRecords();
            Series=new ReconnectSeries(records.ToArray(),since);
        }
    }
    void SortRecords(){
        records.Sort((a,b)=>a.Time==b.Time?a.Id.CompareTo(b.Id):a.Time.CompareTo(b.Time));
    }
    void Save(List<ReconnectEvent> additions,DateTime now){
        if(path==null||blocked||now<retryAfter)return;
        try{
            Directory.CreateDirectory(Path.GetDirectoryName(path));
            if(!File.Exists(path))rewrite=true;
            else if((File.GetAttributes(path)&FileAttributes.ReparsePoint)!=0)throw new IOException();
            if(rewrite){
                if(File.Exists(path)){
                    using(var check=File.Open(path,FileMode.Open,FileAccess.ReadWrite,FileShare.None)){}
                }
                string stage=path+"."+Guid.NewGuid().ToString("N")+".tmp";
                using(var w=new StreamWriter(stage,false,new UTF8Encoding(true))){
                    w.WriteLine(Header);
                    w.WriteLine(new ReconnectEvent(since,0,"","coverage",0).Csv());
                    foreach(var x in records)w.WriteLine(x.Csv());
                }
                if(File.Exists(path))File.Replace(stage,path,null);else File.Move(stage,path);
                rewrite=false;
            }else if(additions.Count>0){
                using(var w=new StreamWriter(path,true,Encoding.UTF8))
                    foreach(var x in additions)w.WriteLine(x.Csv());
            }
            Warning="";
        }catch{Warning="记录未保存，暂用内存";retryAfter=now.AddMinutes(1);rewrite=true;}
    }
    public void Merge(List<ReconnectEvent> delta,DateTime sourceStart,DateTime now){
        DateTime cutoff=now.AddSeconds(-LookbackSeconds);
        bool init=!loaded;
        if(init)Restore(now);
        var additions=new List<ReconnectEvent>();
        if(sourceStart!=DateTime.MinValue){
            // Only join archive coverage to a new log when the two histories overlap.
            bool overlap=records.Any(e=>e.Time>=sourceStart);
            if(since==DateTime.MinValue||since>sourceStart||!overlap&&since!=sourceStart){
                since=sourceStart;rewrite=true;
            }
        }
        if(compacted!=now.Date){
            compacted=now.Date;
            int removed=records.RemoveAll(e=>e.Time<cutoff);
            if(removed>0){
                keys.Clear();foreach(var x in records)keys.Add(Tuple.Create(x.Time.Ticks,x.Id));
                rewrite=true;
            }
        }
        foreach(var e in delta)if(e.Time>=cutoff&&Add(e))additions.Add(e);
        if(!init&&additions.Count==0&&(!rewrite||now<retryAfter||blocked)&&sourceStart==DateTime.MinValue)return;
        for(int i=Math.Max(1,records.Count-additions.Count);i<records.Count;i++){
            if(records[i].Time<records[i-1].Time){SortRecords();break;}
        }
        Save(additions,now);
        Series=new ReconnectSeries(records.ToArray(),since);
    }
}
internal sealed class ReconnectCounts {
    public int Rounds,Attempts,Requests;
    public void Count(ReconnectEvent e,bool start){
        if(e.Kind=="req")Requests++;
        if(e.Kind=="retry"){Attempts++;if(start)Rounds++;}
    }
    public double PerHundred {get{return Requests==0?0:100.0*Rounds/Requests;}}
    public string Rate {get{return Requests==0?"—":PerHundred.ToString("0.##");}}
}
internal sealed class ReconnectSummary {
    public readonly ReconnectCounts Total=new ReconnectCounts(),Earlier=new ReconnectCounts(),Later=new ReconnectCounts();
    public readonly ReconnectCounts[] Bars;
    public readonly DateTime From,To,Since;
    public DateTime LastRetry;
    public int RequestsSince;
    public double Hours{get{return (To-From).TotalHours;}}
    public bool Full {get{return Since!=DateTime.MinValue&&Since<=From;}}
    public bool Comparable {get{return Full&&Earlier.Requests>=10&&Later.Requests>=10;}}
    public double Change {get{return Later.PerHundred-Earlier.PerHundred;}}
    public string Comparison {
        get{
            if(Since==DateTime.MinValue)return "等待日志";
            if(!Full)return "记录未覆盖全时段";
            if(!Comparable)return "请求样本不足";
            if(Math.Abs(Change)<.005)return "频率持平";
            if(Earlier.Rounds==0)return "出现重连";
            double percent=Math.Abs(Change)*100/Earlier.PerHundred;
            return (Change<0?"减少 ":"增加 ")+(percent<.1?"<0.1":percent.ToString("0.#"))+"%";
        }
    }
    public string Frequency {
        get{
            if(!Full)return "—";
            double hours=Hours;
            return hours<1.0/60?"—":(Total.Rounds/hours).ToString("0.##");
        }
    }
    public ReconnectSummary(DateTime now,int hours,DateTime since){
        From=now.AddHours(-hours);To=now;Since=since;
        Bars=Enumerable.Range(0,hours==1?12:hours==168?14:24).Select(i=>new ReconnectCounts()).ToArray();
    }
    public DateTime Edge(int i){return From.AddTicks((To-From).Ticks/Bars.Length*i);}
}
internal sealed class ReconnectSeries {
    readonly ReconnectEvent[] events;
    readonly bool[] starts;
    public readonly DateTime Since;
    public ReconnectSeries(ReconnectEvent[] ordered,DateTime since){
        Since=since;events=ordered;starts=new bool[events.Length];
        var latest=new Dictionary<string,ReconnectEvent>();
        for(int i=0;i<events.Length;i++){
            var e=events[i];
            if(e.Kind=="fallback"){latest.Remove(e.Session);continue;}
            if(e.Kind!="retry")continue;
            ReconnectEvent prev;
            starts[i]=!latest.TryGetValue(e.Session,out prev)||e.Attempt==1||
                (e.Attempt>0&&prev.Attempt>0&&e.Attempt<=prev.Attempt)||
                (e.Time-prev.Time).TotalSeconds>120;
            latest[e.Session]=e;
        }
    }
    public ReconnectSummary Read(DateTime now,int hours,string session){
        var s=new ReconnectSummary(now,hours,Since);
        for(int i=events.Length-1;i>=0;i--){
            var e=events[i];if(e.Time<s.From)break;
            if(e.Time>now||(session!=""&&e.Session!=session))continue;
            int n=Math.Min(s.Bars.Length-1,(int)((e.Time-s.From).Ticks*s.Bars.Length/(now-s.From).Ticks));
            s.Total.Count(e,starts[i]);s.Bars[n].Count(e,starts[i]);
            (n<s.Bars.Length/2?s.Earlier:s.Later).Count(e,starts[i]);
            if(s.LastRetry==DateTime.MinValue){
                if(e.Kind=="retry")s.LastRetry=e.Time;
                else if(e.Kind=="req")s.RequestsSince++;
            }
        }
        return s;
    }
}
}
