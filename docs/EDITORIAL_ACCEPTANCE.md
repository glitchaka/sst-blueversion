# Control de aceptación — revisión editorial SST Blue

**Alcance:** todos los reclamos acumulados sobre .10 y .11, incluidas las capturas y vídeos de la sesión. No publicar una revisión parcial. La isla superior, el logo, el fondo y los 18 esquemas originales permanecen fuera de las modificaciones de diseño. No ejecutar pruebas adicionales sin autorización. El catálogo es un sistema de presentación, no una cuota de adornos.

## Reclamos acumulados

| ID | Criterio verificable |
|---|---|
| 01 | Ninguna decisión gráfica por nombre de comando; formatter común. |
| 02 | Monitores de estructura equivalente comparten tabla, métricas y selección. |
| 03 | Arranque legible: metadatos jerárquicos junto al logo sin alterarlo. |
| 04 | Sin recuadro junto a $; solo marcador y cursor. |
| 05 | Marcas de registro únicamente para selección o inspección real. |
| 06 | Continuidad asociada a conteos reales; etiqueta y pérdidas explícitas. |
| 07 | Cabeceras según jerarquía documental, no repetición del comando. |
| 08 | Indicadores cuantitativos en regiones propias y proporcionales. |
| 09 | Agrupar campos relacionados mediante el formatter. |
| 10 | Expansión solo con detalle real y acción funcional. |
| 11 | Revisar los 36 componentes según su función. |
| 12 | Datos importantes visibles de un vistazo; tipografía y composición. |
| 13 | Los 18 esquemas modifican todos los roles visuales sin alterar sus fuentes. |
| 14 | README, guide e identidad gráfica coherentes. |
| 15 | Sin cabeceras gigantes de ancho completo. |
| 16 | Sin diagonales repetidas como ornamento de subtítulos. |
| 17 | Sin marcos indiscriminados que ocupen toda la ventana. |
| 18 | Folios solo cuando existe numeración informativa. |
| 19 | Sin indicadores diminutos añadidos al espacio sobrante. |
| 20 | Aprovechamiento del ancho y reflujo según la ventana. |
| 21 | Separación de etiquetas, valores, estados y explicaciones. |
| 22 | Coherencia de net, notsh, sys y cualquier salida equivalente. |
| 23 | Salidas nativas Windows por el formatter interactivo, datos máquina intactos. |
| 24 | Ayudas, inventarios y diagnósticos con jerarquía consistente. |
| 25 | Eliminar línea inferior creciente del prompt. |
| 26 | Eliminar esquinas de registro del prompt. |
| 27 | Mantener comportamiento de edición, cursor y teclado. |
| 28 | Seleccionar texto no debe recomponer ni ocultar la información. |
| 29 | Mediciones, agrupaciones y advertencias identificables por su función. |
| 30 | Eliminar adornos y cabeceras que no aporten significado. |
| 31 | Trasladar la composición del catálogo al formatter, no decorar comandos. |
| 32 | Eliminar comentarios de desarrollo y justificaciones en salidas de usuario. |
| 33 | Ayudas limitadas a función, sintaxis, opciones, ejemplos y advertencias operativas. |
| 34 | Entender la información al mirarla: separar resultados principales, datos secundarios y evidencia, sin sacrificar datos. |
| 35 | Ampliar `sys info` como inventario integral del equipo: conservar las métricas existentes, incorporar información de hardware y sistema operativo y las cuentas locales disponibles en `sys users`, diferenciándolas del usuario de sesión actual. Obtener la información en una sola ejecución, con jerarquía y agrupación mediante el formatter común; distinguir datos no disponibles y conservar `sys users` para consultas específicas. |
| 36 | Resolver la regresión en la ejecución elevada de `sudo`, observada con `sudo hostname` y `sudo domain` en blue.11: recuperar stdout, stderr y estado real en la misma consola, incluyendo aviso de reinicio cuando proceda, cancelación y errores. No confundir elevación local con autenticación de dominio; conservar sintaxis y comportamiento de los comandos existentes. Corregido en fuente el escapado de rutas Windows y la pérdida silenciosa de resultados (ec91e53); pendiente validación autorizada de extremo a extremo y diagnóstico del error 1326 sin atribuirlo automáticamente a AD. |
| 37 | Restaurar `guide` y `guide TEMA` en blue.11: el alias `keygen` de `sys` colisionaba con la ficha independiente e invalidaba el catálogo entero. Corrección de fuente: prioridad de nombres canónicos, limpieza del alias redundante y de la inyección obsoleta de netcheck; consulta prioritaria del catálogo independiente adm-toolbox, validación del índice remoto y recuperación de la última copia válida o del catálogo local si el remoto es incompatible. Actualizar las fichas al reabrir Guide sin requerir una nueva versión del ejecutable. Conservar todas las fichas válidas, navegación y consulta sin conexión. Pendiente aceptación en Windows bajo autorización. |

