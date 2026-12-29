using System;
using System.Collections.Generic;
using System.Reflection;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace Pulse {
// Reuse the layout's existing swatch groups for both XAML and live drawing.
// Jade texture colours are already in their final colour space.
internal static class MaterialSkin {
    static readonly Dictionary<string,string> palette=new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase);
    static readonly Dictionary<string,BitmapImage> images=new Dictionary<string,BitmapImage>();
    public static Skin Current {get;private set;}
    public static bool Active {get{return Current==Skin.Jade;}}
    public static void Select(Skin style){Current=style;}
    static void Row(string keys,string jade){
        foreach(string key in keys.Split(' '))palette.Add(key,jade);
    }
    static MaterialSkin(){
        // Background, surfaces, rules, typography.
        Row("0E0F11","F5F8EF");
        Row("121315","F7F9F2");
        Row("1B1B1C","E9F2E9");
        Row("272522","D8E8DC");
        Row("1A1106","FAFFF8");
        Row("39352D","BDD3C5");
        Row("5D4D36","93B5A3");
        Row("91754C","497865");
        Row("918B81 ABA397","496D60");
        Row("C3BAAC","395E52");
        Row("E2D9CA","244639");
        Row("F8F4EC","102F26");
        // Graphs, icons and highlighted values.
        Row("AC7E3D","24795E");
        Row("DCAD62","137257");
        Row("ECC781","0C634E");
        Row("FFDE9A","416F42");
        Row("FFF1C9","194B3B");
        Row("D6CDBE F2EDE3 D9D3C0","115F56");
        Row("EDD4A1 FFDB8A E8C88B C59675","936218");
        Row("D4BC92 FFAA62 FFCA7F FFC070 FFD08B FFD399 FF986A","955117");
        Row("BFD6B9","126744");
        Row("F6AB83 FF9C7A","AC3817");
        // Light backgrounds need a deeper red and green with the same financial meaning.
        Row("FF7066 FF847A FF756F FF9076 FF9087 FF8A83","B32726");
        Row("61E4B0 61DCA9","00663F");
        Row("E4BB76 F4BF75 D4B180 ECD092 EDC080 FFCB83","896015");
        Row("72CCFF 67C8FF","205F84");
        Row("234D6B 193E56","D0DFEC");
        Row("733A35 6C302C","F0DCD5");
        Row("695832 605027","EDE5CA");
        Row("FFFFFF","164934");
    }
    public static string Map(string original,string group){
        string row;
        return palette.TryGetValue(group??original,out row)?row:original;
    }
    public static BitmapImage Texture(bool banner=false){
        string file="Materials.jade"+(banner?".jpg":"-tile.jpg");
        BitmapImage img;
        if(!images.TryGetValue(file,out img)){
            using(var s=Assembly.GetExecutingAssembly().GetManifestResourceStream(file)){
                img=new BitmapImage();img.BeginInit();img.CacheOption=BitmapCacheOption.OnLoad;
                img.StreamSource=s;img.EndInit();img.Freeze();
            }
            images.Add(file,img);
        }
        return img;
    }
    public static Brush Stripe(string colors){
        string[] stops=colors.Split(' ');
        var b=new LinearGradientBrush{StartPoint=new Point(0,0),EndPoint=new Point(1,.32)};
        for(int i=0;i<stops.Length;i++)
            b.GradientStops.Add(new GradientStop(ColorKit.Raw(stops[i]).Color,i/(stops.Length-1.0)));
        b.Freeze();return b;
    }
    const string caps="123B31";
    const string highlights="B0F4D3";
    public static Color CaptionBase {get{return ColorKit.Raw(caps).Color;}}
    public static Color Highlight {get{return ColorKit.Raw(highlights).Color;}}
    const string rims="5F9A7F CBEAC5 598875 91B59D";
    const string primary="0F503B 227657 0F5D49";
    static Brush Surface(Brush baseBrush,double strength){
        var group=new DrawingGroup();
        using(var dc=group.Open()){
            var area=new Rect(0,0,600,76);
            dc.DrawRectangle(baseBrush,null,area);
            var texture=new ImageBrush(Texture()){Stretch=Stretch.UniformToFill,Opacity=strength};
            dc.DrawRectangle(texture,null,area);
        }
        var brush=new DrawingBrush(group){Stretch=Stretch.Fill};brush.Freeze();return brush;
    }
    static void PanelFinish(Border panel){
        panel.Background=Surface(ColorKit.B("14302E"),.085);
        panel.BorderBrush=ColorKit.B("326256");
        panel.CornerRadius=new CornerRadius(13);
    }
    static void ActionButton(Button b,bool primaryAction){
        b.Effect=null;
        b.Background=primaryAction?Surface(Stripe(primary),.1):ColorKit.B("061212");
        b.BorderBrush=primaryAction?Stripe(rims):ColorKit.B("326256");
        b.Foreground=primaryAction?ColorKit.Raw("FFF9EC"):Glass.Accent;
    }
    public static void Trim(Grid ui,string panel,string action){
        if(panel!=null)PanelFinish((Border)ui.FindName(panel));
        ActionButton((Button)ui.FindName(action),false);
    }
    public static void Finish(Grid root){
        var title=(Border)root.FindName("FrameTop");
        title.Background=Surface(ColorKit.Raw(caps),.15);
        title.BorderBrush=Stripe(rims);
        var mark=(TextBlock)root.FindName("Wordmark");
        mark.Foreground=Brushes.White;mark.Inlines.LastInline.Foreground=ColorKit.Raw(highlights);
        ((TextBlock)root.FindName("Clock")).Foreground=ColorKit.Raw("E7FFFFFF");
        var icon=(Grid)((DockPanel)title.Child).Children[0];
        foreach(System.Windows.Shapes.Shape shape in icon.Children)shape.Stroke=ColorKit.Raw(highlights);
        var hero=(Border)root.FindName("Hero");
        hero.Background=Surface(Glass.Base,.46);
        PanelFinish((Border)root.FindName("MetalStats"));
        ActionButton((Button)root.FindName("Optimize"),true);
        ActionButton((Button)root.FindName("Test"),false);
    }
    public static void Caption(Grid root,bool pinned,bool paused){
        var accent=ColorKit.Raw(highlights);
        foreach(Button b in ((StackPanel)root.FindName("Caption")).Children){
            bool tab=b.Name.EndsWith("Switch")&&b.Name!="GlassSwitch";
            bool on=tab&&b.Foreground==Glass.Accent;
            if(tab){
                b.Background=on?accent:ColorKit.Raw("10FFFFFF");
                b.BorderBrush=on?accent:ColorKit.Raw("39FFFFFF");
            }
            b.Foreground=on?ColorKit.Raw(caps):(b.Name=="Pin"&&pinned||b.Name=="Motion"&&paused)?
                accent:ColorKit.Raw("F2FFFFFF");
        }
    }
}
}
