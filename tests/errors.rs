use ohya_int::{Actions, Config, ParseError};

fn all_actions() -> Actions {
    Actions::new()
        .register("convert")
        .register("export")
        .register("copy")
        .register("select")
        .register_with_argument("admin-run")
        .register_with_argument("open")
}

fn parse_err(text: &str) -> ParseError {
    let error = Config::parse(text, &all_actions()).unwrap_err();
    assert!(!error.to_string().is_empty());
    error
}

#[track_caller]
fn assert_error(text: &str, needle: &str) -> ParseError {
    let error = parse_err(text);
    assert!(
        error.to_string().contains(needle),
        "se esperaba '{needle}' en '{error}'"
    );
    error
}

// ----------------------------------------------------------------------
// Secciones y declaraciones globales
// ----------------------------------------------------------------------

#[test]
fn rejects_missing_titlebar_pages_and_bad_sections() {
    assert_error("[PAGE 1]\n", "titlebar");
    assert_error("titlebar=Demo\n", "ninguna página");
    assert_error("titlebar=Demo\n[PAGE 1\n", "cabecera de sección sin cerrar");
    assert_error("titlebar=Demo\n[OTRA 1]\n", "solo se admite [PAGE N]");
    assert_error("titlebar=Demo\n[PAGE]\n", "solo se admite [PAGE N]");
    assert_error("titlebar=Demo\n[PAGE x]\n", "solo se admite [PAGE N]");

    let duplicate = assert_error("titlebar=Demo\n[PAGE 1]\n[PAGE 1]\n", "duplicada");
    assert_eq!(duplicate.line(), Some(3));
    assert!(duplicate.message().contains("[PAGE 1]"));
}

#[test]
fn rejects_bad_global_lines() {
    assert_error("titlebar=Demo\nfoo\n", "se esperaba clave=valor");
    assert_error("=x\ntitlebar=Demo\n", "clave vacía");
    assert_error(
        "titlebar=\"Demo\n[PAGE 1]\n",
        "falta la comilla de cierre",
    );
    assert_error(
        "titlebar=Demo\nif a exists goto b.ini\n",
        "falta ':' en la condición if",
    );
    assert_error("titlebar=Demo\nif foo bar: exit\n", "condición if no soportada");
    assert_error(
        "titlebar=Demo\nif exists: goto b.ini\n",
        "falta la ruta en la condición if exists",
    );
    assert_error(
        "titlebar=Demo\nif C:\\Demo\\ exists: exit\n",
        "se esperaba 'goto archivo.ini'",
    );
    assert_error(
        "titlebar=Demo\nif C:\\Demo\\ exists: goto\n",
        "falta el archivo en goto",
    );
    assert_error(
        "titlebar=Demo\nif C:\\Demo\\ exists: goto \"sin cerrar\n",
        "falta la comilla de cierre",
    );
    assert_error(
        "titlebar=Demo\nif =True: exit\n",
        "falta el nombre del estado",
    );
    assert_error(
        "titlebar=Demo\nif flag=quizás: exit\n",
        "se esperaba True o False en la condición if",
    );
    assert_error("titlebar=Demo\nif flag=True: fly\n", "acción no soportada");
    assert_error(
        "titlebar=Demo\nif flag=True: go to [PAGE 9]\n[PAGE 1]\n",
        "apunta a [PAGE 9]",
    );
}

// ----------------------------------------------------------------------
// Propiedades y widgets de página
// ----------------------------------------------------------------------

fn page(body: &str) -> String {
    format!("titlebar=Demo\n[PAGE 1]\n{body}")
}

#[test]
fn rejects_unknown_page_properties_and_unquoted_titles() {
    assert_error(&page("color=red\n"), "propiedad de página desconocida");
    assert_error(&page("%FOO%\n"), "línea no reconocida en la página");
    assert_error(&page("title=Sin comillas\n"), "title: se esperaba una cadena entre comillas");
    assert_error(
        &page("text=\"Hola\" mundo\n"),
        "text: texto inesperado después de la comilla de cierre",
    );
    assert_error(&page("delete=\n"), "delete está vacío");
    assert_error(&page("delete=\"\"\n"), "delete está vacío");
    assert_error(
        &page("install-payload %PROGRESBAR%\n"),
        "se esperaba 'install-payload %PROGRESSBAR%'",
    );
    assert_error(
        &page("install-payload\ninstall-payload\n"),
        "la página ya tiene una operación",
    );
    assert_error(
        &page("delete=C:\\A\\\ninstall-payload\n"),
        "la página ya tiene una operación",
    );
}

