//! Bounded script URL values. This module has no network or navigation hooks.
use super::*;
mod record;
use record::{Record, decode, encode};

const MAX_BYTES: usize = 65_536;
const MAX_PAIRS: usize = 4096;
type Pairs = Vec<(String, String)>;

#[derive(Debug, Clone)]
pub(super) struct Params {
    pub owner: Option<ObjectId>,
    pairs: Pairs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Op {
    Url,
    Params,
    UrlString,
    Parse,
    CanParse,
    Method(&'static str),
}

fn invalid() -> JsError {
    JsError::type_error("invalid URL")
}
fn limit() -> JsError {
    JsError::execution_limit("URL or query parameter budget exceeded")
}

fn parse_query(query: &str) -> Result<Pairs, JsError> {
    let mut pairs = Vec::new();
    for pair in query.split('&').filter(|s| !s.is_empty()) {
        if pairs.len() >= MAX_PAIRS {
            return Err(limit());
        }
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        pairs.push((decode(key, true), decode(value, true)));
    }
    Ok(pairs)
}

fn serialize(pairs: &Pairs) -> Result<String, JsError> {
    if pairs.len() > MAX_PAIRS {
        return Err(limit());
    }
    let mut result = String::new();
    for (key, value) in pairs {
        if !result.is_empty() {
            result.push('&');
        }
        result.push_str(&encode(key, true, ""));
        result.push('=');
        result.push_str(&encode(value, true, ""));
        if result.len() > MAX_BYTES {
            return Err(limit());
        }
    }
    Ok(result)
}

impl JsRuntime {
    pub(super) fn install_urls(&mut self) -> Result<(), JsError> {
        for (name, op) in [("URL", Op::Url), ("URLSearchParams", Op::Params)] {
            let ctor = self.allocate_lifecycle_method(name, BuiltinFunction::Url(op))?;
            let proto = self.allocate_object(
                ObjectKind::Ordinary,
                Some(self.object_prototype),
                HashMap::new(),
            )?;
            self.url_method(ctor, "prototype", proto)?;
            self.url_method(proto, "constructor", ctor)?;
            self.object_mut(ctor)?.properties.insert(
                "length".into(),
                JsValue::Number(if op == Op::Url { 1.0 } else { 0.0 }),
            );
            if op == Op::Url {
                for (target, name, method) in [
                    (proto, "toString", Op::UrlString),
                    (proto, "toJSON", Op::UrlString),
                    (ctor, "canParse", Op::CanParse),
                    (ctor, "parse", Op::Parse),
                ] {
                    let func =
                        self.allocate_lifecycle_method(name, BuiltinFunction::Url(method))?;
                    self.url_method(target, name, func)?;
                }
            } else {
                for name in [
                    "toString", "append", "delete", "set", "get", "getAll", "has", "sort",
                    "entries", "keys", "values", "forEach",
                ] {
                    let func = self
                        .allocate_lifecycle_method(name, BuiltinFunction::Url(Op::Method(name)))?;
                    self.url_method(proto, name, func)?;
                }
            }
            self.install_global_binding(name, JsValue::Object(ctor), true, VariableKind::Var);
        }
        Ok(())
    }

    fn url_method(&mut self, id: ObjectId, name: &str, value: ObjectId) -> Result<(), JsError> {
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

    fn url_proto(&self, name: &str) -> Result<ObjectId, JsError> {
        if let Some(JsValue::Object(ctor)) = self.global(name)
            && let JsValue::Object(id) = self.get_object_property(*ctor, "prototype")?
        {
            return Ok(id);
        }
        Err(invalid())
    }

    pub(super) fn url_text(&self, value: &JsValue) -> Result<String, JsError> {
        if let JsValue::Object(id) = value {
            if let Some(params) = self.url_params.get(id) {
                return serialize(&params.pairs);
            }
            if self.object(*id)?.kind == ObjectKind::Url {
                return Ok(self.get_object_property(*id, "href")?.to_js_string());
            }
        }
        if matches!(value, JsValue::Symbol(_)) {
            return Err(JsError::type_error(
                "cannot convert a Symbol to a URL string",
            ));
        }
        let text = value.to_js_string();
        if text.len() > MAX_BYTES {
            return Err(limit());
        }
        Ok(text)
    }

    fn parse_url_args(&self, args: &[JsValue]) -> Result<Option<Record>, JsError> {
        let input = self.url_text(args.first().ok_or_else(invalid)?)?;
        let base = match args.get(1) {
            Some(value) if !matches!(value, JsValue::Undefined) => {
                let Some(base) = Record::parse(&self.url_text(value)?, None) else {
                    return Ok(None);
                };
                Some(base)
            }
            _ => None,
        };
        Ok(Record::parse(&input, base))
    }

    fn create_url(&mut self, value: Record) -> Result<JsValue, JsError> {
        let id = self.allocate_object(
            ObjectKind::Url,
            Some(self.url_proto("URL")?),
            HashMap::new(),
        )?;
        let params =
            self.create_params(parse_query(value.query.as_deref().unwrap_or(""))?, Some(id))?;
        self.object_mut(id)?
            .properties
            .insert("searchParams".into(), JsValue::Object(params));
        self.set_property_attributes(
            id,
            PropertyKey::Name("searchParams".into()),
            PropertyAttributes {
                writable: false,
                enumerable: true,
                configurable: false,
            },
        )?;
        self.store_url(id, &value)?;
        Ok(JsValue::Object(id))
    }

    fn store_url(&mut self, id: ObjectId, url: &Record) -> Result<(), JsError> {
        if url.href().len() > MAX_BYTES {
            return Err(limit());
        }
        let obj = self.object_mut(id)?;
        for (name, value) in url.properties() {
            obj.properties.insert(name.into(), JsValue::String(value));
        }
        Ok(())
    }

    pub(super) fn set_url_property(
        &mut self,
        id: ObjectId,
        key: &str,
        value: &JsValue,
    ) -> Result<bool, JsError> {
        if matches!(key, "origin" | "searchParams") {
            return Ok(true);
        }
        if !matches!(
            key,
            "protocol"
                | "host"
                | "hostname"
                | "port"
                | "href"
                | "username"
                | "password"
                | "pathname"
                | "search"
                | "hash"
        ) {
            return Ok(false);
        }
        let mut url =
            Record::parse(&self.url_text(&JsValue::Object(id))?, None).ok_or_else(invalid)?;
        url.set(key, &self.url_text(value)?)?;
        if matches!(key, "search" | "href") {
            let JsValue::Object(params) = self.get_object_property(id, "searchParams")? else {
                return Err(invalid());
            };
            let pairs = parse_query(url.query.as_deref().unwrap_or(""))?;
            self.store_url(id, &url)?;
            self.replace_pairs(params, pairs)?;
        } else {
            self.store_url(id, &url)?;
        }
        Ok(true)
    }

    fn create_params(
        &mut self,
        pairs: Pairs,
        owner: Option<ObjectId>,
    ) -> Result<ObjectId, JsError> {
        let id = self.allocate_object(
            ObjectKind::Ordinary,
            Some(self.url_proto("URLSearchParams")?),
            HashMap::new(),
        )?;
        self.url_params.insert(
            id,
            Params {
                owner,
                pairs: vec![],
            },
        );
        self.replace_pairs(id, pairs)?;
        self.set_property_attributes(
            id,
            PropertyKey::Name("size".into()),
            PropertyAttributes {
                writable: false,
                enumerable: false,
                configurable: false,
            },
        )?;
        Ok(id)
    }
    fn replace_pairs(&mut self, id: ObjectId, pairs: Pairs) -> Result<(), JsError> {
        self.object_mut(id)?
            .properties
            .insert("size".into(), JsValue::Number(pairs.len() as f64));
        self.url_params.get_mut(&id).ok_or_else(invalid)?.pairs = pairs;
        Ok(())
    }

    fn params_input(&mut self, input: Option<&JsValue>) -> Result<Pairs, JsError> {
        let Some(input) = input else {
            return Ok(vec![]);
        };
        if matches!(input, JsValue::Undefined) {
            return Ok(vec![]);
        }
        if let JsValue::Object(id) = input {
            if let Some(data) = self.url_params.get(id) {
                return Ok(data.pairs.clone());
            }
            let mut pairs = Vec::new();
            let mut bytes = 0;
            let mut add = |k: String, v: String| -> Result<(), JsError> {
                bytes += k.len() + v.len();
                if bytes > MAX_BYTES || pairs.len() >= MAX_PAIRS {
                    return Err(limit());
                }
                pairs.push((k, v));
                Ok(())
            };
            if self.object(*id)?.kind == ObjectKind::Array {
                for row in self.iterable_snapshot(input)? {
                    let row = self.iterable_snapshot(&row)?;
                    if row.len() != 2 {
                        return Err(JsError::type_error("expected a query name/value pair"));
                    }
                    add(self.url_text(&row[0])?, self.url_text(&row[1])?)?;
                }
            } else {
                for name in self.own_names(input, false)? {
                    let value = self.get_property(input, &name)?;
                    add(name, self.url_text(&value)?)?;
                }
            }
            serialize(&pairs)?;
            Ok(pairs)
        } else {
            let text = self.url_text(input)?;
            parse_query(text.strip_prefix('?').unwrap_or(&text))
        }
    }

    pub(super) fn construct_url(
        &mut self,
        op: Op,
        args: &[JsValue],
    ) -> Result<CallOutcome, JsError> {
        Ok(CallOutcome::Value(match op {
            Op::Url => self.create_url(self.parse_url_args(args)?.ok_or_else(invalid)?)?,
            Op::Params => {
                let pairs = self.params_input(args.first())?;
                JsValue::Object(self.create_params(pairs, None)?)
            }
            _ => return Err(JsError::type_error("URL method is not a constructor")),
        }))
    }

    pub(super) fn params_entries(&mut self, id: ObjectId) -> Result<Vec<JsValue>, JsError> {
        let params = self.url_params.get(&id).ok_or_else(invalid)?.pairs.clone();
        params
            .into_iter()
            .map(|(key, value)| {
                self.js_array_from_values(vec![JsValue::String(key), JsValue::String(value)])
            })
            .collect()
    }

    pub(super) fn call_url(
        &mut self,
        op: Op,
        receiver: JsValue,
        args: Vec<JsValue>,
        steps: &mut usize,
        depth: usize,
    ) -> Result<CallOutcome, JsError> {
        if matches!(op, Op::Parse | Op::CanParse) {
            let url = self.parse_url_args(&args)?;
            return Ok(CallOutcome::Value(if op == Op::CanParse {
                JsValue::Boolean(url.is_some())
            } else if let Some(url) = url {
                self.create_url(url)?
            } else {
                JsValue::Null
            }));
        }
        let JsValue::Object(id) = receiver else {
            return Err(invalid());
        };
        if op == Op::UrlString && self.object(id)?.kind == ObjectKind::Url {
            return Ok(CallOutcome::Value(JsValue::String(
                self.url_text(&receiver)?,
            )));
        }
        let Op::Method(method) = op else {
            return Err(JsError::type_error("URL constructor requires new"));
        };
        if !self.url_params.contains_key(&id) {
            return Err(JsError::type_error("incompatible URLSearchParams receiver"));
        }
        if method == "forEach" {
            let Some(callback @ JsValue::Object(f)) = args.first() else {
                return Err(JsError::type_error("expected callback"));
            };
            if self.object(*f)?.function.is_none() {
                return Err(JsError::type_error("expected callback"));
            }
            let this = args.get(1).cloned().unwrap_or(JsValue::Undefined);
            for index in 0..=MAX_PAIRS {
                let Some((key, value)) = self.url_params[&id].pairs.get(index).cloned() else {
                    break;
                };
                if index == MAX_PAIRS {
                    return Err(limit());
                }
                if let CallOutcome::Thrown(e) = self.call_value(
                    callback.clone(),
                    this.clone(),
                    vec![
                        JsValue::String(value),
                        JsValue::String(key),
                        receiver.clone(),
                    ],
                    steps,
                    depth + 1,
                )? {
                    return Ok(CallOutcome::Thrown(e));
                }
            }
            return Ok(CallOutcome::Value(JsValue::Undefined));
        }
        let params = &self.url_params[&id];
        let arg = |i: usize| {
            self.url_text(
                args.get(i)
                    .ok_or_else(|| JsError::type_error("missing query argument"))?,
            )
        };
        let out = match method {
            "toString" => JsValue::String(serialize(&params.pairs)?),
            "entries" => {
                let entries = self.params_entries(id)?;
                self.js_array_from_values(entries)?
            }
            "keys" | "values" => self.js_array_from_values(
                params
                    .pairs
                    .iter()
                    .map(|(k, v)| JsValue::String(if method == "keys" { k } else { v }.clone()))
                    .collect(),
            )?,
            "get" | "getAll" | "has" => {
                let name = arg(0)?;
                let filter =
                    if method == "has" && !matches!(args.get(1), None | Some(JsValue::Undefined)) {
                        Some(arg(1)?)
                    } else {
                        None
                    };
                let mut values = params
                    .pairs
                    .iter()
                    .filter(|(k, _)| *k == name)
                    .map(|(_, v)| v);
                match method {
                    "get" => values
                        .next()
                        .map_or(JsValue::Null, |v| JsValue::String(v.clone())),
                    "has" => {
                        JsValue::Boolean(values.any(|v| filter.as_ref().is_none_or(|s| s == v)))
                    }
                    _ => {
                        self.js_array_from_values(values.cloned().map(JsValue::String).collect())?
                    }
                }
            }
            _ => {
                let mut pairs = params.pairs.clone();
                match method {
                    "append" => pairs.push((arg(0)?, arg(1)?)),
                    "delete" => {
                        let name = arg(0)?;
                        let value = if matches!(args.get(1), None | Some(JsValue::Undefined)) {
                            None
                        } else {
                            Some(arg(1)?)
                        };
                        pairs.retain(|(k, v)| *k != name || value.as_ref().is_some_and(|s| s != v));
                    }
                    "set" => {
                        let (name, value) = (arg(0)?, arg(1)?);
                        if let Some(i) = pairs.iter().position(|(k, _)| k == &name) {
                            pairs[i].1 = value;
                            let mut seen = false;
                            pairs
                                .retain(|(k, _)| *k != name || !std::mem::replace(&mut seen, true));
                        } else {
                            pairs.push((name, value));
                        }
                    }
                    "sort" => pairs.sort_by(|x, y| x.0.encode_utf16().cmp(y.0.encode_utf16())),
                    _ => unreachable!(),
                }
                let query = serialize(&pairs)?;
                if let Some(owner) = params.owner {
                    let mut url = Record::parse(&self.url_text(&JsValue::Object(owner))?, None)
                        .ok_or_else(invalid)?;
                    url.query = (!query.is_empty()).then_some(query);
                    self.store_url(owner, &url)?;
                }
                self.replace_pairs(id, pairs)?;
                JsValue::Undefined
            }
        };
        Ok(CallOutcome::Value(out))
    }
}
