# Decisiones técnicas

## D-01 Rama de trabajo
Todo el trabajo del encargo va en la rama local `autonomia/fases-0-6`, creada desde `69e33dc` (antes `ade418b`). No se hace push, fusión ni versión pública. `main` no se toca. Excepción, autorizada por el propietario: lo de D-31.

## D-02 Aislamiento de rutas
Todas las rutas pasan por `src/paths.rs`:
- en las pruebas, cada proceso usa su propia carpeta temporal;
- con `VEODARDENTAL_RAIZ`, todo va debajo de esa carpeta;
- `tools/aislado.sh` redirige además HOME y XDG.

Las capturas, mediciones y ensayos se lanzan siempre con `tools/aislado.sh`.

## D-03 Formato
El encargo cita `cargo fmt --all -- --check` como control. El repositorio no tenía configuración y el código no estaba formateado. Se adopta `rustfmt.toml` con `max_width = 250` y `use_small_heuristics = "Max"`, que es lo más parecido al estilo existente: de las configuraciones medidas, la que menos cambia.

Se aplica una sola vez en su propio commit (`a39ef41`), sin cambios de comportamiento: pasan las pruebas y clippy estricto.

## D-04 Encargo en el repositorio
La fase 0 pide conservar el encargo en el repositorio. `VEODARDENTAL_GOAL.md` se guarda tal como lo dejó el propietario, sin modificarlo, en un commit propio que cita su SHA-256. No se incluye ningún otro cambio ajeno.

## D-05 Verificador del objetivo
`cargo run --example verificar_objetivo` es un ejemplo de Cargo, así que no entra en el binario ni en los instaladores. Usa `serde_json` y `sha2`, que ya son dependencias.
- **Cobertura:** cada línea con requisitos de los apartados 2 a 9 del encargo debe empezar por el ancla de un requisito de `TAREAS.json`.
- **Tareas hechas:** deben tener evidencias registradas en `EVIDENCIAS.md`.
- **Tareas bloqueadas:** solo pueden ser externas, con los siete campos rellenos en `BLOQUEOS.md` y su preparación de ingeniería HECHA.
- **Sin `--progreso`:** falla mientras quede ingeniería pendiente.

## D-06 Importes
El modelo existente guarda los importes en `f64` y redondea al céntimo. Cambiar el formato de todos los datos sería una reescritura general con migración, y el encargo pide evitarla sin mediciones que lo justifiquen. Por eso:
- el código nuevo hace sus cálculos en céntimos enteros (`i64`) con redondeo explícito, mediante el tipo `Cents` de T-R7-1;
- las sumas existentes se auditan con pruebas de que cuadran al céntimo.

## D-07 Antigüedad de la lista oficial de medicamentos
Se avisa cuando la lista de la AEMPS cargada tiene más de 60 días (`nomenclator::STALE_DAYS`) o no tiene fecha legible. Es un umbral de mantenimiento, no una regla clínica, y es configurable en el código.

## D-08 Quién puede recetar
`Db::prescriber_problem` reconoce a quien no puede recetar por la especialidad del colaborador: higienista, auxiliar, protésico, recepción o administración. Además exige el nº de colegiado y que el colaborador esté de alta.
No se añade un campo nuevo: la especialidad ya existe y los datos guardados siguen valiendo sin migración.

## D-09 Banco en el servidor
Importar un extracto, conciliar a mano, deshacer y crear el gasto de un cargo pasan a ser operaciones `ChainOp`, como ya lo era la conciliación automática. En red las hace el servidor y en la carpeta compartida se hacen con el fichero bloqueado, siempre con los datos al día. Así, dos puestos no duplican un extracto ni concilian dos veces lo mismo. Usan el permiso «Gastos», el mismo que la conciliación automática.

## D-10 Deshacer una remesa cobrada por la conciliación
Si fue la conciliación la que marcó la remesa como cobrada, deshacerla la devuelve a «generada»:
- sus cobros se anulan con otro en negativo (`cancels`), sin borrarlos;
- las cuotas vuelven a pendientes.

Si ya estaba cobrada antes de conciliar, no se toca. Se prefiere esto a dejarla cobrada sin un abono del banco que lo respalde.

## D-11 Importes con un solo separador
`parse_money` toma como decimal el separador que va último cuando hay dos («1.234,56», «1,234.56»), y como miles el que se repite. Con uno solo que no se repite, sigue siendo el decimal, como antes («12,5», «94.25»).

«1.500» queda ambiguo y se lee como 1,5. Los bancos exportan con decimales, así que no se adivina por columna.

## D-12 Producción y comisión con mutuas
La producción que muestran los informes es lo que paga el paciente más lo que paga la mutua (el baremo de la tarifa).

La comisión de los colaboradores sigue siendo sobre lo que paga el paciente, que es como se calculaba: cambiarla sin más cambiaría lo que se paga a cada uno. Se añade a cada colaborador la opción «también sobre lo que paga la mutua», desmarcada por defecto, y la base se dice en la pantalla y en la liquidación impresa. Elegirla es cosa de la clínica.

## D-13 Fechas y zona horaria
Las fechas siguen siendo la hora local, sin zona, del ordenador que registra. Cambiarlas a UTC exigiría migrar todos los datos y no aporta nada mientras servidor y puestos estén en la misma zona.

Para que no pase sin notarse, el servidor dice su diferencia con UTC y el puesto avisa si es otra. El servidor en la nube (fase 6) debe configurarse con la zona horaria de la clínica.

## D-14 Envíos inciertos y reserva de correos
Un correo o un WhatsApp que salió y se cortó sin respuesta puede haber llegado. Reintentarlo solo podría mandarlo dos veces, y ninguno de los dos proveedores garantiza que un reenvío no se duplique. Por eso queda como «¿Llegó?» y lo decide recepción.

Para que dos puestos no envíen el mismo correo, el puesto los reserva antes con una marca aleatoria (`ChainOp::ClaimEmails`), en el servidor o con el fichero bloqueado. Una reserva sin resultado durante 30 minutos pasa a «¿Llegó?». No hace falta permiso especial: cualquier usuario puede generar y enviar los mensajes del día, como antes.