## Cobertura de herramientas de administración Windows — 29 de noviembre

No se considera implementada una herramienta por ejecutar net.exe, netsh.exe, schtasks.exe, nslookup.exe, resmon.exe, perfmon.exe, CMD o PowerShell. La cobertura se evalúa por la operación efectiva, su salida en el formatter común, los errores y el alcance de los datos. No ejecutar pruebas sin autorización.

| Herramienta de referencia | Interfaz SST | Estado y criterio pendiente |
|---|---|---|
| netstat -ano / ESTABLISHED | net connections --established | Filtro TCP, IPv4/IPv6, PID, proceso, CSV/JSON sin límite en exportación; tabla interactiva dimensionada al área visible, aplicado en fuente; pendiente compilación y validación. |
| Get-NetTCPConnection -State Established + Get-Process | net established | Vista de destinos remotos con IP y puerto en columnas independientes, PID y programa propietario. Obtener TCP IPv4/IPv6 mediante GetExtendedTcpTable y nombres de proceso mediante API nativa; sin PowerShell, CMD ni ejecutables externos. Filtros por PID/proceso y CSV/JSON completos. Tabla interactiva con fila activa y folio, navegación por flechas, sin límite fijo ni repetición de comandos; una instantánea estable por apertura. Exportación completa. Implementado en fuente (993159f, 1bd230d); forma extensa opcional; pendiente compilación y validación. |
| tasklist /FI "PID eq N" | ps PID / sys processes --pid PID | Consulta exacta del proceso: una fila con nombre, PID, sesión, identificador de sesión y memoria KiB; PPID y CPU adicionales en CSV. Sin tasklist.exe ni PowerShell; process info reutiliza la misma consulta. Implementado en fuente (6781f9c, f7536aa); pendiente compilación y validación. |
| net user | sys users [USUARIO] [--domain] | Sustituido net.exe por NetUserEnum / NetUserGetInfo y consulta de grupos; preservar SAM frente a AD y perfiles, exportación y errores; pendiente compilación y validación. |
| net localgroup | sys groups [GRUPO] | NetLocalGroupEnum/GetMembers; consulta de miembros directos y CSV/JSON, aplicado en fuente; pendiente compilación y validación. |
| schtasks /query | sys tasks [NOMBRE] | Implementación de consulta mediante Task Scheduler 2.0 COM compartida con task list/show (181d56b); pendiente validación en Windows. |
| nslookup | notsh dns HOST [--type TIPO] [--server IP] | Implementada consulta DNS directa UDP/TCP con registros A, AAAA, PTR, CNAME, MX, TXT, SRV, NS, SOA, TTL, servidor explícito y errores; CSV/JSON nativos (08bb9b1, 8272e8c, 956e686). Pendiente validación en Windows. |
| netsh int ip reset | notsh interface ip reset (propuesto) | Restablecimiento real de TCP/IP, no solo flush DNS, renovación DHCP o deshabilitar adaptador. Investigar mecanismos nativos soportados; diagnóstico previo, respaldo de configuración, elevación explícita, resultado por operación y reinicio cuando proceda. No borrar claves a ciegas ni ejecutar reset durante desarrollo. |
| resmon | sys resources (propuesto) | Implementado muestreo CPU/RAM/E/S disco/red ETW por proceso, filtros PID/nombre, puertos, exportación y vista interactiva compartida con sys top (d137073). Pendiente validación en Windows. |
| perfmon | sys perf (propuesto) | Implementados enumeración PDH de objetos/contadores/instancias, selección de rutas, muestras temporales y CSV/JSON (6bd6582). Pendiente validación en Windows. |
| Prefetch | sys prefetch [NOMBRE] | Implementado parser de formatos SCCA 17/23/26/30/31 y MAM, contador, fechas internas y referencias, solo lectura (b3d9c87). Pendiente validación con archivos Windows reales. |

