using System;
using System.IO;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Net;
using System.Net.Http;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using Microsoft.VisualBasic.FileIO;

namespace Pulse {
internal sealed class Position {
    public string Code,Name,Opened;
    public int Shares;
    public decimal Value,Float;
    public decimal? Flow,Invested;
    public bool Provisional;
    public string SessionDate,LastTrade;
    public int? OpeningShares;
    public decimal TradeCash;
    public decimal? ExportDayProfit;
    public decimal? Today(Ticker quote,DateTime now){
        if(quote==null||quote.At.Date!=now.Date||quote.Previous<=0)return null;
        var day=now.ToString("yyyyMMdd",CultureInfo.InvariantCulture);
        decimal amount;
        if(day==SessionDate){
            if(LastTrade!=null&&String.CompareOrdinal(quote.At.ToString("HH:mm:ss",CultureInfo.InvariantCulture),LastTrade)<0)return null;
            if(ExportDayProfit.HasValue)amount=ExportDayProfit.Value+quote.Price*Shares-Value;
            else if(OpeningShares.HasValue)amount=quote.Price*Shares-quote.Previous*OpeningShares.Value+TradeCash;
            else return null;
        }else{
            if(SessionDate==null||String.CompareOrdinal(day,SessionDate)<0)return null;
            amount=(quote.Price-quote.Previous)*Shares;
        }
        return Decimal.Round(amount,2,MidpointRounding.AwayFromZero);
    }
    public DateTime? Since(){
        DateTime d;
        return DateTime.TryParseExact(Opened,"yyyyMMdd",CultureInfo.InvariantCulture,DateTimeStyles.None,out d)?(DateTime?)d:null;
    }
    public string Symbol(){return ("56".Contains(Code[0].ToString())?"sh":"sz")+Code;}
}
internal sealed class StockBook {
    public string FileName,AsOf,Kind;
    public long Revision,SourceLength;
    public string BusinessDate;
    public bool VerifiedEmpty;
    public List<Position> Items=new List<Position>();
    public static DateTime ChinaNow(){return DateTime.UtcNow.AddHours(8);}
    public static readonly string Store=Path.Combine(Paths.Data,"holdings-v1.dpapi");
    public void Save(){
        var clear=Encoding.UTF8.GetBytes(new JavaScriptSerializer().Serialize(this));
        byte[] bytes;
        try{bytes=ProtectedData.Protect(clear,null,DataProtectionScope.CurrentUser);}
        finally{Array.Clear(clear,0,clear.Length);}
        Directory.CreateDirectory(Path.GetDirectoryName(Store));
        var temp=Store+".tmp";
        File.WriteAllBytes(temp,bytes);
        if(File.Exists(Store))File.Replace(temp,Store,null);else File.Move(temp,Store);
    }
    public static StockBook Restore(){
        if(!File.Exists(Store))return null;
        var b=ProtectedData.Unprotect(File.ReadAllBytes(Store),null,DataProtectionScope.CurrentUser);
        try{
            var x=new JavaScriptSerializer().Deserialize<StockBook>(Encoding.UTF8.GetString(b));x.Check();
            // Old table snapshots used the filesystem timestamp as a trading day.
            // Re-read only the original revision. Never infer today's P/L from that timestamp.
            if(x.SourceLength==0){
                if(x.Kind=="持仓文件"){
                    x.Kind="持仓文件（修改时间）";
                    foreach(var p in x.Items){p.SessionDate=null;p.ExportDayProfit=null;}
                }else if(x.Items.Count>0)x.BusinessDate=x.Items[0].SessionDate;
                try{
                    if(File.GetLastWriteTimeUtc(x.FileName).Ticks==x.Revision){
                        var upgraded=Read(x.FileName,x);
                        if(upgraded.Revision==x.Revision)return upgraded;
                    }
                }catch{ /* Keep the last verified snapshot and suppress day estimates. */ }
            }
            return x;
        }
        finally{Array.Clear(b,0,b.Length);}
    }
    void Check(){
        if((Items.Count==0)!=VerifiedEmpty||Items.Count>300||Items.Select(x=>x.Code).Distinct().Count()!=Items.Count)throw new InvalidDataException("无法核实空仓、持仓重复或数量异常");
        foreach(var p in Items){
            if(!Regex.IsMatch(p.Code??"",@"^[01356][0-9]{5}$")||p.Shares<=0||p.Value<0||String.IsNullOrWhiteSpace(p.Name)||p.Name.Length>40)
                throw new InvalidDataException("请检查证券代码、名称、数量和市值");
            if(p.Opened!=null&&(!p.Since().HasValue||p.Since().Value>ChinaNow().Date))throw new InvalidDataException("建仓日期异常");
        }
    }
    sealed class Report {
        public object[][] rows {get;set;}
        public object[][] result {get;set;}
        public object[] extra {get;set;}
        public Dictionary<string,decimal[]> hold {get;set;}
        public Dictionary<string,decimal[]> newh {get;set;}
    }
    static decimal Money(object x){
        decimal n;
        if(!decimal.TryParse(Convert.ToString(x,CultureInfo.InvariantCulture),NumberStyles.Number,CultureInfo.InvariantCulture,out n))throw new InvalidDataException("金额格式不正确");
        return n;
    }
    static int Quantity(decimal n){if(n!=Decimal.Truncate(n))throw new InvalidDataException("股数格式不正确");return checked((int)n);}
    void ParseReport(string source){
        // Only parse the embedded plain JSON. No execution of HTML or script.
        const string mark="const D=";
        int a=source.IndexOf(mark,StringComparison.Ordinal);
        int b=source.IndexOf("};",Math.Max(0,a),StringComparison.Ordinal);
        if(a<0||b<=a+mark.Length)throw new InvalidDataException("无法识别复盘文件");
        var doc=new JavaScriptSerializer().Deserialize<Report>(source.Substring(a+mark.Length,b+1-a-mark.Length));
        var rows=doc.rows.ToList();
        if(doc.newh!=null&&doc.extra!=null)rows.Add(doc.extra);
        var holdings=doc.newh??doc.hold;
        bool closed=holdings.Count==0&&doc.result.Length>0&&doc.result.All(x=>Money(x[11])==0)&&rows.Any(x=>(string)x[4]=="卖出");
        var date=doc.result.Where(x=>closed||Money(x[11])>0).Select(x=>(string)x[3]).Max();
        SetDate(date);
        VerifiedEmpty=closed;
        Kind=doc.newh==null?"复盘快照":"盘中快照";
        foreach(var pair in holdings){
            var code=pair.Key;
            var cycle=doc.result.Single(x=>(string)x[0]==code&&Money(x[11])>0);
            var events=rows.Where(x=>(string)x[13]==(string)cycle[12]&&(string)x[2]==code).ToList();
            int qty=Quantity(pair.Value[0]);
            decimal net=events.Sum(x=>(string)x[4]=="买入"?Money(x[6]):(string)x[4]=="卖出"?-Money(x[6]):0m);
            if(qty!=net)throw new InvalidDataException("复盘持股数与成交记录不一致");
            var trades=rows.Where(x=>(string)x[0]==date&&(string)x[2]==code&&((string)x[4]=="买入"||(string)x[4]=="卖出")).ToList();
            int opening=qty-trades.Sum(x=>((string)x[4]=="买入"?1:-1)*Quantity(Money(x[6])));
            if(opening<0)throw new InvalidDataException("无法核对昨日股数");
            Items.Add(new Position{Code=code,Name=(string)cycle[1],Opened=(string)cycle[2],Shares=qty,Value=pair.Value[1],Float=pair.Value[2],
                SessionDate=date,OpeningShares=opening,TradeCash=trades.Sum(x=>Money(x[8])),LastTrade=trades.Select(x=>(string)x[1]).Max(),
                Provisional=doc.extra!=null&&doc.newh!=null&&(string)doc.extra[2]==code,
                Invested=-events.Where(x=>(string)x[4]=="买入").Sum(x=>Money(x[8])),Flow=events.Sum(x=>Money(x[8]))});
        }
    }
    static int Col(string[] headers,params string[] keys){return Array.FindIndex(headers,h=>keys.Contains(h.Trim()));}
    static readonly string[] dateFields={"业务日期","交易日期","交易日","持仓日期","数据日期","报表日期","截止日期","截至日期","对账日期"};
    void SetDate(string raw){
        DateTime day;
        string input=(raw??"").Trim().Trim('\'','"','=').Replace('/','-').Replace('年','-').Replace('月','-').Replace("日","");
        if(!DateTime.TryParseExact(input,new[]{"yyyyMMdd","yyyy-M-d","yyyy-M-d H:mm","yyyy-M-d H:mm:ss","yyyyMMdd H:mm:ss"},
                CultureInfo.InvariantCulture,DateTimeStyles.AllowWhiteSpaces,out day)||day.Date>ChinaNow().Date)
            throw new InvalidDataException("报表日期无效");
        string date=day.ToString("yyyyMMdd",CultureInfo.InvariantCulture);
        if(BusinessDate!=null&&BusinessDate!=date)throw new InvalidDataException("表内业务日期不一致");
        BusinessDate=date;
        AsOf=day.ToString("yyyy-MM-dd",CultureInfo.InvariantCulture);
    }
    void ReadHeadingDate(string[] fields){
        for(int i=0;i<fields.Length;i++){
            string[] pair=fields[i].Split(new[]{'：',':'},2);
            if(!dateFields.Contains(pair[0].Trim()))continue;
            string value=pair.Length==2?pair[1].Trim():"";
            if(value==""&&i+1<fields.Length)value=fields[i+1].Trim();
            if(value.Length>0)SetDate(value);
        }
    }
    public bool SameSource(FileInfo file){
        return file.Exists&&file.LastWriteTimeUtc.Ticks==Revision&&(SourceLength==0||file.Length==SourceLength);
    }
    public bool OlderThan(StockBook previous){
        return BusinessDate!=null&&previous.BusinessDate!=null&&String.CompareOrdinal(BusinessDate,previous.BusinessDate)<0;
    }
    void ParseTable(string raw,StockBook previous){
        Kind="持仓文件（修改时间）";
        AsOf=new DateTime(Revision,DateTimeKind.Utc).AddHours(8).ToString("yyyy-MM-dd HH:mm",CultureInfo.InvariantCulture);
        using(var parser=new TextFieldParser(new StringReader(raw))){
            parser.TextFieldType=FieldType.Delimited;parser.SetDelimiters(raw.Contains("\t")?"\t":",");
            parser.HasFieldsEnclosedInQuotes=true;
            string[] h=null;
            while(!parser.EndOfData){
                h=parser.ReadFields();
                if(Col(h,"证券代码","股票代码","代码")>=0)break;
                ReadHeadingDate(h);
            }
            if(h==null)throw new InvalidDataException("空文件");
            int code=Col(h,"证券代码","股票代码","代码"),name=Col(h,"证券名称","股票名称","名称"),
                qty=Col(h,"证券数量","持仓数量","股票余额","股份余额","实际数量","参考股数","持股数量","数量"),
                mv=Col(h,"最新市值","证券市值","市值","参考市值"),pl=Col(h,"摊薄浮动盈亏","持仓盈亏","浮动盈亏","盈亏","参考盈亏"),
                opened=Col(h,"建仓日期","买入日期","首次买入日期"),intraday=Col(h,"当日盈亏","今日盈亏","当日参考盈亏"),date=Col(h,dateFields);
            if(new[]{code,name,qty,mv,pl}.Any(n=>n<0))throw new InvalidDataException("请导出完整资金股份表，含代码、名称、数量、市值、浮动盈亏");
            bool zeroRow=false,zeroTotal=false,totalSeen=false;
            int required=new[]{code,name,qty,mv,pl,opened,intraday,date}.Max()+1;
            var seen=new HashSet<string>();
            while(!parser.EndOfData){
                var r=parser.ReadFields();
                if(r.All(String.IsNullOrWhiteSpace))continue;
                if(totalSeen)throw new InvalidDataException("合计后还有证券记录");
                if(r[0].Trim()=="合计"||r[0].Trim()=="总计"){
                    totalSeen=true;
                    if(date>=0&&date<r.Length&&date!=0&&!String.IsNullOrWhiteSpace(r[date]))SetDate(r[date]);
                    if(r.Length>Math.Max(qty,mv)&&r[qty].Trim()!=""&&r[mv].Trim()!=""&&r[qty].Trim()!="--"&&r[mv].Trim()!="--"){
                        decimal quantity=Money(r[qty]),value=Money(r[mv]);
                        if(quantity!=Items.Sum(item=>(decimal)item.Shares)||Math.Abs(value-Items.Sum(item=>item.Value))>.01m)
                            throw new InvalidDataException("持仓与合计不符");
                        zeroTotal=quantity==0&&value==0;
                    }
                    continue;
                }
                if(r.Length<required)throw new InvalidDataException("文件行不完整");
                if(date>=0)SetDate(r[date]);
                int q=Quantity(Money(r[qty]));
                string c=r[code].Trim().Trim('\'','"','=');
                if(c.Length==0)throw new InvalidDataException("缺少证券代码");
                c=c.PadLeft(6,'0');
                if(c=="000000"||!Regex.IsMatch(c,@"^[01356][0-9]{5}$")||String.IsNullOrWhiteSpace(r[name])||!seen.Add(c))
                    throw new InvalidDataException("证券代码或名称异常，或有重复记录");
                decimal valueAtExport=Money(r[mv]);
                if(q==0){
                    if(valueAtExport!=0||String.IsNullOrWhiteSpace(r[pl]))throw new InvalidDataException("无法确认零股记录");
                    if(r[pl].Trim()!="--")Money(r[pl]);
                    zeroRow=true;continue;
                }
                var old=previous==null?null:previous.Items.FirstOrDefault(x=>x.Code==c);
                string since=opened>=0&&!String.IsNullOrWhiteSpace(r[opened])?r[opened].Replace("-","").Replace("/",""):old==null?null:old.Opened;
                var p=new Position{Code=c,Name=r[name].Trim(),Opened=since,Shares=q,Value=valueAtExport,Float=Money(r[pl]),SessionDate=BusinessDate};
                if(BusinessDate!=null&&intraday>=0&&!String.IsNullOrWhiteSpace(r[intraday])&&r[intraday].Trim()!="--")p.ExportDayProfit=Money(r[intraday]);
                if(old!=null&&old.Shares==q&&since==old.Opened&&Math.Abs((old.Value-old.Float)-(p.Value-p.Float))<.02m){
                    p.Invested=old.Invested;p.Flow=old.Flow;p.Provisional=old.Provisional;
                    if(p.SessionDate==old.SessionDate){p.OpeningShares=old.OpeningShares;p.TradeCash=old.TradeCash;p.LastTrade=old.LastTrade;}
                    else if(old.SessionDate!=null&&String.CompareOrdinal(old.SessionDate,p.SessionDate)<0)p.OpeningShares=q;
                }
                Items.Add(p);
            }
            if(BusinessDate!=null)Kind="持仓文件";
            VerifiedEmpty=Items.Count==0&&(zeroRow||zeroTotal);
        }
    }
    public static StockBook Read(string file,StockBook previous){
        var f=new FileInfo(file);
        if(!f.Exists||f.Length<1||f.Length>4*1024*1024||f.FullName.StartsWith(@"\\"))
            throw new InvalidDataException("请选择本机的持仓导出或复盘文件");
        var result=new StockBook{FileName=f.FullName,Revision=f.LastWriteTimeUtc.Ticks,SourceLength=f.Length};
        var bytes=File.ReadAllBytes(f.FullName);string raw;
        try{raw=new UTF8Encoding(false,true).GetString(bytes).TrimStart('\uFEFF');}
        catch(DecoderFallbackException){raw=Encoding.GetEncoding(936).GetString(bytes);}
        if(f.Extension.ToLowerInvariant().StartsWith(".htm"))result.ParseReport(raw);
        else result.ParseTable(raw,previous);
        f.Refresh();if(f.LastWriteTimeUtc.Ticks!=result.Revision||f.Length!=bytes.Length)throw new InvalidDataException("文件仍在写入");
        result.Check();return result;
    }
}
internal sealed class Ticker {
    internal decimal Price,Previous;
    internal DateTime At;
    static readonly HttpClient client=new HttpClient(new HttpClientHandler{UseCookies=false,AllowAutoRedirect=false,
        SslProtocols=System.Security.Authentication.SslProtocols.Tls12,AutomaticDecompression=DecompressionMethods.GZip})
        {Timeout=TimeSpan.FromSeconds(9),MaxResponseContentBufferSize=262144};
    internal static Ticker Parse(string row,DateTime now,out string symbol){
        symbol=null;
        var m=Regex.Match(row.Trim(),@"^v_((?:sh|sz)[0-9]{6})=""([^""]+)""$");
        if(!m.Success)return null;
        var parts=m.Groups[2].Value.Split('~');
        string id=m.Groups[1].Value;
        decimal price,prior;DateTime at;
        if(parts.Length<31||parts[2]!=id.Substring(2)||
            !Decimal.TryParse(parts[3],NumberStyles.AllowDecimalPoint,CultureInfo.InvariantCulture,out price)||price<=0||
            !Decimal.TryParse(parts[4],NumberStyles.AllowDecimalPoint,CultureInfo.InvariantCulture,out prior)||prior<0||
            !DateTime.TryParseExact(parts[30],"yyyyMMddHHmmss",CultureInfo.InvariantCulture,DateTimeStyles.None,out at)||at>now.AddMinutes(5))return null;
        symbol=id;return new Ticker{Price=price,Previous=prior,At=at};
    }
    internal static async Task<Dictionary<string,Ticker>> Query(StockBook book){
        var result=new Dictionary<string,Ticker>();
        var ids=book.Items.Select(p=>p.Symbol()).ToArray();
        for(int start=0;start<ids.Length;start+=60){
            var batch=ids.Skip(start).Take(60).ToArray();
            if(batch.Any(s=>!Regex.IsMatch(s,@"^(sh|sz)[0-9]{6}$")))throw new InvalidDataException();
            var bytes=await client.GetByteArrayAsync("https://qt.gtimg.cn/q="+String.Join(",",batch)).ConfigureAwait(false);
            foreach(string row in Encoding.GetEncoding(936).GetString(bytes).Split(';')){
                string code;var q=Parse(row,StockBook.ChinaNow(),out code);
                if(q!=null&&batch.Contains(code))result[code]=q;
            }
        }
        return result;
    }
}
}
