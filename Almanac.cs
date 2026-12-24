using System;
using System.IO;
using System.Globalization;
using System.Reflection;
using System.Linq;
using System.Collections.Generic;

namespace Pulse {
internal sealed class Almanac {
    public static readonly DateTime Min=new DateTime(1901,1,1),Max=new DateTime(2100,12,31);
    static readonly string[] terms="小寒 大寒 立春 雨水 惊蛰 春分 清明 谷雨 立夏 小满 芒种 夏至 小暑 大暑 立秋 处暑 白露 秋分 寒露 霜降 立冬 小雪 大雪 冬至".Split(' ');
    static readonly string[] months="正 二 三 四 五 六 七 八 九 十 冬 腊".Split(' ');
    static readonly string[] days="初一 初二 初三 初四 初五 初六 初七 初八 初九 初十 十一 十二 十三 十四 十五 十六 十七 十八 十九 二十 廿一 廿二 廿三 廿四 廿五 廿六 廿七 廿八 廿九 三十".Split(' ');
    static readonly Dictionary<int,string> lunar=new Dictionary<int,string>{
        {101,"春节"},{115,"元宵节"},{202,"龙抬头"},{505,"端午节"},{707,"七夕"},{715,"中元节"},
        {815,"中秋节"},{909,"重阳节"},{1208,"腊八节"}};
    static readonly Dictionary<int,string> solar=new Dictionary<int,string>{
        {101,"元旦"},{214,"情人节"},{308,"妇女节"},{312,"植树节"},{501,"劳动节"},{504,"青年节"},
        {601,"儿童节"},{701,"建党节"},{801,"建军节"},{910,"教师节"},{1001,"国庆节"},{1225,"圣诞节"}};
    sealed class Year {
        public DateTime NewYear;
        public int Leap;
        public int[] Lengths,Terms;
    }
    static readonly Dictionary<int,Year> years=new Dictionary<int,Year>();
    static Almanac(){
        using(var reader=new StreamReader(Assembly.GetExecutingAssembly().GetManifestResourceStream("CalendarData.txt"))){
            string row;
            while((row=reader.ReadLine())!=null){
                var parts=row.Split(' ');
                var start=DateTime.ParseExact(parts[0],"yyyy-MM-dd",CultureInfo.InvariantCulture);
                var numbers=parts.Skip(1).Select(n=>int.Parse(n,CultureInfo.InvariantCulture)).ToArray();
                years.Add(start.Year,new Year{NewYear=start,Leap=numbers[0],Lengths=numbers.Skip(1).Take(numbers.Length-25).ToArray(),Terms=numbers.Skip(numbers.Length-24).ToArray()});
            }
        }
    }
    public readonly string YearName,MonthName,DayName,Term,Festival,Label;
    public readonly int YearNumber,Month,Day;
    public readonly bool IsLeap;
    public Almanac(DateTime date){
        date=date.Date;
        if(date<Min||date>Max)throw new ArgumentOutOfRangeException("date");
        var current=years[date.Year];
        YearNumber=date<current.NewYear?date.Year-1:date.Year;
        var y=years[YearNumber];
        int offset=(date-y.NewYear).Days,index=0;
        while(offset>=y.Lengths[index])offset-=y.Lengths[index++];
        Day=offset+1;
        IsLeap=y.Leap!=0&&index==y.Leap;
        Month=index+1-(y.Leap!=0&&index>=y.Leap?1:0);
        int cycle=YearNumber-4;
        YearName="甲乙丙丁戊己庚辛壬癸"[cycle%10].ToString()+"子丑寅卯辰巳午未申酉戌亥"[cycle%12]+"鼠牛虎兔龙蛇马羊猴鸡狗猪"[cycle%12]+"年";
        MonthName=(IsLeap?"闰":"")+months[Month-1]+"月";
        DayName=days[Day-1];
        int t=(date.Month-1)*2;
        Term=date.Day==current.Terms[t]?terms[t]:date.Day==current.Terms[t+1]?terms[t+1]:"";
        string a,b;
        solar.TryGetValue(date.Month*100+date.Day,out a);
        lunar.TryGetValue(Month*100+Day,out b);
        if(IsLeap)b=null;
        if(index==y.Lengths.Length-1&&Day==y.Lengths[index])b="除夕";
        Festival=String.Join(" · ",new[]{b,a,Term}.Where(s=>!String.IsNullOrEmpty(s)));
        Label=b??a??(Term!=""?Term:Day==1?MonthName:DayName);
    }
}
}
