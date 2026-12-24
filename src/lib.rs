//! # Ohya-Int
//!
//! Intérprete base de **Ohya**, el lenguaje declarativo con el que se
//! describen interfaces y acciones sencillas en archivos `.ini`
//! (`installer-config.ini`, `uninstaller-config.ini`, `ui.ini`).
//!
//! Esta crate es la base común de código: **no tiene interfaz gráfica**, no
//! crea ventanas ni ejecuta operaciones del sistema. Aporta:
//!
//! - El **parser y la validación** de configuraciones Ohya
//!   ([`Config::parse`]), con errores que indican la línea.
//! - El **modelo de datos** ([`Config`], [`Page`], [`Action`], [`Operation`]...).
//! - El **registro de acciones personalizadas** ([`Actions`]) para que cada
//!   programa añada las suyas (`copy`, `export`, `open`, `admin-run`...).
//! - El **intérprete** ([`Interpreter`]): máquina de estados dirigida por
//!   eventos que decide qué página mostrar, cuándo lanzar una operación o una
//!   acción y cuándo terminar.
//! - Utilidades de apoyo: [`expand_text`] para marcadores de texto y
//!   [`paths`] para variables de entorno y rutas seguras.
//!
//! # Ejemplo
//!
//! ```
//! use std::time::Instant;
//! use ohya_int::{Actions, Config, CustomAction, Effect, Event, Interpreter};
//!
//! // Rich registra sus acciones propias.
//! let actions = Actions::new()
//!     .register("export")
//!     .register("copy");
//!
//! let config = Config::parse(
//!     r#"
//! titlebar=Demo
//!
//! [PAGE 1]
//! %BUTTON% text="Exportar" align=right
//! when button-clicked = True: export
//! %BUTTON% text="Copiar" align=right
//! when button-clicked = True: copy
//! %BUTTON% text="Salir" align=left
//! when button-clicked = True: exit
//! "#,
//!     &actions,
//! )
//! .unwrap();
//!
//! let now = Instant::now();
//! let mut interp = Interpreter::new(&config);
//! assert_eq!(interp.start(now), vec![Effect::ShowPage(0)]);
//!
//! // Botón 0: exportar (acción personalizada que ejecuta el anfitrión).
//! let effects = interp.handle(Event::ButtonClicked(0), now);
//! assert_eq!(
//!     effects,
//!     vec![Effect::RunAction(CustomAction::new("export", None))]
//! );
//!
//! // Botón 2: salir.
//! let effects = interp.handle(Event::ButtonClicked(2), now);
//! assert_eq!(effects, vec![Effect::Exit]);
//! assert!(interp.is_finished());
//! ```
//!
//! Los retardos (`time.sleep(N)`) se gestionan con
//! [`Interpreter::next_deadline`] y [`Interpreter::tick`]. La referencia
//! completa del lenguaje está en `docs/lenguaje.md`.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod action;
mod ast;
mod interpreter;
mod parser;
pub mod paths;
mod text;

pub use action::{Action, ActionSpec, Actions, ArgumentMode, CustomAction};
pub use ast::{Button, ButtonAlign, Checkbox, Config, GlobalRule, Operation, Page, Properties};
pub use interpreter::{Effect, Event, Interpreter};
pub use parser::ParseError;
pub use text::{expand_markers, expand_text};
pub use paths::{
    destination_for, expand_vars_with, resolve_absolute_path, resolve_path, sanitize_entry_path,
};
