# Para la gestoría o asesoría fiscal

Puntos fiscales del programa que necesitan su criterio. Las fuentes oficiales,
con fecha y versión, están en `docs/normativa.md`.

## 1. Las facturas las hace la gestoría (B-06)
- **Hecho:**
  - desde la 0.2.4 el programa no hace facturas, ni las rectifica ni las envía;
  - tampoco el servidor las acepta de un puesto con una versión anterior;
  - sigue con presupuestos, cobros, recibos, caja y liquidaciones a las mutuas. Los recibos dicen que no son una factura.
- **Dónde:** `src/app.rs` y `src/server.rs`. La decisión es D-44.
- **Pruebas:**
  - `server::tests::a_station_with_an_older_version_cannot_make_invoices_here`;
  - `server::tests::no_station_adds_changes_or_deletes_an_invoice`;
  - `server::tests::what_the_tax_agency_accepted_is_final`.
- **Decide:**
  - si así el programa queda fuera del Reglamento de los sistemas de facturación;
  - si el listado, los recibos o las liquidaciones pueden considerarse documentos preparatorios de facturas;
  - qué exige a un programa de gestión el artículo 29.2.j de la Ley General Tributaria.

## 2. El listado del mes y las facturas anteriores
- **Hecho:**
  - un Excel por mes con los tratamientos hechos, los cobros y las liquidaciones a las mutuas;
  - a nombre de quién va cada cosa, con su NIF y su dirección;
  - lo que ya estaba en una factura de una versión anterior va señalado;
  - el nombre de cada tratamiento se puede quitar: es un dato de salud;
  - las facturas de versiones anteriores se consultan, se exportan y se comprueba que nadie las ha cambiado. Las que no constan en la AEAT se avisan en Inicio.
- **Dónde:** `src/gestoria.rs`, `src/verifactu.rs`, `src/screens/gestoria.rs` y `src/screens/facturas.rs`.
- **Pruebas:**
  - `gestoria::tests::it_lists_what_was_done_that_month_and_nothing_else`;
  - `gestoria::tests::what_an_earlier_version_invoiced_is_not_invoiced_twice`;
  - `gestoria::tests::what_an_insurer_rejects_counts_only_when_claimed_again`;
  - `gestoria::tests::the_spreadsheet_is_a_list_and_says_it_is_not_an_invoice`;
  - `verifactu::tests::what_earlier_versions_invoiced_is_kept_and_any_change_shows`.
- **Decide:**
  - cada cuánto necesita el listado, según el plazo de cada factura (`docs/normativa.md`);
  - qué datos y qué descripción le hacen falta, y qué hacer con quien no da su NIF;
  - la referencia de la exención de IVA y la serie de sus facturas (B-01);
  - cómo se regularizan las facturas anteriores que no constan en la AEAT o hay que rectificar;
  - si la clínica tributa por la normativa foral, cómo las hace allí (B-12).

## 3. Libros registro de IVA e IRPF (B-11)
- **Hecho:** exportación XLSX en el formato electrónico común de la AEAT
  (diseños actualizados a 01/01/2026 y plantilla de 09/09/2026):
  - libros unificados («T») para una persona física;
  - libros de IVA («C»), sin las columnas del IRPF, para una sociedad;
  - antes de entregarse se comprueban las validaciones 2, 4, 5, 11, 32, 33 y 37 de la AEAT.
- **Desde la 0.2.4:** el libro de expedidas solo lleva las facturas de versiones anteriores. Las nuevas las tiene la gestoría.
- **Dónde:** `src/libros.rs` y Configuración › Cobros y gestoría (libros registro).
- **Pruebas:**
  - `libros::tests::the_books_follow_the_official_layout_and_validations`;
  - `libros::tests::a_company_gets_the_vat_books_without_income_tax_columns` (E-037).
- **Decide:**
  - el epígrafe del IAE y el tipo de actividad de la clínica;
  - el concepto de gasto (claves G) propuesto para cada categoría de gasto del programa;
  - el tratamiento de la cuota soportada no deducible (actividad exenta);
  - si el fichero se importa bien en su programa.
- **A3, ContaSol y Sage:** no se ha encontrado una especificación oficial
  pública de sus ficheros de importación, así que no se generan. Si la
  gestoría facilita la de su programa, se implementa y se prueba con ella.

## 4. Lo que no se ha hecho y no debe darse por hecho
- No se ha presentado nada ante la AEAT ni ante ninguna hacienda foral.
- No se ha emitido ninguna factura real con el programa.
- La exportación contable no está aceptada hasta que la gestoría la importe
  en su programa.
