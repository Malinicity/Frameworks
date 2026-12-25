# Hallazgos de la auditoría del manual

Revisión auditada: `ee24ac0` (`fixes 10`). Fecha: 2026-12-25. La auditoría no cambió código.

**Actualización, mismo día.** Una sesión aparte corrigió los puntos **1–5, 7–9 y 11–13** (sin commit). El **10** se corrigió y se deshizo: hacer pura `GasGrant.number` rompe los grafos que ya la llaman con cables de ejecución; espera decisión del propietario. El **6 no se reproduce**: un destino inalcanzable sale por `Failed`. El **13** lo decidió el propietario: `P` crea o busca `On ready`, que admite esperas; el primer grafo de un documento nuevo sigue siendo `_ready`. El propietario probó en pantalla el gesto de mantener `P` y hacer clic, y funciona. Después, otra tarea revisó la **sección 3 (14–32)**: corregidos **14–16, 19, 20, 22, 24, 26 y 28–32** (en el 26, `has_ability` ya responde bien; actuar por nombre con dos concesiones se sigue rechazando). Los puntos **17, 18, 21, 23, 25 y 27** esperan decisión del propietario y no cambiaron. La referencia de cada uno está en `manual-audit-reference.md`. Los puntos **33–77** siguen sin tocar. El detalle y lo que falta probar están en `docs/Editor_Retest.md`. Las tablas de abajo describen el estado anterior a las correcciones.

Cómo leer la columna **Estado**:

- **Código**: comprobado leyendo el código o el documento citado. No se reprodujo ejecutando.
- **Pantalla**: visto en el editor en marcha.
- **Sospecha**: sin reproducir, o anotado por un agente y no comprobado después. Confirmar antes de arreglar.

Las rutas sin prefijo parten de `crates/`.

## 1. Fallan en silencio o pueden hacer perder trabajo

| # | Hallazgo | Dónde | Estado |
|---|---|---|---|
| 1 | Un kit que no se puede equipar se descarta sin aviso: el código generado ignora el `bool` de `Kits::set` y el objeto no hace nada al equiparse. | `compiler/src/host/kits.rs:71`, `inventory_core/src/equipment/kit.rs:50` | Código |
| 2 | Una segunda fila Kit del mismo objeto sustituye a la primera sin aviso. | `inventory_core/src/equipment/kit.rs:69` | Código |
| 3 | Más de 16 objetivos, ninguno obligatorio o un ciclo de requisitos no se avisan al compilar; el juego falla al cargar las reglas. | `quest_core/src/book.rs:212,280`, `compiler/src/quests.rs:357` | Código |
| 4 | Más de 64 miembros del grupo objetivo se cortan a 64 sin aviso. El ADR pide rechazar sin truncar. | `states_core/src/query/job.rs:126`, `states_godot/src/probe.rs:344`, `docs/States_Core_Design_ADR.md:184` | Código |
| 5 | Un borrador recuperado y vinculado a su archivo usa el propio borrador como base de la fusión: una fusión podría deshacer lo recuperado. | `editor/src/studio/files/recovery/restore.rs:133`, `editor/src/studio/workspace/document.rs:110` | Sospecha |
| 6 | **Navigate To and Wait** con un destino inalcanzable no llega a `Completed` ni a `Failed`. | `compiler/src/emit/templates/ongoing.rs.tmpl:40` | Sospecha |

## 2. El editor deja hacer algo que luego no compila o no funciona

| # | Hallazgo | Dónde | Estado |
|---|---|---|---|
| 7 | Una variable de documento se puede marcar de lectura y escritura, pero el compilador rechaza leerla o escribirla (`FC0011`). | `compiler/src/lower/control.rs:34`, `lower/demand.rs:215` | Código |
| 8 | **+ New signal** sin clase crea una señal de documento que el compilador rechaza (`FC0012`). | `editor/src/studio/view/panels/declared/lists.rs:173`, `compiler/src/lower/signals.rs:34` | Código |
| 9 | El formulario de señal acepta parámetros (estructura, débil) y nombres con mayúsculas que luego se rechazan (`FC0013`, `FC0015`). | `compiler/src/lower/classes.rs:149`, `compiler/src/emit/surface.rs:92` | Sospecha |
| 10 | El catálogo ofrece `number` bajo `GasNotice`, que no tiene ese método; lo tiene `GasGrant`. | `builder/src/catalog/binding.rs:172`, `gas_godot/src/values.rs:156` | Código |
| 11 | Una línea de tiempo en una clase que no es nodo se rechaza con «This wait cannot be placed in compiled code», que no menciona la línea de tiempo. | `compiler/src/lower/contents.rs:58`, `compiler/src/refusal.rs:200` | Código |
| 12 | **+ Timeline** aparece en el formulario de cualquier clase, también las que no pueden tener una. | `editor/src/studio/view/panels/declared/classes.rs:181` | Sospecha |
| 13 | `Override _ready` no admite esperas, y la tecla `P` crea justo ese nodo. | `compiler/src/lower/step.rs:129`, `editor/src/studio/create.rs:11` | Sospecha (diseño) |

