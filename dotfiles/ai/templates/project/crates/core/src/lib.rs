#![forbid(unsafe_code)]

//! Núcleo Rust puro para procesos de carga, cómputo intensivo y lógica escalable.
//! Sin dependencias de Python ni PyO3.

use std::fmt;

/// Versión del núcleo nativo compilado.
pub fn core_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Resultado agregado de un lote numérico procesado en Rust.
#[derive(Debug, Clone, PartialEq)]
pub struct BatchSummary {
    pub count: usize,
    pub total: f64,
    pub mean: f64,
    pub min: f64,
    pub max: f64,
}

/// Errores tipados del núcleo Rust.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreError {
    EmptyBatch,
    NonFiniteValue { index: usize },
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyBatch => write!(f, "el lote no puede estar vacío"),
            Self::NonFiniteValue { index } => {
                write!(f, "valor no finito (NaN o infinito) en la posición {index}")
            }
        }
    }
}

impl std::error::Error for CoreError {}

/// Procesa un lote de valores numéricos en una sola pasada sin asignaciones extra.
pub fn summarize_batch(values: &[f64]) -> Result<BatchSummary, CoreError> {
    if values.is_empty() {
        return Err(CoreError::EmptyBatch);
    }

    let mut total = 0.0_f64;
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;

    for (index, &value) in values.iter().enumerate() {
        if !value.is_finite() {
            return Err(CoreError::NonFiniteValue { index });
        }
        total += value;
        if value < min {
            min = value;
        }
        if value > max {
            max = value;
        }
    }

    let count = values.len();
    let mean = total / (count as f64);

    Ok(BatchSummary {
        count,
        total,
        mean,
        min,
        max,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarizes_valid_batch() {
        let summary = summarize_batch(&[2.0, 4.0, 6.0, 8.0]);
        assert_eq!(
            summary,
            Ok(BatchSummary {
                count: 4,
                total: 20.0,
                mean: 5.0,
                min: 2.0,
                max: 8.0,
            })
        );
    }

    #[test]
    fn rejects_empty_batch() {
        assert_eq!(summarize_batch(&[]), Err(CoreError::EmptyBatch));
    }

    #[test]
    fn rejects_non_finite_values() {
        assert_eq!(
            summarize_batch(&[1.0, f64::NAN, 3.0]),
            Err(CoreError::NonFiniteValue { index: 1 })
        );
    }
}
