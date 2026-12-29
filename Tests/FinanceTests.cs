using System;
using System.IO;
using System.Text;
using System.Linq;
using System.Globalization;
using Pulse;

internal static class FinanceTests {
    static int count;
    static string folder;
    static void Require(bool ok,string label){if(!ok)throw new Exception(label);count++;}
    static StockBook Read(string text,StockBook previous=null){
        var f=Path.Combine(folder,"模拟持仓.csv");
        File.WriteAllText(f,text,new UTF8Encoding(true));
        return StockBook.Read(f,previous);
    }
    static void Reject(string text,string label){
        try{Read(text);}catch(InvalidDataException){count++;return;}
        throw new Exception("Unexpected acceptance: "+label);
    }
    static void Holdings(){
        string h="证券代码,证券名称,持股数量,市值,持仓盈亏,今日盈亏";
        string one="000001,模拟,100,1500,120,20";
        string zero="000001,模拟,0,0,0,0";
        var now=StockBook.ChinaNow().Date;
        string today=now.ToString("yyyyMMdd",CultureInfo.InvariantCulture);
        string old=now.AddDays(-1).ToString("yyyy-MM-dd",CultureInfo.InvariantCulture);
        var q=new Ticker{Price=17m,Previous=16m,At=now};
        var undated=Read(h+"\n"+one);
        Require(undated.Items.Count==1&&undated.BusinessDate==null,"legacy CSV");
        Require(undated.Items[0].Today(q,now)==null,"no day estimate inferred from mtime");
        Require(undated.SameSource(new FileInfo(undated.FileName)),"source metadata");
        var dated=Read(h+",业务日期\n"+one+","+today);
        Require(dated.Items[0].Today(q,now)==220m,"verified day estimate");
        var previous=Read("报表日期："+old+"\n"+h+"\n"+one);
        Require(previous.OlderThan(dated)&&!dated.OlderThan(previous),"business date order");
        Require(previous.Items[0].Today(q,now)==100m,"resaved report excludes old intraday P/L");
        var tsv=Read(("交易日期,"+today+"\n"+h+"\n"+one).Replace(',','\t'));
        Require(tsv.Items[0].Today(q,now)==220m,"TSV metadata");
        Require(Read(h+"\n"+zero,dated).VerifiedEmpty,"zero holding");
        Require(Read(h+"\n合计,,0,0,0,0",dated).VerifiedEmpty,"certified empty");
        Require(Read(h+",交易日\n合计,,0,0,0,0,"+old).OlderThan(dated),"resaved older zero total");
        Require(Read(h+"\n"+one+"\n合计,,100,1500,0,0").Items.Count==1,"matching total");
        Reject(h+"\n","header alone");
        Reject(h+"\n000001,模拟,0","truncated row");
        Reject(h+"\n000001,模拟,0,15,0,0","invalid zero");
        Reject(h+"\n"+zero+"\n合计,,10,50,0,0","mismatched total");
        Reject(h+"\n"+one+"\n"+zero,"duplicate security");
        Reject("业务日期："+old+"\n"+h+",交易日期\n"+one+","+today,"conflicting dates");
        Reject(h+",交易日期\n"+one+",20250230","invalid date");
        Reject(h+"\n,模拟,0,0,0,0","no security");
        Reject(h+"\n0,模拟,0,0,0,0","zero code");
        Require(Read(h+"\n"+zero+"\n000002,测试,5,50,10,3").Items.Count==1,"mixed portfolio");
    }
    static void Markets(){
        var end=new DateTime(2025,10,10,15,0,0);
        foreach(int i in new[]{1,2,3}){
            var f=new MarketFeed(i);
            var axis=new MarketAxis(0,end);
            var newest=new MarketPoint(end,12);
            var older=new MarketPoint(end.AddMinutes(-5),11);
            f.ApplyBars(new[]{older,newest},false);
            f.ApplyBars(new[]{older},false);
            Require(f.MinuteFailed&&f.Range(axis).Latest==newest,"reject older candle");
            f.ApplyBars(null,false);
            Require(f.MinuteFailed&&f.Range(axis).Latest==newest,"outage");
            var corrected=new MarketPoint(end,13);
            f.ApplyBars(new[]{corrected},false);
            Require(!f.MinuteFailed&&f.Range(axis).Latest==corrected&&f.Range(axis).Points.Length==2,"same timestamp correction");
            var recent=new MarketPoint(end.Date.AddDays(-1),10);
            var early=new MarketPoint(end.Date.AddDays(-2),9);
            f.ApplyBars(new[]{early,recent},true);
            f.ApplyBars(new[]{early},true);
            Require(f.HistoryFailed&&f.Range(axis).Reference==recent,"reject older close");
        }
    }
    public static int RunAll(){
        folder=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"finance-"+Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(folder);
        Holdings();Markets();
        Console.WriteLine("Finance checks passed: "+count);
        return 0;
    }
}
