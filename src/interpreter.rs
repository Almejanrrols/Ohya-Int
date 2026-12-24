//! Intérprete de Ohya independiente de la interfaz gráfica.
//!
//! El programa anfitrión construye un [`Interpreter`] sobre una [`Config`],
//! llama a [`Interpreter::start`] y reparte los [`Effect`] resultantes: pintar
//! la página, ejecutar una operación o una acción personalizada, o cerrar.
//! Después entrega los [`Event`] de la interfaz (clic en un botón, cambio de
//! casilla, fin de la barra de progreso...) y atiende los temporizadores con
//! [`Interpreter::tick`].
//!
//! El intérprete no dibuja nada, no ejecuta operaciones ni acciones
//! personalizadas y no abre ventanas: solo decide qué toca hacer y cuándo.

use std::time::Instant;

use crate::action::{Action, CustomAction};
use crate::ast::{Config, Operation, Page};

/// Eventos que la interfaz entrega al intérprete.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Se pulsó el botón propio `index` de [`Page::buttons`].
    ButtonClicked(usize),
    /// Se pulsó el botón `%NEXTBUTTON%`.
    NextClicked,
    /// Se pulsó el botón `%BACKBUTTON%`.
    BackClicked,
    /// Se pulsó el botón `%CLOSEBUTTON%` (o se pidió cerrar la página).
    ///
    /// Ejecuta las acciones de las casillas marcadas y después
    /// [`Page::on_close_click`].
    CloseClicked,
    /// La barra de progreso terminó (`progressbar-finish`).
    ProgressFinished,
    /// Se cargaron archivos nuevos (`DAS-have-files`): el intérprete salta a
    /// la página de `%DROPANDSELECT%` y ejecuta su regla.
    FilesLoaded,
    /// El usuario marcó o desmarcó la casilla `index` de [`Page::checkboxes`].
    SetCheckbox {
        /// Índice de la casilla en la página actual.
        index: usize,
        /// Nuevo estado.
        checked: bool,
    },
}

/// Efectos que el intérprete devuelve al programa anfitrión.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Hay que mostrar la página con ese índice en [`Config::pages`].
    ShowPage(usize),
    /// Hay que ejecutar la operación de la página (extraer el paquete o
    /// borrar una carpeta). El anfitrión avisará con [`Event::ProgressFinished`]
    /// cuando termine.
    RunOperation(Operation),
    /// Hay que ejecutar una acción personalizada.
    RunAction(CustomAction),
    /// El programa debe terminar.
    Exit,
}

#[derive(Clone, Debug)]
struct Pending<T> {
    due: Instant,
    value: T,
}

/// Intérprete de una configuración Ohya.
///
/// Es una máquina de estados síncrona y determinista: el tiempo se pasa como
/// [`Instant`] en cada llamada, de modo que el anfitrión controla el reloj y
/// las pruebas no necesitan esperas reales.
pub struct Interpreter<'a> {
    config: &'a Config,
    current: usize,
    started: bool,
    finished: bool,
    checked: Vec<bool>,
    pending_action: Option<Pending<Action>>,
    pending_operation: Option<Pending<Operation>>,
}

impl<'a> Interpreter<'a> {
    /// Crea un intérprete detenido sobre `config`.
    ///
    /// La página actual es la primera; todavía no se ha mostrado ninguna hasta
    /// llamar a [`Interpreter::start`]. `config` debe tener al menos una
    /// página (lo garantiza [`Config::parse`]).
    pub fn new(config: &'a Config) -> Self {
        Self {
            config,
            current: 0,
            started: false,
            finished: false,
            checked: Vec::new(),
            pending_action: None,
            pending_operation: None,
        }
    }

    /// Arranca el intérprete en la primera página.
    ///
    /// Devuelve `ShowPage(0)` y, si la primera página tiene una operación sin
    /// retardo inicial, `RunOperation`. Si se llama más de una vez, las
    /// llamadas posteriores no hacen nada.
    pub fn start(&mut self, now: Instant) -> Vec<Effect> {
        let mut effects = Vec::new();
        if self.started {
            return effects;
        }
        self.started = true;
        if self.config.pages.is_empty() {
            self.finished = true;
            return effects;
        }
        self.enter_page(0, now, &mut effects);
        effects
    }

    /// Página actual (índice dentro de [`Config::pages`]).
    pub fn current_page_index(&self) -> usize {
        self.current
    }

