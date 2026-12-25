//! Sums, unit conversions and currency.

use crate::settings;
use std::fs;
use std::process::Command;

/// The line to show and the value to copy. `online` is false in tests: every rate is then 2.
pub fn answer(text: &str, online: bool) -> Option<(String, String)> {
    if text.len() > 120 || !text.contains(|c: char| c.is_ascii_digit()) {
        return None;
    }
    if let Some(value) = sum(text).map(short) {
        return Some((format!("= {value} (copied)"), value));
    }
    let (amount, from, to) = quantity(text)?;
    let (value, unit) =
        convert(amount, &from, to.as_deref()).or_else(|| money(amount, &from, to.as_deref(), online))?;
    Some((format!("{text} = {value} {unit} (copied)"), value))
}

/// Decimals that show at least three digits of a small number, and never fewer than `least`.
fn places(v: f64, least: usize) -> usize {
    (2.0 - v.abs().log10().floor()).clamp(least as f64, 20.0) as usize
}

fn short(v: f64) -> String {
    let digits = match v.abs() {
        a if a > 0.0 && a < 1.0 => places(v, 6),
        a if a < 1000.0 => 4,
        _ => 2,
    };
    let text = format!("{:.digits$}", v + 0.0);
    text.trim_end_matches('0').trim_end_matches('.').into()
}

/// Reads 1,250.50 and 1.250,50 alike. One comma before exactly three digits groups thousands.
fn number(text: &str) -> Option<f64> {
    let (commas, dots) = (text.matches(',').count(), text.matches('.').count());
    let grouped = |sep: char| {
        let (first, rest) = text.split_once(sep).unwrap_or_default();
        (1..=3).contains(&first.len()) && first != "0" && rest.split(sep).all(|p| p.len() == 3)
    };
    let comma_first = text.find(',') < text.find('.');
    let plain = match (commas, dots) {
        (0, 0 | 1) => text.into(),
        (0, _) if grouped('.') => text.replace('.', ""),
        (_, 0) if grouped(',') => text.replace(',', ""),
        (_, 1) if comma_first => text.replace(',', ""),
        (1, _) => text.replace('.', "").replace(',', "."),
        _ => return None,
    };
    plain.parse().ok()
}

fn sum(text: &str) -> Option<f64> {
    let mut t = text.trim_end_matches(['=', ' ']).to_lowercase();
    let signs = [
        ("×", "*"),
        ("·", "*"),
        (" x ", " * "),
        ("÷", " / "),
        ("−", " - "),
        ("–", "-"),
        ("**", "^"),
        ("% of ", "% * "),
    ];
    for (from, to) in signs {
        t = t.replace(from, to);
    }
    if let Some((part, whole)) = t.split_once("% off ") {
        t = format!("{whole} - {part}%");
    }
    // Dates, scores and phone numbers (24/12/2026, 9-5, 011-555) are not sums: "-" and "/"
    // count only with spaces around them, unless a clearer sign or a bracket is present.
    if !t.contains(['*', '^', '+', '(']) && !t.contains(" / ") && !t.contains(" - ") {
        return None;
    }
    let mut p = Parser { rest: &t, operators: 0 };
    let (v, _) = p.add()?;
    (p.rest.trim().is_empty() && p.operators > 0 && v.is_finite()).then_some(v)
}

struct Parser<'a> {
    rest: &'a str,
    operators: usize,
}

