using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace Pulse {
// Resolve the optional renderer only when the user chooses the pond. Keep it
// loaded for outstanding WebView2 callbacks after the view has been closed.
internal static class PondView {
    [DllImport("kernel32.dll",CharSet=CharSet.Unicode,SetLastError=true)]
    static extern IntPtr LoadLibraryEx(string path,IntPtr file,int flags);
    [DllImport("kernel32.dll",ExactSpelling=true,CharSet=CharSet.Ansi)]
    static extern IntPtr GetProcAddress(IntPtr library,string function);
    [UnmanagedFunctionPointer(CallingConvention.Winapi,CharSet=CharSet.Unicode)]
    delegate int Start(IntPtr host,string profile);
    internal delegate void Command(IntPtr host);
    static IntPtr module;
    static Start show;
    internal delegate IntPtr ReadFrame(IntPtr host,out int width,out int height);
    internal delegate void Pointer(IntPtr host,int type,int x,int y);
    internal delegate void Animation(IntPtr host,int paused);
    internal static Command Resize,Close;
    internal static ReadFrame Frame;
    internal static Pointer Input;
    internal static Animation Pause;
    static T Export<T>(string name) where T:class {
        var address=GetProcAddress(module,name);
        if(address==IntPtr.Zero)throw new EntryPointNotFoundException(name);
        return (T)(object)Marshal.GetDelegateForFunctionPointer(address,typeof(T));
    }
    internal static void Open(IntPtr hwnd){
        if(show==null){
            string dll=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"Pond","PulsePond.dll");
            if(module==IntPtr.Zero)module=LoadLibraryEx(dll,IntPtr.Zero,0x1100);
            if(module==IntPtr.Zero)throw new DllNotFoundException(dll);
            Resize=Export<Command>("PondResize");Close=Export<Command>("PondClose");
            Frame=Export<ReadFrame>("PondFrame");Input=Export<Pointer>("PondInput");
            Pause=Export<Animation>("PondPause");show=Export<Start>("PondShow");
        }
        var dir=Directory.CreateDirectory(Path.Combine(Paths.Data,"PondWeb"));
        Marshal.ThrowExceptionForHR(show(hwnd,dir.FullName));
    }
}

