//! Number formatting the way Python's {:,} writes it.

pub fn thousands(n: i64) -> String {
    let neg = n < 0;
    let s = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 { out.push(','); }
        out.push(c);
    }
    if neg { format!("-{out}") } else { out }
}

pub fn format_mib(mib: i64) -> String {
    if mib >= 10240 { format!("{:.1} GB", mib as f64 / 1024.0) } else { format!("{} MB", thousands(mib)) }
}

pub fn format_bytes(amount: u64) -> String {
    let gib = amount as f64 / 1024f64.powi(3);
    if gib >= 10.0 { format!("{gib:.1} GB") } else { format!("{} MB", thousands((amount as f64 / 1024f64.powi(2)).round() as i64)) }
}
