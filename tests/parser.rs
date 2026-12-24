use std::time::Duration;

use ohya_int::{
    Action, Actions, ArgumentMode, ButtonAlign, Config, CustomAction, GlobalRule, Operation,
};

// Copias de los archivos reales de los repositorios del instalador y Rich.
const INSTALLER: &str = include_str!("fixtures/installer-config.ini");
const UNINSTALLER: &str = include_str!("fixtures/uninstaller-config.ini");
const RICH_UI: &str = include_str!("fixtures/rich-ui.ini");

fn rich_actions() -> Actions {
    Actions::new()
        .register("convert")
        .register("export")
        .register("copy")
        .register("select")
}

fn installer_actions() -> Actions {
    Actions::new()
        .register_with_argument("admin-run")
        .register_with_argument("open")
}

fn custom(name: &str, argument: Option<&str>) -> Action {
    Action::Custom(CustomAction::new(name, argument.map(str::to_string)))
}

fn delayed(seconds: f64, action: Action) -> Action {
    Action::Delayed {
        delay: Duration::try_from_secs_f64(seconds).unwrap(),
        action: Box::new(action),
    }
}

#[test]
fn parses_the_real_rich_ui() {
    let config = Config::parse(RICH_UI, &rich_actions()).expect("ui.ini de Rich");
    assert_eq!(config.titlebar, "Rich");
    assert!(config.properties.is_empty());
    assert!(config.global_rules.is_empty());
    assert_eq!(config.pages.len(), 3);
    assert_eq!(config.drop_page_index(), Some(0));

    let page1 = &config.pages[0];
    assert_eq!(page1.number, 1);
    assert_eq!(page1.title.as_deref(), Some("Arrastra aquí los archivos"));
    assert!(page1
        .text
        .as_deref()
        .unwrap()
        .contains("PNG cuadrados de hasta 256 px"));
    assert_eq!(page1.text_with_files, None);
    assert_eq!(page1.window_title, None);
    assert!(page1.preview_zone);
    assert_eq!(page1.preview_from, None);
    assert!(page1.drop_and_select);
    assert_eq!(page1.drop_text.as_deref(), Some("Suelta aquí tus PNG"));
    assert_eq!(
        page1.select_text.as_deref(),
        Some("o haz click para seleccionarlos")
    );
    assert_eq!(page1.on_files_loaded, Some(Action::GoTo(2)));
    assert!(page1.buttons.is_empty());
    assert!(!page1.progressbar);
    assert!(page1.checkboxes.is_empty());

    let page2 = &config.pages[1];
    assert_eq!(page2.number, 2);
    assert_eq!(page2.title.as_deref(), Some("Previsualización"));
    assert_eq!(
        page2.text.as_deref(),
        Some("Observa si los iconos se ven bien.")
    );
    assert!(page2.preview_zone);
    assert_eq!(page2.preview_from, Some(1));
    assert!(!page2.drop_and_select);
    assert_eq!(page2.on_files_loaded, None);
    let buttons: Vec<(&str, ButtonAlign, Option<Action>)> = page2
        .buttons
        .iter()
        .map(|button| (button.label.as_str(), button.align, button.action.clone()))
        .collect();
    assert_eq!(
        buttons,
        vec![
            ("Atrás", ButtonAlign::Left, Some(Action::GoTo(1))),
            ("Siguente", ButtonAlign::Right, Some(Action::GoTo(3))),
        ]
    );

    let page3 = &config.pages[2];
    assert_eq!(page3.number, 3);
    assert_eq!(page3.title.as_deref(), Some("Exportar"));
    let text = page3.text.as_deref().unwrap();
    assert!(text.contains("%COUNT%"));
    assert!(text.contains("%imagen/imágenes%"));
    assert!(text.contains("%SIZE%"));
    assert!(page3.preview_zone);
    assert_eq!(page3.preview_from, Some(1));
    assert!(!page3.drop_and_select);
    let buttons: Vec<(&str, ButtonAlign, Option<Action>)> = page3
        .buttons
        .iter()
        .map(|button| (button.label.as_str(), button.align, button.action.clone()))
        .collect();
    assert_eq!(
        buttons,
        vec![
            ("Atrás", ButtonAlign::Left, Some(Action::GoTo(2))),
            ("Exportar", ButtonAlign::Right, Some(custom("export", None))),
            ("Copiar", ButtonAlign::Right, Some(custom("copy", None))),
        ]
    );

    assert_eq!(config.page_index(3), Some(2));
    assert!(config.page(1).is_some());
    assert!(config.page(9).is_none());
}