## 3. Comportamiento de los sistemas de juego

| # | Hallazgo | Dónde | Estado |
|---|---|---|---|
| 14 | Overlap: `Found` y `Count` cuentan cualquier clase y `Objects` solo la pedida; `Found` puede ser verdadero con `Objects` vacío. | `compiler/src/emit/templates/space.rs.tmpl:60` | Código |
| 15 | Un árbol de estados terminado sigue retenido: `start()` devuelve falso hasta llamar `stop()`. | `states_godot/src/runner.rs:135` | Código (¿intencional?) |
| 16 | Una consulta con el grupo objetivo vacío no se ejecuta, quizá aunque nada use el objetivo. | `states_godot/src/queries.rs:127` | Sospecha |
| 17 | Sin bolsa, una condición de objeto lee 0 y una variable `items` lee «no es un número». | `states_godot/src/duties.rs:22` | Código |
| 18 | Sin diario, toda misión lee estado 0, así que una condición «bloqueada» se cumple. | `states_godot/src/duties.rs:29` | Sospecha |
| 19 | En el mismo campo «Row number», las filas cuentan desde 1 para atributos y desde 0 para lo demás. | `compiler/src/host/refs.rs:141` | Código |
| 20 | La acción de diálogo «happen» exige escribir 100 + fila del evento. | `visual/src/semantic/content/dialogue/act.rs:8` | Sospecha |
| 21 | `has_visited` pide números internos de estado; una línea queda registrada bajo el estado al que lleva. | `dialogue_core/src/run.rs:263` | Sospecha |
| 22 | `QuestJournal.hear_event` devuelve verdadero con cantidad 0 o negativa. | `rpg_godot/src/journal.rs:234` | Código |
| 23 | El objetivo «Hidden» no tiene efecto visible desde el diario. | `rpg_godot/src/journal.rs` | Sospecha |
| 24 | Renombrar una fila no actualiza las celdas de texto de otras tablas que la nombran. | `visual/src/authoring/retarget.rs:123` | Sospecha |
| 25 | Para usar solo diálogos o solo inventario hay que declarar filas de relleno en Item, Bag y Quest. | `compiler/src/written.rs:160` | Código |
| 26 | `has_ability` responde falso si la entidad tiene la habilidad dos veces; quitar y activar también, sin decir por qué. | `gas_godot/src/facade.rs:328` | Código (¿intencional?) |
| 27 | Una habilidad `NonInstanced` no arranca por entrada de teclado. | `gas_core/src/world/ability/input.rs:150` | Sospecha |
| 28 | `host_network` y `join_network` sustituyen el `SceneMultiplayer` del juego sin comprobar si había uno. | `gas_godot/src/net/mod.rs:141` | Código |
| 29 | La red solo avanza desde `_process` de un componente; sin ninguno activo, se detiene. | `gas_godot/src/component.rs:241` | Sospecha |
| 30 | Una página desconocida de `GasOverlay` muestra los atributos sin avisar. | `gas_godot/src/debug/pages.rs:94` | Código |
| 31 | El temporizador interno `auto_destroy_elapsed` está expuesto como método y se ofrece a los grafos. | `gas_godot/src/cues/notify.rs:93` | Sospecha |
| 32 | `Library::validate` (5 comprobaciones de la biblioteca GAS, dos de ellas errores) no lo llama ni el editor ni el build. | `gas_core/src/library/validate.rs:199` | Código |

## 4. Interfaz del editor

