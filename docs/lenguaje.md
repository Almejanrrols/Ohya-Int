# Lenguaje Ohya — referencia

Este documento describe la sintaxis y la semántica de las configuraciones
`.ini` que entiende [`ohya-int`](../README.md). El parser y la validación viven
en `src/parser.rs`; el modelo resultante, en `src/ast.rs`.

## 1. Archivo y líneas

- Codificación UTF-8. Se ignora un BOM (`\u{feff}`) al principio.
- Se admiten finales de línea `\n` y `\r\n`.
- Cada línea se recorta con `trim()` (espacios, tabuladores...).
- Se ignoran las líneas vacías y las que empiezan por `;` o `#` (comentarios).
- La primera línea que empieza por `[` abre una sección de página
  (`[PAGE N]`, sin distinguir mayúsculas y con `N` formado por dígitos).
  Antes de la primera página, las líneas pertenecen a la **sección global**.
  Después, a la **página actual**.
- Una línea que empieza por `[` debe terminar en `]`; si no, error
  `cabecera de sección sin cerrar`. La única sección admitida es `[PAGE N]`.
- No hay continuación de líneas: cada declaración ocupa una sola línea.

### Cadenas y escapes

Un valor entre comillas dobles puede contener los escapes `\"`, `\\`, `\n`,
`\r` y `\t`. Cualquier otra barra invertida se conserva tal cual (`\A`, `\c`...).
Fuera de las comillas, el texto se toma recortado sin procesar escapes.

Como `\"` es una comilla escapada, una ruta de Windows entre comillas que
termine en `\` debe escribir `\\` antes de la comilla de cierre
(`"C:\Carpeta\\"`) o ir sin comillas (`C:\Carpeta\`), que es como aparece en
los `.ini` reales.

## 2. Sección global

Cada línea global es una de estas:

### Propiedades `clave=valor`

```ini
titlebar=Instalador de TinyMouse
admin-permissions-required=True
installer-icon=install-icon.ico
install-location=%USER%\AppData\Local\TinyMouse\
```

- La clave se recorta y se pasa a minúsculas. Debe ser no vacía.
- Si el valor empieza por `"`, se desentrecomilla (y debe cerrar la comilla);
  si no, se guarda recortado. Los valores no tienen escapes salvo entre
  comillas.
- `titlebar` es obligatorio (no vacío) y se guarda en `Config::titlebar`.
- Cualquier otra clave se guarda en `Config::properties` con su valor sin
  comillas exteriores. El parser no impone una lista cerrada: cada anfitrión
  consulta las que necesita con `Config::property` y `Config::bool_property`.
- `admin-permissions-requited` es la grafía histórica del desinstalador de
  TinyMouse; al ser una propiedad más, se acepta sin tratamiento especial.
- Una línea global sin `=` (y que no sea `if ...`) produce
  `se esperaba clave=valor`; una clave vacía (`=x`) produce `clave vacía`.

### `if <ruta> exists: goto <archivo>`

```ini
if %USER%\AppData\Local\TinyMouse\ exists: goto uninstaller-config.ini
```

- Se guarda como `GlobalRule::IfExists { path, config }`. La ruta se conserva
  sin expandir (`%USER%`, `%VAR%`...) para que el anfitrión la resuelva con
  `paths::resolve_path` y compruebe si existe.
- `exists` debe ir precedido de un espacio. La ruta no puede estar vacía.
- `goto` debe ir seguido de espacio o fin de línea; el archivo puede ir entre
  comillas o sin ellas y no puede quedar vacío.
- El parser admite `:` dentro de la ruta (por ejemplo `if C:\Carpeta\ exists:
  goto otra.ini`) sin confundirlo con el separador entre condición y
  consecuencia.
- Errores: `falta ':' en la condición if`, `falta la ruta en la condición if
  exists`, `se esperaba 'goto archivo.ini' en la condición if exists`, `falta el
  archivo en goto`, `condición if no soportada`.

### `if <estado> = <True|False>: <acción>`

```ini
if admin-permissions-granted=False: exit
```

- Se guarda como `GlobalRule::IfState { state, value, action }`; `state` va en
  minúsculas y `value` es `true` o `false` (se aceptan `True`/`False` en
  cualquier combinación de mayúsculas).
- `<acción>` es cualquier acción del lenguaje: `exit`, `go to [PAGE N]`,
  `time.sleep(N) ...` o una acción personalizada registrada.
- El anfitrión evalúa el estado en tiempo de ejecución y ejecuta `action` si
  coincide. Las reglas globales se conservan en orden de declaración.
