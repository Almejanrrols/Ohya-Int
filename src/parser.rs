//! Parser y validación de configuraciones Ohya.
//!
//! [`Config::parse`] recorre el texto línea a línea, reconoce la sección
//! global, las páginas `[PAGE N]`, sus propiedades, widgets y reglas `when`,
//! y comprueba al final que las referencias entre páginas y widgets son
//! coherentes. Las acciones personalizadas se consultan en el [`Actions`] que
//! se pasa al parser.

use std::fmt;
use std::time::Duration;

use crate::action::{Action, Actions, ArgumentMode, CustomAction};
use crate::ast::{
    parse_bool_value, Button, ButtonAlign, Checkbox, Config, GlobalRule, Operation, Page,
};

/// Error de sintaxis o de validación de una configuración Ohya.
///
/// `Display` produce `Línea N: mensaje` cuando el error está asociado a una
/// línea del archivo, o solo el mensaje cuando es una validación global.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    line: Option<usize>,
    message: String,
}

impl ParseError {
    fn at(line: usize, message: impl Into<String>) -> Self {
        Self {
            line: Some(line),
            message: message.into(),
        }
    }

    fn global(message: impl Into<String>) -> Self {
        Self {
            line: None,
            message: message.into(),
        }
    }

    /// Número de línea (base 1) asociado al error, si lo hay.
    pub fn line(&self) -> Option<usize> {
        self.line
    }

    /// Mensaje de error sin el prefijo `Línea N:`.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "Línea {line}: {}", self.message),
            None => f.write_str(&self.message),
        }
    }
}

impl std::error::Error for ParseError {}

impl Config {
    /// Parsea y valida una configuración Ohya.
    ///
    /// `actions` contiene las acciones personalizadas que puede usar el
    /// archivo. Las acciones del núcleo (`exit`, `go to [PAGE N]` y el prefijo
    /// `time.sleep(N)`) están siempre disponibles.
    ///
    /// ```
    /// use ohya_int::{Actions, Config};
    ///
    /// let config = Config::parse(
    ///     "titlebar=Demo\n[PAGE 1]\n%CLOSEBUTTON%\n",
    ///     &Actions::new(),
    /// )
    /// .unwrap();
    /// assert_eq!(config.titlebar, "Demo");
    /// assert_eq!(config.pages.len(), 1);
    /// ```
    pub fn parse(text: &str, actions: &Actions) -> Result<Self, ParseError> {
        Parser::new(actions).parse(text)
    }
}

/// Widget cuyo `when button-clicked` está pendiente de asignación.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClickTarget {
    Custom(usize),
    Next,
    Back,
    Close,
}

struct Parser<'a> {
    actions: &'a Actions,
    config: Config,
    /// Línea de la cabecera de cada página ya cerrada (paralela a `pages`).
    page_lines: Vec<usize>,
    current: Option<Page>,
    current_line: usize,
    pending_checkbox: Option<usize>,
    pending_click: Option<ClickTarget>,
}

impl<'a> Parser<'a> {
    fn new(actions: &'a Actions) -> Self {
        Self {
            actions,
            config: Config {
                titlebar: String::new(),
                properties: Default::default(),
                global_rules: Vec::new(),
                pages: Vec::new(),
            },
            page_lines: Vec::new(),
            current: None,
            current_line: 1,
            pending_checkbox: None,
            pending_click: None,
        }
    }

    fn parse(mut self, text: &str) -> Result<Config, ParseError> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let total_lines = text.lines().count().max(1);

        for (index, raw) in text.lines().enumerate() {
            let line_no = index + 1;
            let line = raw.trim();
            if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                continue;
            }

            if line.starts_with('[') {
                self.start_section(line, line_no)?;
                continue;
            }