## D-15 Datos de salud y bajas en los mensajes
- **Datos de salud:** los comodines de alertas, tratamientos, pendientes y fecha de nacimiento valen en los documentos, pero se quitan de cualquier SMS, WhatsApp o correo (minimización).
- **Bajas:**
  - «BAJA» por WhatsApp quita ese canal al número que lo envía, no los demás.
  - La baja por finalidad se marca en la ficha.
  - Solo felicitaciones y seguimientos de presupuesto llevan el texto de baja: los recordatorios de cita y de revisión son de la atención del paciente.
- **Revisión pendiente:** la revisión jurídica de qué mensajes son comunicaciones comerciales (LSSI) queda para el responsable de protección de datos, con el resto de la fase 4.

## D-16 Revisión de los análisis con IA
Quien da por bueno un análisis con IA es un profesional colegiado, con el mismo criterio que para recetar (`collaborator_problem`). El servidor solo acepta su revisión, con su nombre.

El límite de análisis de pago al mes es de 20 por defecto: un uso normal de una clínica pequeña, con un gasto acotado. Se cambia en la configuración y es cosa de la clínica.

## D-17 Caducidad de los enlaces de documentos y presupuestos
Abren 30 días desde la última vez que la clínica los envía (copiar, enviar por correo o abrir el enlace cuenta como envío), o desde que se firman o se deciden. Un presupuesto pendiente abre además mientras está en plazo.

Reenviar un enlace sin firmar ni decidir lo renueva con el mismo código, así que el paciente no recibe varios enlaces distintos. Es un equilibrio entre dar tiempo al paciente y no dejar datos personales abiertos indefinidamente; el plazo se puede cambiar en `portal::LINK_DAYS`.

## D-18 Lo importado de otro programa no se factura ni se liquida otra vez
Los tratamientos hechos que llegan en una migración se facturaron (o no) y se liquidaron a la mutua en el programa anterior. VeodarDental no puede saber cuáles. Por eso quedan cerrados allí (`MedEntry::settled_elsewhere`):
- cuentan en el historial y en el saldo;
- no salen para facturar ni para liquidar.

Así no puede haber una factura ni una liquidación doble. Si un paciente pide la factura de un acto antiguo, se hace en el programa anterior, que se conserva en lectura. Los tratamientos pendientes, en cambio, se harán aquí y se facturan como cualquier otro.

## D-19 Dos personas no se unen por el NIF ni por el número de historia
Un paciente del origen se une a uno que ya estaba solo si la clínica lo decide (para todos o fila a fila) y además tienen el mismo nombre, con el mismo NIF o la misma fecha de nacimiento. Con solo el NIF igual, como un hijo con el de su madre o un error al teclear, se puede omitir o crear aparte, nunca unir. Un número de historia ocupado se cambia por otro libre, con aviso. Lo que no se decide no se importa y sale en el informe (por defecto, «No importarlo»).

## D-20 El ajuste de saldo es un apunte, no un cobro
Si la clínica pide que la deuda sea la del programa anterior, se apunta una vez por paciente un ajuste con la diferencia (código `MIGSALDO`, en positivo o en negativo). No es un cobro, porque no entra dinero, y no es un acto, porque no cuenta como producción ni comisión ni se factura (`MedEntry::is_act`).

No se ajusta a los pacientes unidos a uno que ya estaba: su saldo de aquí incluye lo que ya tenía. Se avisa de la diferencia.

Con hoja de saldos, quien no aparece en ella debe 0 en el programa anterior. Si la exportación solo trae a los deudores, el informe lo muestra antes de importar: los que tienen saldo a favor salen como pacientes que no cuadran.

## D-21 Rutas de red de los documentos importados
Un documento del programa anterior con ruta de otro ordenador (`\\servidor\…` y sus variantes) solo se importa si está dentro de la carpeta de documentos que la clínica indica como suya. Abrir esa ruta, o solo mirarla, hace que Windows conecte con ese servidor y le dé las credenciales del usuario. Una exportación manipulada podría así llevar las credenciales de la clínica a un servidor ajeno.

Las rutas locales se importan siempre, porque no salen del ordenador.

## D-22 Actualizaciones: primero el servidor, versión de datos igual y vuelta atrás segura
**Compatibilidad.** Se mide por la versión de los datos (`DATA_VERSION`), no por el número de versión del programa, porque es lo que decide si un puesto borraría campos al escribir.
- Un puesto con otra versión de los datos puede leer, pero no escribe.
- Lo suyo queda en la bandeja de su ordenador hasta que se actualiza.
- **Orden:** primero el servidor y después los puestos.

**Los datos no se tocan durante el cambio de programa.** Se completan cuando la versión nueva arranca de verdad, con su copia previa. Así, volver atrás tras un corte nunca necesita restaurar datos. Volver atrás a mano días después solo lo necesita si la versión nueva cambió la de los datos, y el programa lo dice.

**Firma de las versiones.** Va con Ed25519, con la clave pública en el programa y la privada fuera del repositorio. Hasta que exista (B-27), las versiones se instalan con su instalador.

## D-23 Versión 2 de los datos
**Contexto.** `DATA_VERSION` seguía en 1 desde el estado inicial, aunque este trabajo ha añadido campos. Desde T-F5-03 hay campos nuevos dentro de registros que ya existían (el plan de tratamiento en cada presupuesto, la fase de cada línea y la clase de tratamiento de los consentimientos). Un puesto con el programa anterior que editara uno de esos registros los borraría al guardarlo.

**Decisión.** La versión de los datos pasa a 2, con la regla de D-22:
- un puesto con otra versión lee, pero no escribe;
- primero se actualiza el servidor;
- al abrir datos de la versión 1 se hace antes una copia.

**Al pasar a la versión 2** (`Db::upgrade`): los consentimientos de siempre (extracción, implantes y endodoncia) reciben la clase de tratamiento que los pide. Las plantillas que la clínica haya cambiado no se tocan.

