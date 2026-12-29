using System;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace Pulse {
// Keep the sun round while the surrounding lake and mountains span the window.
internal sealed class WeatherBanner : FrameworkElement {
    readonly BitmapImage art;
    public WeatherBanner(){
        art=MaterialSkin.Texture(true);
        IsHitTestVisible=false;ClipToBounds=true;
        RenderOptions.SetBitmapScalingMode(this,BitmapScalingMode.HighQuality);
    }
    public static double MaxHeightFor(double width){return Math.Max(141,(width-337)*240/311);}
    void Slice(DrawingContext dc,double start,double end,double x,double w,double h){
        if(w<=0)return;
        var b=new ImageBrush(art){ViewboxUnits=BrushMappingMode.RelativeToBoundingBox,
            Viewbox=new Rect(start/720,0,(end-start)/720,1),Stretch=Stretch.Fill};
        dc.DrawRectangle(b,null,new Rect(x,0,w+.5,h));
    }
    protected override void OnRender(DrawingContext dc){
        double w=ActualWidth,h=ActualHeight;
        if(w<1||h<1)return;
        double s=h/240;
        double cx=w-Math.Max(199*s,106+86*s);
        double x=cx-167*s,end=cx+125*s;
        Slice(dc,0,354,0,x,h);
        Slice(dc,354,646,x,end-x,h);
        Slice(dc,646,720,end,w-end,h);
    }
}
}
