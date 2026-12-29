using System;
using System.Globalization;
using System.Linq;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Automation.Peers;
using System.Windows.Input;
using System.Windows.Media;

namespace Pulse {
// Both charts sit directly on glass. Their palettes are independent of the
// classic theme recolouring pass, including when multiple themes are loaded.
internal static class PrismInk {
    static readonly FontFamily font=new FontFamily("Segoe UI Variable Display, Segoe UI, Microsoft YaHei UI");
    static readonly Typeface regular=new Typeface(font,FontStyles.Normal,FontWeights.Normal,FontStretches.Normal);
    static readonly Typeface strong=new Typeface(font,FontStyles.Normal,FontWeights.SemiBold,FontStretches.Normal);
    public static FormattedText Text(Visual visual,string value,double size,string tone,bool bold=false){
        return new FormattedText(value,CultureInfo.InvariantCulture,FlowDirection.LeftToRight,
            bold?strong:regular,size,ColorKit.Raw(tone),VisualTreeHelper.GetDpi(visual).PixelsPerDip);
    }
    public static LinearGradientBrush Wash(Point from,Point to,params string[] stops){
        var b=new LinearGradientBrush{MappingMode=BrushMappingMode.Absolute,StartPoint=from,EndPoint=to};
        for(int i=0;i<stops.Length;i++)b.GradientStops.Add(new GradientStop(ColorKit.Raw(stops[i]).Color,(double)i/(stops.Length-1)));
        b.Freeze();return b;
    }
    public static Pen Stroke(Brush b,double width){
        var pen=new Pen(b,width){StartLineCap=PenLineCap.Round,EndLineCap=PenLineCap.Round,LineJoin=PenLineJoin.Round};
        pen.Freeze();return pen;
    }
}

internal sealed class PrismCurve:FrameworkElement {
    static readonly Hit[] empty=new Hit[0];
    Hit[] rows=empty;
    int style,hover=-1,selection=-1;
    Point[] points;
    Rect bounds;
    DrawingGroup content;
    double scale;
    public int StyleIndex {
        get{return style;}
        set{
            if(style==value)return;
            style=value;content=null;InvalidateVisual();
        }
    }
    public PrismCurve(){
        Focusable=true;ClipToBounds=true;
        AutomationProperties.SetHelpText(this,"横轴按样本等距排列。左右方向键逐点查看，Home 和 End 跳至首尾。");
        MouseMove+=(s,e)=>Track(e.GetPosition(this).X);
        MouseLeave+=(s,e)=>{if(hover!=-1){hover=-1;InvalidateVisual();}};
        MouseLeftButtonDown+=(s,e)=>{
            if(rows.Length==0)return;
            Focus();Track(e.GetPosition(this).X);Select(hover);e.Handled=true;
        };
        GotKeyboardFocus+=(s,e)=>{if(rows.Length>0)Select(Selected<0?rows.Length-1:Selected);};
        LostKeyboardFocus+=(s,e)=>Select(-1);
        KeyDown+=(s,e)=>{
            if(rows.Length==0)return;
            int i=Selected;
            if(e.Key==Key.Home)i=0;
            else if(e.Key==Key.End)i=rows.Length-1;
            else if(e.Key==Key.Right)i=i<0?0:Math.Min(rows.Length-1,i+1);
            else if(e.Key==Key.Left)i=i<0?rows.Length-1:Math.Max(0,i-1);
            else if(e.Key==Key.Escape)i=-1;
            else return;
            hover=-1;Select(i);InvalidateVisual();e.Handled=true;
        };
        SetName();
    }
    protected override AutomationPeer OnCreateAutomationPeer(){return new FrameworkElementAutomationPeer(this);}
    int Selected {get{return hover>=0?hover:selection>=0?selection:style==0&&rows.Length>0?(int)Math.Round((rows.Length-1)*.68):-1;}}
    void SetName(){
        string name=rows.Length==0?"等待有效样本":(rows[0].Kind=="ok"?"握手耗时":"首个输出间隔")+"，共 "+rows.Length+" 次";
        if(selection>=0)name+="，第 "+(selection+1)+" 次，"+rows[selection].Stamp+"，"+View.Format(rows[selection].Duration);
        AutomationProperties.SetName(this,name);
    }
    void Select(int i){
        if(selection==i)return;
        selection=i;SetName();InvalidateVisual();
    }
    void Track(double x){
        if(rows.Length==0||bounds.Width<=0)return;
        int i=(int)Math.Round(Math.Max(0,Math.Min(1,(x-bounds.Left)/bounds.Width))*(rows.Length-1));
        if(i!=hover){hover=i;InvalidateVisual();}
    }
    public void Set(Hit[] hits){
        hits=hits??empty;
        if(rows.SequenceEqual(hits))return;
        Hit chosen=selection<0?null:rows[selection];
        rows=(Hit[])hits.Clone();
        selection=chosen==null?-1:Array.IndexOf(rows,chosen);
        hover=-1;
        if(IsMouseOver)Track(Mouse.GetPosition(this).X);
        Cursor=rows.Length==0?Cursors.Arrow:Cursors.Cross;
        SetName();content=null;InvalidateVisual();
    }
    // Use shape-preserving cubic interpolation: the tangent vanishes at
    // each extremum, and the curve never invents a higher peak or lower dip.
    static double Slope(Point[] p,int i){
        if(i==0)return p[1].Y-p[0].Y;
        if(i==p.Length-1)return p[i].Y-p[i-1].Y;
        double a=p[i].Y-p[i-1].Y,b=p[i+1].Y-p[i].Y;
        return a*b<=0?0:2*a*b/(a+b);
    }
    static StreamGeometry Path(Point[] p,double floor){
        var path=new StreamGeometry();
        using(var g=path.Open()){
            g.BeginFigure(p[0],true,false);
            for(int i=1;i<p.Length;i++){
                Point a=p[i-1],b=p[i];double third=(b.X-a.X)/3;
                g.BezierTo(new Point(a.X+third,a.Y+Slope(p,i-1)/3),
                    new Point(b.X-third,b.Y-Slope(p,i)/3),b,true,true);
            }
            g.LineTo(new Point(p[p.Length-1].X,floor),false,false);
            g.LineTo(new Point(p[0].X,floor),false,false);
        }
        path.Freeze();return path;
    }
    static double Tick(double high,int steps){
        double raw=Math.Max(1,high*1.06/steps),power=Math.Pow(10,Math.Floor(Math.Log10(raw)));
        return power*new[]{1,1.25,1.5,2,2.5,3,4,5,6,8,10}.First(k=>k*power>=raw);
    }
    static string Axis(double ms,bool seconds){
        if(ms==0)return "0";
        return (seconds?ms/1000:ms).ToString("0.##",CultureInfo.InvariantCulture)+(seconds?" s":" ms");
    }
    void DrawCurve(DrawingContext dc){
        double left=bounds.Left,right=bounds.Right,bottom=bounds.Bottom;
        var a=new Point(left,0);var b=new Point(right,0);
        Brush line=style==1?PrismInk.Wash(a,b,"8958FF","C773FF","FFA5DE"):
            style==2?PrismInk.Wash(a,b,"A176FF","795CFF","56A0FF"):
            PrismInk.Wash(a,b,"FFC2EE","FFB6F2","EBDBFF","CBDFFF","BCEFFF");
        if(points.Length==1){
            dc.DrawEllipse(line,PrismInk.Stroke(Brushes.White,1.6),points[0],4,4);return;
        }
        var path=Path(points,bottom);
        var fill=PrismInk.Wash(new Point(0,bounds.Top),new Point(0,bottom),
            style==1?"9CD570FF":style==2?"86735DFF":"899BBFFF",style==1?"44A854FF":"486A88FE","025072E9");
        dc.DrawGeometry(fill,null,path);
        if(style==0)dc.DrawGeometry(PrismInk.Wash(new Point(left,bounds.Top),new Point(left+bounds.Width*.15,bottom),
            "69FC98F5","00EE84FC"),null,path);
        dc.PushOpacity(.09);dc.DrawGeometry(null,PrismInk.Stroke(line,8),path);dc.Pop();
        dc.PushOpacity(.20);dc.DrawGeometry(null,PrismInk.Stroke(line,4),path);dc.Pop();
        dc.DrawGeometry(null,PrismInk.Stroke(line,style==0?1.85:2.55),path);
    }
    void Build(DrawingContext dc,double w,double h){
        bool compact=h<144||w<380;
        double fontSize=compact?10.5:style==0&&w>=540?12:11.5;
        int steps=h<128?2:h<182?3:4;
        string tone=style==0?"EDEEF3FF":"CFCCD1F4";
        var grid=new Pen(ColorKit.Raw(style==0?"35F3F7FF":"266F7FB6"),1){
            DashStyle=new DashStyle(new[]{4.0,4.0},0)};
        grid.Freeze();
        if(rows.Length==0){
            var emptyLabel=PrismInk.Text(this,"等待有效样本",12,tone);
            dc.DrawLine(grid,new Point(6,h*.22),new Point(w-6,h*.22));
            dc.DrawLine(grid,new Point(6,h*.78),new Point(w-6,h*.78));
            dc.DrawText(emptyLabel,new Point((w-emptyLabel.Width)/2,(h-emptyLabel.Height)/2));
            return;
        }
        double peak=rows.Max(row=>row.Duration);
        double tick=Tick(peak,steps);
        bool seconds=peak>=1000;
        var labels=Enumerable.Range(0,steps+1).Select(j=>PrismInk.Text(this,Axis(j*tick,seconds),fontSize,tone)).ToArray();
        double left=Math.Ceiling(labels.Max(t=>t.Width))+(compact?8:12);
        double top=compact?8:11,right=w-8,bottom=h-(compact?21:26);
        bounds=new Rect(new Point(left,top),new Point(right,bottom));
        for(int j=0;j<=steps;j++){
            double y=bottom-j*bounds.Height/steps;
            var label=labels[j];
            dc.DrawText(label,new Point(0,y-label.Height*.5));
            dc.DrawLine(j==0?PrismInk.Stroke(ColorKit.Raw("41D7DFFF"),.85):grid,new Point(left,y),new Point(right,y));
        }
        points=new Point[rows.Length];
        for(int i=0;i<rows.Length;i++){
            double x=left+(rows.Length==1?.5:(double)i/(rows.Length-1))*bounds.Width;
            points[i]=new Point(x,bottom-bounds.Height*rows[i].Duration/(steps*tick));
        }
        DrawCurve(dc);
        bool sameDate=rows[0].Time.ToLocalTime().Date==rows[rows.Length-1].Time.ToLocalTime().Date;
        int count=Math.Min(rows.Length,Math.Min(7,1+(int)(bounds.Width/(sameDate?78:100))));
        // Every label belongs to the real sample directly above it. When
        // several samples share the same second, print that label only once.
        string lastText=null;double end=0;
        for(int i=0;i<count;i++){
            int id=count==1?0:(int)Math.Round((double)i*(rows.Length-1)/(count-1));
            string value=sameDate?rows[id].Stamp:rows[id].Time.ToLocalTime().ToString("MM/dd HH:mm");
            var t=PrismInk.Text(this,value,fontSize,tone);
            double x=Math.Min(w-t.Width-1,Math.Max(1,points[id].X-t.Width/2));
            if(value==lastText||x<end)continue;
            dc.DrawText(t,new Point(x,bottom+(compact?4:7)));
            end=x+t.Width+9;lastText=value;
        }
    }
    void DrawSelection(DrawingContext dc,int i){
        Point p=points[i];
        dc.DrawLine(PrismInk.Stroke(ColorKit.Raw("BCFCFCFF"),1),p,new Point(p.X,bounds.Bottom));
        bool slim=bounds.Height<130;
        string stamp=rows[i].Stamp,reading=View.Format(rows[i].Duration);
        var time=PrismInk.Text(this,slim?stamp+"   "+reading:stamp,11,"F0EBF1FF");
        var value=PrismInk.Text(this,reading,13.5,"FFFFFF",true);
        double width=(slim?time.Width:Math.Max(time.Width,value.Width))+22;
        double height=slim?26:time.Height+value.Height+13;
        double x=Math.Min(ActualWidth-width-1,Math.Max(bounds.Left-4,p.X-width*.5));
        bool above=p.Y-height-13>=1;
        double y=above?p.Y-height-13:p.Y+13;
        var box=new Rect(x,y,width,height);
        var fill=PrismInk.Wash(box.TopLeft,box.BottomRight,style==0?"EC5860A4":"FA35395F",style==0?"E631466F":"FA1C2144");
        dc.DrawRoundedRectangle(fill,PrismInk.Stroke(ColorKit.Raw("58FFFFFF"),1),box,9,9);
        dc.DrawText(time,new Point(x+(width-time.Width)/2,y+(slim?(height-time.Height)/2:5)));
        if(!slim)dc.DrawText(value,new Point(x+(width-value.Width)/2,y+5+time.Height));
        dc.DrawEllipse(ColorKit.Raw("28EAF5FF"),null,p,10,10);
        dc.DrawEllipse(ColorKit.Raw(style==0?"8594F3":"9868FB"),PrismInk.Stroke(Brushes.White,2.3),p,5.25,5.25);
    }
    protected override void OnRenderSizeChanged(SizeChangedInfo change){
        base.OnRenderSizeChanged(change);content=null;
    }
    protected override void OnRender(DrawingContext dc){
        double w=ActualWidth,h=ActualHeight;
        if(w<130||h<86)return;
        dc.DrawRectangle(Brushes.Transparent,null,new Rect(0,0,w,h));
        double dpi=VisualTreeHelper.GetDpi(this).PixelsPerDip;
        if(content==null||dpi!=scale){
            scale=dpi;content=new DrawingGroup();
            using(var body=content.Open())Build(body,w,h);
            content.Freeze();
        }
        dc.DrawDrawing(content);
        int id=Selected;
        if(id>=0)DrawSelection(dc,id);
    }
}

internal sealed class PrismRing:FrameworkElement {
    readonly int[] counts={0,0,0,0};
    static readonly string[][] colors={
        new[]{"CCB6FF","938FFF","6694FF","85D9FF","CFFAFF"},
        new[]{"FFF5BC","FFBD70"},new[]{"FFB1DA","FF718C"},new[]{"88F7FCFF","668FAAD9"}};
    public void Set(int good,int warn,int failed,int unknown){
        if(good==counts[0]&&warn==counts[1]&&failed==counts[2]&&unknown==counts[3])return;
        counts[0]=good;counts[1]=warn;counts[2]=failed;counts[3]=unknown;
        var name=String.Format("正常 {0} · 注意 {1} · 异常 {2} · 未确认 {3}",good,warn,failed,unknown);
        AutomationProperties.SetName(this,name);ToolTip=name;InvalidateVisual();
    }
    static Point Polar(Point c,double r,double angle){
        return new Point(c.X+r*Math.Sin(angle),c.Y-r*Math.Cos(angle));
    }
    static void Arc(DrawingContext dc,Point c,double r,double start,double sweep,Pen pen){
        if(sweep>=2*Math.PI-.0001){dc.DrawEllipse(null,pen,c,r,r);return;}
        if(sweep<=0)return;
        var path=new StreamGeometry();
        using(var g=path.Open()){
            g.BeginFigure(Polar(c,r,start),false,false);
            g.ArcTo(Polar(c,r,start+sweep),new Size(r,r),0,sweep>Math.PI,SweepDirection.Clockwise,true,true);
        }
        path.Freeze();dc.DrawGeometry(null,pen,path);
    }
    protected override void OnRender(DrawingContext dc){
        double d=Math.Min(ActualWidth,ActualHeight);
        if(d<48)return;
        var c=new Point(ActualWidth/2,ActualHeight/2);
        double stroke=d*.087,r=d*.476-stroke*.5;
        int total=counts.Sum(),parts=counts.Count(n=>n>0);
        var from=new Point(c.X-r,c.Y-r*.5);var to=new Point(c.X+r,c.Y+r*.45);
        dc.DrawEllipse(Brushes.Transparent,PrismInk.Stroke(ColorKit.Raw("25CAD8FF"),stroke+1.5),c,r,r);
        double start=0;
        for(int i=0;i<4;i++){
            if(counts[i]<=0)continue;
            double length=2*Math.PI*counts[i]/total;
            double gap=parts<2?0:Math.Min((stroke+2.5)/r,length*.91);
            var brush=PrismInk.Wash(from,to,colors[i]);
            Arc(dc,c,r,start+gap*.5,length-gap,PrismInk.Stroke(brush,stroke));
            Arc(dc,c,r+stroke*.4,start+gap*.5,length-gap,PrismInk.Stroke(ColorKit.Raw("37FFFFFF"),.8));
            start+=length;
        }
        bool waiting=total==counts[3];
        string label=waiting?"待测":Math.Round(100.0*counts[0]/total,MidpointRounding.AwayFromZero)+"%";
        var metric=PrismInk.Text(this,label,d*(waiting?.17:label.Length==4?.192:.22),"FFFFFF");
        dc.DrawText(metric,new Point(c.X-metric.Width/2,c.Y-metric.Height/2-(waiting?0:d*.070)));
        if(!waiting){
            var status=PrismInk.Text(this,"正常占比",Math.Min(14,d*.103),"F2E8F3FF");
            dc.DrawText(status,new Point(c.X-status.Width/2,c.Y+d*.114-status.Height/2));
        }
    }
}
}