**Ampliación (T-F5-12).** La versión 2 aún no se ha publicado. Incluye también lo de las campañas:
- el consentimiento para promociones en la ficha (`Patient::marketing`);
- la clase de mensaje `Campana`;
- la lista `campaigns`.

Al pasar de la versión 1 a la 2 nadie tiene consentimiento para promociones: hay que darlo expresamente. Un programa de la versión 1 que abra estos datos no los entiende y los abre sin guardar, como cuando no se pueden leer (no escribe encima).

## D-24 Campañas: consentimiento propio, lista fija y atribución explícita
**Contexto.** La fase 5 pide campañas a grupos de pacientes con:
- consentimiento por finalidad;
- bajas, horario y límites;
- previsualización;
- resultados atribuibles con criterios explícitos.

Hasta ahora solo había consentimiento de protección de datos y de cada canal. Eso no basta para promociones.

**Decisión (`src/campanas.rs`):**
- **Consentimiento propio.** Una promoción solo le llega a quien la ha aceptado expresamente, con fecha (Filiación). Además hace falta el consentimiento de protección de datos y el del canal. La baja de las campañas es una clase de aviso más (`MsgKind::Campana`).
  - Las dos cosas se vuelven a mirar al pasar cada mensaje a la cola: una baja de última hora manda.
  - Al fusionar dos fichas, una baja dada en cualquiera de ellas sigue valiendo.
- **Lista fija al programar.** Lo que se previsualiza es lo que se programa. Quien da su consentimiento después no entra en esa campaña.
- **Sin envío directo.** La campaña solo pasa mensajes a la cola de Comunicaciones:
  - de lunes a viernes y en su horario;
  - con su límite diario;
  - sin otra campaña al mismo paciente en los días anteriores que diga.

  Desde la cola se envían como los demás. Cada mensaje lleva cómo darse de baja, en el idioma del paciente.
- **Quién.** La programa y la cancela Dirección; los demás perfiles solo hacen borradores. El servidor lo comprueba (`campanas::draft_only`).
  - Los mensajes de una campaña programada los pasa a la cola el servidor, con sus datos y su hora (`ChainOp::QueueCampaigns`, que cualquier puesto puede pedir). Sin servidor, lo hace el propio programa.
  - Así ningún puesto marca destinatarios, ni se salta a nadie, ni cambia la hora de envío.
  - Elegir por tratamiento usa datos de salud: solo lo ajusta un perfil clínico, y el texto del mensaje no puede llevar comodines de salud.
  - Si se puede elegir por tratamiento para promociones, y con qué texto de consentimiento, lo decide el DPO (`docs/revision_externa/dpo.md`).
- **Atribución.** Se cuenta una cita si cumple todo esto:
  - es del paciente;
  - no existía cuando se le pasó el mensaje a la cola (se guarda la lista de sus citas en ese momento);
  - no está anulada;
  - su fecha cae en el plazo de la campaña.

  Se dice también si acudió. La pantalla avisa de que es una asociación, no una prueba de que la cita se deba a la campaña.

## D-25 Grupos de clínicas: cada sociedad, su instalación; centros con permisos; el grupo, solo cifras
**Contexto.** La fase 6 pide grupos de clínicas: separación de pacientes, centros, sociedades, cajas, series y datos, y vistas consolidadas solo para usuarios autorizados. Hasta ahora una instalación tenía varios centros que compartían pacientes, historia y saldo, y cualquier usuario actuaba en todos. Las facturas llevan una sola cadena VERI*FACTU con el NIF de la clínica.

**Decisión:**
- **La sociedad es la frontera.** Cada sociedad (cada NIF) tiene su propia instalación: sus datos, su servidor, sus copias, su numeración y su cadena VERI*FACTU, y sus cajas.
  - Cada sociedad es responsable de los datos de sus pacientes, que no pasan a otra.
  - La cadena y la numeración de facturas van por obligado tributario: mezclar dos NIF en una instalación pondría en riesgo las dos cosas.
- **Dentro de una sociedad, centros con permisos.**
  - Los centros comparten pacientes, historia y saldo, como hasta ahora: el saldo necesita los cobros de todos los centros, y la historia, los tratamientos de todos.
  - Un usuario puede trabajar solo en unos centros (`User::centers`). El servidor no acepta de él citas, cajas, cobros, citas pedidas por internet ni huecos ofrecidos de otro centro (crearlos, cambiarlos, moverlos de un centro a otro o borrarlos), ni operaciones en otro centro. Tampoco le manda las cajas de los demás centros.
  - Si Dirección le cambia los centros o el perfil, su puesto recoge los datos enteros con lo que ve ahora.
  - En la pantalla, el selector de centro y los informes solo ofrecen sus centros, sin «Todos». Como los cobros y los tratamientos de toda la sociedad están en su puesto, esto es presentación, no una frontera de confidencialidad. Para separar datos de verdad, sociedades distintas.
- **La vista del grupo** junta el resumen de cada clínica (`grupo::Summary`): solo cifras por centro, con los cálculos de los informes.
  - Cada clínica lo da con una clave de grupo que crean y retiran Dirección. Se guarda solo su huella, y desde un puesto de otro perfil no se puede crear.
  - Va por la misma conexión TLS 1.3 de los puestos, solo con la huella del servidor ya conocida. La clave de grupo no abre nada más, y la de la clínica no abre el resumen.
  - El ordenador del grupo guarda los datos de conexión de cada clínica solo en ese ordenador, y la pestaña es para quien tiene permiso de informes.

**Alternativa descartada:** varias sociedades en una instalación, con un filtro de pacientes por sociedad en el servidor. Habría que separar en cada lista y en cada cálculo lo de cada NIF (cadena, numeración, cajas, remesas, copias). Un error en cualquiera de ellos mezclaría datos de dos responsables. Con instalaciones separadas no hay nada que mezclar.

**Pendiente:** un grupo real trabajando con datos conjuntos (T-F6-09X). Si el grupo necesita más cifras, se añaden al resumen y a la lista cerrada de campos de su prueba.

