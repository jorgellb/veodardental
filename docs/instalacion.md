# Lista de instalación

Para instalar VeodarDental en una clínica: un ordenador hace de servidor y los demás son puestos. Entre «» va lo que se ve en pantalla.

## Antes de empezar
- [ ] **Sistema:** Windows 10 u 11, macOS 11 o posterior, o Linux: `.deb` (Debian, Ubuntu, Mint), `.rpm` (Fedora, Red Hat, Rocky, Alma, openSUSE), `.pkg.tar.zst` (Arch, Manjaro), AppImage o el `.tar.gz` portable (cualquier distribución; `./instalar.sh`). Desde Red Hat 8, Debian 10 o Ubuntu 20.04.
- [ ] **Disco cifrado en todos los ordenadores:** BitLocker, FileVault o LUKS. Los datos de salud están en el disco, y el programa lo comprueba en «Puesta en marcha».
- [ ] **Red local:** el servidor tiene una dirección fija o un nombre que los puestos encuentran.
- [ ] **Instaladores sin firmar.** Los instaladores todavía no van firmados: Windows y macOS avisarán al abrirlos.
  - Compruebe que vienen de la versión publicada del repositorio y que su `FIRMA-<sistema>.txt` dice lo que esperaba.
  - No desactive las protecciones del sistema para quitar el aviso.

## 1. El servidor
- [ ] Instale el programa con su instalador.
- [ ] Abra el programa y entre con el usuario de Dirección. La contraseña inicial de todos los usuarios es 0000.
- [ ] Elija la contraseña de Dirección y pulse «Guardar». Con «Ahora no» sigue siendo 0000.
- [ ] Apunte en papel el «Código de recuperación» que aparece y guárdelo fuera del ordenador. Es la forma de volver a entrar si se olvida la contraseña de Dirección. Cada vez que se cambie esa contraseña, el programa da otro código y el anterior deja de valer.
- [ ] La primera vez el programa pregunta «¿Cómo quiere empezar?»:
  - «Conocer el programa con los datos de ejemplo», para probarlo. Después se empieza de verdad desde «Puesta en marcha».
  - «Empezar con mi clínica»: quita los datos de ejemplo y pone los suyos.
  - «Empezar y traer mis datos de otro programa»: lo mismo, y abre la importación.
- [ ] Configuración › «Trabajo en red» › «Hacer de este ordenador el servidor».
  - También se puede arrancar solo el servidor: `veodardental --servidor`. En un servidor Linux propio o alquilado (en la nube), consulte antes a soporte.
  - El programa pide cerrarlo y volver a abrirlo. Al volver a entrar, en el mismo sitio están la dirección, la **clave de la clínica** y la **huella**: apúntelas (la huella la verán los puestos).
  - Si el sistema pregunta si deja que VeodarDental use la red, acepte. Si no preguntó y los puestos no conectan, permita el puerto 8899 (TCP y UDP) en el cortafuegos del servidor.
- [ ] Compruebe que abre los datos: `veodardental --comprobar` debe decir la versión, la versión de los datos y cuántos pacientes hay, y terminar con código 0.

## 2. Cada puesto
- [ ] Instale el programa.
- [ ] Al entrar por primera vez, «Conectar este ordenador con el principal de la clínica». O más tarde, Configuración › «Trabajo en red» › «🔍 Buscar el ordenador principal».
- [ ] Cuando lo encuentre, escriba la clave de la clínica y pulse «Conectar este puesto».
  - Si no aparece: el servidor tiene que estar encendido, con la versión 0.2.5 o posterior y en la misma red, y su cortafuegos tiene que dejar pasar el puerto 8899 (TCP y UDP). Por una VPN o en la nube no se encuentra solo: escriba la dirección.
  - Para mirarlo desde una terminal: `veodardental --buscar-servidor`.
- [ ] El puesto también pide cerrar y volver a abrir el programa.
- [ ] Si más adelante el servidor cambia de dirección, el puesto lo dirá al abrirse: pulse «🔍 Buscar el servidor en la red». Si no lo encuentra, escríbala en «El servidor tiene otra dirección u otra clave».
- [ ] Compruebe que la huella que enseña el puesto es la del servidor. Si alguna vez cambia sin haber reinstalado el servidor, avise: alguien podría hacerse pasar por él.
- [ ] Si reinstala el servidor y cambian a la vez la huella y la clave, cada puesto pide también la clave que tenía antes: guárdela hasta haberlos pasado todos. Sin ella, hay que borrar `puesto.json` de la carpeta de ajustes del programa en ese ordenador y conectarlo de nuevo.
- [ ] Entre con cada usuario y compruebe que ve lo que le toca («Usuarios y permisos»).

## 3. Copias de seguridad (en el servidor)
- [ ] «Copias de seguridad»:
  - [ ] Elija la carpeta de la segunda copia (disco USB o carpeta en la nube).
  - [ ] «Cifrar la segunda copia», con una contraseña que se apunta y se guarda fuera del ordenador.
  - [ ] «Guardar la clave de recuperación» en otro sitio, nunca junto a las copias (el programa no lo deja).
  - [ ] «Hacer copia ahora».
  - [ ] «Ensayo de restauración de la última copia»: todas las comprobaciones en verde.
  - [ ] **Las radiografías, las fotos y los demás ficheros** se copian solos cada día, pero a la segunda copia solo van si hay contraseña de las copias. Compruebe que la línea de las imágenes está en verde.
  - [ ] Con varios ordenadores, en los que ya tenían imágenes de antes, pulse una vez «Compartir las imágenes de este ordenador», en «Imágenes y enlaces»: así se ven en todos y entran en la copia del servidor.

