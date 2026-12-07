//! Weather from Open-Meteo, after a yes every time (weather.py). Free, no account or
//! key. Only the town name (to find it), then its rounded position, leave this PC.
//! The answer is spoken from the numbers here; the chat model is not needed.

use once_cell::sync::Lazy;
use parking_lot::Mutex;
use serde_json::Value;
use std::collections::HashMap;

const GEOCODE_URL: &str = "https://geocoding-api.open-meteo.com/v1/search";
const FORECAST_URL: &str = "https://api.open-meteo.com/v1/forecast";
const HOSTS: &[&str] = &["geocoding-api.open-meteo.com", "api.open-meteo.com"];

fn code_words(code: &Value) -> &'static str {
    match code.as_f64().map(|c| c as i64) {
        Some(0) => "clear", Some(1) => "mostly clear", Some(2) => "partly cloudy", Some(3) => "cloudy",
        Some(45) => "foggy", Some(48) => "foggy with frost",
        Some(51) => "light drizzle", Some(53) => "drizzle", Some(55) => "heavy drizzle", Some(56) | Some(57) => "freezing drizzle",
        Some(61) => "light rain", Some(63) => "rain", Some(65) => "heavy rain", Some(66) | Some(67) => "freezing rain",
        Some(71) => "light snow", Some(73) => "snow", Some(75) => "heavy snow", Some(77) => "snow grains",
        Some(80) => "light showers", Some(81) => "showers", Some(82) => "heavy showers",
        Some(85) => "snow showers", Some(86) => "heavy snow showers",
        Some(95) => "thunderstorms", Some(96) | Some(99) => "thunderstorms with hail",
        _ => "",
    }
}

pub fn clean_place(text: &str) -> Result<String, String> {
    let place = text.replace('?', " ").split_whitespace().collect::<Vec<_>>().join(" ");
    let place = place.trim_matches(|c| " .,".contains(c)).to_string();
    if place.is_empty() || place.chars().count() > 60 || !place.chars().any(char::is_alphabetic) {
        return Err("Say a town or city, such as Leeds or Milan.".into());
    }
    Ok(place)
}

fn get(url: &str) -> Result<Value, String> {
    let parsed = url::Url::parse(url).map_err(|_| "The weather only talks to Open-Meteo.")?;
    if parsed.scheme() != "https" || !HOSTS.contains(&parsed.host_str().unwrap_or("")) || !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("The weather only talks to Open-Meteo.".into());
    }
    let resp = ureq::get(url)
        .set("Accept", "application/json")
        .set("User-Agent", "BabySitter")
        .timeout(std::time::Duration::from_secs(8))
        .call()
        .map_err(|_| "Open-Meteo did not answer. Try again in a minute.")?;
    let v: Value = resp.into_json().map_err(|_| "The weather answer could not be read.")?;
    if !v.is_object() {
        return Err("The weather answer could not be read.".into());
    }
    Ok(v)
}

// A town does not move: once found, only its rounded position is sent again.
static FOUND: Lazy<Mutex<HashMap<String, (String, f64, f64)>>> = Lazy::new(|| Mutex::new(HashMap::new()));

fn find_place(place: &str) -> Result<(String, f64, f64), String> {
    let clean = clean_place(place)?;
    let key = clean.to_lowercase();
    if let Some(f) = FOUND.lock().get(&key) {
        return Ok(f.clone());
    }
    let mut u = url::Url::parse(GEOCODE_URL).unwrap();
    u.query_pairs_mut().append_pair("name", &clean).append_pair("count", "1").append_pair("language", "en").append_pair("format", "json");
    let payload = get(u.as_str())?;
    let first = payload.get("results").and_then(|r| r.as_array()).and_then(|r| r.first()).filter(|f| f.is_object());
    let nowhere = || format!("I couldn't find a place called {clean}.");
    let first = first.ok_or_else(nowhere)?;
    let (lat, lon) = (first.get("latitude").and_then(Value::as_f64).ok_or_else(nowhere)?, first.get("longitude").and_then(Value::as_f64).ok_or_else(nowhere)?);
    let name = first.get("name").and_then(Value::as_str).filter(|n| !n.is_empty()).unwrap_or(&clean).to_string();
    let found = (name, lat, lon);
    FOUND.lock().insert(key, found.clone());
    Ok(found)
}

fn forecast_url(lat: f64, lon: f64, fahrenheit: bool) -> String {
    let mut u = url::Url::parse(FORECAST_URL).unwrap();
    {
        let mut q = u.query_pairs_mut();
        // Two decimals is about a kilometre: enough for the weather, no closer.
        q.append_pair("latitude", &format!("{lat:.2}"))
            .append_pair("longitude", &format!("{lon:.2}"))
            .append_pair("current", "temperature_2m,weather_code,wind_speed_10m")
            .append_pair("daily", "temperature_2m_max,temperature_2m_min,precipitation_probability_max,weather_code")
            .append_pair("forecast_days", "2")
            .append_pair("timezone", "auto");
        if fahrenheit {
            q.append_pair("temperature_unit", "fahrenheit").append_pair("wind_speed_unit", "mph");
        }
    }
    u.to_string()
}

/// Python's round(): halves go to the even number.
pub fn py_round(x: f64) -> i64 {
    let r = x.round();
    if (x - x.trunc()).abs() == 0.5 && (r as i64) % 2 != 0 { (r - x.signum()) as i64 } else { r as i64 }
}