## D-26 Datáfono: preguntar, nunca reenviar; financiación: el paciente pagado por el total
**Contexto.** T-F6-03 pide adaptadores de datáfono y financiación con estados, conciliación, cancelación y recuperación, sin especificación de un proveedor concreto (B-19).

**Decisión:**
- **Datáfono** (`src/datafono.rs`, contrato en `docs/datafono.md`):
  - cada operación tiene una referencia única que el proveedor trata como una sola operación;
  - si se corta la conexión, la operación queda «sin respuesta» y se pregunta por su referencia, nunca se reenvía;
  - el cobro se apunta una sola vez, al aprobarse;
  - lo que diga el datáfono manda: una cancelada que sí se cobró pasa a aprobada, y una aprobada no vuelve atrás;
  - de la tarjeta, solo los cuatro últimos dígitos;
  - sin datáfono conectado, el adaptador manual pide el número de autorización del justificante.
- **Financiación** (`src/financiacion.rs`):
  - cuando la entidad paga, el paciente queda pagado por el total financiado, porque esa es su deuda con la clínica;
  - lo que se queda la entidad es un gasto de la clínica;
  - el ingreso del banco se concilia por lo recibido;
  - si el paciente desiste en el plazo legal después del pago, se apunta la devolución a la entidad y el paciente vuelve a deber el tratamiento;
  - las decisiones de financiación son de la entidad: el programa solo apunta lo que pasa.

**Pendiente:** la especificación, las credenciales de prueba y el contrato de un proveedor (T-F6-03X).

## D-27 Pedidos: cada paso en el servidor, la aprobación es de quien lleva los gastos y el envío automático necesita dos interruptores
**Contexto.** T-F6-05 pide pedidos por stock mínimo:
- con aprobación configurable;
- con unidades de compra, lotes y recepción;
- sin duplicados;
- sin automatizar un pedido real sin habilitarlo expresamente.

Hasta ahora el pedido se editaba y se recibía en el puesto. Dos puestos podían proponer o recibir lo mismo, y la mercancía entraba dos veces.

**Decisión (`src/compras.rs`):**
- **En el servidor (`ChainOp`):** proponer, confirmar, aprobar, enviado, recibir, cerrar y cancelar. Desde el puesto solo se edita un borrador.
  - La recepción nunca admite más de lo que falta.
  - La propuesta descuenta lo que ya está pedido.
- **Aprobación:** a partir del importe de `ClinicConfig::order_approval_from`, que nadie tiene puesto de entrada y solo cambia Dirección. La da quien tiene permiso de gastos, porque aprobar un pedido es gastar.
  - Cuentan juntos los pedidos al mismo proveedor que no pasaron por aprobación en los 30 días anteriores: partir un pedido en varios no la evita.
- **Unidades de compra:** el producto dice cuántas unidades trae su caja. La propuesta pide cajas enteras, y el almacén cuenta unidades.
- **Recepción en partes:** cada parte con sus lotes y caducidades, y lo que falta sigue «en pedido». Se cierra con lo recibido, y el gasto es por lo recibido.
- **Envío automático por correo:** solo con la clínica (`orders_auto_send`) y el proveedor (`Supplier::auto_send`) activados, que de entrada no lo están, y con el correo configurado. Si falla, el pedido sigue aprobado y se envía a mano.

## D-28 Almacenamiento: se mantiene (JSON con diario, una instalación por sociedad)
**Contexto.** T-F6-08 pide medir memoria, tiempos, tamaño y concurrencia con varias clínicas, y migrar a una base de datos solo con una necesidad demostrada. Hoy los datos son un fichero JSON cifrado con un diario de cambios (`local`, `sync`). El servidor los tiene en memoria registro a registro.

**Medido** (`tools/medir.sh`, `docs/autonomia/mediciones/v0.1.0.md`, ordenador de 16 núcleos):
- **Datos:** clínica sintética de 8 000 pacientes y 226,5 MB.
- **Guardar un cambio:** de 0,021 a 0,147 s, con el diario.
- **Abrir:** 1,1 s. **Cerrar** (fichero completo): 1,1 s.
- **Cambio enviado:** 4,5 KB, una cita y un cobro, contando cómo estaban y cómo quedan.
- **Entrada de un puesto de recepción:** 13 MB comprimida, preparada en 1,3 s.
- **Memoria:** unos 1,8 GB en el proceso de la medición con la clínica abierta. Con tres clínicas más abiertas a la vez, 1,1 GB más.
- **Concurrencia:** 8 puestos guardando 20 veces cada uno a la vez, con una mediana de 1 ms, un percentil 95 de 2 ms y ningún guardado perdido.

**Decisión: se mantiene el almacenamiento actual.**
- **Guardar:** el guardado de un cambio y la concurrencia van muy por debajo de lo que se nota al trabajar.
- **Abrir:** abrir una clínica grande (1 s) solo ocurre al arrancar.
- **Varias clínicas:** cada sociedad tiene su instalación (D-25), así que la memoria de un servidor es la de su clínica, no la del grupo.
- **Coste de cambiar:** una base de datos obligaría a reescribir la persistencia, el diario, la combinación entre puestos, las copias cifradas y la restauración, que hoy están probados. No hay una necesidad medida que lo justifique.

**Cuándo revisarla:** volver a medir con cada versión (`tools/medir.sh`) y replantearlo si una clínica real pasa de unos 600 MB de datos, si abrirla tarda más de 5 s o si la memoria del servidor no cabe en el ordenador de la clínica. El servidor de una clínica grande necesita unos 4 GB libres.

## D-29 Dinero exacto al céntimo en lo nuevo, sin tocar lo ya guardado
**Contexto.** Las pruebas de propiedades de T-R7-1 encontraron dos fallos:
- **Importe de una línea:** precio × unidades × (1 − descuento) en coma flotante salía un céntimo por debajo en el 3 % de los casos al azar. Por ejemplo, 27,45 € × 2 − 5 % = 52,155 €, que debe ser 52,16 € y salía 52,15 €. Afecta a tratamientos, líneas de presupuesto y bases de factura.
- **Cuotas:** con una entrada y muchas cuotas, la cuota normal se redondeaba hacia arriba y la última salía en negativo. Por ejemplo, 0,29 € en 58 cuotas.