/// Each step returns the value, and whether it is a bare percentage: 340 + 12% adds 12% of 340.
impl Parser<'_> {
    fn take(&mut self, any: &str) -> Option<char> {
        self.rest = self.rest.trim_start();
        let sign = self.rest.chars().next().filter(|c| any.contains(*c))?;
        self.rest = &self.rest[1..];
        self.operators += "+-*/^".contains(sign) as usize;
        Some(sign)
    }
    fn add(&mut self) -> Option<(f64, bool)> {
        let (mut v, mut percent) = self.multiply()?;
        while let Some(sign) = self.take("+-") {
            let (r, part) = self.multiply()?;
            let r = if part { v * r } else { r };
            (v, percent) = (if sign == '+' { v + r } else { v - r }, false);
        }
        Some((v, percent))
    }
    fn multiply(&mut self) -> Option<(f64, bool)> {
        let (mut v, mut percent) = self.power()?;
        while let Some(sign) = self.take("*/") {
            let r = self.power()?.0;
            (v, percent) = (if sign == '*' { v * r } else { v / r }, false);
        }
        Some((v, percent))
    }
    fn power(&mut self) -> Option<(f64, bool)> {
        if self.take("-").is_some() {
            self.operators -= 1; // "-5" alone is not a sum
            return self.power().map(|(v, percent)| (-v, percent));
        }
        let mut v = self.atom()?;
        if self.take("^").is_some() {
            v = v.powf(self.power()?.0);
        }
        let percent = self.take("%").is_some();
        Some((if percent { v / 100.0 } else { v }, percent))
    }
    fn atom(&mut self) -> Option<f64> {
        if self.take("(").is_some() {
            let v = self.add()?.0;
            return self.take(")").map(|_| v);
        }
        self.rest = self.rest.trim_start();
        let end = self.rest.find(|c: char| !c.is_ascii_digit() && c != '.' && c != ',').unwrap_or(self.rest.len());
        let (digits, rest) = self.rest.split_at(end);
        self.rest = rest;
        number(digits)
    }
}

/// "35,000 ft", "$50", "50 usd to gbp" become amount, unit, wanted unit.
fn quantity(text: &str) -> Option<(f64, String, Option<String>)> {
    let t = text.replace('\u{a0}', " ");
    let split = [" to ", " in ", " → ", " -> "].iter().find_map(|w| t.split_once(w));
    let (t, to) = split.map_or((t.as_str(), None), |(t, to)| (t, Some(to.trim().into())));
    let digit = |c: char| c.is_ascii_digit();
    let (start, end) = (t.find(digit)?, t.rfind(digit)? + 1);
    let (before, after) = (t[..start].trim(), t[end..].trim());
    let unsigned = before.trim_end_matches(['-', '−']);
    let amount = number(&t[start..end])? * if unsigned == before { 1.0 } else { -1.0 };
    let unit = match (unsigned.trim(), after) {
        ("", unit) | (unit, "") if !unit.is_empty() => unit.into(),
        // "$1.5M": keep the size next to the sign.
        (sign, size) if SIZES.iter().any(|s| s.0 == size) => format!("{size} {sign}"),
        _ => return None,
    };
    Some((amount, unit, to))
}

