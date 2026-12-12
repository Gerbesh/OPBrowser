use super::*;

fn parse_int(text: &str, mut radix: i32) -> f64 {
    let s = text.trim_start();
    let sign = if s.starts_with('-') { -1. } else { 1. };
    let mut s = s.strip_prefix(['+', '-']).unwrap_or(s);
    if matches!(radix, 0 | 16)
        && let Some(suffix) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X"))
    {
        s = suffix;
        radix = 16;
    }
    if radix == 0 {
        radix = 10;
    }
    if !(2..=36).contains(&radix) {
        return f64::NAN;
    }
    let mut number = None;
    for digit in s.chars().map_while(|c| c.to_digit(radix as u32)) {
        number = Some(number.unwrap_or(0.) * radix as f64 + digit as f64);
    }
    sign * number.unwrap_or(f64::NAN)
}

fn parse_float(text: &str) -> f64 {
    let s = text.trim_start();
    let sign = usize::from(s.starts_with(['-', '+']));
    if s[sign..].starts_with("Infinity") {
        return if s.starts_with('-') {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
    }
    let bytes = s.as_bytes();
    let mut n = sign;
    let digits = |i: &mut usize| {
        while bytes.get(*i).is_some_and(u8::is_ascii_digit) {
            *i += 1;
        }
    };
    digits(&mut n);
    if bytes.get(n) == Some(&b'.') {
        n += 1;
        digits(&mut n);
    }
    if matches!(bytes.get(n), Some(b'e' | b'E')) {
        let before = n;
        n += 1;
        if matches!(bytes.get(n), Some(b'+' | b'-')) {
            n += 1;
        }
        let exponent = n;
        digits(&mut n);
        if n == exponent {
            n = before;
        }
    }
    s[..n].parse().unwrap_or(f64::NAN)
}

fn radix_string(value: f64, base: u32) -> String {
    if base == 10 || !value.is_finite() || value == 0. {
        return JsValue::Number(value).to_js_string();
    }
    let mut digits = Vec::new();
    let mut n = value.abs().trunc();
    let radix = f64::from(base);
    loop {
        digits.push(char::from_digit((n % radix) as u32, base).unwrap());
        n = (n / radix).trunc();
        if n < 1. {
            break;
        }
    }
    if value < 0. {
        digits.push('-');
    }
    let mut text = digits.into_iter().rev().collect::<String>();
    let mut part = value.abs().fract();
    if part != 0. {
        text.push('.');
    }
    for _ in 0..64 {
        if part == 0. {
            break;
        }
        part *= radix;
        text.push(char::from_digit(part as u32, base).unwrap());
        part = part.fract();
    }
    text
}

impl JsRuntime {
    fn unbox_arg(&self, value: JsValue) -> JsValue {
        match value {
            JsValue::Object(id) => self.boxed_values.get(&id).cloned().unwrap_or(value),
            _ => value,
        }
    }

    pub(super) fn number_method(
        &self,
        op: &str,
        receiver: JsValue,
        args: &[JsValue],
    ) -> Result<JsValue, JsError> {
        let v = arg(args, 0);
        match op {
            "isInteger" | "isSafeInteger" => {
                return Ok(JsValue::Boolean(
                    matches!(v,JsValue::Number(n) if n.fract()==0. && (op=="isInteger" || n.abs()<=9007199254740991.)),
                ));
            }
            "parseInt" | "parseFloat" => {
                let text = v.to_js_string();
                check_text(text.len())?;
                return Ok(JsValue::Number(if op == "parseInt" {
                    parse_int(&text, to_int32(&arg(args, 1)))
                } else {
                    parse_float(&text)
                }));
            }
            _ => (),
        }
        let JsValue::Number(n) = self.unbox_arg(receiver) else {
            return Err(JsError::type_error("incompatible number receiver"));
        };
        let precision = int(args, 0, if op == "toString" { 10 } else { 0 });
        if op == "toString" {
            if !(2..=36).contains(&precision) {
                return Err(JsError::type_error("bad numeric radix"));
            }
            return Ok(JsValue::String(radix_string(n, precision as u32)));
        }
        if !n.is_finite()
            || op == "toPrecision" && matches!(v, JsValue::Undefined)
            || op == "toFixed" && n.abs() >= 1e21
        {
            return Ok(JsValue::String(JsValue::Number(n).to_js_string()));
        }
        if !(0..=100).contains(&precision) || op == "toPrecision" && precision == 0 {
            return Err(JsError::type_error("bad numeric precision"));
        }
        let precision = precision as usize;
        let n = if n == 0. { 0. } else { n };
        let exponent = if n == 0. {
            0
        } else {
            n.abs().log10().floor() as i32
        };
        let text = match op {
            "toFixed" => format!("{n:.precision$}"),
            "toPrecision" if exponent >= -6 && exponent < precision as i32 => {
                let places = (precision as i32 - exponent - 1) as usize;
                format!("{n:.places$}")
            }
            _ => {
                let places = precision - usize::from(op == "toPrecision");
                let s = if matches!(v, JsValue::Undefined) {
                    format!("{n:e}")
                } else {
                    format!("{n:.places$e}")
                };
                if s.contains("e-") {
                    s
                } else {
                    s.replace('e', "e+")
                }
            }
        };
        Ok(JsValue::String(text))
    }

    pub(super) fn string_method(
        &mut self,
        op: &str,
        receiver: JsValue,
        args: &[JsValue],
    ) -> Result<JsValue, JsError> {
        match op {
            "fromCharCode" => {
                let units = args.iter().map(|n| to_int32(n) as u16).collect::<Vec<_>>();
                return Ok(JsValue::from_units(units));
            }
            "fromCodePoint" => {
                let mut out = String::new();
                for v in args {
                    let n = v.to_number();
                    if n.fract() != 0. || n < 0. {
                        return Err(JsError::type_error("bad code point"));
                    }
                    out.push(
                        char::from_u32(n as u32)
                            .ok_or_else(|| JsError::type_error("bad code point"))?,
                    );
                }
                return Ok(JsValue::String(out));
            }
            "raw" => {
                let pieces = self.get_property(&arg(args, 0), "raw")?;
                let count = self.get_property(&pieces, "length")?.to_number() as usize;
                check_length(count)?;
                let mut text = String::new();
                for i in 0..count {
                    if i > 0
                        && let Some(v) = args.get(i)
                    {
                        put(&mut text, &v.to_js_string())?;
                    }
                    put(
                        &mut text,
                        &self.get_property(&pieces, &i.to_string())?.to_js_string(),
                    )?;
                }
                return Ok(JsValue::String(text));
            }
            _ => (),
        }
        if nullish(&receiver) {
            return Err(JsError::type_error("missing string receiver"));
        }
        let value = self.unbox_arg(receiver);
        let s = value.to_js_string();
        check_text(s.len())?;
        let units = value.units();
        let len = units.len();
        let clamp = |pos: i64| pos.clamp(0, len as i64) as usize;
        let first = int(args, 0, 0);
        let last = int(args, 1, len as i64);
        let key = arg(args, 0);
        let sub = |start: usize, end: usize| {
            Ok(JsValue::from_units(units[start..end.max(start)].to_vec()))
        };
        let result = match op {
            "at" | "codePointAt" | "charCodeAt" => {
                let i = if first < 0 && op == "at" {
                    first + len as i64
                } else {
                    first
                };
                let Some(&c) = units.get(i as usize) else {
                    return Ok(if op == "charCodeAt" {
                        JsValue::Number(f64::NAN)
                    } else {
                        JsValue::Undefined
                    });
                };
                if op == "at" {
                    return Ok(JsValue::from_units(vec![c]));
                } else {
                    let point = if op == "codePointAt"
                        && (0xd800..=0xdbff).contains(&c)
                        && let Some(&low @ 0xdc00..=0xdfff) = units.get(i as usize + 1)
                    {
                        65536 + (u32::from(c) - 0xd800) * 1024 + u32::from(low) - 0xdc00
                    } else {
                        u32::from(c)
                    };
                    return Ok(JsValue::Number(point as f64));
                }
            }
            "slice" => return sub(relative(first, len), relative(last, len)),
            "substring" => {
                return sub(clamp(first).min(clamp(last)), clamp(first).max(clamp(last)));
            }
            "substr" => {
                let start = relative(first, len);
                return sub(start, (start + clamp(last)).min(len));
            }
            "trim" => s.trim().to_owned(),
            "trimStart" => s.trim_start().to_owned(),
            "trimEnd" => s.trim_end().to_owned(),
            "toLowerCase" => s.to_lowercase(),
            "toUpperCase" => s.to_uppercase(),
            "startsWith" | "endsWith" | "lastIndexOf" => {
                if matches!(key,JsValue::Object(id) if self.object(id)?.kind==ObjectKind::RegExp)
                    && op != "lastIndexOf"
                {
                    return Err(JsError::type_error("unexpected regular expression"));
                }
                let needle = key.to_js_string().encode_utf16().collect::<Vec<_>>();
                if op == "startsWith" {
                    return Ok(JsValue::Boolean(
                        units[clamp(int(args, 1, 0))..].starts_with(&needle),
                    ));
                }
                if op == "endsWith" {
                    return Ok(JsValue::Boolean(units[..clamp(last)].ends_with(&needle)));
                }
                let start = if arg(args, 1).to_number().is_nan() {
                    len
                } else {
                    clamp(last)
                };
                let index = if needle.is_empty() {
                    Some(start)
                } else {
                    units[..len.min(start + needle.len())]
                        .windows(needle.len())
                        .rposition(|v| v == needle)
                };
                return Ok(JsValue::Number(index.map_or(-1., |i| i as f64)));
            }
            "repeat" => {
                if first < 0 {
                    return Err(JsError::type_error("negative repeat count"));
                }
                check_text(s.len().saturating_mul(first as usize))?;
                if s.is_empty() {
                    s
                } else {
                    s.repeat(first as usize)
                }
            }
            "padStart" | "padEnd" => {
                let target = first.max(0) as usize;
                check_text(target)?;
                let pad = match arg(args, 1) {
                    JsValue::Undefined => " ".into(),
                    v => v.to_js_string(),
                };
                if pad.is_empty() || target <= len {
                    s
                } else {
                    let prefix = pad
                        .encode_utf16()
                        .cycle()
                        .take(target - len)
                        .collect::<Vec<_>>();
                    let pad = String::from_utf16_lossy(&prefix);
                    if op == "padStart" { pad + &s } else { s + &pad }
                }
            }
            "search" | "replaceAll" => {
                let is_regex =
                    matches!(key,JsValue::Object(id) if self.object(id)?.kind==ObjectKind::RegExp);
                let (pattern, flags) = if is_regex {
                    (
                        self.get_property(&key, "source")?.to_js_string(),
                        self.get_property(&key, "flags")?.to_js_string(),
                    )
                } else {
                    (
                        if matches!(key, JsValue::Undefined) && op == "search" {
                            String::new()
                        } else {
                            key.to_js_string()
                        },
                        String::new(),
                    )
                };
                if op == "search" {
                    let m = build_js_regex(&pattern, &flags)?
                        .at(&s, 0)
                        .filter(|m| !flags.contains('y') || m.start == 0);
                    return Ok(JsValue::Number(
                        m.map_or(-1., |v| js_byte_to_utf16(&s, v.start) as f64),
                    ));
                }
                let replacement = arg(args, 1).to_js_string();
                if is_regex && !flags.contains('g') {
                    return Err(JsError::type_error("replaceAll requires a global regex"));
                }
                let regex = if is_regex {
                    build_js_regex(&pattern, &flags)?
                } else {
                    build_js_regex(&regex::escape(&pattern), "")?
                };
                return Ok(regex
                    .strings(BuiltinFunction::StringReplace, &s, true, &replacement)?
                    .pop()
                    .expect("replacement generated"));
            }
            _ => unreachable!(),
        };
        check_text(result.len())?;
        Ok(JsValue::String(result))
    }
}
