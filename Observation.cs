using System;
using System.IO;
using System.Text;
using System.Globalization;
using System.Linq;
using System.Collections.Generic;

namespace Pulse {
// The before window ends at the file change. The after window starts only
// when a newer bundled Codex process has actually been observed. The gap
// belongs to neither period. No command line, proxy address or request ID.
internal sealed class Observation {
    readonly string path;
    readonly object gate=new object();
    DateTime applied,started,nextCheck;
    string tag="",warning="";
    bool valid;
    static readonly int[] minutes={10,60,1440};
    // Three pairs of aggregate handshake timings only. Do not retain session
    // IDs, individual timings or conversation data for comparison.
    string[] latency=new string[6];
    public Observation(string file){
        path=file;
        try{
            if(file==null||!File.Exists(file))return;
            if(new FileInfo(file).Length>512)throw new InvalidDataException();
            var parts=File.ReadAllText(file).Split('|');
            if((parts.Length!=3&&parts.Length!=9)||!parts[0].StartsWith("config.toml.pulse-before-")||
               Path.GetFileName(parts[0])!=parts[0])throw new InvalidDataException();
            var change=new DateTime(long.Parse(parts[1],CultureInfo.InvariantCulture),DateTimeKind.Utc);
            var restart=new DateTime(long.Parse(parts[2],CultureInfo.InvariantCulture),DateTimeKind.Utc);
            if(change==DateTime.MinValue||change>DateTime.UtcNow||
                (restart!=DateTime.MinValue&&restart<=change))throw new InvalidDataException();
            if(parts.Length==9)for(int i=0;i<6;i++){
                string v=parts[3+i];
                if(v.Length==0)continue;
                if(v!="-"&&!System.Text.RegularExpressions.Regex.IsMatch(v,@"^\d{1,9},\d{1,6},\d{1,6}$"))throw new InvalidDataException();
                latency[i]=v;
            }
            tag=parts[0];applied=change;started=restart;
        }catch{warning="上次优化观察记录无法读取。";}
    }
    void Save(){
        if(path==null)return;
        string tmp=path+"."+Guid.NewGuid().ToString("N")+".tmp";
        try{
            Directory.CreateDirectory(Path.GetDirectoryName(path));
            if(tag==""){
                if(File.Exists(path))File.Delete(path);
            }else{
                File.WriteAllText(tmp,tag+"|"+applied.Ticks.ToString(CultureInfo.InvariantCulture)+"|"+
                    started.Ticks.ToString(CultureInfo.InvariantCulture)+"|"+string.Join("|",latency),new UTF8Encoding(false));
                if(File.Exists(path))File.Replace(tmp,path,null);else File.Move(tmp,path);
            }
            warning="";
        }catch{warning="观察记录无法保存，仅本次运行有效。";}
        finally{try{if(File.Exists(tmp))File.Delete(tmp);}catch{}}
    }
    public void Register(Tuner tuner){
        if(!tuner.Applied&&!tuner.Restored)return;
        lock(gate){
            tag=tuner.Applied?Path.GetFileName(tuner.Backup):"";
            latency=new string[6];
            applied=tuner.AppliedAt;started=nextCheck=DateTime.MinValue;valid=tuner.Applied;
            Save();
        }
    }
    static string Timing(List<Hit> data,DateTime from,DateTime until){
        var values=data.Where(h=>h.Time>=from&&h.Time<until&&h.Kind=="ok"&&h.Duration>=0&&
            h.Duration<=(h.Time-from).TotalMilliseconds).Select(h=>h.Duration).OrderBy(x=>x).ToArray();
        int n=values.Length;
        if(n<3)return "-";
        return String.Format(CultureInfo.InvariantCulture,"{0},{1:0},{2:0}",n,
            (values[(n-1)/2]+values[n/2])/2,values[(int)Math.Ceiling(.95*n)-1]);
    }
    public void Inspect(DateTime now,DateTime clientSince,Func<string> currentBackup,List<Hit> data=null){
        lock(gate){
            if(tag==""||now-applied>TimeSpan.FromDays(7))return;
            bool restart=started==DateTime.MinValue&&clientSince>applied&&clientSince<=now;
            if(now>=nextCheck||restart&&valid){
                nextCheck=now.AddMinutes(1);
                valid=Path.GetFileName(currentBackup())==tag;
            }
            if(!valid)return;
            if(restart)started=clientSince;
            bool changed=restart;
            if(data!=null)for(int i=0;i<6;i++){
                if(latency[i]!=null)continue;
                var duration=TimeSpan.FromMinutes(minutes[i/2]);
                var from=i%2==0?applied-duration:started;
                if(from==DateTime.MinValue||now<from+duration)continue;
                // The journal retains 24h. Never use a partial window after
                // a prolonged suspend or late launch.
                latency[i]=now-from>TimeSpan.FromHours(24).Add(TimeSpan.FromSeconds(10))?"-":Timing(data,from,from+duration);
                changed=true;
            }
            if(changed)Save();
        }
    }
    public string Describe(DateTime now,ReconnectSeries history,string logError){
        DateTime change,restart;
        string note;
        string[] timings;
        lock(gate){
            if(tag==""||now-applied>TimeSpan.FromDays(7))return warning;
            if(!valid)return "配置或备份待核对，暂停优化对比。";
            if(started==DateTime.MinValue)return "已应用，等待 Codex 完全重启。"+warning;
            change=applied;restart=started;note=warning;timings=(string[])latency.Clone();
        }
        if(history==null||!string.IsNullOrEmpty(logError))return "日志不可用，暂停优化对比。";
        var s=new StringBuilder("优化观察 · 全部会话 · ").Append(restart.ToLocalTime().ToString("MM-dd HH:mm")).Append(" 起");
        for(int i=0;i<minutes.Length;i++){
            var span=TimeSpan.FromMinutes(minutes[i]);
            s.AppendLine().Append(minutes[i]==10?"10 分钟":minutes[i]==60?"1 小时":"24 小时").Append("   ");
            if(now<restart+span){s.Append("观察中");continue;}
            if(history.Since==DateTime.MinValue||history.Since>change-span){s.Append("历史覆盖不足");continue;}
            var a=history.ReadRange(change-span,change,"");
            var b=history.ReadRange(restart,restart+span,"");
            if(a.Requests<10||b.Requests<10){
                s.AppendFormat("样本不足（请求 {0} → {1}）",a.Requests,b.Requests);continue;
            }
            s.AppendFormat("每百请求重连 {0} → {1}  ·  请求 {2} → {3}",a.Rate,b.Rate,a.Requests,b.Requests);
            s.AppendFormat("\n    传输 {0} → {1}  ·  HTTP {2} → {3}  ·  未明 {4} → {5}  ·  回退 {6} → {7}",
                a.TransportRounds,b.TransportRounds,a.ServiceRounds,b.ServiceRounds,a.UnknownRounds,b.UnknownRounds,a.Fallbacks,b.Fallbacks);
            s.AppendFormat("\n    每百请求明确超时 {0:0.##} → {1:0.##}",100.0*a.TimeoutRounds/a.Requests,100.0*b.TimeoutRounds/b.Requests);
            var left=timings[i*2];var right=timings[i*2+1];
            if(left!=null&&left!="-"&&right!=null&&right!="-"){
                var p=left.Split(',');var q=right.Split(',');
                s.AppendFormat("\n    握手 {0} → {1} 次  ·  P50 {2} → {3} ms  ·  P95 {4} → {5} ms",p[0],q[0],p[1],q[1],p[2],q[2]);
            }
        }
        return s.Append("\n对比应用前与重启后的同等时长，反映观察结果。").Append(note).ToString();
    }
}
}
