//! The WebAssembly binding of the mathconv engine, under the JavaScript
//! module of the npm package in `npm/`.
//!
//! The JavaScript module writes its inputs as UTF-8 straight into one
//! buffer in WebAssembly memory, whose address [`input`] gives, and passes
//! the byte length of each input. A call converts every input in the
//! buffer and returns the outputs joined in one string, with their lengths
//! in UTF-16 code units, which the module cuts apart again. A batch thus
//! costs a fixed number of calls across the boundary whatever its size,
//! and each string is copied once in each direction.
#![allow(
    clippy::needless_pass_by_value,
    reason = "wasm-bindgen passes the arguments of an exported function as owned values"
)]

use std::cell::RefCell;

use js_sys::{Array, Object, TypeError, Uint32Array};
use mathconv::{
    Conversion, Converter as Engine, NameError, OptionValue, Source, Target, Workspace,
};
use wasm_bindgen::prelude::*;

/// The buffers that every conversion shares; WebAssembly runs one call at
/// a time.
#[derive(Default)]
struct Buffers {
    workspace: Workspace,
    /// The inputs of the call, written by JavaScript.
    input: Vec<u8>,
    /// The outputs of the call, joined.
    text: String,
    /// The lengths of the parts of `text`, and the other fields of the
    /// results.
    records: Vec<u32>,
}

thread_local! {
    static BUFFERS: RefCell<Buffers> = RefCell::new(Buffers::default());
}

/// The address of the input buffer, grown to hold at least `size` bytes.
/// The address stays valid until the next call of this function.
#[wasm_bindgen]
pub fn input(size: usize) -> usize {
    BUFFERS.with_borrow_mut(|buffers| {
        if buffers.input.len() < size {
            buffers.input.resize(size.max(2 * buffers.input.len()), 0);
        }
        buffers.input.as_ptr() as usize
    })
}

/// The length of `text` in UTF-16 code units, the unit of JavaScript
/// string lengths.
fn utf16_len(text: &str) -> u32 {
    let units = if text.is_ascii() {
        text.len()
    } else {
        text.encode_utf16().count()
    };
    u32::try_from(units).unwrap_or(u32::MAX)
}

/// Appends a part of a result to the text and its length to the records.
fn push_part(part: &str, text: &mut String, records: &mut Vec<u32>) {
    text.push_str(part);
    records.push(utf16_len(part));
}