            if self.current.is_none() {
                self.parse_global_line(line, line_no)?;
            } else {
                self.parse_page_line(line, line_no)?;
            }
        }

        self.finish_current_page(total_lines)?;
        validate(&self.config, &self.page_lines)?;
        Ok(self.config)
    }

    // ------------------------------------------------------------------
    // Secciones
    // ------------------------------------------------------------------

    fn start_section(&mut self, line: &str, line_no: usize) -> Result<(), ParseError> {
        if !line.ends_with(']') {
            return Err(ParseError::at(line_no, "cabecera de sección sin cerrar"));
        }
        let name = line[1..line.len() - 1].trim();
        let number = parse_page_number(name)
            .ok_or_else(|| ParseError::at(line_no, "solo se admite [PAGE N] como sección"))?;

        self.finish_current_page(line_no)?;
        if self.config.pages.iter().any(|page| page.number == number) {
            return Err(ParseError::at(line_no, format!("[PAGE {number}] está duplicada")));
        }

        self.current = Some(Page::new(number));
        self.current_line = line_no;
        self.pending_checkbox = None;
        self.pending_click = None;
        Ok(())
    }

    fn finish_current_page(&mut self, next_line: usize) -> Result<(), ParseError> {
        let Some(mut page) = self.current.take() else {
            return Ok(());
        };
        finish_page(&mut page, next_line)?;
        self.page_lines.push(self.current_line);
        self.config.pages.push(page);
        Ok(())
    }

    // ------------------------------------------------------------------
    // Sección global
    // ------------------------------------------------------------------

    fn parse_global_line(&mut self, line: &str, line_no: usize) -> Result<(), ParseError> {
        if let Some(rest) = strip_keyword(line, "if") {
            return self.parse_global_if(rest, line_no);
        }

        let Some((key, value)) = line.split_once('=') else {
            return Err(ParseError::at(line_no, "se esperaba clave=valor"));
        };
        let key = key.trim();
        if key.is_empty() {
            return Err(ParseError::at(line_no, "clave vacía"));
        }
        let lower = key.to_ascii_lowercase();
        let parsed = unquote(value).map_err(|message| ParseError::at(line_no, message))?;
        if lower == "titlebar" {
            self.config.titlebar = parsed;
        } else {
            self.config.properties.insert(lower, parsed);
        }
        Ok(())
    }

    fn parse_global_if(&mut self, rest: &str, line_no: usize) -> Result<(), ParseError> {
        let Some((condition, consequence)) = split_if_clause(rest) else {
            return Err(ParseError::at(line_no, "falta ':' en la condición if"));
        };
        let condition = condition.trim();
        let consequence = consequence.trim();

        // `if admin-permissions-granted=False: exit`
        if let Some((name, value)) = condition.split_once('=') {
            let state = name.trim();
            if state.is_empty() {
                return Err(ParseError::at(
                    line_no,
                    "falta el nombre del estado en la condición if",
                ));
            }
            let value = parse_bool_value(value.trim()).ok_or_else(|| {
                ParseError::at(line_no, "se esperaba True o False en la condición if")
            })?;
            let action = parse_control_action(consequence, self.actions)
                .map_err(|message| ParseError::at(line_no, format!("if: {message}")))?;
            self.config.global_rules.push(GlobalRule::IfState {
                state: state.to_ascii_lowercase(),
                value,
                action,
            });
            return Ok(());
        }

        // `if %USER%\AppData\Local\TinyMouse\ exists: goto uninstaller-config.ini`
        let Some(path) = strip_suffix_word(condition, "exists") else {
            return Err(ParseError::at(line_no, "condición if no soportada"));
        };
        let path = path.trim();
        if path.is_empty() {
            return Err(ParseError::at(
                line_no,
                "falta la ruta en la condición if exists",
            ));
        }
        let Some(target) = strip_keyword(consequence, "goto") else {
            return Err(ParseError::at(
                line_no,
                "se esperaba 'goto archivo.ini' en la condición if exists",
            ));
        };
        let target = unquote(target.trim()).map_err(|message| ParseError::at(line_no, message))?;
        if target.is_empty() {
            return Err(ParseError::at(line_no, "falta el archivo en goto"));
        }
        self.config.global_rules.push(GlobalRule::IfExists {
            path: path.to_string(),
            config: target,
        });
        Ok(())
    }

    // ------------------------------------------------------------------
    // Página
    // ------------------------------------------------------------------

    fn parse_page_line(&mut self, line: &str, line_no: usize) -> Result<(), ParseError> {
        if let Some(rest) = strip_token(line, "%BUTTON%") {
            self.ensure_no_pending_custom_button(line_no)?;
            let (label, align) = parse_button(rest.trim())
                .map_err(|message| ParseError::at(line_no, format!("botón: {message}")))?;
            let page = self.current.as_mut().expect("página activa");
            page.buttons.push(Button {
                label,
                align,
                action: None,
            });
            self.pending_click = Some(ClickTarget::Custom(page.buttons.len() - 1));
            return Ok(());
        }

        if starts_with_ignore_ascii_case(line, "%PREVIEWZONE%")
            || starts_with_ignore_ascii_case(line, "%DROPANDSELECT%")
            || strip_word(line, "from").is_some()
        {
            let page = self.current.as_mut().expect("página activa");
            parse_widget_line(page, line, line_no)?;
            return Ok(());
        }

        if line.eq_ignore_ascii_case("%PROGRESSBAR%") {
            self.current.as_mut().expect("página activa").progressbar = true;
            return Ok(());
        }

        if line.eq_ignore_ascii_case("%NEXTBUTTON%") {
            self.ensure_no_pending_custom_button(line_no)?;
            self.current.as_mut().expect("página activa").next_button = true;
            self.pending_click = Some(ClickTarget::Next);
            return Ok(());
        }

        if line.eq_ignore_ascii_case("%BACKBUTTON%") {
            self.ensure_no_pending_custom_button(line_no)?;
            self.current.as_mut().expect("página activa").back_button = true;
            self.pending_click = Some(ClickTarget::Back);
            return Ok(());
        }

        if line.eq_ignore_ascii_case("%CLOSEBUTTON%") {
            self.ensure_no_pending_custom_button(line_no)?;
            self.current.as_mut().expect("página activa").close_button = true;
            self.pending_click = Some(ClickTarget::Close);
            return Ok(());
        }

        if let Some(rest) = strip_token(line, "%CHECKBOX%") {
            if self.pending_checkbox.is_some() {
                return Err(ParseError::at(
                    line_no,
                    "la casilla anterior no tiene su línea de acción",
                ));
            }
            let label = parse_quoted_string(rest.trim())
                .map_err(|message| ParseError::at(line_no, format!("casilla: {message}")))?;
            let page = self.current.as_mut().expect("página activa");
            page.checkboxes.push(Checkbox {
                label,
                checked: false,
                action: None,
            });
            self.pending_checkbox = Some(page.checkboxes.len() - 1);
            return Ok(());
        }

        if let Some((delay, rest)) =
            parse_sleep_prefix(line).map_err(|message| ParseError::at(line_no, message))?
        {
            if !rest.trim().is_empty() {
                return Err(ParseError::at(
                    line_no,
                    "time.sleep en una página debe ir solo; usa una regla when para retrasar una acción",
                ));
            }
            let page = self.current.as_mut().expect("página activa");
            if page.initial_delay.is_some() {
                return Err(ParseError::at(
                    line_no,
                    "time.sleep duplicado en la página",
                ));
            }
            page.initial_delay = if delay.is_zero() { None } else { Some(delay) };
            return Ok(());
        }

        if let Some(rest) = strip_keyword(line, "install-payload") {
            let rest = rest.trim();
            let page = self.current.as_mut().expect("página activa");
            if !rest.is_empty() {
                if rest.eq_ignore_ascii_case("%PROGRESSBAR%") {
                    page.progressbar = true;
                } else {
                    return Err(ParseError::at(
                        line_no,
                        "se esperaba 'install-payload %PROGRESSBAR%'",
                    ));
                }
            }
            set_page_operation(page, Operation::InstallPayload, line_no)?;
            return Ok(());
        }

        if let Some(rest) = strip_when(line) {
            return self.parse_when(rest, line_no);
        }

        if line.starts_with('"') {
            return self.parse_checkbox_action_line(line, line_no);
        }

        if let Some((key, value)) = line.split_once('=') {
            let key = key.trim().to_ascii_lowercase();
            let value = value.trim();
            let page = self.current.as_mut().expect("página activa");
            match key.as_str() {
                "title" => {
                    page.title = Some(parse_quoted_string(value).map_err(|message| {
                        ParseError::at(line_no, format!("title: {message}"))
                    })?);
                }
                "text" => {
                    page.text = Some(parse_text_value(value).map_err(|message| {
                        ParseError::at(line_no, format!("text: {message}"))
                    })?);
                }
                "text-with-files" => {
                    page.text_with_files = Some(parse_text_value(value).map_err(|message| {
                        ParseError::at(line_no, format!("text-with-files: {message}"))
                    })?);
                }
                "window-title" => {
                    page.window_title = Some(parse_text_value(value).map_err(|message| {
                        ParseError::at(line_no, format!("window-title: {message}"))
                    })?);
                }
                "drop-text" | "drop-hint" => {
                    page.drop_text = Some(parse_text_value(value).map_err(|message| {
                        ParseError::at(line_no, format!("drop-text: {message}"))
                    })?);
                }
                "select-text" | "select-hint" => {
                    page.select_text = Some(parse_text_value(value).map_err(|message| {
                        ParseError::at(line_no, format!("select-text: {message}"))
                    })?);
                }
                "delete" => {
                    let target =
                        unquote(value).map_err(|message| ParseError::at(line_no, message))?;
                    if target.is_empty() {
                        return Err(ParseError::at(line_no, "delete está vacío"));
                    }
                    set_page_operation(page, Operation::Delete(target), line_no)?;
                }
                _ => return Err(ParseError::at(line_no, "propiedad de página desconocida")),
            }
            return Ok(());
        }

        Err(ParseError::at(line_no, "línea no reconocida en la página"))
    }

    /// Comprueba que no haya un `%BUTTON%` propio esperando su regla antes de
    /// declarar otro widget de botón.
    fn ensure_no_pending_custom_button(&self, line_no: usize) -> Result<(), ParseError> {
        if let Some(ClickTarget::Custom(index)) = self.pending_click {
            let label = self
                .current
                .as_ref()
                .and_then(|page| page.buttons.get(index))
                .map(|button| button.label.clone())
                .unwrap_or_default();
            return Err(ParseError::at(
                line_no,
                format!("el botón '{label}' no tiene su línea de acción"),
            ));
        }
        Ok(())
    }

    fn parse_checkbox_action_line(&mut self, line: &str, line_no: usize) -> Result<(), ParseError> {
        let (label, rest) = parse_quoted_prefix(line)
            .map_err(|message| ParseError::at(line_no, format!("casilla: {message}")))?;
        let Some(rest) = rest.trim_start().strip_prefix('=') else {
            return Err(ParseError::at(line_no, "falta '=' después de la casilla"));
        };
        let rest = rest.trim_start();
        let Some(gap) = rest.find(char::is_whitespace) else {
            return Err(ParseError::at(line_no, "falta la acción de la casilla"));
        };
        let (checked, action_text) = rest.split_at(gap);
        let checked = parse_bool_value(checked)
            .ok_or_else(|| ParseError::at(line_no, "se esperaba True o False para la casilla"))?;

        let (verb, argument) = split_verb(action_text.trim());
        if verb.is_empty() {
            return Err(ParseError::at(line_no, "falta la acción de la casilla"));
        }
        let spec = self.actions.find(verb).ok_or_else(|| {
            ParseError::at(
                line_no,
                format!("acción de casilla no registrada: '{verb}'"),
            )
        })?;
        let custom = parse_custom_action(spec, argument)
            .map_err(|message| ParseError::at(line_no, message))?;

        let Some(checkbox_index) = self.pending_checkbox.take() else {
            return Err(ParseError::at(
                line_no,
                "línea de casilla sin %CHECKBOX% previo",
            ));
        };
        let page = self.current.as_mut().expect("página activa");
        let checkbox = page
            .checkboxes
            .get_mut(checkbox_index)
            .ok_or_else(|| ParseError::at(line_no, "casilla desconocida"))?;
        if !checkbox.label.eq_ignore_ascii_case(&label) {
            return Err(ParseError::at(
                line_no,
                format!(
                    "la casilla '{}' no coincide con '{}'",
                    label, checkbox.label
                ),
            ));
        }
        if checkbox.action.is_some() {
            return Err(ParseError::at(line_no, "casilla duplicada"));
        }
        checkbox.checked = checked;
        checkbox.action = Some(Action::Custom(custom));
        Ok(())
    }

    fn parse_when(&mut self, rest: &str, line_no: usize) -> Result<(), ParseError> {
        let Some((condition, consequence)) = rest.split_once(':') else {
            return Err(ParseError::at(line_no, "falta ':' en la regla when"));
        };
        let Some((event, value)) = condition.split_once('=') else {
            return Err(ParseError::at(line_no, "falta '=' en la regla when"));
        };
        let enabled = parse_bool_value(value.trim())
            .ok_or_else(|| ParseError::at(line_no, "se esperaba True o False en la regla when"))?;
        let action = parse_control_action(consequence.trim(), self.actions)
            .map_err(|message| ParseError::at(line_no, format!("when: {message}")))?;
        if !enabled {
            return Ok(());
        }

        let event = event.trim().to_ascii_lowercase();
        match event.as_str() {
            "button-clicked" => self.bind_button_clicked(action, line_no),
            "nextbutton-clicked" | "backbutton-clicked" | "closebutton-clicked"
            | "progressbar-finish" => {
                self.ensure_no_pending_custom_button_for_event(line_no)?;
                self.pending_click = None;
                let page = self.current.as_mut().expect("página activa");
                match event.as_str() {
                    "nextbutton-clicked" => page.on_next_click = Some(action),
                    "backbutton-clicked" => page.on_back_click = Some(action),
                    "closebutton-clicked" => page.on_close_click = Some(action),
                    "progressbar-finish" => page.on_progress_finish = Some(action),
                    _ => unreachable!(),
                }
                Ok(())
            }
            "das-have-files" => {
                self.ensure_no_pending_custom_button(line_no)?;
                self.pending_click = None;
                let page = self.current.as_mut().expect("página activa");
                if page.on_files_loaded.is_some() {
                    return Err(ParseError::at(
                        line_no,
                        "regla DAS-have-files duplicada en la página",
                    ));
                }
                page.on_files_loaded = Some(action);
                Ok(())
            }
            _ => Err(ParseError::at(
                line_no,
                "evento when desconocido (se admite button-clicked, nextbutton-clicked, backbutton-clicked, closebutton-clicked, progressbar-finish o DAS-have-files)",
            )),
        }
    }

    /// Como [`Parser::ensure_no_pending_custom_button`], pero para eventos
    /// `when` con nombre (el instalador original indicaba aquí que faltaba la
    /// regla `button-clicked`).
    fn ensure_no_pending_custom_button_for_event(&self, line_no: usize) -> Result<(), ParseError> {
        if let Some(ClickTarget::Custom(index)) = self.pending_click {
            let label = self
                .current
                .as_ref()
                .and_then(|page| page.buttons.get(index))
                .map(|button| button.label.clone())
                .unwrap_or_default();
            return Err(ParseError::at(
                line_no,
                format!(
                    "el botón '{label}' no tiene acción (se esperaba 'when button-clicked = True: ...')"
                ),
            ));
        }
        Ok(())
    }

    fn bind_button_clicked(&mut self, action: Action, line_no: usize) -> Result<(), ParseError> {
        let page = self.current.as_mut().expect("página activa");
        match self.pending_click.take() {
            Some(ClickTarget::Custom(index)) => {
                let Some(button) = page.buttons.get_mut(index) else {
                    return Err(ParseError::at(line_no, "botón desconocido"));
                };
                if button.action.is_some() {
                    return Err(ParseError::at(line_no, "acción duplicada para el botón"));
                }
                button.action = Some(action);
                Ok(())
            }
            Some(ClickTarget::Next) => {
                page.on_next_click = Some(action);
                Ok(())
            }
            Some(ClickTarget::Back) => {
                page.on_back_click = Some(action);
                Ok(())
            }
            Some(ClickTarget::Close) => {
                page.on_close_click = Some(action);
                Ok(())
            }
            None => {
                // Sin widget pendiente se aplica al primer botón estándar
                // presente en la página.
                if page.next_button {
                    page.on_next_click = Some(action);
                    Ok(())
                } else if page.back_button {
                    page.on_back_click = Some(action);
                    Ok(())
                } else if page.close_button {
                    page.on_close_click = Some(action);
                    Ok(())
                } else {
                    Err(ParseError::at(
                        line_no,
                        "button-clicked sin %BUTTON% previo ni botón estándar en la página",
                    ))
                }
            }
        }
    }
}