- Errores: `falta el nombre del estado en la condición if`, `se esperaba True o
  False en la condición if`, `if: <error de acción>`.

## 3. Páginas

```ini
[PAGE 1]
title="Arrastra aquí los archivos"
text="PNG cuadrados de hasta 256 px..."
%PREVIEWZONE% %DROPANDSELECT%
drop-text="Suelta aquí tus PNG"
select-text="o haz click para seleccionarlos"
when DAS-have-files = True: go to [PAGE 2]
```

- `[PAGE N]` abre una página con número `N` (`u32`). Los números no pueden
  repetirse (`[PAGE N] está duplicada`).
- La configuración debe contener al menos una página y un `titlebar` no vacío.
- El orden de las páginas en `Config::pages` es el del archivo; los `go to`
  usan el número `N`, no la posición.

### Propiedades de página (`clave=valor`)

| Clave | Campo | Valor |
| --- | --- | --- |
| `title` | `Page::title` | Cadena **entre comillas obligatorias** |
| `text` | `Page::text` | Texto; admite comillas o texto plano |
| `text-with-files` | `Page::text_with_files` | Texto alternativo cuando hay archivos cargados (Rich) |
| `window-title` | `Page::window_title` | Título de ventana para esta página; si falta se usa `titlebar` |
| `drop-text` / `drop-hint` | `Page::drop_text` | Primera línea del panel de vista previa vacío |
| `select-text` / `select-hint` | `Page::select_text` | Segunda línea del panel vacío |
| `delete` | `Page::operation = Delete(ruta)` | Ruta a borrar; no puede estar vacía |

- Los nombres de clave no distinguen mayúsculas.
- En `text`, `text-with-files`, `window-title`, `drop-text`/`drop-hint` y
  `select-text`/`select-hint`, si el valor empieza por `"` y no se encuentra la
  comilla de cierre, se toma el resto de la línea tras la comilla inicial
  (tolerancia necesaria para `installer-config.ini`). Si la comilla se cierra y
  sobran caracteres, error `texto inesperado después de la comilla de cierre`.
- `title` exige comillas (`title: se esperaba una cadena entre comillas`).
- Cualquier otra clave en una página produce `propiedad de página desconocida`.
- `delete` acepta también comillas; si queda vacío, `delete está vacío`.
- Solo puede haber una operación por página (`install-payload` o `delete`); la
  segunda produce `la página ya tiene una operación (install-payload o delete)`.

## 4. Widgets y operaciones de página

El parser reconoce las líneas de página en este orden. Las palabras clave y
tokens no distinguen mayúsculas.

### `%PREVIEWZONE%`, `%DROPANDSELECT%` y `from [PAGE N]`

```ini
%PREVIEWZONE%
%PREVIEWZONE% %DROPANDSELECT%
%DROPANDSELECT% %PREVIEWZONE%
%PREVIEWZONE% from [PAGE 1]
%PREVIEWZONE% from [PAGE 1] %DROPANDSELECT%
```

- La línea debe empezar por `%PREVIEWZONE%`, `%DROPANDSELECT%` o `from`.
- Los tokens `%PREVIEWZONE%`, `%DROPANDSELECT%` y `from [PAGE N]` pueden ir en
  cualquier orden, separados por espacios.
- `%PREVIEWZONE%` es obligatorio en la línea: `%DROPANDSELECT% debe ir en la
  misma línea que %PREVIEWZONE%`. Cada token puede aparecer una sola vez y solo
  puede haber una línea de vista previa por página.
- `from [PAGE M]` hereda la vista previa (y las pistas `drop_text`/`select_text`)
  de la página `M`. Se valida que `M` exista, que no sea la misma página y que
  la página `M` tenga `%PREVIEWZONE%`.
- `%DROPANDSELECT%` marca la página como zona que acepta archivos soltados y
  clics para abrir el selector, y es el destino al que se vuelve al cargar
  archivos.
- Errores habituales: `%PREVIEWZONE% está duplicado en la línea`,
  `%DROPANDSELECT% está duplicado en la línea`, `from duplicado en la línea de
  %PREVIEWZONE%`, `se esperaba 'from [PAGE N]'`, `falta ']' en from [PAGE N]`,
  `página no válida en from [PAGE N]`, `línea de widget no reconocida`.

### Botones estándar y barra de progreso

```ini
%PROGRESSBAR%
%NEXTBUTTON%
%BACKBUTTON%
%CLOSEBUTTON%
```

- Deben ocupar la línea completa (se ignoran espacios alrededor).
- `%PROGRESSBAR%` puede ir suelto o junto a `install-payload`; activa
  `Page::progressbar`.