Las facturas ya emitidas calculan su total al vuelo, y ese total entra en su huella VERI*FACTU. Corregir el cálculo para todo cambiaría las huellas y las cifras ya enviadas a la AEAT.

**Decisión:**
- **Marca `exact`** en tratamientos, líneas de presupuesto, líneas de factura y planes de cuotas. Lo guardado antes no la tiene y se calcula como siempre: sus importes, sus totales y la cadena de facturas no cambian.
- **Lo nuevo,** creado por esta versión, se calcula en enteros (`Cents::line` y `Cents::percent`):
  - el precio con hasta 4 decimales;
  - el descuento y el IVA en centésimas de punto;
  - el redondeo al céntimo, con las mitades lejos del cero.
- **Cuotas de los planes nuevos:** en céntimos, sin redondear hacia arriba, y la última completa el total. Ninguna sale negativa.
- **Lo que sale de otro registro lleva su marca.** Así, la factura de un tratamiento antiguo coincide con el tratamiento, y la rectificativa de una factura antigua, con la factura.
  - La factura y el presupuesto copian la marca de los tratamientos.
  - Al aceptar un presupuesto, el tratamiento copia la de su línea.
  - La rectificativa copia la de la factura.
- **Versión de los datos:** sigue siendo la 2. Esa versión aún no se ha publicado, y el campo nuevo tiene valor por defecto.

## D-30 La orden al laboratorio va de serie sin el nombre del paciente
**Contexto.** La revisión de minimización (T-R7-7) encontró que la orden de trabajo al laboratorio salía con el nombre completo del paciente. Iba en el documento, en el asunto y en el nombre del paquete, salvo que alguien marcara «Sin el nombre del paciente». Al laboratorio le basta con identificar el caso. La declaración de los productos a medida admite un seudónimo.

**Decisión:**
- Los trabajos nuevos se crean marcados: iniciales y número de historia.
- La clínica puede desmarcarlo en cada trabajo.
- Las alergias siguen yendo, porque hacen falta para elegir el material.
- Los trabajos ya guardados conservan lo que tenían.

**Consecuencia:** protección de datos por defecto (RGPD, artículo 25). Pruebas: `lab_order::tests::order_document_and_package` y `ui_tests::lab_order_sent_by_email_with_attachments`.

## D-31 Los commits, solo a nombre de jorgellb
**Contexto.** Los commits de la rama `autonomia/fases-0-6` llevaban la línea «Co-Authored-By: Claude Opus 5.5». El propietario no quiere colaboradores en los commits: solo `jorgellb <jorgellb@gmail.com>`.

**Decisión:**
- Se ha quitado esa línea de los mensajes de los 157 commits de la rama, con su permiso expreso. El contenido, los autores y las fechas son los mismos, y el árbol final es idéntico.
- Los identificadores de commit han cambiado. Los que citan `PROGRESO.md`, `EVIDENCIAS.md`, `ENTREGA.md` y estas decisiones se han puesto al día. `docs_tests::tests::every_task_row_cites_its_evidence_and_commit_and_the_battery_is_recorded` comprueba que existen.
- El historial anterior se conserva en la rama local `respaldo/fases-0-6-con-coautores`, que no se sube a ningún sitio.
- Los commits nuevos van sin coautores.
- Después, también con su permiso, se ha quitado de los 36 commits de `main`, anteriores a este encargo. `ade418b` es hoy `69e33dc`, con el mismo contenido. La rama cuelga de ella y sus identificadores han vuelto a cambiar. Los documentos citan los nuevos, salvo dos sitios: el encargo (`VEODARDENTAL_GOAL.md`, que no se modifica) y el texto de su requisito en `TAREAS.json`, que cita `ade418b` tal cual. Copias locales: `respaldo/main-dental-con-coautores` y `respaldo/fases-0-6-antes-de-limpiar-main`.
- Con su permiso expreso, `main` y la rama se suben a un repositorio privado de GitHub (`jorgellb/veodardental`). El objetivo es lanzar el flujo «Instaladores» y probar en Windows y macOS (B-24). No se fusiona ni se publica ninguna versión.

## D-32 Dirección recupera la contraseña con un código o desde el ordenador de los datos
**Contexto.** Una clínica escribió que Dirección no reconocía su contraseña y no tenía forma de cambiarla. Lo más probable es que siguiera con la inicial, porque «Ahora no» la dejaba así sin decirlo. A los demás usuarios les asigna otra Dirección, pero a Dirección nadie.

**Decisión:**
- Al elegir su contraseña, Dirección recibe un código de recuperación de 80 bits al azar. Solo se guarda su huella (PBKDF2, como la contraseña). Sirve una vez y da el siguiente.
- El código dura lo que la contraseña con la que se creó: al cambiarla se da otro. Con la inicial no se puede crear, para que quien entre antes que Dirección no se quede con uno.
- El código no salta el código del móvil ni da más intentos para adivinarlo, y no reactiva a un usuario desactivado.
- Los fallos con el código no bloquean: con 80 bits no hace falta, y así nadie deja a Dirección sin recuperación a base de fallar. En red cuentan para el límite de 30 entradas por minuto y ordenador, y se apuntan en el registro de accesos.
- Sin el código, `--restablecer-direccion` en el ordenador que guarda los datos, con el programa cerrado. No hay ninguna vía por red para hacerlo. También cierra las sesiones de los puestos.
- La pantalla de entrada enseña esa orden. No abre nada nuevo: quien puede ejecutarla ya puede leer y cambiar los ficheros de datos. Queda apuntada en el registro de accesos.
- No cambia la versión de los datos: los campos nuevos son opcionales. Un programa anterior que guarde esos datos pierde el código, y hay que crear otro.

**Consecuencia:** quien use la sesión del sistema del ordenador de los datos puede restablecer Dirección. La guía de instalación pide protegerla con contraseña.

