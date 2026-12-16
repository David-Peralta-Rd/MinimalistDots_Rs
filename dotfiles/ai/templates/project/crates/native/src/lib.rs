//! Enlace PyO3 delgado hacia `__PROJECT_CRATE__-core`.
//! Toda la lógica pesada vive en `crates/core`; aquí solo se adaptan tipos y errores.

use __PROJECT_SLUG___core::{core_version, summarize_batch};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;

/// Resumen devuelto a Python tras procesar un lote en Rust.
#[pyclass(frozen, get_all)]
#[derive(Debug, Clone)]
pub struct BatchSummary {
    pub count: usize,
    pub total: f64,
    pub mean: f64,
    pub min: f64,
    pub max: f64,
}

#[pyfunction]
fn native_version() -> &'static str {
    core_version()
}

#[pyfunction]
fn process_batch(values: Vec<f64>) -> PyResult<BatchSummary> {
    let summary = summarize_batch(&values).map_err(|err| PyValueError::new_err(err.to_string()))?;
    Ok(BatchSummary {
        count: summary.count,
        total: summary.total,
        mean: summary.mean,
        min: summary.min,
        max: summary.max,
    })
}

#[pymodule]
fn _native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<BatchSummary>()?;
    m.add_function(wrap_pyfunction!(native_version, m)?)?;
    m.add_function(wrap_pyfunction!(process_batch, m)?)?;
    Ok(())
}
