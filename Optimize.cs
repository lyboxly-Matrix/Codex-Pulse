using System;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Security.Cryptography;

namespace Pulse {
internal class Tuner {
    public string Note="",Backup="";
    public bool Applied,Restored;
    public DateTime AppliedAt;
    public Doctor Final;
    public readonly string FileName;
    static readonly UTF8Encoding Utf=new UTF8Encoding(false,true);
    public Tuner(string home){
        if(!Path.IsPathRooted(home))throw new IOException("路径不可用");
        FileName=Path.GetFullPath(Path.Combine(home,"config.toml"));
    }
    public static string Change(string before){
        var f=Regex.Matches(before,@"(?m)^[ \t]*\[features\][ \t]*(?:#[^\r\n]*)?\r?\n");
        var keys=Regex.Matches(before,@"(?m)^[ \t]*respect_system_proxy[ \t]*=[ \t]*(true|false)[ \t]*(?:#[^\r\n]*)?(?=\r?$)");
        if(f.Count!=1||keys.Count>1||Regex.IsMatch(before,@"(?m)^(?![ \t]*#)[^\r\n]*(""respect_system_proxy""|'respect_system_proxy'|\.respect_system_proxy)|""""""|'''"))return null;
        int start=f[0].Index+f[0].Length;
        if(keys.Count==0){
            if(before.Contains("respect_system_proxy"))return null;
            return before.Insert(start,"respect_system_proxy = true"+(f[0].Value.EndsWith("\r\n")?"\r\n":"\n"));
        }
        var v=keys[0].Groups[1];
        if(v.Index<start||Regex.IsMatch(before.Substring(start,v.Index-start),@"(?m)^\s*\["))return null;
        if(v.Value=="true")return before;
        return before.Remove(v.Index,5).Insert(v.Index,"true");
    }
    static string Hash(byte[] b){using(var sha=SHA256.Create())return BitConverter.ToString(sha.ComputeHash(b)).Replace("-","");}
    void Validate(){
        var f=new FileInfo(FileName);
        if(!f.Exists||f.Length>2000000||(f.Attributes&(FileAttributes.ReparsePoint|FileAttributes.ReadOnly))!=0)throw new IOException("文件不可安全修改");
        for(var p=f.Directory;p!=null;p=p.Parent)
            if((p.Attributes&FileAttributes.ReparsePoint)!=0)throw new IOException("不处理链接目录");
        if(new DriveInfo(Path.GetPathRoot(FileName)).AvailableFreeSpace<16777216)throw new IOException("可用空间不足");
    }
    static bool Same(byte[] a,byte[] b){return a.SequenceEqual(b);}
    internal string Replace(byte[] before,byte[] after,bool restore,Func<bool> valid=null){
        Validate();
        string tag=DateTime.Now.ToString("yyyyMMddHHmmssfff")+"-"+Guid.NewGuid().ToString("N").Substring(0,6);
        string backup=FileName+(restore?".pulse-revert-":".pulse-before-")+tag+"-"+Hash(after)+".bak",tmp=FileName+"."+tag+".tmp";
        using(var file=new FileStream(FileName,FileMode.Open,FileAccess.Read,FileShare.Read|FileShare.Delete)){
            if(!Same(before,File.ReadAllBytes(FileName))||File.Exists(backup))throw new IOException("配置已变化");
            using(var w=new FileStream(tmp,FileMode.CreateNew,FileAccess.Write,FileShare.None)){
                w.Write(after,0,after.Length);w.Flush(true);
            }
            try{
                if(!Same(after,File.ReadAllBytes(tmp))||!Same(before,File.ReadAllBytes(FileName)))throw new IOException("校验失败");
                if(valid!=null&&!valid())throw new OperationCanceledException();
                File.Replace(tmp,FileName,backup);
            }finally{if(File.Exists(tmp)&&Same(after,File.ReadAllBytes(tmp)))File.Delete(tmp);}
        }
        Backup=backup;
        if(!Same(before,File.ReadAllBytes(backup))||!Same(after,File.ReadAllBytes(FileName)))throw new IOException("备份或写入校验失败");
        return backup;
    }
    internal string Restorable(){
        try{
            var f=Directory.GetFiles(Path.GetDirectoryName(FileName),"config.toml.pulse-before-*.bak").OrderByDescending(x=>x).FirstOrDefault();
            if(f==null||!f.EndsWith("-"+Hash(File.ReadAllBytes(FileName))+".bak",StringComparison.Ordinal)||new FileInfo(f).Length>2000000||(File.GetAttributes(f)&FileAttributes.ReparsePoint)!=0)return null;
            string b=Utf.GetString(File.ReadAllBytes(f));
            if(Change(b)!=Utf.GetString(File.ReadAllBytes(FileName)))return null;
            return f;
        }catch{return null;}
    }
    public void Undo(string expected=null){
        string path=Restorable();
        if(expected!=null&&path!=expected)path=null;
        if(path==null){Note="没有可安全撤销的优化，或配置已被其他程序修改。";return;}
        var current=File.ReadAllBytes(FileName);var old=File.ReadAllBytes(path);
        if(!path.EndsWith("-"+Hash(current)+".bak")||Change(Utf.GetString(old))!=Utf.GetString(current))throw new IOException("配置有变化");
        Replace(current,old,true);
        Restored=true;Applied=false;
        Note="已还原原配置。下次完全退出并打开 ChatGPT 后生效。";
    }
    public void Run(Probe p,Func<bool,Doctor> check,Action<string> progress,Func<bool> valid=null){
        Applied=Restored=false;Backup="";AppliedAt=DateTime.MinValue;
        if(p.Restricted){Note="对照请求受限，稍后再试。未改配置。";return;}
        progress("检测当前配置");Final=check(false);
        if(Final.Success==true){Note="官方握手成功，无需更改配置。";return;}
        if(Final.HttpError){Note=Final.Result+"，请先核对账号、服务或网关。未改配置。";return;}
        if(Final.Success!=false){Note="缺少明确的握手结果，未改配置。";return;}
        if(!p.Proxy||!p.Tls.HasValue){Note="系统代理对照未通过，先排查网络入口。未改配置。";return;}
        Validate();
        byte[] original=File.ReadAllBytes(FileName);
        string before=Utf.GetString(original),after=Change(before);
        if(after==null){Note="配置布局无法安全编辑，未改配置。";return;}
        if(after==before){Note="已跟随系统代理，握手仍失败。建议检查代理节点和 WSS 支持。";return;}
        // A single failed handshake followed by one success may just be a
        // transient outage. Alternate baseline and trial before any write.
        for(int round=1;round<=2;round++){
            if(valid!=null&&!valid()){Note="检测取消或网络已变化，未改配置。";return;}
            progress("对照代理握手 "+round+"/2");
            var trial=check(true);
            if(trial.Success!=true||!trial.Hint.Contains("已开启")){Note="代理握手未连续通过，保留原配置。";return;}
            if(round==1){
                if(valid!=null&&!valid()){Note="检测取消或网络已变化，未改配置。";return;}
                progress("再次核对原配置");Final=check(false);
                if(Final.Success!=false||Final.HttpError){Note="原配置已恢复或结果不确定，未改配置。";return;}
            }
        }
        progress("备份并应用");
        try{Replace(original,Utf.GetBytes(after),false,valid);}
        catch(OperationCanceledException){Note="检测取消或网络已变化，未改配置。";return;}
        AppliedAt=DateTime.UtcNow;
        progress("复测新配置");
        try{
            Final=check(false);
            if(Final.Success==true&&Final.Hint.Contains("已开启")&&(valid==null||valid())&&Restorable()==Backup){
                Applied=true;
                Note="已备份并启用系统代理，复测 101。重启 Codex 后观察效果，右键可撤销。";return;
            }
        }catch{}
        Undo(Backup);Note=Restored?"复测未通过或网络有变化，已自动还原原配置。":"配置又发生变化，未覆盖。请检查备份。";
    }
}
}
