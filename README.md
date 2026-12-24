# Ohya-Int

Base común en Rust del lenguaje declarativo **Ohya**: parser, validación, modelo
de datos, registro de acciones personalizadas e intérprete dirigido por eventos.
No incluye interfaz gráfica ni ejecuta operaciones del sistema; los programas
anfitriones (por ejemplo TinyInstaller o Rich) aportan la ventana, el reloj y
las acciones propias.

Ohya-Int unifica en una sola biblioteca la lógica que antes estaba duplicada en
los parsers de TinyInstaller y de Rich, y amplía el lenguaje para que ambos
programas compartan la misma sintaxis sin renunciar a sus acciones propias. Es
una crate autónoma: no depende de los repositorios del instalador ni de Rich.

- **Sin dependencias externas**: solo la biblioteca estándar de Rust.
- **Sin interfaz**: ni ventanas ni Win32; el anfitrión controla el reloj y los
  efectos.
- **Extensible**: cada programa registra sus acciones (`export`, `copy`,
  `open`, `admin-run`...).
- **Compatible**: lee tal cual los archivos de configuración reales
  (`installer-config.ini`, `uninstaller-config.ini` y `ui.ini`), incluidos sus
  casos especiales (BOM, comentarios, comillas sin cerrar en `text`, `%USER%`...).
- Rust 2021, MSRV 1.77, licencia MIT, `publish = false`.

La sintaxis completa del lenguaje está en [docs/lenguaje.md](docs/lenguaje.md).
La referencia de tipos y funciones está en los comentarios rustdoc
(`cargo doc --no-deps --open`).

## Estructura

```text
Ohya-Int/
├── Cargo.toml
├── README.md
├── docs/
│   └── lenguaje.md        Referencia del lenguaje Ohya
├── src/
│   ├── lib.rs             Documentación de la crate y reexportaciones
│   ├── ast.rs             Config, Page, Button, Checkbox, Action, Operation...
│   ├── parser.rs          Config::parse, ParseError y validación
│   ├── action.rs          Actions, ActionSpec, CustomAction, Action
│   ├── interpreter.rs     Interpreter, Event y Effect
│   ├── text.rs            expand_text / expand_markers
│   └── paths.rs           variables de entorno, rutas y entradas de archivo
└── tests/
    ├── fixtures/          Copias de los tres .ini reales para las pruebas
    │   ├── installer-config.ini
    │   ├── uninstaller-config.ini
    │   └── rich-ui.ini
    ├── parser.rs          parseo válido y de los tres .ini reales
    ├── errors.rs          errores de sintaxis y validación
    ├── interpreter.rs     flujo del instalador, Rich, temporizadores...
    └── utilidades.rs      marcadores de texto, entorno y rutas seguras
```

Las pruebas no leen archivos de otros repositorios: los tres `.ini` reales se
guardan como fixtures dentro de `tests/fixtures/`.

## Inicio rápido

Añade la crate como dependencia local desde el `Cargo.toml` del anfitrión:

```toml
[dependencies]
ohya-int = { path = "../Ohya-Int" }
```

Parsea una configuración registrando las acciones propias del programa:

```rust
use ohya_int::{Actions, Config};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Rich: acciones sin argumento. El instalador usaría
    // `.register_with_argument("admin-run").register_with_argument("open")`.
    let actions = Actions::new()
        .register("convert")
        .register("export")
        .register("copy")
        .register("select");

    let text = std::fs::read_to_string("ui.ini")?;
    let config = Config::parse(&text, &actions)?;

    println!("{}: {} páginas", config.titlebar, config.pages.len());
    for page in &config.pages {
        println!("[PAGE {}] {:?}", page.number, page.title);
    }
    Ok(())
}
```

`Config::parse` devuelve `Result<Config, ParseError>`; `ParseError` implementa
`Display` con el formato `Línea N: mensaje` cuando el error está asociado a una
línea (o solo el mensaje en validaciones globales).

### El bucle del anfitrión

El anfitrión crea un `Interpreter`, arranca, reparte los efectos y entrega los
eventos de la interfaz. El tiempo se pasa como `std::time::Instant`, así que el
intérprete no bloquea ni necesita hilos:

