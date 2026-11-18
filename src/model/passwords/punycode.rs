//! Punycode (RFC 3492), the encoding that turns a Unicode label of a host
//! name into the ASCII `xn--` form.
//!
//! WebKit already reports the hosts of pages in that form, so wong needs
//! it only for addresses it reads itself: logins imported from another
//! password manager, where a site may be written `bücher.example`.
//! Comparing both sides in the ASCII form is what keeps a look-alike host
//! (a Cyrillic `а` in `pаypal.com`) a different host (ADR 0048,
//! "Matching and filling").
//!
//! Only encoding is needed: wong shows hosts in their ASCII form, which is
//! the safer way to show a host a person must not be fooled by.

const BASE: u32 = 36;
const T_MIN: u32 = 1;
const T_MAX: u32 = 26;
const SKEW: u32 = 38;
const DAMP: u32 = 700;
const INITIAL_BIAS: u32 = 72;
const INITIAL_N: u32 = 128;

/// The Punycode form of `label` without the `xn--` prefix, or `None` when
/// the label is too long to encode (an overflow, which no real host name
/// reaches).
pub fn encode(label: &str) -> Option<String> {
    let code_points: Vec<u32> = label.chars().map(u32::from).collect();
    let mut output: String = label.chars().filter(char::is_ascii).collect();
    let basic_count = u32::try_from(output.len()).ok()?;
    let total = u32::try_from(code_points.len()).ok()?;
    if basic_count > 0 {
        output.push('-');
    }
    let mut next_code_point = INITIAL_N;
    let mut delta: u32 = 0;
    let mut bias = INITIAL_BIAS;
    let mut handled = basic_count;
    while handled < total {
        let smallest = code_points
            .iter()
            .copied()
            .filter(|code_point| *code_point >= next_code_point)
            .min()?;
        delta = delta.checked_add((smallest - next_code_point).checked_mul(handled + 1)?)?;
        next_code_point = smallest;
        for &code_point in &code_points {
            if code_point < next_code_point {
                delta = delta.checked_add(1)?;
            }
            if code_point == next_code_point {
                write_variable_length(delta, bias, &mut output);
                bias = adapt(delta, handled + 1, handled == basic_count);
                delta = 0;
                handled += 1;
            }
        }
        delta = delta.checked_add(1)?;
        next_code_point = next_code_point.checked_add(1)?;
    }
    Some(output)
}

/// Writes `delta` as a generalised variable-length integer (RFC 3492,
/// section 3.3) with thresholds from `bias`.
fn write_variable_length(delta: u32, bias: u32, output: &mut String) {
    let mut remainder = delta;
    let mut position = BASE;
    loop {
        let threshold = if position <= bias {
            T_MIN
        } else if position >= bias + T_MAX {
            T_MAX
        } else {
            position - bias
        };
        if remainder < threshold {
            break;
        }
        output.push(digit(
            threshold + (remainder - threshold) % (BASE - threshold),
        ));
        remainder = (remainder - threshold) / (BASE - threshold);
        position += BASE;
    }
    output.push(digit(remainder));
}

/// The bias adaptation function (RFC 3492, section 6.1).
fn adapt(delta: u32, points: u32, first_time: bool) -> u32 {
    let mut delta = if first_time { delta / DAMP } else { delta / 2 };
    delta += delta / points;
    let mut position = 0;
    while delta > ((BASE - T_MIN) * T_MAX) / 2 {
        delta /= BASE - T_MIN;
        position += BASE;
    }
    position + ((BASE - T_MIN + 1) * delta) / (delta + SKEW)
}

/// The basic code point for digit value `value` (0 to 35): `a`-`z`, then
/// `0`-`9`.
fn digit(value: u32) -> char {
    let byte = match u8::try_from(value) {
        Ok(value) if value < 26 => b'a' + value,
        Ok(value) => b'0' + (value - 26),
        Err(_) => b'?',
    };
    char::from(byte)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_labels_encode_as_in_rfc_3492_implementations() {
        assert_eq!(encode("bücher").as_deref(), Some("bcher-kva"));
        assert_eq!(encode("münchen").as_deref(), Some("mnchen-3ya"));
        assert_eq!(encode("пример").as_deref(), Some("e1afmkfd"));
        assert_eq!(encode("日本語").as_deref(), Some("wgv71a119e"));
        assert_eq!(encode("faß").as_deref(), Some("fa-hia"));
    }

    #[test]
    fn look_alike_letters_encode_differently_from_the_latin_name() {
        // A Cyrillic "а" (U+0430) in place of the Latin "a".
        assert_eq!(encode("\u{430}pple").as_deref(), Some("pple-43d"));
        assert_eq!(encode("payp\u{430}l").as_deref(), Some("paypl-7ve"));
    }

    #[test]
    fn an_ascii_label_only_gains_the_delimiter() {
        assert_eq!(encode("example").as_deref(), Some("example-"));
    }
}