public partial class PanelWindow {
    [DllImport("user32.dll",CharSet=CharSet.Unicode)]
    static extern bool SetProp(IntPtr hwnd,string name,IntPtr data);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)]
    static extern IntPtr RemoveProp(IntPtr hwnd,string name);
    bool pondOpen,pondReady,pondDown,pondInside,pondRemember;
    WriteableBitmap pondPixels;
    System.Windows.Forms.MenuItem pondMenu;
    IntPtr pondHost;
    Border pondBackdrop;
    Skin previousSkin;
    static Grid PondSample(){
        var art=new Grid{Width=44,Height=23};
        art.Children.Add(new Border{CornerRadius=new CornerRadius(5),
            Background=MaterialSkin.Stripe("071327 15506D 548CB2 102748")});
        art.Children.Add(new System.Windows.Shapes.Path{
            Data=Geometry.Parse("M 32,6 C 36,7 30,15 20,14 Q 15,14 10,19 L 11,15 8,12 Q 13,14 17,11 C 20,8 27,5 32,6 Z"),
            Fill=ColorKit.Raw("FFF5D9")});
        art.Children.Add(new System.Windows.Shapes.Path{
            Data=Geometry.Parse("M 30,6 Q 26,5 25,8 Q 28,12 32,10 Q 35,7 30,6 Z M 17,11 Q 20,8 22,10 L 23,14 17,14 Z"),
            Fill=ColorKit.Raw("F56636")});
        return art;
    }
    // Keep theme.txt as the single source of truth. This extra value only
    // determines where Ctrl+K returns after a restart with Koi selected.
    string PreviousThemeFile {get{return System.IO.Path.Combine(Paths.Data,"koi-previous.txt");}}
    Skin PreviousTheme(){
        try{
            var last=Themes.Read(File.ReadAllText(PreviousThemeFile).Trim());
            if(last!=Skin.Koi)return last;
        }catch{}
        return Skin.Abyss;
    }
    void SaveKoi(){
        try{File.WriteAllText(PreviousThemeFile,previousSkin.ToString());}catch{}
        SaveTheme();
    }
    void InitPond(){
        SourceInitialized+=(s,e)=>{
            var source=(HwndSource)PresentationSource.FromVisual(this);
            pondHost=source.Handle;source.AddHook(PondHook);
        };
        PreviewKeyDown+=(s,e)=>{
            if(e.Key==Key.K&&Keyboard.Modifiers==ModifierKeys.Control){
                if(!e.IsRepeat)TogglePond();
                e.Handled=true;
            }
        };
        // Observe unclaimed gestures only. Never capture the mouse, focus a
        // WebView or suppress a routed event belonging to the workspace.
        MouseLeftButtonDown+=(s,e)=>{
            if(pondReady&&!still&&WaterAt(e.OriginalSource)){
                pondDown=true;SendPond(1,e);
            }
        };
        PreviewMouseMove+=(s,e)=>{
            if(!pondReady||still)return;
            if(pondDown||WaterAt(e.OriginalSource)){
                if(pondDown&&e.LeftButton!=MouseButtonState.Pressed)LeavePond();
                else SendPond(0,e);
            }else LeavePond();
        };
        PreviewMouseLeftButtonUp+=(s,e)=>{
            if(pondDown){SendPond(2,e);pondDown=false;}
        };
        MouseLeave+=(s,e)=>LeavePond();
        Deactivated+=(s,e)=>LeavePond();
        SizeChanged+=(s,e)=>ResizePond();
        StateChanged+=(s,e)=>ResizePond();
        IsVisibleChanged+=(s,e)=>ResizePond();
        Closed+=(s,e)=>ClosePond();
    }
    bool WaterAt(object target){
        if(Mouse.Captured!=null||popup!=null&&popup.IsOpen)return false;
        for(var v=target as DependencyObject;v!=null&&v!=root;v=v is Visual?VisualTreeHelper.GetParent(v):LogicalTreeHelper.GetParent(v)){
            var ui=v as FrameworkElement;
            if(v is Control&&!(v is ScrollViewer) ||
               v is MarketPlot || v is PrismCurve || v is RetryBars ||
               ui!=null&&(ui.Cursor==Cursors.Hand||ui.Name=="Plot"||ui.Name=="TrendBars"||
                   ui.Name=="FrameTop"||ui.Name=="Overlay"||ui.Name=="Modal"))return false;
        }
        return true;
    }
    void SendPond(int type,MouseEventArgs e){
        var source=PresentationSource.FromVisual(this);
        if(source==null||source.CompositionTarget==null)return;
        var p=source.CompositionTarget.TransformToDevice.Transform(e.GetPosition(this));
        pondInside=true;
        PondView.Input(pondHost,type,(int)Math.Round(p.X),(int)Math.Round(p.Y));
    }
    void LeavePond(){
        if(pondReady&&(pondDown||pondInside))PondView.Input(pondHost,pondDown?3:4,0,0);
        pondDown=pondInside=false;
    }
    void ResizePond(){if(pondOpen)PondView.Resize(pondHost);}
    void PausePond(){
        if(!pondOpen)return;
        if(still)LeavePond();
        PondView.Pause(pondHost,still?1:0);
    }
    void TogglePond(){
        SwitchTheme(pondOpen?previousSkin:Skin.Koi);
    }
    void OpenPond(bool remember=false){
        if(closed||pondHost==IntPtr.Zero)return;
        if(pondOpen){
            if(remember){pondRemember=true;if(pondReady)SaveKoi();}
            return;
        }
        previousSkin=skin;
        if(popup!=null)popup.IsOpen=false;
        pondRemember=remember;
        try{
            PondView.Open(pondHost);
            pondOpen=true;
            ResizePond();PausePond();
        }catch(Exception){PondFailed();}
    }
    void PondFailed(){
        bool requested=pondRemember;
        ClosePond();
        if(closed)return;
        SetSkin(previousSkin);
        if(requested)
            MessageBox.Show(this,"无法开启清溪锦鲤主题。请保留程序旁的 Pond 文件夹，并确认已安装 Microsoft Edge WebView2 运行时。",
                "Codex Pulse",MessageBoxButton.OK,MessageBoxImage.Information);
        else Btn("Theme").ToolTip="清溪锦鲤暂不可用，已保留原主题";
    }
    void ClosePond(){
        if(!pondOpen)return;
        LeavePond();
        pondOpen=pondReady=pondRemember=false;
        RemoveProp(pondHost,"PulsePondReady");
        PondView.Close(pondHost);
        if(pondBackdrop!=null)Detach(pondBackdrop);
        pondBackdrop=null;pondPixels=null;
        if(pondMenu!=null)pondMenu.Checked=false;
    }
    void TintPond(){
        root.Background=ColorKit.Raw("071327");
        // Apply the slider to the water only. The foreground stays sharp.
        pondBackdrop.Opacity=.86-.40*(opacityPercent-60)/40.0;
        if(pondBackdrop.Parent!=root){
            Detach(pondBackdrop);
            root.Children.Insert(0,pondBackdrop);
        }
    }
    void UpdatePond(){
        int width,height;
        var data=PondView.Frame(pondHost,out width,out height);
        if(data==IntPtr.Zero||width<=0||height<=0||(long)width*height>16777216)return;
        if(pondPixels==null||pondPixels.PixelWidth!=width||pondPixels.PixelHeight!=height){
            pondPixels=new WriteableBitmap(width,height,96,96,PixelFormats.Bgr32,null);
            if(pondBackdrop==null){
                pondBackdrop=new Border{IsHitTestVisible=false,Focusable=false};
                Grid.SetRowSpan(pondBackdrop,2);Panel.SetZIndex(pondBackdrop,-10);
            }
            pondBackdrop.Background=new ImageBrush(pondPixels){Stretch=Stretch.Fill};
        }
        pondPixels.WritePixels(new Int32Rect(0,0,width,height),data,width*height*4,width*4);
        if(pondReady)return;
        pondReady=true;
        SetSkin(Skin.Koi);
        if(pondMenu!=null)pondMenu.Checked=true;
        if(pondRemember)SaveKoi();
        SetProp(pondHost,"PulsePondReady",new IntPtr(1));
    }
    IntPtr PondHook(IntPtr hwnd,int message,IntPtr w,IntPtr l,ref bool handled){
        if(!pondOpen)return IntPtr.Zero;
        if(message==2){ClosePond();return IntPtr.Zero;}
        if(message!=0x8051)return IntPtr.Zero;
        handled=true;
        switch(w.ToInt32()){
            case 6: PondFailed();break;
            case 7: case 8: UpdatePond();break;
        }
        return IntPtr.Zero;
    }
}
}
