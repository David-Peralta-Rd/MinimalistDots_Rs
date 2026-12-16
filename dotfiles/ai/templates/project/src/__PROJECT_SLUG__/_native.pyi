"""Stubs de tipos para la extensión Rust compilada (`crates/native`)."""

class BatchSummary:
    count: int
    total: float
    mean: float
    min: float
    max: float

def native_version() -> str: ...
def process_batch(values: list[float]) -> BatchSummary: ...
