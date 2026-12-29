using System;
using System.IO;
using System.Linq;
using System.Collections.Generic;
using System.Net;
using System.Net.Sockets;
using System.Threading.Tasks;

namespace Pulse {
internal static class MonitorTests {
    static int count;
    static void Require(bool value,string name){
        if(!value)throw new InvalidOperationException(name);
        count++;
    }
    static void Grade(){
        var now=DateTime.UtcNow;
        var machine=new Machine{Count=1,Online=true,Listening=true,LocalPort=1080};
        var journal=new Journal();
        var samples=new Samples();
        Func<Quality> grade=()=>samples.Rate(machine,journal.All,"",null,now);
        foreach(int age in new[]{60,40,20}){
            journal.Push(now.AddSeconds(-age),"a","ws","connecting to Responses WebSocket");
            journal.Push(now.AddSeconds(-age).AddMilliseconds(310),"a","ws","successfully connected 101");
        }
        Require(grade().Score==5&&grade().StableScore==5,"prior excellent");
        Require(new Machine{LocalPort=8080,Count=1,Online=true,Listening=true}.ChangedFrom(machine),"local proxy changed");
        machine.ProxyKey="alpha:8080";
        Require(new Machine{LocalPort=1080,ProxyKey="beta:8080",Count=1,Online=true,Listening=true}.ChangedFrom(machine),"same port, different proxy");
        samples.Reset(now.AddSeconds(-15));
        Require(grade().Score==0&&grade().StableScore==0,"no old route evidence");
        Require(new SocketHistory(journal.All,samples.Since).Success==null,"no stale socket");
        foreach(int age in new[]{13,8,3})samples.RecordHeader(now.AddSeconds(-age),3100);
        Require(grade().Score==2&&grade().Evidence.Contains("P95"),"new slow route wins");
        samples.RecordTimeout(now.AddSeconds(-1));
        Require(grade().Score==0&&grade().Evidence.Contains("25%"),"confirm a single timeout");
        samples.RecordTimeout(now);
        Require(grade().Score==1,"consecutive timeouts");
        now=now.AddSeconds(45);
        samples.Reset(now.AddSeconds(-43));
        foreach(int age in new[]{40,20,10}){
            samples.RecordHeader(now.AddSeconds(-age),180);
            journal.Push(now.AddSeconds(-age),"b","data","");
        }
        Require(grade().Score==5&&grade().StableScore==5,"stable baseline");
        journal.Push(now.AddSeconds(-2),"b","retry","request_timeout status=429 retries=1 max_retries=5");
        Require(grade().Score==5&&grade().StableScore==0&&grade().StabilityInfo.Contains("429"),"network and HTTP are separate");
        journal.Push(now.AddSeconds(-1),"b","data","");
        Require(grade().StableScore==5,"same session recovery");
        Require(Doctor.Parse("[!!] websocket failed HTTP 429").HttpError,"official service response");
        Require(!Doctor.Parse("[!!] websocket failed after 503 ms").HttpError,"timing is not a status");
    }
    static void Route(){
        int lookups=0;
        Func<string,Task<IPAddress[]>> missing=name=>{lookups++;return Task.FromResult(new IPAddress[0]);};
        var direct=new Probe{ReadRoute=()=>null,Resolve=missing};
        direct.Run(s=>{}).GetAwaiter().GetResult();
        Require(lookups==1&&direct.Failure==2&&direct.Tcp==null&&direct.L[3].State==0,"direct DNS isolated");
        var proxy=new Probe{Resolve=missing};
        proxy.Run(s=>{},new Uri("http://proxy.invalid:8123")).GetAwaiter().GetResult();
        Require(lookups==3&&proxy.Failure==2&&proxy.L[2].Value=="代理未解析","proxy DNS isolated");
        var local=new TcpListener(IPAddress.Loopback,0);
        local.Start();
        try{
            var host=new Uri("http://127.0.0.1:"+((IPEndPoint)local.LocalEndpoint).Port);
            var server=Task.Run(()=>{
                using(var client=local.AcceptTcpClient()){
                    var stream=client.GetStream();stream.ReadTimeout=3000;
                    var buffer=new byte[2048];stream.Read(buffer,0,buffer.Length);
                    var line=System.Text.Encoding.ASCII.GetBytes("HTTP/1.1 407 Proxy Authentication Required\r\n\r\n");
                    stream.Write(line,0,line.Length);
                }
            });
            var probe=new Probe{Resolve=missing};
            probe.Run(s=>{},host).GetAwaiter().GetResult();
            Require(server.Wait(4000)&&probe.Failure==4&&probe.L[4].Value=="HTTP 407"&&probe.Tcp.HasValue,
                "proxy CONNECT visible even if local target lookup fails");
        }finally{local.Stop();}
    }
    static void Tune(){
        string dir=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"模拟配置-"+Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(dir);
        var tuner=new Tuner(dir);
        var probe=new Probe{Proxy=true,Tls=25};
        const string settings="[features]\nrespect_system_proxy = false\n";
        File.WriteAllText(tuner.FileName,settings);
        var yes=new Doctor{Success=true,Hint="已开启"};
        var no=new Doctor{Success=false};
        int step=0;
        Func<bool,Doctor> check=flag=>{step++;return flag||step==5?yes:no;};
        tuner.Run(probe,check,x=>{},()=>step<4);
        Require(tuner.Backup==""&&File.ReadAllText(tuner.FileName)==settings,"changed before commit");
        step=0;
        tuner.Run(probe,check,x=>{},()=>step<5);
        Require(tuner.Restored&&!tuner.Applied&&File.ReadAllText(tuner.FileName)==settings,"changed after commit");
        step=0;
        tuner.Run(probe,check,x=>{},()=>true);
        Require(tuner.Applied&&step==5&&tuner.Restorable()==tuner.Backup,"two baselines and two trials then post-check");
        var file=Path.Combine(dir,"observation.txt");
        var tracking=new Observation(file);
        tracking.Register(tuner);
        var change=tuner.AppliedAt;
        var started=change.AddMinutes(3);
        var data=new List<Hit>();
        for(int i=1;i<=5;i++){
            data.Add(new Hit{Time=change.AddSeconds(-5*i),Kind="ok",Duration=600+i});
            data.Add(new Hit{Time=started.AddSeconds(5*i),Kind="ok",Duration=350+i});
        }
        tracking=new Observation(file);
        tracking.Inspect(change,change.AddHours(-1),tuner.Restorable,data);
        Require(tracking.Describe(change,null,"").Contains("等待"),"previous process cannot activate");
        tracking.Inspect(started,started,tuner.Restorable);
        var events=new List<ReconnectEvent>();
        int id=0;
        for(int k=0;k<20;k++){
            events.Add(new ReconnectEvent(change.AddSeconds(k-60),++id,"a","req",0));
            events.Add(new ReconnectEvent(started.AddSeconds(k),++id,"a","req",0));
        }
        events.Add(new ReconnectEvent(change.AddSeconds(-2),++id,"a","retry",1,RetryCause.Timeout));
        events.Add(new ReconnectEvent(change.AddSeconds(30),++id,"a","retry",1,RetryCause.Limited));
        events.Add(new ReconnectEvent(started.AddMinutes(10),++id,"a","retry",1,RetryCause.Limited));
        var history=new ReconnectSeries(events.OrderBy(x=>x.Time).ToArray(),change.AddDays(-2));
        var now=started.AddMinutes(10);
        Require(tracking.Describe(now.AddSeconds(-1),history,"").Contains("观察中"),"window not elapsed");
        tracking=new Observation(file);
        tracking.Inspect(now,started,tuner.Restorable,data);
        tracking=new Observation(file);
        tracking.Inspect(now,started,tuner.Restorable);
        var text=tracking.Describe(now,history,"");
        Require(text.Contains("P50 603 → 353 ms")&&text.Contains("P95 605 → 355 ms"),"persistent aggregate timing");
        Require(text.Contains("每百请求重连 5 → 0")&&text.Contains("明确超时 5 → 0"),"skip restart gap and exact upper endpoint");
        Require(tracking.Describe(now,history,"busy").Contains("暂停"),"log error");
        Require(tracking.Describe(now,new ReconnectSeries(new ReconnectEvent[0],change.AddDays(-2)),"").Contains("样本不足"),"idle is not improvement");
        tracking.Inspect(now.AddMinutes(2),started,()=>null);
        Require(tracking.Describe(now.AddMinutes(2),history,"").Contains("暂停"),"config changed");
        tuner.Undo();tracking.Register(tuner);
        Require(!File.Exists(file)&&File.ReadAllText(tuner.FileName)==settings,"undo cancels observation");
    }
    public static void RunAll(){
        Grade();Route();Tune();
        Console.WriteLine("Route, sample boundary, timeout, service classification, cancellation and restart: "+count+" checks passed.");
    }
}
}
