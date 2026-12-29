using System;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Collections.Generic;
using System.Linq;

namespace Pulse {
internal static class ColorKit {
    static Dictionary<string,SolidColorBrush> cache=new Dictionary<string,SolidColorBrush>();
    public static SolidColorBrush B(string s){
        return Raw(GoldSkin.Map(s));
    }
    public static SolidColorBrush Raw(string s){
        SolidColorBrush b;
        if(!cache.TryGetValue(s,out b)){b=new SolidColorBrush((Color)ColorConverter.ConvertFromString("#"+s));b.Freeze();cache[s]=b;}return b;
    }
    public static bool Matrix=true;
    static readonly string[] neon={"8FA99A","75F6A2","FFCA62","FF7066","72CCFF"};
    static readonly string[] blue={"8FABC2","55EAC6","FFBC66","FF786F","72C9FF"};
    public static string[] Ink{get{return Matrix?neon:blue;}}
    public static Pen Stroke(string color,double size){var p=new Pen(B(color),size);p.Freeze();return p;}
    public static LinearGradientBrush Blend(string a,string b,double angle){
        var g=new LinearGradientBrush(B(a).Color,B(b).Color,angle);g.Freeze();return g;
    }
    public static RadialGradientBrush Aura(string rgb,byte alpha){
        var col=B(rgb).Color;col.A=alpha;var fade=col;fade.A=0;
        var g=new RadialGradientBrush(col,fade);g.Freeze();return g;
    }
}
// A static dial is redrawn on grade changes only. The five arcs match the five grades.
internal sealed class LevelMeter:FrameworkElement {
    static readonly Geometry[] arcs=new Geometry[5];
    static readonly Point[] ends=new Point[5];
    int score=-1;
    string accent;
    static Point OnRing(double angle){
        double r=angle*Math.PI/180;
        return new Point(24+21*Math.Cos(r),24+21*Math.Sin(r));
    }
    static LevelMeter(){
        for(int i=0;i<5;i++){
            double angle=125+60*i;
            var geo=new StreamGeometry();
            using(var p=geo.Open()){
                p.BeginFigure(OnRing(angle),false,false);
                ends[i]=OnRing(angle+50);
                p.ArcTo(ends[i],new Size(21,21),0,false,SweepDirection.Clockwise,true,false);
            }
            geo.Freeze();arcs[i]=geo;
        }
    }
    public void Set(int n,string rgb){
        if(n==score&&accent==rgb)return;
        score=n;accent=rgb;InvalidateVisual();
    }
    protected override void OnRender(DrawingContext dc){
        if(score<0)return;
        if(score>0)dc.DrawEllipse(ColorKit.Aura(accent,34),null,new Point(24,24),32,32);
        if(GoldSkin.Enabled)GoldSkin.DrawDial(dc,new Point(24,24),18.6,score==0);
        else dc.DrawEllipse(ColorKit.B("B609211D"),ColorKit.Stroke("245DDDB9",1),new Point(24,24),17,17);
        var dim=new Pen(ColorKit.B("28473F"),2.7){StartLineCap=PenLineCap.Round,EndLineCap=PenLineCap.Round};
        var bright=new Pen(GoldSkin.Enabled&&score>=4?GoldSkin.Metal:ColorKit.B(accent),2.7){StartLineCap=PenLineCap.Round,EndLineCap=PenLineCap.Round};
        for(int i=0;i<5;i++)dc.DrawGeometry(null,i<score?bright:dim,arcs[i]);
        if(score>0){
            var point=ends[score-1];
            dc.DrawEllipse(ColorKit.Aura(accent,190),null,point,6,6);
            dc.DrawEllipse(ColorKit.B("F1FFF8"),null,point,1.55,1.55);
        }
    }
}
// Bitmap strips are generated once at 2x. No per-frame text shaping or bitmap allocation.
internal abstract class SignalVisual:FrameworkElement {
    public int[] States=new int[8];
    public double Phase;
    public int Selected=-1;
    public bool Compact,Moving=true;
    public abstract void Paint();
}
internal sealed class Trace:SignalVisual {
    readonly DrawingVisual visual=new DrawingVisual();
    static readonly Lazy<System.Windows.Media.Imaging.BitmapSource[]> strips=new Lazy<System.Windows.Media.Imaging.BitmapSource[]>(MakeRain);
    static readonly Geometry[] symbols=Symbols();
    readonly Pen[] rims=new Pen[ColorKit.Ink.Length],icons=new Pen[ColorKit.Ink.Length],outer=new Pen[ColorKit.Ink.Length];
    readonly Brush[] glows=new Brush[ColorKit.Ink.Length],glass=new Brush[ColorKit.Ink.Length],halos=new Brush[ColorKit.Ink.Length];
    readonly Brush glint=ColorKit.Aura("44FFAC",144);
    readonly Brush band=ColorKit.Blend("342EF2DC","2556FF92",0);
    readonly Pen unknown=Broken("77799D99"),warning=Broken("9EFCC76D"),broken=Broken("B5FF847A");
    static Pen Broken(string rgb){
        var p=new Pen(ColorKit.B(rgb),1.45){DashStyle=new DashStyle(new double[]{1.1,3.2},0),DashCap=PenLineCap.Round};
        p.Freeze();return p;
    }
    readonly Pen warningMark=ColorKit.Stroke("041512",1.8);
    readonly Pen pinOutline=ColorKit.Stroke("051815",1.3);
    readonly Brush mist=ColorKit.Aura("00DABB",62),mist2=ColorKit.Aura("7CF757",44);
    readonly Brush pearl=ColorKit.B("EBFFE6");
    readonly Pen[] silk=new Pen[17];
    readonly Pen[] veils=new Pen[3];
    static readonly Geometry gleam=Geometry.Parse("M-15,-6 C-12,-18 7,-21 14,-9 C4,-14 -9,-5 -15,-6 Z");
    readonly Brush shine=ColorKit.Blend("4EE8FFF5","07AAFFCF",85);
    static System.Windows.Media.Imaging.BitmapSource[] MakeRain(){
        var tiles=new System.Windows.Media.Imaging.BitmapSource[24];
        var face=new Typeface(new FontFamily("MS Gothic, Consolas"),FontStyles.Normal,FontWeights.Normal,FontStretches.Normal);
        const string alphabet="01Z3Λ45789#=:+<>アカワナサリチヌツモヨハラネホシミナキマメレヰツフユケロタトエセヌコムヱイオアイヲソノ";
        Random rnd=new Random(1359);
        for(int k=0;k<tiles.Length;k++){
            var dv=new DrawingVisual();
            using(var c=dv.RenderOpen()){
                c.PushTransform(new ScaleTransform(2,2));
                for(int j=0;j<16;j++){
                    double alpha=.07+.75*Math.Pow(j/15.0,1.55);
                    Brush ink=j==15?ColorKit.B("CDFFD4"):j==14?ColorKit.B("64FF88"):ColorKit.B("23E754");
                    c.PushOpacity(j==15?1:alpha);
                    var ft=new FormattedText(alphabet[rnd.Next(alphabet.Length)].ToString(),System.Globalization.CultureInfo.InvariantCulture,FlowDirection.LeftToRight,face,11,ink,2);
                    c.DrawText(ft,new Point((14-ft.Width)/2,j*13));
                    c.Pop();
                }
                c.Pop();
            }
            var tile=new System.Windows.Media.Imaging.RenderTargetBitmap(28,416,96,96,PixelFormats.Pbgra32);
            tile.Render(dv);tile.Freeze();tiles[k]=tile;
        }
        return tiles;
    }
    static Geometry[] Symbols(){
        string[] paths={
            "M-8,-7 L-2,0 -8,7 M1,7 L8,7",
            "M-9,-3 Q0,-12 9,-3 M-6,1 Q0,-5 6,1 M-3,5 Q0,2 3,5 M0,8 L0,8.3",
            "M-8,0 A8,8 0 1 0 8,0 A8,8 0 1 0 -8,0 M-8,0 L8,0 M0,-8 C-5,-4 -5,4 0,8 C5,4 5,-4 0,-8",
            "M-8,-4 L7,-4 3,-8 M7,-4 L3,0 M8,4 L-7,4 -3,0 M-7,4 L-3,8",
            "M-4,-8 L-8,-8 -8,8 -4,8 M4,-8 L8,-8 8,8 4,8 M-4,0 L4,0 M0,-4 L4,0 0,4",
            "M-7,-1 L7,-1 7,8 -7,8 Z M-4,-1 V-4 A4,4 0 0 1 4,-4 V-1 M0,2 L0,5",
            "M-2,-1 L-4,1 A4,4 0 0 1 -10,-4 L-7,-7 A4,4 0 0 1 -1,-6 M2,1 L4,-1 A4,4 0 0 1 10,4 L7,7 A4,4 0 0 1 1,6 M-4,-4 L4,4",
            "M-10,1 L-6,1 -3,-7 1,8 5,-3 7,1 10,1"
        };
        var result=paths.Select(p=>Geometry.Parse(p)).ToArray();
        foreach(var s in result)s.Freeze();return result;
    }
    public Trace(){
        AddVisualChild(visual);ClipToBounds=true;IsHitTestVisible=false;
        for(int i=0;i<rims.Length;i++){
            string col=ColorKit.Ink[i];
            outer[i]=ColorKit.Stroke("60"+col,1);
            icons[i]=new Pen(ColorKit.B(i==1?"CBFFE8":col),1.65){StartLineCap=PenLineCap.Round,EndLineCap=PenLineCap.Round,LineJoin=PenLineJoin.Round};icons[i].Freeze();
            var edge=new LinearGradientBrush{StartPoint=new Point(.23,0),EndPoint=new Point(.77,1)};
            edge.GradientStops.Add(new GradientStop(ColorKit.B("EB"+col).Color,0));
            edge.GradientStops.Add(new GradientStop(ColorKit.B("42"+col).Color,.47));
            edge.GradientStops.Add(new GradientStop(ColorKit.B("C2"+col).Color,1));
            rims[i]=new Pen(edge,1.2);rims[i].Freeze();
            glows[i]=ColorKit.Aura(col,i==0?(byte)18:(byte)135);
            halos[i]=ColorKit.Aura(col,195);
            var g=new RadialGradientBrush{Center=new Point(.48,.39),GradientOrigin=new Point(.27,.07),RadiusX=.66,RadiusY=.69};
            g.GradientStops.Add(new GradientStop(ColorKit.B(i==1?"286852":i==4?"234D6B":i==3?"733A35":i==2?"695832":"23342F").Color,0));
            g.GradientStops.Add(new GradientStop(ColorKit.B("031613").Color,.72));
            g.GradientStops.Add(new GradientStop(ColorKit.B(i==1?"1B594E":i==4?"193E56":i==3?"6C302C":i==2?"605027":"1F352F").Color,1));
            g.Freeze();glass[i]=g;
        }
        for(int k=0;k<silk.Length;k++){
            var g=new LinearGradientBrush{StartPoint=new Point(0,0),EndPoint=new Point(1,0)};
            g.GradientStops.Add(new GradientStop(ColorKit.B("2ACDEA").Color,0));
            g.GradientStops.Add(new GradientStop(ColorKit.B("32F1BD").Color,.18));
            g.GradientStops.Add(new GradientStop(ColorKit.B("C4FF75").Color,.42));
            g.GradientStops.Add(new GradientStop(ColorKit.B("31FDB3").Color,.71));
            g.GradientStops.Add(new GradientStop(ColorKit.B("3FE6E3").Color,1));
            if(k==0||k==8||k==16){
                var wash=g.Clone();wash.Opacity=k==8?(GoldSkin.Enabled?.24:.17):.08;
                veils[k/8]=new Pen(wash,k==8?8:5);veils[k/8].Freeze();
            }
            g.Opacity=k==8?.98:(k%3==0?.48:.23);
            silk[k]=new Pen(g,k==8?1.45:.85);silk[k].Freeze();
        }
    }
    protected override int VisualChildrenCount{get{return 1;}}
    protected override Visual GetVisualChild(int i){return visual;}
    protected override void OnRenderSizeChanged(SizeChangedInfo i){base.OnRenderSizeChanged(i);Paint();}
    void Rain(DrawingContext c,double w,double h){
        double pitch=Compact?10:Math.Max(13,w/114);
        for(int i=0;i*pitch<w;i++){
            double strength=(i*37+29)%107/107.0;
            double speed=17+(i*17+9)%31;
            double x=i*pitch+((i*73)%5)-2;
            double drop=(Phase*speed+((i*199+9)*47%463))%(h+228)-10;
            double len=Compact?152:184+((i*13)%5)*8;
            double opacity=.14+strength*.56;
            if(i%7==0)opacity*=.45;
            if(drop>0&&drop-len<h){
                c.PushOpacity(opacity);
                c.DrawImage(strips.Value[(i*7+1)%strips.Value.Length],new Rect(x,drop-len,Compact?10:14,len));
                if(strength>.6)c.DrawEllipse(glint,null,new Point(x+6,drop-6),8,8);
                c.Pop();
            }
        }
    }
    // The smooth envelopes are fixed at the centres of the measurement nodes.
    double Lift(double p,double f,double a){
        var q=p*Math.PI;
        return a*Math.Sin(q)*(.60*Math.Sin(p*2.03+Phase*.88+f*2.1)+.66*f*Math.Cos(q*.85-Phase*.72)+.32*Math.Sin(q*1.56-Phase*.81+f*1.8));
    }
    readonly double[] profile=new double[40],lower=new double[40];
    // The two sides of a failed stage can still have independent valid observations.
    // Build separate subpaths for the valid spans, keeping neutral and failed links visible.
    readonly bool[] live=new bool[9];
    void Span(StreamGeometryContext path,int first,int end,double x0,double dx,bool fill){
        double x=x0+(first-1)*dx;
        path.BeginFigure(new Point(x,profile[first]),fill,fill);
        for(int j=first+1;j<=end;j++){
            double prev=profile[j-1],next=profile[j];
            path.BezierTo(new Point(x+dx/3,prev+(next-profile[j-2])/6),
                          new Point(x+dx*2/3,next-(profile[j+1]-prev)/6),
                          new Point(x+dx,next),true,true);
            x+=dx;
        }
        if(!fill)return;
        path.LineTo(new Point(x,lower[end]),false,false);
        for(int j=end-1;j>=first;j--){
            double prev=lower[j+1],next=lower[j];
            path.BezierTo(new Point(x-dx/3,prev+(next-lower[j+2])/6),
                          new Point(x-dx*2/3,next-(lower[j-1]-prev)/6),
                          new Point(x-dx,next),false,true);
            x-=dx;
        }
    }
    void Current(DrawingContext c,double w,double y,double step){
        double a=Moving?23:18;
        live[0]=States[0]==1;live[8]=States[7]==1;
        for(int i=0;i<7;i++){
            live[i+1]=States[i]==1&&States[i+1]==1;
            if(live[i+1])continue;
            double x=15+step*(i+.5);
            int state=Math.Max(States[i]==4?0:States[i],States[i+1]==4?0:States[i+1]);
            c.DrawLine(state==3?broken:state==2?warning:unknown,new Point(x+20,y),new Point(x+step-20,y));
        }
        if(!Array.Exists(live,x=>x))return;
        for(int k=0;k<silk.Length;k++){
            if(k%2!=0&&k%3!=0)continue;
            var geometry=new StreamGeometry();
            double f=(k-8)/8.0;
            for(int j=0;j<profile.Length;j++)profile[j]=y+Lift((j-5)*.25,f,a);
            if(k==2)Array.Copy(profile,lower,profile.Length);
            bool fill=k==12;
            using(var path=geometry.Open()){
                for(int i=0;i<live.Length;i++){
                    if(!live[i])continue;
                    int start=1+i*4;
                    while(i+1<live.Length&&live[i+1])i++;
                    Span(path,start,5+i*4,15-step*.5,step/4,fill);
                }
            }
            geometry.Freeze();
            if(k%8==0)c.DrawGeometry(null,veils[k/8],geometry);
            c.DrawGeometry(fill?band:null,silk[k],geometry);
        }
        for(int i=0;i<7;i++){
            if(!live[i+1])continue;
            double p=i+((Phase*(Moving?.51:.28)+i*.327)%1);
            var core=new Point(15+(p+.5)*step,y+Lift(p,0,a));
            c.DrawEllipse(glint,null,core,14,10);
            c.DrawEllipse(pearl,null,core,1.65,1.65);
        }
    }
    public override void Paint(){
        double w=ActualWidth,h=ActualHeight;if(w<5||h<4)return;
        using(var c=visual.RenderOpen()){
            if(!Compact&&w<390)return;
            if(!GoldSkin.Enabled&&!MaterialSkin.Active&&!StudioSkin.Active)Rain(c,w,h);
            if(Compact){
                c.DrawEllipse(mist,null,new Point(w/2,h/2),w*.64,h*.55);
                for(int j=-3;j<=3;j++){
                    var g=new StreamGeometry();
                    double d=15*Math.Sin(Phase+j*.24);
                    using(var o=g.Open()){
                        o.BeginFigure(new Point(0,h*.5),false,false);
                        o.BezierTo(new Point(w*.36,h*.5+d*2),new Point(w*.63,h*.5-d*2),new Point(w,h*.5),true,false);
                    }
                    if(j==0)c.DrawGeometry(null,veils[1],g);
                    c.DrawGeometry(null,silk[8+2*j],g);
                }
                return;
            }
            double y=h-41,step=(w-30)/8;
            if(GoldSkin.Enabled)c.PushOpacity(.48);
            c.DrawEllipse(mist,null,new Point(w*.23,y-8),w*.48,75);
            c.DrawEllipse(mist2,null,new Point(w*.47,y-10),w*.29,68);
            c.DrawEllipse(mist,null,new Point(w*.85,y-4),w*.37,67);
            if(GoldSkin.Enabled)c.Pop();
            Current(c,w,y,step);
            for(int i=0;i<8;i++){
                double x=15+step*(i+.5);
                int state=States[i];bool active=i==Selected;
                c.PushTransform(new TranslateTransform(x,y));
                c.DrawEllipse(glows[state],null,new Point(),active?43:34,active?43:34);
                if(active){
                    c.DrawEllipse(null,outer[state],new Point(),26,26);
                    double theta=Phase*.91;
                    var pos=new Point(26*Math.Cos(theta),26*Math.Sin(theta));
                    c.DrawEllipse(halos[state],null,pos,9,9);
                    c.DrawEllipse(pearl,null,pos,1.85,1.85);
                }
                if(GoldSkin.Enabled){
                    GoldSkin.DrawDial(c,new Point(),active?23:21,state==0);
                    if(state>=2)c.DrawEllipse(null,icons[state],new Point(),17,17);
                }else{
                    c.DrawEllipse(glass[state],rims[state],new Point(),active?22:20,active?22:20);
                    c.DrawGeometry(shine,null,gleam);
                }
                c.DrawGeometry(null,icons[state],symbols[i]);
                if(state==2||state==3){
                    var center=new Point(15,-15);
                    c.DrawEllipse(ColorKit.B(ColorKit.Ink[state]),pinOutline,center,6.8,6.8);
                    c.DrawLine(warningMark,new Point(15,-18.8),new Point(15,-14.4));
                    c.DrawEllipse(ColorKit.B("041512"),null,new Point(15,-12.4),1,1);
                }
                c.Pop();
            }
        }
    }
}
internal sealed class Spark:FrameworkElement{
    public double[] Values=new double[0];
    public int CursorIndex=-1;
    public double Median;
    readonly Brush fill=ColorKit.Blend("7E35F0C0","0304C294",90);
    readonly Brush spot=ColorKit.Aura("55FFBC",170);
    readonly Pen edge=ColorKit.Stroke("2042FFAC",4);
    readonly Pen neon=new Pen(ColorKit.Blend("4BDCEE","64FFAB",0),1.6);
    readonly Pen medianLine=MakeLine();
    static Pen MakeLine(){
        var p=new Pen(ColorKit.B("986CD5D0"),1){DashStyle=new DashStyle(new double[]{3,3},0)};
        p.Freeze();return p;
    }
    public int Nearest(double x){
        if(Values.Length==0||ActualWidth<7)return -1;
        return (int)Math.Round(Math.Max(0,Math.Min(1,(x-3)/(ActualWidth-6)))*(Values.Length-1));
    }
    protected override void OnRender(DrawingContext c){
        double w=ActualWidth,h=ActualHeight;
        if(w<7||h<8)return;
        for(int j=0;j<3;j++){double y=4+(h-7)*j/2;c.DrawLine(ColorKit.Stroke(ColorKit.Matrix?"1C4138":"213643",1),new Point(0,y),new Point(w,y));}
        if(Values.Length==0)return;
        double max=Math.Max(100,Values.Max()*1.1),dx=(w-6)/Math.Max(1,Values.Length-1);
        Point last=new Point(),peak=new Point();double highest=-1;
        var geo=new StreamGeometry();
        using(var o=geo.Open()){
            for(int j=0;j<Values.Length;j++){
                var pt=new Point(3+j*dx,h-3-(h-7)*Values[j]/max);
                if(Values[j]>=highest){highest=Values[j];peak=pt;}
                if(j==0)o.BeginFigure(pt,true,false);
                else if(ColorKit.Matrix)o.BezierTo(new Point(last.X+dx*.38,last.Y),new Point(pt.X-dx*.38,pt.Y),pt,true,true);
                else o.LineTo(pt,true,false);
                last=pt;
            }
            o.LineTo(new Point(last.X,h-1),false,false);o.LineTo(new Point(3,h-1),false,false);
        }
        if(ColorKit.Matrix){
            if(Values.Length>1){
                double mid=h-3-(h-7)*Median/max;
                c.DrawLine(medianLine,new Point(1,mid),new Point(w-1,mid));
            }
            c.DrawGeometry(null,edge,geo);
        }
        c.DrawGeometry(ColorKit.Matrix?fill:ColorKit.Blend("5833DDC0","021ACEC4",90),ColorKit.Matrix?neon:ColorKit.Stroke("49DECA",1.5),geo);
        if(ColorKit.Matrix&&Values.Length>1)c.DrawEllipse(ColorKit.B("142E21"),ColorKit.Stroke("C9F38A",1.6),peak,3.25,3.25);
        if(ColorKit.Matrix&&CursorIndex>=0&&CursorIndex<Values.Length){
            var p=new Point(3+CursorIndex*dx,h-3-(h-7)*Values[CursorIndex]/max);
            c.DrawLine(ColorKit.Stroke("82B5FFE0",1),new Point(p.X,1),new Point(p.X,h));
            c.DrawEllipse(spot,null,p,10,10);
            c.DrawEllipse(ColorKit.B("0C2821"),ColorKit.Stroke("9FFFE1",1.7),p,3.6,3.6);
        }
        if(!ColorKit.Matrix||CursorIndex!=Values.Length-1)
            c.DrawEllipse(ColorKit.B(ColorKit.Matrix?"CCFFF1":"9FFFF3"),null,last,ColorKit.Matrix&&last==peak&&Values.Length>1?1.45:2.6,ColorKit.Matrix&&last==peak&&Values.Length>1?1.45:2.6);
    }
}
}
