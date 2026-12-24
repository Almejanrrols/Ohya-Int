//! Marcadores de texto de Ohya.
//!
//! Los textos de las páginas pueden incluir marcadores `%...%` que el
//! programa sustituye al mostrarlos. [`expand_text`] implementa los de Rich:
//!
//! - `%COUNT%`: número de archivos cargados.
//! - `%SIZE%`: tamaño del archivo generado (texto ya formateado).
//! - `%singular/plural%`: `singular` si hay exactamente un archivo y `plural`
//!   en caso contrario (por ejemplo `%imagen/imágenes%`).
//!
//! Los marcadores desconocidos se dejan tal cual. [`expand_markers`] permite
//! añadir marcadores propios.

/// Sustituye en `template` un marcador `%token%` por el valor que devuelva
/// `resolve`; si devuelve `None`, el marcador se conserva intacto.
///
/// Un `%` sin pareja se deja tal cual. Si el texto entre dos `%` contiene
/// otro `%` no se anida: se procesa de izquierda a derecha.
///
/// ```
/// use ohya_int::expand_markers;
///
/// let out = expand_markers("Hola %NAME%, quedan %N%", |token| match token {
///     "NAME" => Some("Ana".to_string()),
///     "N" => Some("3".to_string()),
///     _ => None,
/// });
/// assert_eq!(out, "Hola Ana, quedan 3");
/// ```
pub fn expand_markers<F>(template: &str, mut resolve: F) -> String
where
    F: FnMut(&str) -> Option<String>,
{
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('%') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let token = &after[..end];
        match resolve(token) {
            Some(value) => out.push_str(&value),
            None => {
                out.push('%');
                out.push_str(token);
                out.push('%');
            }
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Sustituye los marcadores estándar de Rich en `template`.
///
/// - `%COUNT%` → `count`.
/// - `%SIZE%` → `size_text`.
/// - `%singular/plural%` → la forma singular si `count == 1` y la plural en
///   otro caso.
///
/// Los marcadores desconocidos y los `%` sueltos se conservan. `COUNT` y
/// `SIZE` no distinguen mayúsculas.
///
/// ```
/// use ohya_int::expand_text;
///
/// let text = "icon.ico · %COUNT% %imagen/imágenes% · %SIZE%";
/// assert_eq!(expand_text(text, 5, "28,7 KB"), "icon.ico · 5 imágenes · 28,7 KB");
/// assert_eq!(expand_text(text, 1, "4,6 KB"), "icon.ico · 1 imagen · 4,6 KB");
/// assert_eq!(expand_text("100% %DESCONOCIDO%", 2, "x"), "100% %DESCONOCIDO%");
/// ```
pub fn expand_text(template: &str, count: usize, size_text: &str) -> String {
    expand_markers(template, |token| {
        if token.eq_ignore_ascii_case("COUNT") {
            Some(count.to_string())
        } else if token.eq_ignore_ascii_case("SIZE") {
            Some(size_text.to_string())
        } else if let Some((singular, plural)) = token.split_once('/') {
            Some(if count == 1 { singular } else { plural }.to_string())
        } else {
            None
        }
    })
}