/// Two short spoken sentences from the numbers.
pub fn weather_speech(name: &str, payload: &Value, fahrenheit: bool, tomorrow: bool) -> Result<String, String> {
    let unit = if fahrenheit { "°F" } else { "°C" };
    let daily = payload.get("daily").filter(|d| d.is_object()).cloned().unwrap_or(Value::Null);
    let index = if tomorrow { 1 } else { 0 };
    let pick = |key: &str| daily.get(key).and_then(|v| v.as_array()).and_then(|a| a.get(index)).cloned().unwrap_or(Value::Null);
    let (high, low, rain, code) = (pick("temperature_2m_max"), pick("temperature_2m_min"), pick("precipitation_probability_max"), pick("weather_code"));
    let mut parts: Vec<String> = Vec::new();
    if !tomorrow {
        let current = payload.get("current").cloned().unwrap_or(Value::Null);
        if let Some(t) = current.get("temperature_2m").and_then(Value::as_f64) {
            let words = current.get("weather_code").map(code_words).unwrap_or("");
            let mut s = format!("In {name} it's {}{unit}", py_round(t));
            if !words.is_empty() {
                s.push_str(&format!(" and {words}"));
            }
            parts.push(s + " right now.");
        }
    }
    let day = if tomorrow { "Tomorrow" } else { "Today" };
    if let (Some(h), Some(l)) = (high.as_f64(), low.as_f64()) {
        let mut sentence = format!("{day}, {} to {}{unit}", py_round(l), py_round(h));
        if tomorrow && !code_words(&code).is_empty() {
            sentence.push_str(&format!(", {}", code_words(&code)));
        }
        if let Some(r) = rain.as_f64() {
            sentence.push_str(&if r >= 20.0 { format!(", with a {}% chance of rain", py_round(r)) } else { ", and rain is unlikely".to_string() });
        }
        parts.push(sentence + ".");
    }
    if parts.is_empty() {
        return Err("The weather answer had no numbers in it.".into());
    }
    if tomorrow {
        parts.insert(0, format!("In {name}:"));
    }
    Ok(parts.join(" "))
}

/// Windows' own region setting: the US measurement system means Fahrenheit.
pub fn uses_fahrenheit() -> bool {
    use windows::Win32::Globalization::GetLocaleInfoEx;
    let mut buf = [0u16; 4];
    // LOCALE_IMEASURE (0x0D): "0" metric, "1" US.
    let n = unsafe { GetLocaleInfoEx(windows::core::PCWSTR::null(), 0x0D, Some(&mut buf)) };
    n > 0 && String::from_utf16_lossy(&buf[..(n as usize).saturating_sub(1)]).trim() == "1"
}

/// Find the place, read its forecast, say it. Called only after a yes.
pub fn check(place: &str, tomorrow: bool) -> Result<String, String> {
    let f = uses_fahrenheit();
    let (name, lat, lon) = find_place(place)?;
    weather_speech(&name, &get(&forecast_url(lat, lon, f))?, f, tomorrow)
}

/// A search through the SearXNG you run on this PC (searx.py): five titles and links.
pub fn searx(port: i64, query: &str) -> Result<String, String> {
    Ok(results_text(&searx_results(port, query)?))
}

/// The lines shown under a search: "Title — address", or a note when there were none.
pub fn results_text(results: &[(String, String)]) -> String {
    if results.is_empty() {
        return "No results from SearXNG.".into();
    }
    results.iter().map(|(t, l)| if l.is_empty() { t.clone() } else { format!("{t} — {l}") }).collect::<Vec<_>>().join("\n")
}

/// The top five results as (title, address), kept so an answer built from them can cite them.
pub fn searx_results(port: i64, query: &str) -> Result<Vec<(String, String)>, String> {
    if !(1..=65535).contains(&port) {
        return Err("That SearXNG port is not allowed.".into());
    }
    let q = query.trim();
    if q.is_empty() {
        return Err("Type what to search for. Nothing was sent.".into());
    }
    let mut u = url::Url::parse(&format!("http://127.0.0.1:{port}/search")).unwrap();
    u.query_pairs_mut().append_pair("q", q).append_pair("format", "json");
    let resp = ureq::get(u.as_str()).timeout(std::time::Duration::from_secs(8)).call().map_err(|_| "SearXNG did not answer. Is it running on this PC?")?;
    let payload: Value = resp.into_json().map_err(|_| "SearXNG sent something BabySitter could not read.")?;
    let mut lines = Vec::new();
    for item in payload.get("results").and_then(Value::as_array).into_iter().flatten() {
        if !item.is_object() {
            continue;
        }
        let title: String = item.get("title").and_then(Value::as_str).filter(|t| !t.is_empty()).unwrap_or("Result").chars().take(140).collect();
        let link = item.get("url").and_then(Value::as_str).unwrap_or("").to_string();
        lines.push((title, link));
        if lines.len() == 5 {
            break;
        }
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    #[test]
    fn speech_from_numbers() {
        let p = serde_json::json!({
            "current": {"temperature_2m": 12.5, "weather_code": 2},
            "daily": {"temperature_2m_max": [14.4, 9.6], "temperature_2m_min": [7.5, 3.2], "precipitation_probability_max": [10, 65], "weather_code": [2, 63]}
        });
        assert_eq!(super::weather_speech("Leeds", &p, false, false).unwrap(), "In Leeds it's 12°C and partly cloudy right now. Today, 8 to 14°C, and rain is unlikely.");
        assert_eq!(super::weather_speech("Leeds", &p, false, true).unwrap(), "In Leeds: Tomorrow, 3 to 10°C, rain, with a 65% chance of rain.");
        assert!(super::clean_place("  ?? ").is_err());
        assert_eq!(super::clean_place("St. Louis?").unwrap(), "St. Louis");
    }
}