## Matriz funcional del catálogo

Los usos son criterios de aceptación, no afirmaciones de que todos estén implementados. Los componentes que requieren una acción, una métrica o una relación no se simulan en producción.

| Elemento | Contexto válido |
|---|---|
| 01 Cabecera asimétrica | Título principal de un informe, medida a su contenido. |
| 02 Divisor escalonado | Límite de secciones relacionadas o tabla, solo cuando mejora la lectura. |
| 03 Marco recortado | Región interactiva real o transferencia, no todos los paneles. |
| 04 Agrupador de campos | Registro de propiedades vinculadas, margen reservado. |
| 05 Pestaña de metadatos | Origen, ámbito o metadato existente de un informe. |
| 06 Riel y folio | Navegación con índice o folio real. |
| 07 Marcas de registro | Elemento bajo inspección o selección explícita. |
| 08 Foco de teclado | Control que recibe las teclas, no el prompt normal. |
| 09 Fila activa | Registro seleccionado de una tabla interactiva. |
| 10 Selector angular | Opciones reales de navegación o autocompletado. |
| 11 Acciones | Acciones realmente disponibles en el contexto. |
| 12 Expansión | Abrir/cerrar datos adicionales de un registro seleccionado. |
| 13 Radial /20 | Espera real de carga de un módulo o componente; nunca utilización de CPU/RAM. |
| 14 Anillo /8 | Procesamiento prolongado sin avance cuantificable; animación de espera, sin porcentaje ficticio. |
| 15 Escala lineal | Medición acotada, unidad y escala explícitas. |
| 16 Umbral y desviación | Medición con umbral real; no inventar límite para temperaturas. |
| 17 Lectura proporcional | Magnitud normalizada con valor y referencia visibles. |
| 18 Escala de actividad | Actividad medida en el tiempo o en un intervalo conocido. |
| 19 Transferencia angular | Transferencia real, dirección o fase identificable. |
| 20 Progreso segmentado | Exclusivamente upgrade de SST o de paquetes, con progreso determinado. |
| 21 Espera indeterminada | Operación real sin porcentaje disponible. |
| 22 Continuidad y pérdidas | Conteos o secuencia observada, nunca cuadrados sin explicación. |
| 23 Ruta / bifurcación | Relación real entre destinos y siguiente salto/interfaz. |
| 24 Trama / transferencia | Volumen o transferencia observada, no fondo decorativo. |
| 25 Correcto | Resultado explícito verificado. |
| 26 Advertencia | Advertencia explícita o umbral conocido. |
| 27 Fallo | Error confirmado, no simple texto rosa. |
| 28 Sin datos | Fuente ausente, no confundir con cero. |
| 29 Evidencia | Registro inspeccionable que respalda un resultado. |
| 30 Estado dinámico | Estado que cambia según observación o actualización real. |
| 31 Título compacto | Encabezado secundario de sección. |
| 32 Folio numérico | Número de registro, página o posición real. |
| 33 Microtipografía | Fuente, unidad, dato secundario, información auxiliar. |
| 34 Entrada y cursor | Edición normal, sin caja ni línea decorativa. |
| 35 Sugerencias | Candidatos reales del motor de completado. |
| 36 Jerarquía de dato | Composición que prioriza resultados y datos principales. |

## Validación de entrega