#[test]
fn rejects_invalid_preview_zone_definitions() {
    assert_error(
        &page("%DROPANDSELECT%\n"),
        "%DROPANDSELECT% debe ir en la misma línea que %PREVIEWZONE%",
    );
    assert_error(
        &page("%PREVIEWZONE% %PREVIEWZONE%\n"),
        "%PREVIEWZONE% está duplicado en la línea",
    );
    assert_error(
        &page("%PREVIEWZONE% %DROPANDSELECT% %DROPANDSELECT%\n"),
        "%DROPANDSELECT% está duplicado en la línea",
    );
    assert_error(
        &page("%PREVIEWZONE%\n%PREVIEWZONE%\n"),
        "%PREVIEWZONE% duplicado en la página",
    );
    assert_error(&page("%PREVIEWZONE% fromage\n"), "línea de widget no reconocida");
    assert_error(&page("%PREVIEWZONE% from\n"), "se esperaba 'from [PAGE N]'");
    assert_error(
        &page("%PREVIEWZONE% from [PAGE 1\n"),
        "falta ']' en from [PAGE N]",
    );
    assert_error(
        &page("%PREVIEWZONE% from [PAGE] \n"),
        "página no válida en from [PAGE N]",
    );
    assert_error(&page("%PREVIEWZONE% from [PAGE 1]\n"), "misma página");
    assert_error(
        &page("%PREVIEWZONE% from [PAGE 9]\n"),
        "apunta a una página que no existe",
    );
    let error = assert_error(
        "titlebar=Demo\n[PAGE 1]\ntitle=\"Sin preview\"\n[PAGE 2]\n%PREVIEWZONE% from [PAGE 1]\n",
        "debe apuntar a una página con %PREVIEWZONE%",
    );
    assert_eq!(error.line(), Some(4));
    assert_error(
        &page("%PREVIEWZONE% from [PAGE 1] from [PAGE 1]\n"),
        "from duplicado",
    );
    assert_error(
        &page("%PREVIEWZONE% from [PAGE 1] %DROPANDSELECT%\n"),
        "misma página",
    );
}

#[test]
fn rejects_invalid_das_have_files_rules() {
    assert_error(
        &page("%PREVIEWZONE%\nwhen DAS-have-files = True: exit\n"),
        "when DAS-have-files requiere %PREVIEWZONE% %DROPANDSELECT% en la página",
    );
    assert_error(
        &page("%PREVIEWZONE% %DROPANDSELECT%\nwhen DAS-have-files = True: exit\nwhen DAS-have-files = True: exit\n"),
        "regla DAS-have-files duplicada en la página",
    );
    assert_error(
        &page("%PREVIEWZONE% %DROPANDSELECT%\nwhen DAS-have-files = True: go to [PAGE 9]\n"),
        "apunta a [PAGE 9]",
    );
    assert_error(
        &page("%PREVIEWZONE% %DROPANDSELECT%\n%BUTTON% text=\"Ir\"\nwhen DAS-have-files = True: exit\n"),
        "el botón 'Ir' no tiene su línea de acción",
    );
}

// ----------------------------------------------------------------------
// Botones y reglas when
// ----------------------------------------------------------------------

