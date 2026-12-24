use std::time::{Duration, Instant};

use ohya_int::{
    Action, Actions, Config, CustomAction, Effect, Event, Interpreter, Operation,
};

// Copias de los archivos reales de los repositorios del instalador y Rich.
const INSTALLER: &str = include_str!("fixtures/installer-config.ini");
const RICH_UI: &str = include_str!("fixtures/rich-ui.ini");

fn installer_actions() -> Actions {
    Actions::new()
        .register_with_argument("admin-run")
        .register_with_argument("open")
}

fn rich_actions() -> Actions {
    Actions::new()
        .register("convert")
        .register("export")
        .register("copy")
        .register("select")
}

fn parse(text: &str) -> Config {
    Config::parse(text, &installer_actions()).expect("configuración de prueba válida")
}

fn custom(name: &str, argument: Option<&str>) -> CustomAction {
    CustomAction::new(name, argument.map(str::to_string))
}

fn secs(seconds: f64) -> Duration {
    Duration::try_from_secs_f64(seconds).unwrap()
}

#[test]
fn starts_stopped_and_shows_the_first_page() {
    let config = parse("titlebar=Demo\n[PAGE 1]\ntitle=\"Hola\"\n");
    let now = Instant::now();
    let mut interp = Interpreter::new(&config);
    assert!(!interp.is_started());
    assert!(!interp.is_finished());
    assert_eq!(interp.current_page_index(), 0);
    assert_eq!(interp.current_page_number(), 1);
    assert_eq!(interp.current_page().title.as_deref(), Some("Hola"));
    assert_eq!(interp.next_deadline(), None);
    assert!(!interp.has_pending_timers());

    // Antes de start, los eventos y el reloj no hacen nada.
    assert!(interp.handle(Event::NextClicked, now).is_empty());
    assert!(interp.tick(now).is_empty());
    assert!(interp.go_to_page(1, now).is_empty());
    assert!(interp.go_to_next_page(now).is_empty());

    assert_eq!(interp.start(now), vec![Effect::ShowPage(0)]);
    assert!(interp.is_started());
    // start es idempotente.
    assert!(interp.start(now + secs(5.0)).is_empty());
    assert_eq!(interp.current_page_index(), 0);
}

