using System;
using System.IO;
using System.Text;
using System.Linq;
using System.Collections.Generic;
using System.Runtime.InteropServices;

namespace Pulse {
internal static class TrendTests {
    const string SqliteEnv="winsqlite3.dll";
    [DllImport(SqliteEnv,CallingConvention=CallingConvention.Cdecl)] static extern int sqlite3_open_v2(byte[] path,out IntPtr db,int flags,IntPtr v);
    [DllImport(SqliteEnv,CallingConvention=CallingConvention.Cdecl)] static extern int sqlite3_close(IntPtr db);
    [DllImport(SqliteEnv,CallingConvention=CallingConvention.Cdecl)] static extern int sqlite3_exec(IntPtr db,byte[] sql,IntPtr callback,IntPtr arg,IntPtr error);
    static byte[] Utf(string s){return Encoding.UTF8.GetBytes(s+"\0");}
    static string home;
    static DateTime now=DateTime.UtcNow;
    static int checks=0;
    static void Test(bool pass,string message){if(!pass)throw new Exception(message);checks++;}
    static void Exec(string name,string sql){
        IntPtr db;
        int status=sqlite3_open_v2(Utf(Path.Combine(home,name)),out db,6,IntPtr.Zero);
        Test(status==0,"sqlite create "+status);
        try{status=sqlite3_exec(db,Utf(sql),IntPtr.Zero,IntPtr.Zero,IntPtr.Zero);Test(status==0,"sqlite exec "+status);}
        finally{sqlite3_close(db);}
    }
    static string NewDb="CREATE TABLE logs(id INTEGER PRIMARY KEY, ts INTEGER,ts_nanos INTEGER,thread_id TEXT,target TEXT,feedback_log_body TEXT);";
    static string Sql(int id,long d,string kind,string body){
        return "INSERT INTO logs VALUES("+id+","+d+",12,'synthetic-123456789','"+kind+"','"+body+"');";
    }
    static void Rotation(){
        long ts=Paths.Unix-300;string retry="codex_core::responses_retry";
        string first="retrying response stream status=429 retries=1 max_retries=5";
        Exec("logs_1.sqlite",NewDb+Sql(1,ts,"feedback_tags","endpoint=\"/responses\"")+Sql(2,ts+1,retry,first));
        var j=new Journal{Trends=new ReconnectBook(Path.Combine(home,"synthetic.csv"))};
        j.Read();Test(j.Error==""&&j.All.Count==2&&j.All[1].Detail=="HTTP 429","first read "+j.Error);
        Exec("logs_1.sqlite",Sql(3,ts+2,retry,"retrying response stream connection reset retries=1 max_retries=5"));
        Exec("logs_2.sqlite",NewDb+Sql(100,ts,"feedback_tags","endpoint=\"/responses\"")+Sql(101,ts+1,retry,first)+Sql(102,ts+3,retry,"retrying response stream retries=1 max_retries=5"));
        Exec("logs_3.sqlite","CREATE TABLE temp_ignore(n int);");
        j.Discover();j.Read();
        var c=j.Trends.Series.Read(now,1,"").Total;
        Test(c.Requests==1&&c.Attempts==3&&c.Rounds==3&&c.TransportRounds==1&&c.UnknownRounds==1&&c.ServiceRounds==1&&c.LimitedRounds==1,"rotation counts "+c.Rounds+" "+j.Error);
        Test(j.All.Last().Detail=="原因未明","generic cause");
        j.Read();Test(j.Trends.Series.Read(now,1,"").Total.Requests==1,"dedup");
        Exec("logs_2.sqlite",Sql(103,ts+4,retry,"retrying response stream retries=1 max_retries=5 error_kind=\"request_timeout\""));
        j.Read();
        Test(j.Trends.Series.Read(now,1,"").Total.TimeoutRounds==1,"incremental timeout");
        var loaded=new ReconnectBook(Path.Combine(home,"synthetic.csv"));loaded.Restore(now);
        Test(loaded.Series.Read(now,1,"").Total.TimeoutRounds==1,"restored timeout");
        string csv=File.ReadAllText(Path.Combine(home,"synthetic.csv"));
        Test(!csv.Contains("synthetic-")&&!csv.Contains("error_kind")&&!csv.Contains("request_timeout")&&!csv.Contains("retrying"),"no raw log");
        Exec("logs_2.sqlite","ALTER TABLE logs RENAME TO oldlogs;"+NewDb+
            Sql(1,ts+5,retry,"retrying response stream retries=1 max_retries=5 HTTP 503")+
            Sql(200,ts+6,"feedback_tags","endpoint=\"/responses\""));
        j.Read();var replacement=j.Trends.Series.Read(now,1,"").Total;
        Test(replacement.ServerRounds==1&&replacement.Requests==2,"replacement same filename larger cursor");
    }
    static void Migration(){
        string path=Path.Combine(home,"v1.csv");
        string old="utc,session_token,log_id,event,attempt\r\n"+now.AddDays(-2).ToString("o")+",,0,coverage,0\r\n"+now.AddSeconds(-60).ToString("o")+",s1,1,retry,1\r\n"+now.AddSeconds(-90).ToString("o")+",s2,2,retry,1\r\n";
        File.WriteAllText(path,old,Encoding.UTF8);
        var archive=new ReconnectBook(path);
        archive.Restore(now);
        Test(archive.Series.Read(now,1,"").Total.UnknownRounds==2,"legacy unknown");
        archive.Merge(new List<ReconnectEvent>{new ReconnectEvent(now.AddSeconds(-60),33,"s1","retry",1,RetryCause.Server)},now.AddDays(-1),now);
        var c=archive.Series.Read(now,1,"").Total;
        Test(archive.Warning==""&&c.Rounds==2&&c.ServerRounds==1&&c.UnknownRounds==1,"enriched archive "+archive.Warning);
        Test(File.ReadAllText(path+".v1.bak")==old,"v1 backup");
        var restored=new ReconnectBook(path);restored.Restore(now);
        Test(restored.Series.Read(now,1,"").Total.ServerRounds==1,"upgraded resume");
        string brokenPath=Path.Combine(home,"broken.csv");File.WriteAllText(brokenPath,"invalid");
        var broken=new ReconnectBook(brokenPath);
        broken.Merge(new List<ReconnectEvent>(),now.AddDays(-1),now);
        Test(File.ReadAllText(brokenPath)=="invalid"&&broken.Warning!="","preserve corrupt");
    }
    static void Group(){
        var book=new ReconnectBook(null);var list=new List<ReconnectEvent>();DateTime start=now.AddDays(-1);
        for(int i=0;i<512;i++)list.Add(new ReconnectEvent(start.AddSeconds(i),i,"A","req",0));
        list.Add(new ReconnectEvent(start.AddSeconds(512),512,"A","retry",1,RetryCause.Auth));
        book.Merge(list,start,now);
        var prior=book.Series;
        book.Merge(new List<ReconnectEvent>{
            new ReconnectEvent(start.AddSeconds(513),513,"A","retry",2,RetryCause.Server),
            new ReconnectEvent(start.AddSeconds(514),514,"B","retry",1,RetryCause.Limited),
            new ReconnectEvent(start.AddSeconds(515),515,"A","fallback",0),
            new ReconnectEvent(start.AddSeconds(516),516,"A","retry",3,RetryCause.Timeout),
            new ReconnectEvent(start.AddSeconds(517),517,"A","retry",1,RetryCause.Forbidden)
        },DateTime.MinValue,now);
        var counts=book.Series.ReadRange(start.AddSeconds(511),start.AddSeconds(517),"");
        Test(counts.Attempts==4&&counts.Rounds==3&&counts.Requests==1&&counts.ServiceRounds==2&&counts.AuthRounds==1&&counts.LimitedRounds==1&&counts.TimeoutRounds==1&&counts.Fallbacks==1,"range");
        Test(prior.Read(now,24,"").Total.Attempts==1&&prior.Read(now,24,"").Total.Requests==512,"immutable snapshot");
        Test(book.Series.ReadRange(start.AddSeconds(513),start.AddSeconds(515),"A").Rounds==0,"boundary");
        Test(book.Series.Read(now,24,"A").Total.ForbiddenRounds==1,"session filter");
        var rand=new Random(123);int step=518;
        for(int k=0;k<110;k++){
            int amount=rand.Next(1,100);
            list.Clear();
            for(int i=0;i<amount;i++,step++)list.Add(new ReconnectEvent(start.AddSeconds(step),step,"C","req",0));
            book.Merge(list,DateTime.MinValue,now);
        }
        Test(book.Series.Read(now,24,"C").Total.Requests==step-518,"paged append");
    }
    public static void RunAll(){
        home=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"fixtures-"+Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(home);
        Environment.SetEnvironmentVariable("CODEX_HOME",home);
        Test(Paths.Home==home,"test isolation");
        Test(Journal.Cause("retrying response stream retries=1 max_retries=5")==RetryCause.Unknown,"no false transport");
        Test(Journal.Cause("retrying response stream request_timeout status=429")==RetryCause.Limited,"precedence");
        Test(Journal.Cause("HTTP/1.1 401 Unauthorized")==RetryCause.Auth,"401");
        Test(Journal.Cause("\"status_code\": 403")==RetryCause.Forbidden,"403");
        Test(Journal.Cause("response status 503")==RetryCause.Server,"503");
        Test(Journal.Cause("http_status=404")==RetryCause.OtherHttp,"404");
        Test(Journal.Cause("stream disconnected before completion")==RetryCause.Transport,"disconnected");
        Test(Journal.Cause("request_timeout")==RetryCause.Timeout,"timeout");
        Test(Journal.Cause("retrying response stream timeout=30000")==RetryCause.Unknown,"configuration does not prove a timeout");
        Test(Journal.Cause("status code: 502")==RetryCause.Server,"status alias");
        Group();Migration();Rotation();
        Console.WriteLine("PASS {0} checks",checks);
    }
}
}
