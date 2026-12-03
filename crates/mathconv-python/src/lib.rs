//! The Python binding of the mathconv engine: the `mathconv._mathconv`
//! extension module that the `mathconv` package re-exports.
//!
//! A call that converts one formula keeps the GIL. A batch call copies
//! its inputs, releases the GIL, converts them one after another on the
//! calling thread with one workspace, and retakes the GIL to build the
//! Python results.

use std::cell::RefCell;

use mathconv::{
    Conversion, Converter as Engine, Delimiters, LatexOptions, MathMlOptions, Source, Target,
    Workspace,
};
use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PyString};

thread_local! {
    /// The workspace of single-formula calls on this thread. The borrow
    /// ends before any Python object is made, so no Python code runs
    /// while it is held.
    static WORKSPACE: RefCell<Workspace> = RefCell::new(Workspace::new());
}

/// A part of the input that a conversion could not convert.
#[pyclass(frozen, module = "mathconv")]
struct Fallback {
    /// The fallback code, such as `unknown-element`.
    #[pyo3(get)]
    code: &'static str,
    /// The element, entity, character or notation concerned.
    #[pyo3(get)]
    detail: String,
}

#[pymethods]
impl Fallback {
    fn __repr__(&self) -> String {
        format!("Fallback(code={:?}, detail={:?})", self.code, self.detail)
    }
}

/// The result of one conversion.
#[pyclass(name = "Result", frozen, module = "mathconv")]
struct Outcome {
    /// The formula in the target format.
    #[pyo3(get)]
    output: String,
    /// Whether the formula is a display formula.
    #[pyo3(get)]
    display: bool,
    /// Where the output came from: `markup`, `annotation` or `alttext`.
    #[pyo3(get)]
    taken_from: &'static str,
    fallbacks: Vec<Py<Fallback>>,
}

#[pymethods]
impl Outcome {
    /// Every fallback, in input order.
    #[getter]
    fn fallbacks<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyList>> {
        PyList::new(
            py,
            self.fallbacks.iter().map(|fallback| fallback.clone_ref(py)),
        )
    }

    fn __repr__(&self) -> String {
        let codes: Vec<&str> = self
            .fallbacks
            .iter()
            .map(|fallback| fallback.get().code)
            .collect();
        format!(
            "Result(output={:?}, display={}, taken_from={:?}, fallbacks={:?})",
            self.output,
            if self.display { "True" } else { "False" },
            self.taken_from,
            codes,
        )
    }
}

/// A conversion result that owns its text, so that it outlives the
/// workspace and can cross the GIL boundary.
struct Converted {
    output: String,
    display: bool,
    taken_from: &'static str,
    fallbacks: Vec<(&'static str, String)>,
}

impl Converted {
    fn of(conversion: &Conversion<'_>) -> Self {
        Self {
            output: conversion.output.to_owned(),
            display: conversion.display,
            taken_from: conversion.taken_from.name(),
            fallbacks: conversion
                .fallbacks
                .iter()
                .map(|fallback| (fallback.code.name(), fallback.detail.to_owned()))
                .collect(),
        }
    }

