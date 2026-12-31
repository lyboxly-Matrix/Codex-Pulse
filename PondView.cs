using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;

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
    internal static Command Resize,Close,Focus;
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
            Focus=Export<Command>("PondFocus");show=Export<Start>("PondShow");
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
    bool pondOpen,pondReady,pondMini;
    IntPtr pondHost;
    Border pondBackdrop;
    Button PondButton(){
        var row=new DockPanel{Width=170};
        var art=new Grid{Width=44,Height=23};
        art.Children.Add(new Border{CornerRadius=new CornerRadius(5),
            Background=MaterialSkin.Stripe("07282B 125851 429F8F 07525C")});
        art.Children.Add(new System.Windows.Shapes.Path{
            Data=Geometry.Parse("M 32,6 C 36,7 30,15 20,14 Q 15,14 10,19 L 11,15 8,12 Q 13,14 17,11 C 20,8 27,5 32,6 Z"),
            Fill=ColorKit.Raw("FFF5D9")});
        art.Children.Add(new System.Windows.Shapes.Path{
            Data=Geometry.Parse("M 30,6 Q 26,5 25,8 Q 28,12 32,10 Q 35,7 30,6 Z M 17,11 Q 20,8 22,10 L 23,14 17,14 Z"),
            Fill=ColorKit.Raw("F56636")});
        row.Children.Add(art);
        var key=new TextBlock{Text="Ctrl+K",Foreground=Glass.Muted,FontFamily=new FontFamily("Segoe UI"),
            FontWeight=FontWeights.Normal,FontSize=11,VerticalAlignment=VerticalAlignment.Center};
        DockPanel.SetDock(key,Dock.Right);row.Children.Add(key);
        row.Children.Add(new TextBlock{Text="清溪锦鲤",FontSize=13,Foreground=Glass.Text,VerticalAlignment=VerticalAlignment.Center,
            Margin=new Thickness(12,0,0,0),FontFamily=new FontFamily("Microsoft YaHei UI")});
        var button=new Button{Content=row,Style=(Style)root.Resources[typeof(Button)],Padding=new Thickness(10,5,10,5),
            Background=Brushes.Transparent,BorderBrush=Brushes.Transparent,ToolTip="进入互动鱼缸，按 Esc 或 Ctrl+K 返回"};
        button.GotKeyboardFocus+=(s,e)=>button.BorderBrush=Glass.Accent;
        button.LostKeyboardFocus+=(s,e)=>button.BorderBrush=Brushes.Transparent;
        AutomationProperties.SetAutomationId(button,"PondView");
        AutomationProperties.SetName(button,"清溪锦鲤");
        AutomationProperties.SetAcceleratorKey(button,"Ctrl+K");
        return button;
    }
    void InitPond(){
        SourceInitialized+=(s,e)=>{
            var source=(HwndSource)PresentationSource.FromVisual(this);
            pondHost=source.Handle;source.AddHook(PondHook);
        };
        PreviewKeyDown+=(s,e)=>{
            if(e.Key==Key.K&&Keyboard.Modifiers==ModifierKeys.Control){
                if(!e.IsRepeat){if(pondOpen)ClosePond();else OpenPond();}
                e.Handled=true;
            }else if(pondOpen){
                if(e.Key==Key.Escape)ClosePond();
                e.Handled=true;
            }
        };
        SizeChanged+=(s,e)=>ResizePond();
        LocationChanged+=(s,e)=>ResizePond();
        StateChanged+=(s,e)=>ResizePond();
        IsVisibleChanged+=(s,e)=>ResizePond();
        Activated+=(s,e)=>{if(pondReady)PondView.Focus(pondHost);};
        Closed+=(s,e)=>ClosePond(false);
    }
    void ResizePond(){if(pondOpen)PondView.Resize(pondHost);}
    void OpenPond(){
        if(pondOpen){PondView.Focus(pondHost);return;}
        if(popup!=null)popup.IsOpen=false;
        if(closed||pondHost==IntPtr.Zero)return;
        pondMini=mini;
        if(mini)ToggleMini();
        try{
            PondView.Open(pondHost);
            pondOpen=true;Rate();
            pondBackdrop=new Border{Background=ColorKit.Raw("0A302F"),Focusable=true};
            Grid.SetRowSpan(pondBackdrop,2);Panel.SetZIndex(pondBackdrop,1000);
            root.Children.Add(pondBackdrop);pondBackdrop.Focus();
            ResizePond();
        }catch(Exception){PondFailed();}
    }
    void PondFailed(){
        ClosePond();
        MessageBox.Show(this,"无法打开清溪锦鲤。请保留程序旁的 Pond 文件夹，并确认已安装 Microsoft Edge WebView2 运行时。",
            "Codex Pulse",MessageBoxButton.OK,MessageBoxImage.Information);
    }
    void ClosePond(bool restore=true){
        bool wasOpen=pondOpen;
        pondOpen=pondReady=false;
        if(wasOpen){
            RemoveProp(pondHost,"PulsePondReady");
            PondView.Close(pondHost);
        }
        if(pondBackdrop!=null){root.Children.Remove(pondBackdrop);pondBackdrop=null;}
        if(restore&&!closed){
            if(pondMini&&!mini)ToggleMini();
            if(wasOpen){Rate();if(machine!=null)Refresh();StudioAnchor("Theme").Focus();}
        }
        pondMini=false;
    }
    IntPtr PondHook(IntPtr hwnd,int message,IntPtr w,IntPtr l,ref bool handled){
        if(!pondOpen)return IntPtr.Zero;
        if(message==2){ClosePond(false);return IntPtr.Zero;}
        if(message!=0x8051)return IntPtr.Zero;
        handled=true;
        switch(w.ToInt32()){
            case 1: ClosePond();break;
            case 2: WindowState=WindowState.Minimized;break;
            case 3: WindowState=WindowState==WindowState.Maximized?WindowState.Normal:WindowState.Maximized;break;
            case 4: if(Mouse.LeftButton==MouseButtonState.Pressed)DragMove();break;
            case 5: ClosePond();Close();break;
            case 6: PondFailed();break;
            case 7: pondReady=true;SetProp(pondHost,"PulsePondReady",new IntPtr(1));ResizePond();break;
        }
        return IntPtr.Zero;
    }
}
}
