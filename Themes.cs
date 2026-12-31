using System;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media;

namespace Pulse {
internal enum Skin { Matrix,Gold,Classic,Jade,Prism,Abyss }

internal static class Themes {
    public static readonly Skin[] All=(Skin[])Enum.GetValues(typeof(Skin));
    static readonly string[] labels={"矩阵绿","黑金","经典蓝","青白玉镯","极光琉璃","深海霓光"};
    public static string Title(Skin style){return labels[(int)style];}
    public static Skin Read(string saved){
        foreach(var style in All)
            if(string.Equals(style.ToString(),saved,StringComparison.OrdinalIgnoreCase))return style;
        return Skin.Matrix;
    }
    public static Brush Sample(Skin style){
        switch(style){
            case Skin.Matrix:return MaterialSkin.Stripe("021811 166445 83FFB6 0F4939 031C15");
            case Skin.Gold:return MaterialSkin.Stripe("171717 725333 FFE2A1 A57137 181716");
            case Skin.Classic:return MaterialSkin.Stripe("061B38 164771 86E0FF 2367A0 091729");
            case Skin.Prism:return MaterialSkin.Stripe("AE62D6 715BB1 279ADB F4A9DD");
            case Skin.Abyss:return MaterialSkin.Stripe("1183ED 1B2E68 25214B 9F4AB3");
            default:return new ImageBrush(MaterialSkin.Texture()){Stretch=Stretch.UniformToFill};
        }
    }
}

public partial class PanelWindow {
    void OpenThemes(){
        if(popup!=null)popup.IsOpen=false;
        var anchor=StudioAnchor("Theme");
        var list=new StackPanel();
        var panel=new Border{Background=ColorKit.B("0D211F"),BorderBrush=ColorKit.B("406158"),
            CornerRadius=new CornerRadius(10),Padding=new Thickness(7),BorderThickness=new Thickness(1),Child=list};
        var fly=popup=new Popup{PlacementTarget=anchor,Placement=PlacementMode.Bottom,HorizontalOffset=-90,
            Child=panel,AllowsTransparency=true,StaysOpen=false,PopupAnimation=PopupAnimation.Fade};
        var items=new Button[Themes.All.Length+1];
        foreach(var item in Themes.All){
            Skin choice=item;
            bool selected=skin==choice;
            string label=Themes.Title(choice);
            var line=new DockPanel{Width=170,LastChildFill=true};
            var sample=new Border{Width=44,Height=23,CornerRadius=new CornerRadius(5),
                Background=Themes.Sample(choice),BorderBrush=Glass.Wash(74),BorderThickness=new Thickness(1)};
            line.Children.Add(sample);
            var check=new TextBlock{Text=selected?"\uE73E":"",Foreground=Glass.Accent,
                FontFamily=new FontFamily("Segoe MDL2 Assets"),FontSize=14,VerticalAlignment=VerticalAlignment.Center};
            DockPanel.SetDock(check,Dock.Right);line.Children.Add(check);
            line.Children.Add(new TextBlock{Text=label,Foreground=Glass.Text,FontFamily=new FontFamily("Microsoft YaHei UI"),
                Margin=new Thickness(12,0,0,0),FontWeight=selected?FontWeights.SemiBold:FontWeights.Normal,
                VerticalAlignment=VerticalAlignment.Center,FontSize=13});
            var button=items[(int)choice]=new Button{Style=(Style)root.Resources[typeof(Button)],Content=line,
                Padding=new Thickness(10,5,10,5),Margin=new Thickness(0,1,0,1),
                Background=Glass.Wash((byte)(selected?28:0)),BorderBrush=Glass.Wash((byte)(selected?90:0))};
            button.GotKeyboardFocus+=(s,e)=>button.BorderBrush=Glass.Accent;
            button.LostKeyboardFocus+=(s,e)=>button.BorderBrush=Glass.Wash((byte)(selected?90:0));
            AutomationProperties.SetName(button,label+(selected?"，当前主题":""));
            AutomationProperties.SetAutomationId(button,"Theme"+choice);
            button.Click+=(s,e)=>{fly.IsOpen=false;SwitchTheme(choice);StudioAnchor("Theme").Focus();};
            list.Children.Add(button);
        }
        list.Children.Add(new Border{Height=1,Background=Glass.Wash(50),Margin=new Thickness(9,6,9,6)});
        var pondButton=items[Themes.All.Length]=PondButton();
        pondButton.Click+=(s,e)=>{fly.IsOpen=false;OpenPond();};
        list.Children.Add(pondButton);
        panel.PreviewKeyDown+=(s,e)=>{
            if(e.Key==Key.K&&Keyboard.Modifiers==ModifierKeys.Control){
                if(!e.IsRepeat){fly.IsOpen=false;OpenPond();}
                e.Handled=true;return;
            }
            if(e.Key==Key.Escape){fly.IsOpen=false;anchor.Focus();}
            else if(e.Key==Key.Up||e.Key==Key.Down){
                int i=Array.FindIndex(items,b=>b.IsKeyboardFocusWithin);
                items[(i+(e.Key==Key.Down?1:-1)+items.Length)%items.Length].Focus();
            }else return;
            e.Handled=true;
        };
        fly.Opened+=(s,e)=>items[(int)skin].Focus();
        fly.Closed+=(s,e)=>{if(popup==fly)popup=null;};
        fly.IsOpen=true;
    }
}
}