    fn into_python(self, py: Python<'_>) -> PyResult<Outcome> {
        let fallbacks = self
            .fallbacks
            .into_iter()
            .map(|(code, detail)| Py::new(py, Fallback { code, detail }))
            .collect::<PyResult<_>>()?;
        Ok(Outcome {
            output: self.output,
            display: self.display,
            taken_from: self.taken_from,
            fallbacks,
        })
    }
}

fn value_error(message: impl Into<String>) -> PyErr {
    PyErr::new::<PyValueError, _>(message.into())
}

fn type_error(message: impl Into<String>) -> PyErr {
    PyErr::new::<PyTypeError, _>(message.into())
}

/// The format with the given name, with its default options.
fn find_format<F: Copy>(
    formats: &[F],
    name_of: fn(F) -> &'static str,
    kind: &str,
    name: &str,
) -> PyResult<F> {
    formats
        .iter()
        .copied()
        .find(|format| name_of(*format) == name)
        .ok_or_else(|| {
            let known: Vec<&str> = formats.iter().map(|format| name_of(*format)).collect();
            value_error(format!(
                "unknown {kind} format {name:?}; expected one of {known:?}"
            ))
        })
}

/// Makes the engine converter for the formats and options of a call.
fn engine(source: &str, target: &str, options: Option<&Bound<'_, PyDict>>) -> PyResult<Engine> {
    let mut prefer_carried_tex = None;
    let mut drop_labels = None;
    let mut delimiters = None;
    for (name, value) in options.into_iter().flat_map(PyDictMethods::iter) {
        let name: String = name.extract()?;
        match name.as_str() {
            "prefer_carried_tex" => prefer_carried_tex = Some(value.extract::<bool>()?),
            "drop_labels" => drop_labels = Some(value.extract::<bool>()?),
            "delimiters" => {
                let chosen = value.extract::<String>()?;
                delimiters = Some(Delimiters::from_name(&chosen).ok_or_else(|| {
                    value_error(format!(
                        "unknown value {chosen:?} for the option `delimiters`; \
                         expected \"none\", \"dollar\" or \"paren\""
                    ))
                })?);
            }
            _ => return Err(value_error(format!("unknown option `{name}`"))),
        }
    }
    let source = match find_format(&Source::ALL, Source::name, "source", source)? {
        Source::MathMl(_) => Source::MathMl(MathMlOptions {
            prefer_carried_tex: prefer_carried_tex.unwrap_or(false),
            drop_labels: drop_labels.unwrap_or(false),
        }),
    };
    let target = match find_format(&Target::ALL, Target::name, "target", target)? {
        Target::Latex(_) => Target::Latex(LatexOptions {
            delimiters: delimiters.unwrap_or_default(),
        }),
        Target::Text if delimiters.is_none() => Target::Text,
        Target::Text => {
            return Err(value_error(
                "the option `delimiters` does not belong to the target format \"text\"",
            ));
        }
    };
    Engine::new(source, target).map_err(|error| value_error(error.to_string()))
}

/// The text of one input, which must be a `str`. Surrogate code points
/// that UTF-8 cannot hold become U+FFFD.
fn text_of(input: &Bound<'_, PyAny>) -> PyResult<String> {
    let string = input.cast::<PyString>().map_err(|_| {
        type_error(format!(
            "expected str, got {}",
            input
                .get_type()
                .name()
                .map_or_else(|_| "object".into(), |name| name.to_string())
        ))
    })?;
    Ok(string.to_string_lossy().into_owned())
}

/// The texts of a batch, copied out of Python. A `str` is rejected
/// because iterating it would convert its characters one by one.
fn texts_of(texts: &Bound<'_, PyAny>) -> PyResult<Vec<String>> {
    if texts.is_instance_of::<PyString>() {
        return Err(type_error("expected an iterable of str, got a single str"));
    }
    texts.try_iter()?.map(|item| text_of(&item?)).collect()
}

/// Converts the texts sequentially with one workspace, with the
/// GIL released.
fn convert_all<T: Send>(
    py: Python<'_>,
    engine: Engine,
    texts: Vec<String>,
    take: fn(&Conversion<'_>) -> T,
) -> Vec<T> {
    py.detach(move || {
        let mut workspace = Workspace::new();
        texts
            .iter()
            .map(|text| take(&engine.convert(text, &mut workspace)))
            .collect()
    })
}

/// Converts one formula with the GIL held.
fn convert_one<T>(engine: Engine, text: &str, take: fn(&Conversion<'_>) -> T) -> T {
    WORKSPACE.with_borrow_mut(|workspace| take(&engine.convert(text, workspace)))
}

fn output_of(conversion: &Conversion<'_>) -> String {
    conversion.output.to_owned()
}

/// Converts formulas from a source format to a target format.
///
/// Converters are immutable and can be shared between threads.
#[pyclass(frozen, module = "mathconv")]
struct Converter {
    engine: Engine,
}

#[pymethods]
impl Converter {
    #[new]
    #[pyo3(signature = (source="mathml", target="latex", **options))]
    fn new(source: &str, target: &str, options: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        Ok(Self {
            engine: engine(source, target, options)?,
        })
    }

    /// Converts one formula to a string.
    fn convert(&self, text: &Bound<'_, PyAny>) -> PyResult<String> {
        Ok(convert_one(self.engine, &text_of(text)?, output_of))
    }

    /// Converts one formula to a `Result`.
    fn result(&self, text: &Bound<'_, PyAny>) -> PyResult<Outcome> {
        convert_one(self.engine, &text_of(text)?, Converted::of).into_python(text.py())
    }

    /// Converts formulas to strings, in input order.
    fn convert_batch(&self, texts: &Bound<'_, PyAny>) -> PyResult<Vec<String>> {
        Ok(convert_all(
            texts.py(),
            self.engine,
            texts_of(texts)?,
            output_of,
        ))
    }

    /// Converts formulas to `Result` objects, in input order.
    fn result_batch(&self, texts: &Bound<'_, PyAny>) -> PyResult<Vec<Outcome>> {
        let py = texts.py();
        convert_all(py, self.engine, texts_of(texts)?, Converted::of)
            .into_iter()
            .map(|converted| converted.into_python(py))
            .collect()
    }
}

/// Converts one formula to a string.
#[pyfunction]
#[pyo3(signature = (text, source="mathml", target="latex", **options))]
fn convert(
    text: &Bound<'_, PyAny>,
    source: &str,
    target: &str,
    options: Option<&Bound<'_, PyDict>>,
) -> PyResult<String> {
    let engine = engine(source, target, options)?;
    Ok(convert_one(engine, &text_of(text)?, output_of))
}

#[pymodule(name = "_mathconv")]
fn init(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<Converter>()?;
    module.add_class::<Fallback>()?;
    module.add_class::<Outcome>()?;
    module.add_function(wrap_pyfunction!(convert, module)?)?;
    Ok(())
}