// ----------------------------------------------------------------------
// Fin de página y validación
// ----------------------------------------------------------------------

fn finish_page(page: &mut Page, line_no: usize) -> Result<(), ParseError> {
    if let Some(checkbox) = page
        .checkboxes
        .iter()
        .rev()
        .find(|checkbox| checkbox.action.is_none())
    {
        return Err(ParseError::at(
            line_no,
            format!("la casilla '{}' no tiene línea de acción", checkbox.label),
        ));
    }
    if let Some(button) = page
        .buttons
        .iter()
        .find(|button| button.action.is_none())
    {
        return Err(ParseError::at(
            line_no,
            format!("el botón '{}' no tiene su línea de acción", button.label),
        ));
    }
    // Un %CLOSEBUTTON% sin regla explícita cierra el programa.
    if page.close_button && page.on_close_click.is_none() {
        page.on_close_click = Some(Action::Exit);
    }
    Ok(())
}

fn set_page_operation(page: &mut Page, operation: Operation, line_no: usize) -> Result<(), ParseError> {
    if page.operation.is_some() {
        return Err(ParseError::at(
            line_no,
            "la página ya tiene una operación (install-payload o delete)",
        ));
    }
    page.operation = Some(operation);
    Ok(())
}

fn page_error(line: Option<usize>, message: String) -> ParseError {
    match line {
        Some(line) => ParseError::at(line, message),
        None => ParseError::global(message),
    }
}