- `%NEXTBUTTON%`, `%BACKBUTTON%` y `%CLOSEBUTTON%` activan sus campos. Además,
  quedan como **widget de clic pendiente** para la siguiente regla `when
  button-clicked`.
- Un `%CLOSEBUTTON%` sin ninguna acción asignada recibe `exit` al cerrar la
  página.

### Botones propios `%BUTTON%`

```ini
%BUTTON% text="Atrás" align=left
%BUTTON% text="Siguiente"
%BUTTON% text "Copiar" align=right
%BUTTON% "Salir"
```

- Formas admitidas: `text="Etiqueta"`, `text "Etiqueta"` o solo
  `"Etiqueta"`, seguidas de opciones opcionales separadas por espacios.
- La etiqueta no puede estar vacía y se admiten escapes de cadena.
- Opción `align=left` o `align=right` (sin distinguir mayúsculas; por defecto
  `right`). Cualquier otra opción o valor produce `opción de botón no
  reconocida`, `opción de botón desconocida` o `alineación no válida`.
- Cada botón propio se guarda en `Page::buttons` y queda pendiente de una regla
  `when button-clicked = True: ...`. Si se declara otro widget de botón
  (`%BUTTON%`, `%NEXTBUTTON%`, `%BACKBUTTON%` o `%CLOSEBUTTON%`) antes de
  asignarle acción, o si se llega al final de la página sin asignarla, se
  produce `el botón 'Etiqueta' no tiene su línea de acción`.
- Un evento con nombre (`nextbutton-clicked`, `progressbar-finish`,
  `DAS-have-files`...) con un botón propio pendiente produce `el botón
  'Etiqueta' no tiene acción (se esperaba 'when button-clicked = True: ...')`.

### Casillas `%CHECKBOX%`

```ini
%CHECKBOX% "Iniciar con Windows"
"Iniciar con Windows"=True admin-run %USER%\AppData\Local\TinyMouse\startup-add.vbs
%CHECKBOX% "Abrir el directorio de instalación"
"Abrir el directorio de instalación"=True open %USER%\AppData\Local\TinyMouse\
```

- `%CHECKBOX% "Etiqueta"` declara una casilla (`Page::checkboxes`) y la deja
  pendiente de su línea de acción.
- La línea de acción tiene la forma:

  ```text
  "Etiqueta"=True|False <acción> [argumento]
  ```

  - La etiqueta debe coincidir con la pendiente sin distinguir mayúsculas
    (`la casilla 'X' no coincide con 'Y'`).
  - `True`/`False` fija el estado inicial (`Checkbox::checked`).
  - La acción debe ser una **acción personalizada registrada** en `Actions`; si
    no, `acción de casilla no registrada: 'verbo'`. No se admiten `exit`,
    `go to` ni `time.sleep` como acción de casilla.
  - El argumento se valida según el registro: las acciones sin argumento
    rechazan texto extra y las de argumento obligatorio lo exigen (y no puede
    quedar vacío). El argumento se desentrecomilla y conserva `%VAR%` sin
    expandir.
- Si llega otra línea `%CHECKBOX%` con una casilla aún pendiente:
  `la casilla anterior no tiene su línea de acción`.
- Si se termina la página (nueva sección o fin del archivo) con una casilla sin
  acción: `la casilla 'Etiqueta' no tiene línea de acción`.
- Una línea que empieza por `"` sin `%CHECKBOX%` pendiente produce `línea de
  casilla sin %CHECKBOX% previo` una vez validada su sintaxis.
- Otras líneas (por ejemplo `%PROGRESSBAR%` o reglas `when`) pueden aparecer
  entre la casilla y su línea de acción, pero la casilla sigue pendiente; por
  claridad se recomienda escribir la línea de acción inmediatamente después.

### Operación `install-payload`

```ini
install-payload %PROGRESSBAR%
install-payload
```

- Es la operación `Operation::InstallPayload`: el anfitrión extrae el paquete
  incrustado en la carpeta de instalación.
- `%PROGRESSBAR%` es opcional; si se escribe otra cosa detrás de
  `install-payload`, error `se esperaba 'install-payload %PROGRESSBAR%'`.
- La palabra `install-payload` debe ir seguida de espacio o fin de línea.

### Retardo inicial `time.sleep(N)`

```ini
time.sleep(3)
```

- En una página, `time.sleep(N)` debe ir **solo** en su línea; si lleva una
  acción detrás: `time.sleep en una página debe ir solo; usa una regla when para
  retrasar una acción`.
- Guarda `Page::initial_delay` (un `Duration`); si `N` es cero se guarda como
  `None`. Repetirlo en la misma página (con valor distinto de cero) produce
  `time.sleep duplicado en la página`.