## 4. Datos de la clínica
- [ ] **Antes de meter nada suyo**, en «Puesta en marcha», «Empezar con la clínica vacía…» quita los pacientes y los datos de ejemplo. Quita **todos** los pacientes: no lo pulse después de importar o de empezar a trabajar.
- [ ] Siga la lista de «Puesta en marcha»: datos de la clínica, profesionales, gabinetes, tarifas, gestoría y comunicaciones.
- [ ] En «Datos de la clínica», ponga el logo (sale en lo que se imprime) y quite del menú lo que no se use.
- [ ] Si quiere que los pacientes avisen de que han llegado, marque «Avisar de la llegada con el móvil» en «Cita online» e imprima el «Cartel de la llegada». Necesita la página publicada en internet.
- [ ] Si quiere saber cuándo hay otra versión, marque «Avisar cuando haya una versión nueva» en la ayuda, en «Acerca de». Pregunta una vez al día a la página donde se publica el programa, sin enviar datos de la clínica, y no instala nada solo.
- [ ] Si viene de otro programa, en Configuración › «Importar datos»:
  1. «Migración completa desde otro programa».
  2. «Simulacro (no cambia nada)» y revisión del informe.
  3. «Importar lo del simulacro».

## 5. Las facturas, con la gestoría
VeodarDental no hace facturas: las hace la gestoría de la clínica.
- [ ] Hable con ella antes de empezar: cada cuánto lo necesita (las facturas tienen plazo), cómo se lo manda y si quiere el nombre de cada tratamiento, que es un dato de salud.
- [ ] Pregúntele qué programa usa y elíjalo en «Gestoría», «Enviar a la gestoría». Hay formato para FactuSol, Sage 50, Holded, FacturaDirecta y FacturaScripts o Factura.city.
- [ ] Si usa otro programa:
  1. Pídale la plantilla, en Excel o CSV, con la que ese programa importa albaranes.
  2. Elija «Otro programa, con su plantilla» y cárguela con «📂 Elegir…». Se hace una vez.
  3. Revise qué va en cada columna: al lado sale el dato de la primera fila. Para un código que es siempre el mismo (una serie, un artículo), elija «Siempre lo mismo…» y escríbalo. El número de la factura déjelo vacío: lo pone la gestoría.
  4. Si ese programa no tiene plantilla, «Otro programa (Excel)» da un Excel con cada dato en su columna.
- [ ] Si la pantalla pide códigos («Pida a su gestoría»), los da ella: tienen que existir en su programa.
- [ ] Antes del primer envío de verdad, que importe uno **en una empresa de prueba** y compruebe el número de albaranes y el total, que están en «LEEME.txt». Estos formatos siguen la guía publicada de cada programa, pero no se han probado dentro de ellos.
- [ ] Marque el paso «Las facturas, con su gestoría» en «Puesta en marcha».
- [ ] Si la clínica hizo facturas con una versión anterior, siguen en «Gestoría» › «Facturas anteriores». Si alguna no consta en la AEAT, el programa lo avisa en Inicio: dígaselo a la gestoría.

## 6. Comprobación final
- [ ] Desde un puesto: «Nueva cita», «Guardar cita», «Registrar cobro» y «Cerrar caja con este arqueo». Lo que tardan queda en las «Medidas del piloto».
- [ ] Desconecte un momento el servidor. El puesto avisa, y lo que no pudo enviar se guarda en su bandeja y se envía al volver.
- [ ] Anote en el registro de instalación: fecha, versión, ordenadores, quién hizo cada paso y la huella del servidor.

## Dirección ha olvidado la contraseña
No reinstale el programa ni borre nada: los datos de la clínica siguen ahí. A los demás usuarios les asigna otra contraseña Dirección, en Configuración › Usuarios › «Asignar contraseña».

1. **Pruebe con 0000.** Si la entrada dice que Dirección «todavía tiene la contraseña inicial», nunca llegó a cambiarse. Tras varios fallos hay que esperar los minutos que indica el aviso: mientras tanto tampoco vale la contraseña buena.
2. **Con el código de recuperación:** en la entrada, elija Dirección y pulse «¿Ha olvidado la contraseña?». Escriba el código y la contraseña nueva, y pulse «Cambiar la contraseña». El programa le da otro código: apúntelo, porque el anterior ya no vale.
3. **Sin el código:** en el ordenador que guarda los datos (en red, el servidor), con el mismo usuario del sistema con el que se abre VeodarDental.
   1. En la entrada, «¿Ha olvidado la contraseña?» › «No tengo el código» enseña la orden de ese ordenador, con «Copiar la orden». Cierre VeodarDental. Si ese ordenador es el servidor de la clínica, párelo también: la misma orden de abajo, con `--parar-servidor`.
   2. Ejecute el programa con la opción `--restablecer-direccion`:
      - **Windows:** pulse Windows+R, pegue la orden copiada y acepte. El programa se abre y la entrada dice si se ha restablecido.
      - **macOS**, en la app Terminal: `/Applications/VeodarDental.app/Contents/MacOS/veodardental --restablecer-direccion`
      - **Linux**, en una terminal: `veodardental --restablecer-direccion`
   3. Entre en Dirección con 0000, elija una contraseña nueva y apunte su código de recuperación.

   Si hay varios usuarios de Dirección, añada el nombre del que quiere restablecer, entre comillas. También se quita su código del móvil. Los demás usuarios y los datos quedan igual (en red, todos los puestos tienen que volver a entrar), y el cambio se anota en el «Registro de accesos».

Quien pueda usar ese ordenador con ese usuario del sistema puede restablecer la contraseña: proteja la sesión del sistema con su propia contraseña.
