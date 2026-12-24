//! Modelo de datos (AST) de una configuración Ohya.
//!
//! Una configuración consta de una sección global (título de ventana,
//! propiedades y reglas `if`) y una lista ordenada de páginas. Cada página
//! tiene textos, widgets, una operación opcional y las acciones asignadas a
//! sus eventos. El parser que construye este modelo vive en
//! [`crate::parser`].

use std::collections::BTreeMap;
use std::time::Duration;

use crate::action::Action;

/// Propiedades `clave=valor`. Las claves se guardan en minúsculas.
pub type Properties = BTreeMap<String, String>;

/// Configuración Ohya completa.
///
/// Se obtiene con [`Config::parse`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// `titlebar=...`: título de la ventana.
    pub titlebar: String,
    /// Resto de propiedades globales `clave=valor` (por ejemplo
    /// `install-location` o `admin-permissions-required`). Las claves están en
    /// minúsculas y los valores sin comillas exteriores.
    pub properties: Properties,
    /// Reglas `if ...` globales, en orden de declaración.
    pub global_rules: Vec<GlobalRule>,
    /// Páginas en el orden en que aparecen en el archivo. Nunca está vacía
    /// después de un parseo correcto.
    pub pages: Vec<Page>,
}

/// Regla global `if ...`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GlobalRule {
    /// `if <ruta> exists: goto <archivo.ini>`: cambia a otra configuración
    /// cuando la ruta existe. La ruta puede contener variables `%VAR%`.
    IfExists {
        /// Ruta a comprobar (sin expandir variables).
        path: String,
        /// Nombre de la configuración de destino.
        config: String,
    },
    /// `if <estado> = <True|False>: <acción>`: ejecuta la acción cuando el
    /// estado booleano que evalúe el programa anfitrión coincide con `value`.
    ///
    /// Por ejemplo `if admin-permissions-granted=False: exit`.
    IfState {
        /// Nombre del estado, en minúsculas.
        state: String,
        /// Valor que dispara la regla.
        value: bool,
        /// Acción que se ejecuta.
        action: Action,
    },
}

/// Una página `[PAGE N]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    /// Número de página declarado (`[PAGE N]`).
    pub number: u32,
    /// `title="..."`: encabezado de la página.
    pub title: Option<String>,
    /// `text=...`: subtítulo cuando no hay archivos cargados (o siempre, si no
    /// existe `text-with-files`).
    pub text: Option<String>,
    /// `text-with-files=...`: subtítulo alternativo cuando ya hay archivos
    /// cargados (Rich).
    pub text_with_files: Option<String>,
    /// `window-title=...`: título de la ventana para esta página. Si falta se
    /// usa el `titlebar` global.
    pub window_title: Option<String>,
    /// `drop-text=...` / `drop-hint=...`: primera línea del panel de vista
    /// previa vacío.
    pub drop_text: Option<String>,
    /// `select-text=...` / `select-hint=...`: segunda línea del panel vacío.
    pub select_text: Option<String>,
    /// `%PREVIEWZONE%`: la página tiene panel central de vista previa.
    pub preview_zone: bool,
    /// `%PREVIEWZONE% from [PAGE N]`: página de la que reutiliza la vista
    /// previa (y por tanto las pistas del panel vacío).
    pub preview_from: Option<u32>,
    /// `%PREVIEWZONE% %DROPANDSELECT%`: el panel acepta archivos soltados y
    /// clics para abrir el selector. También marca la página a la que se
    /// vuelve tras cargar archivos.
    pub drop_and_select: bool,
    /// `%PROGRESSBAR%` (o `install-payload %PROGRESSBAR%`): la página muestra
    /// una barra de progreso.
    pub progressbar: bool,
    /// `%NEXTBUTTON%`: botón estándar «Siguiente».
    pub next_button: bool,
    /// `%BACKBUTTON%`: botón estándar «Atrás».
    pub back_button: bool,
    /// `%CLOSEBUTTON%`: botón estándar «Cerrar».
    pub close_button: bool,
    /// Casillas `%CHECKBOX% "Etiqueta"` con su línea de acción, en orden.
    pub checkboxes: Vec<Checkbox>,
    /// Botones propios `%BUTTON%`, en orden de declaración.
    pub buttons: Vec<Button>,
    /// Operación que la página ejecuta al mostrarse (`install-payload` o
    /// `delete=<ruta>`), si alguna.
    pub operation: Option<Operation>,
    /// `time.sleep(N)` suelto en la página: espera antes de iniciar la
    /// operación. Un valor de cero se guarda como `None`.
    pub initial_delay: Option<Duration>,
    /// `when progressbar-finish = True: <acción>`.
    pub on_progress_finish: Option<Action>,
    /// Acción de `%NEXTBUTTON%` (`when button-clicked = True` pendiente tras
    /// el widget o `when nextbutton-clicked = True`).
    pub on_next_click: Option<Action>,
    /// Acción de `%BACKBUTTON%` (`when button-clicked = True` pendiente tras
    /// el widget o `when backbutton-clicked = True`).
    pub on_back_click: Option<Action>,
    /// Acción de `%CLOSEBUTTON%` (`when button-clicked = True` pendiente tras
    /// el widget, `when closebutton-clicked = True` o `exit` por defecto).
    pub on_close_click: Option<Action>,
    /// `when DAS-have-files = True: <acción>`: se ejecuta al cargar archivos
    /// nuevos mediante `%PREVIEWZONE% %DROPANDSELECT%`.
    pub on_files_loaded: Option<Action>,
}

