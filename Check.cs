using System;
using System.Net;
using System.Linq;
using System.Diagnostics;
using System.Net.Sockets;
using System.Threading.Tasks;
using System.IO;
namespace Pulse {
static class Check {
    static void Assert(bool test,string s){if(!test)throw new Exception(s);}
    static void CheckMarkets(){
        var feed=new MarketFeed(0);
        Func<string,string> json=stamp=>"{\"heyue\":\"Au99.99\",\"delaystr\":\""+stamp+
            "\",\"times\":[\"20:00\",\"22:33\",\"22:34\",\"23:59\",\"00:00\",\"02:30\",\"09:00\",\"15:30\"],"+
            "\"data\":[781,782,783,784,785,786,787,788]}";
        var thu=new DateTime(2026,12,24);
        var bars=Enumerable.Range(0,7).Select(i=>new MarketPoint(thu.AddDays(i-6),770+i)).ToArray();
        var ticks=feed.ParseAt(json("2026年12月25日 22:33:58"),false,thu.AddHours(22).AddMinutes(37));
        var axis=new MarketAxis(0,thu.AddHours(22).AddMinutes(45));
        var day=feed.Range(axis,ticks,bars);
        Assert(day.Points.Length==2&&day.Latest.Value==782&&day.Latest.At==thu.AddHours(22).AddMinutes(33),"night cutoff");
        Assert(day.TradeDate==thu.AddDays(1)&&day.Reference==bars.Last()&&!day.DailyOnly,"next session and reference");
        var fri=thu.AddDays(1);
        var sat=fri.AddDays(1);
        var mon=fri.AddDays(3);
        var friday=feed.ParseAt(json("2026年12月28日 20:00:00"),false,fri.AddHours(20));
        Assert(friday.Length==1&&friday[0].At==fri.AddHours(20)&&feed.Session(friday[0].At)==mon,"Friday open");
        var midnight=feed.ParseAt(json("2026年12月28日 00:00:12"),false,sat.AddMinutes(1));
        Assert(midnight.Length==5&&midnight.Last().At==sat&&midnight.All(p=>feed.Session(p.At)==mon),"weekend midnight");
        var monday=feed.ParseAt(json("2026年12月28日 09:00:00"),false,mon.AddHours(9));
        Assert(monday.Length==7&&monday.Last().At==mon.AddHours(9)&&monday[5].At==sat.AddHours(2.5),"Monday day session");
        var fallback=feed.Range(axis,new MarketPoint[0],bars);
        Assert(fallback.DailyOnly&&fallback.Points.Length==0&&fallback.Closes.SequenceEqual(bars.Skip(2))&&fallback.Reference==bars[5],"close history kept off hourly axis");
        var week=new MarketAxis(1,thu.AddDays(1));
        Assert(feed.Range(week,ticks,bars).Closes.Length==0,"weekly series");
        bool rejected=false;
        try{feed.ParseAt(json("2026年12月25日 22:33:58"),false,thu.AddHours(20));}
        catch(InvalidDataException){rejected=true;}
        Assert(rejected,"future exchange timestamp");
        var spot=new MarketFeed(1);
        const string sample="{\"code\":20000,\"data\":{\"fields\":[\"close_px\",\"tick_at\"],\"candle\":{\"XAUUSD.OTC\":{\"securities_type\":\"commodity\",\"lines\":[[3601,1798123500],[3600,1798123200],[3602,1798123800]]}}}}";
        var prices=spot.ParseAt(sample,false,axis.End);
        Assert(prices.Length==2&&prices[1].At==axis.End&&prices[0].Value==3600,"spot symbol, field order, timezone and future ticks");
        rejected=false;
        try{spot.ParseAt(sample.Replace("commodity","forex"),false,axis.End);}
        catch(InvalidDataException){rejected=true;}
        Assert(rejected,"reject unrelated instrument");
        var earlier=new[]{new MarketPoint(axis.Start.AddMinutes(-1),90),new MarketPoint(axis.Start,95),new MarketPoint(thu.AddHours(15),98)};
        feed.ApplyGold(earlier,null);
        feed.ApplyGold(ticks,null);
        var merged=feed.Range(axis).Points;
        var combined=feed.Range(axis,merged,bars);
        Assert(combined.Points.Length==4&&combined.Points[0].At==axis.Start&&combined.Latest==day.Latest,"24h across SGE rollover");
        Assert(axis.End-axis.Start==TimeSpan.FromHours(24)&&axis.Fraction(axis.Start.AddHours(12))==.5,"24h span");
        Assert(axis.Nearest(combined.Points,thu.AddHours(18))==-1,"no invented close during break");
        Assert(axis.Nearest(prices,axis.End.AddMinutes(-4))==0,"nearest 5-minute bar");
        const string history="{\"rc\":0,\"data\":{\"code\":\"AU9999\",\"market\":118,\"trends\":["+
            "\"2026-12-23 22:44,0,771\",\"2026-12-23 22:45,0,772\",\"2026-12-24 02:30,0,773\","+
            "\"2026-12-24 02:31,0,799\",\"2026-12-24 09:01,0,774\",\"2026-12-24 15:30,0,775\","+
            "\"2026-12-24 15:30,0,776\",\"2026-12-24 16:00,0,799\",\"2026-12-24 20:00,0,799\","+
            "\"2026-12-24 22:41,0,799\",\"2026-12-24 23:00,0,799\",null,\"bad\"]}}";
        var east=MarketFeed.ParseEastMoneyMinutes(history,axis.End);
        Assert(east.Length==7&&east.Last().At==thu.AddHours(22).AddMinutes(41),"filter duplicates, breaks and future minutes");
        rejected=false;
        try{MarketFeed.ParseEastMoneyMinutes(history.Replace("118","119"),axis.End);}
        catch(InvalidDataException){rejected=true;}
        Assert(rejected,"reject wrong gold market");
        var dual=new MarketFeed(0);
        dual.ApplyGold(ticks,east);
        var full=dual.Range(axis).Points;
        var cold=dual.Range(axis,full,bars);
        Assert(cold.Points.Select(p=>p.Value).SequenceEqual(new double[]{772,773,774,776,781,782,799}),"cold 24h, exchange tie and newer east minute");
        Assert(cold.Latest==east.Last()&&cold.Latest.FromEastMoney&&cold.Reference==day.Reference&&cold.TradeDate==day.TradeDate,"East Money advances price without changing reference");
        Assert(!dual.MinuteFailed&&!dual.SingleSource&&dual.EastMoneyTime==cold.Latest.At&&dual.SgeTime==day.Latest.At,"report both minute times");
        dual.ApplyGold(ticks,null);
        Assert(dual.GoldCached&&dual.SingleSource&&dual.Range(axis).Points.SequenceEqual(full),"stale single source must not rewind");
        dual.ApplyGold(null,null);
        Assert(dual.GoldCached&&dual.MinuteFailed&&dual.Range(axis).Latest==cold.Latest,"preserve cache on failure");
        dual.ApplyGold(null,east);
        Assert(!dual.GoldCached&&!dual.MinuteFailed&&dual.SingleSource&&dual.Range(axis).Latest==east.Last(),"recover from East Money alone");
        var same=new MarketPoint(cold.Latest.At,780);
        dual.ApplyGold(new[]{same},east);
        Assert(dual.Range(axis).Latest==same&&!same.FromEastMoney,"prefer exchange on equal timestamps");
        var newer=new MarketPoint(axis.End,780);
        dual.ApplyGold(new[]{newer},east);
        Assert(dual.Range(axis).Latest==newer&&!dual.GoldCached,"unchanged price but newer exchange time");
        feed.ApplyGold(ticks,east);
        Assert(feed.Range(axis).Points.Single(p=>p.At==axis.Start).Value==95,"prefer previously captured exchange history");
        var single=new MarketFeed(0);
        single.ApplyGold(null,null);
        Assert(single.MinuteFailed&&!single.GoldCached&&single.Range(axis).Latest==null,"cold failure");
        single.ApplyGold(null,east);
        Assert(single.Range(axis).Latest==east.Last()&&single.SingleSource,"cold East Money only");
        single.ApplyGold(midnight,new[]{new MarketPoint(sat.AddMinutes(-1),790,true)});
        Assert(single.Range(new MarketAxis(0,sat)).Latest.At==sat&&single.Range(new MarketAxis(0,sat)).TradeDate==mon,"select later calendar day across midnight");
        Assert(MarketFeed.QuoteAge(sat.AddMinutes(-2),sat)=="2 分钟"&&MarketFeed.QuoteAge(sat,sat.AddSeconds(59))=="不足 1 分钟","minute age");
        Assert(MarketFeed.GoldOpen(sat.AddHours(2.5))&&!MarketFeed.GoldOpen(sat.AddHours(10))&&!MarketFeed.GoldOpen(mon.AddHours(1)),"weekend session boundaries");
        var gap=new[]{new MarketPoint(thu.AddHours(6).AddMinutes(-5),3600),new MarketPoint(thu.AddHours(7),3601)};
        Assert(axis.SpotGap(gap,thu.AddHours(6.5))=="暂停报价  06:00–07:00"&&axis.SpotGap(gap,thu.AddHours(7))==null,"bounded spot quote pause");
        Assert(axis.SpotGap(prices,axis.End.AddHours(1))==null,"no inferred trailing pause");
        var zoom=new MarketAxis(MarketAxis.Detail,axis.End);
        Assert(zoom.End-zoom.Start==TimeSpan.FromHours(3)&&feed.Range(zoom,merged,bars).Points.Length==2,"shared 3-hour detail");
        for(int p=0;p<5;p++){
            var window=new MarketAxis(p,axis.End);
            Assert(window.Tick(0)==window.Start&&window.Tick(4)==window.End,"shared tick endpoints");
            var x=window.Tick(2);
            Assert(window.At(window.Fraction(x))==x,"time and cursor inverse");
        }
        Console.WriteLine("Domestic gold, spot gold, common timeline, cursor and fallback checks passed.");
    }
    static void CheckCalendar(){
        Assert(new Almanac(new DateTime(2026,2,16)).Label=="除夕","short New Year's Eve");
        var festival=new Almanac(new DateTime(2026,2,17));
        Assert(festival.Label=="春节"&&festival.YearName=="丙午马年","lunar new year");
        Assert(new Almanac(new DateTime(2025,7,25)).MonthName=="闰六月","leap month");
        Assert(new Almanac(new DateTime(2026,12,22)).Term=="冬至","solstice");
        Assert(new Almanac(new DateTime(2020,10,1)).Festival=="中秋节 · 国庆节","combined festivals");
        int terms=0,count=0,festivals=0;
        Almanac previous=null;
        for(var d=Almanac.Min;d<=Almanac.Max;d=d.AddDays(1)){
            var day=new Almanac(d);count++;
            Assert(day.Month>=1&&day.Month<=12&&day.Day>=1&&day.Day<=30,"lunar date");
            if(previous!=null){
                if(day.Day==1){
                    Assert(previous.Day>=29,"short lunar month");
                    Assert(day.Month==(day.IsLeap?previous.Month:previous.Month%12+1),"month boundary");
                }else Assert(day.Day==previous.Day+1&&day.Month==previous.Month,"lunar day sequence");
            }
            if(day.Label=="春节")festivals++;
            if(day.Term!="")terms++;
            if(d.Month==12&&d.Day==31){Assert(terms==24&&festivals==1,"annual events "+d.Year);terms=festivals=0;}
            previous=day;
        }
        Console.WriteLine("Calendar checks passed for {0} days.",count);
    }
    static void CheckWeather(){
        var f=new Forecast{current=new NowData{time="2026-12-31T19:30"},daily=new Period{time=new string[Forecast.Days]}};
        var date=f.Stamp().Date;
        Assert(f.WindowStart(date.AddMinutes(-1))==0,"before forecast");
        Assert(f.WindowStart(date.AddHours(19).AddMinutes(59))==19,"current hour");
        Assert(f.WindowStart(date.AddHours(20))==20,"hour rollover");
        Assert(f.WindowStart(date.AddHours(23))+11==34,"overnight window");
        Assert(f.WindowStart(date.AddDays(1))==24,"cached data after midnight");
        Assert(f.WindowStart(date.AddDays(5))==120,"sixth day window");
        Assert(f.WindowStart(date.AddDays(6).AddHours(23))==156,"last complete window");
        Assert(f.WindowStart(date.AddDays(7))==156,"past the seventh day");
        f.current.time="2027-01-01T00:00";
        Assert(f.WindowStart(date.AddDays(1))==0,"fresh data after midnight");
        Console.WriteLine("Hourly forecast window checks passed.");
    }
    static void CheckTrends(){
        var now=DateTime.UtcNow;
        var path=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"trend-"+Guid.NewGuid().ToString("N")+".csv");
        var book=new ReconnectBook(path);
        var list=new System.Collections.Generic.List<ReconnectEvent>();
        int id=0;
        Action<int,string,string,int> add=(age,key,kind,number)=>list.Add(new ReconnectEvent(now.AddSeconds(-age),++id,book.Token(key),kind,number));
        for(int k=0;k<20;k++){add(3000+k,"a","req",0);add(600+k,"b","req",0);}
        for(int k=1;k<=5;k++)add(2500-k*10,"a","retry",k);
        add(2465,"b","retry",1);add(2420,"b","fallback",0);
        add(100,"a","retry",1);add(90,"a","retry",2);
        book.Merge(list,now.AddHours(-25),now);
        var r=book.Series.Read(now,1,"");
        Assert(r.Total.Rounds==3&&r.Total.Attempts==8&&r.Total.Requests==40,"retry grouping");
        Assert(r.Frequency=="3"&&r.Earlier.Rounds==2&&r.Later.Rounds==1&&r.Comparison.Contains("50%"),"frequency and normalized trend");
        Assert(r.Bars.Sum(b=>b.Rounds)==3&&r.Bars.Sum(b=>b.Attempts)==8,"bin conservation");
        Assert(book.Series.Read(now,1,book.Token("a")).Total.Rounds==2,"session filter");
        Assert(!book.Series.Read(now,168,"").Comparable,"missing history");
        Assert(!book.Series.Read(now.AddHours(3),1,"").Comparable,"idle should not imply improvement");
        var again=new ReconnectBook(path);
        again.Merge(list,now.AddHours(-24),now);
        Assert(again.Warning==""&&again.Series.Read(now,1,"").Total.Attempts==8,"restart deduplication");
        Assert(File.ReadAllLines(path).Length==list.Count+2,"stored duplicate");
        list.Clear();add(20,"a","req",0);add(10,"b","req",0);
        again.Merge(list,DateTime.MinValue,now);
        var restored=new ReconnectBook(path);
        restored.Restore(now);
        var offline=restored.Series.Read(now,1,"");
        Assert(offline.Total.Rounds==3&&offline.Total.Requests==42&&offline.RequestsSince==2,"append and offline restore");
        var boundary=new ReconnectBook(null);
        list.Clear();add(3610,"a","retry",1);add(3598,"a","retry",2);
        boundary.Merge(list,now.AddHours(-2),now);
        var recent=boundary.Series.Read(now,1,"");
        Assert(recent.Total.Attempts==1&&recent.Total.Rounds==0,"cross-window episode");
        var locked=new ReconnectBook(path);
        using(var stream=File.Open(path,FileMode.Open,FileAccess.Read,FileShare.None)){
            locked.Merge(list,now.AddHours(-2),now);
            Assert(locked.Warning!=""&&locked.Series.Read(now,1,"").Total.Attempts==1,"locked file handling");
        }
        Console.WriteLine("Grouping, rate, comparison, scope, idle, history, bin boundaries, persistence and lock checks passed.");
    }
    static void CheckSocket(){
        var now=DateTime.UtcNow;
        var m=new Machine{Count=1,Online=true,Listening=true};
        var rows=new System.Collections.Generic.List<Hit>();
        Func<Layer> socket=()=>new SocketHistory(rows).Describe(now,m,"",null);
        Assert(socket().Value=="尚无记录","no records");
        rows.Add(new Hit{Time=now.AddHours(-1),Key="a",Layer=6,Level=1,Kind="ok",Detail="HTTP 101"});
        Assert(socket().Idle&&socket().Tint==4,"old handshake");
        rows.Add(new Hit{Time=now.AddMinutes(-13),Key="a",Layer=7,Kind="data",ViaWS=true});
        var good=rows.Last();
        rows.Add(new Hit{Time=now.AddMinutes(-12),Key="b",Layer=7,Kind="data",ViaWS=false});
        var saved=new SocketHistory(rows);
        Assert(socket().Idle&&socket().Text.Contains(good.Stamp),"WSS evidence retained, other output ignored");
        Assert(saved.Describe(good.Time.AddSeconds(59),m,"",null).Value=="通信正常","active");
        Assert(saved.Describe(good.Time.AddSeconds(60),m,"",null).Idle,"idle boundary");
        Assert(saved.Describe(good.Time.AddHours(24),m,"",null).Value=="尚无记录","history expiration");
        Assert(saved.Describe(now,m,"read error",null).Value=="日志异常","journal error");
        m.Count=0;Assert(socket().Value=="未运行","Codex stopped");m.Count=1;
        m.Online=false;Assert(socket().Value=="网络离线","offline");m.Online=true;
        var err=new Hit{Time=now.AddSeconds(-6),Key="a",Layer=6,Level=3,Kind="fail",Detail="timeout",Label="WebSocket 建连失败"};
        rows.Add(err);
        Assert(socket().Value=="连接失败","failure follows success");
        err.Kind="fallback";err.Level=2;Assert(socket().Value=="回退 HTTP","HTTP fallback");
        err.Kind="retry";err.Label="建连期间重试 1/5";
        rows.Add(new Hit{Time=now.AddSeconds(-2),Key="b",Layer=7,Level=1,Kind="data",ViaWS=true});
        Func<View> build=()=>new View(m,new Probe(),rows.Where(x=>x.Time>=now.AddSeconds(-120)).ToList(),"",null,new SocketHistory(rows));
        Assert(build().Nodes[6].Value=="正在重连"&&build().Focus==6,"cross-session retry");
        rows.Add(new Hit{Time=now.AddSeconds(-1),Key="a",Layer=7,Level=1,Kind="data",ViaWS=true});
        Assert(build().Nodes[6].Value=="通信正常","same-session recovery");
        Assert(new SocketHistory(rows.Where(x=>x.Key=="c").ToList()).Describe(now,m,"",null).Value=="尚无记录","scope");
        Console.WriteLine("WS statuses, evidence age, source, isolation and recovery passed.");
    }
    static int Main(string[] args){
        try{
            if(args.Contains("offline")){
                foreach(string group in new[]{"tuner","socket","trends","markets","weather","monitor","feeds","archive"})
                    if(Main(new[]{group})!=0)return 1;
                Console.WriteLine("Offline checks passed.");return 0;
            }
            if(args.Contains("monitor")){MonitorTests.RunAll();return 0;}
            if(args.Contains("feeds")){if(FinanceTests.RunAll()!=0)return 1;return WeatherTests.RunAll();}
            if(args.Contains("archive")){TrendTests.RunAll();return 0;}
            if(args.Contains("markets")){CheckMarkets();return 0;}
            if(args.Contains("calendar")){CheckCalendar();return 0;}
            if(args.Contains("weather")){CheckWeather();return 0;}
            if(args.Contains("trends")){CheckTrends();return 0;}
            if(args.Contains("socket")){CheckSocket();return 0;}
            if(args.Contains("rate")||args.Contains("tuner")){
                var now=DateTime.UtcNow;
                var events=new System.Collections.Generic.List<Hit>();
                var dev=new Machine{Count=1,Online=true,Listening=true};
                var history=new Samples();
                Func<Quality> grade=()=>history.Rate(dev,events,"",null,now);
                Action<int> ping=ms=>{now=now.AddSeconds(10);history.RecordHeader(now,ms);};
                Action<string,string> push=(kind,key)=>events.Add(new Hit{Time=now,Key=key,Kind=kind,Duration=kind=="data"?90000:-1,Detail="",Label=kind,Level=(kind=="retry"||kind=="fallback")?2:1});
                Assert(grade().Label=="待评估","No data");
                push("data","A");ping(210);ping(200);ping(225);push("data","A");push("data","A");
                Assert(grade().Label=="优秀"&&grade().StableScore==5,"Slow model is not slow network");
                ping(3528);Assert(grade().Label=="优秀"&&grade().StableScore==5,"outlier");
                ping(3300);Assert(grade().Label=="较差"&&grade().StableScore==5,"persistent latency");
                push("retry","B");push("data","A");
                Assert(grade().StableScore==2,"cross-session contamination");
                push("retry","B");push("retry","B");
                Assert(grade().Label=="糟糕"&&grade().StableScore==1,"rapid retries");
                push("data","B");Assert(grade().StableScore==2,"early recovery");
                ping(180);ping(185);Assert(grade().StableScore==3,"recovery 20 s");
                ping(175);Assert(grade().StableScore==4,"recovery 30 s");
                dev.Listening=false;Assert(grade().Label=="糟糕","local proxy loss");dev.Listening=true;
                dev.Online=false;Assert(grade().StableScore==1,"offline");dev.Online=true;
                now=now.AddSeconds(125);Assert(grade().Score==0&&grade().StableScore==0,"stale");
                push("fallback","C");Assert(grade().Score==1,"fallback");
                events.Clear();push("retry","A");events.Last().Detail="HTTP 429";
                Assert(grade().Score==0&&grade().StableScore==0,"rate limit not a network outage");
                for(int group=0;group<5;group++){
                    events.Clear();
                    for(int n=0;n<3;n++){push("ok","A");events.Last().Duration=new double[]{125,730,1400,3200,7300}[group];}
                    Assert(grade().Score==5-group,"real WS grade "+group);
                }
                events.Clear();
                var control=new Probe{At=now,Tcp=3,Tls=3528,Route="one"};
                history.Record(control);history.Record(control);history.Record(control);
                Assert(grade().Score==0,"duplicate sample");
                for(int k=0;k<2;k++){
                    now=now.AddSeconds(40);
                    history.Record(new Probe{At=now,Tcp=3,Tls=310,Route="one"});
                }
                Assert(grade().Score==5,"single slow TLS");
                history.Record(new Probe{At=now,Route="two",Failure=4});
                Assert(grade().Score==0,"route reset");
                Assert(history.Interval(now)==5,"startup");
                for(int k=0;k<3;k++){
                    now=now.AddSeconds(35);
                    history.Record(new Probe{At=now,Tcp=3,Tls=3528,HeaderMs=140,Route="three"});
                }
                Assert(grade().Score==3&&history.Interval(now)==10,"repeated cold-start penalty");
                Console.WriteLine("Rate: median, burst, recovery, no data, real WS, route and transport separation passed");
                if(!args.Contains("tuner"))return 0;
                string folder=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"trial-"+Guid.NewGuid().ToString("N"));
                Directory.CreateDirectory(folder);
                string orig="# 模拟\r\n[features]\r\nrespect_system_proxy = false  # 保留\r\n[other]\r\ntest=1\r\n";
                var t=new Tuner(folder);
                File.WriteAllText(t.FileName,orig);
                var p=new Probe{Proxy=true,Tls=150};
                var yes=new Doctor{Success=true,Hint="已开启"};var no=new Doctor{Success=false};
                Action<string> report=Console.WriteLine;
                t.Run(p,x=>yes,report);
                Assert(t.Backup==""&&File.ReadAllText(t.FileName)==orig,"healthy skip");
                int i=0;
                t.Run(p,x=>(i++==0?no:yes),report);
                Assert(t.Backup==""&&File.ReadAllText(t.FileName)==orig,"transient failure recovered without change");
                i=0;
                t.Run(p,x=>x||++i==3?yes:no,report);
                Assert(File.ReadAllText(t.FileName)==orig.Replace("false","true")&&File.ReadAllText(t.Backup)==orig&&t.Restorable()!=null,"backup and edit");
                t.Undo();Assert(File.ReadAllText(t.FileName)==orig,"undo");
                t.Run(p,x=>x?yes:no,report);
                Assert(t.Note.Contains("自动还原")&&File.ReadAllText(t.FileName)==orig,"post-failure rollback");
                i=0;
                t.Run(p,x=>x||++i==3?yes:no,report);
                File.AppendAllText(t.FileName,"# changed");
                t.Undo();Assert(File.ReadAllText(t.FileName).EndsWith("# changed"),"overwrite hazard");
                Assert(Tuner.Change("[features]\nfoo = 1\n")=="[features]\nrespect_system_proxy = true\nfoo = 1\n","insert");
                Assert(Tuner.Change("[features]\n[other]\nrespect_system_proxy = false\n")==null,"scope");
                File.WriteAllText(t.FileName,orig);
                bool locked=false;
                using(var s=File.Open(t.FileName,FileMode.Open,FileAccess.Read,FileShare.None)){
                    try{t.Run(p,x=>x?yes:no,report);}catch(IOException){locked=true;}
                }
                Assert(locked&&File.ReadAllText(t.FileName)==orig,"locked config");
                Console.WriteLine("Tuner tests passed");
                return 0;
            }
            var j=new Journal();var watch=Stopwatch.StartNew();j.Read();
            Console.WriteLine("Journal {0} ms count {1} error {2}",watch.ElapsedMilliseconds,j.All.Count,j.Error);
            foreach(var g in j.All.GroupBy(h=>h.Kind)) Console.WriteLine("{0} {1} timed {2}",g.Key,g.Count(),g.Count(h=>h.Duration>=0));
            foreach(var h in j.All.TakeLastSafe(7))Console.WriteLine("{0} {1} {2} {3}",h.Stamp,h.Kind,h.Label,h.Duration);
            int cnt=j.All.Count;watch.Restart();j.Read();
            Console.WriteLine("Incremental read {0} ms. {1} new",watch.ElapsedMilliseconds,j.All.Count-cnt);
            Assert(j.Error==""&&cnt>0,"log read");
            var m=Machine.Sample(); Console.WriteLine("count={0} tcp={1} local={2} exe={3}",m.Count,m.Links,m.Local,m.Exe);
            if(args.Contains("live")){
                var p=new Probe();p.Run(Console.WriteLine).GetAwaiter().GetResult();
                for(int i=2;i<6;i++)Console.WriteLine("{0} {1} {2}",i,p.L[i].Value,p.L[i].Text);
                Console.WriteLine("HTTPS "+p.Http);
                var d=Doctor.Run(m.Exe);Console.WriteLine("Doctor {0} {1} {2}",d.Success,d.Result,d.Hint);
                Assert(d.Success.HasValue,"doctor not parsed");
                Assert(p.Tls.HasValue,"no TLS");
            }
            if(args.Contains("test")){
                var p=new Probe();
                var lo=IPAddress.Loopback;
                TcpListener fake=new TcpListener(lo,0);fake.Start();int port=((IPEndPoint)fake.LocalEndpoint).Port;
                var uri=new Uri("http://127.0.0.1:"+port);
                var server=Task.Run(()=>{using(var c=fake.AcceptTcpClient()){var stream=c.GetStream();stream.ReadTimeout=5000;stream.Read(new byte[8192],0,8192);byte[] response=System.Text.Encoding.ASCII.GetBytes("HTTP/1.1 407 Proxy Authentication Required\r\n\r\n");stream.Write(response,0,response.Length);}});
                p.Run(Console.WriteLine,uri).GetAwaiter().GetResult();fake.Stop();server.Wait();
                Assert(p.Failure==4&&p.L[4].Value=="HTTP 407"&&p.L[5].State==0,"misclassified 407");
                p=new Probe();p.Run(Console.WriteLine,uri).GetAwaiter().GetResult();
                Assert(p.Failure==3&&p.L[3].Text.Contains("10061"),"misclassified refused");
                Console.WriteLine("Proxy auth + refusal tests passed");
                j=new Journal();DateTime t=DateTime.UtcNow;
                j.Push(t,"A","ws","connecting to Responses WebSocket");
                j.Push(t,"B","ws","successfully connected status=101");
                j.Push(t.AddSeconds(15),"A","retry","retries=5 max_retries=5 error_kind=\"request_timeout\"");
                j.Push(t.AddSeconds(17),"A","fallback","timeout");
                j.Push(t.AddSeconds(18),"B","retry","status=429");
                Assert(j.All[1].Duration<0&&j.All[2].Layer==6&&j.All[2].Label.Contains("5/5")&&j.All[3].Kind=="fallback"&&j.All[4].Detail=="HTTP 429","log classification");
                Assert(Doctor.Parse("[!!] websocket    Responses WebSocket timed out").Success==false&&Doctor.Parse("unrecognized").Success==null,"doctor negatives");
                Console.WriteLine("Replay + doctor classification passed");
            }
            return 0;
        }catch(Exception e){Console.Error.WriteLine(e);return 1;}
    }
    static System.Collections.Generic.IEnumerable<Hit> TakeLastSafe(this System.Collections.Generic.List<Hit> h,int n){return h.Skip(Math.Max(0,h.Count-n));}
}
}
