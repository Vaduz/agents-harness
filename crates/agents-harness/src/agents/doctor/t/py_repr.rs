//! The form of Python messages (shared by T09 and T05).

use crate::pytext::py_repr_str;

/// `repr()` of a configuration value in the Python form for the type of the default value (str, bool, int, float,
/// tuple, frozenset, dict). The order of a frozenset is not fixed in Python, so it is shown in sorted form.
pub fn py_repr(value: &crate::config::value::Value) -> String {
    use crate::config::value::Value;
    match value {
        Value::Str(text) => py_repr_str(text),
        Value::Bool(flag) => if *flag { "True" } else { "False" }.to_string(),
        Value::Int(number) => number.to_string(),
        Value::Float(number) => {
            let text = number.to_string();
            if text.contains('.') || text.contains('e') || text.contains("inf") || text.contains("NaN") {
                text
            } else {
                format!("{text}.0")
            }
        }
        Value::List(items) => {
            let inner: Vec<String> = items.iter().map(py_repr).collect();
            if inner.len() == 1 {
                format!("({},)", inner[0])
            } else {
                format!("({})", inner.join(", "))
            }
        }
        Value::Set(items) => {
            if items.is_empty() {
                "frozenset()".to_string()
            } else {
                let inner: Vec<String> = items.iter().map(|item| py_repr_str(item)).collect();
                format!("frozenset({{{}}})", inner.join(", "))
            }
        }
        Value::Table(pairs) => {
            let inner: Vec<String> = pairs
                .iter()
                .map(|(k, v)| format!("{}: {}", py_repr_str(k), py_repr(v)))
                .collect();
            format!("{{{}}}", inner.join(", "))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The text of the values shown in the text of T09 is in the form of Python's repr.
    #[test]
    fn py_repr_matches_python() {
        use crate::config::value::Value;
        assert_eq!(py_repr(&Value::Bool(true)), "True");
        assert_eq!(py_repr(&Value::Int(5)), "5");
        assert_eq!(py_repr(&Value::Float(1.0)), "1.0");
        assert_eq!(py_repr(&Value::strs(&["x"])), "('x',)");
        assert_eq!(py_repr(&Value::strs(&["x", "y"])), "('x', 'y')");
        assert_eq!(py_repr(&Value::empty_set()), "frozenset()");
    }
}
