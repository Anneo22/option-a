//! Sums, unit conversions and currency. Each returns the line to show and the value to copy.

use crate::settings;
use std::process::{Command, Stdio};
use std::time::Duration;

pub struct Answer {
    pub shown: String,
    pub value: String,
}

/// `online`: false in tests, so they never depend on the network.
pub fn answer(text: &str, online: bool) -> Option<Answer> {
    if text.len() > 120 || !text.contains(|c: char| c.is_ascii_digit()) {
        return None;
    }
    if let Some(v) = sum(text) {
        let value = format(v);
        return Some(Answer { shown: format!("= {value} (copied)"), value });
    }
    let (amount, from, to) = quantity(text)?;
    if let Some((v, unit)) = convert(amount, &from, to.as_deref()) {
        let value = format(v);
        return Some(Answer { shown: format!("{text} = {value} {unit} (copied)"), value });
    }
    let (amount, from, to) = money(amount, &from, to.as_deref())?;
    let rate = if online { rate(&from, &to)? } else { 2.0 };
    let value = format!("{:.2}", amount * rate);
    Some(Answer { shown: format!("{text} = {value} {to} (copied)"), value })
}

fn format(v: f64) -> String {
    let digits = if v != 0.0 && v.abs() < 1.0 {
        6
    } else if v.abs() < 1000.0 {
        4
    } else {
        2
    };
    let s = format!("{v:.digits$}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".into()
    } else {
        s.into()
    }
}

/// Reads 1,250.50 and 1.250,50 alike. One comma before exactly three digits groups thousands.
fn number(text: &str) -> Option<f64> {
    let (commas, dots) = (text.matches(',').count(), text.matches('.').count());
    let grouped = |sep: char| {
        let mut parts = text.split(sep);
        let first = parts.next().unwrap_or("");
        !first.is_empty() && first.len() <= 3 && first != "0" && parts.all(|p| p.len() == 3)
    };
    let plain = match (commas, dots) {
        (0, 0) | (0, 1) => text.to_string(),
        (0, _) if grouped('.') => text.replace('.', ""),
        (_, 0) if grouped(',') => text.replace(',', ""),
        (1, 0) => text.replace(',', "."),
        (_, 1) if commas >= 1 && text.rfind(',') < text.rfind('.') => text.replace(',', ""),
        (1, _) if text.rfind('.') < text.rfind(',') => text.replace('.', "").replace(',', "."),
        _ => return None,
    };
    plain.parse().ok()
}

// ---- Sums

fn sum(text: &str) -> Option<f64> {
    let t = text.trim().trim_end_matches('=').trim().to_lowercase();
    let t = t.replace(['×', '·'], "*").replace('÷', "/").replace(['−', '–'], "-").replace("**", "^");
    // "12% of 340", "20% off 80"
    for (word, off) in [("% of ", false), ("% off ", true)] {
        if let Some((a, b)) = t.split_once(word) {
            let (a, b) = (number(a.trim())?, number(b.trim())?);
            return Some(if off { b * (1.0 - a / 100.0) } else { b * a / 100.0 });
        }
    }
    // Dates, scores and phone numbers (24/12/2026, 9-5, 011-555) are not sums: "-" and "/"
    // count only with spaces around them, unless a clearer sign or a bracket is present.
    let clear = t.contains(['*', '^', '+', '(']) || t.contains(" / ") || t.contains(" - ");
    // "3 x 4"
    let t = if t.contains(" x ") {
        t.replace(" x ", " * ")
    } else if clear {
        t
    } else {
        return None;
    };
    let mut p = Parser { s: t.as_bytes(), i: 0, operators: 0 };
    let v = p.add()?;
    p.space();
    (p.i == p.s.len() && p.operators > 0 && v.is_finite()).then_some(v)
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
    operators: usize,
}