#[test]
fn parses_the_real_installer_config() {
    let config = Config::parse(INSTALLER, &installer_actions()).expect("installer-config.ini");
    assert_eq!(config.titlebar, "Instalador de TinyMouse");
    assert_eq!(config.property("admin-permissions-required"), Some("True"));
    assert_eq!(
        config.bool_property("admin-permissions-required"),
        Some(true)
    );
    assert_eq!(config.property("installer-icon"), Some("install-icon.ico"));
    assert_eq!(
        config.property("install-location"),
        Some(r"%USER%\AppData\Local\TinyMouse\")
    );
    assert_eq!(config.property("no-existe"), None);
    assert_eq!(config.bool_property("installer-icon"), None);

    assert_eq!(
        config.global_rules,
        vec![
            GlobalRule::IfExists {
                path: r"%USER%\AppData\Local\TinyMouse\".to_string(),
                config: "uninstaller-config.ini".to_string(),
            },
            GlobalRule::IfState {
                state: "admin-permissions-granted".to_string(),
                value: false,
                action: Action::Exit,
            },
        ]
    );

    assert_eq!(config.pages.len(), 3);

    let page1 = &config.pages[0];
    assert_eq!(page1.number, 1);
    assert_eq!(page1.title.as_deref(), Some("Instalando TinyMouse"));
    assert!(page1.progressbar);
    assert_eq!(page1.initial_delay, Some(Duration::from_secs(3)));
    assert_eq!(page1.operation, Some(Operation::InstallPayload));
    assert_eq!(
        page1.on_progress_finish,
        Some(delayed(3.0, Action::GoTo(2)))
    );
    assert!(!page1.preview_zone);
    assert!(!page1.close_button);
    assert!(page1.buttons.is_empty());

    let page2 = &config.pages[1];
    assert_eq!(page2.number, 2);
    assert_eq!(page2.title.as_deref(), Some("Aviso"));
    let text = page2.text.as_deref().unwrap();
    assert!(text.starts_with("TinyMouse no tiene interfaz a propósito"));
    assert!(text.ends_with("startup-remove.vbs."));
    assert!(page2.next_button);
    assert_eq!(page2.on_next_click, Some(Action::GoTo(3)));

    let page3 = &config.pages[2];
    assert_eq!(page3.number, 3);
    assert_eq!(page3.title.as_deref(), Some("Ya casi está."));
    assert_eq!(page3.checkboxes.len(), 2);

    let first = &page3.checkboxes[0];
    assert_eq!(first.label, "Iniciar con Windows");
    assert!(first.checked);
    assert_eq!(
        first.action,
        Some(custom(
            "admin-run",
            Some(r"%USER%\AppData\Local\TinyMouse\startup-add.vbs")
        ))
    );

    let second = &page3.checkboxes[1];
    assert_eq!(second.label, "Abrir el directorio de instalación");
    assert!(second.checked);
    assert_eq!(
        second.action,
        Some(custom(
            "open",
            Some(r"%USER%\AppData\Local\TinyMouse\")
        ))
    );

    assert!(page3.close_button);
    // %CLOSEBUTTON% sin regla explícita cierra el programa.
    assert_eq!(page3.on_close_click, Some(Action::Exit));
}

#[test]
fn parses_the_real_uninstaller_config() {
    let config = Config::parse(UNINSTALLER, &installer_actions()).expect("uninstaller-config.ini");
    assert_eq!(config.titlebar, "Instalador de TinyMouse");
    assert_eq!(config.property("installer-icon"), Some("install-icon.ico"));
    assert_eq!(
        config.property("install-location"),
        Some(r"%USER%\AppData\Local\TinyMouse\")
    );
    assert!(config.global_rules.len() == 1);
    assert_eq!(
        config.global_rules[0],
        GlobalRule::IfState {
            state: "admin-permissions-granted".to_string(),
            value: false,
            action: Action::Exit,
        }
    );
    assert_eq!(config.pages.len(), 7);
    let numbers: Vec<u32> = config.pages.iter().map(|page| page.number).collect();
    assert_eq!(numbers, vec![1, 2, 3, 4, 5, 6, 7]);

    let menu = &config.pages[0];
    assert_eq!(
        menu.title.as_deref(),
        Some("TinyMouse ya está instalado. ¿Qué quieres hacer?")
    );
    let labels: Vec<(&str, Option<Action>)> = menu
        .buttons
        .iter()
        .map(|button| (button.label.as_str(), button.action.clone()))
        .collect();
    assert_eq!(
        labels,
        vec![
            ("Reinstalar", Some(Action::GoTo(2))),
            ("Desinstalar", Some(Action::GoTo(3))),
        ]
    );

    let reinstall_warning = &config.pages[1];
    assert_eq!(
        reinstall_warning.text.as_deref(),
        Some("Advertencia: la reinstalación borra las configuraciones.")
    );
    assert!(reinstall_warning.next_button);
    assert!(reinstall_warning.back_button);
    assert_eq!(reinstall_warning.on_next_click, Some(Action::GoTo(4)));
    assert_eq!(reinstall_warning.on_back_click, Some(Action::GoTo(1)));

    let uninstall = &config.pages[2];
    assert_eq!(uninstall.title.as_deref(), Some("Desinstalando"));
    assert_eq!(
        uninstall.operation,
        Some(Operation::Delete(
            r"%USER%\AppData\Local\TinyMouse\".to_string()
        ))
    );
    assert!(uninstall.progressbar);
    assert_eq!(uninstall.initial_delay, Some(Duration::from_secs(3)));
    assert_eq!(
        uninstall.on_progress_finish,
        Some(delayed(3.0, Action::GoTo(5)))
    );

    let reinstall_delete = &config.pages[3];
    assert_eq!(
        reinstall_delete.operation,
        Some(Operation::Delete(
            r"%USER%\AppData\Local\TinyMouse\".to_string()
        ))
    );
    assert_eq!(
        reinstall_delete.on_progress_finish,
        Some(delayed(3.0, Action::GoTo(6)))
    );

    let done = &config.pages[4];
    assert_eq!(done.title.as_deref(), Some("Desinstalación completada."));
    assert!(done.close_button);
    assert_eq!(done.on_close_click, Some(Action::Exit));

    let reinstall_extract = &config.pages[5];
    assert_eq!(reinstall_extract.operation, Some(Operation::InstallPayload));
    assert!(reinstall_extract.progressbar);
    assert_eq!(
        reinstall_extract.on_progress_finish,
        Some(delayed(3.0, Action::GoTo(7)))
    );

    let last = &config.pages[6];
    assert_eq!(last.checkboxes.len(), 2);
    assert!(last.close_button);
    assert_eq!(last.on_close_click, Some(Action::Exit));
}

#[test]
fn parses_comments_bom_crlf_plain_values_and_aliases() {
    let text = "\u{feff}; comentario\r\n# otro\r\ntitlebar = Rich\r\n\r\n[page 3]\r\ntitle=\"Hola\"\r\ntext=Texto sin comillas\r\n%previewzone% %dropandselect%\r\ndrop-hint=\"Suelta\"\r\nselect-hint=\"Elige\"\r\n%BUTTON% text \"Ir\"\r\nwhen button-clicked = True: go to [PAGE 7]\r\n\r\n[PAGE 7]\r\ntitle=\"Fin\"\r\n";
    let config = Config::parse(text, &Actions::new()).unwrap();
    assert_eq!(config.titlebar, "Rich");
    let page = &config.pages[0];
    assert_eq!(page.number, 3);
    assert_eq!(page.text.as_deref(), Some("Texto sin comillas"));
    assert!(page.preview_zone);
    assert!(page.drop_and_select);
    assert_eq!(page.drop_text.as_deref(), Some("Suelta"));
    assert_eq!(page.select_text.as_deref(), Some("Elige"));
    assert_eq!(page.buttons[0].label, "Ir");
    assert_eq!(page.buttons[0].align, ButtonAlign::Right);
    assert_eq!(page.buttons[0].action, Some(Action::GoTo(7)));
    assert_eq!(config.pages[1].number, 7);
}

#[test]
fn parses_page_text_variants_and_window_title() {
    let text = r#"
titlebar="Ventana principal"
[PAGE 1]
title="Título \"con\" escapes\\y\tsalto"
text="Con comillas"
text-with-files="Con archivos"
window-title=Sin comillas
drop-text="Suelta"
select-text=Selecciona
"#;
    let config = Config::parse(text, &Actions::new()).unwrap();
    assert_eq!(config.titlebar, "Ventana principal");
    let page = &config.pages[0];
    assert_eq!(
        page.title.as_deref(),
        Some("Título \"con\" escapes\\y\tsalto")
    );
    assert_eq!(page.text.as_deref(), Some("Con comillas"));
    assert_eq!(page.text_with_files.as_deref(), Some("Con archivos"));
    assert_eq!(page.window_title.as_deref(), Some("Sin comillas"));
    assert_eq!(page.drop_text.as_deref(), Some("Suelta"));
    assert_eq!(page.select_text.as_deref(), Some("Selecciona"));
}

#[test]
fn accepts_closed_and_unclosed_text_quotes() {
    let closed = r#"
titlebar=Demo
[PAGE 1]
title="Aviso"
text="TinyMouse no tiene interfaz."
"#;
    let open = closed.replace("interfaz.\"", "interfaz.");
    for (label, text) in [("comilla cerrada", closed), ("comilla ausente", &open)] {
        let config = Config::parse(text, &Actions::new())
            .unwrap_or_else(|error| panic!("{label}: {error}"));
        assert_eq!(
            config.pages[0].text.as_deref(),
            Some("TinyMouse no tiene interfaz."),
            "{label}"
        );
    }
}

#[test]
fn button_clicked_binds_to_pending_widgets() {
    let text = r#"
titlebar=Demo
[PAGE 1]
%BUTTON% text="Reinstalar"
when button-clicked = True: go to [PAGE 2]
%BUTTON% text="Desinstalar"
when button-clicked = True: go to [PAGE 3]

[PAGE 2]
%NEXTBUTTON%
when button-clicked = True: go to [PAGE 1]
%BACKBUTTON%
when button-clicked = True: exit

[PAGE 3]
%CLOSEBUTTON%
when closebutton-clicked = False: exit
"#;
    let config = Config::parse(text, &Actions::new()).unwrap();
    let page1 = &config.pages[0];
    assert_eq!(page1.buttons.len(), 2);
    assert_eq!(page1.buttons[0].label, "Reinstalar");
    assert_eq!(page1.buttons[0].action, Some(Action::GoTo(2)));
    assert_eq!(page1.buttons[1].label, "Desinstalar");
    assert_eq!(page1.buttons[1].action, Some(Action::GoTo(3)));

    let page2 = &config.pages[1];
    assert!(page2.next_button);
    assert_eq!(page2.on_next_click, Some(Action::GoTo(1)));
    assert!(page2.back_button);
    assert_eq!(page2.on_back_click, Some(Action::Exit));

    // La regla desactivada no asigna acción y el cierre por defecto sigue activo.
    let page3 = &config.pages[2];
    assert!(page3.close_button);
    assert_eq!(page3.on_close_click, Some(Action::Exit));
}

#[test]
fn accepts_named_button_events_and_left_alignment_options() {
    let text = r#"
titlebar=Demo
[PAGE 1]
%BUTTON% text="Atrás" align=left
when button-clicked = True: go to [PAGE 2]
%BUTTON% "Siguiente" align=right
when button-clicked = True: go to [PAGE 2]
%BUTTON% text="Salir"
when button-clicked = True: exit
%NEXTBUTTON%
when nextbutton-clicked = True: go to [PAGE 2]
%BACKBUTTON%
when backbutton-clicked = True: exit
%CLOSEBUTTON%
when closebutton-clicked = True: exit

[PAGE 2]
%PROGRESSBAR%
when progressbar-finish = True: time.sleep(1.25) exit
"#;
    let config = Config::parse(text, &Actions::new()).unwrap();
    let page = &config.pages[0];
    assert_eq!(page.buttons[0].align, ButtonAlign::Left);
    assert_eq!(page.buttons[1].align, ButtonAlign::Right);
    assert_eq!(page.buttons[2].align, ButtonAlign::Right);
    assert_eq!(page.buttons[0].action, Some(Action::GoTo(2)));
    assert_eq!(page.buttons[1].action, Some(Action::GoTo(2)));
    assert_eq!(page.buttons[2].action, Some(Action::Exit));
    assert_eq!(page.on_next_click, Some(Action::GoTo(2)));
    assert_eq!(page.on_back_click, Some(Action::Exit));
    assert_eq!(page.on_close_click, Some(Action::Exit));

    let page2 = &config.pages[1];
    assert!(page2.progressbar);
    assert_eq!(page2.on_progress_finish, Some(delayed(1.25, Action::Exit)));
}

#[test]
fn button_clicked_without_pending_widget_uses_first_standard_button() {
    let text = r#"
titlebar=Demo
[PAGE 1]
%BACKBUTTON%
when button-clicked = True: exit
%NEXTBUTTON%
when button-clicked = True: go to [PAGE 2]

[PAGE 2]
%CLOSEBUTTON%
%NEXTBUTTON%
when nextbutton-clicked = True: exit
when button-clicked = True: go to [PAGE 1]
"#;
    let config = Config::parse(text, &Actions::new()).unwrap();
    // Tras %BACKBUTTON%, button-clicked se asigna a Atrás; tras %NEXTBUTTON%,
    // a Siguiente.
    assert_eq!(config.pages[0].on_back_click, Some(Action::Exit));
    assert_eq!(config.pages[0].on_next_click, Some(Action::GoTo(2)));
    // En la página 2, nextbutton-clicked consume el pendiente (Siguiente);
    // el button-clicked posterior cae al primer botón estándar presente
    // (Siguiente, aunque esté declarado después de Cerrar).
    assert_eq!(config.pages[1].on_next_click, Some(Action::GoTo(1)));
    assert_eq!(config.pages[1].on_close_click, Some(Action::Exit));
}

#[test]
fn parses_checkboxes_and_their_action_lines() {
    let text = r#"
titlebar=Demo
[PAGE 1]
%CHECKBOX% "Iniciar con Windows"
"iniciar con windows"=True admin-run "C:\Program Files\Demo\startup.vbs"
%CHECKBOX% "Abrir carpeta"
"Abrir carpeta"=False open %USER%\AppData\Local\Demo\
%NEXTBUTTON%
when button-clicked = True: go to [PAGE 2]

[PAGE 2]
when closebutton-clicked = True: go to [PAGE 1]
%CLOSEBUTTON%
"#;
    let config = Config::parse(text, &installer_actions()).unwrap();
    let page = &config.pages[0];
    assert_eq!(page.checkboxes.len(), 2);
    assert_eq!(page.checkboxes[0].label, "Iniciar con Windows");
    assert!(page.checkboxes[0].checked);
    assert_eq!(
        page.checkboxes[0].action,
        Some(custom("admin-run", Some(r"C:\Program Files\Demo\startup.vbs")))
    );
    assert_eq!(page.checkboxes[1].label, "Abrir carpeta");
    assert!(!page.checkboxes[1].checked);
    assert_eq!(
        page.checkboxes[1].action,
        Some(custom("open", Some(r"%USER%\AppData\Local\Demo\")))
    );
    // La casilla no interfiere con el %NEXTBUTTON% pendiente.
    assert_eq!(page.on_next_click, Some(Action::GoTo(2)));
    // La regla nombrada puede ir antes del widget de cierre.
    assert_eq!(config.pages[1].on_close_click, Some(Action::GoTo(1)));
}

#[test]
fn parses_custom_actions_with_and_without_argument() {
    let actions = Actions::new()
        .register("export")
        .register_with_argument("open")
        .register("notify");
    let text = r#"
titlebar=Demo
if admin-permissions-granted=False: notify
[PAGE 1]
%BUTTON% text="Uno"
when button-clicked = True: open "C:\Archivos con espacios\app.exe"
%BUTTON% text="Dos"
when button-clicked = True: time.sleep(1.5) open %USER%\x.txt
%BUTTON% text="Tres"
when button-clicked = True: EXPORT
%BUTTON% text="Cuatro"
when button-clicked = True: time.sleep(0) notify
"#;
    let config = Config::parse(text, &actions).unwrap();
    // El nombre canónico es el registrado, en minúsculas, y el argumento
    // entrecomillado pierde las comillas exteriores.
    assert_eq!(
        config.pages[0].buttons[0].action,
        Some(custom("open", Some(r"C:\Archivos con espacios\app.exe")))
    );
    assert_eq!(
        config.pages[0].buttons[1].action,
        Some(delayed(1.5, custom("open", Some(r"%USER%\x.txt"))))
    );
    assert_eq!(
        config.pages[0].buttons[2].action,
        Some(custom("export", None))
    );
    // Un retardo de cero equivale a ejecutar la acción directamente.
    assert_eq!(
        config.pages[0].buttons[3].action,
        Some(custom("notify", None))
    );
    assert_eq!(
        config.global_rules,
        vec![GlobalRule::IfState {
            state: "admin-permissions-granted".to_string(),
            value: false,
            action: custom("notify", None),
        }]
    );
}

#[test]
fn parses_global_if_exists_and_quoted_targets() {
    let text = r#"
if %USER%\Demo\ exists: goto "otra config.ini"
if C:\Demo\ exists: goto otra.ini
admin-permissions-requited=True
titlebar="Demo"
install-location="C:\Demo\\"
[PAGE 1]
"#;
    let config = Config::parse(text, &Actions::new()).unwrap();
    assert_eq!(
        config.global_rules,
        vec![
            GlobalRule::IfExists {
                path: r"%USER%\Demo\".to_string(),
                config: "otra config.ini".to_string(),
            },
            GlobalRule::IfExists {
                path: r"C:\Demo\".to_string(),
                config: "otra.ini".to_string(),
            },
        ]
    );
    // El alias de la propiedad administrativa es una propiedad global más.
    assert_eq!(
        config.bool_property("admin-permissions-requited"),
        Some(true)
    );
    assert_eq!(config.titlebar, "Demo");
    assert_eq!(config.property("install-location"), Some(r"C:\Demo\"));
}

#[test]
fn parses_page_delays_operations_and_disabled_conditions() {
    let text = r#"
titlebar="Demo"
if admin-permissions-granted=False: exit
[PAGE 1]
title="Instalando"
time.sleep(0)
time.sleep(3)
install-payload %PROGRESSBAR%
when progressbar-finish = True: time.sleep(3) go to [PAGE 2]

[PAGE 2]
title="Borrando"
time.sleep(1.5)
delete=%USER%\Demo\
%PROGRESSBAR%
when progressbar-finish = True: go to [PAGE 3]

[PAGE 3]
title="Fin"
%CLOSEBUTTON%
when closebutton-clicked = False: exit
"#;
    let config = Config::parse(text, &Actions::new()).unwrap();
    let page1 = &config.pages[0];
    assert!(page1.progressbar);
    assert_eq!(page1.initial_delay, Some(Duration::from_secs(3)));
    assert_eq!(page1.operation, Some(Operation::InstallPayload));
    assert_eq!(
        page1.on_progress_finish,
        Some(delayed(3.0, Action::GoTo(2)))
    );

    let page2 = &config.pages[1];
    assert_eq!(
        page2.operation,
        Some(Operation::Delete(r"%USER%\Demo\".to_string()))
    );
    assert_eq!(page2.initial_delay, Some(Duration::from_millis(1500)));
    assert_eq!(page2.on_progress_finish, Some(Action::GoTo(3)));

    // La regla desactivada no impide el cierre por defecto.
    assert_eq!(config.pages[2].on_close_click, Some(Action::Exit));
}

#[test]
fn parses_operations_without_explicit_progressbar() {
    let text = r#"
titlebar=Demo
[PAGE 1]
install-payload
delete=%USER%\Demo\
"#;
    // Dos operaciones en la misma página es un error; aquí se comprueba que
    // `install-payload` sin %PROGRESSBAR% es válido y luego se prueba `delete=`.
    let error = Config::parse(text, &Actions::new()).unwrap_err();
    assert!(error.message().contains("ya tiene una operación"), "{error}");

    let with_payload = "titlebar=Demo\n[PAGE 1]\ninstall-payload\n";
    let config = Config::parse(with_payload, &Actions::new()).unwrap();
    assert_eq!(config.pages[0].operation, Some(Operation::InstallPayload));
    assert!(!config.pages[0].progressbar);

    let with_delete = "titlebar=Demo\n[PAGE 1]\ndelete = C:\\Demo\\\n";
    let config = Config::parse(with_delete, &Actions::new()).unwrap();
    assert_eq!(
        config.pages[0].operation,
        Some(Operation::Delete(r"C:\Demo\".to_string()))
    );
    assert!(!config.pages[0].progressbar);
}

#[test]
fn preview_zone_tokens_can_appear_in_any_order() {
    let text = r#"
titlebar=Demo
[PAGE 1]
%PREVIEWZONE% %DROPANDSELECT%
[PAGE 2]
%DROPANDSELECT% %PREVIEWZONE%
[PAGE 3]
from [PAGE 1] %PREVIEWZONE%
[PAGE 4]
%PREVIEWZONE% from [PAGE 1] %DROPANDSELECT%
when DAS-have-files = False: exit
"#;
    let config = Config::parse(text, &Actions::new()).unwrap();
    assert!(config.pages[0].preview_zone && config.pages[0].drop_and_select);
    assert!(config.pages[1].preview_zone && config.pages[1].drop_and_select);
    assert!(config.pages[2].preview_zone);
    assert_eq!(config.pages[2].preview_from, Some(1));
    assert!(!config.pages[2].drop_and_select);
    assert_eq!(config.pages[3].preview_from, Some(1));
    assert!(config.pages[3].drop_and_select);
    // DAS-have-files = False se ignora.
    assert_eq!(config.pages[3].on_files_loaded, None);
}

#[test]
fn accepts_time_sleep_variants() {
    let text = r#"
titlebar=Demo
[PAGE 1]
%BUTTON% text="A"
when button-clicked = True: time.sleep(0.25) exit
%BUTTON% text="B"
when button-clicked = True: TIME.SLEEP(2) go to [PAGE 2]
[PAGE 2]
"#;
    let config = Config::parse(text, &Actions::new()).unwrap();
    assert_eq!(
        config.pages[0].buttons[0].action,
        Some(delayed(0.25, Action::Exit))
    );
    assert_eq!(
        config.pages[0].buttons[1].action,
        Some(delayed(2.0, Action::GoTo(2)))
    );
    assert_eq!(
        config.pages[0]
            .buttons[0]
            .action
            .as_ref()
            .unwrap()
            .target_page(),
        None
    );
    assert_eq!(
        config.pages[0]
            .buttons[1]
            .action
            .as_ref()
            .unwrap()
            .target_page(),
        Some(2)
    );
}

#[test]
fn rich_actions_are_custom_actions_in_the_unified_parser() {
    let text = r#"
titlebar=Rich
[PAGE 1]
%BUTTON% text="Convertir"
when button-clicked = True: time.sleep(0.5) CONVERT
[PAGE 2]
%BUTTON% text="Elegir"
when button-clicked = True: Select
%CLOSEBUTTON%
"#;
    let config = Config::parse(text, &rich_actions()).unwrap();
    assert_eq!(
        config.pages[0].buttons[0].action,
        Some(delayed(0.5, custom("convert", None)))
    );
    assert_eq!(
        config.pages[1].buttons[0].action,
        Some(custom("select", None))
    );
    // Las acciones registradas sin argumento rechazan texto extra.
    let error = Config::parse(
        "titlebar=Rich\n[PAGE 1]\n%BUTTON% text=\"A\"\nwhen button-clicked = True: convert x\n",
        &rich_actions(),
    )
    .unwrap_err();
    assert!(error.message().contains("no admite argumentos"), "{error}");
    // Y las registradas con argumento lo exigen.
    let error = Config::parse(
        "titlebar=Demo\n[PAGE 1]\n%BUTTON% text=\"A\"\nwhen button-clicked = True: open\n",
        &installer_actions(),
    )
    .unwrap_err();
    assert!(error.message().contains("falta el argumento"), "{error}");
}

#[test]
fn registry_reports_specs_and_normalizes_names() {
    let mut actions = Actions::new();
    assert!(actions.is_empty());
    actions.add("Copy", ArgumentMode::NoArgument);
    actions.add("OPEN", ArgumentMode::Required);
    // Registrar de nuevo actualiza el modo en vez de duplicar.
    actions.add("copy", ArgumentMode::Required);
    assert_eq!(actions.specs().len(), 2);
    assert_eq!(
        actions.find("  CoPy ").unwrap().argument,
        ArgumentMode::Required
    );
    assert_eq!(actions.find("open").unwrap().argument, ArgumentMode::Required);
    assert!(actions.contains("OPEN"));
    assert!(!actions.contains("export"));
    assert!(!actions.is_empty());
}

#[test]
fn error_display_includes_line_when_present() {
    let error = Config::parse("titlebar=Demo\n[PAGE 1]\ncolor=red\n", &Actions::new()).unwrap_err();
    assert_eq!(error.line(), Some(3));
    assert!(error.message().contains("propiedad de página desconocida"));
    assert_eq!(error.to_string(), "Línea 3: propiedad de página desconocida");

    let error = Config::parse("[PAGE 1]\n", &Actions::new()).unwrap_err();
    assert!(error.message().contains("titlebar"));
    assert_eq!(error.to_string(), error.message());
}
