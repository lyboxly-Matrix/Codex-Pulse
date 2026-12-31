using System;
using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Shell;
using System.Runtime.InteropServices;
using Microsoft.Win32;

namespace Pulse {
// Keep the application surfaces translucent, never the text or the HWND.
internal static class Glass {
    public static SolidColorBrush Base {get{return ColorKit.B("061212");}}
    public static SolidColorBrush Text {get{return ColorKit.B("EDFFF9");}}
    public static SolidColorBrush Muted {get{return ColorKit.B("A1C3BA");}}
    public static SolidColorBrush Accent {get{return ColorKit.B("75F6A2");}}
    public static SolidColorBrush Wash(byte alpha){
        var c=Accent.Color;c.A=alpha;
        var b=new SolidColorBrush(c);b.Freeze();return b;
    }
    public static void Soften(Grid owner,string key,double opacity){
        var panel=(Border)owner.FindName(key);
        var b=panel.Background.Clone();b.Opacity=opacity;panel.Background=b;
    }
    // Windows 10's compositor uses the legacy blur-behind accent.
    [StructLayout(LayoutKind.Sequential)]
    struct Policy { public int State,Flags,Color,Animation; }
    [StructLayout(LayoutKind.Sequential)]
    struct Attribute { public int Type;public IntPtr Data;public int Size; }
    [DllImport("user32.dll")]
    static extern bool SetWindowCompositionAttribute(IntPtr hwnd,ref Attribute attribute);
    public static bool LegacyBlur(IntPtr hwnd,bool enabled){
        var policy=new Policy{State=enabled?3:0};
        var a=new Attribute{Type=19,Size=Marshal.SizeOf(policy)};
        a.Data=Marshal.AllocHGlobal(a.Size);
        try{
            Marshal.StructureToPtr(policy,a.Data,false);
            return SetWindowCompositionAttribute(hwnd,ref a);
        }finally{Marshal.FreeHGlobal(a.Data);}
    }
    public static bool Allowed(){
        if(SystemParameters.HighContrast||SystemParameters.IsRemoteSession)return false;
        try{
            return Convert.ToInt32(Registry.GetValue(@"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize","EnableTransparency",1)??1)!=0;
        }catch{return false;}
    }
}

public partial class PanelWindow {
    int themeOpacity=80,koiOpacity=80;
    int opacityPercent {
        get{return skin==Skin.Koi?koiOpacity:themeOpacity;}
        set{if(skin==Skin.Koi)koiOpacity=value;else themeOpacity=value;}
    }
    bool glassActive,legacy;
    static int ReadOpacity(string file){
        int n;
        try{if(File.Exists(file)&&int.TryParse(File.ReadAllText(file),out n)&&n>=60&&n<=100)return n;}catch{}
        return 80;
    }
    void InitGlass(){
        themeOpacity=ReadOpacity(System.IO.Path.Combine(Paths.Data,"opacity.txt"));
        koiOpacity=ReadOpacity(System.IO.Path.Combine(Paths.Data,"koi-opacity.txt"));
        Background=Brushes.Transparent;
        SourceInitialized+=(s,e)=>{
            var source=(HwndSource)PresentationSource.FromVisual(this);
            source.AddHook(WatchGlass);ApplyGlass();
        };
    }
    IntPtr WatchGlass(IntPtr h,int message,IntPtr w,IntPtr l,ref bool handled){
        if(message==0x031E||message==0x001A||message==0x0320)
            Dispatcher.BeginInvoke(new Action(()=>{if(!closed)ApplyGlass();}));
        return IntPtr.Zero;
    }
    void ApplyGlass(){
        var h=new WindowInteropHelper(this).Handle;
        if(h==IntPtr.Zero)return;
        var source=HwndSource.FromHwnd(h);
        if(source==null||source.CompositionTarget==null)return;
        bool enable=!pondReady&&opacityPercent<100&&Glass.Allowed();
        glassActive=false;
        try{
            int dark=MaterialSkin.Active?0:1,backdrop=enable?3:1;
            DwmSetWindowAttribute(h,20,ref dark,4);
            // DWMWA_SYSTEMBACKDROP_TYPE: desktop acrylic on Windows 11 22H2+.
            int result=DwmSetWindowAttribute(h,38,ref backdrop,4);
            if(result==0)glassActive=enable;
            else if(enable||legacy){
                legacy=Glass.LegacyBlur(h,enable)&&enable;glassActive=legacy;
            }
        }catch(EntryPointNotFoundException){}catch(DllNotFoundException){}
        var chrome=WindowChrome.GetWindowChrome(this);
        chrome.GlassFrameThickness=new Thickness(glassActive?-1:0);
        source.CompositionTarget.BackgroundColor=glassActive?Colors.Transparent:Glass.Base.Color;
        // Studio hides the opaque FrameTop. Back its translucent wallpaper only
        // over the native caption, so DWM's buttons cannot show through it.
        if(glassActive&&StudioSkin.Active){
            var ink=ColorKit.Raw(StudioSkin.Dark?"1B2046":"504178").Color;
            var clear=ink;clear.A=0;
            double top=chrome.CaptionHeight;
            var backing=new LinearGradientBrush(ink,clear,new Point(0,top),new Point(0,top+30)){
                MappingMode=BrushMappingMode.Absolute
            };
            backing.Freeze();Background=backing;
        }else Background=Brushes.Transparent;
        Tint();
    }
    void Tint(){
        if(pondReady){TintPond();return;}
        if(StudioSkin.Active){root.Background=StudioSkin.Wall(glassActive?opacityPercent:100);return;}
        var g=new LinearGradientBrush(ColorKit.B("071B1B").Color,Glass.Base.Color,61);
        g.GradientStops.Add(new GradientStop(ColorKit.B("021312").Color,.56));
        g.Opacity=glassActive?opacityPercent/100.0:1;
        g.Freeze();root.Background=g;
    }
    void FinishFrame(){
        // Full-frame glass can expose DWM's native buttons underneath our own.
        // Keep only the caption strip opaque and leave the body tint adjustable.
        Glass.Soften(root,"Hero",.19);
        Glass.Soften(root,"MetalStats",MaterialSkin.Active?.86:GoldSkin.Enabled?.62:.44);
        Glass.Soften(root,"FrameFoot",.42);
        if(matrix){
            Glass.Soften(root,"WaveShade",.68);
            Glass.Soften(root,"WaveFade",.46);
        }
        var edge=new Border{BorderBrush=Glass.Wash(86),BorderThickness=new Thickness(1),IsHitTestVisible=false};
        Grid.SetRowSpan(edge,2);Panel.SetZIndex(edge,99);root.Children.Add(edge);
        Tint();
    }
}
}