/// Names, group, size in the group's base unit, and what it turns into when nothing is asked for.
type Unit = (&'static str, &'static str, f64, &'static str);
const UNITS: &[Unit] = &[
    ("m|metres|meters|metre|meter", "length", 1.0, "ft"),
    ("ft|feet|foot", "length", 0.3048, "m"),
    ("in|inch|inches", "length", 0.0254, "cm"),
    ("cm", "length", 0.01, "in"),
    ("mm", "length", 0.001, "in"),
    ("yd|yards|yard", "length", 0.9144, "m"),
    ("km", "length", 1000.0, "mi"),
    ("mi|mile|miles", "length", 1609.344, "km"),
    ("nm|nmi", "length", 1852.0, "km"),
    ("kt|kts|knots|knot", "speed", 1.852, "km/h"),
    ("km/h|kmh|kph", "speed", 1.0, "mph"),
    ("mph", "speed", 1.609344, "km/h"),
    ("m/s", "speed", 3.6, "kt"),
    ("fpm|ft/min", "speed", 0.018288, "m/s"),
    ("kg|kgs", "weight", 1.0, "lb"),
    ("lb|lbs|pounds", "weight", 0.45359237, "kg"),
    ("g|grams", "weight", 0.001, "oz"),
    ("oz|ounces", "weight", 0.028349523125, "g"),
    ("l|litres|liters|litre|liter", "volume", 1.0, "gal"),
    ("ml", "volume", 0.001, "fl oz"),
    ("gal|gallons|gallon", "volume", 3.785411784, "L"),
    ("fl oz", "volume", 0.0295735295625, "ml"),
    ("hpa|mbar|mb", "pressure", 1.0, "inHg"),
    ("inhg", "pressure", 33.8638866667, "hPa"),
    ("psi", "pressure", 68.9475729, "bar"),
    ("bar", "pressure", 1000.0, "psi"),
    ("°c|c|celsius", "temperature", 1.8, "°F"),
    ("°f|f|fahrenheit", "temperature", 1.0, "°C"),
];

fn convert(amount: f64, from: &str, to: Option<&str>) -> Option<(String, String)> {
    let find = |name: &str| UNITS.iter().find(|u| u.0.split('|').any(|n| n == name.to_lowercase()));
    let from = find(from)?;
    let name = to.unwrap_or(from.3);
    let to = find(name)?;
    if from.1 != to.1 || from.0 == to.0 {
        return None;
    }
    // Zero degrees Celsius is 32 Fahrenheit; every other scale starts at zero.
    let start = |u: &Unit| if u.0.starts_with("°c") { 32.0 } else { 0.0 };
    let v = (amount * from.2 + start(from) - start(to)) / to.2;
    // Enough digits to use, few enough to read.
    let decimals = if v != 0.0 && v.abs() < 100.0 && from.1 != "temperature" { places(v, 3) } else { 1 };
    let scale = 10f64.powi(decimals as i32);
    // "20 c to f" still shows its degree sign.
    let name = if from.1 == "temperature" { from.3 } else { name };
    Some((short((v * scale).round() / scale), name.into()))
}

const SIZES: [(&str, f64); 6] = [("k", 1e3), ("K", 1e3), ("m", 1e6), ("M", 1e6), ("bn", 1e9), ("B", 1e9)];
const CURRENCIES: &str = "EUR USD GBP CHF JPY CNY AUD CAD NZD SEK NOK DKK PLN CZK HUF RON BGN TRY ILS AED SAR MAD EGP \
    ZAR INR THB SGD HKD KRW IDR MYR PHP VND BRL MXN ARS CLP COP ISK RSD ALL GEL UAH";

fn currency(unit: &str) -> Option<&'static str> {
    Some(match unit.to_lowercase().as_str() {
        "$" | "us$" | "dollar" | "dollars" => "USD",
        "€" | "euro" | "euros" => "EUR",
        "£" => "GBP",
        "¥" => "JPY",
        "₹" => "INR",
        code => CURRENCIES.split(' ').find(|c| c.eq_ignore_ascii_case(code))?,
    })
}

/// Prices turn into the local currency, and local ones into dollars or euros, unless asked otherwise.
fn money(amount: f64, from: &str, to: Option<&str>, online: bool) -> Option<(String, String)> {
    let (size, unit) = from.split_once(' ').unwrap_or(("", from));
    let size = if size.is_empty() { 1.0 } else { SIZES.iter().find(|s| s.0 == size)?.1 };
    let from = currency(unit)?;
    let to = match to {
        Some(to) => currency(to)?,
        None => [settings::get().currency.as_str(), "USD", "EUR"].into_iter().find(|c| *c != from)?,
    };
    if from == to {
        return None;
    }
    let rate = if online { rate(from, to)? } else { 2.0 };
    Some((format!("{:.2}", amount * size * rate), to.into()))
}

/// The day's rate, kept for 12 hours. Only the two currency codes leave the Mac.
fn rate(from: &str, to: &str) -> Option<f64> {
    let folder = settings::home() + "/Library/Caches/option-a";
    let file = format!("{folder}/{from}-{to}");
    let age = fs::metadata(&file).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
    if age.is_some_and(|a| a.as_secs() < 12 * 3600) {
        if let Some(rate) = fs::read_to_string(&file).ok().and_then(|t| t.parse().ok()) {
            return Some(rate);
        }
    }
    let url = format!("https://api.frankfurter.dev/v2/rate/{from}/{to}").to_lowercase();
    let reply = Command::new("/usr/bin/curl").args(["-sf", "--max-time", "3", &url]).output().ok()?;
    let reply = String::from_utf8(reply.stdout).ok()?;
    let rate: f64 =
        reply.split_once("\"rate\":")?.1.split([',', '}']).next()?.trim().parse().ok().filter(|r| *r > 0.0)?;
    let _ = fs::create_dir_all(folder).and_then(|_| fs::write(file, rate.to_string()));
    Some(rate)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(t: &str) -> String {
        answer(t, false).map_or("none".into(), |a| a.1)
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
            ("12÷3", "4"),
            ("12−3", "9"),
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
            ("1 ml to gal", "0.000264"),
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
        assert!(answer("50 USD to CHF", false).unwrap().0.contains("CHF"));
        assert_eq!(value("50 EUR to EUR"), "none");
    }
}