- El retardo se aplica antes de iniciar la operación de la página.

## 5. Reglas `when`

Sintaxis:

```ini
when <evento> = <True|False>: <acción>
```

- El evento no distingue mayúsculas y se recorta.
- El valor booleano debe ser `True` o `False` (`se esperaba True o False en la
  regla when`).
- `<acción>` se parsea siempre, incluso si el valor es `False`; un error de
  sintaxis, una acción no registrada o un argumento incorrecto se detecta
  igualmente.
- Si el valor es `False`, la regla **no surte efecto**: no se procesa el evento
  (no se rechaza un evento desconocido ni se comprueban duplicados o requisitos
  de `DAS-have-files`), no se valida el destino de sus `go to` y no se asigna
  acción ni se consume el widget pendiente; tampoco satisface la necesidad de
  acción de un botón o casilla.
- Errores de forma: `falta ':' en la regla when`, `falta '=' en la regla when`.

Eventos admitidos:

| Evento | Efecto cuando `= True` | Campo |
| --- | --- | --- |
| `button-clicked` | Asigna la acción al widget de clic pendiente | `Button::action`, `on_next_click`, `on_back_click` u `on_close_click` |
| `nextbutton-clicked` | Asigna la acción a Siguiente | `Page::on_next_click` |
| `backbutton-clicked` | Asigna la acción a Atrás | `Page::on_back_click` |
| `closebutton-clicked` | Asigna la acción a Cerrar | `Page::on_close_click` |
| `progressbar-finish` | Acción al terminar la barra de progreso | `Page::on_progress_finish` |
| `DAS-have-files` | Acción al cargar archivos nuevos | `Page::on_files_loaded` |

Cualquier otro evento produce `evento when desconocido (se admite
button-clicked, nextbutton-clicked, backbutton-clicked, closebutton-clicked,
progressbar-finish o DAS-have-files)`.

### Asignación de `button-clicked`

1. Si hay un widget pendiente, toma su acción:
   - `%BUTTON%` → `Button::action` del botón pendiente.
   - `%NEXTBUTTON%`, `%BACKBUTTON%`, `%CLOSEBUTTON%` → el manejador del botón
     estándar correspondiente.
2. Si no hay widget pendiente, se aplica al primer botón estándar **presente**
   en la página, en este orden: Siguiente, Atrás, Cerrar.
3. Si no hay ninguno, error `button-clicked sin %BUTTON% previo ni botón
   estándar en la página`.

### Eventos con nombre

- `nextbutton-clicked`, `backbutton-clicked`, `closebutton-clicked` y
  `progressbar-finish` asignan directamente su campo, aunque el widget no se
  haya declarado en la página (útil para reglas escritas por claridad).
- Si había un `%BUTTON%` propio pendiente, dan error como se describió arriba.
- Si había un botón estándar pendiente, lo consumen sin asignarle esa acción
  (la regla pertenece al evento con nombre, no al widget pendiente).

### `DAS-have-files`

- Es la regla de Rich para cuando se cargan archivos en una página con zona de
  soltar. Requiere que la página tenga `%PREVIEWZONE% %DROPANDSELECT%`; si no:
  `when DAS-have-files requiere %PREVIEWZONE% %DROPANDSELECT% en la página`.
- Solo se admite una regla por página (`regla DAS-have-files duplicada en la
  página`), incluso si alguna está desactivada.
- Si hay un `%BUTTON%` pendiente: `el botón 'X' no tiene su línea de acción`.

## 6. Acciones

Se usan en las reglas `when`, en `if <estado> = ...` y en los manejadores de
página. El anfitrión las ejecuta al recibir `Effect::RunAction` (las
personalizadas) o `Effect::Exit`/`ShowPage` (las del núcleo).

### `exit`

```ini
exit
```

Termina el programa. Debe aparecer solo (sin texto adicional). Un `%CLOSEBUTTON%`
sin regla propia usa esta acción.

### `go to [PAGE N]`

```ini
go to [PAGE 2]
```

Navega a la página número `N`. Debe existir una página con ese número en la
configuración; si no, la validación produce `[PAGE X]: ... apunta a [PAGE N],
que no existe` (o `una regla if apunta a [PAGE N], que no existe`).

### `time.sleep(N) <acción>`

```ini
time.sleep(1.5) go to [PAGE 2]
time.sleep(0.25) exit
time.sleep(2) export
```

- `N` son segundos en coma flotante (`f64`), finitos y no negativos. Errores:
  `se esperaba 'time.sleep(segundos)'`, `falta ')' en time.sleep(...)`,
  `segundos no válidos en time.sleep: '...'`, `time.sleep requiere un número de
  segundos finito y no negativo`, `la duración de time.sleep está fuera de
  rango`.