| # | Hallazgo | Dónde | Estado |
|---|---|---|---|
| 33 | Los botones principales deshabilitados (p. ej. **Apply**) se pintan igual que habilitados. | `editor/src/theme.rs:210` (`selected` ignora el estado) | Pantalla y código |
| 34 | En Debugger › Execution, la columna «Call Stack» se encima con la pestaña «Profiler» y «Ability Systems» queda oculta en ventanas estrechas. | Panel de depuración | Pantalla |
| 35 | «Insert Reroute» muestra el atajo `R`, está deshabilitado y `R` no hace nada. | `editor/src/studio/menu.rs:117` | Código |
| 36 | El botón **+** de pestaña nueva está siempre deshabilitado. | `editor/src/studio/view/tabs.rs:18` | Código |
| 37 | «About Frameworks…» no abre nada; solo cambia la línea de estado. | `editor/src/studio/help.rs:149` | Código |
| 38 | «Build Settings…» no tiene orden. | `editor/src/studio/menu.rs:187` | Código |
| 39 | Órdenes con nombres distintos que hacen lo mismo: «Change Signature…» = ir a la definición; «Graph Settings…» = renombrar; «Validate Project» = compilar; «Watches…», «Instances…» y «Call Stack» = la misma vista; «Disconnect Selection» = «Disconnect All Selected Pins». | `editor/src/studio/menu.rs:141,169,216,255`, `menu/submenus.rs:79` | Código |
| 40 | Las pestañas Palette y Library muestran lo mismo. | `editor/src/studio/view/panels/inspector.rs:322` | Código |
| 41 | En el Inspector, «Validation» siempre dice «Editable» en verde y la flecha `↗` no hace nada. | `inspector.rs:260,151` | Código |
| 42 | El punto rojo del pie es fijo y parece un error. | `editor/src/studio/view/footer.rs:15` | Código |
| 43 | El botón de perfil muestra `▾` pero alterna al pulsarlo, sin abrir lista. | `editor/src/studio/build.rs:232` | Código |
| 44 | «Focus on the graph» y «Frame all nodes» usan el mismo icono. | `editor/src/studio/view/workspace.rs:135,143` | Código |
| 45 | «Rename…» y `F2` solo actúan sobre nodos y marcos, no sobre la declaración mostrada en el Inspector. | `editor/src/studio/menu/command.rs:204`, `selection.rs:109` | Código |
| 46 | «Confirm location» compara con la carpeta desde la que se abrió el programa, no con la del proyecto. | `editor/src/studio/app.rs:59`, `files/submit.rs:177` | Código |
| 47 | Compare with File llama «Saved file» al otro archivo aunque no sea el guardado. | `editor/src/studio/view/dialog/diff.rs:17` | Código |
| 48 | No hay vigilancia de archivos, y soltar un `.fwdoc` en la ventana no lo abre. | `editor/src/studio/keys.rs:162`, `assets/dropped.rs:29` | Sospecha |
| 49 | El título de la ventana está vacío. | `editor/src/main.rs:75` | Código (¿intencional?) |
| 50 | Filas del explorador, menú, pestañas, dock, botones del Inspector y pie no reciben foco con `Tab`. | `editor/src/access/reach.rs` | Sospecha |
| 51 | «Save Selection as Template…» no se atenúa sin selección; la barra deshabilita Run pero el menú Debug no. | `editor/src/studio/menu.rs:112,190` | Sospecha |

## 5. Mensajes y textos

| # | Hallazgo | Dónde | Estado |
|---|---|---|---|
| 52 | `FW0001` nombra dos mensajes distintos (declaración ausente y «operation always faults»). | `visual/src/authoring/diagnostics/code.rs:102`, `compiler/src/refusal.rs:430` | Código |
| 53 | `FW0029` se muestra como aviso, pero compilar lo rechaza como error (`FC0002`). | `code.rs:117`, `compiler/src/input.rs:229` | Código |
| 54 | Los mensajes dicen «Use Write Content»; el menú se llama «Write Game Content…». | `compiler/src/written.rs:80,160`, `editor/src/studio/menu.rs:183` | Código |
| 55 | La ayuda del nodo Save dice que el archivo anterior queda como `.bak`; se guarda en `.frameworks-save`. | `visual/src/graph/service/words.rs:144`, `compiler/src/emit/templates/save_files.rs.tmpl:10` | Código |
| 56 | La nota de «Editor tool» dice que solo se ofrecen funciones sin parámetros; también se ofrecen con parámetros. | `editor/src/studio/view/panels/declared/document.rs:11` | Código |
| 57 | Los avisos y errores de herramientas muestran un «(site N)» interno. | `compiler/src/emit/templates/plan.rs.tmpl:134` | Código |
| 58 | El mismo nodo se llama «Await Timer» y en otros sitios «Delay». | `visual/src/graph/contract.rs:268` | Sospecha |
| 59 | Redacción confusa: `FC0028` («which are planned») y `FC0015` (no menciona mayúsculas). | `compiler/src/refusal.rs:137,235` | Sospecha |

