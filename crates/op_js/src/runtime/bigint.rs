//! A bounded integer primitive. Never fall back to floating point on overflow.
use super::*;
use std::cmp::Ordering as Cmp;

pub(super) fn overflow() -> JsError {
    JsError::execution_limit("BigInt exceeds signed 128-bit range")
}

fn parse(text: &str) -> Result<Option<i128>, JsError> {
    let text = text.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    if text.is_empty() {
        return Ok(Some(0));
    }
    let radix = match text.as_bytes() {
        [b'0', b'x' | b'X', ..] => 16,
        [b'0', b'o' | b'O', ..] => 8,
        [b'0', b'b' | b'B', ..] => 2,
        _ => 10,
    };
    let digits = if radix == 10 { text } else { &text[2..] };
    if radix != 10 && digits.starts_with(['+', '-']) {
        return Ok(None);
    }
    match i128::from_str_radix(digits, radix) {
        Ok(n) => Ok(Some(n)),
        Err(e)
            if matches!(
                e.kind(),
                std::num::IntErrorKind::PosOverflow | std::num::IntErrorKind::NegOverflow
            ) =>
        {
            Err(overflow())
        }
        Err(_) => Ok(None),
    }
}

fn compare_number(n: i128, other: f64) -> Option<Cmp> {
    if other.is_nan() {
        return None;
    }
    if other >= -(i128::MIN as f64) {
        return Some(Cmp::Less);
    }
    if other < i128::MIN as f64 {
        return Some(Cmp::Greater);
    }
    match n.cmp(&(other as i128)) {
        Cmp::Equal => 0.0_f64.partial_cmp(&other.fract()),
        order => Some(order),
    }
}

fn compare_int(n: i128, other: &JsValue, equality: bool) -> Result<Option<Cmp>, JsError> {
    Ok(match other {
        JsValue::BigInt(value) => Some(n.cmp(value)),
        JsValue::Number(value) => compare_number(n, *value),
        JsValue::Boolean(value) => Some(n.cmp(&i128::from(*value))),
        JsValue::String(value) => parse(value)?.map(|value| n.cmp(&value)),
        JsValue::Null if !equality => Some(n.cmp(&0)),
        _ => None,
    })
}

fn shift(value: i128, amount: i128, left: bool) -> Option<i128> {
    let count = amount.unsigned_abs();
    if value == 0 {
        return Some(0);
    }
    if left == (amount < 0) {
        return Some(value >> count.min(127));
    }
    let shifted = value.checked_shl(u32::try_from(count).ok()?)?;
    ((shifted >> count) == value).then_some(shifted)
}

impl JsRuntime {
    pub(super) fn bigint_value(&self, value: &JsValue) -> Option<i128> {
        let value = match value {
            JsValue::Object(id) => self.boxed_values.get(id)?,
            _ => value,
        };
        if let JsValue::BigInt(n) = value {
            Some(*n)
        } else {
            None
        }
    }

    fn bigint_range_error(&mut self, message: &str) -> Result<CallOutcome, JsError> {
        let error =
            self.allocate_error_object("RangeError", message, self.range_error_prototype)?;
        Ok(CallOutcome::Thrown(JsValue::Object(error)))
    }

    pub(super) fn bigint_constructor(
        &mut self,
        args: Vec<JsValue>,
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        let value = args.into_iter().next().unwrap_or(JsValue::Undefined);
        let number = match self.coerce_to_primitive(value, steps, depth)? {
            CallOutcome::Thrown(value) => return Ok(CallOutcome::Thrown(value)),
            CallOutcome::Value(JsValue::BigInt(n)) => n,
            CallOutcome::Value(JsValue::Boolean(b)) => i128::from(b),
            CallOutcome::Value(JsValue::Number(n)) => {
                if !n.is_finite() || n.fract() != 0.0 {
                    return self.bigint_range_error("BigInt requires an integral number");
                }
                if n < i128::MIN as f64 || n >= -(i128::MIN as f64) {
                    return Err(overflow());
                }
                n as i128
            }
            CallOutcome::Value(JsValue::String(s)) => match parse(&s)? {
                Some(n) => n,
                None => {
                    let error = self.allocate_error_object(
                        "SyntaxError",
                        "invalid BigInt string",
                        self.syntax_error_prototype,
                    )?;
                    return Ok(CallOutcome::Thrown(JsValue::Object(error)));
                }
            },
            _ => return Err(JsError::type_error("cannot convert value to BigInt")),
        };
        Ok(CallOutcome::Value(JsValue::BigInt(number)))
    }

