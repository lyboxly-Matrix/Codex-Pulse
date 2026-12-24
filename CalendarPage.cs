using System;
using System.Globalization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Media;
using System.Windows.Input;
using System.Windows.Threading;
using System.Windows.Automation;

namespace Pulse {
internal sealed class CalendarPage:Grid {
    DateTime selected,today;
    readonly DispatcherTimer timer=new DispatcherTimer{Interval=TimeSpan.FromMinutes(1)};
    readonly UniformGrid cells=new UniformGrid{Rows=6,Columns=7};
    readonly TextBox jump=new TextBox();
    readonly TextBlock number,lunar,caption,relative,monthText,week;
    readonly Button prev,next,prevYear,nextYear;
    static readonly CultureInfo zh=CultureInfo.GetCultureInfo("zh-CN");
    static readonly CultureInfo inv=CultureInfo.InvariantCulture;
    public DateTime Selected {get{return selected;}}
    static TextBlock Text(string text,double size,Brush ink,bool bold=false){
        return new TextBlock{Text=text,Foreground=ink,FontSize=size,FontWeight=bold?FontWeights.SemiBold:FontWeights.Normal,
            VerticalAlignment=VerticalAlignment.Center,HorizontalAlignment=HorizontalAlignment.Center,TextTrimming=TextTrimming.CharacterEllipsis};
    }
    static Button ActionButton(string name,string title,Action click){
        var b=new Button{Content=name,FontSize=13,Height=31,MinWidth=31,Margin=new Thickness(2,0,2,0),Padding=new Thickness(6,0,6,0),
            Foreground=Glass.Text,Background=Glass.Wash(20),ToolTip=title};
        AutomationProperties.SetName(b,title);
        b.Click+=(s,e)=>click();return b;
    }
    public CalendarPage(DateTime date){
        Margin=new Thickness(18,10,18,14);
        foreach(int size in new[]{52,97,36,0})RowDefinitions.Add(new RowDefinition{Height=size==0?new GridLength(1,GridUnitType.Star):new GridLength(size)});
        var nav=new DockPanel();Children.Add(nav);
        var actions=new StackPanel{Orientation=Orientation.Horizontal,VerticalAlignment=VerticalAlignment.Center};
        DockPanel.SetDock(actions,Dock.Right);nav.Children.Add(actions);
        jump.Width=101;jump.Height=30;jump.VerticalContentAlignment=VerticalAlignment.Center;jump.HorizontalContentAlignment=HorizontalAlignment.Center;
        jump.Background=Glass.Wash(18);jump.Foreground=Glass.Text;jump.CaretBrush=Glass.Accent;
        jump.BorderBrush=Glass.Wash(75);jump.MaxLength=10;jump.FontSize=13;jump.ToolTip="输入年月或日期，如 2026-03 或 2026-03-15，回车跳转";
        AutomationProperties.SetName(jump,"跳转日期");jump.GotKeyboardFocus+=(s,e)=>jump.SelectAll();
        jump.KeyDown+=(s,e)=>{if(e.Key==Key.Enter){Jump();e.Handled=true;}else if(e.Key==Key.Escape){Select(selected);e.Handled=true;}};
        actions.Children.Add(jump);actions.Children.Add(ActionButton("前往","跳转到输入的日期",Jump));
        actions.Children.Add(ActionButton("今天","回到今天",()=>Select(DateTime.Today)));
        actions.Children.Add(prevYear=ActionButton("«","上一年",()=>Select(selected.AddYears(-1))));
        actions.Children.Add(prev=ActionButton("‹","上个月",()=>Select(selected.AddMonths(-1))));
        actions.Children.Add(next=ActionButton("›","下个月",()=>Select(selected.AddMonths(1))));
        actions.Children.Add(nextYear=ActionButton("»","下一年",()=>Select(selected.AddYears(1))));
        monthText=Text("",21,Glass.Text,true);monthText.HorizontalAlignment=HorizontalAlignment.Left;nav.Children.Add(monthText);
        var banner=new Border{Margin=new Thickness(0,4,0,6),Padding=new Thickness(19,0,19,0),CornerRadius=new CornerRadius(14),
            Background=Glass.Wash(22),BorderBrush=Glass.Wash(64),BorderThickness=new Thickness(1)};
        Grid.SetRow(banner,1);Children.Add(banner);
        var info=new DockPanel();banner.Child=info;
        number=Text("",46,Glass.Accent,true);number.Margin=new Thickness(0,0,19,0);info.Children.Add(number);
        var side=new StackPanel{VerticalAlignment=VerticalAlignment.Center};DockPanel.SetDock(side,Dock.Right);info.Children.Add(side);
        side.Children.Add(relative=Text("",15,Glass.Accent,true));side.Children.Add(week=Text("",12,Glass.Muted));
        week.Margin=new Thickness(0,4,0,0);
        var details=new StackPanel{VerticalAlignment=VerticalAlignment.Center};info.Children.Add(details);
        details.Children.Add(lunar=Text("",17,Glass.Text,true));lunar.HorizontalAlignment=HorizontalAlignment.Left;
        details.Children.Add(caption=Text("",13,Glass.Muted));caption.HorizontalAlignment=HorizontalAlignment.Left;caption.Margin=new Thickness(0,6,0,0);
        var weekdays=new UniformGrid{Rows=1,Columns=7};Grid.SetRow(weekdays,2);Children.Add(weekdays);
        for(int i=0;i<7;i++)weekdays.Children.Add(Text("周"+"一二三四五六日"[i],13,i>=5?Glass.Accent:Glass.Muted));
        Grid.SetRow(cells,3);Children.Add(cells);
        timer.Tick+=(s,e)=>CheckDate();
        IsVisibleChanged+=(s,e)=>{if(IsVisible){CheckDate();timer.Start();}else timer.Stop();};
        Select(date);
    }
    void CheckDate(){
        if(DateTime.Today!=today)Select(selected==today?DateTime.Today:selected);
    }
    void Jump(){
        DateTime date;
        if(DateTime.TryParseExact(jump.Text.Trim(),new[]{"yyyy-M-d","yyyy/M/d","yyyyMMdd","yyyy-M","yyyy/M"},inv,DateTimeStyles.None,out date)
            &&date>=Almanac.Min&&date<=Almanac.Max){Select(date);return;}
        jump.BorderBrush=ColorKit.B("FF9076");caption.Text="请输入有效日期，范围为 1901-01-01 至 2100-12-31";
        jump.Focus();jump.SelectAll();
    }
    void Select(DateTime date){
        selected=date<Almanac.Min?Almanac.Min:date>Almanac.Max?Almanac.Max:date.Date;
        today=DateTime.Today;
        jump.Text=selected.ToString("yyyy-MM-dd",inv);jump.BorderBrush=Glass.Wash(75);
        var first=new DateTime(selected.Year,selected.Month,1);
        prevYear.IsEnabled=selected.Year>1901;nextYear.IsEnabled=selected.Year<2100;
        prev.IsEnabled=first>Almanac.Min;next.IsEnabled=first.AddMonths(1)<=Almanac.Max;
        monthText.Text=first.ToString("yyyy 年 M 月",inv);
        var a=new Almanac(selected);int delta=(selected-today).Days;
        number.Text=selected.ToString("dd",inv);
        lunar.Text="农历  "+a.YearName+"  "+a.MonthName+a.DayName;
        caption.Text=selected.ToString("dddd",zh)+"    "+(a.Festival!=""?a.Festival:selected.ToString("yyyy 年 M 月 d 日",inv));
        relative.Text=delta==0?"今天":Math.Abs(delta)+(delta>0?" 天后":" 天前");
        week.Text="全年第 "+selected.DayOfYear+" 天";
        var start=first.AddDays(-((int)first.DayOfWeek+6)%7);
        cells.Children.Clear();
        for(int i=0;i<42;i++)cells.Children.Add(Cell(start.AddDays(i),i%7>=5));
    }
    FrameworkElement Cell(DateTime date,bool weekend){
        if(date<Almanac.Min||date>Almanac.Max)return new Border();
        bool active=date==selected,current=date==today,other=date.Month!=selected.Month;
        var a=new Almanac(date);
        var ink=active?Glass.Base:other?Glass.Muted:weekend||current?Glass.Accent:Glass.Text;
        var sub=active?Glass.Base:!other&&a.Festival!=""?Glass.Accent:Glass.Muted;
        var stack=new StackPanel{VerticalAlignment=VerticalAlignment.Center};
        stack.Children.Add(Text(date.Day.ToString(),18,ink,true));
        stack.Children.Add(Text(a.Label,12,sub));
        var inside=new Grid{Width=66,Height=46};inside.Children.Add(stack);
        if(current)inside.Children.Add(new Border{Background=ink,Width=5,Height=5,CornerRadius=new CornerRadius(3),
            HorizontalAlignment=HorizontalAlignment.Right,VerticalAlignment=VerticalAlignment.Top,Margin=new Thickness(0,6,5,0)});
        string full=date.ToString("yyyy年M月d日 dddd",zh)+"  "+a.YearName+a.MonthName+a.DayName+"  "+a.Festival;
        var button=new Button{Content=inside,Margin=new Thickness(3),Padding=new Thickness(0),ToolTip=full,
            BorderBrush=current?Glass.Accent:Brushes.Transparent,BorderThickness=new Thickness(current?1.5:1),
            Background=active?Glass.Accent:Glass.Wash((byte)(other?4:weekend?20:11)),Opacity=other?.68:1};
        AutomationProperties.SetName(button,full);AutomationProperties.SetAutomationId(button,date.ToString("yyyy-MM-dd",inv));
        button.Click+=(s,e)=>Select(date);return button;
    }
}
}
