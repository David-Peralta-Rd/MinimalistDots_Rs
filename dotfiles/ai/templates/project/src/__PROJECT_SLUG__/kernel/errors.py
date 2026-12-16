"""Excepciones base del sistema."""


class AppError(Exception):
    """Error base de dominio o infraestructura en __PROJECT__."""


class ConfigError(AppError):
    """Configuración inválida o faltante al arrancar."""


class NativeBridgeError(AppError):
    """Error al cargar o invocar el núcleo nativo Rust."""