## D-33 Lo que no se ha podido abrir no se pisa nunca
**Contexto.** Cuando los datos de la clínica no se pueden abrir (dañados, cifrados sin su clave, de una versión más nueva), el programa enseña los de ejemplo. Una revisión de la 0.2.2 encontró tres sitios donde esos datos de ejemplo podían acabar en el lugar de los buenos: al hacer de servidor el ordenador, al cifrar los datos y al restaurar una copia, que además no quedaba guardada.

**Decisión:**
- `App::unopened` dice si lo que se ve no son los datos de la clínica. En ese estado no se guarda, no se cifra, no se hacen copias y el ordenador no puede pasar a ser servidor.
- Solo «no existe el fichero» es empezar de cero. Cualquier otro error de lectura es un error.
- Restaurar una copia es la salida: aparta los ficheros que hay con otro nombre, sin borrarlos, y a partir de ahí guarda.
- Una ventana que soltó los datos para el servidor solo los vuelve a abrir si los tenía, y leyéndolos del disco.
- Al cerrar, si lo pendiente no se puede guardar, se pregunta antes de perderlo.

**Consecuencia:** pruebas en `local::tests`, `shared::tests::a_file_that_cannot_be_read_is_not_replaced` y el ensayo `ui_tests::damaged_data_is_recovered_from_a_backup`, que se ejecuta aparte.

## D-34 Las imágenes de cada ficha, sin mezclarse con las de otra
**Contexto.** La 0.2.5 copia a la carpeta del paciente las imágenes que se añaden a mano (antes solo se apuntaba su ruta, y se perdían al sacar el USB). Esa carpeta lleva el número de historia, y lo que hay en ella entra solo en la ficha. Una revisión encontró tres caminos por los que una imagen podía acabar en la ficha de otra persona.

**Decisión:**
- La carpeta de un paciente de ejemplo se llama `ejemplo-N`, no `N`: la clínica real empieza por los mismos números.
- Un número de historia cuya carpeta ya tiene imágenes no se vuelve a dar.
- Lo que se quita de una galería se aparta en `.quitadas`, dentro de la carpeta del paciente, sin borrarlo. Si está en la carpeta de un aparato, se apunta para que no vuelva a entrar.
- Con varios puestos, lo que ya está en una carpeta de red se queda donde está. Lo demás se copia a ese ordenador y el programa avisa de que solo se verá en él.

**Consecuencia:** pruebas en `elegir::tests` y `ui_tests_mejoras`. Desde D-37, el servidor las reparte y todos los puestos las ven sin una carpeta compartida.

## D-35 La declaración responsable la suscribe Veodar S.L., no el programa
**Sustituida por D-44:** sin emisión de facturas se ha retirado del programa.

**Contexto.** El Reglamento (Real Decreto 1007/2023, art. 13) exige una declaración responsable de quien produce el sistema, visible en él y en cada versión. Es un compromiso legal de la empresa.

**Decisión:**
- El programa la lleva redactada, con el contenido y el orden de la Orden HAC/1177/2024, art. 15, y marcada como borrador sin suscribir.
- Solo deja de ser borrador al rellenar `SIGNED` en `src/declaracion.rs` con quién, cuándo y dónde. Una prueba comprueba que lo suscrito sea para la versión que se compila.

**Consecuencia:** hasta que Veodar S.L. la suscriba, no vale como declaración.

## D-36 La copia de las imágenes: cifrada fuera, y sin borrar nada
**Contexto.** Las copias llevaban los datos, pero no las radiografías, las fotos ni los adjuntos: si se estropeaba el disco, se perdían.

**Decisión:**
- Cada día, y al pulsar «Hacer copia ahora», se copia solo lo nuevo o cambiado, en `imagenes_copia`.
- En el mismo ordenador es un enlace al mismo fichero: no ocupa más y protege de borrarlo, no de que falle el disco ni de que otro programa lo reescriba en su sitio. Lo que está en otro disco no se puede enlazar y no se copia, para no llenar este: solo va en la segunda copia, y la pantalla lo dice.
- A la segunda copia (USB o nube) solo van si hay contraseña de las copias, y siempre cifradas, también los nombres. Sin contraseña no se mandan y la pantalla lo avisa: son datos de salud.
- De la copia no se borra nada. Si una imagen cambia, se guardan también las de antes, hasta nueve.
- Recuperar trae solo lo que falta: no toca lo que ya hay, ni devuelve a una ficha lo que se quitó de ella.
- La ventana y el servidor de un ordenador no copian a la vez en la misma carpeta: el segundo espera.
- Con los datos en una carpeta compartida, cada ordenador copia lo suyo en su subcarpeta: la misma ruta puede ser otra imagen. Lo común lo copia uno.
- En red solo se copian las imágenes de fuera de la carpeta que añadió ese ordenador. Las de un NAS quedan fuera: su copia es aparte, y la guía lo dice.
- Fuera de la carpeta de copias de este ordenador, lo que no esté cifrado no se recupera: lo ha podido poner cualquiera que llegue a la nube o al USB.

**Consecuencia:** la carpeta de la segunda copia solo crece. Pruebas en `copia_imagenes::tests` y `ui_tests_mejoras::missing_images_come_back_from_the_copies_screen`.

## D-37 Las imágenes se reparten por su huella, no por su ruta
**Contexto.** Cada imagen guardaba la ruta del ordenador en el que se añadió. En otro puesto no se veía o, peor, esa misma ruta podía ser la imagen de otro paciente.

**Decisión:**
- Cada imagen lleva la huella (SHA-256) de su contenido. Un puesto enseña un fichero solo si es el de esa huella, si lo añadió él o si su ruta es una dirección de red.
- El servidor solo da lo que ha recibido, lo que añadió él y lo de su carpeta de imágenes. La ruta de una ficha la escribe un puesto: el servidor no la abre, porque podría ser otro fichero o la dirección de otro equipo.
- Un puesto solo manda imágenes y documentos de los de la galería, nunca la configuración, los datos ni las copias. Antes de compartir las de antes, la pantalla enseña de qué carpetas salen.
- El puesto que la añade la manda al servidor y los demás se la piden. Solo la reciben quienes pueden ver imágenes.
- Las de antes no llevan huella: se comparten una vez, con un botón, desde el ordenador en el que se añadieron.
- El campo va dentro de cada imagen y no aparece si está vacío: los puestos con la 0.2.2 siguen entrando, aunque no reparten.
- En una carpeta compartida de Windows van sin cifrar, como ya iban las que se ponían en ella.