```rust
use std::time::Instant;
use ohya_int::{Effect, Event, Interpreter};

fn iniciar(config: &ohya_int::Config) {
    let ahora = Instant::now();
    let mut interp = Interpreter::new(config);

    for effect in interp.start(ahora) {
        match effect {
            Effect::ShowPage(index) => { /* pintar config.pages[index] */ }
            Effect::RunOperation(operation) => { /* extraer o borrar */ }
            Effect::RunAction(action) => { /* ejecutar la acción personalizada */ }
            Effect::Exit => { /* cerrar la ventana */ }
        }
    }

    // Al pulsar un botón de la página actual (índice en Page::buttons):
    let efectos = interp.handle(Event::ButtonClicked(0), Instant::now());

    // Al vencer el temporizador programado para `interp.next_deadline()`:
    if let Some(plazo) = interp.next_deadline() {
        // programar el temporizador del anfitrión para `plazo` y, al vencer:
        let efectos = interp.tick(Instant::now());
    }
}
```

Reglas para aplicar los efectos:

1. Aplica los efectos **en orden**. Si aparece `Effect::Exit`, termina; los
   efectos anteriores (por ejemplo las acciones de casillas marcadas al cerrar)
   ya deben haberse ejecutado.
2. Ante `Effect::ShowPage(index)`, redibuja la página `config.pages[index]`.
   Si la página cambia, el intérprete ya reinició las casillas a su estado
   declarado y canceló los temporizadores de la página anterior.
3. Ante `Effect::RunOperation(operation)`, ejecuta la operación de la página
   (`Operation::InstallPayload` o `Operation::Delete(ruta)`). El anfitrión
   avisa con `Event::ProgressFinished` cuando la barra termine correctamente;
   entonces el intérprete dispara `on_progress_finish`.
4. Ante `Effect::RunAction(action)`, ejecuta la acción personalizada (con su
   `name` canónico y su `argument`). Si la acción cambia de página (como
   `convert` en Rich), llama a `Interpreter::go_to_next_page` o
   `Interpreter::go_to_page` en ese momento.
5. Tras cada llamada, programa tu temporizador para `Interpreter::next_deadline()`
   y llama a `Interpreter::tick(ahora)` al vencer. Si llega un evento antes,
   atiéndelo y recalcula el plazo.

El anfitrión también evalúa las reglas globales de `Config::global_rules`:

- `GlobalRule::IfExists { path, config }`: expande `path` con
  `resolve_path` y comprueba si existe (carpeta o archivo); si existe, carga
  `config` en lugar del actual. En el instalador se evalúan en orden al arrancar.
- `GlobalRule::IfState { state, value, action }`: si el estado booleano que
  conoce el anfitrión (por ejemplo `admin-permissions-granted`) coincide con
  `value`, ejecuta `action` (`exit`, `go to`, `time.sleep` o una acción
  personalizada).

## Guía de la API

### Modelo de datos (`src/ast.rs`)

| Tipo | Contenido principal |
| --- | --- |
| `Config` | `titlebar`, `properties` (`BTreeMap` con claves en minúsculas), `global_rules`, `pages` |
| `GlobalRule::IfExists` | `path`, `config` |
| `GlobalRule::IfState` | `state`, `value: bool`, `action` |
| `Page` | `number`, `title`, `text`, `text_with_files`, `window_title`, `drop_text`, `select_text`, `preview_zone`, `preview_from`, `drop_and_select`, `progressbar`, `next_button`, `back_button`, `close_button`, `checkboxes`, `buttons`, `operation`, `initial_delay`, `on_progress_finish`, `on_next_click`, `on_back_click`, `on_close_click`, `on_files_loaded` |
| `Button` | `label`, `align` (`ButtonAlign::Left` o `Right`), `action` |
| `Checkbox` | `label`, `checked`, `action` |
| `Operation` | `InstallPayload` o `Delete(String)` |
| `Action` | `Exit`, `GoTo(u32)`, `Delayed { delay, action }`, `Custom(CustomAction)` |
| `CustomAction` | `name` (minúsculas, canónico), `argument: Option<String>` |

Ayudas de `Config`:

- `config.page(numero)` / `config.page_index(numero)`: página por su número
  `[PAGE N]`.
