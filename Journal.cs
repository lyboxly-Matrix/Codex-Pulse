using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Runtime.InteropServices;

namespace Pulse {
internal static class Paths {
    public static readonly string Data=DataFolder();
    static string DataFolder(){
        var custom=Environment.GetEnvironmentVariable("CODEX_PULSE_HOME");
        if(!String.IsNullOrWhiteSpace(custom)){
            if(!Regex.IsMatch(custom,@"^[a-zA-Z]:[\\/]"))throw new IOException("CODEX_PULSE_HOME 需要本地绝对路径");
            return Path.GetFullPath(custom);
        }
        return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"CodexPulse");
    }
    public static string Home {
        get {
            string p=Environment.GetEnvironmentVariable("CODEX_HOME");
            if(string.IsNullOrWhiteSpace(p)) p=Environment.GetEnvironmentVariable("CODEX_HOME", EnvironmentVariableTarget.User);
            if(!string.IsNullOrWhiteSpace(p) && Path.IsPathRooted(p)) return p;
            return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile),".codex");
        }
    }
    public static string[] Databases {
        get {
            var home=Home;
            if(!Directory.Exists(home))return new string[0];
            return Directory.GetFiles(home,"logs_*.sqlite").Where(p=>Regex.IsMatch(Path.GetFileName(p),@"^logs_\d+\.sqlite$"))
                .OrderByDescending(p=>Math.Max(File.GetLastWriteTimeUtc(p).Ticks,File.GetLastWriteTimeUtc(p+"-wal").Ticks)).ToArray();
        }
    }
    public static readonly DateTime Epoch=new DateTime(1970,1,1,0,0,0,DateTimeKind.Utc);
    public static long Unix { get{return (long)(DateTime.UtcNow-Epoch).TotalSeconds;} }
    public static string Age(DateTime d) {
        if(d==DateTime.MinValue)return "未记录";
        double s=Math.Max(0,(DateTime.UtcNow-d).TotalSeconds);
        return s<2?"刚刚":s<60?(int)s+" 秒前":s<3600?(int)(s/60)+" 分钟前":(int)(s/3600)+" 小时前";
    }
}
internal class Hit {
    public DateTime Time;
    public string Kind, Label, Key, Detail;
    public int Layer, Level;
    public double Duration=-1;
    public bool ViaWS;
    public string Stamp {get{return Time.ToLocalTime().ToString("HH:mm:ss");}}
    public string ShortId {get{return Key.Length>5?Key.Substring(Key.Length-5):Key;}}
}
internal sealed class Journal {
    const string Lib="winsqlite3.dll";
    [DllImport(Lib,CallingConvention=CallingConvention.Cdecl)] static extern int sqlite3_open_v2(byte[] path,out IntPtr db,int flags,IntPtr v);
    [DllImport(Lib,CallingConvention=CallingConvention.Cdecl)] static extern int sqlite3_close(IntPtr db);
    [DllImport(Lib,CallingConvention=CallingConvention.Cdecl)] static extern int sqlite3_prepare_v2(IntPtr db,byte[] sql,int n,out IntPtr stmt,IntPtr tail);
    [DllImport(Lib,CallingConvention=CallingConvention.Cdecl)] static extern int sqlite3_step(IntPtr stmt);
    [DllImport(Lib,CallingConvention=CallingConvention.Cdecl)] static extern int sqlite3_finalize(IntPtr stmt);
    [DllImport(Lib,CallingConvention=CallingConvention.Cdecl)] static extern long sqlite3_column_int64(IntPtr stmt,int i);
    [DllImport(Lib,CallingConvention=CallingConvention.Cdecl)] static extern IntPtr sqlite3_column_text16(IntPtr stmt,int i);
    static string Col(IntPtr s,int i){return Marshal.PtrToStringUni(sqlite3_column_text16(s,i))??"";}
    static byte[] Utf(string s){return Encoding.UTF8.GetBytes(s+"\0");}
    // Deliberately project only network event fields. Never select stream contents or tool arguments.
    const string Sql=@"SELECT id,ts,ts_nanos,thread_id,
        CASE target WHEN 'codex_core::stream_events_utils' THEN 'data'
        WHEN 'feedback_tags' THEN 'req' WHEN 'codex_core::responses_retry' THEN 'retry'
        WHEN 'codex_core::client' THEN 'fallback' ELSE 'ws' END,
        CASE WHEN target='codex_core::stream_events_utils' THEN ''
        WHEN target='feedback_tags' THEN CASE WHEN instr(feedback_log_body,'transport=""responses_websocket""')>0 THEN 'ws' ELSE 'other' END
        WHEN length(feedback_log_body)>1024 THEN substr(feedback_log_body,1,512)||' '||substr(feedback_log_body,-512)
        ELSE feedback_log_body END
        FROM logs WHERE thread_id IS NOT NULL AND thread_id<>'' AND
        (target='codex_api::endpoint::responses_websocket'
        OR (target='codex_core::responses_retry' AND instr(feedback_log_body,'retrying response stream')>0)
        OR (target='codex_core::client' AND instr(feedback_log_body,'falling back to HTTP')>0)
        OR (target='codex_core::stream_events_utils' AND instr(feedback_log_body,'Output item item_type=')>0)
        OR (target='feedback_tags' AND instr(feedback_log_body,'endpoint=""/responses""')>0 AND instr(feedback_log_body,'websocket.warmup=true')=0))
        AND ";
    // Optional sink for the monitor. Unit tests and one-off journal reads never write files.
    public ReconnectBook Trends { get; set; }
    long cursor,tailSeconds,tailNanos;
    DateTime nextDiscovery;
    string file;
    public string Error="";
    public int Revision;
    public readonly List<Hit> All=new List<Hit>();
    readonly Dictionary<string,DateTime> starts=new Dictionary<string,DateTime>();
    readonly Dictionary<string,Hit> requests=new Dictionary<string,Hit>();
    static readonly Regex Retry=new Regex(@"\bretries\s*=\s*""?(\d+)""?(?:[\s,]+max_retries\s*=\s*""?(\d+))?");
    static readonly Regex Status=new Regex(@"\b(?:http(?:/[12](?:\.\d)?)?|(?:http_)?status(?:[ _-]?code)?)""?[\s:=]+[""'(]?([45]\d\d)\b",RegexOptions.IgnoreCase|RegexOptions.CultureInvariant);
    static readonly Regex Timeout=new Regex(@"\b(?:request_|connect(?:ion)?_|read_|write_|handshake_|stream_|socket_)?(?:timeout|timed[ _-]?out|etimedout)\b(?!""?\s*[:=]\s*""?(?:\d+|false))",RegexOptions.IgnoreCase|RegexOptions.CultureInvariant);
    static readonly Regex Interrupted=new Regex(@"\b(?:(?:connection|socket|stream|websocket|transport|tcp)[ _-]+(?:was[ _-]+)?(?:reset|closed|disconnected|aborted|refused|interrupted|broken)|broken pipe|unexpected eof|econnreset|econnrefused|dns (?:error|failure)|tls handshake failed)\b",RegexOptions.IgnoreCase|RegexOptions.CultureInvariant);
    static RetryCause Classify(string body,out string status){
        status=Status.Match(body).Groups[1].Value;
        switch(status){
            case "401":return RetryCause.Auth;
            case "403":return RetryCause.Forbidden;
            case "429":return RetryCause.Limited;
        }
        if(status.Length>0)return status[0]=='5'?RetryCause.Server:RetryCause.OtherHttp;
        if(Timeout.IsMatch(body))return RetryCause.Timeout;
        return Interrupted.IsMatch(body)?RetryCause.Transport:RetryCause.Unknown;
    }
    internal static RetryCause Cause(string body){string status;return Classify(body,out status);}
    public void Push(DateTime dt,string key,string type,string body) {
        var h=new Hit{Time=dt,Kind=type,Key=key,Layer=6,Level=1,Detail=""};
        DateTime begin;
        bool pending=starts.TryGetValue(key,out begin) && dt>=begin && (dt-begin).TotalSeconds<90;
        if(type=="ws"){
            if(body.Contains("successfully connected") && body.Contains("101")){
                h.Kind="ok";h.Label="WebSocket 握手成功";h.Detail="HTTP 101";
                if(pending)h.Duration=(dt-begin).TotalMilliseconds;
                starts.Remove(key);
            }else if(body.Contains("failed to connect")){
                h.Kind="fail";h.Level=3;h.Label="WebSocket 建连失败";h.Detail="阶段未明";
                var m=Regex.Match(body,@"stage=(\w+)");
                if(m.Success&&m.Groups[1].Value!="Unknown")h.Detail=m.Groups[1].Value;
                starts.Remove(key);
            }else if(body.Contains("connecting to Responses WebSocket")){
                h.Kind="start";h.Level=0;h.Label="正在建立 WebSocket";starts[key]=dt;
            }else return;
        }else if(type=="retry"){
            var m=Retry.Match(body);
            string n=m.Success?m.Groups[1].Value+(m.Groups[2].Success?"/"+m.Groups[2].Value:""):"";
            h.Layer=pending?6:7;h.Level=2;
            h.Label=(pending?"建连期间重试 ":"响应流重试 ")+n;
            starts.Remove(key);requests.Remove(key);
        }else if(type=="fallback"){
            h.Level=2;h.Label="切换至 HTTP";starts.Remove(key);requests.Remove(key);
        }else if(type=="req"){
            h.ViaWS=body=="ws";h.Kind="req";h.Layer=7;h.Level=0;h.Label="请求已记录";
            requests[key]=h;
        }else if(type=="data"){
            h.Layer=7;h.Label="收到模型输出事件";Hit req;
            if(requests.TryGetValue(key,out req)){
                requests.Remove(key);double ms=(dt-req.Time).TotalMilliseconds;
                if(ms>=0&&ms<600000){h.Duration=ms;h.ViaWS=req.ViaWS;h.Detail=h.ViaWS?"WSS":"响应";}
            }
        }else return;
        if(h.Level>=2){
            string status;var cause=Classify(body,out status);
            if(status.Length>0){
                h.Detail="HTTP "+status;h.Label=status=="429"?"服务限流":status=="401"?"身份验证失败":status=="403"?"请求被拒绝":status[0]=='5'?"服务或网关错误":"HTTP 请求异常";h.Level=3;
            }else if(type=="retry"||type=="fallback")
                h.Detail=cause==RetryCause.Timeout?"请求超时":cause==RetryCause.Transport?"传输异常":"原因未明";
        }
        All.Add(h);Revision++;
    }
    const string TailQuery="SELECT id,ts,ts_nanos FROM logs ORDER BY id DESC LIMIT 1";
    // A WAL can change without changing the main file. Prefer actual event time over file
    // times and ignore an empty or incompatible successor until it becomes readable.
    static long LastStamp(string candidate){
        IntPtr db=IntPtr.Zero,stmt=IntPtr.Zero;
        try{
            if(sqlite3_open_v2(Utf(candidate),out db,1,IntPtr.Zero)!=0||
               sqlite3_prepare_v2(db,Utf(TailQuery),-1,out stmt,IntPtr.Zero)!=0||sqlite3_step(stmt)!=100)return 0;
            long ticks=sqlite3_column_int64(stmt,1)*TimeSpan.TicksPerSecond+sqlite3_column_int64(stmt,2)/100;
            sqlite3_finalize(stmt);stmt=IntPtr.Zero;
            return sqlite3_prepare_v2(db,Utf(Sql+"0"),-1,out stmt,IntPtr.Zero)==0?ticks:0;
        }finally{if(stmt!=IntPtr.Zero)sqlite3_finalize(stmt);if(db!=IntPtr.Zero)sqlite3_close(db);}
    }
    internal void Discover(){nextDiscovery=DateTime.MinValue;}
    string SelectSource(DateTime now){
        bool present=file!=null&&File.Exists(file);
        if(present&&now<nextDiscovery)return file;
        var names=Paths.Databases;
        nextDiscovery=now.AddSeconds(12);
        if(names.Length<2)return names.FirstOrDefault();
        string selected=present?file:names[0];
        long newest=LastStamp(selected);
        foreach(var candidate in names){
            if(candidate==selected)continue;
            var stamp=LastStamp(candidate);
            if(stamp>newest){selected=candidate;newest=stamp;}
        }
        return selected;
    }
    struct Row {
        public DateTime Time;
        public string Key,Kind,Body;
    }
    void ApplyRows(List<Row> batch,bool initial){
        // Keep the previous set and pending pairings intact if SQLite interrupted a query.
        if(initial){All.Clear();starts.Clear();requests.Clear();Revision++;}
        bool ordered=true;
        DateTime last=All.Count==0?DateTime.MinValue:All[All.Count-1].Time;
        foreach(var item in batch){
            if(item.Time<last)ordered=false;
            Push(item.Time,item.Key,item.Kind,item.Body);last=item.Time;
        }
        if(!ordered){
            var sorted=All.OrderBy(h=>h.Time).ToList();
            All.Clear();All.AddRange(sorted);
        }
    }
    void ReadSource(string name,DateTime now){
        IntPtr db=IntPtr.Zero,stmt=IntPtr.Zero;
        try{
            int rc=sqlite3_open_v2(Utf(name),out db,1,IntPtr.Zero);
            if(rc!=0){Error="只读打开失败 · "+rc;return;}
            rc=sqlite3_prepare_v2(db,Utf(TailQuery),-1,out stmt,IntPtr.Zero);
            if(rc!=0){Error="日志忙或表结构不兼容";return;}
            rc=sqlite3_step(stmt);
            if(rc!=100&&rc!=101){Error="日志忙或表结构不兼容";return;}
            long high=rc==100?sqlite3_column_int64(stmt,0):0;
            long seconds=rc==100?sqlite3_column_int64(stmt,1):0,nanos=rc==100?sqlite3_column_int64(stmt,2):0;
            sqlite3_finalize(stmt);stmt=IntPtr.Zero;
            bool init=file!=name||high<cursor||high==cursor&&(seconds!=tailSeconds||nanos!=tailNanos);
            if(!init&&cursor>0&&high>cursor){
                // A replacement can keep the filename and have a larger max(id). Check
                // continuity with one indexed lookup before relying on id > cursor.
                string previous="SELECT ts,ts_nanos FROM logs WHERE id="+cursor;
                rc=sqlite3_prepare_v2(db,Utf(previous),-1,out stmt,IntPtr.Zero);
                if(rc!=0||(rc=sqlite3_step(stmt))!=100&&rc!=101){Error="日志游标暂不可读";return;}
                init=rc==101||sqlite3_column_int64(stmt,0)!=tailSeconds||sqlite3_column_int64(stmt,1)!=tailNanos;
                sqlite3_finalize(stmt);stmt=IntPtr.Zero;
            }
            if(init||high>cursor){
                long recent=Paths.Unix-86400;
                long begin=Paths.Unix;
                var delta=Trends==null?null:new List<ReconnectEvent>();
                if(init&&Trends!=null){
                    rc=sqlite3_prepare_v2(db,Utf("SELECT min(ts) FROM logs"),-1,out stmt,IntPtr.Zero);
                    if(rc==0&&sqlite3_step(stmt)==100)begin=sqlite3_column_int64(stmt,0);
                    if(stmt!=IntPtr.Zero){sqlite3_finalize(stmt);stmt=IntPtr.Zero;}
                    if(begin<=0)begin=Paths.Unix;
                }
                string filter=init?"ts>="+(Trends==null?recent:Paths.Unix-ReconnectBook.LookbackSeconds):"id>"+cursor;
                if(init&&Trends!=null)filter+=" AND (ts>="+recent+" OR target IN ('codex_core::responses_retry','feedback_tags','codex_core::client'))";
                string query=Sql+filter+" AND id<="+high+" ORDER BY id ASC";
                rc=sqlite3_prepare_v2(db,Utf(query),-1,out stmt,IntPtr.Zero);
                if(rc!=0){Error="日志字段不可用 · "+rc;return;}
                var batch=new List<Row>();
                while((rc=sqlite3_step(stmt))==100){
                    long ts=sqlite3_column_int64(stmt,1);
                    var d=Paths.Epoch.AddSeconds(ts).AddTicks(sqlite3_column_int64(stmt,2)/100);
                    string key=Col(stmt,3),kind=Col(stmt,4),body=Col(stmt,5);
                    if(delta!=null&&(kind=="retry"||kind=="req"||kind=="fallback")){
                        int number=0;var cause=RetryCause.Unknown;
                        if(kind=="retry"){
                            var match=Retry.Match(body);
                            if(match.Success)int.TryParse(match.Groups[1].Value,out number);
                            cause=Cause(body);
                        }
                        delta.Add(new ReconnectEvent(d,sqlite3_column_int64(stmt,0),Trends.Token(key),kind,number,cause));
                    }
                    if(ts>=recent)batch.Add(new Row{Time=d,Key=key,Kind=kind,Body=body});
                }
                if(rc!=101){Error="日志读取中断 · "+rc;return;}
                sqlite3_finalize(stmt);stmt=IntPtr.Zero;
                sqlite3_close(db);db=IntPtr.Zero;
                if(Trends!=null)Trends.Merge(delta,init?Paths.Epoch.AddSeconds(begin):DateTime.MinValue,now);
                ApplyRows(batch,init);
                file=name;cursor=high;tailSeconds=seconds;tailNanos=nanos;
            }
            Error="";
        }finally{if(stmt!=IntPtr.Zero)sqlite3_finalize(stmt);if(db!=IntPtr.Zero)sqlite3_close(db);}
    }
    public void Read(){
        try{
            var now=DateTime.UtcNow;
            if(Trends!=null)Trends.Restore(now);
            string name=SelectSource(now);
            if(name==null){Error="未找到 Codex 日志";return;}
            // Pick up rows flushed to the outgoing database between the last poll and rotation.
            if(file!=null&&file!=name&&File.Exists(file))ReadSource(file,now);
            ReadSource(name,now);
            if(Error!=""){Discover();return;}
            var cutoff=now.AddHours(-24);
            if(All.Count>0&&All[0].Time<cutoff){All.RemoveAll(a=>a.Time<cutoff);Revision++;}
            if(starts.Count+requests.Count>128){
                foreach(string k in starts.Where(x=>x.Value<now.AddMinutes(-5)).Select(x=>x.Key).ToList())starts.Remove(k);
                foreach(string k in requests.Where(x=>x.Value.Time<now.AddMinutes(-10)).Select(x=>x.Key).ToList())requests.Remove(k);
            }
        }catch(Exception ex){Error="日志不可用 · "+ex.GetType().Name;Discover();}
    }
}
}