- Debe ir seguido de una acción: si no, `time.sleep debe ir seguido de una
  acción (go to [PAGE N], exit o una acción registrada)`.
- Un retardo de cero equivale a ejecutar la acción directamente.
- No se anida: `time.sleep(1) time.sleep(2) exit` produce `acción no soportada:
  'time.sleep'`.
- El destino de la acción interna también se valida.

### Acciones personalizadas

```ini
export
COPY
open %USER%\AppData\Local\TinyMouse\
admin-run "C:\Program Files\Demo\startup.vbs"
```

- El nombre es la primera palabra; se busca en el registro `Actions` sin
  distinguir mayúsculas. El nombre canónico del `CustomAction` resultante es el
  registrado en minúsculas.
- Si no está registrada:
  `acción no soportada: 'verbo' (go to [PAGE N], exit o una acción registrada)`.
- Según el modo registrado:
  - **Sin argumento** (`Actions::register`): debe ir sola. Con texto extra,
    `la acción 'nombre' no admite argumentos`.
  - **Con argumento obligatorio** (`Actions::register_with_argument`): necesita
    argumento no vacío. Si falta, `falta el argumento de la acción 'nombre'`;
    si es `""`, `el argumento de la acción 'nombre' está vacío`.
- El argumento puede ir entre comillas (se desentrecomilla y procesan escapes)
  o sin ellas (se guarda recortado, con los espacios interiores intactos). Las
  variables `%VAR%` no se expanden en el parser.
- Ejemplo de registro:

  ```rust
  use ohya_int::Actions;

  let rich = Actions::new()
      .register("convert")
      .register("export")
      .register("copy")
      .register("select");

  let instalador = Actions::new()
      .register_with_argument("admin-run")
      .register_with_argument("open");
  ```

## 7. Validación

Al terminar de parsear todas las líneas se comprueba:

1. `titlebar` existe y no está vacío (`falta titlebar en la configuración`).
2. Hay al menos una página (`la configuración no contiene ninguna página`).
3. No hay números de página duplicados (`[PAGE N] está duplicada`).
4. Todos los destinos `go to [PAGE N]` existen: en reglas globales `if`, en
   manejadores de página, en botones propios y en acciones con `time.sleep`.
5. Cada botón y casilla tienen acción (el parser ya lo exige normalmente).
6. `%DROPANDSELECT%` solo aparece en páginas con `%PREVIEWZONE%`.
7. `preview_from` no apunta a la propia página, apunta a una página existente y
   esa página tiene `%PREVIEWZONE%`.
8. `on_files_loaded` (`DAS-have-files`) solo existe en páginas con
   `%DROPANDSELECT%` (y por tanto con `%PREVIEWZONE%`).

### Formato de error

`ParseError` implementa `Display`:

- Si el error está asociado a una línea: `Línea N: mensaje`.
- En errores globales sin línea (por ejemplo `falta titlebar...` o
  `la configuración no contiene ninguna página`): solo `mensaje`.
- Los errores de validación de una página usan la línea de la cabecera
  `[PAGE N]` y un mensaje que empieza por `[PAGE N]: ...`.

`ParseError::line()` devuelve `Option<usize>` y `ParseError::message()` el
mensaje sin el prefijo.

## 8. Ejemplo completo

```ini
titlebar=Rich

[PAGE 1]
title="Arrastra aquí los archivos"
text="PNG cuadrados de hasta 256 px · máximo 5 archivos."
%PREVIEWZONE% %DROPANDSELECT%
drop-text="Suelta aquí tus PNG"
select-text="o haz click para seleccionarlos"
when DAS-have-files = True: go to [PAGE 2]

[PAGE 2]
title="Exportar"
text="icon.ico · %COUNT% %imagen/imágenes% · %SIZE%."
%PREVIEWZONE% from [PAGE 1]
%BUTTON% text="Atrás" align=left
when button-clicked = True: go to [PAGE 1]
%BUTTON% text="Exportar"
when button-clicked = True: export
```

El intérprete asociado a este archivo, con las acciones de Rich registradas:

1. `start` muestra la página 1.
2. Al cargar archivos (`Event::FilesLoaded`), el intérprete muestra la página 1
   (destino `%DROPANDSELECT%`) y ejecuta `go to [PAGE 2]`, con lo que muestra la
   página 2.
3. «Atrás» navega a la página 1; «Exportar» devuelve
   `Effect::RunAction(CustomAction { name: "export", argument: None })` para que
   Rich lo ejecute.