fn check_action_target(
    config: &Config,
    page_number: u32,
    origin: &str,
    action: &Action,
    line: Option<usize>,
) -> Result<(), ParseError> {
    if let Some(target) = action.target_page() {
        if config.page_index(target).is_none() {
            return Err(page_error(
                line,
                format!("[PAGE {page_number}]: {origin} apunta a [PAGE {target}], que no existe"),
            ));
        }
    }
    Ok(())
}

fn validate(config: &Config, page_lines: &[usize]) -> Result<(), ParseError> {
    if config.titlebar.trim().is_empty() {
        return Err(ParseError::global(
            "falta titlebar en la configuración",
        ));
    }
    if config.pages.is_empty() {
        return Err(ParseError::global(
            "la configuración no contiene ninguna página",
        ));
    }

    for rule in &config.global_rules {
        if let GlobalRule::IfState { action, .. } = rule {
            if let Some(target) = action.target_page() {
                if config.page_index(target).is_none() {
                    return Err(ParseError::global(format!(
                        "una regla if apunta a [PAGE {target}], que no existe"
                    )));
                }
            }
        }
    }

    for (index, page) in config.pages.iter().enumerate() {
        let line = page_lines.get(index).copied();

        if config.pages[..index]
            .iter()
            .any(|other| other.number == page.number)
        {
            return Err(page_error(
                line,
                format!("[PAGE {}] está duplicada", page.number),
            ));
        }

        let handlers = [
            page.on_progress_finish.as_ref(),
            page.on_next_click.as_ref(),
            page.on_back_click.as_ref(),
            page.on_close_click.as_ref(),
            page.on_files_loaded.as_ref(),
        ];
        for action in handlers.into_iter().flatten() {
            check_action_target(config, page.number, "una regla", action, line)?;
        }
        for button in &page.buttons {
            let Some(action) = button.action.as_ref() else {
                return Err(page_error(
                    line,
                    format!("[PAGE {}]: el botón '{}' no tiene acción", page.number, button.label),
                ));
            };
            check_action_target(
                config,
                page.number,
                &format!("el botón '{}'", button.label),
                action,
                line,
            )?;
        }
        for checkbox in &page.checkboxes {
            let Some(action) = checkbox.action.as_ref() else {
                return Err(page_error(
                    line,
                    format!(
                        "[PAGE {}]: la casilla '{}' no tiene acción",
                        page.number, checkbox.label
                    ),
                ));
            };
            check_action_target(
                config,
                page.number,
                &format!("la casilla '{}'", checkbox.label),
                action,
                line,
            )?;
        }

        if page.drop_and_select && !page.preview_zone {
            return Err(page_error(
                line,
                format!(
                    "[PAGE {}]: %DROPANDSELECT% requiere %PREVIEWZONE% en la misma línea",
                    page.number
                ),
            ));
        }
        if let Some(source) = page.preview_from {
            if source == page.number {
                return Err(page_error(
                    line,
                    format!(
                        "[PAGE {}]: %PREVIEWZONE% from no puede apuntar a la misma página",
                        page.number
                    ),
                ));
            }
            match config.page_index(source) {
                None => {
                    return Err(page_error(
                        line,
                        format!(
                            "[PAGE {}]: %PREVIEWZONE% from [PAGE {}] apunta a una página que no existe",
                            page.number, source
                        ),
                    ));
                }
                Some(source_index) if !config.pages[source_index].preview_zone => {
                    return Err(page_error(
                        line,
                        format!(
                            "[PAGE {}]: %PREVIEWZONE% from [PAGE {}] debe apuntar a una página con %PREVIEWZONE%",
                            page.number, source
                        ),
                    ));
                }
                Some(_) => {}
            }
        }
        if page.on_files_loaded.is_some() && !page.drop_and_select {
            return Err(page_error(
                line,
                format!(
                    "[PAGE {}]: when DAS-have-files requiere %PREVIEWZONE% %DROPANDSELECT% en la página",
                    page.number
                ),
            ));
        }
    }

    Ok(())
}