- `config.drop_page_index()`: primera página con `%DROPANDSELECT%`.
- `config.property("install-location")` y `config.bool_property("...")`: leen
  propiedades globales sin distinguir mayúsculas; `bool_property` solo acepta
  `True`/`False`.
- `Action::target_page()`: destino de `go to` (también dentro de
  `time.sleep`); `Action::custom()`: acceso directo a la acción personalizada.

Cómo resolver los textos de una página en el anfitrión:

- Título de ventana: `page.window_title.as_deref().unwrap_or(&config.titlebar)`.
- Cuerpo: `page.text`; en Rich, si hay archivos cargados, `page.text_with_files`
  tiene prioridad. Luego `expand_text(texto, numero_de_archivos, tamano)`.
- Pistas del panel vacío: si `page.preview_from` es `Some(n)`, usa
  `drop_text`/`select_text` de esa página de origen; si faltan, aplica los
  valores por defecto del anfitrión.

### Acciones personalizadas (`src/action.rs`)

```rust
use ohya_int::{Actions, ArgumentMode};

// Sin argumento: la acción debe aparecer sola.
let rich = Actions::new()
    .register("convert")
    .register("export")
    .register("copy")
    .register("select");

// Con argumento obligatorio: texto (posiblemente entre comillas) tras el nombre.
let mut instalador = Actions::new()
    .register_with_argument("admin-run")
    .register_with_argument("open");

assert_eq!(instalador.find("OPEN").unwrap().argument, ArgumentMode::Required);
instalador.add("notify", ArgumentMode::NoArgument);
assert!(rich.contains("EXPORT"));
```

- Los nombres se normalizan a minúsculas; `find` y `contains` no distinguen
  mayúsculas. Un nombre vacío o con espacios provoca pánico al registrarlo.
- Volver a registrar un nombre actualiza su modo de argumento.
- Las acciones personalizadas se aceptan en las reglas `when`, en el
  consecuente de `if <estado> = ...` y, **siempre**, en las líneas de acción de
  las casillas (`%CHECKBOX%`). El núcleo (`exit`, `go to`, `time.sleep`) no se
  admite como acción de casilla.
- El argumento se desentrecomilla con las reglas de cadenas de Ohya (escapes
  `\"`, `\\`, `\n`, `\r`, `\t`), pero las variables `%VAR%` se conservan sin
  expandir para que el anfitrión decida cuándo resolverlas. En las casillas, las
  rutas suelen ir sin comillas (`open %USER%\...`).

### Intérprete (`src/interpreter.rs`)

```rust
pub enum Event {
    ButtonClicked(usize),                 // índice en Page::buttons
    NextClicked, BackClicked, CloseClicked,
    ProgressFinished,
    FilesLoaded,
    SetCheckbox { index: usize, checked: bool },
}

pub enum Effect {
    ShowPage(usize),                      // índice en Config::pages
    RunOperation(Operation),
    RunAction(CustomAction),
    Exit,
}
```

Métodos principales:

- `Interpreter::new(&config)`, `start(ahora)`, `handle(evento, ahora)`,
  `tick(ahora)`, `next_deadline()`, `has_pending_timers()`.
- `current_page_index()`, `current_page()`, `current_page_number()`,
  `is_started()`, `is_finished()`.
- `checked(indice)`: estado actual de una casilla de la página actual.
- `go_to_page(numero, ahora)` y `go_to_next_page(ahora)`: navegación directa
  para acciones personalizadas; emiten `ShowPage` y reinician la página como
  haría un `go to`.

Comportamiento relevante:

- **Arranque**: `start` emite `ShowPage(0)` y, si la primera página tiene
  operación sin retardo inicial, `RunOperation`; es idempotente. Antes de
  `start`, o después de terminar, los eventos y `tick` no hacen nada.
- **Operaciones**: si la página tiene `initial_delay` (`time.sleep(N)` suelto),
  `RunOperation` se emite al vencer el plazo. `ProgressFinished` ejecuta
  `on_progress_finish` de la página actual.
