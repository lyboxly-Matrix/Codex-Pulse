using System;
using System.Globalization;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Media.Animation;
using System.Windows.Markup;
using System.Windows.Threading;
using System.Windows.Input;
using System.IO;
using System.Diagnostics;
using System.Threading.Tasks;

namespace Pulse {
internal sealed class WeatherPage : Grid {
    Grid ui;
    readonly DispatcherTimer timer=new DispatcherTimer{Interval=TimeSpan.FromMinutes(1)};
    readonly Dictionary<string,Geometry> icons=new Dictionary<string,Geometry>();
    readonly ThermalLine linePlot=new ThermalLine();
    MatchWindow game;
    WeatherRecord ratedRecord;
    MatchWindow[] recommendations,drawn;
    int ratedStart,drawnFirst,drawnDay,drawnSlot;
    readonly Action<double>[] resizeRows=new Action<double>[Forecast.Days];
    bool following=true;
    WeatherRecord record=WeatherService.Restore();
    Forecast data {get{return record.data;}}
    int day,first,chosen=-1,searchId;
    bool loading,offline;
    DateTime next=DateTime.MinValue;
    string lastImage="",status="";
    static readonly string[] pictures={"Taihu","Bridge","Canal","Buns","Theatre"};
    static readonly string[] titles={"太湖烟波","鼋头渚春樱","清名桥夜色","无锡小笼馒头","无锡大剧院"};
    static readonly string photoPrefs=Path.Combine(WeatherService.Folder,"gallery.txt");
    readonly DispatcherTimer carousel=new DispatcherTimer(DispatcherPriority.Background){Interval=TimeSpan.FromMinutes(1)};
    int photo;
    bool stopped;
    WeatherBanner banner;
    bool showArt;
    bool InWuxi {get{return record.city.name.StartsWith("无锡")||record.city.name.Equals("Wuxi",StringComparison.OrdinalIgnoreCase);}}
    T Get<T>(string name) where T:FrameworkElement {return (T)ui.FindName(name);}
    Button Btn(string n){return Get<Button>(n);}
    TextBlock Txt(string n){return Get<TextBlock>(n);}
    void Hook(string n,Action a){Btn(n).Click+=(s,e)=>a();}
    static Stream Resource(string n){return Assembly.GetExecutingAssembly().GetManifestResourceStream(n);}
    static TextBlock Text(string label,double size,string color="E2FFF6",bool bold=false){
        return new TextBlock{Text=label,FontSize=size,Foreground=ColorKit.B(color),VerticalAlignment=VerticalAlignment.Center,HorizontalAlignment=HorizontalAlignment.Center,FontWeight=bold?FontWeights.SemiBold:FontWeights.Normal,TextTrimming=TextTrimming.CharacterEllipsis};
    }
    FrameworkElement Icon(string key,double size,string color="B3FFE1"){
        var path=new System.Windows.Shapes.Path{Data=icons[key],Stroke=ColorKit.B(color),StrokeThickness=size>=30?1.45:1.8,StrokeStartLineCap=PenLineCap.Round,StrokeEndLineCap=PenLineCap.Round,StrokeLineJoin=PenLineJoin.Round,Width=24,Height=24};
        return new Viewbox{Width=size,Height=size,Child=path,VerticalAlignment=VerticalAlignment.Center,HorizontalAlignment=HorizontalAlignment.Center};
    }
    FrameworkElement Sky(int? code,bool night,double size){
        return Icon(WeatherService.Icon(code,night),size,code<=1?"FFE18B":WeatherService.IsDrizzle(code)?"83EDE1":code>=51?"93D7FF":"D2FFF5");
    }
    // Render short Chinese headings as scalable font outlines even when desktop text smoothing is off.
    static void Heading(Image target,string value,int size,string color){
        string stamp=value+"|"+color+"|"+size;
        if((string)target.Tag==stamp)return;
        var font=new Typeface(new FontFamily("Microsoft YaHei UI"),FontStyles.Normal,FontWeights.Normal,FontStretches.Normal);
        var zh=CultureInfo.GetCultureInfo("zh-CN");
        var letters=new GeometryGroup{FillRule=FillRule.Nonzero};
        double x=0;
        foreach(char ch in value){
            var glyph=new FormattedText(ch.ToString(),zh,FlowDirection.LeftToRight,font,size,Brushes.White,1.0);
            letters.Children.Add(glyph.BuildGeometry(new Point(x,0)));
            x+=glyph.WidthIncludingTrailingWhitespace+1.1;
        }
        var ink=ColorKit.B(color);
        var edge=new Pen(ink,.36){LineJoin=PenLineJoin.Round};
        var art=new DrawingImage(new GeometryDrawing(ink,edge,letters));
        art.Freeze();target.Source=art;target.Tag=stamp;
        System.Windows.Automation.AutomationProperties.SetName(target,value);
    }
    StackPanel Badge(string key,string label,int size=13,string color="D1F4E9"){
        var s=new StackPanel{Orientation=Orientation.Horizontal,VerticalAlignment=VerticalAlignment.Center};
        s.Children.Add(Icon(key,size+4,color));
        FrameworkElement t;
        if(size==20&&label.Length<=8&&label.All(c=>c>='\u4e00'&&c<='\u9fff')){
            var city=new Image{Stretch=Stretch.None,Height=27};Heading(city,label,size,color);t=city;
        }else t=Text(label,size,color,size>=14);
        t.Margin=new Thickness(6,0,0,0);s.Children.Add(t);return s;
    }
    static string Num(double? n,string unit){return n.HasValue?Math.Round(n.Value,MidpointRounding.AwayFromZero).ToString("0",CultureInfo.InvariantCulture)+unit:"—";}
    static void Link(string url){try{Process.Start(new ProcessStartInfo(url){UseShellExecute=true});}catch{MessageBox.Show(url,"数据来源");}}
    public WeatherPage(){
        using(var f=new StreamReader(Resource("WeatherIcons.txt"))){
            while(!f.EndOfStream){var a=f.ReadLine().Split('|');if(a.Length!=2)continue;var g=Geometry.Parse(a[1]);g.Freeze();icons[a[0]]=g;}
        }
        PreviewKeyDown+=(s,e)=>{if(e.Key==Key.Escape&&Get<Grid>("Overlay").IsVisible){Dismiss();e.Handled=true;}};
        try{
            if(File.Exists(photoPrefs)){
                string[] saved=File.ReadAllText(photoPrefs).Split('|');
                photo=Math.Max(0,Array.IndexOf(pictures,saved[0]));stopped=saved.Length>1&&saved[1]=="paused";
            }
        }catch{}
        carousel.Tick+=(s,e)=>{if(IsVisible&&InWuxi&&!stopped&&!Get<Grid>("Overlay").IsVisible)MovePhoto(1,false);};
        if(data!=null){offline=true;status="本地缓存";ResetDay();}
        Restyle();
        timer.Tick+=(s,e)=>Tick();
        IsVisibleChanged+=(s,e)=>{GalleryState();if(IsVisible){ResetDay();Tick();timer.Start();}else{timer.Stop();Dismiss();}};
    }
    public void Restyle(){
        lastImage="";drawn=null;
        if(ui!=null)Get<Grid>("Waves").Children.Remove(linePlot);
        Children.Clear();
        ui=GoldSkin.Load("Weather.xaml");Children.Add(ui);
        GoldSkin.Trim(ui,"KickPanel","Rule");
        ui.Background=Brushes.Transparent;Glass.Soften(ui,"KickPanel",MaterialSkin.Active?.9:.57);
        banner=MaterialSkin.Active?new WeatherBanner():null;
        showArt=banner!=null;
        if(banner!=null){
            Get<Grid>("Artwork").Children.Add(banner);
            // Let the forecast rows use spare height in a portrait window.
            ui.SizeChanged+=(s,e)=>{
                if(e.WidthChanged)((Grid)s).RowDefinitions[0].MaxHeight=WeatherBanner.MaxHeightFor(e.NewSize.Width);
            };
            var gallery=Get<Border>("Gallery");
            gallery.Margin=new Thickness(0,0,8,7);
            gallery.Background=ColorKit.B("ED051B19");
            Btn("Reload").Margin=new Thickness(0,7,8,0);Btn("Reload").Padding=new Thickness(6,4,6,4);
            Btn("Reload").Background=ColorKit.B("EB051B19");
            Txt("PhotoTitle").ToolTip="切换材质插画与无锡背景";
            // Give the text enough contrast while keeping the right half of the gallery clear.
            var ink=ColorKit.Raw("F2F9F1").Color;
            var wash=new LinearGradientBrush{StartPoint=new Point(0,0),EndPoint=new Point(1,0)};
            ink.A=242;wash.GradientStops.Add(new GradientStop(ink,0));
            ink.A=210;wash.GradientStops.Add(new GradientStop(ink,.42));
            ink.A=0;wash.GradientStops.Add(new GradientStop(ink,.74));
            Get<Border>("PhotoWash").Background=wash;
            Get<Border>("PhotoBase").Opacity=.04;
        }
        Btn("City").IsEnabled=Btn("Reload").IsEnabled=!loading;
        Get<Grid>("Waves").Children.Add(linePlot);
        Get<StackPanel>("KickTitle").Children.Add(Badge("ball-football","踢球 · 90 分钟",12));
        Hook("City",Cities);Hook("Reload",()=>Load(record.city));Hook("Search",Search);
        Hook("Rule",Compare);Hook("Heart",ShowHeart);Hook("Dismiss",Dismiss);
        LayoutHeart(ActualWidth);
        Hook("SourceLink",()=>Link("https://open-meteo.com/"));
        Get<StackPanel>("HoursTitle").Children.Add(Badge("clock","12 小时预报",14));
        Hook("DayLabel",()=>{ResetDay();Render();});
        Hook("PrevHours",()=>Shift(-12));Hook("NextHours",()=>Shift(12));
        Get<TextBox>("Query").KeyDown+=(s,e)=>{if(e.Key==Key.Enter){Search();e.Handled=true;}};
        Hook("PhotoPrev",()=>MovePhoto(-1,true));Hook("PhotoNext",()=>MovePhoto(1,true));
        Hook("PhotoPause",()=>{stopped=!stopped;SavePhoto();GalleryState();});
        Header();Render();
        linePlot.InvalidateVisual();
    }
    void GalleryState(){
        Get<Border>("Gallery").Visibility=InWuxi?Visibility.Visible:Visibility.Collapsed;
        Btn("PhotoPause").Visibility=showArt?Visibility.Collapsed:Visibility.Visible;
        Btn("PhotoPause").Content=stopped?"\uE768":"\uE769";
        Btn("PhotoPause").ToolTip=stopped?"继续轮播":"暂停轮播，每分钟自动切换";
        carousel.Stop();
        if(InWuxi&&!stopped&&!showArt&&IsVisible)carousel.Start();
    }
    void SavePhoto(){
        try{
            Directory.CreateDirectory(WeatherService.Folder);
            File.WriteAllText(photoPrefs,pictures[photo]+"|"+(stopped?"paused":"auto"));
        }catch{Btn("PhotoNext").ToolTip="仅本次生效，无法保存背景偏好";}
    }
    void MovePhoto(int delta,bool manual){
        int next=photo+delta;
        if(showArt){showArt=false;photo=delta>0?0:pictures.Length-1;}
        else if(banner!=null&&manual&&(next<0||next>=pictures.Length))showArt=true;
        else photo=(next+pictures.Length)%pictures.Length;
        DisplayPhoto();
        if(manual){if(!showArt)SavePhoto();GalleryState();}
    }
    void DisplayPhoto(){
        if(banner!=null){
            if(!InWuxi)showArt=true;
            banner.Visibility=showArt?Visibility.Visible:Visibility.Collapsed;
            if(showArt){
                Txt("PhotoTitle").Text=Themes.Title(MaterialSkin.Current);
                return;
            }
        }
        string name=(InWuxi?pictures[photo]:record.city.name.StartsWith("上海")?"Skyline":"Taihu")+".jpg";
        Txt("PhotoTitle").Text=titles[photo];
        if(lastImage==name)return;
        var bg=Get<Image>("Backdrop");var layer=Get<Image>("FadeLayer");
        var old=bg.Source;
        using(var s=Resource(name)){
            BitmapImage b=new BitmapImage();b.BeginInit();b.CacheOption=BitmapCacheOption.OnLoad;b.StreamSource=s;b.DecodePixelWidth=1440;b.EndInit();b.Freeze();
            bg.Source=GoldSkin.WeatherPhoto(b);
        }
        lastImage=name;
        if(old==null||!IsVisible||!SystemParameters.ClientAreaAnimation)return;
        layer.Source=old;
        var fade=new DoubleAnimation(.87,0,TimeSpan.FromMilliseconds(480)){FillBehavior=FillBehavior.HoldEnd};
        fade.Completed+=(s,e)=>{if(layer.Source==old){layer.Source=null;layer.BeginAnimation(OpacityProperty,null);}};
        layer.BeginAnimation(OpacityProperty,fade);
    }
    void Tick(){
        if(!IsVisible)return;
        var utc=DateTime.UtcNow;
        timer.Interval=TimeSpan.FromMilliseconds(60000-utc.Second*1000-utc.Millisecond);
        if(data!=null)Render();
        if((utc>=next||data!=null&&!offline&&!Fresh())&&!loading&&!Get<Grid>("Overlay").IsVisible)Load(record.city);
    }
    void ResetDay(){
        day=0;chosen=-1;following=true;
    }
    bool Fresh(){
        if(data==null||offline)return false;
        var now=data.LocalNow();
        foreach(var source in record.sources){
            if(source==null)continue;
            var stamp=source.Stamp();
            if(now.Date!=stamp.Date||(now-stamp).TotalMinutes< -10||(now-stamp).TotalMinutes>=120)return false;
        }
        return true;
    }
    MatchWindow[] Recommendations(bool valid,DateTime now){
        // The same forecast only needs re-ranking when a kickoff expires.
        int start=valid?(int)Math.Ceiling((now-data.Stamp().Date).TotalHours):-1;
        if(record!=ratedRecord||start!=ratedStart){
            int days=data.daily.time.Length;
            recommendations=valid?Enumerable.Range(0,days).Select(i=>MatchWindow.Best(record,i,now)).ToArray():new MatchWindow[days];
            ratedRecord=record;ratedStart=start;
        }
        return recommendations;
    }
    async void Load(Place city){
        if(loading)return;
        loading=true;Btn("Reload").IsEnabled=Btn("City").IsEnabled=false;
        Txt("Status").Text="正在更新"+city.name+"天气…";
        try{
            var fresh=await WeatherService.Read(city);var d=fresh.data;
            bool reset=city!=record.city||data==null||data.Stamp().Date!=d.Stamp().Date;
            bool saved=await Task.Run(()=>WeatherService.Save(fresh));
            record=fresh;
            offline=false;next=DateTime.UtcNow.AddMinutes(15);
            if(reset)ResetDay();
            status=saved?"":"未能保存缓存";
        }catch(Exception ex){
            bool same=city==record.city;
            if(same)offline=true;
            status=city.name+(ex is InvalidDataException?"暂无有效预报":"更新失败")+(same?(data==null?"，请点击刷新":"，显示缓存"):"，仍显示"+record.city.name);
            next=DateTime.UtcNow.AddMinutes(3);
        }finally{loading=false;Btn("Reload").IsEnabled=Btn("City").IsEnabled=true;}
        Header();Render();
    }
    void Header(){
        string city=record.city.name;
        DisplayPhoto();GalleryState();
        var label=Badge("map-pin",city,20,"F2FFF8");label.MaxWidth=270;label.Children.Add(Icon("chevron-down",17,"B3FFE1"));
        Btn("City").Content=label;Btn("City").ToolTip=record.city.Label()+" · 切换城市";
        Btn("Reload").Content=Badge("refresh",data==null?"刷新":data.Stamp().ToString("HH:mm")+" 更新",12);
        var daysTitle=Get<StackPanel>("DaysTitle");
        daysTitle.Children.Clear();
        daysTitle.Children.Add(Badge("calendar",data!=null&&data.daily.time.Length<Forecast.Days?"五天缓存":"未来七天",14));
        if(data==null)return;
        var d=data.current;var t=data.Stamp();
        Txt("Date").Text=t.ToString("M月d日 ddd",CultureInfo.GetCultureInfo("zh-CN"));
        Txt("Degrees").Text=Num(d.temperature_2m,"°C");
        Get<ContentControl>("Symbol").Content=Sky(d.weather_code,d.is_day==0,48);
        Heading(Get<Image>("Condition"),WeatherService.Condition(d.weather_code),22,"EDFFF9");
        Txt("HiLo").Text="最高 "+Num(data.daily.temperature_2m_max[0],"°")+"    最低 "+Num(data.daily.temperature_2m_min[0],"°");
        var line=Get<StackPanel>("Readings");line.Children.Clear();
        line.Children.Add(Text("体感 "+Num(d.apparent_temperature,"°")+"     │    ",14,"E2FFF6"));
        line.Children.Add(Badge("droplet","湿度 "+Num(d.relative_humidity_2m,"%")+"     │    ",14,"D1F4E9"));
        line.Children.Add(Badge("wind",WeatherService.Wind(d),14,"D1F4E9"));
    }
    void Shift(int delta){
        if(data==null)return;
        first=Math.Max(0,Math.Min(data.LastStart(),first+delta));day=first/24;chosen=-1;
        following=first==data.WindowStart(data.LocalNow());Render();
    }
    void SelectDay(int i){
        var now=data.LocalNow();
        if(data.Stamp().Date.AddDays(i)==now.Date){ResetDay();Render();return;}
        day=i;chosen=-1;
        var best=Recommendations(Fresh(),now)[i];following=false;
        first=i*24+(best==null?10:Math.Max(0,Math.Min(12,best.Start%24-4)));Render();
    }
    string DayName(int i){
        return Fresh()&&i==0?"今天":Fresh()&&i==1?"明天":data.Stamp().AddDays(i).ToString(Fresh()?"ddd":"M/d",CultureInfo.GetCultureInfo("zh-CN"));
    }
    void Render(){
        if(!loading)Txt("Status").Text=status;
        Get<Grid>("Waves").Visibility=data!=null?Visibility.Visible:Visibility.Collapsed;
        foreach(var key in new[]{"DayLabel","NextHours","PrevHours"})Btn(key).IsEnabled=data!=null;
        if(data==null){Heading(Get<Image>("Rating"),"待确认",20,"AAC5C4");Txt("KickTime").Text=loading?"正在读取预报":"等待有效预报";UpdateHeart(false);return;}
        bool ok=Fresh();var now=data.LocalNow();
        if(chosen>=0&&data.Stamp().Date.AddHours(chosen)<now)chosen=-1;
        if(following){
            first=data.WindowStart(now);
            if(chosen<0)day=first/24;
        }
        Btn("Rule").Content=record.Count()+" 家对照";
        if(!loading)Txt("Status").Text=(status==""?"":status+"  ·  ")+(ok?record.Model()+"  ·  当地 "+now.ToString("HH:mm")+"  ·  降水为随后一小时  ·  点日期看推荐，点整点查开球":"预报已过期或离线，暂停踢球建议");
        Txt("Status").Foreground=ColorKit.B(ok?"9CC0B8":"FFCA7F");
        Btn("PrevHours").IsEnabled=first>0;Btn("NextHours").IsEnabled=first<data.LastStart();
        Btn("DayLabel").Content=DayName(first/24)+" "+(first%24).ToString("00")+":00 – "+(first/24!=(first+11)/24?"次日 ":"")+((first+11)%24).ToString("00")+":00";
        var best=Recommendations(ok,now);
        if(drawn==best&&drawnFirst==first&&drawnDay==day&&drawnSlot==chosen)return;
        game=chosen>=0&&ok?MatchWindow.Compare(record,chosen):best[day];
        string title=DayName(day)+"  ";
        if(game!=null){
            title+=chosen<0&&game.Rank>=2?(game.Rank==3?"缺少完整预报":"无推荐场次"):(chosen<0?"优选 ":"开球 ")+game.Range;
            title+="   "+game.Reason+"  ·  "+game.Agreement;
        }else title+=ok?"可选时段已结束":"暂无可靠的开球建议";
        Txt("KickTime").Text=title;
        Heading(Get<Image>("Rating"),game==null?"待确认":game.Grade,20,game==null?"AAC5C4":game.Color);
        Txt("Reason").Text=game==null?(ok?"点选明天查看预报":"请刷新天气后再查看"):game.Rank==3?"请稍后刷新":(chosen<0&&game.Rank==2&&game.Reason!="雷暴风险"?game.Range.Substring(0,5)+"  ":"")+game.Detail;
        Txt("Reason").ToolTip=Txt("Reason").Text;
        UpdateHeart(ok);
        DrawHours(ok,now);DrawDays(best);
        drawn=best;drawnFirst=first;drawnDay=day;drawnSlot=chosen;
    }
    Border Track(int index,Grid row,double start,double end,string color){
        var g=new Grid{Height=5,VerticalAlignment=VerticalAlignment.Center};
        g.Children.Add(new Border{Background=ColorKit.B("234440"),CornerRadius=new CornerRadius(3)});
        var bar=new Border{HorizontalAlignment=HorizontalAlignment.Left,Background=ColorKit.Blend("36C7BB",color,0),CornerRadius=new CornerRadius(3)};
        if(end>start)g.Children.Add(bar);
        // Keep the buttons and their event handlers intact while resizing.
        resizeRows[index]=pageWidth=>{
            row.Width=Math.Max(615,pageWidth-42);
            g.Width=Math.Max(128,row.Width-490);
            bar.Width=(end-start)*g.Width;bar.Margin=new Thickness(start*g.Width,0,0,0);
        };
        resizeRows[index](ActualWidth);
        return new Border{Child=g,VerticalAlignment=VerticalAlignment.Center};
    }
    static TextBlock Cell(string label,double height,string color="E1FAF4",double size=12,bool bold=false){
        var t=Text(label,size,color,bold);t.Height=height;t.TextAlignment=TextAlignment.Center;return t;
    }
    void DrawHours(bool fresh,DateTime now){
        var target=Get<UniformGrid>("Hours");target.Children.Clear();var h=data.hourly;
        var labels=Get<StackPanel>("HourLabels");labels.Children.Clear();
        labels.Children.Add(Cell("时间",20,"A0BFB7"));labels.Children.Add(Cell("",23));
        labels.Children.Add(Cell("天气",16,"A0BFB7"));labels.Children.Add(Cell("",18));labels.Children.Add(Cell("气温",18,"A0BFB7"));
        labels.Children.Add(Cell("体感",17,"A0BFB7"));labels.Children.Add(Cell("风力",18,"A0BFB7"));
        labels.Children.Add(Cell("降水",17,"88CBE3"));labels.Children.Add(Cell("毫米",17,"88CBE3"));
        linePlot.Set(h.temperature_2m.Skip(first).Take(12).ToArray());
        DateTime date=data.Stamp().Date;
        for(int k=0;k<12;k++){
            int i=first+k;
            string time=h.time[i].Substring(11);
            double? chance=h.Chance(i),mm=h.Rain(i);
            string prob=Num(chance,"%");
            string rain=mm.HasValue?mm.Value.ToString("0.##",CultureInfo.InvariantCulture):"—";
            string cond=WeatherService.Condition(h.weather_code[i]);
            bool eligible=fresh&&date.AddHours(i)>=now&&i%24<=21;
            string wind=WeatherService.Wind(h.wind_speed_10m[i],h.wind_direction_10m[i],true);
            bool active=i==chosen;
            var stack=new StackPanel{VerticalAlignment=VerticalAlignment.Center};
            stack.Children.Add(Cell(time,20,i%24==0||active?"85FFB8":"C9E1DA",12,true));
            var mid=new Grid{Height=23};mid.Children.Add(Sky(h.weather_code[i],h.is_day[i]==0,22));stack.Children.Add(mid);
            int? code=h.weather_code[i];
            string ink=WeatherService.IsDrizzle(code)?"83EDE1":code>=95?"FFD080":code>=51?"93D7FF":"B4CCC6";
            stack.Children.Add(Cell(cond,16,ink,cond.Length>3?11:12));
            stack.Children.Add(Cell("",18));stack.Children.Add(Cell(Num(h.temperature_2m[i],"°"),18,"F0FFFC",13,true));
            stack.Children.Add(Cell(Num(h.apparent_temperature[i],"°"),17,"B0CCC3"));
            stack.Children.Add(Cell(wind,18,h.wind_speed_10m[i]>=6?"FFD080":"D2EFE4",11));
            bool likely=chance>=60;
            stack.Children.Add(Cell(prob,17,likely?"8BDAFF":"9CCADB",12,likely||!GoldSkin.Enabled));
            stack.Children.Add(Cell(rain,17,mm>0?"C5EDFF":"748F91",11));
            var button=new Button{Content=stack,Padding=new Thickness(0),Cursor=eligible?Cursors.Hand:Cursors.Arrow,Background=ColorKit.B(active?"2434FFAA":"00000000")};
            System.Windows.Automation.AutomationProperties.SetAutomationId(button,"Hour"+k);
            System.Windows.Automation.AutomationProperties.SetName(button,time+" "+cond+"，随后一小时降水 "+prob+"，"+rain+" 毫米");
            if(eligible)button.Click+=(s,e)=>{chosen=chosen==i?-1:i;day=i/24;Render();};
            target.Children.Add(button);
        }
    }
    void DrawDays(MatchWindow[] best){
        var target=Get<UniformGrid>("Days");target.Children.Clear();var d=data.daily;
        double lo=d.temperature_2m_min.Min().Value-1,hi=d.temperature_2m_max.Max().Value+1;
        for(int k=0;k<best.Length;k++){
            int i=k;var m=best[i];
            var grid=new Grid();
            foreach(int w in new[]{65,35,71,45,0,45,86,118})grid.ColumnDefinitions.Add(new ColumnDefinition{Width=w==0?new GridLength(1,GridUnitType.Star):new GridLength(w)});
            double a=d.temperature_2m_min[i].Value,b=d.temperature_2m_max[i].Value;
            var items=new FrameworkElement[]{Text(DayName(i),13,"F0FFF9",day==i),Sky(d.weather_code[i],false,19),Text(WeatherService.Condition(d.weather_code[i]),13),
              Text(Num(a,"°"),13),Track(i,grid,(a-lo)/(hi-lo),(b-lo)/(hi-lo),"B1FF86"),Text(Num(b,"°"),13),
              Text(Num(d.precipitation_probability_max[i],"%"),13,"A4EBE4"),Text(m==null?"—":m.Rank>=2?m.Grade:m.Grade+" "+m.Range.Substring(0,5),12,m==null?"809990":m.Color,true)};
            for(int j=0;j<items.Length;j++){Grid.SetColumn(items[j],j);grid.Children.Add(items[j]);}
            var btn=new Button{Content=grid,Padding=new Thickness(0),Background=ColorKit.B(day==i?"1235F9AD":"00000000"),ToolTip=d.time[i]+"  "+(m==null?"":m.Reason+"  "+m.Detail)};
            System.Windows.Automation.AutomationProperties.SetAutomationId(btn,"Day"+i);btn.Click+=(s,e)=>SelectDay(i);target.Children.Add(btn);
        }
    }
    void Dismiss(){searchId++;Get<Grid>("Overlay").Visibility=Visibility.Collapsed;}
    void Popup(string title,string info,bool find){
        Txt("PopupTitle").Text=title;Txt("Info").Text=info;Get<StackPanel>("Results").Children.Clear();
        Get<StackPanel>("HeartGuide").Visibility=Visibility.Collapsed;
        Get<DockPanel>("FindBar").Visibility=find?Visibility.Visible:Visibility.Collapsed;
        Get<Grid>("Overlay").Visibility=Visibility.Visible;Btn("Dismiss").Focus();
    }
    void LayoutHeart(double width){
        // Keep the football strip at its original height, including in the 690px split view.
        bool wide=width>=920;
        var button=Btn("Heart");
        Grid.SetRow(button,wide?0:2);Grid.SetColumn(button,wide?1:0);Grid.SetRowSpan(button,wide?2:1);
        button.Margin=wide?new Thickness(12,0,16,0):new Thickness(-3,0,0,0);
        button.Padding=wide?new Thickness(7,3,7,3):new Thickness(2,1,2,1);
        Get<Border>("HeartDivider").Visibility=wide?Visibility.Visible:Visibility.Collapsed;
        Get<StackPanel>("HeartLine").Orientation=wide?Orientation.Vertical:Orientation.Horizontal;
        Txt("HeartLabel").FontSize=wide?14:12;
        Txt("HeartSummary").Margin=wide?new Thickness(0,4,0,0):new Thickness(8,0,0,0);
        Txt("Reason").Margin=new Thickness(0,wide?6:0,0,0);
    }
    void ShowHeart(){
        Render();
        Popup("踢球 · 心血管提示","",false);
        Get<StackPanel>("HeartGuide").Visibility=Visibility.Visible;
        UpdateHeart(Fresh());
    }
    void UpdateHeart(bool fresh){
        var advice=HeartAdvice.For(record,game,fresh);
        var button=Btn("Heart");
        button.Foreground=ColorKit.B(advice.Color);
        Txt("HeartSummary").Text=advice.Summary;
        System.Windows.Automation.AutomationProperties.SetName(button,"心血管提示，"+advice.Summary);
        if(Get<StackPanel>("HeartGuide").Visibility!=Visibility.Visible)return;
        string slot=fresh&&game!=null?DayName(day)+"  "+game.Range+"  ·  ":"";
        Txt("Info").Text=slot+advice.Summary+"\n"+advice.Detail;
    }
    void Cities(){
        Popup("切换城市","常用城市",true);
        foreach(var city in new[]{WeatherService.Wuxi(),new Place{name="上海",country="中国",latitude=31.23,longitude=121.47}})AddCity(city);
        var q=Get<TextBox>("Query");q.Text="";q.Focus();
    }
    void AddCity(Place city){
        var b=new Button{Content=city.Label(),Margin=new Thickness(0,2,0,2),Padding=new Thickness(7)};
        b.Click+=(s,e)=>{Dismiss();Load(city);};Get<StackPanel>("Results").Children.Add(b);
    }
    async void Search(){
        string q=Get<TextBox>("Query").Text.Trim();if(q.Length==0)return;
        int token=++searchId;Txt("Info").Text="正在查找…";Get<StackPanel>("Results").Children.Clear();
        try{
            var results=await WeatherService.Find(q);
            if(token!=searchId)return;
            Txt("Info").Text=results.Length==0?"没有找到，请试试去掉“市”或输入拼音":"选择城市";
            foreach(var c in results)AddCity(c);
        }catch{if(token==searchId)Txt("Info").Text="城市服务暂不可用，请重试。";}
    }
    void Compare(){
        if(data==null){Rules();return;}
        var s=new System.Text.StringBuilder();
        s.AppendLine(record.city.name+"  ·  "+DayName(day)+(game==null?"":"  "+game.Range+"  踢球对照"));
        s.AppendLine(Fresh()?"逐时采用 "+record.Model()+"，降水为随后一小时。":"历史缓存，仅供查看。");
        for(int j=0;j<3;j++){
            var d=record.sources[j];
            s.Append("\n"+WeatherService.Labels[j]+"    ");
            if(d==null){s.AppendLine("未取得有效预报");continue;}
            s.AppendLine(WeatherService.Condition(d.daily.weather_code[day])+"  "+Num(d.daily.temperature_2m_min[day],"°")+" ~ "+Num(d.daily.temperature_2m_max[day],"°")+"  日降水概率 "+Num(d.daily.precipitation_probability_max[day],"%"));
            if(game==null)continue;
            int i=game.Start;
            var m=MatchWindow.Evaluate(d.hourly,i);
            s.AppendLine(m.Grade+"  ·  "+m.Reason+"  ·  "+WeatherService.Wind(d.hourly.wind_speed_10m[i],d.hourly.wind_direction_10m[i],false));
            if(m.Detail!="")s.AppendLine(m.Detail);
        }
        s.Append("\n三种模式均来自 Open-Meteo，分歧时从严判断。");
        Popup("预报对照",s.ToString(),false);
        var b=new Button{Content="查看踢球判断依据"};b.Click+=(a,e)=>Rules();Get<StackPanel>("Results").Children.Add(b);
    }
    void Rules(){
        Popup("露天踢球  ·  90 分钟",
        "推荐每天 06–21 时整点开球。逐时降水指随后一小时，90 分钟场次取覆盖全场的两小时最高值。\n\n"+
        "不建议   雷暴、雨雪结冰风险、雾、降水概率 ≥70%、小时降水 ≥1 mm、阵风 ≥14 m/s、风速 ≥10 m/s 或体感 ≤−5°、≥32°。\n"+
        "一般   有降水、概率 ≥35%、阵风 ≥9 m/s、风速 ≥6 m/s 或体感低于 5°、达到 27°。赛前 3 小时预计累计降水 ≥1 mm 也会提示湿滑。\n\n"+
        "至少两种完整预报才推荐。单一模式的明显风险仍会提示。\n\n"+
        "仅作选时参考。预报无法判断积水、草皮与照明，请核对现场和当地预警。听到雷声立即停踢并进入安全建筑。\n\n"+
        "天气  Open-Meteo    城市  GeoNames    图标  Tabler",false);
    }
    protected override void OnRenderSizeChanged(SizeChangedInfo info){
        base.OnRenderSizeChanged(info);
        if(info.WidthChanged&&(info.PreviousSize.Width>=920)!=(info.NewSize.Width>=920))LayoutHeart(info.NewSize.Width);
        if(info.WidthChanged)foreach(var resize in resizeRows)if(resize!=null)resize(info.NewSize.Width);
    }
}
internal sealed class ThermalLine:FrameworkElement {
    double?[] series=new double?[0];
    public void Set(double?[] values){series=values;InvalidateVisual();}
    protected override void OnRender(DrawingContext c){
        if(series.Length==0||series.Any(v=>!v.HasValue))return;
        double width=ActualWidth/series.Length,lo=series.Min().Value,hi=series.Max().Value;
        var points=series.Select((v,i)=>new Point((i+.5)*width,ActualHeight/2-(v.Value-(lo+hi)/2)*Math.Max(0,ActualHeight-7)/Math.Max(4,hi-lo))).ToArray();
        var line=new StreamGeometry();
        using(var p=line.Open()){
            p.BeginFigure(points[0],false,false);
            for(int i=1;i<points.Length;i++){
                var a=points[i-1];var b=points[i];
                p.BezierTo(new Point(a.X+width*.45,a.Y),new Point(b.X-width*.45,b.Y),b,true,true);
            }
        }
        c.DrawGeometry(null,ColorKit.Stroke("243DFCC9",6),line);
        c.DrawGeometry(null,new Pen(ColorKit.Blend("37DEDD","B5FF92",0),1.65),line);
        foreach(var q in points)c.DrawEllipse(ColorKit.B("CEFFEA"),ColorKit.Stroke("43DCA6",1),q,2.65,2.65);
    }
}
}