// ----------------------------------------------------------------------
// Acciones
// ----------------------------------------------------------------------

/// Separa la condición y la consecuencia de un `if`: el primer `:` que no sea
/// una letra de unidad (`C:\...`) ni esté entre comillas.
fn split_if_clause(text: &str) -> Option<(&str, &str)> {
    let bytes = text.trim_start().as_bytes();
    let text = text.trim_start();
    let mut in_quotes = false;
    for (index, byte) in bytes.iter().enumerate() {
        match byte {
            b'"' => in_quotes = !in_quotes,
            b':' if !in_quotes => {
                let drive_letter = index == 1
                    && bytes[0].is_ascii_alphabetic()
                    && bytes.get(2).is_some_and(|next| *next == b'\\' || *next == b'/');
                if !drive_letter {
                    return Some((&text[..index], &text[index + 1..]));
                }
            }
            _ => {}
        }
    }
    None
}

/// Parsea una acción completa: `time.sleep(N)` opcional seguido de una acción
/// básica.
fn parse_control_action(text: &str, actions: &Actions) -> Result<Action, String> {
    let text = text.trim();
    if let Some((delay, rest)) = parse_sleep_prefix(text)? {
        if rest.trim().is_empty() {
            return Err(
                "time.sleep debe ir seguido de una acción (go to [PAGE N], exit o una acción registrada)"
                    .to_string(),
            );
        }
        let action = parse_basic_action(rest, actions).map_err(|message| format!("time.sleep: {message}"))?;
        if delay.is_zero() {
            return Ok(action);
        }
        return Ok(Action::Delayed {
            delay,
            action: Box::new(action),
        });
    }
    parse_basic_action(text, actions)
}