impl Parser<'_> {
    fn space(&mut self) {
        while self.s.get(self.i) == Some(&b' ') {
            self.i += 1;
        }
    }
    fn take(&mut self, any: &[u8]) -> Option<u8> {
        self.space();
        let c = *self.s.get(self.i)?;
        any.contains(&c).then(|| {
            self.i += 1;
            c
        })
    }
    fn add(&mut self) -> Option<f64> {
        let mut v = self.multiply()?.0;
        while let Some(op) = self.take(b"+-") {
            self.operators += 1;
            let (r, percent) = self.multiply()?;
            // 340 + 12% means 12% of 340.
            let r = if percent { v * r } else { r };
            v = if op == b'+' { v + r } else { v - r };
        }
        Some(v)
    }
    fn multiply(&mut self) -> Option<(f64, bool)> {
        let (mut v, mut percent) = self.power()?;
        while let Some(op) = self.take(b"*/") {
            self.operators += 1;
            percent = false;
            let r = self.power()?.0;
            v = if op == b'*' { v * r } else { v / r };
        }
        Some((v, percent))
    }
    fn power(&mut self) -> Option<(f64, bool)> {
        if self.take(b"-").is_some() {
            return self.power().map(|(v, p)| (-v, p));
        }
        let mut v = self.atom()?;
        if self.take(b"^").is_some() {
            self.operators += 1;
            v = v.powf(self.power()?.0);
        }
        let percent = self.take(b"%").is_some();
        Some((if percent { v / 100.0 } else { v }, percent))
    }
    fn atom(&mut self) -> Option<f64> {
        if self.take(b"(").is_some() {
            if self.i > 200 {
                return None;
            }
            let v = self.add()?;
            return self.take(b")").map(|_| v);
        }
        self.space();
        let start = self.i;
        while self.s.get(self.i).is_some_and(|c| c.is_ascii_digit() || b".,".contains(c)) {
            self.i += 1;
        }
        number(std::str::from_utf8(&self.s[start..self.i]).ok()?)
    }
}

// ---- Units and money

/// "35,000 ft", "$50", "50 usd to gbp" become amount, unit, wanted unit.
fn quantity(text: &str) -> Option<(f64, String, Option<String>)> {
    let t = text.trim().replace('\u{a0}', " ");
    let (t, to) = [" to ", " in ", " → ", " -> "]
        .iter()
        .find_map(|w| t.split_once(w).map(|(a, b)| (a.trim().to_string(), Some(b.trim().to_string()))))
        .unwrap_or((t.clone(), None));
    let start = t.find(|c: char| c.is_ascii_digit())?;
    let end = t.rfind(|c: char| c.is_ascii_digit())? + 1;
    let (before, after) = (t[..start].trim(), t[end..].trim());
    let (sign, before) = match before.strip_suffix(['-', '−']) {
        Some(b) => (-1.0, b.trim()),
        None => (1.0, before),
    };
    let amount = sign * number(&t[start..end])?;
    let unit = match (before.is_empty(), after.is_empty()) {
        (true, false) => after.to_string(),
        (false, true) => before.to_string(),
        // "$1.5M": keep the size next to the sign.
        (false, false) if SIZES.iter().any(|(s, _)| *s == after) => format!("{after} {before}"),
        _ => return None,
    };
    Some((amount, unit, to))
}

/// Name, group, size in the group's base unit, and what it turns into when nothing is asked for.
const UNITS: &[(&[&str], &str, f64, &str)] = &[
    (&["m", "metres", "meters", "metre", "meter"], "length", 1.0, "ft"),
    (&["ft", "feet", "foot"], "length", 0.3048, "m"),
    (&["in", "inch", "inches"], "length", 0.0254, "cm"),
    (&["cm"], "length", 0.01, "in"),
    (&["mm"], "length", 0.001, "in"),
    (&["yd", "yards", "yard"], "length", 0.9144, "m"),
    (&["km"], "length", 1000.0, "mi"),
    (&["mi", "mile", "miles"], "length", 1609.344, "km"),
    (&["nm", "nmi"], "length", 1852.0, "km"),
    (&["kt", "kts", "knots", "knot"], "speed", 1.852, "km/h"),
    (&["km/h", "kmh", "kph"], "speed", 1.0, "mph"),
    (&["mph"], "speed", 1.609344, "km/h"),
    (&["m/s"], "speed", 3.6, "kt"),
    (&["fpm", "ft/min"], "speed", 0.018288, "m/s"),
    (&["kg", "kgs"], "weight", 1.0, "lb"),
    (&["lb", "lbs", "pounds"], "weight", 0.45359237, "kg"),
    (&["g", "grams"], "weight", 0.001, "oz"),
    (&["oz", "ounces"], "weight", 0.028349523125, "g"),
    (&["l", "litres", "liters", "litre", "liter"], "volume", 1.0, "gal"),
    (&["ml"], "volume", 0.001, "fl oz"),
    (&["gal", "gallons", "gallon"], "volume", 3.785411784, "L"),
    (&["fl oz"], "volume", 0.0295735295625, "ml"),
    (&["hpa", "mbar", "mb"], "pressure", 1.0, "inHg"),
    (&["inhg"], "pressure", 33.8638866667, "hPa"),
    (&["psi"], "pressure", 68.9475729, "bar"),
    (&["bar"], "pressure", 1000.0, "psi"),
];

