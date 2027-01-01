use std::sync::OnceLock;
pub const HEIGHT: i32 = 548;
#[derive(Clone, Copy)]
pub struct Day {
    pub date: u32,
    pub month: &'static str,
    pub lunar: &'static str,
    pub holiday: &'static str,
    pub off: bool,
}
fn table() -> &'static [Day] {
    static DATA: OnceLock<Vec<Day>> = OnceLock::new();
    DATA.get_or_init(|| {
        include_str!("calendar.csv")
            .lines()
            .map(|line| {
                let mut f = line.split(',');
                Day {
                    date: f.next().unwrap().parse().unwrap(),
                    month: f.next().unwrap(),
                    lunar: f.next().unwrap(),
                    holiday: f.next().unwrap(),
                    off: f.next() == Some("1"),
                }
            })
            .collect()
    })
}
pub fn days_in_month(y: u16, m: u16) -> usize {
    match m {
        2 if y % 400 == 0 || y % 4 == 0 && y % 100 != 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
pub fn month(y: u16, m: u16) -> &'static [Day] {
    let data = table();
    let key = y as u32 * 10000 + m as u32 * 100 + 1;
    let Ok(start) = data.binary_search_by_key(&key, |d| d.date) else {
        return &[];
    };
    data.get(start..start + days_in_month(y, m))
        .unwrap_or_default()
}
pub fn offset(day: u16, weekday: u16) -> usize {
    (weekday as usize + 35 - day as usize) % 7
}
pub struct Break {
    pub name: &'static str,
    pub date: u32,
    pub duration: usize,
    pub remaining: usize,
}
pub fn next(today: u32) -> Option<Break> {
    let days = table();
    let now = days.binary_search_by_key(&today, |d| d.date).ok()?;
    for start in now + 1..days.len() {
        if !days[start].off || days[start - 1].off {
            continue;
        }
        let duration = days[start..].iter().take_while(|d| d.off).count();
        if duration < 3 {
            continue;
        }
        let run = &days[start..start + duration];
        let contains = |s: &str| run.iter().any(|d| d.holiday == s);
        let name = if contains("春節") {
            "春節"
        } else if contains("清明節") {
            "清明"
        } else {
            run.iter()
                .map(|d| d.holiday)
                .find(|n| !n.is_empty() && *n != "補假")
                .unwrap_or("假期")
        };
        return Some(Break {
            name,
            date: days[start].date,
            duration,
            remaining: start - now,
        });
    }
    None
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layout() {
        assert_eq!(offset(1, 5), 4);
        assert_eq!(offset(31, 0), 4);
        assert_eq!(offset(1, 0), 6);
        assert_eq!(month(2027, 2).len(), 28);
        assert_eq!(days_in_month(2028, 2), 29);
        assert!(month(2028, 1).is_empty());
        for year in 2026..=2027 {
            for m in 1..=12 {
                for (i, d) in month(year, m).iter().enumerate() {
                    assert_eq!(d.date % 100, i as u32 + 1);
                    assert!(!d.lunar.is_empty());
                }
            }
        }
    }
    #[test]
    fn lunar_and_holidays() {
        let d = month(2027, 2)[5];
        assert_eq!((d.month, d.lunar, d.holiday), ("正月", "初一", "春節"));
        assert_eq!(month(2027, 2)[8].holiday, "補假");
        assert!(!month(2027, 9)[2].off);
    }
    #[test]
    fn countdown() {
        let b = next(20270101).unwrap();
        assert_eq!(
            (b.name, b.date, b.duration, b.remaining),
            ("春節", 20270204, 7, 34)
        );
        assert_eq!(next(20261231).unwrap().remaining, 1);
        assert_eq!(next(20270205).unwrap().date, 20270227);
        assert_eq!(next(20271230).unwrap().duration, 3);
        assert!(next(20271231).is_none());
    }
}
