use pyo3::prelude::*;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use japanese_address_parser::parser::ParseResult;
use japanese_address_parser::parser::Parser;
use japanese_address_parser::v2::{DEFAULT_V2_URL, NormalizedAddress, V2ParseResult, V2Parser};
use std::path::PathBuf;

#[pyclass(name = "ParseResult")]
struct PyParseResult {
    #[pyo3(get)]
    address: HashMap<String, String>,
    #[pyo3(get)]
    error: HashMap<String, String>,
    normalized: Option<NormalizedAddress>,
}

impl From<ParseResult> for PyParseResult {
    fn from(value: ParseResult) -> Self {
        let address = HashMap::from([
            ("prefecture".to_string(), value.address.prefecture),
            ("city".to_string(), value.address.city),
            ("town".to_string(), value.address.town),
            ("rest".to_string(), value.address.rest),
        ]);
        let error = value.error.map_or_else(HashMap::new, |err| {
            HashMap::from([
                ("error_type".to_string(), err.error_type),
                ("error_message".to_string(), err.error_message),
            ])
        });
        Self {
            address,
            error,
            normalized: None,
        }
    }
}

impl From<V2ParseResult> for PyParseResult {
    fn from(value: V2ParseResult) -> Self {
        let mut result = Self::from(ParseResult {
            address: value.address,
            error: value.error,
        });
        result.normalized = Some(value.normalized);
        result
    }
}

#[pymethods]
impl PyParseResult {
    #[getter]
    fn normalized<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.normalized
            .as_ref()
            .map(|n| pythonize::pythonize(py, n))
            .transpose()
            .map_err(Into::into)
    }
    #[getter]
    fn level(&self) -> Option<u8> {
        self.normalized.as_ref().map(|n| n.level)
    }
    #[getter]
    fn point<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.normalized
            .as_ref()
            .and_then(|n| n.point)
            .map(|p| pythonize::pythonize(py, &p))
            .transpose()
            .map_err(Into::into)
    }
}

#[pyclass(name = "V2Parser")]
struct PyV2Parser {
    parser: Arc<V2Parser>,
}

#[pymethods]
impl PyV2Parser {
    #[pyo3(signature = (address, level=8))]
    fn parse(&self, py: Python<'_>, address: &str, level: u8) -> PyResult<PyParseResult> {
        Ok(py
            .detach(|| self.parser.parse_with_level(address, level))?
            .into())
    }

    #[pyo3(signature = (address, level=8))]
    fn normalize<'py>(
        &self,
        py: Python<'py>,
        address: &str,
        level: u8,
    ) -> PyResult<Bound<'py, PyAny>> {
        let result = py.detach(|| self.parser.normalize(address, level))?;
        Ok(pythonize::pythonize(py, &result)?)
    }

    #[pyo3(signature = (address, level=8))]
    fn parse_async<'py>(
        slf: Bound<'py, Self>,
        address: &str,
        level: u8,
    ) -> PyResult<Bound<'py, PyAny>> {
        // Both v2 transports are synchronous and release the GIL.
        slf.py()
            .import("asyncio")?
            .call_method1("to_thread", (slf.getattr("parse")?, address, level))
    }
}

#[pyclass(name = "Parser")]
struct PyParser {
    parser: Arc<Parser>,
}

#[pymethods]
impl PyParser {
    /// Open an offline v2 snapshot for a batch of addresses.
    #[staticmethod]
    fn from_v2_directory(py: Python<'_>, path: PathBuf) -> PyResult<PyV2Parser> {
        Ok(PyV2Parser {
            parser: Arc::new(py.detach(|| Parser::from_v2_directory(path))?),
        })
    }

    /// Fetch the v2 index and cache municipality and detail lookups on this parser.
    #[staticmethod]
    #[pyo3(signature = (url=DEFAULT_V2_URL))]
    fn from_v2_url(py: Python<'_>, url: &str) -> PyResult<PyV2Parser> {
        Ok(PyV2Parser {
            parser: Arc::new(py.detach(|| Parser::from_v2_url(url))?),
        })
    }

    #[new]
    fn default() -> Self {
        PyParser {
            parser: Arc::new(Default::default()),
        }
    }

    fn parse(&self, py: Python<'_>, address: &str) -> PyParseResult {
        // parse_blocking はPythonオブジェクトに触れないためGILを解放する
        py.detach(|| self.parser.parse_blocking(address)).into()
    }

    fn parse_async<'py>(&self, py: Python<'py>, address: String) -> PyResult<Bound<'py, PyAny>> {
        let parser = Arc::clone(&self.parser);
        pyo3_async_runtimes::tokio::future_into_py(py, async move {
            let result: ParseResult = parser.parse(&address).await;
            let py_result: PyParseResult = result.into();
            Ok(py_result)
        })
    }
}

static GLOBAL_PARSER: OnceLock<Parser> = OnceLock::new();

fn get_parser() -> &'static Parser {
    GLOBAL_PARSER.get_or_init(Default::default)
}

#[pyfunction]
fn parse(py: Python<'_>, address: &str) -> PyParseResult {
    py.detach(|| get_parser().parse_blocking(address)).into()
}

#[pyfunction]
fn parse_async<'py>(py: Python<'py>, address: String) -> PyResult<Bound<'py, PyAny>> {
    pyo3_async_runtimes::tokio::future_into_py(py, async move {
        let result: ParseResult = get_parser().parse(&address).await;
        let py_result: PyParseResult = result.into();
        Ok(py_result)
    })
}

#[pymodule]
#[pyo3(name = "japanese_address_parser_py")]
fn python_module(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyParseResult>()?;
    m.add_class::<PyParser>()?;
    m.add_class::<PyV2Parser>()?;
    m.add("LocalParser", m.getattr("V2Parser")?)?;
    m.add_function(wrap_pyfunction!(parse, m)?)?;
    m.add_function(wrap_pyfunction!(parse_async, m)?)?;
    Ok(())
}
