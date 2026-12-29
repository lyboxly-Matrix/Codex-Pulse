using System;
using System.IO;
using System.Linq;
using System.Text;
using System.Globalization;
using System.Reflection;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Markup;
using System.Windows.Threading;
using System.Threading.Tasks;
using System.Collections.Generic;
using System.Security.Cryptography;

namespace Pulse {
internal sealed class PortfolioPage:Grid {
    Grid ui;
    readonly DispatcherTimer timer=new DispatcherTimer(DispatcherPriority.Background){Interval=TimeSpan.FromSeconds(5)};
    StockBook book;
    StockBook pendingReduction;
    readonly Dictionary<string,Ticker> quotes=new Dictionary<string,Ticker>();
    DateTime next=DateTime.MinValue,renderDate=DateTime.MinValue;
    bool round,hidden,busy,failed,descending,lastSession;
    int sort=6;
    string warning="",error="";
    static readonly string[] labels={"证券","持股","现价","今涨跌","市值","今日盈亏","持仓盈亏","收益率","持有"};
    static readonly double[] widths={104,62,60,74,85,87,94,73,59};
    static readonly CultureInfo fmt=CultureInfo.InvariantCulture;
    T Get<T>(string name) where T:FrameworkElement{return (T)ui.FindName(name);}
    Button Btn(string name){return Get<Button>(name);}
    TextBlock Txt(string name){return Get<TextBlock>(name);}
    void Click(string name,Action action){Btn(name).Click+=(s,e)=>action();}
    static string Money(decimal n){return n.ToString("N2",fmt);}
    static string Signed(decimal? n){return n.HasValue?(n>0?"+":"")+Money(n.Value):"—";}
    static string Percent(decimal? n){return n.HasValue?(n>0?"+":"")+(n.Value*100m).ToString("0.00",fmt)+"%":"—";}
    static string Price(decimal n){return n.ToString("0.00##",fmt);}
    static string Change(decimal? n){return n.HasValue?(n>0?"+":"")+Price(n.Value):"—";}
    static string ColorOf(decimal? n){return n>0?"FF8A83":n<0?"61E4B0":"C2DAD3";}
    sealed class Row {
        public Position Item;
        public Ticker Tick;
        public int? Days;
        public decimal Price,Value;
        public decimal? Profit,Rate,Cost,Move,MoveRate,DayProfit;
        public Row(Position p,Ticker tick,bool round,DateTime now){
            Item=p;Tick=tick;
            var since=p.Since();if(since.HasValue)Days=(now.Date-since.Value.Date).Days;
            Price=tick==null?p.Value/p.Shares:tick.Price;
            Value=tick==null?p.Value:Decimal.Round(Price*p.Shares,2,MidpointRounding.AwayFromZero);
            Cost=round?p.Invested:p.Value-p.Float;
            Profit=round?Value+p.Flow:Value-p.Value+p.Float;
            if(Cost>0&&Profit.HasValue)Rate=Profit/Cost;
            if(tick!=null&&tick.At.Date==now.Date&&tick.Previous>0){
                Move=tick.Price-tick.Previous;MoveRate=Move/tick.Previous;
                DayProfit=p.Today(tick,now);
            }
        }
        public decimal? Key(int index){
            switch(index){
                case 1:return Item.Shares;case 2:return Price;case 3:return MoveRate;
                case 4:return Value;case 5:return DayProfit;case 6:return Profit;
                case 7:return Rate;case 8:return Days;default:return 0;
            }
        }
    }
    public PortfolioPage(){
        PreviewKeyDown+=(s,e)=>{if(e.Key==Key.Escape&&Get<Grid>("Modal").IsVisible){CloseInfo();e.Handled=true;}};
        try{book=StockBook.Restore();}catch{warning="无法读取本机持仓，请重新选择来源";}
        Restyle();
        timer.Tick+=(s,e)=>Poll(false);
        IsVisibleChanged+=(s,e)=>{
            if(IsVisible){Render();timer.Start();Poll(false);}
            else{timer.Stop();CloseInfo();}
        };
    }
    public void Restyle(){
        double offset=ui==null?0:Get<ScrollViewer>("ListScroll").VerticalOffset;
        Children.Clear();ui=GoldSkin.Load("Portfolio.xaml");
        GoldSkin.Trim(ui,"SummaryPanel","Update");
        ui.Background=Brushes.Transparent;Glass.Soften(ui,"SummaryPanel",.55);Glass.Soften(ui,"PortfolioFoot",.45);
        Children.Add(ui);
        Click("Update",()=>Poll(true));Click("PickFile",Choose);Click("Open",()=>{if(hidden)Mask();else Choose();});
        Click("Privacy",Mask);Click("Dismiss",CloseInfo);
        Click("Basis",()=>{round=!round;Render();});
        Click("Help",()=>Info("持仓与报价",
            "今涨跌上行是相对昨收的涨跌幅，下行是每股或每份的涨跌额。今日盈亏仅估算当前持仓，按昨日股数和已知当日成交净额计算，未计入已清仓品种。非当日报价或数据不足时显示横线。\n\n"+
            "持仓来自本机复盘或完整导出。成交后请覆盖原文件。缺少业务日期时不估算今日盈亏。来源异常时暂停估值，仅保留上次持仓快照。\n\n"+
            "沪深报价来自腾讯行情，查询只发送证券代码。按北京时间在交易时段每 15 秒尝试更新，其他时间降频。报价可能延迟，不能用作下单依据。\n\n"+
            "券商口径以导出浮盈亏加上之后的市值变动估算。本轮口径以市值加本轮买卖、税费、红利等净现金流计算，收益率分母为累计买入支出。实际交割以券商为准。\n\n"+
            "持有天数按本轮首次买入至今天的自然日差计算。缺少历史时显示横线。点击列名排序，点持仓行看明细。F8 返回监控。"));
        Columns();
        Get<ScrollViewer>("ListScroll").SizeChanged+=(s,e)=>{
            if(e.HeightChanged)ResizeRows();
        };
        if(offset>0)Get<ScrollViewer>("ListScroll").ScrollToVerticalOffset(offset);
        Get<ScrollViewer>("ListScroll").ScrollChanged+=(s,e)=>{
            var v=(ScrollViewer)s;
            Get<Grid>("Columns").Margin=new Thickness(16,1,16+Math.Max(0,v.ActualWidth-v.ViewportWidth),0);
        };
    }
    void ResizeRows(){
        var list=Get<StackPanel>("Entries");
        if(list.Children.Count==0)return;
        double height=Math.Max(34,Math.Min(42,Math.Floor(Get<ScrollViewer>("ListScroll").ActualHeight/list.Children.Count)));
        foreach(Button row in list.Children)row.Height=height;
    }
    void Info(string title,string details){
        Txt("DetailTitle").Text=title;Txt("Detail").Text=details;
        Get<Grid>("Modal").Visibility=Visibility.Visible;Btn("Dismiss").Focus();
    }
    void CloseInfo(){
        Get<Grid>("Modal").Visibility=Visibility.Collapsed;
        Txt("Detail").Text="";Txt("DetailTitle").Text="";
    }
    void Mask(){
        hidden=!hidden;CloseInfo();Render();
        if(!hidden)Poll(false);
    }
    void Choose(){
        if(busy)return;
        var dialog=new Microsoft.Win32.OpenFileDialog{Title="选择复盘或完整资金股份表",Filter="本地持仓文件|*.html;*.htm;*.txt;*.csv"};
        if(dialog.ShowDialog(Window.GetWindow(this))!=true)return;
        try{
            var fresh=StockBook.Read(dialog.FileName,book!=null&&String.Equals(dialog.FileName,book.FileName,StringComparison.OrdinalIgnoreCase)?book:null);
            if(MessageBox.Show(Window.GetWindow(this),"识别到 "+fresh.Items.Count+" 只证券。使用此文件并跟踪后续更改？\n仅证券代码用于查询腾讯行情。","切换持仓来源",MessageBoxButton.OKCancel,MessageBoxImage.Question)!=MessageBoxResult.OK)return;
            Replace(fresh);Render();Poll(true);
        }catch(Exception ex){Info("未切换持仓来源",(ex is InvalidDataException?ex.Message:"无法读取或保存该文件。")+" 请核对完整持仓表。");}
    }
    void Replace(StockBook fresh){
        fresh.Save();book=fresh;pendingReduction=null;quotes.Clear();next=DateTime.MinValue;warning=error="";failed=false;
        CloseInfo();
        if(!book.Items.Any(p=>p.Flow.HasValue))round=false;
    }
    void Freeze(string reason){
        if(warning==reason&&quotes.Count==0&&renderDate==StockBook.ChinaNow().Date)return;
        quotes.Clear();next=DateTime.MinValue;warning=reason;failed=false;error="";
        CloseInfo();Render();
    }
    static bool InSession(DateTime t){
        if(t.DayOfWeek==DayOfWeek.Saturday||t.DayOfWeek==DayOfWeek.Sunday)return false;
        int m=t.Hour*60+t.Minute;
        return m>=555&&m<=691||m>=780&&m<=901;
    }
    async void Poll(bool force){
        if(!IsVisible||busy||hidden||book==null)return;
        busy=true;
        try{
            var now=StockBook.ChinaNow();
            string before=warning;
            try{
                var f=new FileInfo(book.FileName);
                if(!f.Exists){Freeze("源文件不可用");return;}
                if(f.LastWriteTimeUtc.Ticks<book.Revision){Freeze("文件版本较早");return;}
                if(!book.SameSource(f)){
                    if((DateTime.UtcNow-f.LastWriteTimeUtc).TotalSeconds<2){Freeze("等待文件写入完成");return;}
                    var currentBook=book;
                    var candidate=await Task.Run(()=>StockBook.Read(currentBook.FileName,currentBook));
                    if(currentBook!=book)return;
                    if(candidate.OlderThan(book)){Freeze("业务日期较早");return;}
                    // A valid prefix of a partly written file can look like a smaller portfolio.
                    // Check again at the next poll before committing a reduction, including zero.
                    f.Refresh();
                    if(!candidate.SameSource(f)){Freeze("等待文件写入完成");return;}
                    if(candidate.Items.Count<book.Items.Count&&(pendingReduction==null||!pendingReduction.SameSource(f))){
                        pendingReduction=candidate;Freeze("正在复核持仓减少");return;
                    }
                    Replace(candidate);Render();
                }else{pendingReduction=null;warning="";}
            }catch{Freeze("来源核对失败");return;}
            if(book.Items.Count==0){if(before!=warning)Render();return;}
            if(!force&&DateTime.UtcNow<next&&(!InSession(now)||lastSession)){
                if(renderDate!=now.Date||before!=warning)Render();
                else Foot(now);
                return;
            }
            if(!IsVisible||hidden)return;
            Btn("Update").IsEnabled=Btn("PickFile").IsEnabled=false;Btn("Update").Content="更新中…";
            var current=book;
            try{
                var received=await Ticker.Query(current);
                if(current!=book)return;
                if(!current.SameSource(new FileInfo(current.FileName))){Freeze("持仓来源已变化");return;}
                int accepted=0;
                DateTime minDate=DateTime.ParseExact(book.AsOf.Substring(0,10),"yyyy-MM-dd",fmt);
                foreach(var item in received){
                    Ticker old;
                    if(item.Value.At.Date<minDate||quotes.TryGetValue(item.Key,out old)&&old.At>item.Value.At)continue;
                    quotes[item.Key]=item.Value;accepted++;
                }
                failed=accepted<book.Items.Count;error=accepted==0?"未获得更新的报价":failed?"部分报价缺失":"";
            }catch{failed=true;error="行情连接失败";}
            lastSession=InSession(now);
            next=DateTime.UtcNow.AddSeconds(failed?60:lastSession?15:now.Hour>=11&&now.Hour<13?90:900);
            if(IsVisible)Render();
        }finally{
            busy=false;Btn("Update").Content="刷新行情";
            Btn("Update").IsEnabled=!hidden&&book!=null&&book.Items.Count>0;Btn("PickFile").IsEnabled=!hidden;
        }
    }
    void Foot(DateTime now){
        if(book==null||hidden)return;
        string q=quotes.Count==0?"持仓快照价":quotes.Count+"/"+book.Items.Count+" 只报价";
        bool delayed=false;
        if(quotes.Count>0){
            var min=quotes.Values.Min(x=>x.At);var max=quotes.Values.Max(x=>x.At);
            delayed=(now-min).TotalMinutes>5;
            q+="   "+min.ToString("MM/dd HH:mm:ss")+(min==max?"":" – "+max.ToString(min.Date==max.Date?"HH:mm:ss":"MM/dd HH:mm:ss"));
        }
        Txt("QuoteTime").Text=warning!=""?"估值暂停  ·  仅显示上次持仓快照":(failed?error+"  ·  ":"")+"腾讯行情  ·  "+q+(delayed?"  ·  非即时":"")+"  ·  "+(InSession(now)?"盘中轮询":"盘外降频");
        Txt("QuoteTime").Foreground=ColorKit.B(failed||delayed||warning!=""?"EDC080":"A5D8CB");
        Txt("SourceTime").Text="持仓  ·  "+book.AsOf+"  "+book.Kind+"    "+(warning!=""?warning:book.BusinessDate==null?"未标业务日期，今日盈亏暂缺":"仅跟踪本地文件，成交后请更新来源");
        Txt("SourceTime").Foreground=ColorKit.B(warning!=""?"FFCB83":"96B6AE");
    }
    void Columns(){
        var g=Get<Grid>("Columns");g.Children.Clear();g.ColumnDefinitions.Clear();
        for(int i=0;i<labels.Length;i++){
            int j=i;
            g.ColumnDefinitions.Add(new ColumnDefinition{Width=new GridLength(widths[i],GridUnitType.Star)});
            var button=new Button{Content=labels[i]+(sort==i?(descending?" ↓":" ↑"):""),HorizontalContentAlignment=i==0?HorizontalAlignment.Left:HorizontalAlignment.Right,
                Foreground=ColorKit.B(sort==i?"95F5CF":"8FB3AB"),FontSize=12,Padding=new Thickness(4,0,4,0)};
            if(i==3)button.ToolTip="按今日涨跌幅排序，下方为每股或每份涨跌额";
            if(i==5)button.ToolTip="按今日盈亏估算金额排序，含已知当日买卖净额";
            System.Windows.Automation.AutomationProperties.SetAutomationId(button,"PortfolioSort"+i);
            Grid.SetColumn(button,i);g.Children.Add(button);
            button.Click+=(s,e)=>{descending=sort==j?!descending:j!=0;sort=j;Columns();Render();Get<ScrollViewer>("ListScroll").ScrollToTop();};
        }
    }
    void Render(){
        var list=Get<StackPanel>("Entries");list.Children.Clear();
        bool visible=book!=null&&!hidden&&book.Items.Count>0;
        foreach(var n in new[]{"Columns","ListScroll","SummaryPanel"})Get<FrameworkElement>(n).Visibility=visible?Visibility.Visible:Visibility.Collapsed;
        Get<StackPanel>("Empty").Visibility=visible?Visibility.Collapsed:Visibility.Visible;
        Btn("Privacy").Content=hidden?"显示":"隐藏";Btn("Update").IsEnabled=visible&&!busy;
        Btn("PickFile").IsEnabled=!hidden&&!busy;Btn("Privacy").IsEnabled=book!=null;
        Btn("Basis").Visibility=visible&&book.Items.Any(p=>p.Flow.HasValue)?Visibility.Visible:Visibility.Collapsed;
        Btn("Basis").Content=round?"本轮口径 ⇄":"券商口径 ⇄";
        if(!visible){
            foreach(var n in new[]{"QuoteTime","SourceTime","Value","Return","Profit","Count","Longest","Today"}){Txt(n).Text="";Txt(n).ToolTip=null;}
            Txt("EmptyText").Text=hidden?"持仓已隐藏":warning!=""?warning:book!=null?"当前空仓  ·  继续跟踪来源文件":"关联本机复盘或完整资金股份表";
            if(book!=null&&!hidden){
                renderDate=StockBook.ChinaNow().Date;Txt("SourceTime").Text="上次核实  ·  "+book.AsOf+"  "+book.Kind+"  ·  空仓";
            }
            Btn("Open").Content=hidden?"显示持仓":"选择持仓来源";return;
        }
        var now=StockBook.ChinaNow();renderDate=now.Date;
        var rows=book.Items.Select(p=>new Row(p,quotes.ContainsKey(p.Symbol())?quotes[p.Symbol()]:null,round,now)).ToArray();
        decimal total=rows.Sum(r=>r.Value);bool complete=rows.All(r=>r.Profit.HasValue);
        decimal? profit=complete?rows.Sum(r=>r.Profit):null;decimal? cost=rows.Sum(r=>r.Cost);
        Txt("Count").Text=rows.Length+" 只";
        Txt("Value").Text=Money(total);Txt("Value").ToolTip=Money(total);
        decimal? today=rows.All(r=>r.DayProfit.HasValue)?rows.Sum(r=>r.DayProfit):null;
        Txt("Today").Text=Signed(today);Txt("Today").Foreground=ColorKit.B(ColorOf(today));
        Txt("Today").ToolTip=today.HasValue?"当前持仓今日盈亏估算 "+Signed(today)+" 元，含已知交易费用，未计已清仓证券":"缺少当日报价、昨收或日内交易依据，不汇总部分数据";
        Txt("ProfitLabel").Text=(round?"本轮盈亏":"浮动盈亏")+(complete?"  ·  估算":"  ·  缺少流水");
        Txt("Profit").Text=Signed(profit);Txt("Profit").ToolTip=Signed(profit);
        Txt("Return").Text=Percent(cost>0?profit/cost:null);
        Txt("Profit").Foreground=Txt("Return").Foreground=ColorKit.B(ColorOf(profit));
        var days=rows.Max(r=>r.Days);Txt("Longest").Text=days.HasValue?days+" 天":"—";
        IEnumerable<Row> ordered=sort==0?rows.OrderBy(x=>x.Item.Code):rows.OrderBy(x=>x.Key(sort));
        if(descending)ordered=ordered.Reverse();
        int index=0;
        foreach(var r in ordered.OrderBy(x=>x.Key(sort)==null)){
            var p=r.Item;var grid=new Grid();
            for(int i=0;i<widths.Length;i++)grid.ColumnDefinitions.Add(new ColumnDefinition{Width=new GridLength(widths[i],GridUnitType.Star)});
            var symbol=new StackPanel{VerticalAlignment=VerticalAlignment.Center,Margin=new Thickness(4,0,0,0)};
            symbol.Children.Add(new TextBlock{Text=p.Name,TextTrimming=TextTrimming.CharacterEllipsis,FontSize=13,Foreground=ColorKit.B("E6FAF3")});
            symbol.Children.Add(new TextBlock{Text=p.Code+(r.Tick==null?"  快照":""),FontSize=11,Foreground=ColorKit.B(r.Tick==null?"D4B180":"85AFA3")});
            grid.Children.Add(symbol);
            string[] values={"",p.Shares.ToString("N0",fmt),Price(r.Price),Percent(r.MoveRate),Money(r.Value),Signed(r.DayProfit),Signed(r.Profit),Percent(r.Rate),r.Days.HasValue?r.Days+" 天":"—"};
            for(int k=1;k<values.Length;k++){
                string color=k==6||k==7?ColorOf(r.Profit):k==3?ColorOf(r.Move):k==5?ColorOf(r.DayProfit):k==2&&r.Tick==null?"ECD092":"D4E8E3";
                var cell=new TextBlock{Text=values[k],FontFamily=new FontFamily("Bahnschrift, Microsoft YaHei UI"),TextAlignment=TextAlignment.Right,FontSize=values[k].Length>10?12:13,VerticalAlignment=VerticalAlignment.Center,
                    Foreground=ColorKit.B(color),TextTrimming=TextTrimming.CharacterEllipsis,Margin=new Thickness(0,0,4,0)};
                FrameworkElement content=cell;
                if(k==3&&r.Move.HasValue){
                    var pair=new StackPanel{VerticalAlignment=VerticalAlignment.Center};
                    pair.Children.Add(cell);
                    pair.Children.Add(new TextBlock{Text=Change(r.Move),FontFamily=cell.FontFamily,TextAlignment=TextAlignment.Right,Foreground=cell.Foreground,FontSize=11,Opacity=.88,Margin=cell.Margin});
                    content=pair;
                }
                Grid.SetColumn(content,k);grid.Children.Add(content);
            }
            var row=new Button{Content=grid,Height=41,Padding=new Thickness(0),HorizontalContentAlignment=HorizontalAlignment.Stretch,
                Background=index++%2==0?Glass.Wash(14):Brushes.Transparent,ToolTip=p.Name+"   今日涨跌 "+Change(r.Move)+"  "+Percent(r.MoveRate)+"    今日盈亏 "+Signed(r.DayProfit)};
            row.Click+=(s,e)=>ShowRow(r,total);
            list.Children.Add(row);
        }
        ResizeRows();Foot(now);
    }
    void ShowRow(Row r,decimal total){
        var p=r.Item;
        var s=new StringBuilder();
        s.AppendLine("本轮建仓    "+(p.Since().HasValue?p.Since().Value.ToString("yyyy-MM-dd")+"    持有 "+r.Days+" 天":"暂无建仓记录"));
        s.AppendLine("持有数量    "+p.Shares.ToString("N0",fmt)+" 股 / 份    占持仓市值 "+Percent(total>0?(decimal?)(r.Value/total):null));
        s.AppendLine("当前估值    "+Money(r.Value)+" 元    单价 "+Price(r.Price));
        s.AppendLine("报价时间    "+(r.Tick==null?"持仓文件快照":r.Tick.At.ToString("yyyy-MM-dd HH:mm:ss")+" 北京时间"));
        if(r.Tick!=null&&r.Tick.Previous>0)s.AppendLine("报价日昨收    "+Price(r.Tick.Previous)+"    今日涨跌 "+Change(r.Move)+"  "+Percent(r.MoveRate));
        s.AppendLine("今日持仓盈亏估算    "+Signed(r.DayProfit)+(r.DayProfit.HasValue?" 元":"（缺当日报价或成交依据）"));
        if(r.DayProfit.HasValue&&p.OpeningShares.HasValue&&p.SessionDate==r.Tick.At.ToString("yyyyMMdd",fmt)&&p.TradeCash!=0&&!p.ExportDayProfit.HasValue)
            s.AppendLine("昨日持有 "+p.OpeningShares+" 股 / 份    当日买卖净额 "+Signed(p.TradeCash)+" 元");
        s.AppendLine("\n券商摊薄成本估算    "+Price((p.Value-p.Float)/p.Shares)+" 元 / 股或份");
        s.AppendLine("券商浮动盈亏估算    "+Signed(r.Value-p.Value+p.Float)+" 元");
        if(p.Flow.HasValue){
            s.AppendLine("本轮含分红盈亏        "+Signed(r.Value+p.Flow)+" 元");
            s.AppendLine("本轮买入总支出        "+Money(p.Invested.Value)+" 元");
        }
        if(p.Provisional)s.AppendLine("当日加仓费用为暂估，待正式交割核准。");
        s.Append("\n持仓基于 "+book.AsOf+" 的"+book.Kind+"，新成交需要更新来源文件。");
        Info(p.Name+"   "+p.Code,s.ToString());
    }
}
}
