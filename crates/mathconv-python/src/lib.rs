//! The Python binding of the mathconv engine: the `mathconv._mathconv`
//! extension module that the `mathconv` package re-exports.
//!
//! Every call reads its inputs in place from their `str` objects,
//! converts them one after another on the calling thread with the
//! thread's workspace, collects the results in one buffer, and builds
//! the Python results from it. A call that converts one formula keeps
//! the GIL; a batch call releases it while it converts.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};

use mathconv::{
    Conversion, Converter as Engine, Delimiters, LatexOptions, MathMlOptions, Source, Target,
    Workspace,
};
use pyo3::exceptions::{PyRuntimeError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PyString};

thread_local! {
    /// The workspace of the calls on this thread. The borrow ends before
    /// any Python object is made, so no Python code runs while it is
    /// held.
    static WORKSPACE: RefCell<Workspace> = RefCell::new(Workspace::new());
    /// The results buffer of the calls on this thread. A call takes it
    /// out while it runs, so a call made while Python objects are built
    /// starts a buffer of its own.
    static RESULTS: Cell<Results> = Cell::new(Results::default());
}

/// The largest results buffer, in bytes of text, that a thread keeps
/// for its next call; a larger one, grown by a large batch, is freed.
const KEPT_RESULTS: usize = 1 << 16;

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
    output: Py<PyString>,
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

    fn __repr__(&self, py: Python<'_>) -> String {
        let codes: Vec<&str> = self
            .fallbacks
            .iter()
            .map(|fallback| fallback.get().code)
            .collect();
        format!(
            "Result(output={:?}, display={}, taken_from={:?}, fallbacks={:?})",
            self.output.bind(py).to_string_lossy(),
            if self.display { "True" } else { "False" },
            self.taken_from,
            codes,
        )
    }
}

/// The results of conversions, with the text of every output and
/// fallback detail back to back in one buffer, so that collecting them
/// allocates nothing once the buffer has grown. They own their text, so
/// they outlive the workspace and cross the GIL boundary.
#[derive(Default)]
struct Results {
    text: String,
    formulas: Vec<Formula>,
    /// The code of each fallback and the end of its detail in `text`.
    fallbacks: Vec<(&'static str, usize)>,
}

/// Where the text and the fallbacks of one formula of `Results` end.
struct Formula {
    output_end: usize,
    end: usize,
    fallbacks_end: usize,
    display: bool,
    taken_from: &'static str,
}

/// One formula of `Results`, with where its text and fallbacks start.
struct Entry<'a> {
    results: &'a Results,
    formula: &'a Formula,
    start: usize,
    fallbacks_start: usize,
}

impl Results {
    fn clear(&mut self) {
        self.text.clear();
        self.formulas.clear();
        self.fallbacks.clear();
    }

    fn push(&mut self, conversion: &Conversion<'_>) {
        self.text.push_str(conversion.output);
        let output_end = self.text.len();
        for fallback in conversion.fallbacks.iter() {
            self.text.push_str(fallback.detail);
            self.fallbacks.push((fallback.code.name(), self.text.len()));
        }
        self.formulas.push(Formula {
            output_end,
            end: self.text.len(),
            fallbacks_end: self.fallbacks.len(),
            display: conversion.display,
            taken_from: conversion.taken_from.name(),
        });
    }

    fn entries(&self) -> impl ExactSizeIterator<Item = Entry<'_>> {
        let mut start = 0;
        let mut fallbacks_start = 0;
        self.formulas.iter().map(move |formula| {
            let entry = Entry {
                results: self,
                formula,
                start,
                fallbacks_start,
            };
            start = formula.end;
            fallbacks_start = formula.fallbacks_end;
            entry
        })
    }

    /// The output of each formula, as a list of `str`.
    fn outputs<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyList>> {
        PyList::new(
            py,
            self.entries()
                .map(|entry| PyString::new(py, entry.output())),
        )
    }

    /// Each formula as a `Result`.
    fn outcomes(&self, py: Python<'_>) -> PyResult<Vec<Outcome>> {
        self.entries().map(|entry| entry.outcome(py)).collect()
    }

    /// The output of the only formula, as a `str`.
    fn output<'py>(&self, py: Python<'py>) -> Bound<'py, PyString> {
        let end = self
            .formulas
            .first()
            .map_or(0, |formula| formula.output_end);
        PyString::new(py, self.text.get(..end).unwrap_or_default())
    }

    /// The only formula as a `Result`.
    fn outcome(&self, py: Python<'_>) -> PyResult<Outcome> {
        self.entries().next().map_or_else(
            || Err(PyErr::new::<PyRuntimeError, _>("no result")),
            |entry| entry.outcome(py),
        )
    }
}