#[test]
fn rejects_invalid_buttons() {
    assert_error(&page("%BUTTON% text=\"Convertir\"\n"), "el botón 'Convertir' no tiene su línea de acción");
    assert_error(
        &page("%BUTTON% text=\"Convertir\"\n%PREVIEWZONE%\n"),
        "el botón 'Convertir' no tiene su línea de acción",
    );
    let error = assert_error(
        &page("%BUTTON% text=\"Uno\"\n%BUTTON% text=\"Dos\"\nwhen button-clicked = True: exit\n"),
        "el botón 'Uno' no tiene su línea de acción",
    );
    assert_eq!(error.line(), Some(4));
    assert_error(&page("%BUTTON% text=\"Salir\" color=red\n"), "opción de botón desconocida");
    assert_error(&page("%BUTTON% text=\"Salir\" foo\n"), "opción de botón no reconocida");
    assert_error(
        &page("%BUTTON% text=\"Salir\" align=center\n"),
        "alineación no válida",
    );
    assert_error(&page("%BUTTON% text=\"\"\n"), "etiqueta del botón está vacía");
    assert_error(&page("%BUTTON% Hola\n"), "se esperaba text=\"Etiqueta\"");
    assert_error(&page("%BUTTON% text=\"Salir\" align=left extra\n"), "opción de botón no reconocida");
}

#[test]
fn rejects_invalid_when_rules() {
    assert_error(
        &page("when button-clicked = True: exit\n"),
        "button-clicked sin %BUTTON% previo",
    );
    assert_error(
        &page("%BUTTON% text=\"Salir\"\nwhen foo-clicked = True: exit\n"),
        "evento when desconocido",
    );
    assert_error(
        &page("%BUTTON% text=\"Salir\"\nwhen button-clicked = True: fly\n"),
        "acción no soportada: 'fly'",
    );
    assert_error(
        &page("%BUTTON% text=\"Salir\"\nwhen button-clicked = True: export algo\n"),
        "no admite argumentos",
    );
    assert_error(
        &page("%BUTTON% text=\"Salir\"\nwhen button-clicked = True: open\n"),
        "falta el argumento de la acción 'open'",
    );
    assert_error(
        &page("%BUTTON% text=\"Salir\"\nwhen button-clicked = True: open \"\"\n"),
        "el argumento de la acción 'open' está vacío",
    );
    assert_error(
        &page("%BUTTON% text=\"Salir\"\nwhen button-clicked = True: open \"sin cerrar\n"),
        "falta la comilla de cierre",
    );
    assert_error("titlebar=Demo\nif flag=True: fly\n[PAGE 1]\n", "acción no soportada");
    assert_error("titlebar=Demo\nif flag=False: fly\n[PAGE 1]\n", "acción no soportada");
    // Una regla desactivada sigue validando la sintaxis de su acción.
    assert_error(
        &page("%BUTTON% text=\"Salir\"\nwhen button-clicked = False: fly\n"),
        "acción no soportada",
    );
    assert_error(
        &page("%BUTTON% text=\"Salir\"\nwhen button-clicked = False exit\n"),
        "falta ':' en la regla when",
    );
    assert_error(
        &page("%BUTTON% text=\"Salir\"\nwhen button-clicked True: exit\n"),
        "falta '=' en la regla when",
    );
    assert_error(
        &page("%BUTTON% text=\"Salir\"\nwhen button-clicked = quizás: exit\n"),
        "se esperaba True o False en la regla when",
    );
    assert_error(
        &page("%BUTTON% text=\"A\"\nwhen nextbutton-clicked = True: exit\n"),
        "el botón 'A' no tiene acción",
    );
    let error = assert_error(
        &page("%BUTTON% text=\"A\"\nwhen progressbar-finish = True: exit\n"),
        "se esperaba 'when button-clicked = True: ...'",
    );
    assert!(error.to_string().contains("button-clicked"), "{error}");
    assert!(error.to_string().contains("el botón 'A'"), "{error}");
    // Una regla desactivada no consume el botón pendiente ni exige acción.
    let enabled_after = page(
        "%BUTTON% text=\"A\"\nwhen nextbutton-clicked = False: exit\nwhen button-clicked = True: exit\n",
    );
    let config = Config::parse(&enabled_after, &all_actions()).unwrap();
    assert_eq!(config.pages[0].buttons[0].action, Some(ohya_int::Action::Exit));
}

// ----------------------------------------------------------------------
// Casillas
// ----------------------------------------------------------------------

