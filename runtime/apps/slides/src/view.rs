// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors

//! DOM-free counterparts of slides Store::reconcileView/goTo/goToLinear.
//! Consume only a caller-supplied projection; no document handle is required.

use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Debug)]
struct Fault {
    code: &'static str,
    message: &'static str,
}
type Result<T> = std::result::Result<T, Fault>;
fn fault(code: &'static str, message: &'static str) -> Fault {
    Fault { code, message }
}

pub(crate) fn dispatch(request: &Value) -> Option<Value> {
    let result = match request.get("op").and_then(Value::as_str)? {
        "view" | "slides.view" => reconcile(request),
        "navigate" | "slides.navigate" => navigate(request),
        _ => return None,
    };
    Some(match result {
        Ok(value) => value,
        Err(error) => json!({"ok": false, "error": {"code": error.code, "message": error.message}}),
    })
}

fn slides(request: &Value) -> Result<&Vec<Value>> {
    let slides = request
        .get("doc")
        .and_then(|doc| doc.get("slides"))
        .and_then(Value::as_array)
        .ok_or_else(|| fault("invalid_view", "doc.slides must be an array"))?;
    if slides
        .iter()
        .any(|slide| slide.get("id").and_then(Value::as_str).is_none())
    {
        return Err(fault("invalid_view", "every slide must have a string id"));
    }
    Ok(slides)
}

fn strings(value: Option<&Value>) -> Result<Vec<&str>> {
    value
        .and_then(Value::as_array)
        .ok_or_else(|| {
            fault(
                "invalid_view",
                "slideIds and selection must be string arrays",
            )
        })?
        .iter()
        .map(|value| {
            value.as_str().ok_or_else(|| {
                fault(
                    "invalid_view",
                    "slideIds and selection must be string arrays",
                )
            })
        })
        .collect()
}

fn index(value: Option<&Value>) -> Result<f64> {
    value
        .and_then(Value::as_f64)
        .filter(|value| value.is_finite())
        .ok_or_else(|| fault("invalid_index", "index must be a finite number"))
}

struct Snapshot<'a> {
    slide_ids: Vec<&'a str>,
    current_index: f64,
    current_id: Option<&'a Value>,
}

fn snapshot(value: &Value) -> Result<Snapshot<'_>> {
    if !value.is_object() {
        return Err(fault("invalid_view", "view snapshot must be an object"));
    }
    let current_id = value.get("currentId");
    if current_id.is_some_and(|id| !id.is_string() && !id.is_null()) {
        return Err(fault("invalid_view", "currentId must be a string or null"));
    }
    Ok(Snapshot {
        slide_ids: strings(value.get("slideIds"))?,
        current_index: index(value.get("currentIndex"))?,
        current_id,
    })
}

// Array.prototype.slice bounds: truncate toward zero, resolve a negative bound
// relative to the array end, then clamp. Ordinary captureView indices are whole
// nonnegative numbers, but this retains JavaScript's edge-case behavior too.
fn slice_bound(value: f64, len: usize) -> usize {
    let integer = value.trunc();
    if integer < 0.0 {
        (len as f64 + integer).max(0.0) as usize
    } else {
        integer.min(len as f64) as usize
    }
}

fn clamped(value: f64, len: usize) -> f64 {
    value.min(len as f64 - 1.0).max(0.0)
}

fn array_index(value: f64) -> Option<usize> {
    (value >= 0.0 && value.fract() == 0.0 && value <= usize::MAX as f64).then_some(value as usize)
}

// Keep integer responses represented as JSON integers, while direct navigation
// retains Math.min/Math.max's fractional-number behavior rather than rounding.
fn number(value: f64) -> Value {
    if value.fract() == 0.0 && value >= i64::MIN as f64 && value < i64::MAX as f64 {
        json!(value as i64)
    } else {
        json!(value)
    }
}