**Consecuencia:** pruebas en `compartidas::tests` y `server::tests::an_image_added_in_one_station_reaches_the_others`.

## D-38 La llegada con el móvil no dice quién tiene cita
**Contexto.** El paciente lee un QR en el mostrador y escribe su móvil y su fecha de nacimiento. La página está en internet: no puede servir para averiguar si alguien es paciente o está hoy en la clínica.

**Decisión:**
- Contesta lo mismo se encuentre la cita o no, y pide avisar en el mostrador si tarda.
- El cartel lleva un código secreto que se puede cambiar. Cinco intentos por móvil cada media hora, contando también los buenos.
- Solo marca la cita de hoy, desde 90 minutos antes hasta 60 después, y una sola vez.
- Apagada de serie.

**Consecuencia:** quien se equivoca al escribir no recibe un aviso claro. Pruebas en `llegada::tests` y `ui_tests_mejoras::a_patient_who_scans_the_code_goes_to_the_waiting_room`.

## D-39 La papelera la lleva quien guarda los datos
**Contexto.** Una cita o un presupuesto borrados por error no se podían recuperar sin restaurar una copia entera.

**Decisión:**
- Se llena al guardar, mirando qué registros han desaparecido: da igual desde qué pantalla o puesto se borre.
- Va en su propio fichero, cifrado como los datos, durante 30 días. Los datos no cambian de versión.
- Cada usuario ve y recupera solo lo de las pantallas a las que entra, con el mismo filtro de campos que los datos.
- Al restaurar una copia antigua no se vuelve a dar un número que use algo de la papelera: acabaría en la ficha de otro paciente.
- Más de 40 registros de una vez no pasan por ella: eso es vaciar la clínica o restaurar, que ya dejan una copia.

**Consecuencia:** pruebas en `papelera::tests` y `server::tests::what_a_station_deletes_can_be_recovered_from_another`.

## D-40 Las llamadas apuntadas son tareas ya hechas
**Contexto.** «A quién llamar» necesita guardar en qué quedó cada llamada. Una lista nueva en los datos, o un valor nuevo en una de las que ya hay, rompería las redes con puestos anteriores.

**Decisión:**
- Cada llamada es una tarea hecha con un campo más (`Task::call`), que no aparece en las demás tareas. Los datos no cambian de versión y un programa anterior ve una tarea hecha.
- Un paciente sale una vez, con todos sus motivos. Las revisiones y las faltas no llevan importe: el programa no lo sabe y no se inventa.
- No sale quien está de baja o tiene los datos limitados o bloqueados. Por un presupuesto, tampoco quien viene en los siete días siguientes.
- Sin permiso de economía solo se ven revisiones y faltas. Lo ya apuntado sobre un presupuesto tampoco se ve ni se puede deshacer.
- «No le interesa» rechaza el presupuesto pendiente, pero no toca uno ya aceptado: eso lo decide la clínica.
- **Lo recuperado** sigue un criterio que se lee en la pantalla. Solo cuentan las llamadas contestadas, las citas que no tenía antes de llamarle y una vez cada presupuesto. Es una asociación, no una prueba.
- En Inicio, un solo aviso («pacientes por llamar») en lugar de los de revisiones vencidas y aceptados sin cita.

**Consecuencia:** hace falta que el servidor tenga la 0.2.5; con uno anterior, la llamada se guarda como tarea hecha y el paciente vuelve a salir. Pruebas en `llamar::tests` y `ui_tests_mejoras`.

## D-41 Encontrar el servidor no es confiar en él
**Contexto.** Para conectar un puesto había que escribir una dirección como 192.168.1.10:8899. Buscarla en la red es cómodo, pero en una red puede contestar cualquiera.

**Decisión:**
- El puesto pregunta a la red local (UDP 8899) y el servidor dice el nombre del ordenador, el puerto y su huella. Nunca la clave ni el nombre de la clínica.
- La respuesta solo rellena la dirección. La clave se sigue escribiendo, y el servidor tiene que demostrar que la sabe antes de que el puesto le mande nada.
- En «Sin conexión» solo se sigue al servidor que demuestre tener la huella conocida. Si no, todo queda como estaba y no se ofrece confiar en otra.
- El servidor solo contesta a direcciones de red local, con un máximo por segundo y nunca más largo que la pregunta, para que no sirva contra otros.
- Si no puede abrir ese puerto, el servidor arranca igual y la dirección se escribe a mano.

**Consecuencia:** no cruza una VPN ni llega a la nube. Pruebas en `encontrar::tests` y `ui_tests_mejoras::a_station_follows_its_server_to_a_new_address_and_no_other`.

## D-42 «Que me ayude Veodar» no envía nada
**Contexto.** El programa es gratis y Veodar cobra la instalación, la migración, el servidor y el soporte, pero en las pantallas donde hacen falta no se decía.

**Decisión:** un botón en la puesta en marcha, en importar, en la red y en la ayuda. Abre un mensaje ya escrito que la persona completa, y lo manda ella desde su correo a info@veodar.com (confirmado por Jorge el 01/01/2027). Lleva la versión, el sistema y el nombre de la clínica si ya lo ha puesto; nada de pacientes. Dice que ese trabajo se paga y que el precio va antes por escrito.

**Consecuencia:** el programa no sabe si se ha enviado. Pruebas en `pedir_ayuda::tests` y `ui_tests_mejoras::help_from_veodar_is_offered_where_it_is_hard`.

## D-43 El perfil de higienista puede aceptar y cambiar los presupuestos que crea
**Contexto.** Ese perfil no ve la economía, pero crea presupuestos desde el odontograma, y en la ventana que se abre puede cambiar los precios o aceptarlos. El servidor no lo impide.

**Decisión (Jorge, 01/01/2027):** no se limita.

