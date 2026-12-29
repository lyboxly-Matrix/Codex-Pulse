using System;
using System.Net;
using System.Net.NetworkInformation;
using System.Net.Sockets;
using System.Net.Security;
using System.Security.Authentication;
using System.Text;
using System.IO;
using System.Linq;
using System.Diagnostics;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using Microsoft.Win32;
[assembly:System.Runtime.Versioning.TargetFramework(".NETFramework,Version=v4.8")]
namespace Pulse {
internal class Layer {
    public int State; // 0 unknown, 1 verified, 2 attention, 3 failure
    public bool Idle;
    public int Tint {get{return Idle?4:State;}}
    public string Value,Text,Tip;
    public Layer(int s,string v,string text,string tip){State=s;Value=v;Text=text;Tip=tip;}
    public static Layer Missing(string why){return new Layer(0,"未测",why,"缺少证据，暂不判断此层。");}
}
internal class Machine {
    public string Exe="";
    public int Count,Links=-1,Local=-1;
    public bool? Online,Listening;
    public int LocalPort;
    public string ProxyKey="";
    // Earliest observed start of the desktop client's bundled process. Do not
    // infer a restart from a connection count or a single missed sample.
    public DateTime ClientSince;
    public bool ChangedFrom(Machine before){
        return before!=null&&(LocalPort!=before.LocalPort||ProxyKey!=before.ProxyKey||
            (Listening!=before.Listening&&(Listening==false||before.Listening==false))||
            (Online!=before.Online&&(Online==false||before.Online==false))||(Count==0)!=(before.Count==0)||
            (ClientSince!=DateTime.MinValue&&before.ClientSince!=DateTime.MinValue&&ClientSince!=before.ClientSince));
    }
    public DateTime SampleAt=DateTime.UtcNow;
    [DllImport("iphlpapi.dll")] static extern uint GetExtendedTcpTable(IntPtr p,ref int size,bool sort,int family,int type,uint reserved);
    public static Machine Sample(){
        Machine m=new Machine();var ids=new HashSet<int>();
        try{m.Online=NetworkInterface.GetIsNetworkAvailable();}catch{}
        try{
            var entry=Probe.Settings(true);
            if(entry!=null)m.ProxyKey=entry.Authority;
            if(entry!=null&&entry.Host=="127.0.0.1")m.LocalPort=entry.Port;
        }catch{m.ProxyKey="unknown";}
        foreach(Process p in Process.GetProcessesByName("codex"))using(p){
            try{string path=p.MainModule.FileName;
                if(path.IndexOf(@"\WindowsApps\OpenAI.Codex_",StringComparison.OrdinalIgnoreCase)>0&&path.EndsWith(@"\app\resources\codex.exe",StringComparison.OrdinalIgnoreCase)){
                    m.Exe=path;
                    var start=p.StartTime.ToUniversalTime();
                    if(m.ClientSince==DateTime.MinValue||start<m.ClientSince)m.ClientSince=start;
                }
                ids.Add(p.Id);
            }catch{try{ids.Add(p.Id);}catch{}}
        }
        m.Count=ids.Count;
        if(ids.Count==0)return m;
        try{
            int size=0;GetExtendedTcpTable(IntPtr.Zero,ref size,false,2,5,0);
            if(size<=4||size>33554432)return m;
            IntPtr buf=Marshal.AllocHGlobal(size);
            try{
                if(GetExtendedTcpTable(buf,ref size,false,2,5,0)!=0)return m;
                int count=Marshal.ReadInt32(buf);
                m.Local=0;m.Links=0;
                if(m.LocalPort>0)m.Listening=false;
                for(int i=0;i<count&&4+24*(i+1)<=size;i++){
                    int a=4+24*i;
                    if(m.LocalPort>0&&Marshal.ReadInt32(buf,a)==2&&
                        Marshal.ReadByte(buf,a+8)*256+Marshal.ReadByte(buf,a+9)==m.LocalPort&&
                        (Marshal.ReadInt32(buf,a+4)==0||Marshal.ReadInt32(buf,a+4)==0x0100007F))m.Listening=true;
                    if(Marshal.ReadInt32(buf,a)==5&&ids.Contains(Marshal.ReadInt32(buf,a+20))){
                        m.Links++;
                        if(Marshal.ReadByte(buf,a+12)==127)m.Local++;
                    }
                }
            }finally{Marshal.FreeHGlobal(buf);}
        }catch{}
        return m;
    }
}
internal class Probe:IDisposable {
    public const string Host="chatgpt.com";
    public DateTime At;
    public Layer[] L=new Layer[8];
    public string Route="尚未探测",LastStep="准备",Http="";
    public bool Proxy;
    public int? Tcp,Tunnel,Tls;
    public int Failure=-1;
    public int? HeaderMs;
    public bool Restricted;
    public bool HeaderTimeout;
    public bool TimedOut;
    Task<IPAddress[]> dns;
    public string ProxyKey="";
    internal Func<string,Task<IPAddress[]>> Resolve=Dns.GetHostAddressesAsync;
    internal Func<Uri> ReadRoute=()=>Settings();
    internal bool SameProxy(){
        try{var entry=Settings(true);return Proxy&&entry!=null&&entry.Authority==ProxyKey;}
        catch{return false;}
    }
    TcpClient socket;
    SslStream channel;
    public bool Connected{get{return channel!=null;}}
    public void Dispose(){
        var c=System.Threading.Interlocked.Exchange(ref channel,null);
        var s=System.Threading.Interlocked.Exchange(ref socket,null);
        if(s!=null)try{s.Close();}catch{}
        if(c!=null)try{c.Dispose();}catch{}
    }
    public int? Total { get {return Tls.HasValue ? (Tcp??0)+(Tunnel??0)+Tls.Value : (int?)null;} }
    public Probe(){for(int i=0;i<8;i++)L[i]=Layer.Missing("等待对照探测。");}
    public static string Ms(long ms){return ms<1?"<1 ms":ms+" ms";}
    public static Uri Settings(bool explicitOnly=false){
        using(RegistryKey k=Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Internet Settings")){
            if(k==null)throw new InvalidOperationException();
            if(Convert.ToInt32(k.GetValue("ProxyEnable",0))==0){
                if(explicitOnly)return null;
                if(!String.IsNullOrWhiteSpace(k.GetValue("AutoConfigURL","") as string)) throw new NotSupportedException();
                var sys=WebRequest.GetSystemWebProxy();
                Uri target=new Uri("https://"+Host);
                if(sys!=null&&!sys.IsBypassed(target))return sys.GetProxy(target);
                return null;
            }
            string s=Convert.ToString(k.GetValue("ProxyServer","")).Trim();
            if(s.Contains("=")){
                var https=s.Split(';').FirstOrDefault(p=>p.Trim().StartsWith("https=",StringComparison.OrdinalIgnoreCase));
                if(https==null)throw new NotSupportedException();
                s=https.Substring(https.IndexOf('=')+1).Trim();
            }
            Uri uri;
            if(!Uri.TryCreate(s.Contains("://")?s:"http://"+s,UriKind.Absolute,out uri)||uri.Scheme!="http"||uri.Port<1||uri.UserInfo!="")throw new NotSupportedException();
            return uri;
        }
    }
    static async Task Await(Task op,int limit){
        if(await Task.WhenAny(op,Task.Delay(limit)).ConfigureAwait(false)!=op){
            Watch(op);throw new TimeoutException();
        }
        await op.ConfigureAwait(false);
    }
    static void Watch(Task t){t.ContinueWith(a=>{var ignore=a.Exception;},TaskContinuationOptions.OnlyOnFaulted);}
    async Task<IPAddress[]> ResolveHost(string host){
        IPAddress literal;
        if(IPAddress.TryParse(host,out literal))return new[]{literal};
        var lookup=Resolve(host);
        await Await(lookup,4000);
        if(lookup.Result.Length==0)throw new SocketException(11001);
        return lookup.Result;
    }
    async Task<IPAddress[]> DNS(bool direct){
        Stopwatch w=Stopwatch.StartNew();
        try{
            var ips=await ResolveHost(Host);
            L[2]=new Layer(1,Ms(w.ElapsedMilliseconds),"系统解析返回 "+ips.Length+" 个地址。首个为 "+ips[0],"只验证本机解析有返回，可能来自缓存。代理可在远端解析，地址真实性未验证。");
            return ips;
        }catch(Exception e){
            if(direct){Failure=2;TimedOut=IsTimeout(e);}
            L[2]=new Layer(direct?3:2,"未解析","目标域名解析未完成 · "+Reason(e),
                direct?"直连尚未开始 TCP 建连。":"代理可能在远端解析，不能据此判定断线。");
            return null;
        }
    }
    static bool IsTimeout(Exception e){
        for(;e!=null;e=e.InnerException){
            var s=e as SocketException;
            if(e is TimeoutException||(s!=null&&s.SocketErrorCode==SocketError.TimedOut))return true;
        }
        return false;
    }
    static async Task<TcpClient> Connect(IPAddress[] addresses,int port){
        // Share the five-second budget across candidates. Give the other
        // address family an early opportunity on partially connected hosts.
        var paths=addresses.Distinct().OrderBy(a=>a.Equals(addresses[0])?0:
            a.AddressFamily!=addresses[0].AddressFamily?1:2).Take(6).ToArray();
        var timer=Stopwatch.StartNew();
        for(int i=0;i<paths.Length;i++){
            int budget=5000-(int)timer.ElapsedMilliseconds;
            if(budget<=0)throw new TimeoutException();
            TcpClient client=null;
            try{
                client=new TcpClient(paths[i].AddressFamily);
                await Await(client.ConnectAsync(paths[i],port),i+1==paths.Length?budget:Math.Min(1600,budget));
                return client;
            }catch{
                if(client!=null)client.Close();
                if(i+1==paths.Length)throw;
            }
        }
        throw new SocketException(11001);
    }
    static string FirstLine(Stream s,bool headers){
        StringBuilder line=new StringBuilder();string first=null;
        for(int i=0;i<16384;i++){
            int b=s.ReadByte();if(b<0)break;
            if(b==10){
                if(first==null){first=line.ToString();if(!headers)return first;}
                else if(line.Length==0)return first;
                line.Clear();
            }else if(b!=13)line.Append((char)b);
        }
        throw new IOException();
    }
    // This is a separate, unauthenticated HTTPS comparison. Never retry on a new socket here.
    int? Header(SslStream s,out bool retain){
        retain=false;
        s.ReadTimeout=3800;s.WriteTimeout=3000;
        var watch=Stopwatch.StartNew();
        Write(s,"HEAD / HTTP/1.1\r\nHost: "+Host+"\r\nConnection: keep-alive\r\nUser-Agent: CodexPulse/1.3\r\n\r\n");
        byte[] buffer=new byte[32768];int n=0;int end=-1;
        while(n<buffer.Length&&watch.ElapsedMilliseconds<4500){
            int from=Math.Max(0,n-3),got=s.Read(buffer,n,buffer.Length-n);if(got<=0)break;
            n+=got;
            for(int i=from;i<=n-4;i++)if(buffer[i]==13&&buffer[i+1]==10&&buffer[i+2]==13&&buffer[i+3]==10){end=i;break;}
            if(end>=0)break;
        }
        if(end<0){if(watch.ElapsedMilliseconds>=4500)throw new TimeoutException();throw new IOException();}
        int ms=(int)watch.ElapsedMilliseconds;
        string response=Encoding.ASCII.GetString(buffer,0,end);
        var code=Code(response);
        Http="HTTP "+code;
        Restricted=code=="429"||code=="403"||code=="503";
        if(!code.StartsWith("2")&&!code.StartsWith("3"))return null;
        retain=end+4==n&&response.StartsWith("HTTP/1.1")&&!Regex.IsMatch(response,@"(?im)^connection:\s*close\b");
        return ms;
    }
    public int? Ping(){
        var c=channel;if(c==null)return null;
        HeaderTimeout=false;
        try{
            bool retain;
            int? value=Header(c,out retain);
            if(!retain)Dispose();
            return value;
        }catch(Exception e){HeaderTimeout=IsTimeout(e);Http=HeaderTimeout?"首页响应超时":"复用连接已关闭";Dispose();return null;}
    }
    static string Code(string line){
        Match m=Regex.Match(line,@"^HTTP/\d(?:\.\d)? (\d{3})\b");return m.Success?m.Groups[1].Value:"未知";
    }
    static void Write(Stream s,string cmd){byte[] b=Encoding.ASCII.GetBytes(cmd);s.Write(b,0,b.Length);}
    static string Reason(Exception ex){
        for(Exception e=ex;e!=null;e=e.InnerException){
            if(e is SocketException){
                var se=(SocketException)e;
                switch(se.ErrorCode){case 10061:return "连接被拒绝 10061";case 10054:return "连接被重置 10054";case 10060:return "连接超时 10060";case 11001:return "域名解析失败 11001";default:return "套接字错误 "+se.ErrorCode;}
            }
            if(e is TimeoutException)return "等待超时";
            if(e is AuthenticationException)return "TLS 验证或协商失败";
            if(e is NotSupportedException)return "不支持此代理配置";
        }
        return "未完成 · "+ex.GetType().Name;
    }
    public async Task Run(Action<string> progress,Uri forced=null,bool keep=false){
        await RouteTest(progress,forced,keep);
        if(dns!=null){await dns;dns=null;}
        At=DateTime.UtcNow;
    }
    async Task RouteTest(Action<string> progress, Uri forced,bool keep){
        TcpClient tcp=null;SslStream ssl=null;
        int step=3;
        try{
            Uri proxy=forced??ReadRoute();
            if(proxy!=null&&(proxy.Scheme!="http"||proxy.UserInfo!=""))throw new NotSupportedException();
            Proxy=proxy!=null;
            string host=Proxy?proxy.DnsSafeHost:Host;int port=Proxy?proxy.Port:443;
            ProxyKey=Proxy?proxy.Authority:"";
            Route=Proxy?"代理 "+host+":"+port:"系统直连";
            if(!Proxy)L[4]=new Layer(0,"直连","系统路径无需 CONNECT 隧道。","此探测不代表 Codex 子进程的路由选择。");
            progress("解析域名");
            dns=DNS(!Proxy);
            IPAddress[] addresses=null;
            if(!Proxy){
                addresses=await dns;
                if(addresses==null){L[3]=L[5]=Layer.Missing("目标域名尚未解析，未尝试连接。");return;}
            }else{
                Exception failure=null;
                try{addresses=await ResolveHost(host);}catch(Exception ex){failure=ex;}
                if(failure!=null){
                    await dns;
                    Failure=2;TimedOut=IsTimeout(failure);
                    L[2]=new Layer(3,"代理未解析","代理地址解析失败 · "+Reason(failure),"检查系统代理主机名，本次没有建立 TCP。");
                    return;
                }
            }
            {
                progress(Proxy?"连接代理":"建立 TCP");
                var sw=Stopwatch.StartNew();
                tcp=await Connect(addresses,port);
                Tcp=(int)sw.ElapsedMilliseconds;
                L[3]=new Layer(1,Ms(Tcp.Value),"TCP 已连接到 "+host+":"+port+"。","只验证到入口的可达性。Codex 的实际路由以本机日志和官方检测为准。");
                tcp.SendTimeout=4000;tcp.ReceiveTimeout=6000;
                NetworkStream stream=tcp.GetStream();{
                    if(Proxy){
                        step=4;progress("建立隧道");sw.Restart();
                        Write(stream,"CONNECT "+Host+":443 HTTP/1.1\r\nHost: "+Host+":443\r\n\r\n");
                        string code=Code(FirstLine(stream,true));
                        if(code!="200"){
                            Failure=4;L[4]=new Layer(3,"HTTP "+code,"代理未建立 HTTPS 隧道。",code=="407"?"代理要求身份验证。请核对代理配置。":"检查代理规则、上游节点和目标域名的可达性。");return;
                        }
                        Tunnel=(int)sw.ElapsedMilliseconds;
                        L[4]=new Layer(1,Ms(Tunnel.Value),"代理返回 HTTP 200，已允许连接 "+Host+":443。","部分代理会提前返回 200，仍需结合 TLS 结果判断上游。");
                    }
                    step=5;progress("验证 TLS");sw.Restart();
                    ssl=new SslStream(stream,false);{
                        await Await(ssl.AuthenticateAsClientAsync(Host,new System.Security.Cryptography.X509Certificates.X509CertificateCollection(),SslProtocols.Tls12,false),9000);
                        Tls=(int)sw.ElapsedMilliseconds;
                        L[5]=new Layer(1,Ms(Tls.Value),"已与 "+Host+" 完成 TLS 1.2 握手，证书链与主机名校验通过。","这是独立的 HTTPS 对照探测。协议升级以实际 WSS 记录为准。");
                        try{
                            bool retain;
                            HeaderMs=Header(ssl,out retain);
                            if(retain&&keep){socket=tcp;channel=ssl;tcp=null;ssl=null;}
                        }catch(Exception e){HeaderTimeout=IsTimeout(e);Http=HeaderTimeout?"首页响应超时":"未收到首页响应";}
                        L[5].Tip="首页 "+Http+"。此结果只用于确认传输，不能判定模型 API 是否可用。";
                    }
                }
            }
        }catch(Exception e){
            bool unsupported=e is NotSupportedException||e is InvalidOperationException;
            Failure=unsupported?-1:step;
            TimedOut=IsTimeout(e);
            string reason=Reason(e);
            L[step]=new Layer(unsupported?0:3,unsupported?"未支持":e is TimeoutException?"超时":"失败",reason+" · "+Route,
                step==3?(unsupported?"未尝试绕过系统代理。建议使用官方检测。":Proxy?"检查代理程序与监听端口是否一致。":"检查网络、系统 DNS 和直连策略。"):
                step==4?"入口已连通，检查代理规则或节点出口。":"检查证书、系统时间、代理出口和 TLS 拦截。");
            for(int j=step+1;j<=5;j++)L[j]=Layer.Missing("前置探测未通过，后续步骤没有结果。");
        }finally{
            if(tcp!=null)try{tcp.Close();}catch{}
            if(ssl!=null)try{ssl.Dispose();}catch{}
        }
    }
}
internal class Doctor {
    public bool? Success;
    public bool HttpError;
    public string Result="未运行",Hint="";
    public DateTime At;
    public static Doctor Parse(string raw){
        var d=new Doctor{At=DateTime.UtcNow};
        string line=raw.Split('\n').FirstOrDefault(x=>Regex.IsMatch(x,@"\]\s+websocket\s+",RegexOptions.IgnoreCase))??"";
#if TEST
        Console.WriteLine(line);
#endif
        var http=Regex.Match(line,@"(?:HTTP(?:/\d(?:\.\d)?)?\s+|status(?:_code)?\s*[:=]?\s*)([45]\d\d)\b",RegexOptions.IgnoreCase);
        if(http.Success){
            d.Success=false;d.HttpError=true;d.Result="握手异常 · HTTP "+http.Groups[1].Value;
        }else if(Regex.IsMatch(line,@"\[ok\]\s+websocket\s+connected.*101",RegexOptions.IgnoreCase)){
            d.Success=true;d.Result="握手成功 · HTTP 101";
        }else if(line.Contains("timed out")||raw.Contains("handshake timed out")){d.Success=false;d.Result="WebSocket 握手超时";}
        else if(line.Contains("failed")||line.Contains("error")||line.Contains("rejected")){
            d.Success=false;d.Result="握手失败";
        }else d.Result="结果未识别或检测不可用";
        var m=Regex.Match(raw,@"respect system proxy\s+(enabled|disabled)");
        if(m.Success)d.Hint=m.Groups[1].Value=="enabled"?"跟随系统代理已开启":"跟随系统代理未开启";
        if(Regex.IsMatch(raw,@"proxy env vars\s+present"))d.Hint+=" · 存在代理环境变量";
        return d;
    }
    public static Doctor Run(string exe,bool enable=false,Func<bool> cancelled=null){
        var bad=new Doctor{At=DateTime.UtcNow};
        if(string.IsNullOrEmpty(exe)||!File.Exists(exe)){bad.Result="未找到运行中的官方 Codex";return bad;}
        try{
            var si=new ProcessStartInfo(exe,"doctor --network-only --no-color --ascii"+(enable?" --enable respect_system_proxy":"")){WorkingDirectory=Path.GetDirectoryName(exe),UseShellExecute=false,CreateNoWindow=true,RedirectStandardOutput=true,RedirectStandardError=true};
            si.EnvironmentVariables["CODEX_HOME"]=Paths.Home;
            using(Process p=Process.Start(si)){
                var output=p.StandardOutput.ReadToEndAsync();var err=p.StandardError.ReadToEndAsync();
                var elapsed=Stopwatch.StartNew();
                while(!p.WaitForExit(250)){
                    bool cancel=cancelled!=null&&cancelled();
                    if(!cancel&&elapsed.ElapsedMilliseconds<55000)continue;
                    try{p.Kill();p.WaitForExit(1500);}catch{}
                    bad.Result=cancel?"已取消检测":"诊断进程超时";return bad;
                }
                if(!Task.WaitAll(new Task[]{output,err},2500)){bad.Result="诊断输出未完成";return bad;}
                return Parse(output.Result+"\n"+err.Result);
            }
        }catch(Exception e){bad.Result="启动失败 · "+e.GetType().Name;return bad;}
    }
}
}
