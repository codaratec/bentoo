// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Formal YAML parsing with budgets charged during alias expansion, before a
//! serde Value tree can duplicate a large anchored scalar thousands of times.
use super::invalid;
use serde::de::{self, DeserializeSeed, MapAccess, SeqAccess, Visitor};
use serde_yaml_ng::{Mapping, Number, Value};
use std::{fmt, io};
#[derive(Default)]
struct Budget {
    nodes: usize,
    bytes: usize,
}
struct Seed<'a> {
    budget: &'a mut Budget,
    depth: usize,
}
impl Seed<'_> {
    fn charge<E: de::Error>(&mut self, bytes: usize) -> Result<(), E> {
        self.budget.nodes += 1;
        self.budget.bytes = self
            .budget
            .bytes
            .checked_add(bytes)
            .ok_or_else(|| E::custom("YAML byte budget"))?;
        if self.depth > 64 || self.budget.nodes > 100000 || self.budget.bytes > 16 << 20 {
            return Err(E::custom("YAML expanded structure budget exceeded"));
        }
        Ok(())
    }
}
impl<'de> DeserializeSeed<'de> for Seed<'_> {
    type Value = Value;
    fn deserialize<D: de::Deserializer<'de>>(mut self, d: D) -> Result<Value, D::Error> {
        self.charge(0)?;
        d.deserialize_any(self)
    }
}
impl<'de> Visitor<'de> for Seed<'_> {
    type Value = Value;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("bounded GitHub CI YAML data")
    }
    fn visit_bool<E: de::Error>(self, v: bool) -> Result<Value, E> {
        Ok(Value::Bool(v))
    }
    fn visit_i64<E: de::Error>(self, v: i64) -> Result<Value, E> {
        Ok(Value::Number(Number::from(v)))
    }
    fn visit_u64<E: de::Error>(self, v: u64) -> Result<Value, E> {
        Ok(Value::Number(Number::from(v)))
    }
    fn visit_f64<E: de::Error>(self, v: f64) -> Result<Value, E> {
        if !v.is_finite() {
            return Err(E::custom("nonfinite YAML number"));
        }
        Ok(Value::Number(Number::from(v)))
    }
    fn visit_str<E: de::Error>(mut self, v: &str) -> Result<Value, E> {
        self.charge(v.len())?;
        Ok(Value::String(v.into()))
    }
    fn visit_string<E: de::Error>(mut self, v: String) -> Result<Value, E> {
        self.charge(v.len())?;
        Ok(Value::String(v))
    }
    fn visit_unit<E: de::Error>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_none<E: de::Error>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Value, A::Error> {
        let mut out = vec![];
        while let Some(v) = a.next_element_seed(Seed {
            budget: self.budget,
            depth: self.depth + 1,
        })? {
            out.push(v);
        }
        Ok(Value::Sequence(out))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Value, A::Error> {
        let mut out = Mapping::new();
        while let Some(k) = a.next_key_seed(Seed {
            budget: self.budget,
            depth: self.depth + 1,
        })? {
            if !k.is_string() {
                return Err(de::Error::custom("CI mapping keys must be strings"));
            }
            let v = a.next_value_seed(Seed {
                budget: self.budget,
                depth: self.depth + 1,
            })?;
            if out.insert(k, v).is_some() {
                return Err(de::Error::custom("duplicate CI YAML key"));
            }
        }
        Ok(Value::Mapping(out))
    }
}
pub(super) fn parse(text: &str, source: &str) -> io::Result<serde_json::Value> {
    let mut documents = serde_yaml_ng::Deserializer::from_str(text);
    let d = documents
        .next()
        .ok_or_else(|| invalid(format!("{source}: empty YAML")))?;
    let mut y = Seed {
        budget: &mut Budget::default(),
        depth: 0,
    }
    .deserialize(d)
    .map_err(|e| invalid(format!("{source}: {e}")))?;
    if documents.next().is_some() {
        return Err(invalid(format!(
            "{source}: multiple YAML documents are not a CI file"
        )));
    }
    y.apply_merge()
        .map_err(|e| invalid(format!("{source}: invalid YAML merge: {e}")))?;
    let v = serde_json::to_value(y).map_err(|e| invalid(format!("{source}: {e}")))?;
    if !v.is_object() {
        return Err(invalid(format!("{source}: CI document must be mapping")));
    }
    Ok(v)
}