#[test]
fn rejects_invalid_checkboxes() {
    assert_error(
        &page("%CHECKBOX% \"Iniciar\"\n%CLOSEBUTTON%\n"),
        "la casilla 'Iniciar' no tiene línea de acción",
    );
    let error = assert_error(
        &page("%CHECKBOX% \"Iniciar\"\n"),
        "la casilla 'Iniciar' no tiene línea de acción",
    );
    assert_eq!(error.line(), Some(3));
    // Otra casilla o un widget entre medias no completan la casilla pendiente;
    // el error llega al encontrar la siguiente casilla o al cerrar la página.
    assert_error(
        &page("%CHECKBOX% \"A\"\n%CHECKBOX% \"B\"\n\"B\"=True open C:\\x\n"),
        "la casilla anterior no tiene su línea de acción",
    );
    assert_error(
        &page("%CHECKBOX% \"A\"\n%PROGRESSBAR%\n"),
        "la casilla 'A' no tiene línea de acción",
    );
    // La línea de casilla se valida aunque no haya %CHECKBOX% pendiente.
    assert_error(
        &page("\"A\"=quizás open C:\\x\n"),
        "se esperaba True o False para la casilla",
    );
    assert_error(
        &page("%CHECKBOX% Iniciar\n"),
        "casilla: se esperaba una cadena entre comillas",
    );
    assert_error(
        &page("\"Iniciar\"=True open C:\\x\n"),
        "línea de casilla sin %CHECKBOX% previo",
    );
    assert_error(
        &page("%CHECKBOX% \"A\"\n\"A\" True open C:\\x\n"),
        "falta '=' después de la casilla",
    );
    assert_error(
        &page("%CHECKBOX% \"A\"\n\"A\"=True\n"),
        "falta la acción de la casilla",
    );
    assert_error(
        &page("%CHECKBOX% \"A\"\n\"A\"=quizás open C:\\x\n"),
        "se esperaba True o False para la casilla",
    );
    assert_error(
        &page("%CHECKBOX% \"A\"\n\"B\"=True open C:\\x\n"),
        "la casilla 'B' no coincide con 'A'",
    );
    assert_error(
        &page("%CHECKBOX% \"A\"\n\"A\"=True fly C:\\x\n"),
        "acción de casilla no registrada: 'fly'",
    );
    assert_error(
        &page("%CHECKBOX% \"A\"\n\"A\"=True open\n"),
        "falta el argumento de la acción 'open'",
    );
    assert_error(
        &page("%CHECKBOX% \"A\"\n\"A\"=True export algo\n"),
        "no admite argumentos",
    );
    assert_error(
        &page("%CHECKBOX% \"A\"\n\"A\"=True open C:\\x\n\"A\"=True open C:\\y\n"),
        "línea de casilla sin %CHECKBOX% previo",
    );
}

#[test]
fn rejects_checkbox_action_when_no_actions_are_registered() {
    let error = Config::parse(
        &page("%CHECKBOX% \"A\"\n\"A\"=True open C:\\x\n"),
        &Actions::new(),
    )
    .unwrap_err();
    assert!(
        error.to_string().contains("acción de casilla no registrada: 'open'"),
        "{error}"
    );
}

// ----------------------------------------------------------------------
// time.sleep, operaciones y destinos
// ----------------------------------------------------------------------

#[test]
fn rejects_invalid_page_level_sleep() {
    assert_error(
        &page("time.sleep(1) exit\n"),
        "time.sleep en una página debe ir solo",
    );
    assert_error(
        &page("time.sleep(2)\ntime.sleep(3)\n"),
        "time.sleep duplicado en la página",
    );
    assert_error(
        &page("time.sleep(-1)\n"),
        "time.sleep requiere un número de segundos finito y no negativo",
    );
    assert_error(&page("time.sleep 3\n"), "se esperaba 'time.sleep(segundos)'");
    assert_error(&page("time.sleep(3\n"), "falta ')' en time.sleep(...)");
}

