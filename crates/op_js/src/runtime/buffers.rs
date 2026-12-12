//! Fixed-size JS buffers. Views retain the backing object through the immutable
//! buffer property. Only raw bytes are stored in the side table.
use super::*;

const MAX_BUFFER: usize = 1024 * 1024;
const MAX_TOTAL: usize = 8 * MAX_BUFFER;
const MAX_ITERATION: usize = 4096;

// Canonical numeric strings such as "-1" and "1.5" address no element.
// They must not fall through to ordinary properties. "01" is a plain key.
pub(super) fn element(key: &str) -> Option<usize> {
    if let Some(i) = array_index(key) {
        return Some(i as usize);
    }
    if matches!(key, "-0" | "Infinity" | "-Infinity" | "NaN")
        || key.parse::<f64>().is_ok_and(|n| n.to_string() == key)
    {
        return Some(usize::MAX);
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    I8,
    U8,
    Clamped,
    I16,
    U16,
    I32,
    U32,
    F32,
    F64,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::I8 => "Int8Array",
            Self::U8 => "Uint8Array",
            Self::Clamped => "Uint8ClampedArray",
            Self::I16 => "Int16Array",
            Self::U16 => "Uint16Array",
            Self::I32 => "Int32Array",
            Self::U32 => "Uint32Array",
            Self::F32 => "Float32Array",
            Self::F64 => "Float64Array",
        }
    }

    fn width(self) -> usize {
        match self {
            Self::I8 | Self::U8 | Self::Clamped => 1,
            Self::I16 | Self::U16 => 2,
            Self::I32 | Self::U32 | Self::F32 => 4,
            Self::F64 => 8,
        }
    }

    fn read(self, bytes: &[u8]) -> f64 {
        match self {
            Self::I8 => bytes[0] as i8 as f64,
            Self::U8 | Self::Clamped => bytes[0] as f64,
            Self::I16 => i16::from_le_bytes(bytes.try_into().unwrap()) as f64,
            Self::U16 => u16::from_le_bytes(bytes.try_into().unwrap()) as f64,
            Self::I32 => i32::from_le_bytes(bytes.try_into().unwrap()) as f64,
            Self::U32 => u32::from_le_bytes(bytes.try_into().unwrap()) as f64,
            Self::F32 => f32::from_le_bytes(bytes.try_into().unwrap()) as f64,
            Self::F64 => f64::from_le_bytes(bytes.try_into().unwrap()),
        }
    }

    fn write(self, bytes: &mut [u8], value: f64) {
        match self {
            Self::F32 => bytes.copy_from_slice(&(value as f32).to_le_bytes()),
            Self::F64 => bytes.copy_from_slice(&value.to_le_bytes()),
            Self::Clamped => bytes[0] = value.round_ties_even() as u8,
            _ => {
                let bits = value.trunc().rem_euclid(4294967296.0) as u32;
                bytes.copy_from_slice(&bits.to_le_bytes()[..bytes.len()]);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Op {
    Buffer,
    Typed(Kind),
    IsView,
    SliceBuffer,
    Method(&'static str),
}

#[derive(Debug, Clone, Copy)]
struct View {
    buffer: ObjectId,
    offset: usize,
    len: usize,
    kind: Kind,
}

impl View {
    fn range(self, index: usize) -> std::ops::Range<usize> {
        let start = self.offset + index * self.kind.width();
        start..start + self.kind.width()
    }
}

#[derive(Debug, Clone, Default)]
pub(super) struct State {
    data: HashMap<ObjectId, Vec<u8>>,
    views: HashMap<ObjectId, View>,
    used: usize,
}

impl State {
    pub(super) fn sweep(&mut self, alive: impl Fn(&ObjectId) -> bool) {
        self.views.retain(|id, _| alive(id));
        self.data.retain(|id, _| alive(id));
        self.used = self.data.values().map(Vec::len).sum();
    }
    pub(super) fn get(&self, id: ObjectId, index: usize) -> JsValue {
        let view = self.views[&id];
        if index >= view.len {
            return JsValue::Undefined;
        }
        JsValue::Number(view.kind.read(&self.data[&view.buffer][view.range(index)]))
    }
    pub(super) fn set(
        &mut self,
        id: ObjectId,
        index: usize,
        value: &JsValue,
    ) -> Result<(), JsError> {
        let view = self.views[&id];
        if matches!(value, JsValue::Symbol(_) | JsValue::BigInt(_)) {
            return Err(invalid());
        }
        if index < view.len {
            let bytes = self.data.get_mut(&view.buffer).ok_or_else(invalid)?;
            view.kind
                .write(&mut bytes[view.range(index)], value.to_number());
        }
        Ok(())
    }
    pub(super) fn values(&self, id: ObjectId) -> Result<Vec<JsValue>, JsError> {
        let len = self.views[&id].len;
        if len > MAX_ITERATION {
            return Err(limit());
        }
        Ok((0..len).map(|i| self.get(id, i)).collect())
    }
}

fn invalid() -> JsError {
    JsError::type_error("invalid typed array or buffer argument")
}
fn limit() -> JsError {
    JsError::execution_limit("typed array or buffer budget exceeded")
}
fn index(value: Option<&JsValue>) -> Result<usize, JsError> {
    if matches!(value, Some(JsValue::Symbol(_) | JsValue::BigInt(_))) {
        return Err(invalid());
    }
    let number = value.map_or(0.0, JsValue::to_number).trunc();
    if number < 0.0 {
        return Err(invalid());
    }
    if number > MAX_BUFFER as f64 {
        return Err(limit());
    }
    Ok(number as usize)
}
fn relative(value: Option<&JsValue>, len: usize, default: usize) -> usize {
    match value {
        None | Some(JsValue::Undefined) => default,
        Some(value) => {
            let n = value.to_number().trunc();
            if n < 0.0 {
                len.saturating_sub((-n) as usize)
            } else {
                len.min(n as usize)
            }
        }
    }
}

impl JsRuntime {
    fn buffer_prop(
        &mut self,
        id: ObjectId,
        name: &str,
        value: JsValue,
        writable: bool,
    ) -> Result<(), JsError> {
        self.object_mut(id)?.properties.insert(name.into(), value);
        self.set_property_attributes(
            id,
            PropertyKey::Name(name.into()),
            PropertyAttributes {
                writable,
                configurable: writable,
                enumerable: false,
            },
        )
    }
    fn buffer_fn(
        &mut self,
        id: ObjectId,
        name: &str,
        op: Op,
        length: usize,
    ) -> Result<(), JsError> {
        let f = self.allocate_lifecycle_method(name, BuiltinFunction::Buffer(op))?;
        self.object_mut(f)?
            .properties
            .insert("length".into(), JsValue::Number(length as f64));
        self.buffer_prop(id, name, JsValue::Object(f), true)
    }
    pub(super) fn install_buffers(&mut self) -> Result<(), JsError> {
        let common = self.allocate_object(
            ObjectKind::Ordinary,
            Some(self.object_prototype),
            HashMap::new(),
        )?;
        for (name, len) in [
            ("fill", 1),
            ("subarray", 2),
            ("slice", 2),
            ("set", 1),
            ("at", 1),
            ("join", 1),
            ("toString", 0),
        ] {
            self.buffer_fn(common, name, Op::Method(name), len)?;
        }
        for kind in [
            None,
            Some(Kind::U8),
            Some(Kind::U16),
            Some(Kind::U32),
            Some(Kind::I8),
            Some(Kind::I16),
            Some(Kind::I32),
            Some(Kind::F32),
            Some(Kind::F64),
            Some(Kind::Clamped),
        ] {
            let name = kind.map_or("ArrayBuffer", Kind::name);
            let ctor = self.allocate_lifecycle_method(
                name,
                BuiltinFunction::Buffer(kind.map_or(Op::Buffer, Op::Typed)),
            )?;
            let proto = self.allocate_object(
                ObjectKind::Ordinary,
                Some(if kind.is_some() {
                    common
                } else {
                    self.object_prototype
                }),
                HashMap::new(),
            )?;
            self.buffer_prop(ctor, "prototype", JsValue::Object(proto), false)?;
            self.buffer_prop(proto, "constructor", JsValue::Object(ctor), true)?;
            self.object_mut(ctor)?.properties.insert(
                "length".into(),
                JsValue::Number(if kind.is_some() { 3.0 } else { 1.0 }),
            );
            if let Some(kind) = kind {
                for id in [ctor, proto] {
                    self.buffer_prop(
                        id,
                        "BYTES_PER_ELEMENT",
                        JsValue::Number(kind.width() as f64),
                        false,
                    )?;
                }
            } else {
                self.buffer_fn(ctor, "isView", Op::IsView, 1)?;
                self.buffer_fn(proto, "slice", Op::SliceBuffer, 2)?;
            }
            self.install_global_binding(name, JsValue::Object(ctor), true, VariableKind::Var);
        }
        Ok(())
    }

    fn buffer_proto(&self, name: &str) -> Result<ObjectId, JsError> {
        if let Some(JsValue::Object(ctor)) = self.global(name)
            && let JsValue::Object(proto) = self.get_object_property(*ctor, "prototype")?
        {
            return Ok(proto);
        }
        Err(invalid())
    }
    fn new_buffer(&mut self, len: usize) -> Result<ObjectId, JsError> {
        if len > MAX_BUFFER || self.buffers.used + len > MAX_TOTAL {
            return Err(limit());
        }
        let id = self.allocate_object(
            ObjectKind::ArrayBuffer,
            Some(self.buffer_proto("ArrayBuffer")?),
            HashMap::new(),
        )?;
        self.buffer_prop(id, "byteLength", JsValue::Number(len as f64), false)?;
        self.buffers.data.insert(id, vec![0; len]);
        self.buffers.used += len;
        Ok(id)
    }
    fn new_view(&mut self, view: View) -> Result<ObjectId, JsError> {
        let bytes = view.len * view.kind.width();
        if view.offset + bytes > self.buffers.data[&view.buffer].len()
            || !view.offset.is_multiple_of(view.kind.width())
        {
            return Err(invalid());
        }
        let id = self.allocate_object(
            ObjectKind::TypedArray,
            Some(self.buffer_proto(view.kind.name())?),
            HashMap::new(),
        )?;
        self.buffer_prop(id, "buffer", JsValue::Object(view.buffer), false)?;
        for (name, length) in [
            ("length", view.len),
            ("byteLength", bytes),
            ("byteOffset", view.offset),
        ] {
            self.buffer_prop(id, name, JsValue::Number(length as f64), false)?;
        }
        self.buffers.views.insert(id, view);
        Ok(id)
    }
    fn typed_input(&mut self, input: &JsValue) -> Result<Vec<JsValue>, JsError> {
        if let JsValue::Object(id) = input
            && self.object(*id)?.kind == ObjectKind::Ordinary
            && self.has_property(*id, "length")?
        {
            let len = index(Some(&self.get_property(input, "length")?))?;
            if len > MAX_ITERATION {
                return Err(limit());
            }
            return (0..len)
                .map(|i| self.get_property(input, &i.to_string()))
                .collect();
        }
        self.iterable_snapshot(input)
    }
    pub(super) fn construct_buffer(
        &mut self,
        op: Op,
        args: &[JsValue],
    ) -> Result<CallOutcome, JsError> {
        let first = args.first();
        let id = match op {
            Op::Buffer => self.new_buffer(index(first)?)?,
            Op::Typed(kind) => {
                let width = kind.width();
                if let Some(JsValue::Object(buffer)) = first
                    && let Some(data) = self.buffers.data.get(buffer)
                {
                    let offset = index(args.get(1))?;
                    let available = data.len().checked_sub(offset).ok_or_else(invalid)?;
                    let len = match args.get(2) {
                        None | Some(JsValue::Undefined) if available.is_multiple_of(width) => {
                            available / width
                        }
                        None | Some(JsValue::Undefined) => return Err(invalid()),
                        arg => index(arg)?,
                    };
                    self.new_view(View {
                        buffer: *buffer,
                        offset,
                        len,
                        kind,
                    })?
                } else {
                    let values = match first {
                        Some(value @ JsValue::Object(_)) => Some(self.typed_input(value)?),
                        _ => None,
                    };
                    let len = match &values {
                        Some(values) => values.len(),
                        None => index(first)?,
                    };
                    let buffer = self.new_buffer(len * width)?;
                    let view = self.new_view(View {
                        buffer,
                        offset: 0,
                        len,
                        kind,
                    })?;
                    if let Some(values) = values {
                        for (i, value) in values.iter().enumerate() {
                            self.buffers.set(view, i, value)?;
                        }
                    }
                    view
                }
            }
            _ => return Err(invalid()),
        };
        Ok(CallOutcome::Value(JsValue::Object(id)))
    }

    fn copy_buffer(
        &mut self,
        buffer: ObjectId,
        start: usize,
        end: usize,
    ) -> Result<ObjectId, JsError> {
        let data = self.buffers.data[&buffer][start..end].to_vec();
        let target = self.new_buffer(end - start)?;
        self.buffers.data.insert(target, data);
        Ok(target)
    }

    pub(super) fn call_buffer(
        &mut self,
        op: Op,
        receiver: JsValue,
        args: &[JsValue],
        steps: &mut usize,
    ) -> Result<CallOutcome, JsError> {
        if op == Op::IsView {
            return Ok(CallOutcome::Value(JsValue::Boolean(
                matches!(args.first(),Some(JsValue::Object(id)) if self.buffers.views.contains_key(id)),
            )));
        }
        let JsValue::Object(id) = receiver else {
            return Err(invalid());
        };
        if op == Op::SliceBuffer {
            let len = self.buffers.data.get(&id).ok_or_else(invalid)?.len();
            let start = relative(args.first(), len, 0);
            let end = relative(args.get(1), len, len).max(start);
            return Ok(CallOutcome::Value(JsValue::Object(
                self.copy_buffer(id, start, end)?,
            )));
        }
        let Op::Method(method) = op else {
            return Err(JsError::type_error("buffer constructor requires new"));
        };
        let view = *self.buffers.views.get(&id).ok_or_else(invalid)?;
        let value = match method {
            "fill" => {
                let start = relative(args.get(1), view.len, 0);
                let end = relative(args.get(2), view.len, view.len).max(start);
                let value = args.first().unwrap_or(&JsValue::Undefined);
                if matches!(value, JsValue::Symbol(_) | JsValue::BigInt(_)) {
                    return Err(invalid());
                }
                let width = view.kind.width();
                let bytes = (end - start) * width;
                *steps = steps.saturating_add(bytes.div_ceil(64));
                if *steps > self.instruction_budget {
                    return Err(limit());
                }
                if bytes != 0 {
                    let data = self
                        .buffers
                        .data
                        .get_mut(&view.buffer)
                        .ok_or_else(invalid)?;
                    let base = view.offset + start * width;
                    let target = &mut data[base..base + bytes];
                    view.kind.write(&mut target[..width], value.to_number());
                    let mut done = width;
                    while done < bytes {
                        target.copy_within(..done.min(bytes - done), done);
                        done *= 2;
                    }
                }
                receiver
            }
            "subarray" | "slice" => {
                let start = relative(args.first(), view.len, 0);
                let end = relative(args.get(1), view.len, view.len).max(start);
                let offset = view.offset + start * view.kind.width();
                let len = end - start;
                let (buffer, offset) = if method == "slice" {
                    (
                        self.copy_buffer(view.buffer, offset, offset + len * view.kind.width())?,
                        0,
                    )
                } else {
                    (view.buffer, offset)
                };
                JsValue::Object(self.new_view(View {
                    buffer,
                    offset,
                    len,
                    ..view
                })?)
            }
            "set" => {
                let offset = index(args.get(1))?;
                let values = self.typed_input(args.first().ok_or_else(invalid)?)?;
                if offset + values.len() > view.len {
                    return Err(invalid());
                }
                for (i, value) in values.iter().enumerate() {
                    self.buffers.set(id, offset + i, value)?;
                }
                JsValue::Undefined
            }
            "at" => {
                let mut n = args.first().map_or(0.0, JsValue::to_number).trunc();
                if n < 0.0 {
                    n += view.len as f64;
                }
                if n < 0.0 {
                    JsValue::Undefined
                } else {
                    self.buffers.get(id, n as usize)
                }
            }
            "join" | "toString" => {
                let sep = match args.first() {
                    Some(v) if method == "join" && !matches!(v, JsValue::Undefined) => {
                        v.to_js_string()
                    }
                    _ => ",".into(),
                };
                if sep.len().saturating_mul(view.len.saturating_sub(1)) > MAX_BUFFER {
                    return Err(limit());
                }
                JsValue::String(
                    self.buffers
                        .values(id)?
                        .iter()
                        .map(JsValue::to_js_string)
                        .collect::<Vec<_>>()
                        .join(&sep),
                )
            }
            _ => unreachable!(),
        };
        Ok(CallOutcome::Value(value))
    }
}