- **Temporizadores**: solo hay una acción retardada pendiente; una nueva
  sustituye a la anterior. Entrar en otra página (o reentrar en la misma)
  cancela la acción retardada y la operación pendientes. `tick` ejecuta todo lo
  vencido hasta `ahora`; si una operación y una acción vencen a la vez, primero
  se emite la operación. `next_deadline` devuelve el próximo vencimiento o
  `None`.
- **Casillas**: al entrar en una página se copia el estado declarado
  (`Checkbox::checked`). `Event::SetCheckbox` actualiza el estado. Al pulsar
  cerrar (`CloseClicked`), se ejecutan en orden las acciones de las casillas
  marcadas y después `on_close_click`. Un `%CLOSEBUTTON%` sin regla explícita
  equivale a `exit`.
- **Archivos cargados**: `Event::FilesLoaded` salta a la primera página con
  `%DROPANDSELECT%` (o, si no hay, a la primera con `%PREVIEWZONE%`, o a la
  página 0), emite `ShowPage` y ejecuta `on_files_loaded` de esa página. Así se
  reproduce el flujo de Rich: cargar archivos → página 1 → `go to [PAGE 2]`.
- **Acciones retardadas**: pulsar un botón con `time.sleep(N) ...` programa la
  acción; `next_deadline` indica cuándo llamar a `tick`. Si la acción es
  `exit`, el intérprete pasa a terminado y cancela cualquier otro plazo.
- Los eventos con índices fuera de rango se ignoran sin entrar en pánico.

### Texto y rutas (`src/text.rs`, `src/paths.rs`)

- `expand_text(plantilla, cuenta, tamano)` sustituye `%COUNT%` (número de
  archivos), `%SIZE%` (tamaño ya formateado por el anfitrión) y
  `%singular/plural%` (singular solo si `cuenta == 1`). `COUNT` y `SIZE` no
  distinguen mayúsculas; los marcadores desconocidos y los `%` sueltos se
  conservan.
- `expand_markers(plantilla, |token| ...)` permite añadir marcadores propios;
  devolver `None` deja el marcador intacto.
- `paths::expand_vars_with(texto, |nombre| ...)` expande `%VAR%` con una
  función de búsqueda; `paths::resolve_path` usa el entorno del proceso y trata
  `%USER%` como alias de `USERPROFILE` (o `HOME`). Un `%%` o una variable no
  definida son errores.