#[test]
fn rejects_invalid_time_sleep_actions() {
    for (rule, expected) in [
        ("time.sleep(-1) go to [PAGE 2]", "no negativo"),
        ("time.sleep(abc) go to [PAGE 2]", "no válidos"),
        ("time.sleep(inf) go to [PAGE 2]", "finito y no negativo"),
        ("time.sleep(1e300) go to [PAGE 2]", "fuera de rango"),
        ("time.sleep(3)", "debe ir seguido"),
        ("time.sleep 3 go to [PAGE 2]", "time.sleep(segundos)"),
        ("time.sleep(3 go to [PAGE 2]", "falta ')' en time.sleep(...)"),
        ("time.sleep(1) time.sleep(2) exit", "no soportada"),
        ("time.sleep(3) go to [PAGE 9]", "[PAGE 9]"),
    ] {
        let text = format!(
            "titlebar=\"Demo\"\n[PAGE 1]\nwhen nextbutton-clicked = True: {rule}\n\n[PAGE 2]\ntitle=\"Fin\"\n"
        );
        assert_error(&text, expected);
    }
}

#[test]
fn rejects_actions_with_unknown_page_targets() {
    let base = "titlebar=Demo\n[PAGE 1]\n\
        %BUTTON% text=\"Ir\"\nwhen button-clicked = True: go to [PAGE 2]\n\
        %NEXTBUTTON%\nwhen nextbutton-clicked = True: go to [PAGE 2]\n\
        %BACKBUTTON%\nwhen backbutton-clicked = True: go to [PAGE 2]\n\
        [PAGE 2]\n\
        %CLOSEBUTTON%\nwhen closebutton-clicked = True: go to [PAGE 1]\n\
        when progressbar-finish = True: go to [PAGE 1]\n";
    let replacements = [
        ("when button-clicked = True: go to [PAGE 2]", "when button-clicked = True: go to [PAGE 9]"),
        ("when nextbutton-clicked = True: go to [PAGE 2]", "when nextbutton-clicked = True: go to [PAGE 9]"),
        ("when backbutton-clicked = True: go to [PAGE 2]", "when backbutton-clicked = True: go to [PAGE 9]"),
        ("when closebutton-clicked = True: go to [PAGE 1]", "when closebutton-clicked = True: go to [PAGE 9]"),
        ("when progressbar-finish = True: go to [PAGE 1]", "when progressbar-finish = True: go to [PAGE 9]"),
        ("when progressbar-finish = True: go to [PAGE 1]", "when progressbar-finish = True: time.sleep(2) go to [PAGE 9]"),
    ];
    for (from, to) in replacements {
        let broken = base.replace(from, to);
        let error = parse_err(&broken);
        assert!(
            error.to_string().contains("apunta a [PAGE 9]") || error.to_string().contains("[PAGE 9]"),
            "{error}"
        );
    }
}

#[test]
fn rejects_malformed_go_to_and_custom_actions() {
    let cases = [
        ("go to", "se esperaba 'go to [PAGE N]'"),
        ("go to PAGE 1", "se esperaba 'go to [PAGE N]'"),
        ("go to [PAGE x]", "destino de página no válido"),
        ("go to [PAGE 9]", "apunta a [PAGE 9]"),
        ("exit extra", "acción no soportada: 'exit'"),
    ];
    for (action, expected) in cases {
        let text = format!(
            "titlebar=Demo\n[PAGE 1]\n%BUTTON% text=\"A\"\nwhen button-clicked = True: {action}\n"
        );
        assert_error(&text, expected);
    }
}

#[test]
fn custom_actions_require_the_registry() {
    let text = page("%BUTTON% text=\"A\"\nwhen button-clicked = True: export\n");
    let error = Config::parse(&text, &Actions::new()).unwrap_err();
    assert!(
        error.to_string().contains("acción no soportada: 'export'"),
        "{error}"
    );

    let error = Config::parse(
        &page("%CHECKBOX% \"A\"\n\"A\"=True open C:\\x\n"),
        &Actions::new(),
    )
    .unwrap_err();
    assert!(
        error.to_string().contains("acción de casilla no registrada: 'open'"),
        "{error}"
    );
}