    pub(super) fn bigint_string(
        &mut self,
        n: i128,
        radix: Option<&JsValue>,
    ) -> Result<CallOutcome, JsError> {
        let radix = match radix {
            None | Some(JsValue::Undefined) => 10,
            Some(JsValue::BigInt(_) | JsValue::Symbol(_)) => {
                return Err(JsError::type_error("invalid radix"));
            }
            Some(value) => value.to_number() as u32,
        };
        if !(2..=36).contains(&radix) {
            return self.bigint_range_error("radix must be between 2 and 36");
        }
        let mut value = n.unsigned_abs();
        let mut digits = String::new();
        loop {
            let digit = (value % u128::from(radix)) as u32;
            digits.push(char::from_digit(digit, radix).expect("bounded BigInt radix"));
            value /= u128::from(radix);
            if value == 0 {
                break;
            }
        }
        if n < 0 {
            digits.push('-');
        }
        Ok(CallOutcome::Value(JsValue::String(
            digits.chars().rev().collect(),
        )))
    }

    pub(super) fn bigint_binary(
        &mut self,
        op: BinaryOp,
        left: JsValue,
        right: JsValue,
    ) -> Result<CallOutcome, JsError> {
        use BinaryOp::*;
        let boolean = |value| Ok(CallOutcome::Value(JsValue::Boolean(value)));
        match op {
            StrictEqual | StrictNotEqual => {
                return boolean(strict_equal(&left, &right) == (op == StrictEqual));
            }
            Equal | NotEqual | Less | LessEqual | Greater | GreaterEqual => {
                let equality = matches!(op, Equal | NotEqual);
                let order = match (&left, &right) {
                    (JsValue::BigInt(n), other) => compare_int(*n, other, equality)?,
                    (other, JsValue::BigInt(n)) => {
                        compare_int(*n, other, equality)?.map(Cmp::reverse)
                    }
                    _ => unreachable!(),
                };
                return boolean(match op {
                    Equal => order == Some(Cmp::Equal),
                    NotEqual => order != Some(Cmp::Equal),
                    Less => order == Some(Cmp::Less),
                    LessEqual => matches!(order, Some(Cmp::Less | Cmp::Equal)),
                    Greater => order == Some(Cmp::Greater),
                    GreaterEqual => matches!(order, Some(Cmp::Greater | Cmp::Equal)),
                    _ => unreachable!(),
                });
            }
            Add if matches!(left, JsValue::String(_)) || matches!(right, JsValue::String(_)) => {
                return Ok(CallOutcome::Value(JsValue::String(
                    left.to_js_string() + &right.to_js_string(),
                )));
            }
            _ => {}
        }
        let (JsValue::BigInt(a), JsValue::BigInt(b)) = (left, right) else {
            return Err(JsError::type_error(
                "cannot mix BigInt with other numeric types",
            ));
        };
        let result = match op {
            Add => a.checked_add(b),
            Subtract => a.checked_sub(b),
            Multiply => a.checked_mul(b),
            Divide | Remainder if b == 0 => {
                return self.bigint_range_error("BigInt division by zero");
            }
            Divide => a.checked_div(b),
            Remainder if b == -1 => Some(0),
            Remainder => a.checked_rem(b),
            Power if b < 0 => return self.bigint_range_error("negative BigInt exponent"),
            Power if b == 0 || a == 1 => Some(1),
            Power if a == 0 => Some(0),
            Power if a == -1 => Some(if b % 2 == 0 { 1 } else { -1 }),
            Power => u32::try_from(b).ok().and_then(|b| a.checked_pow(b)),
            BitwiseAnd => Some(a & b),
            BitwiseOr => Some(a | b),
            BitwiseXor => Some(a ^ b),
            ShiftLeft | ShiftRight => shift(a, b, op == ShiftLeft),
            UnsignedShiftRight => {
                return Err(JsError::type_error("BigInt has no unsigned right shift"));
            }
            _ => unreachable!(),
        };
        Ok(CallOutcome::Value(JsValue::BigInt(
            result.ok_or_else(overflow)?,
        )))
    }
}