#[test]
fn installer_flow_with_initial_delay_progress_and_close() {
    let config = Config::parse(INSTALLER, &installer_actions()).unwrap();
    let t0 = Instant::now();
    let mut interp = Interpreter::new(&config);

    // Página 1: la operación espera 3 s antes de empezar.
    assert_eq!(interp.start(t0), vec![Effect::ShowPage(0)]);
    assert_eq!(interp.current_page_number(), 1);
    assert!(interp.has_pending_timers());
    assert_eq!(interp.next_deadline(), Some(t0 + secs(3.0)));
    assert!(interp.tick(t0 + secs(2.9)).is_empty());
    assert!(interp.has_pending_timers());
    assert_eq!(
        interp.tick(t0 + secs(3.0)),
        vec![Effect::RunOperation(Operation::InstallPayload)]
    );
    assert!(!interp.has_pending_timers());
    assert_eq!(interp.next_deadline(), None);

    // Al terminar la barra, la regla espera otros 3 s antes de navegar.
    assert!(interp.handle(Event::ProgressFinished, t0 + secs(3.0)).is_empty());
    assert_eq!(interp.next_deadline(), Some(t0 + secs(6.0)));
    assert!(interp.tick(t0 + secs(5.9)).is_empty());
    assert_eq!(interp.current_page_number(), 1);
    assert_eq!(
        interp.tick(t0 + secs(6.0)),
        vec![Effect::ShowPage(1)]
    );
    assert_eq!(interp.current_page_number(), 2);
    assert_eq!(interp.current_page().title.as_deref(), Some("Aviso"));

    // Siguiente: página 3 con las casillas marcadas por defecto.
    assert_eq!(
        interp.handle(Event::NextClicked, t0 + secs(6.0)),
        vec![Effect::ShowPage(2)]
    );
    assert_eq!(interp.current_page_number(), 3);
    assert_eq!(interp.checked(0), Some(true));
    assert_eq!(interp.checked(1), Some(true));
    assert_eq!(interp.checked(2), None);

    // Desmarcar la primera casilla; la segunda sigue marcada.
    assert!(interp
        .handle(
            Event::SetCheckbox {
                index: 0,
                checked: false,
            },
            t0 + secs(7.0)
        )
        .is_empty());
    assert_eq!(interp.checked(0), Some(false));
    // Un índice fuera de rango se ignora.
    assert!(interp
        .handle(
            Event::SetCheckbox {
                index: 9,
                checked: true,
            },
            t0 + secs(7.0)
        )
        .is_empty());

    // Cerrar: acción de la casilla marcada y después exit.
    let effects = interp.handle(Event::CloseClicked, t0 + secs(7.0));
    assert_eq!(
        effects,
        vec![
            Effect::RunAction(custom(
                "open",
                Some(r"%USER%\AppData\Local\TinyMouse\")
            )),
            Effect::Exit,
        ]
    );
    assert!(interp.is_finished());
    assert_eq!(interp.next_deadline(), None);
    assert!(interp.handle(Event::NextClicked, t0 + secs(8.0)).is_empty());
    assert!(interp.tick(t0 + secs(100.0)).is_empty());
}

#[test]
fn rich_files_loaded_flow_and_custom_actions() {
    let config = Config::parse(RICH_UI, &rich_actions()).unwrap();
    let t0 = Instant::now();
    let mut interp = Interpreter::new(&config);

    assert_eq!(interp.start(t0), vec![Effect::ShowPage(0)]);
    assert_eq!(interp.current_page_number(), 1);

    // Cargar archivos vuelve a la página de %DROPANDSELECT% y dispara su
    // regla (go to [PAGE 2]).
    assert_eq!(
        interp.handle(Event::FilesLoaded, t0),
        vec![Effect::ShowPage(0), Effect::ShowPage(1)]
    );
    assert_eq!(interp.current_page_number(), 2);

    // Botón «Atrás» de la página 2 -> página 1.
    assert_eq!(
        interp.handle(Event::ButtonClicked(0), t0),
        vec![Effect::ShowPage(0)]
    );
    assert_eq!(interp.current_page_number(), 1);

    // Volver a cargar archivos repite la transición.
    assert_eq!(
        interp.handle(Event::FilesLoaded, t0),
        vec![Effect::ShowPage(0), Effect::ShowPage(1)]
    );
    // Botón «Siguiente» (índice 1) -> página 3.
    assert_eq!(
        interp.handle(Event::ButtonClicked(1), t0),
        vec![Effect::ShowPage(2)]
    );
    assert_eq!(interp.current_page_number(), 3);

    // Exportar y Copiar son acciones personalizadas.
    assert_eq!(
        interp.handle(Event::ButtonClicked(1), t0),
        vec![Effect::RunAction(custom("export", None))]
    );
    assert_eq!(
        interp.handle(Event::ButtonClicked(2), t0),
        vec![Effect::RunAction(custom("copy", None))]
    );
    // Atrás -> página 2.
    assert_eq!(
        interp.handle(Event::ButtonClicked(0), t0),
        vec![Effect::ShowPage(1)]
    );
    // Un botón inexistente no hace nada.
    assert!(interp.handle(Event::ButtonClicked(99), t0).is_empty());
    assert!(!interp.is_finished());
}

#[test]
fn close_clicked_runs_checked_checkboxes_in_order_then_exit() {
    let config = parse(
        r#"
titlebar=Demo
[PAGE 1]
%CHECKBOX% "A"
"A"=True open C:\a
%CHECKBOX% "B"
"B"=False open C:\b
%CHECKBOX% "C"
"C"=True admin-run C:\c
%CLOSEBUTTON%
when closebutton-clicked = True: exit
"#,
    );
    let now = Instant::now();
    let mut interp = Interpreter::new(&config);
    assert_eq!(interp.start(now), vec![Effect::ShowPage(0)]);
    assert_eq!(interp.checked(0), Some(true));
    assert_eq!(interp.checked(1), Some(false));
    assert_eq!(interp.checked(2), Some(true));

    // B sigue desmarcada: solo se ejecutan A y C, en orden de declaración.
    assert_eq!(
        interp.handle(Event::CloseClicked, now),
        vec![
            Effect::RunAction(custom("open", Some(r"C:\a"))),
            Effect::RunAction(custom("admin-run", Some(r"C:\c"))),
            Effect::Exit,
        ]
    );
    assert!(interp.is_finished());
}

#[test]
fn close_clicked_uses_the_current_checkbox_state() {
    let config = parse(
        r#"
titlebar=Demo
[PAGE 1]
%CHECKBOX% "A"
"A"=True open C:\a
%CHECKBOX% "B"
"B"=False open C:\b
%CLOSEBUTTON%
"#,
    );
    let now = Instant::now();
    let mut interp = Interpreter::new(&config);
    interp.start(now);
    // Cerrar por defecto (sin regla) termina el programa; aquí además se
    // desmarca A y se marca B.
    interp.handle(
        Event::SetCheckbox {
            index: 0,
            checked: false,
        },
        now,
    );
    interp.handle(
        Event::SetCheckbox {
            index: 1,
            checked: true,
        },
        now,
    );
    assert_eq!(
        interp.handle(Event::CloseClicked, now),
        vec![
            Effect::RunAction(custom("open", Some(r"C:\b"))),
            Effect::Exit,
        ]
    );
    assert!(interp.is_finished());
}

#[test]
fn close_clicked_can_navigate_instead_of_exiting() {
    let config = parse(
        r#"
titlebar=Demo
[PAGE 1]
%CHECKBOX% "A"
"A"=True open C:\a
%CLOSEBUTTON%
when closebutton-clicked = True: go to [PAGE 2]
[PAGE 2]
title="Fin"
"#,
    );
    let now = Instant::now();
    let mut interp = Interpreter::new(&config);
    interp.start(now);
    assert_eq!(
        interp.handle(Event::CloseClicked, now),
        vec![
            Effect::RunAction(custom("open", Some(r"C:\a"))),
            Effect::ShowPage(1),
        ]
    );
    assert_eq!(interp.current_page_number(), 2);
    assert!(!interp.is_finished());

    // En una página sin %CLOSEBUTTON% ni regla, CloseClicked no hace nada.
    assert!(interp.handle(Event::CloseClicked, now).is_empty());
    assert!(!interp.is_finished());
}

#[test]
fn checkbox_state_resets_when_entering_a_page_again() {
    let config = parse(
        r#"
titlebar=Demo
[PAGE 1]
%CHECKBOX% "A"
"A"=True open C:\a
%BUTTON% text="Ir"
when button-clicked = True: go to [PAGE 2]
[PAGE 2]
%BUTTON% text="Volver"
when button-clicked = True: go to [PAGE 1]
"#,
    );
    let now = Instant::now();
    let mut interp = Interpreter::new(&config);
    interp.start(now);
    interp.handle(
        Event::SetCheckbox {
            index: 0,
            checked: false,
        },
        now,
    );
    assert_eq!(interp.checked(0), Some(false));
    interp.handle(Event::ButtonClicked(0), now);
    assert_eq!(interp.checked(0), None);
    interp.handle(Event::ButtonClicked(0), now);
    assert_eq!(interp.current_page_number(), 1);
    assert_eq!(interp.checked(0), Some(true));
}

#[test]
fn delayed_action_is_cancelled_by_navigation() {
    let config = parse(
        r#"
titlebar=Demo
[PAGE 1]
%BUTTON% text="Salir"
when button-clicked = True: time.sleep(5) exit
%BUTTON% text="Ir"
when button-clicked = True: go to [PAGE 2]
[PAGE 2]
title="Fin"
"#,
    );
    let t0 = Instant::now();
    let mut interp = Interpreter::new(&config);
    interp.start(t0);

    assert!(interp.handle(Event::ButtonClicked(0), t0).is_empty());
    assert_eq!(interp.next_deadline(), Some(t0 + secs(5.0)));

    // Navegar cancela la acción retardada pendiente.
    assert_eq!(
        interp.handle(Event::ButtonClicked(1), t0 + secs(1.0)),
        vec![Effect::ShowPage(1)]
    );
    assert_eq!(interp.next_deadline(), None);
    assert!(interp.tick(t0 + secs(10.0)).is_empty());
    assert!(!interp.is_finished());
}

#[test]
fn a_new_delayed_action_replaces_the_previous_one() {
    let config = parse(
        r#"
titlebar=Demo
[PAGE 1]
%BUTTON% text="Salir"
when button-clicked = True: time.sleep(5) exit
"#,
    );
    let t0 = Instant::now();
    let mut interp = Interpreter::new(&config);
    interp.start(t0);

    interp.handle(Event::ButtonClicked(0), t0);
    assert_eq!(interp.next_deadline(), Some(t0 + secs(5.0)));
    // Segunda pulsación: el plazo se reinicia desde t0 + 2.
    interp.handle(Event::ButtonClicked(0), t0 + secs(2.0));
    assert_eq!(interp.next_deadline(), Some(t0 + secs(7.0)));

    assert!(interp.tick(t0 + secs(5.0)).is_empty());
    assert!(!interp.is_finished());
    assert_eq!(interp.tick(t0 + secs(7.0)), vec![Effect::Exit]);
    assert!(interp.is_finished());
    assert_eq!(interp.next_deadline(), None);
}

#[test]
fn operations_without_delay_run_immediately_on_page_entry() {
    let config = parse(
        r#"
titlebar=Demo
[PAGE 1]
delete=%USER%\Demo\
%PROGRESSBAR%
when progressbar-finish = True: go to [PAGE 2]
[PAGE 2]
install-payload %PROGRESSBAR%
when progressbar-finish = True: exit
"#,
    );
    let t0 = Instant::now();
    let mut interp = Interpreter::new(&config);

    assert_eq!(
        interp.start(t0),
        vec![
            Effect::ShowPage(0),
            Effect::RunOperation(Operation::Delete(r"%USER%\Demo\".to_string())),
        ]
    );
    assert_eq!(interp.next_deadline(), None);

    assert_eq!(
        interp.handle(Event::ProgressFinished, t0),
        vec![
            Effect::ShowPage(1),
            Effect::RunOperation(Operation::InstallPayload),
        ]
    );
    assert_eq!(interp.current_page_number(), 2);
    assert_eq!(
        interp.handle(Event::ProgressFinished, t0),
        vec![Effect::Exit]
    );
    assert!(interp.is_finished());
}

#[test]
fn delayed_operation_waits_before_running() {
    let config = parse(
        r#"
titlebar=Demo
[PAGE 1]
time.sleep(2.5)
install-payload %PROGRESSBAR%
when progressbar-finish = True: exit
"#,
    );
    let t0 = Instant::now();
    let mut interp = Interpreter::new(&config);
    assert_eq!(interp.start(t0), vec![Effect::ShowPage(0)]);
    assert_eq!(interp.next_deadline(), Some(t0 + secs(2.5)));
    assert!(interp.tick(t0 + secs(2.0)).is_empty());
    assert_eq!(
        interp.tick(t0 + secs(2.5)),
        vec![Effect::RunOperation(Operation::InstallPayload)]
    );
    assert_eq!(interp.handle(Event::ProgressFinished, t0 + secs(2.5)), vec![Effect::Exit]);
}

#[test]
fn go_to_helpers_and_same_page_reentry() {
    let config = parse(
        r#"
titlebar=Demo
[PAGE 1]
title="Uno"
install-payload
when progressbar-finish = True: go to [PAGE 2]
[PAGE 2]
title="Dos"
"#,
    );
    let t0 = Instant::now();
    let mut interp = Interpreter::new(&config);
    assert_eq!(
        interp.start(t0),
        vec![Effect::ShowPage(0), Effect::RunOperation(Operation::InstallPayload)]
    );

    // Reentrar en la misma página la reinicia: emite ShowPage y vuelve a
    // lanzar su operación.
    assert_eq!(
        interp.go_to_page(1, t0 + secs(1.0)),
        vec![Effect::ShowPage(0), Effect::RunOperation(Operation::InstallPayload)]
    );
    assert_eq!(interp.current_page_number(), 1);

    assert_eq!(
        interp.go_to_next_page(t0 + secs(1.0)),
        vec![Effect::ShowPage(1)]
    );
    assert_eq!(interp.current_page_number(), 2);
    assert_eq!(interp.current_page().title.as_deref(), Some("Dos"));

    // Última página: no hay página siguiente.
    assert!(interp.go_to_next_page(t0 + secs(2.0)).is_empty());
    // Página inexistente: no hace nada.
    assert!(interp.go_to_page(99, t0 + secs(2.0)).is_empty());
    assert_eq!(interp.current_page_number(), 2);

    // Volver a la página 1 con go_to_page ejecuta su operación.
    assert_eq!(
        interp.go_to_page(1, t0 + secs(3.0)),
        vec![Effect::ShowPage(0), Effect::RunOperation(Operation::InstallPayload)]
    );
    assert_eq!(interp.current_page_number(), 1);
}

#[test]
fn navigation_cancels_a_pending_operation_delay() {
    let config = parse(
        r#"
titlebar=Demo
[PAGE 1]
time.sleep(5)
install-payload
[PAGE 2]
title="Dos"
"#,
    );
    let t0 = Instant::now();
    let mut interp = Interpreter::new(&config);
    interp.start(t0);
    assert_eq!(interp.next_deadline(), Some(t0 + secs(5.0)));
    assert_eq!(
        interp.go_to_page(2, t0 + secs(1.0)),
        vec![Effect::ShowPage(1)]
    );
    assert_eq!(interp.next_deadline(), None);
    assert!(interp.tick(t0 + secs(10.0)).is_empty());
}

#[test]
fn files_loaded_switches_to_drop_or_preview_page_without_rule() {
    let with_drop = parse(
        r#"
titlebar=Demo
[PAGE 1]
title="Inicio"
[PAGE 2]
title="Zona"
%PREVIEWZONE% %DROPANDSELECT%
[PAGE 3]
title="Otra"
"#,
    );
    let t0 = Instant::now();
    let mut interp = Interpreter::new(&with_drop);
    interp.start(t0);
    assert_eq!(
        interp.handle(Event::FilesLoaded, t0),
        vec![Effect::ShowPage(1)]
    );
    assert_eq!(interp.current_page_number(), 2);

    // Sin %DROPANDSELECT% se usa la primera página con %PREVIEWZONE%.
    let with_preview = parse(
        r#"
titlebar=Demo
[PAGE 1]
title="Inicio"
[PAGE 2]
%PREVIEWZONE%
"#,
    );
    let mut interp = Interpreter::new(&with_preview);
    interp.start(t0);
    assert_eq!(
        interp.handle(Event::FilesLoaded, t0),
        vec![Effect::ShowPage(1)]
    );

    // Sin ninguna de las dos se queda en la página 1.
    let plain = parse("titlebar=Demo\n[PAGE 1]\ntitle=\"Inicio\"\n");
    let mut interp = Interpreter::new(&plain);
    interp.start(t0);
    assert_eq!(
        interp.handle(Event::FilesLoaded, t0),
        vec![Effect::ShowPage(0)]
    );
    assert_eq!(interp.current_page_number(), 1);
}

#[test]
fn files_loaded_can_schedule_a_delayed_rule() {
    let config = parse(
        r#"
titlebar=Demo
[PAGE 1]
%PREVIEWZONE% %DROPANDSELECT%
when DAS-have-files = True: time.sleep(1) go to [PAGE 2]
[PAGE 2]
title="Listo"
"#,
    );
    let t0 = Instant::now();
    let mut interp = Interpreter::new(&config);
    interp.start(t0);
    assert_eq!(
        interp.handle(Event::FilesLoaded, t0),
        vec![Effect::ShowPage(0)]
    );
    // La regla es time.sleep(1) go to [PAGE 2]: queda programada.
    assert_eq!(interp.next_deadline(), Some(t0 + secs(1.0)));
    assert_eq!(interp.current_page_number(), 1);
    assert_eq!(
        interp.tick(t0 + secs(1.0)),
        vec![Effect::ShowPage(1)]
    );
    assert_eq!(interp.current_page_number(), 2);
}

#[test]
fn tick_prefers_the_operation_on_a_tie_and_runs_earlier_actions_first() {
    let tie_config = parse(
        r#"
titlebar=Demo
[PAGE 1]
time.sleep(2)
install-payload
%BUTTON% text="Salir"
when button-clicked = True: time.sleep(1) exit
"#,
    );
    let t0 = Instant::now();
    let mut interp = Interpreter::new(&tie_config);
    interp.start(t0);
    // La acción vence en t0 + 2 (se pulsa en t0 + 1 y espera 1 s), igual que
    // la operación: en empate se ejecuta primero la operación.
    assert!(interp.handle(Event::ButtonClicked(0), t0 + secs(1.0)).is_empty());
    assert_eq!(interp.next_deadline(), Some(t0 + secs(2.0)));
    assert_eq!(
        interp.tick(t0 + secs(2.0)),
        vec![Effect::RunOperation(Operation::InstallPayload), Effect::Exit]
    );
    assert!(interp.is_finished());

    // Si la acción vence antes que la operación, se ejecuta ella primero y
    // exit cancela la operación pendiente.
    let earlier_config = parse(
        r#"
titlebar=Demo
[PAGE 1]
time.sleep(2)
install-payload
%BUTTON% text="Salir"
when button-clicked = True: time.sleep(0.5) exit
"#,
    );
    let mut interp = Interpreter::new(&earlier_config);
    interp.start(t0);
    interp.handle(Event::ButtonClicked(0), t0);
    assert_eq!(interp.next_deadline(), Some(t0 + secs(0.5)));
    assert_eq!(interp.tick(t0 + secs(0.5)), vec![Effect::Exit]);
    assert!(interp.is_finished());
    assert!(interp.tick(t0 + secs(3.0)).is_empty());
}

#[test]
fn tick_ignores_future_deadlines_and_does_nothing_without_timers() {
    let config = parse(
        r#"
titlebar=Demo
[PAGE 1]
%BUTTON% text="A"
when button-clicked = True: time.sleep(1) exit
"#,
    );
    let t0 = Instant::now();
    let mut interp = Interpreter::new(&config);
    interp.start(t0);
    assert!(interp.tick(t0).is_empty());
    interp.handle(Event::ButtonClicked(0), t0);
    assert!(interp.tick(t0 + secs(0.999)).is_empty());
    assert!(!interp.is_finished());
    assert_eq!(interp.tick(t0 + secs(1.0)), vec![Effect::Exit]);
}

#[test]
fn an_empty_configuration_finishes_without_effects() {
    let config = Config {
        titlebar: "Vacía".to_string(),
        properties: Default::default(),
        global_rules: Vec::new(),
        pages: Vec::new(),
    };
    let now = Instant::now();
    let mut interp = Interpreter::new(&config);
    assert!(interp.start(now).is_empty());
    assert!(interp.is_finished());
    assert!(interp.handle(Event::NextClicked, now).is_empty());
    assert!(interp.tick(now).is_empty());
    assert!(interp.go_to_page(1, now).is_empty());
    assert_eq!(interp.next_deadline(), None);
}

#[test]
fn custom_actions_expose_target_page_and_custom_accessor() {
    let go = Action::GoTo(3);
    assert_eq!(go.target_page(), Some(3));
    assert_eq!(go.custom(), None);
    let custom_action = Action::Custom(custom("copy", None));
    assert_eq!(custom_action.target_page(), None);
    assert_eq!(custom_action.custom().unwrap().name, "copy");
    let delayed = Action::Delayed {
        delay: secs(1.0),
        action: Box::new(Action::GoTo(4)),
    };
    assert_eq!(delayed.target_page(), Some(4));
}