fn reconcile(request: &Value) -> Result<Value> {
    let slides = slides(request)?;
    let before = snapshot(
        request
            .get("before")
            .ok_or_else(|| fault("invalid_view", "before snapshot is required"))?,
    )?;
    let preferred = match request.get("preferred") {
        Some(value) => snapshot(value)?,
        None => snapshot(request.get("before").expect("before already validated"))?,
    };
    let selection = strings(request.get("selection"))?;

    // JavaScript Map construction overwrites earlier positions for duplicate
    // slide ids: the LAST slide with an id wins, not the first match.
    let by_id: BTreeMap<&str, usize> = slides
        .iter()
        .enumerate()
        .map(|(position, slide)| (slide["id"].as_str().expect("id validated"), position))
        .collect();

    let direct = preferred
        .current_id
        .and_then(Value::as_str)
        .and_then(|id| by_id.get(id));
    let next = if let Some(position) = direct {
        *position as f64
    } else {
        let after = slice_bound(preferred.current_index + 1.0, preferred.slide_ids.len());
        let before_end = slice_bound(preferred.current_index, preferred.slide_ids.len());
        let neighbour = preferred.slide_ids[after..]
            .iter()
            .find_map(|id| by_id.get(id))
            .or_else(|| {
                preferred.slide_ids[..before_end]
                    .iter()
                    .rev()
                    .find_map(|id| by_id.get(id))
            });
        neighbour.map_or_else(
            || clamped(preferred.current_index, slides.len()),
            |position| *position as f64,
        )
    };

    let slide = array_index(next).and_then(|position| slides.get(position));
    let current_changed = slide.and_then(|slide| slide.get("id")) != before.current_id;
    let selected: Vec<&str> = if current_changed {
        Vec::new()
    } else {
        let elements = slide
            .and_then(|slide| slide.get("elements"))
            .and_then(Value::as_array);
        selection
            .iter()
            .copied()
            .filter(|id| {
                elements.is_some_and(|elements| {
                    elements
                        .iter()
                        .any(|element| element.get("id").and_then(Value::as_str) == Some(*id))
                })
            })
            .collect()
    };
    let selection_changed = current_changed || selected != selection;
    Ok(json!({
        "ok": true,
        "view": {
            "currentIndex": number(next),
            "selection": selected,
            "currentChanged": current_changed,
            "selectionChanged": selection_changed,
            "clearHover": current_changed,
        }
    }))
}

fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(value)) => *value,
        Some(Value::String(value)) => !value.is_empty(),
        Some(Value::Number(value)) => value.as_f64().is_some_and(|value| value != 0.0),
        Some(Value::Array(_) | Value::Object(_)) => true,
    }
}