**Consecuencia:** el servidor acepta de ese perfil cambios en cualquier presupuesto. Las llamadas sobre presupuestos siguen siendo solo de quien ve la economía (D-40).

## D-44 El programa no hace facturas: las hace la gestoría
**Contexto.** Un programa que hace facturas tiene que cumplir el Reglamento de los sistemas de facturación (Real Decreto 1007/2023), y su declaración responsable es de quien lo produce: no puede firmarla la gestoría. El usuario decidió el 01/01/2027 que las facturas las haga la gestoría de cada clínica.

**Decisión:**
- Se quita de verdad, no con un botón para apagarlo: un programa que puede hacer facturas sigue siendo un sistema de facturación. Fuera también la rectificación, VERI*FACTU, TicketBAI y la declaración.
- El servidor rechaza las que pida un puesto con una versión anterior, y que se cambien o se borren las que hay. Solo se borran al vaciar la clínica o al restaurar una copia. Si la AEAT ya tiene alguna en real (la factura o su anulación), ninguna se borra ni se cambia, y restaurar solo añade las que falten. Restaurar es cosa de Dirección y queda apuntado.
- La respuesta de la AEAT a lo pendiente se acepta de cualquier perfil, porque la 0.2.3 envía con quien haya entrado, y es definitiva: nadie la devuelve a pendiente. Solo si la clínica enviaba, con un estado de los que existen y la hora del envío, y el servidor apunta quién la trajo y desde qué puesto. Los ajustes de VERI*FACTU solo los cambia Dirección, sin salir del envío real si ya consta alguna; otro perfil solo apunta qué ordenador envía, si no hay ninguno.
- Las facturas hechas se conservan: se ven, se exportan, se saca una copia marcada como tal y se comprueba su cadena. Los datos no cambian de versión.
- Para la gestoría, un listado por fechas: sin número, sin totales por paciente y sin la palabra «prefactura». Dice que no es una factura ni un borrador.
- Lo que ya estaba en una factura de antes va señalado, para no hacerla dos veces. Lo que una mutua rechaza solo cuenta al liquidarlo otra vez.
- El nombre del tratamiento es un dato de salud: se puede quitar.
- No se dan plazos ni criterios fiscales en el programa: se pide acordarlos con la gestoría.
- Las facturas que se enviaban a la AEAT y no constan allí se avisan en Inicio hasta que Dirección dice que lo ha hablado.
- El ajuste local con la ruta y la contraseña del certificado de la AEAT se borra al abrir el programa. El certificado no se toca.

**Consecuencia:** en red, se actualiza antes el servidor. Quien tuviera el envío activado debe terminarlo antes de actualizar. Falta la confirmación de un asesor fiscal (B-06). Pruebas en `gestoria::tests`, `verifactu::tests`, `server::tests` y `ui_tests_mejoras`.

## D-45 A la gestoría se le manda un fichero para su programa
**Contexto.** El usuario pidió el 01/01/2027 que la parte de facturación deje todo preparado para la asesoría: se elige su programa, sale un fichero compatible y ella emite las facturas.

**Decisión:**
- Los tratamientos salen como albaranes sin número de factura, uno por paciente, día y centro. El número de la factura y la factura son de la gestoría.
- Solo hay formato propio para los programas que lo tienen publicado: FactuSol, Sage 50, Holded, FacturaDirecta y FacturaScripts o Factura.city. Para los demás, un Excel con cada dato en su columna: no se inventan columnas.
- Cada tratamiento sale una vez. El envío lo hace el servidor, que pone la marca en el propio tratamiento (envío, albarán, importe y fecha). Ningún puesto la pone, la cambia ni la quita, y solo Dirección puede borrar un tratamiento enviado (al vaciar la clínica o al restaurar).
- Antes de marcar nada se ensaya el fichero: si no cabe en lo que admite ese programa, se dice y no se envía.
- El mismo envío se puede sacar otra vez, también para otro programa, con los números y los importes de entonces.
- Lo que cambia después de enviarlo se avisa hasta que alguien dice que se lo ha contado a la gestoría. No se rectifica nada desde aquí.
- El programa de la gestoría y sus códigos los cambia Dirección. El envío lo hace quien ve todos los centros.
- Lo que pagan las mutuas no va en el envío: sigue en el listado del mes, que se conserva.
- Los datos no cambian de versión: son dos campos opcionales. Un puesto con la 0.2.3 no los conoce y el servidor los conserva.

**Consecuencia:** los formatos siguen la guía de cada programa, pero falta importarlos dentro de ellos. Que un envío así no sea un documento preparatorio que tenga que registrar este programa lo confirma un asesor fiscal (B-06).

## D-46 Para cualquier otro programa, su propia plantilla
**Contexto.** El usuario dijo el 01/01/2027 que las gestorías pueden usar varios programas. Con formato propio hay cinco. El Excel general solo sirve a los que dejan decir qué es cada columna al importar; muchos piden su plantilla.

**Decisión:**
- Se carga una vez la plantilla que da ese programa (Excel o CSV) y los envíos salen con sus títulos, su orden y lo que tenga encima. En un CSV se respetan también el separador, los decimales, las fechas y los acentos. Así no se inventan columnas de programas sin especificación pública (B-11).
- Qué va en cada columna se propone por su título y lo revisa Dirección, con el ejemplo al lado. Ante la duda, queda vacía. Las que la plantilla marca con un asterisco y van vacías se avisan.
- Sin la fecha, de quién es, el concepto y el importe, no se envía.
- El número de la factura sigue siendo de la gestoría: en una columna que se llame así no se puede poner el del albarán. Si la plantilla es de facturas y dice solo «Número», no se propone nada.
- De la plantilla se guardan los títulos y las filas de encima, no las de ejemplo ni el fichero. El Excel que sale no conserva sus colores ni sus otras hojas.
- Los datos no cambian de versión: es un campo opcional de los ajustes de la gestoría.

**Consecuencia:** sirve con los programas que importan albaranes desde un Excel o un CSV de una sola hoja, con una fila por línea. No sirve con los que piden la cabecera y las líneas en hojas distintas ni con los formatos contables (SUENLACE.DAT de A3).