fn parse_basic_action(text: &str, actions: &Actions) -> Result<Action, String> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("exit") {
        return Ok(Action::Exit);
    }
    if text
        .get(..5)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("go to"))
    {
        let target = text[5..].trim();
        let Some(inner) = target
            .strip_prefix('[')
            .and_then(|value| value.strip_suffix(']'))
        else {
            return Err("se esperaba 'go to [PAGE N]'".to_string());
        };
        let number = parse_page_number(inner.trim())
            .ok_or_else(|| "destino de página no válido".to_string())?;
        return Ok(Action::GoTo(number));
    }

    let (name, rest) = split_verb(text);
    let spec = actions.find(name).ok_or_else(|| {
        format!("acción no soportada: '{name}' (go to [PAGE N], exit o una acción registrada)")
    })?;
    let custom = parse_custom_action(spec, rest)?;
    Ok(Action::Custom(custom))
}

fn parse_custom_action(
    spec: &crate::action::ActionSpec,
    rest: &str,
) -> Result<CustomAction, String> {
    let rest = rest.trim();
    match spec.argument {
        ArgumentMode::NoArgument => {
            if !rest.is_empty() {
                return Err(format!(
                    "la acción '{}' no admite argumentos",
                    spec.name
                ));
            }
            Ok(CustomAction {
                name: spec.name.clone(),
                argument: None,
            })
        }
        ArgumentMode::Required => {
            if rest.is_empty() {
                return Err(format!("falta el argumento de la acción '{}'", spec.name));
            }
            let argument = unquote(rest)?;
            if argument.is_empty() {
                return Err(format!(
                    "el argumento de la acción '{}' está vacío",
                    spec.name
                ));
            }
            Ok(CustomAction {
                name: spec.name.clone(),
                argument: Some(argument),
            })
        }
    }
}

