//! Expansión de variables de entorno, resolución de rutas y seguridad de
//! rutas de archivo.
//!
//! Estas utilidades venían del instalador y son independientes de la interfaz:
//! Ohya puede escribir rutas con variables `%VAR%` en propiedades como
//! `install-location`, `delete=` o argumentos de acciones personalizadas.

use std::path::{Path, PathBuf};

fn env_var(name: &str) -> Option<String> {
    // `%USER%` no es una variable estándar de Windows: se resuelve como la
    // carpeta del perfil del usuario.
    if name.eq_ignore_ascii_case("USER") {
        return std::env::var("USERPROFILE")
            .or_else(|_| std::env::var("HOME"))
            .ok();
    }
    std::env::var(name).ok()
}

/// Expande los marcadores `%VAR%` de `input` usando `lookup` para resolver
/// cada nombre.
///
/// `%USER%` se traduce por `USERPROFILE` (o `HOME` si no existe) tanto aquí
/// como en [`resolve_path`]. Un `%%` vacío o una variable no definida produce
/// un error; un `%` sin pareja se conserva literalmente.
///
/// ```
/// use ohya_int::expand_vars_with;
///
/// let lookup = |name: &str| match name {
///     "USERPROFILE" => Some(r"C:\Users\Ana".to_string()),
///     _ => None,
/// };
/// let path = expand_vars_with(r"%USERPROFILE%\TinyMouse", lookup).unwrap();
/// assert_eq!(path, r"C:\Users\Ana\TinyMouse");
/// ```
pub fn expand_vars_with<F>(input: &str, lookup: F) -> Result<String, String>
where
    F: Fn(&str) -> Option<String>,
{
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('%') else {
            out.push_str(&rest[start..]);
            rest = "";
            break;
        };
        let name = &after[..end];
        if name.is_empty() {
            return Err("variable de entorno vacía (%%) en la ruta".to_string());
        }
        let value = lookup(name)
            .ok_or_else(|| format!("la variable de entorno %{name}% no está definida"))?;
        out.push_str(&value);
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

/// Expande las variables de entorno del proceso en `raw` (con `%USER%` como
/// alias de la carpeta del perfil) y comprueba que el resultado no esté vacío.
pub fn resolve_path(raw: &str) -> Result<String, String> {
    let expanded = expand_vars_with(raw, env_var)?;
    if expanded.trim().is_empty() {
        return Err("la ruta está vacía".to_string());
    }
    Ok(expanded)
}

/// Resuelve `raw` como [`resolve_path`] y exige que el resultado sea una ruta
/// absoluta.
///
/// Es lo que el instalador necesita para `install-location`.
pub fn resolve_absolute_path(raw: &str) -> Result<PathBuf, String> {
    let expanded = resolve_path(raw)?;
    let path = PathBuf::from(expanded);
    if !path.is_absolute() {
        return Err(format!(
            "la ruta debe ser absoluta: {}",
            path.display()
        ));
    }
    Ok(path)
}

/// Convierte el nombre de una entrada de archivo (por ejemplo de un `.7z` o
/// un `.zip`) en una ruta relativa que no puede escapar de la carpeta de
/// destino.
///
/// Se aceptan separadores `/` y `\`. Se rechazan rutas absolutas, `..`,
/// componentes vacíos que solo sean `.`, letras de unidad (`:`), flujos de
/// NTFS y nombres con carácter nulo.
pub fn sanitize_entry_path(name: &str) -> Result<PathBuf, String> {
    let normalized = name.replace('\\', "/");
    if normalized.starts_with('/') {
        return Err("ruta absoluta".to_string());
    }
    let mut path = PathBuf::new();
    for part in normalized.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return Err("ruta con '..'".to_string());
        }
        if part.contains(':') || part.contains('\0') {
            return Err("ruta con ':' o carácter nulo".to_string());
        }
        path.push(part);
    }
    if path.as_os_str().is_empty() {
        return Err("ruta vacía".to_string());
    }
    Ok(path)
}

/// Une el nombre saneado de una entrada bajo `root`.
///
/// ```
/// use std::path::Path;
/// use ohya_int::destination_for;
///
/// let root = Path::new(r"C:\Apps\Demo");
/// assert_eq!(
///     destination_for(root, r"sub\app.exe").unwrap(),
///     root.join("sub").join("app.exe")
/// );
/// assert!(destination_for(root, r"..\evil.exe").is_err());
/// ```
pub fn destination_for(root: &Path, entry_name: &str) -> Result<PathBuf, String> {
    Ok(root.join(sanitize_entry_path(entry_name)?))
}