/// Converts the inputs at the start of the input buffer, whose byte
/// lengths are given, in order. `take` writes what the caller needs of
/// each conversion to the text and the records; the text is returned.
fn convert_each(
    engine: &Engine,
    lengths: &[u32],
    mut take: impl FnMut(&Conversion<'_>, &mut String, &mut Vec<u32>),
) -> JsValue {
    BUFFERS.with_borrow_mut(|buffers| {
        let Buffers {
            workspace,
            input,
            text,
            records,
        } = buffers;
        text.clear();
        records.clear();
        let mut start = 0;
        for &length in lengths {
            let end = start + length as usize;
            let formula = String::from_utf8_lossy(input.get(start..end).unwrap_or_default());
            start = end;
            take(&engine.convert(&formula, workspace), text, records);
        }
        JsValue::from_str(text)
    })
}

/// Converts formulas with the formats and options of one converter.
#[wasm_bindgen]
pub struct Converter {
    engine: Engine,
}

#[wasm_bindgen]
impl Converter {
    /// Makes a converter from an options object: `source`, `target` and
    /// the options of the engine, by name.
    ///
    /// # Errors
    ///
    /// Throws `TypeError` for a value of the wrong type, and `Error` for an
    /// unknown format, option or value and for an option that does not
    /// belong to the formats.
    #[wasm_bindgen(constructor)]
    pub fn new(options: Option<Object>) -> Result<Converter, JsValue> {
        Ok(Self {
            engine: engine(options.as_ref())?,
        })
    }

    /// Converts the input at the start of the input buffer, `length`
    /// bytes long, and returns its output.
    pub fn convert(&self, length: u32) -> JsValue {
        convert_each(&self.engine, &[length], |conversion, text, _| {
            text.push_str(conversion.output);
        })
    }

    /// Converts the inputs, whose byte lengths `lengths` holds, and
    /// returns their outputs joined; `lengths` then holds the length of
    /// each output in UTF-16 code units.
    pub fn convert_batch(&self, lengths: &mut [u32]) -> JsValue {
        let joined = convert_each(&self.engine, lengths, |conversion, text, records| {
            push_part(conversion.output, text, records);
        });
        BUFFERS.with_borrow(|buffers| {
            for (length, output) in lengths.iter_mut().zip(&buffers.records) {
                *length = *output;
            }
        });
        joined
    }

    /// Converts the inputs, whose byte lengths `lengths` holds, and
    /// returns their results as `[text, records]`. For each input, the
    /// text holds its output, where the output was taken from, and the
    /// code and the detail of each fallback. The records hold the length
    /// of the output, the display flag, the length of where it was taken
    /// from and the number of fallbacks, then the lengths of the code and
    /// the detail of each fallback. Lengths are in UTF-16 code units.
    pub fn results(&self, lengths: &[u32]) -> Array {
        let joined = convert_each(&self.engine, lengths, |conversion, text, records| {
            push_part(conversion.output, text, records);
            records.push(u32::from(conversion.display));
            push_part(conversion.taken_from.name(), text, records);
            records.push(u32::try_from(conversion.fallbacks.len()).unwrap_or(u32::MAX));
            for fallback in conversion.fallbacks.iter() {
                push_part(fallback.code.name(), text, records);
                push_part(fallback.detail, text, records);
            }
        });
        let records = BUFFERS.with_borrow(|buffers| Uint32Array::from(buffers.records.as_slice()));
        Array::of2(&joined, &records)
    }
}

/// Converts the input at the start of the input buffer, `length` bytes
/// long, with the formats and options of an options object, and returns
/// its output.
///
/// # Errors
///
/// Throws as the `Converter` constructor does.
#[wasm_bindgen]
pub fn convert(options: Option<Object>, length: u32) -> Result<JsValue, JsValue> {
    Ok(Converter::new(options)?.convert(length))
}

/// Makes the engine converter of an options object. The formats are the
/// strings `source` and `target`, and every other property names an
/// option of the engine; a property whose value is `undefined` counts as
/// left out.
fn engine(options: Option<&Object>) -> Result<Engine, JsValue> {
    /// A value copied out of JavaScript.
    enum Value {
        Bool(bool),
        Text(String),
        Other,
    }
    let mut source = None;
    let mut target = None;
    let mut copied = Vec::new();
    for entry in options.map(Object::entries).iter().flat_map(Array::iter) {
        let entry = Array::from(&entry);
        let name = entry.get(0).as_string().unwrap_or_default();
        let value = entry.get(1);
        if value.is_undefined() {
            continue;
        }
        let format = match name.as_str() {
            "source" => &mut source,
            "target" => &mut target,
            _ => {
                let value = if let Some(flag) = value.as_bool() {
                    Value::Bool(flag)
                } else if let Some(text) = value.as_string() {
                    Value::Text(text)
                } else {
                    Value::Other
                };
                copied.push((name, value));
                continue;
            }
        };
        match value.as_string() {
            Some(text) => *format = Some(text),
            None => return Err(wrong_type(&name, "string")),
        }
    }
    let named = copied.iter().map(|(name, value)| {
        let value = match value {
            Value::Bool(flag) => OptionValue::Bool(*flag),
            Value::Text(text) => OptionValue::Text(text),
            Value::Other => OptionValue::Other,
        };
        (name.as_str(), value)
    });
    Engine::from_names(
        source.as_deref().unwrap_or(Source::default().name()),
        target.as_deref().unwrap_or(Target::default().name()),
        named,
    )
    .map_err(|error| match error {
        NameError::WrongType { option, expected } => wrong_type(
            option,
            match expected {
                "bool" => "boolean",
                "str" => "string",
                other => other,
            },
        ),
        _ => JsError::new(&error.to_string()).into(),
    })
}

/// The `TypeError` of an option given a value of the wrong type, with the
/// JavaScript name of the type it takes.
fn wrong_type(option: &str, expected: &str) -> JsValue {
    TypeError::new(&format!("the option `{option}` takes a {expected}")).into()
}
