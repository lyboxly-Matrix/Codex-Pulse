using System;
using System.IO;
using System.Linq;
using System.Text;
using System.Globalization;
using System.Security.Cryptography;
using System.Collections.Generic;

namespace Pulse {
// Only these fixed categories are persisted. The log line and status text stay out of the CSV.
internal enum RetryCause { Unknown, Transport, Timeout, Auth, Forbidden, Limited, Server, OtherHttp }

internal sealed class ReconnectEvent {
    public readonly DateTime Time;
    public readonly long Id;
    public readonly string Session,Kind;
    public readonly int Attempt;
    public readonly RetryCause Cause;
    public ReconnectEvent(DateTime time,long id,string session,string kind,int attempt):this(time,id,session,kind,attempt,RetryCause.Unknown){}
    public ReconnectEvent(DateTime time,long id,string session,string kind,int attempt,RetryCause cause){
        Time=time;Id=id;Session=session;Kind=kind;Attempt=attempt;Cause=cause;
    }
    public string Csv(){
        return Time.ToString("o",CultureInfo.InvariantCulture)+","+Session+","+Id+","+Kind+","+Attempt+","+(Kind=="retry"?Cause.ToString():"");
    }
    public static ReconnectEvent Parse(string row){
        string[] f=row.Split(',');
        long id;int n;DateTime time;RetryCause cause=RetryCause.Unknown;
        if((f.Length!=5&&f.Length!=6)||!DateTime.TryParseExact(f[0],"o",CultureInfo.InvariantCulture,DateTimeStyles.RoundtripKind,out time)||
           time.Kind!=DateTimeKind.Utc||!Int64.TryParse(f[2],out id)||!Int32.TryParse(f[4],out n)||
           (f[3]!="retry"&&f[3]!="req"&&f[3]!="fallback"&&f[3]!="coverage"))throw new InvalidDataException();
        if(f.Length==6&&f[5]!=""&&(!Enum.TryParse(f[5],out cause)||!Enum.IsDefined(typeof(RetryCause),cause)))throw new InvalidDataException();
        return new ReconnectEvent(time,id,f[1],f[3],n,cause);
    }
}

// Only the journal worker writes. The UI receives immutable arrays, never a live collection.
internal sealed class ReconnectBook {
    public const int LookbackSeconds=7*86400+600;
    const string OldHeader="utc,session_token,log_id,event,attempt";
    const string Header=OldHeader+",reason";
    readonly string path;
    readonly Dictionary<string,string> tokens=new Dictionary<string,string>();
    readonly List<ReconnectEvent> records=new List<ReconnectEvent>();
    readonly HashSet<Tuple<long,long,string>> keys=new HashSet<Tuple<long,long,string>>();
    DateTime since=DateTime.MinValue,compacted,retryAfter;
    bool loaded,blocked,rewrite,legacy;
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
        if(!keys.Add(Tuple.Create(e.Time.Ticks,e.Id,e.Session)))return false;
        records.Add(e);return true;
    }
    void Load(DateTime cutoff){
        loaded=true;
        if(path==null||!File.Exists(path)){rewrite=true;return;}
        try{
            if((File.GetAttributes(path)&FileAttributes.ReparsePoint)!=0)throw new IOException();
            using(var r=new StreamReader(path,Encoding.UTF8)){
                string header=r.ReadLine();legacy=header==OldHeader;
                if(!legacy&&header!=Header)throw new InvalidDataException();
                if(legacy)rewrite=true;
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
        if(records.Count>0||since!=DateTime.MinValue){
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
                // Verify the complete migration before atomically replacing the old history.
                string backup=null;
                if(legacy&&File.Exists(path)){
                    using(var reader=new StreamReader(stage,Encoding.UTF8)){
                        if(reader.ReadLine()!=Header||ReconnectEvent.Parse(reader.ReadLine()).Kind!="coverage")throw new InvalidDataException();
                        foreach(var e in records)if(reader.ReadLine()!=e.Csv())throw new InvalidDataException();
                        if(reader.ReadLine()!=null)throw new InvalidDataException();
                    }
                    if(!File.Exists(path+".v1.bak"))backup=path+".v1.bak";
                }
                if(File.Exists(path))File.Replace(stage,path,backup);else File.Move(stage,path);
                rewrite=legacy=false;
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
        bool rebuilding=sourceStart!=DateTime.MinValue;
        if(rebuilding){
            // Only join archive coverage to a new log when the two histories overlap.
            bool overlap=records.Any(e=>e.Time>=sourceStart);
            if(since==DateTime.MinValue||since>sourceStart||!overlap&&since!=sourceStart){
                since=sourceStart;rewrite=true;
            }
        }
        if(compacted!=now.Date){
            compacted=now.Date;
            int removed=records.RemoveAll(e=>e.Time<cutoff);
            tokens.Clear();
            if(removed>0){
                keys.Clear();foreach(var x in records)keys.Add(Tuple.Create(x.Time.Ticks,x.Id,x.Session));
                rewrite=rebuilding=true;
            }
        }
        // A migrated database may renumber rows. Match overlapping events as a multiset so
        // two real requests in the same timestamp are preserved. Normal polls only use keys.
        Dictionary<Tuple<long,string,string,int>,Queue<int>> overlapRows=null;
        if(sourceStart!=DateTime.MinValue&&records.Count>0&&delta.Count>0){
            overlapRows=new Dictionary<Tuple<long,string,string,int>,Queue<int>>();
            for(int i=0;i<records.Count;i++){
                var e=records[i];if(e.Time<sourceStart)continue;
                var k=Tuple.Create(e.Time.Ticks,e.Session,e.Kind,e.Attempt);Queue<int> q;
                if(!overlapRows.TryGetValue(k,out q))overlapRows[k]=q=new Queue<int>();
                q.Enqueue(i);
            }
        }
        foreach(var e in delta){
            if(e.Time<cutoff)continue;
            Queue<int> q;
            if(overlapRows!=null&&overlapRows.TryGetValue(Tuple.Create(e.Time.Ticks,e.Session,e.Kind,e.Attempt),out q)&&q.Count>0){
                int i=q.Dequeue();var old=records[i];
                if(old.Cause==RetryCause.Unknown&&e.Cause!=RetryCause.Unknown){
                    records[i]=new ReconnectEvent(old.Time,old.Id,old.Session,old.Kind,old.Attempt,e.Cause);rewrite=true;
                }
                continue;
            }
            if(Add(e))additions.Add(e);
        }
        if(!init&&!rebuilding&&additions.Count==0&&(!rewrite||now<retryAfter||blocked))return;
        for(int i=Math.Max(1,records.Count-additions.Count);i<records.Count;i++){
            if(records[i].Time<records[i-1].Time||records[i].Time==records[i-1].Time&&records[i].Id<records[i-1].Id){SortRecords();rebuilding=true;break;}
        }
        Save(additions,now);
        if(rebuilding||Series.Since!=since)Series=new ReconnectSeries(records.ToArray(),since);
        else if(additions.Count>0)Series=Series.Append(additions);
    }
}
internal sealed class ReconnectCounts {
    public int Rounds,Attempts,Requests;
    public int TransportRounds,TimeoutRounds,UnknownRounds,Fallbacks;
    public int AuthRounds,ForbiddenRounds,LimitedRounds,ServerRounds,OtherHttpRounds;
    public int ServiceRounds {get{return AuthRounds+ForbiddenRounds+LimitedRounds+ServerRounds+OtherHttpRounds;}}
    public void Count(ReconnectEvent e,bool start){
        if(e.Kind=="req"){Requests++;return;}
        if(e.Kind=="fallback"){Fallbacks++;return;}
        if(e.Kind!="retry")return;
        Attempts++;if(!start)return;
        Rounds++;
        switch(e.Cause){
            case RetryCause.Transport:TransportRounds++;break;
            case RetryCause.Timeout:TransportRounds++;TimeoutRounds++;break;
            case RetryCause.Auth:AuthRounds++;break;
            case RetryCause.Forbidden:ForbiddenRounds++;break;
            case RetryCause.Limited:LimitedRounds++;break;
            case RetryCause.Server:ServerRounds++;break;
            case RetryCause.OtherHttp:OtherHttpRounds++;break;
            default:UnknownRounds++;break;
        }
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
    // Published snapshots share immutable pages. A normal poll copies only the tail
    // and a small page index, not a week of events and their grouping state.
    const int PageSize=256;
    struct Entry {public ReconnectEvent Event;public bool Start;}
    readonly Entry[][] pages;
    readonly int count;
    readonly Dictionary<string,ReconnectEvent> latest;
    public readonly DateTime Since;
    public ReconnectSeries(ReconnectEvent[] ordered,DateTime since):this(null,ordered,since){}
    ReconnectSeries(ReconnectSeries prior,IList<ReconnectEvent> ordered,DateTime since){
        Since=since;
        int first=prior==null?0:prior.count;
        count=first+ordered.Count;
        pages=new Entry[(count+PageSize-1)/PageSize][];
        latest=new Dictionary<string,ReconnectEvent>();
        if(prior!=null){
            Array.Copy(prior.pages,pages,prior.pages.Length);
            if(first%PageSize!=0)pages[first/PageSize]=(Entry[])pages[first/PageSize].Clone();
            foreach(var pair in prior.latest)if((ordered[0].Time-pair.Value.Time).TotalSeconds<=120)latest.Add(pair.Key,pair.Value);
        }
        for(int i=first;i<count;i++){
            var e=ordered[i-first];bool start=false;
            if(e.Kind=="fallback")latest.Remove(e.Session);
            if(e.Kind=="retry"){
                ReconnectEvent prev;
                start=!latest.TryGetValue(e.Session,out prev)||e.Attempt==1||
                    (e.Attempt>0&&prev.Attempt>0&&e.Attempt<=prev.Attempt)||
                    (e.Time-prev.Time).TotalSeconds>120;
                latest[e.Session]=e;
            }
            if(i%PageSize==0)pages[i/PageSize]=new Entry[PageSize];
            pages[i/PageSize][i%PageSize]=new Entry{Event=e,Start=start};
        }
    }
    internal ReconnectSeries Append(IList<ReconnectEvent> ordered){
        return ordered.Count==0?this:new ReconnectSeries(this,ordered,Since);
    }
    Entry At(int i){return pages[i/PageSize][i%PageSize];}
    int LowerBound(DateTime value){
        int lo=0,hi=count;
        while(lo<hi){
            int mid=lo+(hi-lo)/2;
            if(At(mid).Event.Time<value)lo=mid+1;else hi=mid;
        }
        return lo;
    }
    public ReconnectCounts ReadRange(DateTime fromInclusive,DateTime untilExclusive,string session){
        var result=new ReconnectCounts();
        int end=LowerBound(untilExclusive);
        for(int i=LowerBound(fromInclusive);i<end;i++){
            var row=At(i);
            if(String.IsNullOrEmpty(session)||row.Event.Session==session)result.Count(row.Event,row.Start);
        }
        return result;
    }
    public ReconnectSummary Read(DateTime now,int hours,string session){
        var s=new ReconnectSummary(now,hours,Since);
        for(int i=count-1;i>=0;i--){
            var row=At(i);var e=row.Event;if(e.Time<s.From)break;
            if(e.Time>now||(!String.IsNullOrEmpty(session)&&e.Session!=session))continue;
            int n=Math.Min(s.Bars.Length-1,(int)((e.Time-s.From).Ticks*s.Bars.Length/(now-s.From).Ticks));
            s.Total.Count(e,row.Start);s.Bars[n].Count(e,row.Start);
            (n<s.Bars.Length/2?s.Earlier:s.Later).Count(e,row.Start);
            if(s.LastRetry==DateTime.MinValue){
                if(e.Kind=="retry")s.LastRetry=e.Time;
                else if(e.Kind=="req")s.RequestsSince++;
            }
        }
        return s;
    }
}
}