impl Entry<'_> {
    fn output(&self) -> &str {
        let text = &self.results.text;
        text.get(self.start..self.formula.output_end)
            .unwrap_or_default()
    }

    fn outcome(&self, py: Python<'_>) -> PyResult<Outcome> {
        let text = &self.results.text;
        let mut start = self.formula.output_end;
        let fallbacks = self
            .results
            .fallbacks
            .get(self.fallbacks_start..self.formula.fallbacks_end)
            .unwrap_or_default()
            .iter()
            .map(|&(code, end)| {
                let detail = text.get(start..end).unwrap_or_default().to_owned();
                start = end;
                Py::new(py, Fallback { code, detail })
            })
            .collect::<PyResult<_>>()?;
        Ok(Outcome {
            output: PyString::new(py, self.output()).unbind(),
            display: self.formula.display,
            taken_from: self.formula.taken_from,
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

/// The input as a `str`.
fn string_of(input: Bound<'_, PyAny>) -> PyResult<Bound<'_, PyString>> {
    input.cast_into::<PyString>().map_err(|error| {
        type_error(format!(
            "expected str, got {}",
            error
                .into_inner()
                .get_type()
                .name()
                .map_or_else(|_| "object".into(), |name| name.to_string())
        ))
    })
}

/// The text of a `str`, read in place. A `str` holding surrogate code
/// points, which UTF-8 cannot hold, is copied with U+FFFD in their
/// place.
fn text_of<'a>(string: &'a Bound<'_, PyString>) -> Cow<'a, str> {
    string.to_string_lossy()
}

/// The `str` objects of a batch. A `str` is rejected because iterating
/// it would convert its characters one by one.
fn strings_of<'py>(texts: &Bound<'py, PyAny>) -> PyResult<Vec<Bound<'py, PyString>>> {
    if texts.is_instance_of::<PyString>() {
        return Err(type_error("expected an iterable of str, got a single str"));
    }
    texts.try_iter()?.map(|item| string_of(item?)).collect()
}

/// How a call holds the GIL while it converts.
#[derive(Clone, Copy)]
enum Gil {
    /// Kept, because one conversion takes less time than releasing and
    /// retaking it.
    Keep,
    /// Released, so that other Python threads run during a batch.
    Release,
}

/// Converts the texts in order with the thread's workspace and builds
/// the Python results with `build`. The texts may borrow from `str`
/// objects while the GIL is released: a `str` is immutable, and the
/// caller's references keep it alive.
fn convert_texts<T>(
    py: Python<'_>,
    engine: Engine,
    texts: &[Cow<'_, str>],
    gil: Gil,
    build: impl FnOnce(&Results) -> T,
) -> T {
    let mut results = RESULTS.take();
    let mut convert_each = || {
        WORKSPACE.with_borrow_mut(|workspace| {
            for text in texts {
                results.push(&engine.convert(text, workspace));
            }
        });
    };
    match gil {
        Gil::Keep => convert_each(),
        Gil::Release => py.detach(convert_each),
    }
    let made = build(&results);
    if results.text.capacity() <= KEPT_RESULTS {
        results.clear();
        RESULTS.set(results);
    }
    made
}

/// Converts one formula to a `str`.
fn convert_one<'py>(engine: Engine, input: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyString>> {
    let py = input.py();
    let string = string_of(input.clone())?;
    Ok(convert_texts(
        py,
        engine,
        &[text_of(&string)],
        Gil::Keep,
        |results| results.output(py),
    ))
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
    fn convert<'py>(&self, text: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyString>> {
        convert_one(self.engine, text)
    }

    /// Converts one formula to a `Result`.
    fn result(&self, text: &Bound<'_, PyAny>) -> PyResult<Outcome> {
        let py = text.py();
        let string = string_of(text.clone())?;
        convert_texts(py, self.engine, &[text_of(&string)], Gil::Keep, |results| {
            results.outcome(py)
        })
    }

    /// Converts formulas to strings, in input order.
    fn convert_batch<'py>(&self, texts: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyList>> {
        let py = texts.py();
        let strings = strings_of(texts)?;
        let texts: Vec<Cow<'_, str>> = strings.iter().map(text_of).collect();
        convert_texts(py, self.engine, &texts, Gil::Release, |results| {
            results.outputs(py)
        })
    }

    /// Converts formulas to `Result` objects, in input order.
    fn result_batch(&self, texts: &Bound<'_, PyAny>) -> PyResult<Vec<Outcome>> {
        let py = texts.py();
        let strings = strings_of(texts)?;
        let texts: Vec<Cow<'_, str>> = strings.iter().map(text_of).collect();
        convert_texts(py, self.engine, &texts, Gil::Release, |results| {
            results.outcomes(py)
        })
    }
}

/// Converts one formula to a string.
#[pyfunction]
#[pyo3(signature = (text, source="mathml", target="latex", **options))]
fn convert<'py>(
    text: &Bound<'py, PyAny>,
    source: &str,
    target: &str,
    options: Option<&Bound<'_, PyDict>>,
) -> PyResult<Bound<'py, PyString>> {
    convert_one(engine(source, target, options)?, text)
}

#[pymodule(name = "_mathconv")]
fn init(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<Converter>()?;
    module.add_class::<Fallback>()?;
    module.add_class::<Outcome>()?;
    module.add_function(wrap_pyfunction!(convert, module)?)?;
    Ok(())
}
