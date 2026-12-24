"""Regenerate the embedded date table with Python 3 and sxtwl 2.0.7.
Each row holds Lunar New Year, leap month (0 = none), lunar month
lengths in order, and the 24 Beijing-time solar term days from January.
"""
from datetime import date, timedelta
from pathlib import Path
import sxtwl

rows = []
for year in range(1900, 2101):
    first = sxtwl.fromLunar(year, 1, 1)
    start = date(year, first.getSolarMonth(), first.getSolarDay())
    leap = sxtwl.getRunMonth(year)
    lengths = []
    for month in range(1, 13):
        lengths.append(sxtwl.getLunarMonthNum(year, month))
        if month == leap:
            lengths.append(sxtwl.getLunarMonthNum(year, month, True))
    terms = []
    for i in range(366):
        day = date(year, 1, 1) + timedelta(days=i)
        if day.year != year:
            break
        item = sxtwl.fromSolar(year, day.month, day.day)
        if item.hasJieQi():
            assert item.getJieQi() == (len(terms) + 1) % 24
            assert day.month == len(terms) // 2 + 1
            terms.append(day.day)
    assert len(terms) == 24
    rows.append(" ".join(map(str, [start, leap, *lengths, *terms])))
Path(__file__).resolve().parents[1].joinpath("CalendarData.txt").write_text(
    "\n".join(rows) + "\n", encoding="ascii"
)
