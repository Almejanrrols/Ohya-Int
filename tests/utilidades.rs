use std::path::Path;

use ohya_int::{
    destination_for, expand_markers, expand_text, expand_vars_with, resolve_absolute_path,
    resolve_path, sanitize_entry_path,
};

#[test]
fn expands_placeholders_and_plurals() {
    let template = "%COUNT% %archivo/archivos% %listo/listos% · suelta otros PNG para reemplazarlos";
    assert_eq!(
        expand_text(template, 1, "4,6 KB"),
        "1 archivo listo · suelta otros PNG para reemplazarlos"
    );
    assert_eq!(
        expand_text(template, 5, "28,7 KB"),
        "5 archivos listos · suelta otros PNG para reemplazarlos"
    );

    let result = "icon.ico · %COUNT% %imagen/imágenes% · %SIZE%. Elige dónde guardarlo o cópialo al portapapeles.";
    assert_eq!(
        expand_text(result, 5, "28,7 KB"),
        "icon.ico · 5 imágenes · 28,7 KB. Elige dónde guardarlo o cópialo al portapapeles."
    );
    assert_eq!(
        expand_text(result, 1, "4,6 KB"),
        "icon.ico · 1 imagen · 4,6 KB. Elige dónde guardarlo o cópialo al portapapeles."
    );
    assert_eq!(
        expand_text("0 archivos", 0, "x"),
        "0 archivos"
    );
    // COUNT y SIZE no distinguen mayúsculas.
    assert_eq!(expand_text("%count%/%size%", 0, "x"), "0/x");
    // Marcadores desconocidos y porcentajes sueltos se conservan.
    assert_eq!(expand_text("100% %DESCONOCIDO%", 2, "x"), "100% %DESCONOCIDO%");
    assert_eq!(
        expand_text("%{archivo|archivos}%", 1, "x"),
        "%{archivo|archivos}%"
    );
    assert_eq!(expand_text("sin marcadores %", 1, "x"), "sin marcadores %");
    assert_eq!(expand_text("", 1, "x"), "");
}

#[test]
fn expands_custom_markers() {
    let out = expand_markers("Hola %NAME%, %N% mensajes y %raro% %", |token| match token {
        "NAME" => Some("Ana".to_string()),
        "N" => Some("3".to_string()),
        _ => None,
    });
    assert_eq!(out, "Hola Ana, 3 mensajes y %raro% %");
}

#[test]
fn expands_environment_variables_with_lookup() {
    let lookup = |name: &str| match name {
        "USERPROFILE" => Some(r"C:\Users\Ana".to_string()),
        "LOCALAPPDATA" => Some(r"C:\Users\Ana\AppData\Local".to_string()),
        _ => None,
    };
    let path = expand_vars_with(r"%USERPROFILE%\AppData\Local\TinyMouse\\", lookup).unwrap();
    assert_eq!(path, r"C:\Users\Ana\AppData\Local\TinyMouse\\");
    let path = expand_vars_with(r"%LOCALAPPDATA%\TinyMouse", lookup).unwrap();
    assert_eq!(path, r"C:\Users\Ana\AppData\Local\TinyMouse");
    // Sin % de cierre se conserva el resto tal cual.
    assert_eq!(expand_vars_with("100% puro", lookup).unwrap(), "100% puro");
    assert_eq!(expand_vars_with("sin variables", lookup).unwrap(), "sin variables");

    let error = expand_vars_with(r"%NO_EXISTE%\x", lookup).unwrap_err();
    assert!(error.contains("NO_EXISTE"), "{error}");
    let error = expand_vars_with(r"%%\x", lookup).unwrap_err();
    assert!(error.contains("vacía"), "{error}");
}

#[test]
fn resolve_path_uses_the_process_environment() {
    let resolved = resolve_path(r"%USERPROFILE%\OhyaTest").unwrap();
    let profile = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap();
    assert_eq!(resolved, format!(r"{profile}\OhyaTest"));

    // %USER% es un alias de la carpeta del perfil.
    let user = resolve_path(r"%USER%\OhyaTest").unwrap();
    assert_eq!(user, format!(r"{profile}\OhyaTest"));

    assert!(resolve_path("").is_err());
    assert!(resolve_path("   ").is_err());
    assert!(resolve_path(r"%OHYA_VARIABLE_QUE_NO_EXISTE_12345%\x").is_err());
}

#[test]
fn resolve_absolute_path_requires_an_absolute_result() {
    let absolute = format!(
        r"{}\OhyaTest",
        std::env::var("USERPROFILE")
            .or_else(|_| std::env::var("HOME"))
            .unwrap()
    );
    let resolved = resolve_absolute_path(&absolute).unwrap();
    assert_eq!(resolved, Path::new(&absolute));

    let error = resolve_absolute_path("carpeta\\relativa").unwrap_err();
    assert!(error.contains("absoluta"), "{error}");
    let error = resolve_absolute_path("").unwrap_err();
    assert!(error.contains("vacía"), "{error}");
}

#[test]
fn rejects_archive_entries_that_escape_the_destination() {
    let root = Path::new(r"C:\Apps\TinyMouse");
    assert_eq!(
        destination_for(root, r"sub\TinyMouse.exe").unwrap(),
        root.join("sub").join("TinyMouse.exe")
    );
    assert_eq!(
        destination_for(root, "sub/dir/./file.txt").unwrap(),
        root.join("sub").join("dir").join("file.txt")
    );
    assert!(destination_for(root, r"..\evil.exe").is_err());
    assert!(destination_for(root, r"sub\..\..\evil.exe").is_err());
    assert!(destination_for(root, r"\absolute.exe").is_err());
    assert!(destination_for(root, r"C:\absolute.exe").is_err());
    assert!(destination_for(root, r"file.txt:stream").is_err());
    assert!(destination_for(root, "").is_err());
    assert!(destination_for(root, ".").is_err());
    assert!(sanitize_entry_path("a\0b").is_err());
    assert_eq!(
        sanitize_entry_path("a//b/./c").unwrap(),
        Path::new("a").join("b").join("c")
    );
}