## 6. Entorno, línea de comandos y documentación del repositorio

| # | Hallazgo | Dónde | Estado |
|---|---|---|---|
| 60 | El arranque rápido `cargo run --locked -p editor` no compila la biblioteca de desarrollo que usan la verificación del entorno y la comprobación de carga. No probado en un clon limpio. | `README.md:50`, `builder/src/environment/setup.rs:140`, `probe/load.rs:23` | Código |
| 61 | El ejemplo de exportación usa el preset «Windows Desktop»; un proyecto nuevo lo llama «Windows» y se compara por nombre, así que falla. | `docs/Development.md:48`, `editor/src/studio/welcome/templates.rs:65`, `editor/src/api/export.rs:39` | Código |
| 62 | Preferences acepta cualquier Godot 4.8; compilar exige la versión estable. | `editor/src/studio/settings.rs:204`, `builder/src/environment.rs:99` | Código |
| 63 | No se encontró limpieza de los builds completados: solo se borran los temporales, así que el disco crece. | `builder/src/store.rs:283` | Código |
| 64 | Dice que los nodos de ejemplo se siguen ofreciendo; ya no. | `docs/General_Language.md:746` | Código |
| 65 | Lista los arrays empaquetados entre los tipos del motor; el código no los tiene. | `docs/General_Language.md:359` | Código |
| 66 | La lista de trabajos omite `report-info`, `report-warning` y `report-error`. | `docs/llms.md:431` | Código |
| 67 | Falta el comando de consola `gas.scopes`. | `docs/GAS_Core_API.md:125` | Código |
| 68 | Marca GAS_Core Browser como `NOT_IMPLEMENTED`; ya existe. | `docs/Editor_Audit.md:220` | Código |
| 69 | GAS_Core Browser solo lista documentos abiertos o ya leídos; el retest dice que lista todos. | `editor/src/studio/navigate/shelf.rs:80`, `docs/Editor_Retest.md:4576` | Sospecha |
| 70 | Dice que los botones no entran en el orden de `Tab`; `reach.rs` los hace alcanzables. | `docs/editor-design.md:444` | Código |
| 71 | Habla de un «dialogue graph kind»; los diálogos son una lista de intervenciones en un panel. | `docs/Status.md:34` | Código |
| 72 | Nombres de disparadores distintos a los de la interfaz y una operación `take` que no existe. | `docs/States_Core_Design_ADR.md:101,250` | Sospecha |
| 73 | El plan describe misiones compartidas por mundo y estado por objeto que no están. | `docs/RPG_Cores_Plan.md:49,55` | Sospecha |
| 74 | Dice comprobar los límites de «every crate»; la lista tiene 15 carpetas `src`. | `docs/Development.md:73`, `xtask/src/main.rs:108` | Código |
| 75 | La ayuda de `xtask` ofrece `--godot` para `visual`, que lo rechaza. | `xtask/src/main.rs:178,250` | Código |
| 76 | El README de la rama Aleteo (`Flappy-Birds`) dice que GAS_Core no está implementado. | `origin/Flappy-Birds:README.md:7` | Código |
| 77 | `editor compile` instala la biblioteca y el verbo `compile` de la interfaz no escribe nada: mismo nombre, efecto distinto. | `editor/src/headless.rs` | Sospecha |

## Pruebas pendientes ya registradas

`docs/Status.md` líneas 43 a 62 ya recoge lo que falta probar (equipo sin herramientas, juego exportado con árbol de estados, lector de pantalla, dos monitores, rendimiento). No se repite aquí.

**Decisiones resueltas (2026-12-25).** **10, 17, 18, 21, 23, 25 y 26** están corregidos (en el 26, actuar por nombre usa ya la primera concesión). El **27** no cambia: manda el código original y cambiarlo necesita la aprobación del propietario como discrepancia. Detalle en `docs/Editor_Retest.md`, sección "The pending decisions, settled".
