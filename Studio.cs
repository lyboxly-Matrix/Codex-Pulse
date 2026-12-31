using System;
using System.IO;
using System.Linq;
using System.Collections.Generic;
using System.Reflection;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Interop;
using Forms=System.Windows.Forms;

namespace Pulse {
internal static class StudioSkin {
    public static bool Is(Skin s){return s==Skin.Prism||s==Skin.Abyss||s==Skin.Koi;}
    public static bool Active{get{return Is(MaterialSkin.Current);}}
    public static bool Koi{get{return MaterialSkin.Current==Skin.Koi;}}
    public static bool Dark{get{return MaterialSkin.Current==Skin.Abyss||Koi;}}
    // Preserve semantic colours for faults, trading gains and losses across pages.
    public static string Map(string original,string group){
        switch(group??original){
            case "0E0F11":return "111A40";
            case "121315":return "192452";
            case "1B1B1C":return "202F60";
            case "272522":return "293D72";
            case "1A1106":return "102448";
            case "39352D":return "455D99";
            case "5D4D36":return "788FC9";
            case "91754C":return "9EB7FF";
            case "918B81":case "ABA397":return "BDCBEC";
            case "C3BAAC":return "D3DEFF";
            case "E2D9CA":return "E8EFFF";
            case "F8F4EC":return "F9FAFF";
            case "AC7E3D":return Dark?"9386F9":"94B0FF";
            case "DCAD62":return "7CF1E4";
            case "ECC781":return "A4D9FF";
            case "FFDE9A":return "A4F8DF";
            case "FFF1C9":return "DED9FF";
            case "D6CDBE":case "F2EDE3":return "B7DEFF";
            case "BFD6B9":return "84F6D5";
            case "D4BC92":return "ACBCFF";
            case "FFAA62":return "FFD379";
            case "F6AB83":return "FFADBA";
            default:return original;
        }
    }
    static readonly Dictionary<string,BitmapImage> textures=new Dictionary<string,BitmapImage>();
    public static BitmapImage Texture(string name){
        BitmapImage result;
        if(textures.TryGetValue(name,out result))return result;
        using(var s=Assembly.GetExecutingAssembly().GetManifestResourceStream("Materials."+name)){
            result=new BitmapImage();result.BeginInit();result.CacheOption=BitmapCacheOption.OnLoad;
            result.StreamSource=s;result.EndInit();result.Freeze();
        }
        textures[name]=result;
        return result;
    }
    public static Brush Wall(int alpha){
        var wall=new ImageBrush(Texture(Dark?"abyss.jpg":"prism.jpg")){Stretch=Stretch.Fill,Opacity=.55+.0045*alpha};
        wall.Freeze();return wall;
    }
    static readonly Dictionary<string,Geometry> paths=new Dictionary<string,Geometry>();
    public static Geometry Symbol(string key){
        if(paths.Count==0){
            using(var r=new StreamReader(Assembly.GetExecutingAssembly().GetManifestResourceStream("StudioIcons.txt"))){
                string row;while((row=r.ReadLine())!=null){
                    string[] p=row.Split('|');
                    if(p.Length!=2)continue;
                    var g=Geometry.Parse(p[1]);g.Freeze();paths[p[0]]=g;
                }
            }
        }
        return paths[key];
    }
}
public partial class PanelWindow {
    StudioDeck deck;
    bool StudioNetwork{get{return deck!=null&&!Multiple&&!mini&&visible==Pages.Network;}}
    Button StudioAnchor(string name){
        Button anchor;
        if(deck!=null&&!mini&&!Multiple&&deck.Controls.TryGetValue(name,out anchor)&&anchor.IsVisible)return anchor;
        return Btn(name);
    }
    Size compactSize=new Size(740,698);
    void FitStudio(bool initial){
        bool wide=StudioSkin.Is(skin);
        double maxW=SystemParameters.WorkArea.Width-24,maxH=SystemParameters.WorkArea.Height-16;
        double x=SystemParameters.WorkArea.Left,y=SystemParameters.WorkArea.Top;
        if(!initial&&WindowState==WindowState.Normal){
            var hwnd=new WindowInteropHelper(this).Handle;
            var screen=Forms.Screen.FromHandle(hwnd).WorkingArea;
            var m=PresentationSource.FromVisual(this).CompositionTarget.TransformFromDevice;
            var start=m.Transform(new Point(screen.Left,screen.Top));var end=m.Transform(new Point(screen.Right,screen.Bottom));
            x=start.X;y=start.Y;maxW=end.X-x-24;maxH=end.Y-y-16;
        }
        if(wide)compactSize=mini?normal.Size:new Size(Width,Height);
        double w=wide?Math.Min(maxW,1220):compactSize.Width,h=wide?Math.Min(maxH,760):compactSize.Height;
        if(mini){normal.Size=new Size(w,h);return;}
        MinWidth=wide?910:666;
        if(WindowState!=WindowState.Normal)return;
        double cx=Left+Width*.5,cy=Top+Height*.5;
        Width=Math.Max(MinWidth,w);Height=Math.Max(MinHeight,h);
        if(!initial){
            Left=Math.Max(x,Math.Min(cx-Width*.5,x+maxW+24-Width));
            Top=Math.Max(y,Math.Min(cy-Height*.5,y+maxH+16-Height));
        }
    }
}
}