- `paths::resolve_absolute_path` añade la exigencia de ruta absoluta.
- `paths::sanitize_entry_path` y `paths::destination_for` normalizan nombres de
  entradas de archivo (`/` y `\`) y rechazan rutas absolutas, `..`, `:`,
  caracteres nulos y rutas vacías, para que una extracción no escape de la
  carpeta de destino.

## Cómo lo usan los programas anfitriones

### Rich

- Registro: `convert`, `export`, `copy`, `select` (todas sin argumento).
- `export`, `copy`, `select` se atienden al recibir `Effect::RunAction`;
  `convert` reconstruye el `.ico` y, si va bien, llama a
  `interp.go_to_next_page(ahora)`.
- La carga de archivos (arrastrar o selector) termina con
  `interp.handle(Event::FilesLoaded, ahora)`; el intérprete vuelve a la página
  de `%DROPANDSELECT%` y dispara `DAS-have-files`.
- `text_with_files` y `window_title` se usan como se describió arriba;
  `drop_text`/`select_text` se heredan mediante `preview_from`.
- **Validación propia**: el parser base no sabe qué hace `convert`. Si Rich
  quiere seguir rechazando `convert` en la última página al parsear (como hacía
  su parser anterior), debe comprobarlo él mismo recorriendo las acciones de
  `Config`; el intérprete, por su parte, ignora `go_to_next_page` en la última
  página.

### Instalador

- Registro: `admin-run` y `open`, ambos con argumento obligatorio.
- Al arrancar, recorre `config.global_rules` en orden: si `IfExists` apunta a un
  archivo existente (ruta expandida con `resolve_path`), carga esa configuración
  y repite; si `IfState` coincide con el estado real de permisos, ejecuta su
  acción (normalmente `exit`).
- `config.bool_property("admin-permissions-required")` (o el alias histórico
  `admin-permissions-requited`) y `config.property("install-location")` dan las
  propiedades que el anfitrión necesita. `resolve_absolute_path` sirve para
  validar la carpeta de instalación; el parser base no exige esas propiedades
  porque son específicas del instalador.
- `Effect::RunOperation(Operation::InstallPayload)` extrae el paquete incrustado
  y `Operation::Delete(ruta)` borra la carpeta (expandiendo variables con
  `resolve_path`). Al terminar la barra se envía `Event::ProgressFinished`.
- Botones propios, `%NEXTBUTTON%`, `%BACKBUTTON%` y `%CLOSEBUTTON%` se traducen
  en `Event::ButtonClicked(indice)`, `NextClicked`, `BackClicked` y
  `CloseClicked`; las casillas usan `SetCheckbox` o el estado que el anfitrión
  mantenga sincronizado. Al cerrar, el intérprete devuelve las acciones de las
  casillas marcadas (en orden) y la acción de cierre.
- Errores de operación, elevación, archivos `.vbs` y avisos son responsabilidad
  del anfitrión.

## Compatibilidad y diferencias con los parsers anteriores

Ohya-Int acepta la unión de la sintaxis de ambos proyectos y conserva los
mensajes y casos especiales que esperaban sus pruebas:

- Se mantiene el formato `Línea N: mensaje`, los mensajes clave (`titlebar`,
  `ninguna página`, `duplicada`, `apunta a [PAGE N]`, `no tiene su línea de
  acción`, `%DROPANDSELECT% debe ir en la misma línea que %PREVIEWZONE%`,
  `evento when desconocido`, `alineación no válida`, `time.sleep(segundos)`...)
  y la tolerancia a BOM, comentarios `;`/`#`, CRLF y comillas sin cerrar en
  `text` y propiedades de texto.
- Los botones propios pueden ser `%BUTTON% text="Etiqueta"`,
  `%BUTTON% text "Etiqueta"` o `%BUTTON% "Etiqueta"`, con `align=left|right`.
- Las casillas, `delete`, `install-payload`, `time.sleep` de página y todas las
  reglas `when` (incluidas `nextbutton-clicked`, `backbutton-clicked`,
  `closebutton-clicked`, `progressbar-finish` y `DAS-have-files`) están
  disponibles en cualquier configuración; el parser ya no distingue entre
  "modo Rich" y "modo instalador".
- Las propiedades globales desconocidas ya no son un error: se guardan en
  `Config::properties` en minúsculas. Las propiedades específicas del
  instalador (`admin-permissions-required`, `install-location`,
  `installer-icon`) se consultan con `property`/`bool_property`; si el
  anfitrión quiere exigir alguna, lo hace tras el parseo.
- Los estados de `if <estado>=<True|False>` y los destinos de `if ... exists:
  goto ...` se evalúan en el anfitrión. El parser acepta cualquier estado
  booleano y cualquier acción registrada, no solo `admin-permissions-granted` y
  `exit`.
- Se admite el `:` de las unidades de Windows (`if C:\Carpeta\ exists: ...`)
  sin confundirlo con el separador de la condición.
- `convert` es una acción personalizada de Rich: el parser base no puede
  validar "necesita una página siguiente"; esa comprobación pertenece al
  anfitrión.
- Las reglas `when ... = False: ...` se validan sintácticamente pero no surten
  efecto (no asignan acción ni consumen el widget pendiente).
- Dentro de comillas, `\` escapa `"`, `\`, `n`, `r` y `t`. Por eso una ruta de
  Windows entrecomillada que termine en `\` debe duplicar la barra final
  (`"C:\Carpeta\\"`) o ir sin comillas (`C:\Carpeta\`), como en los `.ini`
  reales.
- El intérprete es una máquina de estados síncrona: los retardos y la barra de
  progreso los controla el anfitrión; no hay hilos ni mensajes de Windows en
  esta crate.

## Pruebas y documentación

```powershell
cargo test
cargo doc --no-deps --open
```

Las pruebas incluyen el parseo de copias de los tres archivos reales
(`tests/fixtures/installer-config.ini`,
`tests/fixtures/uninstaller-config.ini` y `tests/fixtures/rich-ui.ini`), una
batería de errores de sintaxis y validación, flujos completos del intérprete
con reloj simulado (`Instant`) y utilidades de texto, entorno y rutas.

## Licencia

MIT.