impl Page {
    /// Crea una página vacía con el número indicado.
    pub fn new(number: u32) -> Self {
        Self {
            number,
            title: None,
            text: None,
            text_with_files: None,
            window_title: None,
            drop_text: None,
            select_text: None,
            preview_zone: false,
            preview_from: None,
            drop_and_select: false,
            progressbar: false,
            next_button: false,
            back_button: false,
            close_button: false,
            checkboxes: Vec::new(),
            buttons: Vec::new(),
            operation: None,
            initial_delay: None,
            on_progress_finish: None,
            on_next_click: None,
            on_back_click: None,
            on_close_click: None,
            on_files_loaded: None,
        }
    }
}

/// Alineación de un botón propio en la barra inferior.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonAlign {
    /// `align=left`: se coloca a la izquierda, en orden de declaración.
    Left,
    /// `align=right` (por defecto): se coloca a la derecha.
    #[default]
    Right,
}

/// Botón propio declarado con `%BUTTON%`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Button {
    /// Texto del botón.
    pub label: String,
    /// Alineación en la barra inferior.
    pub align: ButtonAlign,
    /// Acción asignada con `when button-clicked = True: ...`.
    pub action: Option<Action>,
}

/// Casilla declarada con `%CHECKBOX% "Etiqueta"`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checkbox {
    /// Texto de la casilla.
    pub label: String,
    /// Estado inicial (`"Etiqueta"=True ...`).
    pub checked: bool,
    /// Acción de la casilla: siempre una [`Action::Custom`] registrada.
    pub action: Option<Action>,
}

/// Operación que una página ejecuta al mostrarse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operation {
    /// `install-payload [%PROGRESSBAR%]`: extrae el paquete incrustado en la
    /// carpeta de instalación.
    InstallPayload,
    /// `delete=<ruta>`: borra la carpeta indicada (con variables `%VAR%`).
    Delete(String),
}

impl Config {
    /// Índice de la página con ese número dentro de [`Config::pages`].
    pub fn page_index(&self, number: u32) -> Option<usize> {
        self.pages.iter().position(|page| page.number == number)
    }

    /// Referencia a la página con ese número.
    pub fn page(&self, number: u32) -> Option<&Page> {
        self.page_index(number).map(|index| &self.pages[index])
    }

    /// Primera página con `%PREVIEWZONE% %DROPANDSELECT%`: destino al que se
    /// vuelve cuando se cargan archivos.
    pub fn drop_page_index(&self) -> Option<usize> {
        self.pages.iter().position(|page| page.drop_and_select)
    }

    /// Valor de una propiedad global `clave=valor` (sin distinguir
    /// mayúsculas). El `titlebar` no está en el mapa: usa [`Config::titlebar`].
    pub fn property(&self, key: &str) -> Option<&str> {
        self.properties
            .get(&key.trim().to_ascii_lowercase())
            .map(String::as_str)
    }

    /// Interpreta una propiedad global como booleano (`True`/`False`, sin
    /// distinguir mayúsculas). Devuelve `None` si no existe o no es booleana.
    ///
    /// ```
    /// use ohya_int::{Actions, Config};
    ///
    /// let config = Config::parse(
    ///     "titlebar=Demo\nadmin-permissions-required=True\n[PAGE 1]\n",
    ///     &Actions::new(),
    /// )
    /// .unwrap();
    /// assert_eq!(config.bool_property("admin-permissions-required"), Some(true));
    /// ```
    pub fn bool_property(&self, key: &str) -> Option<bool> {
        self.property(key).and_then(parse_bool_value)
    }
}

/// Interpreta `True` o `False` sin distinguir mayúsculas.
pub(crate) fn parse_bool_value(value: &str) -> Option<bool> {
    if value.eq_ignore_ascii_case("true") {
        Some(true)
    } else if value.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}
