using System;
using System.Collections.Generic;
using System.IO;
using System.Reflection;
using System.Text.RegularExpressions;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Markup;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Media.Effects;

namespace Pulse {
// Map the existing shared layout's swatches, preserving opacity and all financial gain/loss colours.
internal static class GoldSkin {
    public static bool Enabled;
    static readonly Dictionary<string,string> tones=new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase);
    static void Group(string tone,string swatches){
        foreach(var s in swatches.Split(' '))tones.Add(s,tone);
    }
    static GoldSkin(){
        Group("0E0F11","060F0E 061212 061512 051817 051917 071714 030C0A 011312");
        Group("121315","021312 041311 041B1C 061210 061411 071210 071715 071912 031614 031613 051B19 081C19");
        Group("1B1B1C","061415 071B1B 08160D 09211D 0A1B18 0A2222 0B1F1E 0D211F 0D241F 0B2824 0C2B27 0C241F 0C2722 0D2722 12232D");
        Group("272522","153A40 1B3342 0A2420 0C2821 112F29 142E21 14302E 143921 163D36 19342D 1C4138 1D3832 1E352F 1F352F 143F36 123A30 061D1A");
        Group("1A1106","09211F 031708 041512 051815 08201A");
        Group("39352D","183633 1D3B36 203F39 22463E 23342F 23463E 235836 26473F 28433D 28473F 28493E 2C4B37 15503E 234440 174738 1D4039 26423A");
        Group("5D4D36","277672 284D47 28564C 286852 326256 32695B 406158 235047 326C58 447B6B 265447 2A4D45 306553 34564D 1B594E");
        Group("91754C","0C633D 39A860 427567 4FC39F 3A7390 748D7A");
        Group("ABA397","789F94 799D99 849398 84AE91 85ACA4 87ADA5 88AD9F 8AB0A7 8BA6A2 8FA99A 8FB59E 90B6C3 98B9A1 99B9B1 99BCA4 A0B7BF A0B9AB 809990 85AFA3 8FB3AB 96B6AE 98ADB0 99AFB3 9CB3B7");
        Group("C3BAAC","8FC7B4 9DBFB6 9FC7BE A1C3BA A3C6BB A5C3AD A9CDC0 ABCAD4 ACC5B3 ACCBD7 ADCDC4 ADD1C4 B2CAC4 9CC0B8 9DC8BB A0BFB7 AAC5C4 ABC4CA B0CCC3 B4CCC6 BADBD3 BBDBD1 95BAC2 9ABEB4 A1BFB8 A1C5C8 A3B8BA A3BBBE A4BABA ACC0C1 AEC6C5");
        Group("E2D9CA","C1DCD2 C1DFD6 C5E6DD C7E1CE C8E0D7 CDE7DF D0E9D7 D1F9DD C6E3DB C9E1DA CEE3DF D1F4E9 D2EFE4 D4F4E9 D5F7EF DBFFF5 ACDECE B3D4CB B6D3D8 BDD1D1 C1D3D1 C2DAD3 C3D9D5 C3E3E9 C9DEDB D4E8E3 D4EBE4");
        Group("F8F4EC","DBFFE2 DEF5ED DEF6E4 E0FFDF E6FFEB E9F2FC EAFFF6 EDFFF8 F0FFF5 E1FAF4 E1FFF7 E2FFF6 EDFFF9 F0FFF9 F0FFFC F2FFF8 E6FAF3 E8F6F1 EBF7F5 F1FAF8 F2FAF9");
        Group("AC7E3D","00DABB 04C294 18DC95 21BB9C 2AC7C3 2ACDEA 2EF2DC 33D6AC 3EDFB7 4ABF99 4BDCEE 36C7BB 37DEDD 32D59C");
        Group("DCAD62","26FF83 31FDB3 32F1BD 35F0C0 36DDB2 3FE6E3 42FFAC 44FFAC 46C7C8 54EBED 55FFBC 56FF92 57C5AC 5DDDB9 65EC89 68E596 6CD5D0 6FD2D4 7CF757 34FFAA 35F9AD 3DFCC9 3FCEA6 43DCA6 3EDEB2 78FAD1");
        Group("ECC781","58F4D2 61E5C7 7BFFE3 5FF0CC 55EAC6 62DBC3 45EFCC 79FFF2 1AF3BC 58F3CE 59EAC2 5BFABC 61FF87 63FF8D 64FFAB 65ECDF 67EFB7 72F4C3 72F7CB 75F6A2 76FBAC 7AF5D9 7BF7AB 7EF5D3 86DDBD 8BECC4 8CF99A 8CFFBE 95FFCC 95FFD0 9BD3CF A1FFBC A9FAC6 85FFB8 93DAC6 B3FFE1 89DFBF 8DECC4 92FFD3 93F0D4 95F5CF 9BFED4 A5D8CB");
        Group("FFDE9A","56FF76 72FFAC 96FF95 9FFFE1 A1FFBE A6FF79 A9FFDA AAFFCF B5EADB B5FFE0 B9E389 C0DB9F C9F38A B1FF86 B5FF92 CEFFEA");
        Group("FFF1C9","70F5B9 B5FF9F C4FF75 C5FFEC CBFFE8 CCFFF1 E8FFF5 EBFFE6 F1FFF8 D2FFF5");
        Group("FFAA62","FFCA62 FFD16C FCC76D");
        Group("D4BC92","6DE7F7 FFDD83");
        // Keep forecast values neutral. Reserve the accent colours for decisions and warnings.
        Group("C3BAAC","88CBE3 9CCADB C5EDFF");
        Group("F2EDE3","8BDAFF A4EBE4");
        Group("918B81","748F91");
        Group("D6CDBE","83EDE1 93D7FF");
        Group("EDD4A1","FFE18B");
        Group("BFD6B9","82FFBE");
        Group("F6AB83","FFAD86 FFD080");
        Group("E8C88B","ACE1CD");
        Group("FFDB8A","F1C87E");Group("D9D3C0","66E3C1");Group("C59675","8EBFFF");
    }
    // Shared semantic colours for the ice blue theme. Unmapped warnings and price moves stay intact.
    static readonly Dictionary<string,string> ice=new Dictionary<string,string>{
        {"0E0F11","091421"},{"121315","0D1C2D"},{"1B1B1C","13273D"},{"272522","18344D"},{"1A1106","071927"},
        {"39352D","28445C"},{"5D4D36","325D7F"},{"91754C","5488AE"},{"ABA397","A2BBD1"},{"C3BAAC","B7CEE4"},
        {"E2D9CA","D5E7F7"},{"F8F4EC","F0F7FF"},{"AC7E3D","52A9EC"},{"DCAD62","71C8FF"},{"ECC781","93DAFF"},
        {"FFDE9A","AFE6FF"},{"FFF1C9","D6F4FF"},{"F2EDE3","CAE8FF"},{"918B81","89A9C6"},{"D6CDBE","95D7FF"}
    };
    public static string Map(string hex){
        if(!Enabled&&ColorKit.Matrix&&!MaterialSkin.Active&&!StudioSkin.Active)return hex;
        string tone;
        int offset=hex.Length==8?2:0;
        string rgb=hex.Substring(offset);
        tones.TryGetValue(rgb,out tone);
        if(StudioSkin.Active)return hex.Substring(0,offset)+StudioSkin.Map(rgb,tone);
        if(MaterialSkin.Active)return hex.Substring(0,offset)+MaterialSkin.Map(rgb,tone);
        if(tone==null)return hex;
        if(!Enabled&&!ice.TryGetValue(tone,out tone))return hex;
        return hex.Substring(0,offset)+tone;
    }
    public static Grid Load(string file){
        using(var s=Assembly.GetExecutingAssembly().GetManifestResourceStream(file)){
            if(!Enabled&&ColorKit.Matrix&&!MaterialSkin.Active&&!StudioSkin.Active)return (Grid)XamlReader.Load(s);
            using(var reader=new StreamReader(s)){
                string xml=Regex.Replace(reader.ReadToEnd(),@"#([A-Fa-f0-9]{6}(?:[A-Fa-f0-9]{2})?)\b",m=>"#"+Map(m.Groups[1].Value));
                return (Grid)XamlReader.Parse(xml);
            }
        }
    }
    // Static textures are generated only on the first use of this skin.
    static class Materials {
        public static readonly BitmapSource Face=Dial(false),Neutral=Dial(true),Grain=BrushMarks();
        public static readonly Brush Metal=Surface("FFEBC1 966428 E4B361 FFE7AE F4CC81 B07D3B E0B879",35,true);
        public static readonly Brush Satin=Surface("403E39 2B2926 1E1D1D 272521",90,true);
        public static readonly Brush Edge=Stripe("FFF2BF A87B3B 53371D 916537 FFEAC0",67);
        public static readonly Brush Rim=Stripe("CEAB6F 56432A 2D2922 463B2C 977545",26);
    }
    static byte Clamp(double v){return (byte)Math.Min(255,Math.Max(0,v));}
    static BitmapSource Dial(bool neutral){
        const int n=200;
        var px=new byte[n*n*4];
        var random=new Random(245);
        for(int j=0;j<n;j++)for(int i=0;i<n;i++){
            double x=(i+.5)*2/n-1,y=(j+.5)*2/n-1,r=Math.Sqrt(x*x+y*y);
            if(r>1)continue;
            int k=(j*n+i)*4;
            double a=Math.Atan2(y,x),light=-(x*.56+y*.83),grain=random.NextDouble()-.5;
            double b,g,red;
            if(r<.82){
                double v=25+light*10+Math.Sin(380*r)*2+grain*6+7*Math.Cos(2*a+1.4)*r;
                v+=16*Math.Exp(-12*(x*x+(y+.65)*(y+.65)));
                v-=18*Math.Pow(r/.82,10);
                if(r>.71&&r<.77&&Math.Cos(a*48)>.73)v+=49;
                red=v+3;g=v+2;b=v+1;
            }else{
                double p=Math.Pow(Math.Abs(Math.Cos(a-.76)),14);
                double reflection=.49+.18*Math.Sin(5*a-.7)+.38*p+.15*Math.Sin(2*a)+.15*light;
                double bevel=r<.845?.21:r<.873?.65-.54*light:r<.925?1:r<.951?.56:r<.99?.79+.55*light:.34;
                double f=reflection*bevel+.035*Math.Sin(400*r)+grain*.065;
                red=320*f+13;g=238*f+6+Math.Max(0,f-.7)*97;b=118*f+5+Math.Max(0,f-.63)*279;
                if(neutral){red=red*.57;g=red*.95;b=red*.86;}
            }
            px[k]=Clamp(b);px[k+1]=Clamp(g);px[k+2]=Clamp(red);px[k+3]=Clamp((1-r)*255*n/2);
        }
        var img=BitmapSource.Create(n,n,96,96,PixelFormats.Bgra32,null,px,n*4);img.Freeze();return img;
    }
    static BitmapSource BrushMarks(){
        const int w=384,h=192;
        var rng=new Random(7);var data=new byte[w*h*4];
        for(int y=0;y<h;y++){
            double line=rng.NextDouble()-.5;
            for(int x=0;x<w;x++){
                int k=(y*w+x)*4;
                double v=line*13+(rng.NextDouble()-.5)*9;
                data[k]=data[k+1]=data[k+2]=(byte)(v>0?255:0);
                data[k+3]=Clamp(Math.Abs(v)*(v>0?1.25:3));
            }
        }
        var img=BitmapSource.Create(w,h,96,96,PixelFormats.Bgra32,null,data,w*4);img.Freeze();return img;
    }
    static Brush Stripe(string colors,double angle){
        var stops=colors.Split(' ');
        var g=new LinearGradientBrush{StartPoint=new Point(0,0),EndPoint=new Point(Math.Cos(angle*Math.PI/180),Math.Sin(angle*Math.PI/180))};
        for(int i=0;i<stops.Length;i++)g.GradientStops.Add(new GradientStop(ColorKit.B(stops[i]).Color,(double)i/(stops.Length-1)));
        g.Freeze();return g;
    }
    static Brush Surface(string stops,double angle,bool bright){
        var drawing=new DrawingGroup();
        using(var c=drawing.Open()){
            var area=new Rect(0,0,1,1);
            c.DrawRectangle(Stripe(stops,angle),null,area);
            var texture=new ImageBrush(Materials.Grain){TileMode=TileMode.FlipXY,ViewportUnits=BrushMappingMode.Absolute,
                Viewport=new Rect(0,0,.5,1),Opacity=bright?1:.43};
            c.DrawRectangle(texture,null,area);
        }
        var result=new DrawingBrush(drawing){Stretch=Stretch.Fill};result.Freeze();return result;
    }
    public static void Finish(Grid root){
        var title=(Border)root.FindName("FrameTop");
        title.Background=Surface("2D2C2A 1D1D1E 141517 19191A",90,false);
        title.BorderBrush=Materials.Rim;
        var stats=(Border)root.FindName("MetalStats");
        stats.Background=Surface("292824 1A1A1A 151618 191A1B",38,true);
        stats.BorderBrush=Materials.Rim;
        foreach(var name in new[]{"Optimize","Test","MarketSwitch","WeatherSwitch","StockSwitch"}){
            var button=(Button)root.FindName(name);
            bool primary=name=="Optimize";
            button.Background=primary?Materials.Metal:Materials.Satin;
            button.BorderBrush=primary?Materials.Edge:Materials.Rim;
            button.Foreground=ColorKit.B(primary?"211504":"F2D9A6");
            button.Effect=null;
            button.Tag="Metal";
        }
        ((TextBlock)root.FindName("ThemeText")).Text="黑金";
    }
    public static void Trim(Grid ui,string panel,string action){
        if(MaterialSkin.Active){MaterialSkin.Trim(ui,panel,action);return;}
        if(!Enabled)return;
        if(panel!=null){
            var body=(Border)ui.FindName(panel);
            body.Background=Materials.Satin;
            body.BorderBrush=Materials.Rim;
        }
        var button=(Button)ui.FindName(action);
        button.Background=Materials.Satin;
        button.BorderBrush=Materials.Rim;
        button.Foreground=ColorKit.B("FFE0A4");
    }
    // Display the photos through a warm luminance palette. One byte per pixel,
    // computed once on a photo change, never during animation or a forecast tick.
    static BitmapPalette landscape;
    public static BitmapSource WeatherPhoto(BitmapSource photo){
        if(!Enabled)return photo;
        if(landscape==null){
            var colors=new List<Color>(256);
            for(int i=0;i<256;i++){
                double v=i/255.0;
                colors.Add(Color.FromRgb(Clamp(10+245*v+17*Math.Sin(Math.PI*v)),
                    Clamp(11+235*v),Clamp(14+205*v-16*Math.Sin(Math.PI*v))));
            }
            landscape=new BitmapPalette(colors);
        }
        var gray=new FormatConvertedBitmap(photo,PixelFormats.Gray8,null,0);
        int w=gray.PixelWidth,h=gray.PixelHeight;
        byte[] samples=new byte[w*h];
        gray.CopyPixels(samples,w,0);
        var result=BitmapSource.Create(w,h,photo.DpiX,photo.DpiY,PixelFormats.Indexed8,landscape,samples,w);
        result.Freeze();return result;
    }
    [System.Runtime.InteropServices.DllImport("user32.dll")]
    static extern bool DestroyIcon(IntPtr handle);
    public static System.Drawing.Icon AppIcon(){
        var ink=MaterialSkin.Active?MaterialSkin.Highlight:Color.FromRgb(255,226,152);
        var back=MaterialSkin.Active?MaterialSkin.CaptionBase:Colors.Black;
        using(var bmp=new System.Drawing.Bitmap(64,64))
        using(var g=System.Drawing.Graphics.FromImage(bmp))
        using(var fill=new System.Drawing.SolidBrush(System.Drawing.Color.FromArgb(back.R,back.G,back.B)))
        using(var pen=new System.Drawing.Pen(System.Drawing.Color.FromArgb(ink.R,ink.G,ink.B),4)){
            g.SmoothingMode=System.Drawing.Drawing2D.SmoothingMode.AntiAlias;
            g.FillEllipse(fill,3,3,58,58);
            g.DrawEllipse(pen,5,5,54,54);
            pen.StartCap=pen.EndCap=System.Drawing.Drawing2D.LineCap.Round;
            g.DrawBeziers(pen,new[]{new System.Drawing.Point(3,34),new System.Drawing.Point(16,35),new System.Drawing.Point(24,3),
                new System.Drawing.Point(31,31),new System.Drawing.Point(37,57),new System.Drawing.Point(49,28),new System.Drawing.Point(61,29)});
            var handle=bmp.GetHicon();
            try{using(var icon=System.Drawing.Icon.FromHandle(handle))return (System.Drawing.Icon)icon.Clone();}
            finally{DestroyIcon(handle);}
        }
    }
    public static void DrawDial(DrawingContext c,Point center,double radius,bool neutral){
        c.DrawEllipse(ColorKit.B("BA000000"),null,new Point(center.X+.6,center.Y+1.6),radius+.9,radius+.9);
        c.DrawImage(neutral?Materials.Neutral:Materials.Face,new Rect(center.X-radius,center.Y-radius,2*radius,2*radius));
    }
    public static Brush Metal{get{return Materials.Metal;}}
}
}
