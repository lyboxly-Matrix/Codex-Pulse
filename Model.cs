using System;
using System.Linq;
using System.Collections.Generic;

namespace Pulse {
internal class Quality {
    static readonly string[] Labels={"待评估","糟糕","较差","一般","良好","优秀"};
    static readonly string[] Colors={"A0B9AB","FF756F","FF986A","FFD16C","A1FFBC","56FF76"};
    public int Score;
    public string Basis;
    public string Label {get{return Labels[Score];}}
    static readonly string[] ClassicColors={"96B0C6","FF756F","FF986A","FFD16C","67C8FF","59EAC2"};
    public string Color {get{return Colors[Score];}}
    public string ClassicColor { get{return ClassicColors[Score];} }
    Quality(int score,string reason){Score=score;Basis=reason;}
    public string Stability="待评估",StabilityInfo="没有近期会话数据",Evidence="";
    public int StableScore;
    public string StableColor(bool matrix){return matrix?Colors[StableScore]:ClassicColors[StableScore];}
    public static string Name(int n){return Labels[n];}
    public static Quality Result(int score,string message,int stable,string why,string info){
        return new Quality(score,message){StableScore=stable,Stability=Labels[stable],StabilityInfo=why,Evidence=info};
    }
}
// Only independent observations enter the window. UI refreshes never count as samples.
internal sealed class Samples {
    internal class Dot {public DateTime Time;public int? Handshake,Response;public int Failed;public bool Timeout;}
    readonly List<Dot> dots=new List<Dot>();
    string route="";
    public int Interval(DateTime now){
        return dots.Count(x=>x.Response.HasValue&&(now-x.Time).TotalSeconds<90)<3?5:10;
    }
    public DateTime Since {get;private set;}
    public void Reset(DateTime since){dots.Clear();route="";Since=since;}
    public void Record(Probe p){
        if(p.At==DateTime.MinValue||p.At<Since)return;
        if(route!=""&&route!=p.Route)Reset(p.At);
        route=p.Route;
        if(dots.Any(x=>x.Time==p.At))return;
        dots.Add(new Dot{Time=p.At,Handshake=p.Total,Response=p.HeaderMs,Failed=p.HeaderTimeout?7:p.Failure,Timeout=p.HeaderTimeout||p.TimedOut});
        Trim(p.At);
    }
    public void RecordHeader(DateTime at,int ms){
        if(at<Since||dots.Count>0&&dots[dots.Count-1].Time>=at)return;
        dots.Add(new Dot{Time=at,Response=ms,Failed=-1});Trim(at);
    }
    public void RecordTimeout(DateTime at){
        if(at<Since||dots.Count>0&&dots[dots.Count-1].Time>=at)return;
        dots.Add(new Dot{Time=at,Failed=7,Timeout=true});Trim(at);
    }
    static string Variation(List<double> values){
        if(values.Count<3)return "";
        var ranked=values.OrderBy(x=>x).ToArray();
        var jumps=new List<double>();
        for(int i=1;i<values.Count;i++)jumps.Add(Math.Abs(values[i]-values[i-1]));
        return "，P95 "+View.Format(ranked[(int)Math.Ceiling(.95*ranked.Length)-1])+
            "，相邻差中位 "+View.Format(Median(jumps));
    }
    void Trim(DateTime now){
        while(dots.Count>0&&((now-dots[0].Time).TotalSeconds>120||dots.Count>48||now<dots[0].Time))dots.RemoveAt(0);
    }
    static double Median(List<double> v){
        var copy=v.ToArray();Array.Sort(copy);int n=copy.Length;
        return (copy[(n-1)/2]+copy[n/2])/2;
    }
    static int Bucket(double ms,bool hot){
        if(hot)return ms<250?5:ms<600?4:ms<1200?3:ms<3000?2:1;
        return ms<500?5:ms<1200?4:ms<2500?3:ms<6000?2:1;
    }
    public Quality Rate(Machine m,List<Hit> rows,string error,Doctor d,DateTime now){
        Trim(now);
        var ws=new List<double>();var warm=new List<double>();var cold=new List<double>();
        int consecutive=0,timeouts=0;
        for(int i=dots.Count-1;i>=0;i--){
            var x=dots[i];
            if(x.Timeout)timeouts++;
            if(x.Failed>=0&&i==dots.Count-1-consecutive)consecutive++;
            if(x.Response.HasValue&&warm.Count<7&&(now-x.Time).TotalSeconds<=90)warm.Add(x.Response.Value);
            if(x.Handshake.HasValue&&cold.Count<5)cold.Add(x.Handshake.Value);
        }
        var recover=new Dictionary<string,DateTime>();
        var retries=new Dictionary<string,int>();
        bool hard=false,pending=false,hasData=false;
        string service="";
        int issues=0,ok=0;
        double goodSpan=0,lastData=999,afterRecovery=999;
        Hit next=null;
        if(error==""&&m!=null&&m.Count>0)for(int i=rows.Count-1;i>=0;i--){
            var x=rows[i];double age=(now-x.Time).TotalSeconds;
            if(age>120||x.Time<Since)break;
            if(age< -1)continue;
            if(x.Kind=="ok"||x.Kind=="data"){
                recover[x.Key]=x.Time;hasData=true;ok++;lastData=Math.Min(age,lastData);goodSpan=Math.Max(goodSpan,age);
                if(x.Kind=="ok"&&x.Duration>=0&&ws.Count<5&&
                   (Since==DateTime.MinValue||x.Duration<=(x.Time-Since).TotalMilliseconds))ws.Add(x.Duration);
            }
            if(x.Level>=2&&age<=90&&(x.Detail??"").StartsWith("HTTP ")&&!recover.ContainsKey(x.Key)&&service=="")
                service=x.Detail;
            if(x.Level>=2&&!(x.Detail??"").StartsWith("HTTP ")){
                if(x.Kind=="fail"&&next!=null&&next.Kind=="retry"&&next.Key==x.Key&&(next.Time-x.Time).TotalSeconds<2)continue;
                issues++;
                DateTime restored;
                if(recover.TryGetValue(x.Key,out restored))afterRecovery=Math.Min(afterRecovery,(now-restored).TotalSeconds);
                else if(age<=90){
                    pending=true;
                    int n;retries.TryGetValue(x.Key,out n);if(x.Kind=="retry")n++;retries[x.Key]=n;
                    if(n>=3||x.Kind=="fallback"||(x.Label??"").Contains("5/5"))hard=true;
                }
            }
            next=x;
        }
        int stable=0;
        string why="近两分钟缺少可用的会话记录";
        if(pending){
            stable=hard?1:2;why=hard?"连续重试或回退，未见同会话恢复":"实际连接异常，未见同会话恢复";
        }else if(service!=""){
            stable=0;why=service+" · 请求受阻，暂缓评估会话稳定性，不归为网络断线";
        }else if(afterRecovery<999){
            stable=afterRecovery<10?2:afterRecovery<30?3:4;
            why="近 2 分钟异常 "+issues+" 次，已观察到同会话恢复";
        }else if(hasData&&lastData<=90){
            stable=issues>0?3:ok>=3&&goodSpan-lastData>=30?5:ok>=2?4:0;
            why=issues>0?"曾有异常，缺少同会话恢复证据":(ok+" 条握手或输出事件，近 2 分钟未见连接异常");
        }
        if(m==null||m.Count==0)return Quality.Result(0,"等待进程",0,"未发现 Codex 进程","");
        if(m.Online==false)return Quality.Result(1,"网卡离线",1,"没有可用的网络接口","");
        if(m.Listening==false)return Quality.Result(1,"本机代理未监听",stable,why,"入口 TCP 缺少对应的本机监听端口");
        string info=(warm.Count>0?"HTTPS 响应中位 "+View.Format(Median(warm))+"（"+warm.Count+" 次）"+"，最近一次 "+View.Format(warm[0])+Variation(warm):"暂无 HTTPS 响应样本")+
            (cold.Count>0?"\n独立建连中位 "+View.Format(Median(cold))+"（"+cold.Count+" 次）":"")+
            (ws.Count>0?"\n实际握手中位 "+View.Format(Median(ws))+"（"+ws.Count+" 次）"+Variation(ws):"")+
            (dots.Count>0?"\n近 2 分钟对照超时 "+timeouts+"/"+dots.Count+"（"+(100.0*timeouts/dots.Count).ToString("0.#")+"%）":"")+
            (service!=""?"\n"+service+" · 服务或网关响应，不按断网计分":"");
        if(pending)return Quality.Result(hard?1:2,hard?"连续重试或回退":"会话异常待恢复",stable,why,info);
        if(consecutive>=2)return Quality.Result(hasData?2:1,"连续对照失败",stable,why,info);
        if(consecutive==1&&dots.Last().Timeout&&(!hasData||lastData>(now-dots.Last().Time).TotalSeconds))
            return Quality.Result(0,"对照超时 · 待复核",stable,why,info);
        if(d!=null&&!d.HttpError&&d.Success==false&&(now-d.At).TotalSeconds<60&&!hasData)return Quality.Result(2,"官方握手异常",stable,why,info);
        bool real=ws.Count>=3;
        bool hot=!real&&warm.Count>=3;
        var samples=real?ws:hot?warm:cold;
        if(samples.Count<3){
            var preview=warm.Count>0?warm:ws.Count>0?ws:cold;
            string name=warm.Count>0?"响应":ws.Count>0?"握手":"建连";
            string reason=preview.Count==0?"等待网络样本":name+" "+View.Format(preview[0])+" · 采样 "+preview.Count+"/3";
            return Quality.Result(0,reason,stable,why,info);
        }
        double median=Median(samples);
        int rating=Bucket(median,hot);
        // Ignore a single peak. Two recent slow readings are strong enough to react early.
        int lastPair=Math.Max(Bucket(samples[0],hot),Bucket(samples[1],hot));
        if(lastPair<rating)rating=lastPair;
        if(samples.Count>=3){
            int newest=Bucket(samples[0],hot);
            if(newest>rating&&Bucket(samples[1],hot)>=newest)rating=Math.Min(newest,rating+1);
        }
        if(!real)rating=Math.Max(2,rating);
        if(hot&&cold.Count>=3&&Median(cold)>=2500)rating=Math.Min(3,rating);
        if(afterRecovery<10)rating=Math.Min(3,rating);
        else if(afterRecovery<30)rating=Math.Min(4,rating);
        string source=real?"实际握手":hot?"HTTPS":"对照建连";
        string basis=source+" 中位 "+View.Format(median);
        if(lastPair<Bucket(median,hot))basis=source+" 连续偏慢";
        if(hot&&cold.Count>=3&&Median(cold)>=2500)basis="多次建连较慢 · "+basis;
        if(afterRecovery<30)basis="恢复观察 · "+basis;
        return Quality.Result(rating,basis,stable,why,info);
    }
}
// Snapshot the selected log range on journal or filter changes. Only the rating
// and active alerts use the short rolling window; old successes never enter it.
internal sealed class SocketHistory {
    public readonly Hit Last,Success;
    public SocketHistory(List<Hit> rows,DateTime since=default(DateTime)){
        for(int i=rows.Count-1;i>=0;i--){
            Hit h=rows[i];
            if(h.Time<since)break;
            bool good=h.Kind=="ok"||(h.Kind=="data"&&h.ViaWS);
            if(Last==null&&(h.Layer==6||good))Last=h;
            if(good){Success=h;break;}
        }
    }
    public static string Issue(Hit h){
        if((h.Detail??"").StartsWith("HTTP "))return h.Detail;
        return h.Kind=="retry"?"正在重连":h.Kind=="fallback"?"回退 HTTP":"连接失败";
    }
    static string When(Hit h){
        return (h.Time.ToLocalTime().Date==DateTime.Today?"":"昨日 ")+h.Stamp+"  #"+h.ShortId;
    }
    public Layer Describe(DateTime now,Machine m,string error,Hit request){
        Hit last=Last;
        if(last!=null&&(now-last.Time).TotalHours>=24)last=null;
        Hit good=Success;
        if(good!=null&&(now-good.Time).TotalHours>=24)good=null;
        string prior=good==null?"近 24 小时没有可确认的 WebSocket 成功记录。":
            "上次成功 "+When(good)+(good.Kind=="ok"?" · 握手 HTTP 101":" · 收到输出");
        if(m==null)return new Layer(0,"读取中","正在读取本机会话记录。","");
        if(m.Count==0)return new Layer(0,"未运行","未检测到 Codex 进程。",prior);
        if(error!="")return new Layer(0,"日志异常",error,prior);
        if(m.Online==false)return new Layer(0,"网络离线","本机没有可用的网络接口。",prior);
        double age=last==null?double.MaxValue:(now-last.Time).TotalSeconds;
        if(last!=null&&last!=good){
            string text=When(last)+"  "+last.Label+" "+last.Detail;
            if(last.Kind=="start"){
                if(age<25)return new Layer(0,"建连中",text,"等待握手结果。");
                return new Layer(0,"结果未知",text,"尚未匹配到握手结果。"+prior);
            }
            if(age<=90)return new Layer(last.Level,Issue(last),text,prior);
            return new Layer(0,last.Kind=="fallback"?"曾回退":last.Kind=="retry"?"曾重试":"上次失败",
                text,"这是历史记录，尚无更新的 WebSocket 成功证据。"+prior);
        }
        if(good!=null&&age<60){
            string text=When(good)+(good.Kind=="ok"?"  握手成功 · HTTP 101"+
                (good.Duration<0?"":" · "+View.Format(good.Duration)):"  WSS 请求后收到模型输出。");
            return new Layer(1,"通信正常",text,"来自当前所选会话范围的近期记录。");
        }
        if(request!=null&&request.Kind=="req"&&request.ViaWS&&(now-request.Time).TotalSeconds<60)
            return new Layer(0,"等待响应",When(request)+"  已记录 WSS 请求，等待输出。",prior);
        if(good!=null)return new Layer(0,"空闲待命",prior,
            "近期没有新的握手或配对输出。连接可能复用，当前是否在线仍待确认。"){Idle=true};
        return new Layer(0,"尚无记录",prior,"等待带会话标识的握手或 WSS 输出。独立检测结果单独显示。");
    }
}
internal class View {
    public static string[] Names={"Codex","本机网络","本地 DNS","入口 TCP","代理隧道","TLS","WebSocket","响应流"};
    public Layer[] Nodes;
    public string Title,Sub;
    public int State,Focus;
    public Hit Last;
    // Keep the event behind the activity title, even if another session reported later.
    public Hit Activity;
    public static string Format(double ms){
        return ms>=1000?(ms/1000).ToString("0.00")+" s":ms<1?"<1 ms":ms.ToString("0")+" ms";
    }
    static double Age(Hit h){return h==null?double.MaxValue:(DateTime.UtcNow-h.Time).TotalSeconds;}
    static string Time(Hit h){return h==null?"":h.Stamp+"  ·  #"+h.ShortId+"  ";}
    public View(Machine m, Probe p, List<Hit> rows,string error,Doctor d,SocketHistory sockets){
        Nodes=(Layer[])p.L.Clone();var l=Nodes;
        l[0]=m==null?Layer.Missing("正在获取进程列表。"):m.Count==0?new Layer(0,"未运行","未检测到 codex.exe。","启动 ChatGPT 的 Codex 工作区后自动接入。"):
            new Layer(1,m.Count+" 进程","检测到 "+m.Count+" 个 Codex 进程。"+(m.Links<0?"":("IPv4 已连接 "+m.Links+" 条，其中本机回环 "+m.Local+" 条。")),"进程连接数包含本机通信和其他服务，不能直接当成模型会话数。");
        l[1]=m==null||!m.Online.HasValue?Layer.Missing("未获取网络接口状态。"):m.Online.Value?
            new Layer(1,"已启用","Windows 检测到活动网络接口。","接口可用不代表外网可达。可点击入口 TCP 与 TLS 查看独立探测结果。"):
            new Layer(3,"无连接","Windows 未发现活动的非回环网络接口。","检查网线、无线网络和虚拟网卡状态。");
        bool stale=p.At!=DateTime.MinValue&&(DateTime.UtcNow-p.At).TotalSeconds>150;
        if(stale)for(int i=2;i<=5;i++)l[i]=new Layer(0,"已过期",p.At.ToLocalTime().ToString("HH:mm:ss")+"  "+l[i].Text,"正在等待新探测，旧结果不参与当前判断。");
        if(m!=null&&m.Listening==false){
            l[3]=new Layer(3,"未监听","Windows 未发现本机代理端口 "+m.LocalPort+" 的 IPv4 监听。","检查本机代理是否退出或端口发生变化。独立探测与实际会话状态分开判断。");
            l[4]=l[5]=Layer.Missing("入口已变化，等待重新探测。");
        }
        Last=rows.LastOrDefault();Activity=Last;
        var w=rows.LastOrDefault(x=>x.Layer==6);
        var a=rows.LastOrDefault(x=>x.Layer==7);
        var data=rows.LastOrDefault(x=>x.Kind=="data");
        Hit activeErrors=null;
        var recovered=new HashSet<string>();
        for(int k=rows.Count-1;k>=0;k--){
            var x=rows[k];if(Age(x)>90)break;
            if(x.Kind=="ok"||x.Kind=="data")recovered.Add(x.Key);
            else if(x.Level>=2&&!recovered.Contains(x.Key)){activeErrors=x;break;}
        }
        bool usable=error==""&&m!=null&&m.Count>0;
        l[6]=sockets.Describe(DateTime.UtcNow,m,error,a);
        l[7]=a==null?Layer.Missing("尚未观察到响应事件。"):new Layer(0,"空闲",Time(a)+a.Label+"  "+a.Detail,"超过 60 秒没有新事件时显示空闲，不判为断网。");
        if(usable&&Age(a)<=60){
            if(a.Kind=="data")l[7]=new Layer(1,"有输出",Time(a)+"观察到模型输出事件。","输出事件来自 Codex 日志。事件间隔受推理和工具执行影响，不等于网络延迟。");
            if(a.Kind=="req")l[7]=new Layer(0,"等待中",Time(a)+"观察到请求，暂未匹配输出。","请求到首个输出事件的间隔包含服务器处理时间，不等于首字延迟。");
        }
        if(usable&&activeErrors!=null){
            Hit e=activeErrors;
            l[e.Layer]=new Layer(e.Level,e.Layer==6?SocketHistory.Issue(e):e.Kind=="fallback"?"回退":e.Kind=="retry"?"重试":"失败",Time(e)+e.Label+" · "+e.Detail,
                e.Detail=="HTTP 429"?"服务限制请求频率。稍后重试，避免重复请求。":e.Detail=="HTTP 401"?"检查 Codex 登录状态。":e.Detail.StartsWith("HTTP 5")?"检查服务和上游网关状态。":"同一会话暂未观察到恢复。可执行深度检测，核对独立连接结果。");
        }
        if(d!=null&&d.Success.HasValue&&(DateTime.UtcNow-d.At).TotalSeconds<120){
            l[6].Tip="官方对照 "+d.At.ToLocalTime().ToString("HH:mm:ss")+"  "+d.Result+"。"+d.Hint+"。";
        }
        if(m==null)Set(0,0,"正在连接监视器","读取本机进程与连接事件");
        else if(!usable)Set(0,0,m.Count==0?"等待 Codex 启动":"日志暂不可用",error!=""?error:"未发现 codex.exe，保留历史记录");
        else if(activeErrors!=null){
            var e=activeErrors;Activity=e;
            Set(e.Level,e.Layer,(e.Detail??"").StartsWith("HTTP ")?e.Label:e.Kind=="fallback"?"已回退至 HTTP":e.Kind=="retry"?(e.Layer==6?"建连期间重试 ":"响应流重试 ")+e.Label.Split(' ').Last():e.Label,Time(e)+e.Detail+"  ·  尚未观察到同会话恢复");
        }else if(l[1].State==3)Set(2,1,"网络接口不可用","Windows 未发现活动网卡");
        else if(Last!=null&&Last.Kind=="start"&&Age(Last)<25)Set(0,6,"正在建立连接",Time(Last)+"等待 WebSocket 握手");
        else if(Last!=null&&Last.Kind=="req"&&Age(Last)<60)Set(0,7,"等待模型响应",Time(Last)+"请求已记录  ·  "+Paths.Age(Last.Time));
        else if(Age(data)<60){Activity=data;Set(1,7,"响应流活跃",Time(data)+"收到输出  ·  "+Paths.Age(data.Time));}
        else if(Age(w)<60&&w.Kind=="ok"){Activity=w;Set(1,6,"握手成功",Time(w)+"HTTP 101");}
        else Set(0,7,"空闲监测中",Last==null?"近 24 小时没有可识别的会话事件":"最近记录  "+Time(Last)+Last.Label);
        if(usable&&activeErrors==null&&l[1].State!=3){
            if(m.Listening==false)Focus=3;
            else if(!stale&&p.Failure>=0)Focus=p.Failure;
            else if(d!=null&&d.Success==false&&(DateTime.UtcNow-d.At).TotalSeconds<90)Focus=6;
        }
    }
    void Set(int state,int focus,string title,string sub){State=state;Focus=focus;Title=title;Sub=sub;}
}
}
