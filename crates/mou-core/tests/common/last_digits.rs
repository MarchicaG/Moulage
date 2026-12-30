//! A golden file against what its recipe makes now: to the byte on the machine that wrote the file, to
//! the last digits of its numbers elsewhere, which are those of the CPU and its libm.

/// Where the document `made` differs from the file `text`; `None` if it does not.
pub fn differs(made: &str, text: &str) -> Option<String> {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        return (made != text).then(|| "not the same bytes".to_owned());
    }
    let read = |t: &str| serde_json::from_str(t).expect("JSON");
    apart(&read(made), &read(text), "")
}

/// The first place where two values differ by more than the last digits of a number.
fn apart(a: &serde_json::Value, b: &serde_json::Value, at: &str) -> Option<String> {
    use serde_json::Value::{Array, Number, Object};
    match (a, b) {
        (Number(x), Number(y)) => {
            let (x, y) = (x.as_f64()?, y.as_f64()?);
            let near = (x - y).abs() <= 1e-4 * x.abs().max(1.0);
            (!near).then(|| format!("{at}: {x} for {y}"))
        }
        (Array(x), Array(y)) if x.len() == y.len() => {
            let mut pairs = x.iter().zip(y).enumerate();
            pairs.find_map(|(i, (x, y))| apart(x, y, &format!("{at}/{i}")))
        }
        (Object(x), Object(y)) if x.keys().eq(y.keys()) => x
            .iter()
            .find_map(|(k, v)| apart(v, &y[k], &format!("{at}/{k}"))),
        _ => (a != b).then(|| format!("{at}: {a} for {b}")),
    }
}