    /// Página actual.
    ///
    /// # Panics
    ///
    /// Entra en pánico si la configuración no tiene páginas; [`Config::parse`]
    /// nunca devuelve una configuración así.
    pub fn current_page(&self) -> &'a Page {
        &self.config.pages[self.current]
    }

    /// Número de la página actual (`[PAGE N]`).
    pub fn current_page_number(&self) -> u32 {
        self.current_page().number
    }

    /// Indica si se llamó a [`Interpreter::start`].
    pub fn is_started(&self) -> bool {
        self.started
    }

    /// Indica si el programa debe terminar (se ejecutó `exit`).
    pub fn is_finished(&self) -> bool {
        self.finished
    }

    /// Estado actual de la casilla `index` de la página actual, si existe.
    ///
    /// Se reinicia al estado declarado en la configuración cada vez que se
    /// entra en una página.
    pub fn checked(&self, index: usize) -> Option<bool> {
        self.checked.get(index).copied()
    }

    /// Fecha en la que vence el próximo temporizador pendiente, si hay alguno.
    ///
    /// El anfitrión puede usarla para programar su propio temporizador y
    /// llamar a [`Interpreter::tick`] en ese momento.
    pub fn next_deadline(&self) -> Option<Instant> {
        if self.finished {
            return None;
        }
        match (&self.pending_operation, &self.pending_action) {
            (Some(operation), Some(action)) => Some(operation.due.min(action.due)),
            (Some(operation), None) => Some(operation.due),
            (None, Some(action)) => Some(action.due),
            (None, None) => None,
        }
    }

    /// Indica si hay algún temporizador pendiente (operación retardada o
    /// acción con `time.sleep`).
    pub fn has_pending_timers(&self) -> bool {
        self.pending_action.is_some() || self.pending_operation.is_some()
    }

    /// Navega a la página `number` como si se hubiera ejecutado
    /// `go to [PAGE number]`.
    ///
    /// Útil para acciones personalizadas que cambian de página (como
    /// `convert` en Rich). No hace nada si el intérprete no ha arrancado, ya
    /// terminó o la página no existe.
    pub fn go_to_page(&mut self, number: u32, now: Instant) -> Vec<Effect> {
        let mut effects = Vec::new();
        if !self.started || self.finished {
            return effects;
        }
        if let Some(index) = self.config.page_index(number) {
            self.enter_page(index, now, &mut effects);
        }
        effects
    }

    /// Navega a la página siguiente a la actual, si existe.
    ///
    /// Útil para acciones personalizadas como `convert` en Rich, que avanza a
    /// la página siguiente.
    pub fn go_to_next_page(&mut self, now: Instant) -> Vec<Effect> {
        let mut effects = Vec::new();
        if !self.started || self.finished {
            return effects;
        }
        let next = self.current + 1;
        if next < self.config.pages.len() {
            self.enter_page(next, now, &mut effects);
        }
        effects
    }

    /// Entrega un evento de la interfaz al intérprete.
    ///
    /// Devuelve los efectos que el anfitrión debe aplicar en orden. Se ignora
    /// si el intérprete no ha arrancado o ya terminó.
    pub fn handle(&mut self, event: Event, now: Instant) -> Vec<Effect> {
        let mut effects = Vec::new();
        if !self.started || self.finished {
            return effects;
        }
        let config = self.config;

        match event {
            Event::SetCheckbox { index, checked } => {
                if let Some(slot) = self.checked.get_mut(index) {
                    *slot = checked;
                }
            }
            Event::ButtonClicked(index) => {
                let action = config.pages[self.current]
                    .buttons
                    .get(index)
                    .and_then(|button| button.action.clone());
                if let Some(action) = action {
                    self.execute(action, now, &mut effects);
                }
            }
            Event::NextClicked => {
                let action = config.pages[self.current].on_next_click.clone();
                if let Some(action) = action {
                    self.execute(action, now, &mut effects);
                }
            }
            Event::BackClicked => {
                let action = config.pages[self.current].on_back_click.clone();
                if let Some(action) = action {
                    self.execute(action, now, &mut effects);
                }
            }
            Event::ProgressFinished => {
                let action = config.pages[self.current].on_progress_finish.clone();
                if let Some(action) = action {
                    self.execute(action, now, &mut effects);
                }
            }
            Event::CloseClicked => self.close_clicked(now, &mut effects),
            Event::FilesLoaded => self.files_loaded(now, &mut effects),
        }
        effects
    }

    /// Procesa los temporizadores vencidos en `now`.
    ///
    /// Si la operación inicial y una acción retardada vencen a la vez, se
    /// ejecuta primero la operación. Nunca ejecuta temporizadores cuya fecha
    /// sea posterior a `now`; si no hay ninguno vencido devuelve un vector
    /// vacío.
    pub fn tick(&mut self, now: Instant) -> Vec<Effect> {
        let mut effects = Vec::new();
        if !self.started || self.finished {
            return effects;
        }
        loop {
            let operation_due = self
                .pending_operation
                .as_ref()
                .map(|pending| pending.due)
                .filter(|due| *due <= now);
            let action_due = self
                .pending_action
                .as_ref()
                .map(|pending| pending.due)
                .filter(|due| *due <= now);

            match (operation_due, action_due) {
                (Some(operation), Some(action)) if action < operation => {
                    let pending = self.pending_action.take().expect("temporizador vencido");
                    self.execute(pending.value, now, &mut effects);
                }
                (Some(_), _) => {
                    let pending = self
                        .pending_operation
                        .take()
                        .expect("temporizador vencido");
                    effects.push(Effect::RunOperation(pending.value));
                }
                (None, Some(_)) => {
                    let pending = self.pending_action.take().expect("temporizador vencido");
                    self.execute(pending.value, now, &mut effects);
                }
                (None, None) => break,
            }
            if self.finished {
                break;
            }
        }
        effects
    }

    // ------------------------------------------------------------------
    // Interior
    // ------------------------------------------------------------------

    fn enter_page(&mut self, index: usize, now: Instant, effects: &mut Vec<Effect>) {
        let config = self.config;
        let page = &config.pages[index];
        self.current = index;
        self.pending_action = None;
        self.pending_operation = None;
        self.checked = page.checkboxes.iter().map(|checkbox| checkbox.checked).collect();
        effects.push(Effect::ShowPage(index));

        if let Some(operation) = page.operation.clone() {
            match page.initial_delay {
                Some(delay) if !delay.is_zero() => {
                    if let Some(due) = now.checked_add(delay) {
                        self.pending_operation = Some(Pending {
                            due,
                            value: operation,
                        });
                    } else {
                        effects.push(Effect::RunOperation(operation));
                    }
                }
                _ => effects.push(Effect::RunOperation(operation)),
            }
        }
    }

    fn execute(&mut self, action: Action, now: Instant, effects: &mut Vec<Effect>) {
        match action {
            Action::Exit => {
                self.finished = true;
                self.pending_action = None;
                self.pending_operation = None;
                effects.push(Effect::Exit);
            }
            Action::GoTo(number) => {
                if let Some(index) = self.config.page_index(number) {
                    self.enter_page(index, now, effects);
                }
            }
            Action::Delayed { delay, action } => match now.checked_add(delay) {
                Some(due) => {
                    self.pending_action = Some(Pending {
                        due,
                        value: *action,
                    });
                }
                None => self.execute(*action, now, effects),
            },
            Action::Custom(custom) => effects.push(Effect::RunAction(custom)),
        }
    }

    fn close_clicked(&mut self, now: Instant, effects: &mut Vec<Effect>) {
        let config = self.config;
        let page = &config.pages[self.current];
        let checkbox_actions: Vec<Action> = page
            .checkboxes
            .iter()
            .enumerate()
            .filter_map(|(index, checkbox)| {
                let checked = self.checked.get(index).copied().unwrap_or(checkbox.checked);
                if checked {
                    checkbox.action.clone()
                } else {
                    None
                }
            })
            .collect();
        let close_action = page.on_close_click.clone();

        for action in checkbox_actions {
            if self.finished {
                break;
            }
            self.execute(action, now, effects);
        }
        if let Some(action) = close_action {
            if !self.finished {
                self.execute(action, now, effects);
            }
        }
    }

    fn files_loaded(&mut self, now: Instant, effects: &mut Vec<Effect>) {
        let config = self.config;
        let target = config
            .drop_page_index()
            .or_else(|| config.pages.iter().position(|page| page.preview_zone))
            .unwrap_or(0);
        self.enter_page(target, now, effects);
        let action = config.pages[target].on_files_loaded.clone();
        if let Some(action) = action {
            if !self.finished {
                self.execute(action, now, effects);
            }
        }
    }
}
