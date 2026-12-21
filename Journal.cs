using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Runtime.InteropServices;

namespace Pulse {
internal static class Paths {
    public static string Home {
        get {
            string p=Environment.GetEnvironmentVariable("CODEX_HOME");
            if(string.IsNullOrWhiteSpace(p)) p=Environment.GetEnvironmentVariable("CODEX_HOME", EnvironmentVariableTarget.User);
            if(!string.IsNullOrWhiteSpace(p) && Path.IsPathRooted(p)) return p;
            return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile),".codex");
        }
    }
    public static string Db {
        get {
            if(!Directory.Exists(Home))return null;
            return Directory.GetFiles(Home,"logs_*.sqlite").Where(p=>Regex.IsMatch(Path.GetFileName(p),@"^logs_\d+\.sqlite$")).OrderByDescending(p=>File.GetLastWriteTimeUtc(p)).FirstOrDefault();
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
        ELSE substr(feedback_log_body,-220) END
        FROM logs WHERE thread_id IS NOT NULL AND thread_id<>'' AND
        (target='codex_api::endpoint::responses_websocket'
        OR (target='codex_core::responses_retry' AND instr(feedback_log_body,'retrying response stream')>0)
        OR (target='codex_core::client' AND instr(feedback_log_body,'falling back to HTTP')>0)
        OR (target='codex_core::stream_events_utils' AND instr(feedback_log_body,'Output item item_type=')>0)
        OR (target='feedback_tags' AND instr(feedback_log_body,'endpoint=""/responses""')>0 AND instr(feedback_log_body,'websocket.warmup=true')=0))
        AND ";
    // Optional sink for the monitor. Unit tests and one-off journal reads never write files.
    public ReconnectBook Trends { get; set; }
    long cursor;
    string file;
    public string Error="";
    public int Revision;
    public readonly List<Hit> All=new List<Hit>();
    readonly Dictionary<string,DateTime> starts=new Dictionary<string,DateTime>();
    readonly Dictionary<string,Hit> requests=new Dictionary<string,Hit>();
    static readonly Regex Retry=new Regex(@"\bretries=(\d+)\s+max_retries=(\d+)");
    static readonly Regex Status=new Regex(@"(?:status(?:_code)?[= :]+|HTTP )""?([45]\d\d)\b",RegexOptions.IgnoreCase);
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
            string n=m.Success?m.Groups[1].Value+"/"+m.Groups[2].Value:"";
            h.Layer=pending?6:7;h.Level=2;
            h.Label=(pending?"建连期间重试 ":"响应流重试 ")+n;
            h.Detail=body.Contains("request_timeout")?"请求超时":body.Contains("stream")?"流中断":"请求异常";
            starts.Remove(key);requests.Remove(key);
        }else if(type=="fallback"){
            h.Level=2;h.Label="切换至 HTTP";h.Detail=body.Contains("timeout")?"请求超时":"流中断";starts.Remove(key);requests.Remove(key);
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
            Match m=Status.Match(body);
            if(m.Success){
                string status=m.Groups[1].Value;
                h.Detail="HTTP "+status;h.Label=status=="429"?"服务限流":status=="401"?"身份验证失败":status=="403"?"请求被拒绝":status[0]=='5'?"服务或网关错误":"HTTP 请求异常";h.Level=3;
            }
        }
        All.Add(h);Revision++;
    }
    public void Read(){
        IntPtr db=IntPtr.Zero,stmt=IntPtr.Zero;
        try{
            if(Trends!=null)Trends.Restore(DateTime.UtcNow);
            string name=file;
            if(name==null||!File.Exists(name)) name=Paths.Db;
            if(name==null){Error="未找到 Codex 日志";return;}
            int rc=sqlite3_open_v2(Utf(name),out db,1,IntPtr.Zero);
            if(rc!=0){Error="只读打开失败 · "+rc;return;}
            rc=sqlite3_prepare_v2(db,Utf("SELECT ifnull(max(id),0) FROM logs"),-1,out stmt,IntPtr.Zero);
            if(rc!=0||sqlite3_step(stmt)!=100){Error="日志忙或表结构不兼容";return;}
            long high=sqlite3_column_int64(stmt,0);
            sqlite3_finalize(stmt);stmt=IntPtr.Zero;
            bool init=file!=name||cursor==0||high<cursor;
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
                int old=All.Count;
                if(init){All.Clear();starts.Clear();requests.Clear();old=0;Revision++;}
                while((rc=sqlite3_step(stmt))==100){
                    var d=Paths.Epoch.AddSeconds(sqlite3_column_int64(stmt,1)).AddTicks(sqlite3_column_int64(stmt,2)/100);
                    string key=Col(stmt,3),kind=Col(stmt,4),body=Col(stmt,5);
                    if(delta!=null&&(kind=="retry"||kind=="req"||kind=="fallback")){
                        int number=0;
                        if(kind=="retry"){
                            var match=Retry.Match(body);
                            if(match.Success)int.TryParse(match.Groups[1].Value,out number);
                        }
                        delta.Add(new ReconnectEvent(d,sqlite3_column_int64(stmt,0),Trends.Token(key),kind,number));
                    }
                    if(sqlite3_column_int64(stmt,1)>=recent)Push(d,key,kind,body);
                }
                if(rc!=101){All.RemoveRange(old,All.Count-old);file=null;Error="日志读取中断 · "+rc;return;}
                file=name;cursor=high;
                if(Trends!=null){
                    sqlite3_finalize(stmt);stmt=IntPtr.Zero;
                    Trends.Merge(delta,init?Paths.Epoch.AddSeconds(begin):DateTime.MinValue,DateTime.UtcNow);
                }
            }
            var cutoff=DateTime.UtcNow.AddHours(-24);
            if(All.Count>0&&All[0].Time<cutoff){All.RemoveAll(a=>a.Time<cutoff);Revision++;}
            if(starts.Count+requests.Count>128){
                foreach(string k in starts.Where(x=>x.Value<DateTime.UtcNow.AddMinutes(-5)).Select(x=>x.Key).ToList())starts.Remove(k);
                foreach(string k in requests.Where(x=>x.Value.Time<DateTime.UtcNow.AddMinutes(-10)).Select(x=>x.Key).ToList())requests.Remove(k);
            }
            Error="";
        }catch(Exception ex){Error="日志不可用 · "+ex.GetType().Name;}
        finally{if(stmt!=IntPtr.Zero)sqlite3_finalize(stmt);if(db!=IntPtr.Zero)sqlite3_close(db);}
    }
}
}