/// Parsea `time.sleep(N)` al principio de `text`. Devuelve el retardo y el
/// resto después de `)`, o `Ok(None)` si `text` no empieza por `time.sleep`.
fn parse_sleep_prefix(text: &str) -> Result<Option<(Duration, &str)>, String> {
    let text = text.trim_start();
    const SLEEP: &str = "time.sleep";
    let Some(prefix) = text.get(..SLEEP.len()) else {
        return Ok(None);
    };
    if !prefix.eq_ignore_ascii_case(SLEEP) {
        return Ok(None);
    }
    let rest = text[SLEEP.len()..].trim_start();
    let Some(rest) = rest.strip_prefix('(') else {
        return Err("se esperaba 'time.sleep(segundos)'".to_string());
    };
    let Some(close) = rest.find(')') else {
        return Err("falta ')' en time.sleep(...)".to_string());
    };
    let amount = rest[..close].trim();
    let seconds: f64 = amount
        .parse()
        .map_err(|_| format!("segundos no válidos en time.sleep: '{amount}'"))?;
    if !seconds.is_finite() || seconds < 0.0 {
        return Err("time.sleep requiere un número de segundos finito y no negativo".to_string());
    }
    let delay = Duration::try_from_secs_f64(seconds)
        .map_err(|_| "la duración de time.sleep está fuera de rango".to_string())?;
    Ok(Some((delay, rest[close + 1..].trim_start())))
}

// ----------------------------------------------------------------------
// Tokens y cadenas
// ----------------------------------------------------------------------

/// Devuelve el texto tras `keyword` si `text` empieza por ella (sin distinguir
/// mayúsculas) y va seguida de un espacio o del final de la línea.
fn strip_keyword<'a>(text: &'a str, keyword: &str) -> Option<&'a str> {
    let prefix = text.get(..keyword.len())?;
    if !prefix.eq_ignore_ascii_case(keyword) {
        return None;
    }
    let rest = &text[keyword.len()..];
    if rest.is_empty() || rest.chars().next().is_some_and(char::is_whitespace) {
        Some(rest)
    } else {
        None
    }
}

/// Devuelve el texto tras `token` cuando `line` empieza por él sin distinguir
/// mayúsculas.
fn strip_token<'a>(line: &'a str, token: &str) -> Option<&'a str> {
    let prefix = line.get(..token.len())?;
    if prefix.eq_ignore_ascii_case(token) {
        Some(&line[token.len()..])
    } else {
        None
    }
}

fn starts_with_ignore_ascii_case(line: &str, token: &str) -> bool {
    strip_token(line, token).is_some()
}

/// Como [`strip_token`], pero exige que el token termine en un espacio o al
/// final de la línea (así `from` no confunde `fromage`).
fn strip_word<'a>(line: &'a str, word: &str) -> Option<&'a str> {
    let rest = strip_token(line, word)?;
    if rest.is_empty() || rest.chars().next().is_some_and(char::is_whitespace) {
        Some(rest)
    } else {
        None
    }
}

/// Devuelve la parte anterior a `word` cuando `text` termina por esa palabra
/// (sin distinguir mayúsculas) precedida de un espacio.
fn strip_suffix_word<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let end = text.len();
    if end < word.len() {
        return None;
    }
    let tail = text.get(end - word.len()..)?;
    if !tail.eq_ignore_ascii_case(word) {
        return None;
    }
    let head = &text[..end - word.len()];
    if head.is_empty() || head.chars().last().is_some_and(char::is_whitespace) {
        Some(head)
    } else {
        None
    }
}

/// Separa la primera palabra (nombre de acción) del resto (argumento).
fn split_verb(text: &str) -> (&str, &str) {
    let text = text.trim();
    match text.find(char::is_whitespace) {
        Some(gap) => (&text[..gap], text[gap..].trim()),
        None => (text, ""),
    }
}

fn strip_when(line: &str) -> Option<&str> {
    let prefix = line.get(..5)?;
    if prefix.eq_ignore_ascii_case("when ") {
        Some(&line[5..])
    } else {
        None
    }
}

fn parse_page_number(name: &str) -> Option<u32> {
    let prefix = name.get(..4)?;
    if !prefix.eq_ignore_ascii_case("PAGE") {
        return None;
    }
    let rest = name.get(4..)?.trim();
    if rest.is_empty() || !rest.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    rest.parse().ok()
}

/// Parsea una cadena entre comillas que debe ocupar toda la entrada.
fn parse_quoted_string(input: &str) -> Result<String, String> {
    let (value, rest) = parse_quoted_prefix(input.trim())?;
    if !rest.trim().is_empty() {
        return Err("texto inesperado después de la comilla de cierre".to_string());
    }
    Ok(value)
}

/// Devuelve el valor sin comillas y el resto tras la comilla de cierre.
fn parse_quoted_prefix(input: &str) -> Result<(String, &str), String> {
    let mut chars = input.char_indices().peekable();
    match chars.next() {
        Some((_, '"')) => {}
        _ => return Err("se esperaba una cadena entre comillas".to_string()),
    }
    let mut out = String::new();
    while let Some((index, ch)) = chars.next() {
        match ch {
            '"' => return Ok((out, &input[index + 1..])),
            '\\' => {
                if let Some(&(_, next)) = chars.peek() {
                    let escaped = match next {
                        '"' => Some('"'),
                        '\\' => Some('\\'),
                        'n' => Some('\n'),
                        'r' => Some('\r'),
                        't' => Some('\t'),
                        _ => None,
                    };
                    if let Some(escaped) = escaped {
                        out.push(escaped);
                        chars.next();
                        continue;
                    }
                }
                out.push('\\');
            }
            other => out.push(other),
        }
    }
    Err("falta la comilla de cierre".to_string())
}