Estado actual: cambios de fuente en revisión; no verificados en el ejecutable. La compilación anterior falló al quedar un método de edición sin uso tras retirar el adorno del prompt; se eliminó el método en la revisión de fuente. Se inició una compilación exclusiva de Rust y Slint, sin ejecutar pruebas. No se considera completada la aceptación visual de los 37 criterios ni de los 36 componentes. La versión publicada sigue siendo .11 hasta que exista una entrega completa.

### Cambios de fuente incorporados en esta revisión

- Composición nativa extraída al formatter; monitores con columnas medidas, grupos expandibles y métricas en regiones propias.
- Continuidad etiquetada por conteos explícitos; relaciones de rutas con agrupación real.
- Medidas escalares con unidad, dispositivo y fuente; sin umbrales ni porcentajes inventados.
- Estados, valores y explicaciones con roles distintos; títulos compactos, prompt limpio y eliminación de marcos/folios genéricos.
- Eliminación del texto de desarrollo en la ayuda concreta de tools y en el informe de sensores.

- Revisión común de tablas: separación de cabecera y datos, límites de registros, alineación numérica y conservación de fragmentos no tabulares. Resúmenes de monitores conservan información auxiliar y anuncian líneas omitidas por espacio.
- Selección de texto limitada a celdas seleccionadas, sin cambiar la geometría de cabeceras compactas ni activar una composición anterior al seleccionar.

- Autocompletado: la captura del usuario es la referencia visual más cercana a lo esperado, no una aceptación definitiva. Se conserva su diseño y se ajustan los controles DETALLE y ENTER / ACEPTAR, ESC / CANCELAR al área interior real del marco recortado (8% de recorte en sus esquinas); se respetan las cinco filas y el funcionamiento del teclado. El resto de los informes aún requiere revisión editorial. Corrección en fuente: 35711e9.

- Pestaña de metadatos (05) y referencia de evidencia (29): composición común a partir de campos explícitos de origen, fuente, ámbito o archivo de evidencia. Las etiquetas reservan su propia región y los valores largos refluyen fuera de la pestaña sin fingir enlaces, acciones o verificaciones. Proyección nativa con MetadataTab y roles de la paleta. Se aplica también al flujo de diagnósticos con conclusión. Fuente: 85efc70, cd3e038, ce4779e, 3d4307f, 431447f. No constituye aceptación visual ni certificación de las 36 muestras.

- Selector de paletas: Enter o Aceptar ejecuta únicamente la selección de una paleta válida en `config palette` / `sst-config palette` en una línea completa e independiente; el resto del autocompletado conserva su función de edición. Fuente: bb21870. Pendiente validación visual y operativa.

- Integración adicional de navegación Guide con el formatter común: filas activas, folio real de selección y reflujo de manuales sin truncar tokens. Registro de inspección únicamente con detalle abierto, conservación de propiedades largas y marcas de estado explícitas en tablas y monitores. Barras de actividad ETW basadas en intervalos observados. Transferencia dentro de dos filas reales; visibilidad de las formas nativas sobre fondo opaco y mapeo de superficies alternas a la paleta. Commits principales: 21ca424, 7c0c4a1, 0278d88, fcf021a, 783a3ff, 21756c1, ef4fbb4, 64bf888, 8b5a942. Compilación exclusiva separada de las pruebas y publicación: workflow compile-only.yml; no constituye aceptación visual ni liberación de la revisión.

Pendiente de aceptación: ejecutar el binario Windows bajo autorización y revisar todas las familias de salidas, todas las ayudas y las 18 paletas. La revisión de fuente no sustituye esa aceptación ni autoriza una publicación.

## Rechazo visual de blue.1 — capturas del usuario

No se acepta la composición mostrada. Eliminar la división inferida que atraviesa la segunda métrica; CPU y RAM en lectura proporcional lineal compacta con valor exacto. El anillo se activa únicamente ante una espera de comando real superior a 800 ms sin salida, en una fila libre, sin superponerse a transferencias ni a TUI. Las muestras del selector y del formulario config corresponden a los colores originales de la paleta seleccionada; no cambian el tema hasta la confirmación. Tabla de cuentas con columnas estables, comentario ausente explícito y sin doble encabezado. No utilizar divisores, agrupadores ni estados para cubrir una cuota de componentes. La corrección de fuente requiere compilación y posterior aceptación visual autorizada; quedan por revisar la codificación de ipconfig, la coherencia completa de config y las demás familias de salida.

