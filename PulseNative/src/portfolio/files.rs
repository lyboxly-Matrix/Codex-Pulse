//! Read the existing DPAPI snapshot without modifying it. Where the user
//! selects a new file, store only its protected path under the native profile.
use super::*;
use serde_json::Value;
use std::{
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    ptr,
};
#[repr(C)]
struct Blob {
    size: u32,
    data: *mut u8,
}
#[link(name = "crypt32")]
extern "system" {
    fn CryptUnprotectData(
        input: &Blob,
        desc: usize,
        entropy: usize,
        reserved: usize,
        prompt: usize,
        flags: u32,
        out: &mut Blob,
    ) -> i32;
    fn CryptProtectData(
        input: &Blob,
        desc: usize,
        entropy: usize,
        reserved: usize,
        prompt: usize,
        flags: u32,
        out: &mut Blob,
    ) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn LocalFree(mem: *mut u8) -> *mut u8;
    fn MultiByteToWideChar(
        code: u32,
        flags: u32,
        bytes: *const u8,
        count: i32,
        out: *mut u16,
        size: i32,
    ) -> i32;
}
fn protect(data: &[u8], encrypt: bool) -> Result<Vec<u8>, String> {
    let input = Blob {
        size: data.len() as u32,
        data: data.as_ptr() as *mut u8,
    };
    let mut out = Blob {
        size: 0,
        data: ptr::null_mut(),
    };
    unsafe {
        let ok = if encrypt {
            CryptProtectData(&input, 0, 0, 0, 0, 1, &mut out)
        } else {
            CryptUnprotectData(&input, 0, 0, 0, 0, 1, &mut out)
        };
        if ok == 0 || out.data.is_null() {
            return Err("无法访问本机加密持仓".into());
        }
        let bytes = std::slice::from_raw_parts_mut(out.data, out.size as usize);
        let result = bytes.to_vec();
        bytes.fill(0);
        LocalFree(out.data);
        Ok(result)
    }
}
#[repr(C)]
struct FileDialog {
    size: u32,
    owner: isize,
    instance: isize,
    filter: *const u16,
    custom: usize,
    custom_len: u32,
    index: u32,
    file: *mut u16,
    max: u32,
    file_title: usize,
    title_max: u32,
    initial: usize,
    title: *const u16,
    flags: u32,
    offset: u16,
    extension: u16,
    default_ext: usize,
    user: usize,
    hook: usize,
    template: usize,
    reserved: usize,
    reserved2: u32,
    flags_ex: u32,
}
#[link(name = "comdlg32")]
extern "system" {
    fn GetOpenFileNameW(d: &mut FileDialog) -> i32;
}
pub fn choose() -> Option<String> {
    let title = util::wide("选择复盘或完整资金股份表");
    let filter = util::wide("本地持仓文件\0*.html;*.htm;*.txt;*.csv;*.tsv\0");
    let mut name = vec![0u16; 32768];
    let mut d = FileDialog {
        size: std::mem::size_of::<FileDialog>() as u32,
        title: title.as_ptr(),
        filter: filter.as_ptr(),
        index: 1,
        file: name.as_mut_ptr(),
        max: name.len() as u32,
        flags: 0x1000 | 0x800 | 8 | 4 | 0x80000,
        ..unsafe { std::mem::zeroed() }
    };
    if unsafe { GetOpenFileNameW(&mut d) } == 0 {
        return None;
    }
    String::from_utf16(&name[..name.iter().position(|v| *v == 0)?]).ok()
}
fn setting() -> PathBuf {
    util::home().join("portfolio-source.dpapi")
}
pub fn save_path(book: &Book) -> Result<(), String> {
    if version(&book.path)? != book.revision {
        return Err("持仓来源已变化，请重新核对".into());
    }
    let bytes = protect(book.path.as_bytes(), true)?;
    let dest = setting();
    let temp = dest.with_extension(format!("{}.tmp", std::process::id()));
    let err = |_: std::io::Error| "无法保存持仓来源";
    fs::create_dir_all(util::home()).map_err(err)?;
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temp)
        .map_err(err)?;
    std::io::Write::write_all(&mut f, &bytes).map_err(err)?;
    f.sync_all().map_err(err)?;
    drop(f);
    fs::rename(temp, dest).map_err(err)?;
    Ok(())
}
pub fn restore() -> Result<Option<Book>, String> {
    let choice = setting();
    let custom = choice.exists();
    let path = if custom {
        choice
    } else {
        util::legacy().join("holdings-v1.dpapi")
    };
    if !path.exists() {
        return Ok(None);
    }
    if fs::metadata(&path).map_err(|_| "持仓缓存不可用")?.len() > 4_194_304 {
        return Err("持仓缓存过大".into());
    }
    let encrypted = fs::read(path).map_err(|_| "无法读取持仓缓存")?;
    let mut data = protect(&encrypted, false)?;
    let result = if custom {
        std::str::from_utf8(&data)
            .map_err(|_| "无法读取来源".to_string())
            .and_then(|p| read(p, None))
    } else {
        decode(&data).ok_or_else(|| "无法核对原版持仓，请重新选择来源".into())
    };
    data.fill(0);
    result.map(Some)
}
pub fn decode(bytes: &[u8]) -> Option<Book> {
    let doc: Value = serde_json::from_slice(bytes).ok()?;
    let mut book = Book {
        kind: text(&doc["Kind"]),
        asof: text(&doc["AsOf"]),
        path: text(&doc["FileName"]),
        revision: (
            doc["Revision"].as_u64()?,
            doc["SourceLength"].as_u64().unwrap_or(0),
        ),
        business: ymd(&text(&doc["BusinessDate"])),
        ..Default::default()
    };
    let unreliable = book.revision.1 == 0 && book.kind.starts_with("持仓文件");
    for row in doc["Items"].as_array()? {
        book.items.push(Position {
            code: text(&row["Code"]),
            name: text(&row["Name"]),
            shares: qty(&row["Shares"])?,
            value: money(&row["Value"])?,
            floating: money(&row["Float"])?,
            opened: ymd(&text(&row["Opened"])),
            session: if unreliable {
                None
            } else {
                ymd(&text(&row["SessionDate"]))
            },
            flow: money(&row["Flow"]),
            invested: money(&row["Invested"]),
            opening: qty(&row["OpeningShares"]),
            cash: money(&row["TradeCash"]).unwrap_or(0),
            export: if unreliable {
                None
            } else {
                money(&row["ExportDayProfit"])
            },
            last: text(&row["LastTrade"]),
            provisional: row["Provisional"] == true,
        });
    }
    if book.items.is_empty() != (doc["VerifiedEmpty"] == true) {
        return None;
    }
    book.valid().then_some(book)
}
pub fn version(file: &str) -> Result<(u64, u64), String> {
    if file.starts_with(r"\\") || !Path::new(file).is_absolute() {
        return Err("请选择本地持仓文件".into());
    }
    let meta = fs::metadata(file).map_err(|_| "源文件不可用")?;
    if !meta.is_file() || !(1..=4_194_304).contains(&meta.len()) {
        return Err("文件大小异常".into());
    }
    Ok((meta.last_write_time() + 504911232000000000, meta.len()))
}
pub fn read(file: &str, old: Option<&Book>) -> Result<Book, String> {
    let revision = version(file)?;
    let bytes = fs::read(file).map_err(|_| "无法读取来源文件")?;
    let raw = match std::str::from_utf8(&bytes) {
        Ok(s) => s.trim_start_matches('\u{feff}').to_owned(),
        Err(_) => {
            let mut wide = vec![0u16; bytes.len()];
            let n = unsafe {
                MultiByteToWideChar(
                    936,
                    8,
                    bytes.as_ptr(),
                    bytes.len() as i32,
                    wide.as_mut_ptr(),
                    wide.len() as i32,
                )
            };
            if n <= 0 {
                return Err("无法识别文件编码".into());
            }
            String::from_utf16(&wide[..n as usize]).map_err(|_| "文件编码异常")?
        }
    };
    let mut book = Book {
        path: file.to_owned(),
        revision,
        ..Default::default()
    };
    let html = matches!(
        file.rsplit('.')
            .next()
            .unwrap_or("")
            .to_lowercase()
            .as_str(),
        "html" | "htm"
    );
    if html {
        report(&mut book, &raw).ok_or("无法核对复盘文件与成交记录")?;
    } else {
        table(&mut book, &raw, old).ok_or("持仓表不完整、日期异常或合计不符")?;
    }
    if !book.valid() {
        return Err("请核对代码、名称、股数及市值".into());
    }
    if version(file)? != revision || bytes.len() as u64 != revision.1 {
        return Err("文件仍在写入".into());
    }
    Ok(book)
}
fn text(v: &Value) -> String {
    v.as_str().unwrap_or("").trim().to_owned()
}
fn money(v: &Value) -> Option<i128> {
    if let Some(s) = v.as_str() {
        amount(s)
    } else {
        amount(&v.to_string())
    }
}
fn qty(v: &Value) -> Option<i64> {
    quantity(money(v)?)
}
fn quantity(x: i128) -> Option<i64> {
    if x % ONE == 0 && (0..=i32::MAX as i128).contains(&(x / ONE)) {
        Some((x / ONE) as i64)
    } else {
        None
    }
}
fn report(book: &mut Book, raw: &str) -> Option<()> {
    // Parse one JSON value only, never executable document content.
    let src = raw.split_once("const D=")?.1;
    let doc = serde_json::Deserializer::from_str(src)
        .into_iter::<Value>()
        .next()?
        .ok()?;
    let intraday = doc["newh"].is_object();
    let mut events: Vec<_> = doc["rows"].as_array()?.iter().collect();
    if intraday && doc["extra"].is_array() {
        events.push(&doc["extra"]);
    }
    let cycles = doc["result"].as_array()?;
    let held = doc[if intraday { "newh" } else { "hold" }].as_object()?;
    let closed = held.is_empty()
        && !cycles.is_empty()
        && cycles.iter().all(|c| money(&c[11]) == Some(0))
        && events.iter().any(|e| e[4] == "卖出");
    if held.len() > 300 || held.is_empty() && !closed {
        return None;
    }
    let at = cycles
        .iter()
        .filter(|r| closed || money(&r[11]).is_some_and(|q| q > 0))
        .filter_map(|r| ymd(&text(&r[3])))
        .max()?;
    book.business = Some(at);
    book.asof = date(at);
    book.kind = if intraday {
        "盘中快照"
    } else {
        "复盘快照"
    }
    .into();
    for (code, data) in held {
        let mut cycles = cycles
            .iter()
            .filter(|c| c[0].as_str() == Some(code) && money(&c[11]).is_some_and(|n| n > 0));
        let cycle = cycles.next()?;
        if cycles.next().is_some() || cycle[12].is_null() {
            return None;
        }
        let mut item = Position {
            code: code.clone(),
            name: text(&cycle[1]),
            opened: Some(ymd(&text(&cycle[2]))?),
            session: Some(at),
            shares: qty(&data[0])?,
            value: money(&data[1])?,
            floating: money(&data[2])?,
            provisional: intraday && doc["extra"][2].as_str() == Some(code),
            ..Default::default()
        };
        let (mut net, mut opening, mut flow, mut invested) = (0, item.shares, 0, 0);
        for e in events.iter().filter(|r| r[2].as_str() == Some(code)) {
            let side = match e[4].as_str()? {
                "买入" => 1,
                "卖出" => -1,
                _ => 0,
            };
            let q = if side != 0 { side * qty(&e[6])? } else { 0 };
            if e[13] == cycle[12] {
                net += q;
                flow += money(&e[8])?;
                if side == 1 {
                    invested -= money(&e[8])?;
                }
            }
            if ymd(&text(&e[0])) == Some(at) && side != 0 {
                opening -= q;
                item.cash += money(&e[8])?;
                item.last = item.last.max(text(&e[1]));
            }
        }
        if net != item.shares || opening < 0 {
            return None;
        }
        item.opening = Some(opening);
        item.flow = Some(flow);
        item.invested = Some(invested);
        book.items.push(item);
    }
    Some(())
}
fn csv(raw: &str) -> Option<Vec<Vec<String>>> {
    let sep = if raw.contains('\t') { '\t' } else { ',' };
    let mut src = raw.chars().peekable();
    let mut quoted = false;
    let mut field = String::new();
    let mut row = Vec::new();
    let mut rows = Vec::new();
    while let Some(ch) = src.next() {
        if ch == '"' {
            if quoted && src.peek() == Some(&'"') {
                field.push('"');
                src.next();
            } else {
                quoted = !quoted;
            }
        } else if !quoted && (ch == sep || ch == '\n' || ch == '\r') {
            row.push(field.trim().to_owned());
            field.clear();
            if row.len() > 500 {
                return None;
            }
            if ch != sep {
                if row.iter().any(|c| !c.is_empty()) {
                    rows.push(row);
                }
                row = Vec::new();
            }
        } else {
            field.push(ch)
        }
    }
    if quoted {
        return None;
    }
    row.push(field.trim().to_owned());
    if row.iter().any(|c| !c.is_empty()) {
        rows.push(row);
    }
    Some(rows)
}
const DAYS: &str = "业务日期|交易日期|交易日|持仓日期|数据日期|报表日期|截止日期|截至日期|对账日期";
fn table(book: &mut Book, raw: &str, old: Option<&Book>) -> Option<()> {
    let rows = csv(raw)?;
    let mut src = rows.iter();
    let mut day = None;
    let mut set_day = |s: &str| {
        let n = ymd(s)?;
        if day.is_some_and(|d| d != n) {
            return None;
        }
        day = Some(n);
        Some(())
    };
    let h = loop {
        let r = src.next()?;
        if r.iter()
            .any(|s| matches!(s.as_str(), "证券代码" | "股票代码" | "代码"))
        {
            break r;
        }
        for (i, s) in r.iter().enumerate() {
            let mut pair = s.splitn(2, [':', '：']);
            let key = pair.next()?.trim();
            if DAYS.split('|').any(|d| d == key) {
                let mut val = pair.next().unwrap_or("").trim();
                if val.is_empty() {
                    val = r.get(i + 1)?;
                }
                set_day(val)?;
            }
        }
    };
    let col = |keys: &str| h.iter().position(|c| keys.split('|').any(|k| k == c));
    let code = col("证券代码|股票代码|代码")?;
    let name = col("证券名称|股票名称|名称")?;
    let qty = col("证券数量|持仓数量|股票余额|股份余额|实际数量|参考股数|持股数量|数量")?;
    let value = col("最新市值|证券市值|市值|参考市值")?;
    let pl = col("摊薄浮动盈亏|持仓盈亏|浮动盈亏|盈亏|参考盈亏")?;
    let opened = col("建仓日期|买入日期|首次买入日期");
    let single = col("当日盈亏|今日盈亏|当日参考盈亏");
    let date_col = col(DAYS);
    let (mut zero, mut total) = (false, false);
    let mut seen = std::collections::HashSet::new();
    for row in src {
        if total {
            return None;
        }
        if matches!(row[0].as_str(), "合计" | "总计") {
            total = true;
            if let Some(s) = date_col
                .filter(|n| *n != 0)
                .and_then(|n| row.get(n))
                .filter(|s| !s.is_empty())
            {
                set_day(s)?;
            }
            if let (Some(q), Some(v)) = (row.get(qty), row.get(value)) {
                if ![q, v].iter().any(|s| s.is_empty() || s.as_str() == "--") {
                    let q = quantity(amount(q)?)?;
                    let v = amount(v)?;
                    if q != book.items.iter().map(|s| s.shares).sum::<i64>()
                        || (v - book.items.iter().map(|s| s.value).sum::<i128>()).abs() > ONE / 100
                    {
                        return None;
                    }
                    zero |= q == 0 && v == 0;
                }
            }
            continue;
        }
        if let Some(dc) = date_col {
            set_day(row.get(dc)?)?
        }
        let id = format!("{:0>6}", row.get(code)?.trim_matches(['=', '"', '\'']));
        if !valid_code(&id) || !seen.insert(id.clone()) || row.get(name)?.is_empty() {
            return None;
        }
        let q = quantity(amount(row.get(qty)?)?)?;
        let v = amount(row.get(value)?)?;
        if q == 0 {
            if v != 0 || row.get(pl)? != "--" && amount(row.get(pl)?).is_none() {
                return None;
            }
            zero = true;
            continue;
        }
        let previous = old.and_then(|b| b.items.iter().find(|p| p.code == id));
        let opened = if let Some(n) = opened.filter(|n| row.get(*n).is_none_or(|s| !s.is_empty())) {
            Some(ymd(row.get(n)?)?)
        } else {
            previous.and_then(|p| p.opened)
        };
        let export = if let Some(n) = single {
            match row.get(n)?.as_str() {
                "" | "--" => None,
                x => Some(amount(x)?),
            }
        } else {
            None
        };
        book.items.push(Position {
            code: id,
            name: row[name].clone(),
            shares: q,
            value: v,
            floating: amount(row.get(pl)?)?,
            opened,
            export,
            ..Default::default()
        });
        if book.items.len() > 300 {
            return None;
        }
    }
    if book.items.is_empty() && !zero {
        return None;
    }
    book.business = day;
    book.kind = if day.is_some() {
        "持仓文件"
    } else {
        "持仓文件（修改时间）"
    }
    .into();
    book.asof = date(day.unwrap_or((book.revision.0 / 10_000_000) as i64 - 62_135_596_800));
    for p in &mut book.items {
        p.session = day;
        if let Some(o) = old.and_then(|b| {
            b.items.iter().find(|x| {
                x.code == p.code
                    && x.shares == p.shares
                    && x.opened == p.opened
                    && (x.value - x.floating - p.value + p.floating).abs() < ONE / 50
            })
        }) {
            p.flow = o.flow;
            p.invested = o.invested;
            p.provisional = o.provisional;
            if o.session == day {
                p.opening = o.opening;
                p.cash = o.cash;
                p.last = o.last.clone();
            } else if o.session.is_some() && o.session < day {
                p.opening = Some(p.shares);
            }
        }
    }
    Some(())
}
#[test]
fn table_validation() {
    let header = "业务日期：2025年01月02日\n代码,证券名称,数量,市值,盈亏\n";
    let mut b = Book::default();
    assert!(table(
        &mut b,
        &format!("{header}000001,示例,100,\"1,234.56\",1.23\n合计,,100,1234.56,"),
        None
    )
    .is_some());
    assert!(b.valid());
    assert!(table(
        &mut Book::default(),
        &format!("{header}000001,示例,100,1234.56,1.23\n合计,,110,1234.56,"),
        None
    )
    .is_none());
}