/// Como en el instalador, una comilla de cierre ausente en un texto se tolera
/// tomando el resto de la línea.
fn parse_text_value(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.starts_with('"') {
        return match parse_quoted_prefix(trimmed) {
            Ok((value, rest)) => {
                if rest.trim().is_empty() {
                    Ok(value)
                } else {
                    Err("texto inesperado después de la comilla de cierre".to_string())
                }
            }
            Err(_) => Ok(trimmed[1..].to_string()),
        };
    }
    Ok(trimmed.to_string())
}

fn unquote(value: &str) -> Result<String, String> {
    let trimmed = value.trim();
    if trimmed.starts_with('"') {
        parse_quoted_string(trimmed)
    } else {
        Ok(trimmed.to_string())
    }
}

/// Parsea `%BUTTON%`: `text="Etiqueta"` (o `text "Etiqueta"`, o solo
/// `"Etiqueta"`) seguido de opciones opcionales como `align=left` o
/// `align=right`.
fn parse_button(input: &str) -> Result<(String, ButtonAlign), String> {
    let mut rest = input.trim();
    let label;
    if rest
        .get(..4)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("text"))
    {
        let after = rest[4..].trim_start();
        let value = if let Some(value) = after.strip_prefix('=') {
            value.trim_start()
        } else if after.starts_with('"') {
            after
        } else {
            return Err("se esperaba text=\"Etiqueta\"".to_string());
        };
        let (parsed, remaining) = parse_quoted_prefix(value)?;
        label = parsed;
        rest = remaining.trim();
    } else if rest.starts_with('"') {
        let (parsed, remaining) = parse_quoted_prefix(rest)?;
        label = parsed;
        rest = remaining.trim();
    } else {
        return Err("se esperaba text=\"Etiqueta\"".to_string());
    }
    if label.is_empty() {
        return Err("la etiqueta del botón está vacía".to_string());
    }

    let mut align = ButtonAlign::Right;
    while !rest.is_empty() {
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let token = &rest[..end];
        rest = rest[end..].trim();
        let Some((key, value)) = token.split_once('=') else {
            return Err(format!("opción de botón no reconocida: '{token}'"));
        };
        if key.eq_ignore_ascii_case("align") {
            if value.eq_ignore_ascii_case("left") {
                align = ButtonAlign::Left;
            } else if value.eq_ignore_ascii_case("right") {
                align = ButtonAlign::Right;
            } else {
                return Err(format!(
                    "alineación no válida: '{value}' (usa left o right)"
                ));
            }
        } else {
            return Err(format!("opción de botón desconocida: '{key}'"));
        }
    }
    Ok((label, align))
}

/// Parsea una línea de widget de vista previa: `%PREVIEWZONE%`,
/// `%PREVIEWZONE% from [PAGE N]` o `%PREVIEWZONE% %DROPANDSELECT%` (los tokens
/// pueden ir en cualquier orden).
fn parse_widget_line(page: &mut Page, line: &str, line_no: usize) -> Result<(), ParseError> {
    let mut rest = line.trim();
    let mut preview = false;
    let mut drop_and_select = false;
    let mut from: Option<u32> = None;

    while !rest.is_empty() {
        if let Some(after) = strip_word(rest, "%PREVIEWZONE%") {
            if preview {
                return Err(ParseError::at(
                    line_no,
                    "%PREVIEWZONE% está duplicado en la línea",
                ));
            }
            preview = true;
            rest = after.trim_start();
            continue;
        }
        if let Some(after) = strip_word(rest, "%DROPANDSELECT%") {
            if drop_and_select {
                return Err(ParseError::at(
                    line_no,
                    "%DROPANDSELECT% está duplicado en la línea",
                ));
            }
            drop_and_select = true;
            rest = after.trim_start();
            continue;
        }
        if let Some(after) = strip_word(rest, "from") {
            if from.is_some() {
                return Err(ParseError::at(
                    line_no,
                    "from duplicado en la línea de %PREVIEWZONE%",
                ));
            }
            let after = after.trim_start();
            let Some(inside) = after.strip_prefix('[') else {
                return Err(ParseError::at(line_no, "se esperaba 'from [PAGE N]'"));
            };
            let Some(close) = inside.find(']') else {
                return Err(ParseError::at(line_no, "falta ']' en from [PAGE N]"));
            };
            let number = parse_page_number(inside[..close].trim()).ok_or_else(|| {
                ParseError::at(line_no, "página no válida en from [PAGE N]")
            })?;
            from = Some(number);
            rest = inside[close + 1..].trim_start();
            continue;
        }
        return Err(ParseError::at(line_no, "línea de widget no reconocida"));
    }

    if !preview {
        return Err(ParseError::at(
            line_no,
            "%DROPANDSELECT% debe ir en la misma línea que %PREVIEWZONE%",
        ));
    }
    if page.preview_zone {
        return Err(ParseError::at(
            line_no,
            "%PREVIEWZONE% duplicado en la página",
        ));
    }
    page.preview_zone = true;
    page.preview_from = from;
    page.drop_and_select = drop_and_select;
    Ok(())
}