## Revisión funcional posterior — blue.2

La compilación exclusiva 46318812854 detectó una importación DNS sin uso (corregida en 8272e8c); también se corrigió el dispatcher CSV (956e686). Segunda compilación exclusiva: https://github.com/glitchaka/sst-blueversion/actions/runs/46319142802. No constituye validación funcional ni publicación.

Bloqueo de reset integral TCP/IP: la documentación oficial de Microsoft describe `netsh int ip reset` como restablecimiento de parámetros TCP/IP y DHCP, con reinicio; también documenta la coexistencia de configuración de registro y NetIO. No se ha identificado una API pública documentada que reproduzca integralmente esta operación sin el ejecutable. Las APIs de IP Helper para direcciones, rutas e interfaces no prueban equivalencia. No sustituir el reset por limpieza de cachés, renovación DHCP, cambios de interfaz, una implementación parcial ni borrado de claves. No se ha ejecutado ninguna operación de restablecimiento. Referencias: https://learn.microsoft.com/en-us/troubleshoot/windows-server/networking/reset-tcp-ip-net-shell y https://learn.microsoft.com/en-us/troubleshoot/windows-server/networking/ip-default-gateway-settings-assigned-incorrectly.

## Corrección de presentación — 3 de diciembre

- Normalización central de CRLF y CRCRLF para informes humanos, sin alterar datos de máquina ni protocolos VT.
- Inspector compartido de registros con navegación, folio real y detalle íntegro; `sys events` utiliza la misma vista y conserva texto/XML explícito. Las tablas extensas elegibles se abren en el visor común sin llenar el historial.
- Diagnóstico de conflictos IPv4 con resumen de observaciones, diferenciación de ausencia de datos y ausencia de conflictos observados; JSON preservado.
- El flujo oficial incorpora capturas de eventos, detalle y conflictos. La captura automática no equivale a aceptación visual integral; pendiente confirmar el resultado de publicación de blue.3.

## Revisión editorial blue.5

La instrucción del usuario reserva el progreso segmentado a `upgrade`. La operación de transferencia transporta su finalidad explícita; una instalación/descarga ordinaria no recibe segmentos. Navegación, fila de tabla, atajo, proporción real, estados y medidas conservan roles independientes. Se añadieron capturas de las pantallas de cuentas, ayuda HTTP y Guide. La aceptación visual integral exige inspeccionar las salidas reales, no contar capturas ni aprobar únicamente la compilación.

## Integración catálogo / producción blue.6

La demo es el banco de componentes de producción, no una interfaz paralela. `ActiveRecord`, `OptionSelector`, `SuggestionRow` e `InputCaret` son compartidos directamente. El radial /20 se activa durante la carga real del módulo Guide y solo tras una espera prolongada; el anillo /8 conserva el procesamiento general. Se conectan el umbral explícito de pérdidas, el título compacto, la evidencia y el folio numérico. Se separan los marcadores de proporción e inspección para no colisionar. El progreso segmentado permanece reservado a upgrade. No se autoriza llenar informes con componentes sin datos o interacción que los justifiquen. La aceptación visual integral y la revisión de cada familia siguen pendientes.

## Correcciones visuales de blue.7

La jerarquía visual depende de escala, contraste y agrupación, no de multiplicar fondos. Referencias: https://www.nngroup.com/articles/visual-hierarchy-ux-definition/ y https://learn.microsoft.com/en-us/windows/apps/develop/ui/controls/auto-suggest-box . El monitor no pinta bandas en filas ordinarias; la selección de registro se distingue con un indicador de texto. Los manuales no usan selectores de menú. Las sugerencias conservan una lista compacta y acciones de teclado. El radial solo se activa durante carga real de módulo, sin pantalla alternativa. La composición del fondo se mantiene al perder foco; se conserva la opacidad enfocada, no se altera la isla. Unicode explícito en consultas wevtutil (https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/wevtutil). Revisión visual completa pendiente.