fn navigate(request: &Value) -> Result<Value> {
    let slides = slides(request)?;
    let current = index(request.get("index"))?;
    let Some(direction) = request.get("dir") else {
        return Ok(json!({"ok": true, "index": number(clamped(current, slides.len()))}));
    };
    let direction = direction
        .as_f64()
        .filter(|direction| *direction == 1.0 || *direction == -1.0)
        .ok_or_else(|| fault("invalid_direction", "dir must be 1 or -1"))?;
    if current.fract() != 0.0 {
        return Err(fault(
            "invalid_index",
            "linear navigation index must be an integer",
        ));
    }
    let mut candidate = current + direction;
    while candidate >= 0.0 && candidate < slides.len() as f64 {
        let slide = &slides[candidate as usize];
        // model.ts inLinearFlow: !s.stateOf && !s.hidden. `unnumbered` and
        // present.numberHidden only affect numbering, never the linear walk.
        if !truthy(slide.get("stateOf")) && !truthy(slide.get("hidden")) {
            return Ok(json!({"ok": true, "index": number(candidate)}));
        }
        candidate += direction;
    }
    Ok(json!({"ok": true, "index": number(current)}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reconcile_view(doc: Value, before: Value, selection: Value) -> Value {
        reconcile(&json!({"doc":doc, "before":before, "selection":selection})).unwrap()["view"]
            .clone()
    }

    #[test]
    fn surviving_current_slide_keeps_selection_after_deleting_a_prior_slide() {
        let view = reconcile_view(
            json!({"slides":[{"id":"第二页🦀", "elements":[{"id":"标题"}]}]}),
            json!({"slideIds":["第一页","第二页🦀"], "currentIndex":1, "currentId":"第二页🦀"}),
            json!(["标题", "deleted", "标题"]),
        );
        assert_eq!(view["currentIndex"], 0);
        assert_eq!(view["selection"], json!(["标题", "标题"]));
        assert_eq!(view["currentChanged"], false);
        assert_eq!(view["selectionChanged"], true);
        assert_eq!(view["clearHover"], false);
    }

    #[test]
    fn deleted_current_prefers_next_neighbour_then_previous_then_clamped_index() {
        let before = json!({"slideIds":["a","b","c","d"],"currentIndex":1,"currentId":"b"});
        let view = reconcile_view(
            json!({"slides":[{"id":"a"},{"id":"d"}]}),
            before.clone(),
            json!(["element"]),
        );
        assert_eq!(view["currentIndex"], 1);
        assert_eq!(view["selection"], json!([]));
        assert_eq!(view["currentChanged"], true);
        assert_eq!(view["selectionChanged"], true);
        assert_eq!(view["clearHover"], true);
        assert_eq!(
            reconcile_view(json!({"slides":[{"id":"a"}]}), before.clone(), json!([]))
                ["currentIndex"],
            0
        );
        assert_eq!(
            reconcile_view(
                json!({"slides":[{"id":"x"},{"id":"y"},{"id":"z"}]}),
                before,
                json!([])
            )["currentIndex"],
            1
        );
    }

    #[test]
    fn duplicate_slide_ids_use_last_map_position_and_selection_is_a_filter() {
        let doc = json!({"slides":[{"id":"same","elements":[{"id":"wrong"}]},{"id":"same","elements":[{"id":"x"},{"id":"x"},{"id":"y"}]}]});
        let view = reconcile_view(
            doc,
            json!({"slideIds":["same"],"currentIndex":0,"currentId":"same"}),
            json!(["x", "x", "y", "missing"]),
        );
        assert_eq!(view["currentIndex"], 1);
        assert_eq!(view["selection"], json!(["x", "x", "y"]));
        assert_eq!(view["currentChanged"], false);
    }

    #[test]
    fn preferred_history_view_can_restore_another_slide_without_resurrecting_selection() {
        let response = reconcile(&json!({
            "doc":{"slides":[{"id":"a","elements":[{"id":"x"}]},{"id":"b","elements":[]}]},
            "before":{"slideIds":["b"],"currentIndex":0,"currentId":"b"},
            "preferred":{"slideIds":["a","b"],"currentIndex":0,"currentId":"a"},
            "selection":["x"], "hoverPreview":"visible",
        }))
        .unwrap();
        assert_eq!(response["view"]["currentIndex"], 0);
        assert_eq!(response["view"]["selection"], json!([]));
        assert_eq!(response["view"]["clearHover"], true);
    }

    #[test]
    fn empty_slides_preserve_undefined_id_comparison_and_zero_index() {
        let absent = reconcile_view(
            json!({"slides":[]}),
            json!({"slideIds":[],"currentIndex":0}),
            json!([]),
        );
        assert_eq!(
            absent,
            json!({"currentIndex":0,"selection":[],"currentChanged":false,"selectionChanged":false,"clearHover":false})
        );
        let removed = reconcile_view(
            json!({"slides":[]}),
            json!({"slideIds":["a"],"currentIndex":8,"currentId":"a"}),
            json!(["x"]),
        );
        assert_eq!(removed["currentIndex"], 0);
        assert_eq!(removed["currentChanged"], true);
    }

    #[test]
    fn navigation_clamps_direct_indices_and_skips_hidden_and_states_in_both_directions() {
        let doc = json!({"slides":[
            {"id":"首页"}, {"id":"状态","stateOf":"首页"},
            {"id":"隐藏","hidden":true}, {"id":"末页🦀","unnumbered":true},
        ],"present":{"numberHidden":true}});
        for (input, expected) in [(-5.0, 0.0), (100.0, 3.0), (1.5, 1.5)] {
            assert_eq!(
                navigate(&json!({"doc":doc,"index":input})).unwrap()["index"],
                number(expected)
            );
        }
        assert_eq!(
            navigate(&json!({"doc":doc,"index":0,"dir":1})).unwrap()["index"],
            3
        );
        assert_eq!(
            navigate(&json!({"doc":doc,"index":3,"dir":-1})).unwrap()["index"],
            0
        );
        assert_eq!(
            navigate(&json!({"doc":doc,"index":3,"dir":1})).unwrap()["index"],
            3
        );
        assert_eq!(
            navigate(&json!({"doc":{"slides":[]},"index":9})).unwrap()["index"],
            0
        );
        assert_eq!(
            navigate(&json!({"doc":{"slides":[]},"index":0,"dir":1})).unwrap()["index"],
            0
        );
    }

    #[test]
    fn linear_flow_uses_javascript_truthiness_for_optional_fields() {
        let doc = json!({"slides":[{"id":"a"},{"id":"b","stateOf":[],"hidden":false},{"id":"c","stateOf":"","hidden":0}]});
        assert_eq!(
            navigate(&json!({"doc":doc,"index":0,"dir":1})).unwrap()["index"],
            2
        );
    }

    #[test]
    fn malformed_view_requests_fail_without_panics() {
        assert!(reconcile(&json!({"doc":{"slides":[]},"selection":[]})).is_err());
        assert!(navigate(&json!({"doc":{"slides":[]},"index":null})).is_err());
        assert!(navigate(&json!({"doc":{"slides":[null]},"index":0})).is_err());
        assert!(navigate(&json!({"doc":{"slides":[]},"index":0,"dir":0})).is_err());
        assert!(navigate(&json!({"doc":{"slides":[]},"index":0.5,"dir":1})).is_err());
    }
}