fn convert(amount: f64, from: &str, to: Option<&str>) -> Option<(f64, String)> {
    let degrees = |u: &str| match u.trim_start_matches('°').to_lowercase().as_str() {
        "c" | "celsius" => Some('C'),
        "f" | "fahrenheit" => Some('F'),
        _ => None,
    };
    if let Some(f) = degrees(from) {
        let t = match to {
            Some(t) => degrees(t)?,
            None if f == 'C' => 'F',
            None => 'C',
        };
        let v = match (f, t) {
            ('C', 'F') => amount * 1.8 + 32.0,
            ('F', 'C') => (amount - 32.0) / 1.8,
            _ => return None,
        };
        return Some(((v * 10.0).round() / 10.0, format!("°{t}")));
    }
    let find = |u: &str| UNITS.iter().find(|x| x.0.contains(&u.to_lowercase().as_str()));
    let f = find(from)?;
    let wanted = to.unwrap_or(f.3);
    let t = find(wanted)?;
    (f.1 == t.1 && f.0 != t.0).then(|| {
        let v = amount * f.2 / t.2;
        // Three decimals below 100, one above: enough to use, short enough to read.
        let scale = if v.abs() < 100.0 { 1000.0 } else { 10.0 };
        ((v * scale).round() / scale, wanted.to_string())
    })
}

const SIZES: &[(&str, f64)] = &[("k", 1e3), ("K", 1e3), ("m", 1e6), ("M", 1e6), ("bn", 1e9), ("B", 1e9)];
const CURRENCIES: &[&str] = &[
    "EUR", "USD", "GBP", "CHF", "JPY", "CNY", "AUD", "CAD", "NZD", "SEK", "NOK", "DKK", "PLN", "CZK", "HUF", "RON",
    "BGN", "TRY", "ILS", "AED", "SAR", "MAD", "EGP", "ZAR", "INR", "THB", "SGD", "HKD", "KRW", "IDR", "MYR", "PHP",
    "VND", "BRL", "MXN", "ARS", "CLP", "COP", "ISK", "RSD", "ALL", "GEL", "UAH",
];

fn currency(unit: &str) -> Option<String> {
    let code = match unit {
        "$" | "US$" => "USD",
        "€" => "EUR",
        "£" => "GBP",
        "¥" => "JPY",
        "₹" => "INR",
        other => {
            let named = match other.to_lowercase().as_str() {
                "dollars" | "dollar" => "USD",
                "euros" | "euro" => "EUR",
                _ => "",
            };
            if named.is_empty() {
                return CURRENCIES.iter().find(|c| c.eq_ignore_ascii_case(other)).map(|c| c.to_string());
            }
            named
        }
    };
    Some(code.into())
}

/// Prices turn into the local currency, and local ones into dollars or euros, unless asked otherwise.
fn money(amount: f64, from: &str, to: Option<&str>) -> Option<(f64, String, String)> {
    let (size, unit) = match from.split_once(' ') {
        Some((s, u)) => (SIZES.iter().find(|(n, _)| *n == s)?.1, u),
        None => (1.0, from),
    };
    let from = currency(unit)?;
    let home = &settings::get().currency;
    let to = match to {
        Some(t) => currency(t)?,
        None if from != *home => home.clone(),
        None if from == "USD" => "EUR".into(),
        None => "USD".into(),
    };
    (from != to).then_some((amount * size, from, to))
}

