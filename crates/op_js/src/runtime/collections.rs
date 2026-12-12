//! Native collection slots are kept out of the ordinary property table.
//! Strong collections maintain insertion order. Weak entries participate only
//! in the GC's key-dependent marking pass and have no observable enumeration.

use super::*;
use std::collections::{BTreeMap, HashSet};
use std::hash::{Hash, Hasher};

const MAX_ENTRIES: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Map,
    Set,
    WeakMap,
    WeakSet,
}

impl Kind {
    fn weak(self) -> bool {
        matches!(self, Self::WeakMap | Self::WeakSet)
    }

    fn set(self) -> bool {
        matches!(self, Self::Set | Self::WeakSet)
    }

    fn iteration(self) -> Method {
        if self.set() {
            Method::Values
        } else {
            Method::Entries
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Method {
    Insert,
    Get,
    Has,
    Delete,
    Clear,
    Size,
    ForEach,
    Keys,
    Values,
    Entries,
}

// SameValueZero keeps primitive types distinct, coalesces NaNs and treats
// both signs of zero as one key. Objects and symbols compare by identity.
#[derive(Clone, Debug)]
struct Key(JsValue);

impl PartialEq for Key {
    fn eq(&self, other: &Self) -> bool {
        strict_equal(&self.0, &other.0)
            || matches!((&self.0, &other.0), (JsValue::Number(a), JsValue::Number(b)) if a.is_nan() && b.is_nan())
    }
}
impl Eq for Key {}

impl Hash for Key {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::mem::discriminant(&self.0).hash(state);
        match &self.0 {
            JsValue::Undefined | JsValue::Null => {}
            JsValue::Boolean(value) => value.hash(state),
            JsValue::BigInt(value) => value.hash(state),
            JsValue::Number(value) => {
                let normalized = if value.is_nan() {
                    f64::NAN
                } else if *value == 0.0 {
                    0.0
                } else {
                    *value
                };
                normalized.to_bits().hash(state);
            }
            JsValue::String(value) => value.hash(state),
            JsValue::Utf16(value) => value.hash(state),
            JsValue::Object(id) => id.hash(state),
            JsValue::Symbol(symbol) => symbol.id.hash(state),
        }
    }
}

#[derive(Clone, Debug)]
struct Collection {
    kind: Kind,
    lookup: HashMap<Key, u64>,
    // Monotonic insertion positions let live iterators survive deletes and
    // clear() without keeping discarded keys or accumulating tombstones.
    slots: BTreeMap<u64, (JsValue, JsValue)>,
    next: u64,
}

#[derive(Clone, Copy, Debug)]
struct Cursor {
    owner: Option<ObjectId>,
    method: Method,
    next: u64,
}

#[derive(Clone, Debug, Default)]
pub(super) struct State {
    owners: HashMap<ObjectId, Collection>,
    iterators: HashMap<ObjectId, Cursor>,
    pub(super) iterator_prototype: Option<ObjectId>,
    entries: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum WeakKey {
    Object(ObjectId),
    Symbol(u64),
}

impl WeakKey {
    fn from(value: &JsValue) -> Option<Self> {
        match value {
            JsValue::Object(id) => Some(Self::Object(*id)),
            JsValue::Symbol(symbol) => Some(Self::Symbol(symbol.id)),
            _ => None,
        }
    }
}

// A reachable WeakMap can only mark a value after its key is independently
// reachable. Queue unresolved edges by key; each is released at most once,
// including chains whose next key is found while tracing a previous value.
#[derive(Default)]
pub(super) struct WeakTrace {
    symbols: HashSet<u64>,
    waiting: HashMap<WeakKey, Vec<TraceWork>>,
}

impl WeakTrace {
    fn release(&mut self, key: WeakKey, pending: &mut Vec<TraceWork>) {
        if let Some(edges) = self.waiting.remove(&key) {
            pending.extend(edges);
        }
    }

    pub(super) fn mark_symbol(&mut self, id: u64, pending: &mut Vec<TraceWork>) {
        if self.symbols.insert(id) {
            self.release(WeakKey::Symbol(id), pending);
        }
    }

    pub(super) fn mark_owner(
        &mut self,
        vm: &JsRuntime,
        owner: ObjectId,
        marks: &[bool],
        pending: &mut Vec<TraceWork>,
    ) -> Result<(), JsError> {
        self.release(WeakKey::Object(owner), pending);
        if let Some(cursor) = vm.collections.iterators.get(&owner)
            && let Some(id) = cursor.owner
        {
            pending.push(TraceWork::Object(id));
        }
        let Some(data) = vm.collections.owners.get(&owner) else {
            return Ok(());
        };
        if data.kind == Kind::WeakSet {
            return Ok(());
        }
        for (key, value) in data.slots.values() {
            if !data.kind.weak() {
                trace_js_value(pending, key);
                trace_js_value(pending, value);
            } else if matches!(value, JsValue::Object(_) | JsValue::Symbol(_)) {
                let identity = WeakKey::from(key).expect("validated weak key");
                let live = match identity {
                    WeakKey::Object(id) => {
                        vm.object(id)?;
                        marks[id.slot()]
                    }
                    WeakKey::Symbol(id) => self.symbols.contains(&id),
                };
                if live {
                    trace_js_value(pending, value);
                } else {
                    trace_js_value(self.waiting.entry(identity).or_default(), value);
                }
            }
        }
        Ok(())
    }
}

impl State {
    pub(super) fn sweep(&mut self, alive: impl Fn(&ObjectId) -> bool, trace: &WeakTrace) {
        self.iterators.retain(|id, _| alive(id));
        self.entries = 0;
        self.owners.retain(|id, data| {
            if !alive(id) {
                return false;
            }
            if data.kind.weak() {
                data.lookup.retain(|key, position| {
                    let keep = match &key.0 {
                        JsValue::Object(id) => alive(id),
                        JsValue::Symbol(symbol) => trace.symbols.contains(&symbol.id),
                        _ => false,
                    };
                    if !keep {
                        data.slots.remove(position);
                    }
                    keep
                });
            }
            self.entries += data.slots.len();
            true
        });
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Op {
    Constructor(Kind),
    Method(Kind, Method),
    Next,
    Identity,
}

impl JsRuntime {
    fn collection_function(&mut self, name: &str, op: Op, length: u8) -> Result<ObjectId, JsError> {
        let id = self.allocate_lifecycle_method(name, BuiltinFunction::Collection(op))?;
        self.object_mut(id)?
            .properties
            .insert("length".into(), JsValue::Number(length.into()));
        Ok(id)
    }

    fn collection_property(
        &mut self,
        id: ObjectId,
        name: &str,
        value: ObjectId,
    ) -> Result<(), JsError> {
        self.object_mut(id)?
            .properties
            .insert(name.into(), JsValue::Object(value));
        self.set_property_attributes(
            id,
            PropertyKey::Name(name.into()),
            PropertyAttributes {
                enumerable: false,
                ..Default::default()
            },
        )
    }

    fn install_iteration(&mut self, prototype: ObjectId, method: ObjectId) -> Result<(), JsError> {
        let iterator = JsSymbol {
            id: 1,
            description: Some("Symbol.iterator".into()),
        };
        self.set_symbol_property(
            &JsValue::Object(prototype),
            &iterator,
            JsValue::Object(method),
        )?;
        self.set_property_attributes(
            prototype,
            PropertyKey::Symbol(iterator.id),
            PropertyAttributes {
                enumerable: false,
                ..Default::default()
            },
        )
    }

    pub(super) fn install_collections(&mut self) -> Result<(), JsError> {
        let iter = self.allocate_object(
            ObjectKind::Ordinary,
            Some(self.object_prototype),
            HashMap::new(),
        )?;
        let next = self.collection_function("next", Op::Next, 0)?;
        let identity = self.collection_function("[Symbol.iterator]", Op::Identity, 0)?;
        self.collection_property(iter, "next", next)?;
        self.install_iteration(iter, identity)?;
        self.collections.iterator_prototype = Some(iter);
        for (name, kind) in [
            ("WeakMap", Kind::WeakMap),
            ("WeakSet", Kind::WeakSet),
            ("Map", Kind::Map),
            ("Set", Kind::Set),
        ] {
            let ctor = self.collection_function(name, Op::Constructor(kind), 0)?;
            let proto = self.allocate_object(
                ObjectKind::Ordinary,
                Some(self.object_prototype),
                HashMap::new(),
            )?;
            self.collection_property(proto, "constructor", ctor)?;
            self.collection_property(ctor, "prototype", proto)?;
            self.set_property_attributes(
                ctor,
                PropertyKey::Name("prototype".into()),
                PropertyAttributes {
                    enumerable: false,
                    configurable: false,
                    writable: false,
                },
            )?;
            let insertion = if kind.set() {
                ("add", Method::Insert, 1)
            } else {
                ("set", Method::Insert, 2)
            };
            for (method_name, method, arity) in [
                insertion,
                ("has", Method::Has, 1),
                ("delete", Method::Delete, 1),
                ("get", Method::Get, 1),
                ("clear", Method::Clear, 0),
                ("forEach", Method::ForEach, 1),
                ("entries", Method::Entries, 0),
                ("keys", Method::Keys, 0),
                ("values", Method::Values, 0),
            ] {
                if kind.weak()
                    && !matches!(
                        method,
                        Method::Insert | Method::Has | Method::Delete | Method::Get
                    )
                    || kind.set() && matches!(method, Method::Get | Method::Keys)
                {
                    continue;
                }
                let function =
                    self.collection_function(method_name, Op::Method(kind, method), arity)?;
                self.collection_property(proto, method_name, function)?;
                if method == kind.iteration() {
                    self.install_iteration(proto, function)?;
                }
                if kind.set() && method == Method::Values {
                    self.collection_property(proto, "keys", function)?;
                }
            }
            if !kind.weak() {
                let getter =
                    self.collection_function("get size", Op::Method(kind, Method::Size), 0)?;
                let descriptor = self.allocate_object(
                    ObjectKind::AccessorDescriptor,
                    None,
                    HashMap::from([("get".into(), JsValue::Object(getter))]),
                )?;
                self.collection_property(proto, "size", descriptor)?;
            }
            self.install_global_binding(name, JsValue::Object(ctor), true, VariableKind::Var);
        }
        Ok(())
    }

    pub(super) fn construct_collection(
        &mut self,
        ctor: ObjectId,
        op: Op,
        arguments: Vec<JsValue>,
    ) -> Result<CallOutcome, JsError> {
        let Op::Constructor(kind) = op else {
            return Err(JsError::type_error(
                "collection method is not a constructor",
            ));
        };
        let JsValue::Object(proto) = self.get_object_property(ctor, "prototype")? else {
            return Err(JsError::type_error("invalid collection prototype"));
        };
        let id = self.allocate_object(ObjectKind::Ordinary, Some(proto), HashMap::new())?;
        self.collections.owners.insert(
            id,
            Collection {
                kind,
                lookup: HashMap::new(),
                slots: BTreeMap::new(),
                next: 0,
            },
        );
        if let Some(input) = arguments.first()
            && !matches!(input, JsValue::Null | JsValue::Undefined)
        {
            for item in self.iterable_snapshot(input)? {
                let (key, value) = if kind.set() {
                    (item, JsValue::Undefined)
                } else {
                    if !matches!(item, JsValue::Object(_)) {
                        return Err(JsError::type_error("map iterator must yield entry objects"));
                    }
                    (
                        self.get_property(&item, "0")?,
                        self.get_property(&item, "1")?,
                    )
                };
                self.collection_insert(id, kind, key, value)?;
            }
        }
        Ok(CallOutcome::Value(JsValue::Object(id)))
    }

    fn collection_insert(
        &mut self,
        id: ObjectId,
        kind: Kind,
        key: JsValue,
        value: JsValue,
    ) -> Result<(), JsError> {
        if kind.weak() {
            match &key {
                JsValue::Object(_) => {}
                JsValue::Symbol(_)
                    if !self
                        .symbol_registry
                        .values()
                        .any(|registered| strict_equal(registered, &key)) => {}
                _ => {
                    return Err(JsError::type_error(
                        "weak key must be an object or unregistered symbol",
                    ));
                }
            }
        }
        let key = if matches!(key, JsValue::Number(n) if n == 0.0) {
            JsValue::Number(0.0)
        } else {
            key
        };
        let data = self
            .collections
            .owners
            .get_mut(&id)
            .expect("validated collection");
        let index = Key(key);
        if let Some(position) = data.lookup.get(&index) {
            data.slots
                .get_mut(position)
                .expect("live insertion position")
                .1 = value;
            return Ok(());
        }
        if data.slots.len() >= MAX_ENTRIES || self.collections.entries >= self.object_budget {
            return Err(JsError::execution_limit("collection entry budget exceeded"));
        }
        let position = data.next;
        data.next = data
            .next
            .checked_add(1)
            .ok_or_else(|| JsError::execution_limit("collection position exhausted"))?;
        data.slots.insert(position, (index.0.clone(), value));
        data.lookup.insert(index, position);
        self.collections.entries += 1;
        Ok(())
    }

    fn advance_collection(&self, cursor: &mut Cursor) -> Option<(JsValue, JsValue)> {
        let data = self.collections.owners.get(&cursor.owner?)?;
        let Some((&position, (key, value))) = data.slots.range(cursor.next..).next() else {
            cursor.owner = None;
            return None;
        };
        cursor.next = position + 1;
        let value = if data.kind.set() { key } else { value };
        Some((key.clone(), value.clone()))
    }

    fn next_collection_value(&mut self, cursor: &mut Cursor) -> Result<Option<JsValue>, JsError> {
        let Some((key, value)) = self.advance_collection(cursor) else {
            return Ok(None);
        };
        Ok(Some(match cursor.method {
            Method::Keys => key,
            Method::Values => value,
            _ => JsValue::Object(self.allocate_object(
                ObjectKind::Array,
                Some(self.array_prototype),
                HashMap::from([
                    ("length".into(), JsValue::Number(2.0)),
                    ("0".into(), key),
                    ("1".into(), value),
                ]),
            )?),
        }))
    }

    // OPBrowser snapshots for-of inputs. Explicit iterators and forEach
    // use live positions and see appends until the cursor reaches the end.
    pub(super) fn collection_values(
        &mut self,
        id: ObjectId,
    ) -> Result<Option<Vec<JsValue>>, JsError> {
        let mut cursor = if let Some(data) = self
            .collections
            .owners
            .get(&id)
            .filter(|data| !data.kind.weak())
        {
            Cursor {
                owner: Some(id),
                next: 0,
                method: data.kind.iteration(),
            }
        } else if let Some(cursor) = self.collections.iterators.get(&id) {
            *cursor
        } else {
            return Ok(None);
        };
        let mut values = Vec::new();
        while let Some(value) = self.next_collection_value(&mut cursor)? {
            values.push(value);
        }
        if let Some(stored) = self.collections.iterators.get_mut(&id) {
            *stored = cursor;
        }
        Ok(Some(values))
    }

    pub(super) fn call_collection(
        &mut self,
        op: Op,
        this: JsValue,
        arguments: Vec<JsValue>,
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        let Op::Method(kind, method) = op else {
            match op {
                Op::Identity => return Ok(CallOutcome::Value(this)),
                Op::Next => {
                    let JsValue::Object(id) = this else {
                        return Err(JsError::type_error("invalid iterator receiver"));
                    };
                    let mut cursor = *self
                        .collections
                        .iterators
                        .get(&id)
                        .ok_or_else(|| JsError::type_error("invalid iterator receiver"))?;
                    let value = self.next_collection_value(&mut cursor)?;
                    self.collections.iterators.insert(id, cursor);
                    let result = self.allocate_object(
                        ObjectKind::Ordinary,
                        Some(self.object_prototype),
                        HashMap::from([
                            ("done".into(), JsValue::Boolean(value.is_none())),
                            ("value".into(), value.unwrap_or(JsValue::Undefined)),
                        ]),
                    )?;
                    return Ok(CallOutcome::Value(JsValue::Object(result)));
                }
                _ => return Err(JsError::type_error("collection constructor requires new")),
            }
        };
        let JsValue::Object(id) = this else {
            return Err(JsError::type_error("invalid collection receiver"));
        };
        let data = self
            .collections
            .owners
            .get_mut(&id)
            .filter(|data| data.kind == kind)
            .ok_or_else(|| JsError::type_error("incompatible collection receiver"))?;
        let mut args = arguments.into_iter();
        let first = args.next().unwrap_or(JsValue::Undefined);
        let value = match method {
            Method::Insert => {
                let value = if kind.set() {
                    JsValue::Undefined
                } else {
                    args.next().unwrap_or(JsValue::Undefined)
                };
                self.collection_insert(id, kind, first, value)?;
                this
            }
            Method::Get => data
                .lookup
                .get(&Key(first))
                .and_then(|pos| data.slots.get(pos))
                .map_or(JsValue::Undefined, |(_, value)| value.clone()),
            Method::Has => JsValue::Boolean(data.lookup.contains_key(&Key(first))),
            Method::Delete => {
                let removed = data.lookup.remove(&Key(first));
                if let Some(position) = removed {
                    data.slots.remove(&position);
                    self.collections.entries -= 1;
                }
                JsValue::Boolean(removed.is_some())
            }
            Method::Clear => {
                self.collections.entries -= data.slots.len();
                data.lookup.clear();
                data.slots.clear();
                JsValue::Undefined
            }
            Method::Size => JsValue::Number(data.slots.len() as f64),
            Method::Keys | Method::Values | Method::Entries => {
                let iterator = self.allocate_object(
                    ObjectKind::Ordinary,
                    self.collections.iterator_prototype,
                    HashMap::new(),
                )?;
                self.collections.iterators.insert(
                    iterator,
                    Cursor {
                        owner: Some(id),
                        next: 0,
                        method,
                    },
                );
                JsValue::Object(iterator)
            }
            Method::ForEach => {
                if !matches!(first, JsValue::Object(cb) if self.object(cb)?.function.is_some()) {
                    return Err(JsError::type_error("forEach callback must be callable"));
                }
                let receiver = args.next().unwrap_or(JsValue::Undefined);
                let mut cursor = Cursor {
                    owner: Some(id),
                    next: 0,
                    method,
                };
                let mut count = 0;
                while let Some((key, value)) = self.advance_collection(&mut cursor) {
                    count += 1;
                    if count > MAX_ENTRIES {
                        return Err(JsError::execution_limit(
                            "collection iteration budget exceeded",
                        ));
                    }
                    if let outcome @ CallOutcome::Thrown(_) = self.call_value(
                        first.clone(),
                        receiver.clone(),
                        vec![value, key, this.clone()],
                        steps,
                        depth + 1,
                    )? {
                        return Ok(outcome);
                    }
                }
                JsValue::Undefined
            }
        };
        Ok(CallOutcome::Value(value))
    }
}
