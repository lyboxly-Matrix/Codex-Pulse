using System;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Collections.Generic;
using System.Linq;

namespace Pulse {
internal sealed class ClassicTrace:SignalVisual {
    readonly DrawingVisual visual=new DrawingVisual();
    readonly Pen[] ribbons=new Pen[21];
    readonly Pen grid=ColorKit.Stroke("101D4258",1);
    readonly Pen hair=ColorKit.Stroke("32445B70",1);
    readonly Pen[] edge=new Pen[ColorKit.Ink.Length];readonly Brush[] light=new Brush[ColorKit.Ink.Length];
    public ClassicTrace(){
        AddVisualChild(visual);ClipToBounds=true;IsHitTestVisible=false;
        for(int i=0;i<edge.Length;i++){edge[i]=ColorKit.Stroke(ColorKit.Ink[i],1.35);light[i]=ColorKit.Aura(ColorKit.Ink[i],100);}
        for(int k=0;k<21;k++){
            var g=new LinearGradientBrush();
            g.StartPoint=new Point(0,0);g.EndPoint=new Point(1,0);
            g.GradientStops.Add(new GradientStop(ColorKit.B("45EFCC").Color,0));
            g.GradientStops.Add(new GradientStop(ColorKit.B("27E9FF").Color,.32));
            g.GradientStops.Add(new GradientStop(ColorKit.B("728FFF").Color,.74));
            g.GradientStops.Add(new GradientStop(ColorKit.B("79FFF2").Color,1));
            g.Opacity=k==10?.94:k%3==0?.42:.21;
            ribbons[k]=new Pen(g,k==10?1.75:.8);ribbons[k].Freeze();
        }
    }
    protected override int VisualChildrenCount{get{return 1;}}
    protected override Visual GetVisualChild(int i){return visual;}
    protected override void OnRenderSizeChanged(SizeChangedInfo i){base.OnRenderSizeChanged(i);Paint();}
    public override void Paint(){
        double w=ActualWidth,h=ActualHeight;if(w<5||h<4)return;
        int n=Compact?2:8;
        double y=h*.54,step=w/n;
        int broken=Array.FindIndex(States,i=>i==3);
        double stop=broken<0||Compact?w:(broken+.5)*step;
        using(var dc=visual.RenderOpen()){
            if(!Compact){
                for(double x=step/2;x<w;x+=step)dc.DrawLine(hair,new Point(x,6),new Point(x,h-1));
                for(double x=0;x<w;x+=step/4)dc.DrawLine(grid,new Point(x,0),new Point(x,h));
                for(double z=y%16;z<h;z+=16)dc.DrawLine(grid,new Point(0,z),new Point(w,z));
                dc.DrawEllipse(ColorKit.Aura("10C6D3",42),null,new Point(w*.27,y),w*.43,h*.77);
                dc.DrawEllipse(ColorKit.Aura("5964E9",48),null,new Point(w*.74,y),w*.43,h*.73);
            }
            dc.DrawLine(hair,new Point(0,y),new Point(w,y));
            double amp=(Compact?.30:.405)*h*(Moving?1:.37);
            int num=Compact?4:20;
            for(int k=0;k<=num;k++){
                double f=(double)k/num-.5;
                var geom=new StreamGeometry();
                using(var o=geom.Open()){
                    o.BeginFigure(new Point(0,y),false,false);
                    int pieces=Compact?6:24;
                    double prev=y,slope=0;
                    for(int j=0;j<pieces;j++){
                        double a=(double)j/pieces, b=(double)(j+1)/pieces;
                        double pos=b*n;
                        double q=Math.Cos(pos*2.24-Phase+f*3.4);
                        double r=Math.Sin(pos*4.03+Phase*.77+f*1.42);
                        double weight=Math.Cos(pos*Math.PI);
                        double z=y+amp*weight*(.76*q+.28*r+f*.16);
                        double next=-amp*Math.PI/9*Math.Sin(pos*Math.PI)*(.76*q+.28*r+f*.16);
                        o.BezierTo(new Point((a+1.0/(3*pieces))*w,prev+slope),new Point((b-1.0/(3*pieces))*w,z-next),new Point(b*w,z),true,false);
                        prev=z;slope=next;
                    }
                }
                geom.Freeze();
                if(stop<w)dc.PushClip(new RectangleGeometry(new Rect(0,0,stop,h)));
                dc.DrawGeometry(null,ribbons[k*20/num],geom);
                if(stop<w)dc.Pop();
            }
            if(Compact)return;
            for(int i=0;i<8;i++){
                int state=States[i];string col=ColorKit.Ink[state];
                var pt=new Point((i+.5)*step,y);
                if(state!=0)dc.DrawEllipse(light[state],null,pt,23,23);
                if(i==Selected)dc.DrawEllipse(ColorKit.B("112E4657"),edge[state],pt,13,13);
                dc.DrawEllipse(ColorKit.B("0A1625"),edge[state],pt,7.3,7.3);
                if(state==2||state==3)dc.DrawLine(new Pen(ColorKit.B(col),2.8),new Point(pt.X-3,pt.Y),new Point(pt.X+3,pt.Y));
                else dc.DrawEllipse(ColorKit.B(col),null,pt,3,3);
                if(i<7&&state==1&&States[i+1]==1&&Moving&&pt.X<stop){
                    double dx=step*((Phase*.5+i*.27)%1);
                    if(dx>10&&dx<step-10)dc.DrawEllipse(ColorKit.B("D3FFFF"),null,new Point(pt.X+dx,y),1.8,1.8);
                }
            }
        }
    }
}
}

