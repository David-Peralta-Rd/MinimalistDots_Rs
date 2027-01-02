//! Puente mínimo con QuickShell: lanza archivos QML del directorio instalado.
//!
//! Centraliza la ruta de instalación y el lanzamiento para evitar duplicar
//! lógica en cada subcomando migrado desde Slint.

use std::process::Command;

/// Lanza un archivo QML instalado (p. ej. "Pomodoro.qml") con variables de entorno.
pub fn spawn(qml_file: &str, envs: &[(&str, &str)]) -> std::io::Result<()> {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_owned());
    let qml_path = format!("{home}/.local/bin/MinimalistDots_Rs/quickshell/{qml_file}");

    let mut cmd = Command::new("qs");
    cmd.arg("-p").arg(&qml_path);
    for (key, value) in envs {
        cmd.env(key, value);
    }
    cmd.spawn()?;
    Ok(())
}
