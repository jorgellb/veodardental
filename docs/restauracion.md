# Restauración y vuelta atrás

Qué hacer cuando hay que volver a una copia de los datos o a la versión anterior del programa. Entre «» va lo que se ve en pantalla.

## Restaurar una copia de los datos
1. En el servidor (o en el único ordenador): Configuración › «Copias de seguridad».
2. Elija la copia en la lista («Restaurar…»). Para una copia guardada en otro sitio, como el USB, búsquela con «📂 Elegir…» y pulse «Restaurar esa copia».
3. Si va cifrada:
   - escriba la contraseña de las copias;
   - o, sin ella, por ejemplo en otro ordenador, use la clave de recuperación: elija el fichero y pulse «Abrir con la clave».
4. El programa enseña qué lleva la copia y qué hay ahora. Al pulsar «Restaurar» guarda antes una copia de los datos actuales, como «antes de restaurar».
5. Vuelva a entrar con su usuario. En red, los puestos recogen los datos al volver a entrar.
6. Lo que ya se envió a la gestoría sigue como enviado. Si algo de lo enviado no está en la copia, el programa dice cuánto es: avise a la gestoría, porque al apuntarlo otra vez saldrá en otro envío.
7. Queda apuntado en el «Registro de cambios» y en las «Medidas del piloto».

## Si el programa dice que no puede abrir los datos
Entonces enseña datos de ejemplo y no guarda nada, para no escribir encima de los de la clínica. No siga trabajando así.
1. Lea el aviso de la entrada: dice qué fichero falla y por qué.
   - Si los datos están cifrados y falta la clave: Configuración › «Copias de seguridad» › «Recuperar con este fichero», y vuelva a abrir el programa.
   - Si son de una versión más nueva, actualice el programa.
2. Si el fichero está dañado o falta, restaure la última copia como se explica arriba. Para entrar, los usuarios de ejemplo tienen la contraseña 0000. Los ficheros que no se abren se apartan en su misma carpeta, con «apartado» en el nombre y sin borrarlos: guárdelos hasta que soporte los vea.

## Las radiografías, las fotos y los ficheros adjuntos
Se copian aparte de los datos, una vez al día y solo lo nuevo:
- **En este ordenador**, en la carpeta «imagenes_copia» de las copias. No ocupan más sitio y protegen de borrarlas por error, no de que se estropee el disco. Las que se abrieron desde otro disco no entran en esta: solo van en la segunda copia, y la pantalla dice cuántas son.
- **En la segunda copia**, siempre cifradas con la contraseña de las copias. **Sin esa contraseña no se mandan**: el programa lo avisa en Configuración › «Copias de seguridad».

Para recuperarlas, también en otro ordenador:
1. Restaure antes la copia de los datos.
2. En Configuración › «Copias de seguridad», elija la carpeta de las copias en «Recuperar las imágenes de esta carpeta de copias» y pulse «Recuperar las imágenes que faltan». Si pide la contraseña, es la de las copias; también vale el fichero de la clave de recuperación.
3. Las que ya estén en el ordenador no se tocan.

De esta copia no se borra nada solo. Si otra versión de una imagen ocupa su sitio, se guarda también la de antes. Pero si otro programa la cambia sin moverla de su sitio, la copia de este ordenador cambia con ella: la de antes queda solo en la segunda copia.

Lo que se quitó de una ficha no vuelve a ella al recuperar: sigue en la carpeta de las quitadas de ese paciente.

En la segunda copia van siempre cifradas. Si en su carpeta hay alguna sin cifrar, no se recupera: la ha podido poner otra persona. Para recuperar las de la copia sin cifrar de otro ordenador suyo, ponga antes su carpeta «imagenes_copia» en la de copias de este.

Con varios ordenadores, las que se dejaron en una carpeta de red (un NAS) no entran en la copia del servidor. Haga copia de esa carpeta aparte.

## Comprobar que las copias sirven (cada mes)
- «Ensayo de restauración de la última copia» abre la copia en una carpeta aparte y comprueba:
  - registro a registro: pacientes, citas, tratamientos, cobros, facturas, documentos e imágenes;
  - las relaciones: cada tratamiento, cobro, factura, presupuesto, documento, imagen y cita es de un paciente que está en la copia;
  - el dinero: el total cobrado, el saldo de cada paciente y lo esperado en cada caja;
  - la cadena de facturas;
  - el diario: guarda un cambio en la copia restaurada, simula un cierre brusco y comprueba que, al abrirla, el cambio está.
- No cambia los datos en uso y no deja nada descifrado.
- Si algo sale en rojo, haga otra copia («Hacer copia ahora») y vuelva a ensayar. Si sigue fallando, avise a soporte («Preparar informe para soporte»).

## Si se pierde la contraseña de las copias
- Con la clave de recuperación, las copias cifradas se abren sin contraseña («Abrir con la clave»).
- Sin contraseña y sin clave, las copias cifradas no se pueden abrir: por eso la clave va guardada aparte.

## Actualizar el programa y volver atrás
**Orden: primero el servidor y después los puestos.** Un puesto con otra versión de los datos no escribe en el servidor: lo dice al conectar, y lo que tenga sin enviar queda en su bandeja hasta que se actualice.

1. **Con el paquete firmado de la versión** (todavía no se publican así):
   - `veodardental --actualizar <carpeta del paquete>`;
   - comprueba la firma y cada fichero, hace la copia de los datos, cambia el programa y comprueba que la versión nueva abre los datos (`--comprobar`);
   - si no los abre, vuelve sola a la anterior.
2. **Sin clave de firma:** con el instalador de la versión nueva, después de una copia («Hacer copia ahora»).
3. **Si el ordenador se apaga a mitad:** al arrancar se queda la versión anterior entera. Los datos no se tocan hasta que la nueva arranca.
4. **Volver a la versión anterior a mano:** `veodardental --volver-atras`.
   - Si la versión nueva no cambió la versión de los datos, los datos siguen valiendo.
   - Si la cambió, la anterior los abre sin guardar. Hay que restaurar la copia «antes de actualizar», y se pierde lo hecho desde entonces: el programa lo dice. Valore antes volver a la versión nueva.
5. **Datos de una versión más nueva** que el programa instalado: se abren sin guardar, con el aviso de actualizar. Nunca se pierden sus campos nuevos.

## Lo que hay que apuntar
- Cada restauración y cada vuelta atrás: fecha, por qué, qué copia o versión, quién y el resultado.
- Las medidas se exportan desde «Medidas del piloto».
