//! The WebAssembly binding of the mathconv engine, for JavaScript in
//! browsers and Node.js. It offers the interface of the Python package:
//! `convert`, and a `Converter` with `convert`, `result` and their batch
//! forms, whose results carry the output, the display flag, where the
//! output was taken from and the fallbacks.
#![allow(
    clippy::needless_pass_by_value,
    reason = "wasm-bindgen passes the arguments of an exported function as owned values"
)]

use std::cell::RefCell;

use js_sys::{Array, Object, TypeError};
use mathconv::{Conversion, Converter as Engine, NameError, OptionValue, Workspace};
use wasm_bindgen::prelude::*;

thread_local! {
    /// The workspace of every conversion; WebAssembly runs one call at a
    /// time.
    static WORKSPACE: RefCell<Workspace> = RefCell::new(Workspace::new());
}

/// A part of the input that a conversion could not convert.
#[wasm_bindgen]
#[derive(Clone)]
pub struct Fallback {
    code: &'static str,
    detail: String,
}

#[wasm_bindgen]
impl Fallback {
    /// The fallback code, such as `unknown-element`.
    #[wasm_bindgen(getter)]
    pub fn code(&self) -> String {
        self.code.to_owned()
    }

    /// The element, entity, character or notation concerned.
    #[wasm_bindgen(getter)]
    pub fn detail(&self) -> String {
        self.detail.clone()
    }
}

/// The result of one conversion.
#[wasm_bindgen(js_name = Result)]
pub struct Outcome {
    output: String,
    display: bool,
    taken_from: &'static str,
    fallbacks: Vec<Fallback>,
}

#[wasm_bindgen(js_class = Result)]
impl Outcome {
    /// The formula in the target format.
    #[wasm_bindgen(getter)]
    pub fn output(&self) -> String {
        self.output.clone()
    }

    /// Whether the formula is a display formula.
    #[wasm_bindgen(getter)]
    pub fn display(&self) -> bool {
        self.display
    }

    /// Where the output came from: `markup`, `annotation` or `alttext`.
    #[wasm_bindgen(getter)]
    pub fn taken_from(&self) -> String {
        self.taken_from.to_owned()
    }

    /// Every fallback, in input order.
    #[wasm_bindgen(getter)]
    pub fn fallbacks(&self) -> Vec<Fallback> {
        self.fallbacks.clone()
    }
}

impl Outcome {
    fn of(conversion: &Conversion<'_>) -> Self {
        Self {
            output: conversion.output.to_owned(),
            display: conversion.display,
            taken_from: conversion.taken_from.name(),
            fallbacks: conversion
                .fallbacks
                .iter()
                .map(|fallback| Fallback {
                    code: fallback.code.name(),
                    detail: fallback.detail.to_owned(),
                })
                .collect(),
        }
    }
}

/// Makes the engine converter for the formats and the options object of
/// a call. A value of the wrong type throws `TypeError`, every other
/// problem `Error`.
fn engine(source: &str, target: &str, options: Option<&Object>) -> Result<Engine, JsValue> {
    /// An option value copied out of JavaScript.
    enum Value {
        Bool(bool),
        Text(String),
        Other,
    }
    let mut copied = Vec::new();
    for entry in options.map(Object::entries).iter().flat_map(Array::iter) {
        let entry = Array::from(&entry);
        let value = entry.get(1);
        let value = if let Some(flag) = value.as_bool() {
            Value::Bool(flag)
        } else if let Some(text) = value.as_string() {
            Value::Text(text)
        } else {
            Value::Other
        };
        copied.push((entry.get(0).as_string().unwrap_or_default(), value));
    }
    let named = copied.iter().map(|(name, value)| {
        let value = match value {
            Value::Bool(flag) => OptionValue::Bool(*flag),
            Value::Text(text) => OptionValue::Text(text),
            Value::Other => OptionValue::Other,
        };
        (name.as_str(), value)
    });
    Engine::from_names(source, target, named).map_err(|error| match error {
        NameError::WrongType { .. } => TypeError::new(&error.to_string()).into(),
        _ => JsError::new(&error.to_string()).into(),
    })
}

fn convert_one<T>(engine: Engine, text: &str, take: fn(&Conversion<'_>) -> T) -> T {
    WORKSPACE.with_borrow_mut(|workspace| take(&engine.convert(text, workspace)))
}

fn output_of(conversion: &Conversion<'_>) -> String {
    conversion.output.to_owned()
}

/// Converts formulas from a source format to a target format.
#[wasm_bindgen]
pub struct Converter {
    engine: Engine,
}

#[wasm_bindgen]
impl Converter {
    /// Makes a converter: `new Converter("mathml", "latex", {delimiters:
    /// "dollar"})`. Every argument can be left out.
    ///
    /// # Errors
    ///
    /// Throws for an unknown format, option or value and for an option
    /// that does not belong to the formats.
    #[wasm_bindgen(constructor)]
    pub fn new(
        source: Option<String>,
        target: Option<String>,
        options: Option<Object>,
    ) -> Result<Converter, JsValue> {
        Ok(Self {
            engine: engine(
                source.as_deref().unwrap_or("mathml"),
                target.as_deref().unwrap_or("latex"),
                options.as_ref(),
            )?,
        })
    }

    /// Converts one formula to a string.
    pub fn convert(&self, text: &str) -> String {
        convert_one(self.engine, text, output_of)
    }

    /// Converts one formula to a `Result`.
    pub fn result(&self, text: &str) -> Outcome {
        convert_one(self.engine, text, Outcome::of)
    }

    /// Converts formulas to strings, in input order.
    pub fn convert_batch(&self, texts: Vec<String>) -> Vec<String> {
        texts.iter().map(|text| self.convert(text)).collect()
    }

    /// Converts formulas to `Result` objects, in input order.
    pub fn result_batch(&self, texts: Vec<String>) -> Vec<Outcome> {
        texts.iter().map(|text| self.result(text)).collect()
    }
}

/// Converts one formula to a string.
///
/// # Errors
///
/// Throws as the `Converter` constructor does.
#[wasm_bindgen]
pub fn convert(
    text: &str,
    source: Option<String>,
    target: Option<String>,
    options: Option<Object>,
) -> Result<String, JsValue> {
    Ok(Converter::new(source, target, options)?.convert(text))
}