/// Today's rate, kept for 12 hours. Only the two currency codes leave the Mac.
fn rate(from: &str, to: &str) -> Option<f64> {
    let folder = format!("{}/Library/Caches/option-a", settings::home());
    let file = format!("{folder}/{from}-{to}");
    let fresh = std::fs::metadata(&file)
        .and_then(|m| m.modified())
        .is_ok_and(|t| t.elapsed().is_ok_and(|e| e < Duration::from_secs(12 * 3600)));
    let saved = || std::fs::read_to_string(&file).ok()?.trim().parse::<f64>().ok();
    if fresh {
        if let Some(r) = saved() {
            return Some(r);
        }
    }
    let out = Command::new("/usr/bin/curl")
        .args(["-sf", "--max-time", "3"])
        .arg(format!("https://api.frankfurter.dev/v2/rate/{}/{}", from.to_lowercase(), to.to_lowercase()))
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let body = String::from_utf8_lossy(&out.stdout).into_owned();
    let tail = body.split_once("\"rate\":")?.1;
    let r: f64 = tail.split([',', '}']).next()?.trim().parse().ok()?;
    let _ = std::fs::create_dir_all(&folder);
    let _ = std::fs::write(&file, r.to_string());
    (r > 0.0).then_some(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(t: &str) -> String {
        answer(t, false).map(|a| a.value).unwrap_or_else(|| "none".into())
    }

    #[test]
    fn sums() {
        for (t, v) in [
            ("12% of 340", "40.8"),
            ("20% off 80", "64"),
            ("340 + 12%", "380.8"),
            ("2+2=", "4"),
            ("3 x 4", "12"),
            ("3 × 4", "12"),
            ("(1+2)*3", "9"),
            ("2^10", "1024"),
            ("2 + 3 * 4", "14"),
            ("10 / 4", "2.5"),
            ("100 - 30 - 20", "50"),
            ("-3 + 5", "2"),
            ("1,250.50 + 1", "1251.5"),
            ("1.250,50 + 1", "1251.5"),
            ("12,5 * 2", "25"),
            ("1,000 * 2", "2000"),
            ("0.1 + 0.2", "0.3"),
        ] {
            assert_eq!(value(t), v, "{t}");
        }
    }

    #[test]
    fn not_sums() {
        for t in [
            "24/12/2026",
            "2026-12-24",
            "9-5",
            "1/2",
            "737-800",
            "+39 011 5551234",
            "(011) 555-1234",
            "42",
            "12%",
            "C++ 20",
            "3.14",
            "10:30",
            "1 / 0",
            "2 +",
            "((((",
            "version 2 + 3",
            "192.168.1.1",
        ] {
            assert_eq!(value(t), "none", "{t}");
        }
        assert_eq!(value(&"(".repeat(119)), "none");
    }

    #[test]
    fn units() {
        for (t, v) in [
            ("35,000 ft", "10668"),
            ("10 nm", "18.52"),
            ("250 kt", "463"),
            ("100 lb", "45.359"),
            ("5 km to mi", "3.107"),
            ("72 °F", "22.2"),
            ("-40 F", "-40"),
            ("29.92 inHg", "1013.2"),
            ("6 ft in cm", "182.9"),
            ("20°C", "68"),
        ] {
            assert_eq!(value(t), v, "{t}");
        }
        for t in ["5 kg to ft", "5 apples", "km 5 x", "10 m in kg"] {
            assert_eq!(value(t), "none", "{t}");
        }
    }

    #[test]
    fn currencies() {
        // Tests use a made-up rate of 2.
        for (t, v) in [
            ("$50", "100.00"),
            ("50 USD", "100.00"),
            ("€1.250,50", "2501.00"),
            ("$1.5M", "3000000.00"),
            ("50 usd to gbp", "100.00"),
        ] {
            assert_eq!(value(t), v, "{t}");
        }
        assert!(answer("50 USD to CHF", false).unwrap().shown.contains("CHF"));
        assert_eq!(value("50 EUR to EUR"), "none");
    }
}
