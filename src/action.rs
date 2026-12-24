//! Acciones de Ohya y registro de acciones personalizadas.
//!
//! El núcleo de Ohya entiende tres acciones:
//!
//! - `exit`: termina el programa.
//! - `go to [PAGE N]`: navega a la página `N`.
//! - `time.sleep(N) <acción>`: retrasa `N` segundos cualquier acción.
//!
//! Cada programa puede añadir sus propias acciones (por ejemplo `copy` o
//! `export` en Rich, o `open` y `admin-run` en el instalador) registrándolas
//! en un [`Actions`]. El parser solo acepta acciones registradas y el
//! intérprete las devuelve al programa como [`Action::Custom`] para que las
//! ejecute él mismo.

use std::time::Duration;

/// Acción definida por el programa anfitrión.
///
/// Por ejemplo `copy` (sin argumento) o `open %USER%\Documentos\` (con
/// argumento). `name` es siempre el nombre canónico en minúsculas con el que
/// se registró en [`Actions`]; `argument` es el texto que sigue al nombre, ya
/// sin comillas exteriores, o `None` si la acción no admite argumentos.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomAction {
    /// Nombre canónico de la acción (en minúsculas).
    pub name: String,
    /// Argumento de la acción, si lo lleva.
    pub argument: Option<String>,
}

impl CustomAction {
    /// Crea una acción personalizada.
    pub fn new(name: impl Into<String>, argument: Option<String>) -> Self {
        Self {
            name: name.into(),
            argument,
        }
    }
}

/// Acción que puede ejecutar el intérprete o devolver al programa anfitrión.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// `exit`: termina el programa.
    Exit,
    /// `go to [PAGE N]`: navega a la página número `N`.
    GoTo(u32),
    /// `time.sleep(N) <acción>`: ejecuta `action` tras `delay` segundos.
    Delayed {
        /// Segundos de espera (siempre mayor que cero; un retardo de cero se
        /// simplifica a la acción interna durante el parseo).
        delay: Duration,
        /// Acción que se ejecuta al vencer el plazo.
        action: Box<Action>,
    },
    /// Acción registrada por el programa anfitrión.
    Custom(CustomAction),
}

impl Action {
    /// Página a la que navega la acción, si navega a alguna.
    ///
    /// Atraviesa los envoltorios [`Action::Delayed`].
    pub fn target_page(&self) -> Option<u32> {
        match self {
            Action::GoTo(number) => Some(*number),
            Action::Delayed { action, .. } => action.target_page(),
            Action::Exit | Action::Custom(_) => None,
        }
    }

    /// Acción personalizada que contiene, si es de ese tipo.
    pub fn custom(&self) -> Option<&CustomAction> {
        match self {
            Action::Custom(custom) => Some(custom),
            _ => None,
        }
    }
}

/// Si una acción personalizada admite o exige argumento.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArgumentMode {
    /// La acción va sola: `export`.
    NoArgument,
    /// La acción necesita un argumento: `open <ruta>`.
    Required,
}

/// Descripción de una acción personalizada registrada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionSpec {
    /// Nombre canónico en minúsculas.
    pub name: String,
    /// Si admite o exige argumento.
    pub argument: ArgumentMode,
}

/// Registro de las acciones personalizadas que entiende un programa.
///
/// El registro se pasa a [`crate::Config::parse`] y decide qué acciones
/// pueden aparecer en las reglas `when`, en el consecuente de un `if` global
/// y en las líneas de acción de `%CHECKBOX%`.
///
/// ```
/// use ohya_int::Actions;
///
/// // Rich: acciones sin argumento.
/// let rich = Actions::new()
///     .register("convert")
///     .register("export")
///     .register("copy")
///     .register("select");
///
/// // Instalador: acciones con argumento (la ruta).
/// let installer = Actions::new()
///     .register_with_argument("admin-run")
///     .register_with_argument("open");
///
/// assert!(rich.contains("EXPORT"));
/// assert_eq!(installer.find("open").unwrap().argument, ohya_int::ArgumentMode::Required);
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Actions {
    specs: Vec<ActionSpec>,
}

impl Actions {
    /// Crea un registro vacío (solo estarán disponibles las acciones del núcleo).
    pub fn new() -> Self {
        Self::default()
    }

    /// Registra una acción que no admite argumentos, como `export` o `copy`.
    ///
    /// Si el nombre ya estaba registrado se actualiza su modo de argumento.
    ///
    /// # Panics
    ///
    /// Entra en pánico si el nombre está vacío o contiene espacios, porque el
    /// parser separa el nombre del argumento por el primer espacio.
    pub fn register(mut self, name: &str) -> Self {
        self.add(name, ArgumentMode::NoArgument);
        self
    }

    /// Registra una acción que exige un argumento, como `open <ruta>`.
    ///
    /// Si el nombre ya estaba registrado se actualiza su modo de argumento.
    ///
    /// # Panics
    ///
    /// Entra en pánico si el nombre está vacío o contiene espacios.
    pub fn register_with_argument(mut self, name: &str) -> Self {
        self.add(name, ArgumentMode::Required);
        self
    }

    /// Añade una acción mutablemente, sin consumir el registro.
    ///
    /// # Panics
    ///
    /// Entra en pánico si el nombre está vacío o contiene espacios.
    pub fn add(&mut self, name: &str, argument: ArgumentMode) {
        let normalized = name.trim().to_ascii_lowercase();
        assert!(
            !normalized.is_empty(),
            "el nombre de una acción no puede estar vacío"
        );
        assert!(
            !normalized.chars().any(char::is_whitespace),
            "el nombre de una acción no puede contener espacios: '{name}'"
        );
        if let Some(spec) = self.specs.iter_mut().find(|spec| spec.name == normalized) {
            spec.argument = argument;
        } else {
            self.specs.push(ActionSpec {
                name: normalized,
                argument,
            });
        }
    }

    /// Busca una acción por nombre (sin distinguir mayúsculas).
    pub fn find(&self, name: &str) -> Option<&ActionSpec> {
        let name = name.trim();
        self.specs
            .iter()
            .find(|spec| spec.name.eq_ignore_ascii_case(name))
    }

    /// Indica si la acción está registrada.
    pub fn contains(&self, name: &str) -> bool {
        self.find(name).is_some()
    }

    /// Todas las acciones registradas, en orden de registro.
    pub fn specs(&self) -> &[ActionSpec] {
        &self.specs
    }

    /// Indica si no hay ninguna acción registrada.
    pub fn is_empty(&self) -> bool {
        self.specs.is_empty()
    }
}
