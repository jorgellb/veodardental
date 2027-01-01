//! Facturas de versiones anteriores, solo para consultarlas: el programa ya no
//! hace facturas (D-44). Se ven, se buscan, se sacan copias y se comprueba que
//! nadie las ha cambiado.

use crate::app::{App, Dialog, PatTab};
use crate::model::*;
use crate::theme::*;
use crate::verifactu::{self, AeatStatus};
use egui::{Color32, CornerRadius, RichText, Stroke, Ui};

/// Aviso de las que se enviaban a la AEAT y no constan allí (ninguna: vacío).
pub fn not_in_aeat_text(app: &App) -> Option<String> {
    if app.db.golive.iter().any(|t| t.key == crate::gestoria::AEAT_DONE) {
        return None;
    }
    match verifactu::not_in_aeat(&app.db).len() {
        0 => None,
        1 => Some("1 factura de una versión anterior no consta en la AEAT: dígaselo a su gestoría".into()),
        n => Some(format!("{n} facturas de una versión anterior no constan en la AEAT: dígaselo a su gestoría")),
    }
}

fn not_in_aeat_card(app: &mut App, ui: &mut Ui) {
    let Some(text) = not_in_aeat_text(app) else { return };
    let ids = verifactu::not_in_aeat(&app.db);
    let codes: Vec<String> = ids.iter().filter_map(|id| app.db.invoice(*id)).map(|i| i.code()).collect();
    let more = codes.len().saturating_sub(12);
    card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(format!("⚠ {text}.")).font(sbf(14.5)).color(DANGER));
        muted(ui, "El programa ya no las puede enviar. Su gestoría le dirá cómo regularizarlas.");
        ui.label(format!("{}{}", codes[..codes.len() - more].join(", "), if more > 0 { format!(" y {more} más") } else { String::new() }));
        if app.can(crate::users::Perm::Configuracion) && secondary(ui, "Ya lo he hablado con la gestoría").on_hover_text("Deja de avisar. Las facturas siguen aquí").clicked() {
            let user = app.db.config.current_user.clone();
            app.db.golive.push(crate::golive::Tick { key: crate::gestoria::AEAT_DONE.into(), when: app.today, user });
            app.db.audit("Facturas que no constan en la AEAT", &format!("{} habladas con la gestoría", codes.len()));
            app.changed();
        }
    });
    ui.add_space(8.0);
}

pub fn show(app: &mut App, ui: &mut Ui) {
    ui.horizontal(|ui| {
        title(ui, "Facturas anteriores", "Las que hizo una versión anterior del programa. Ahora las hace su gestoría");
        right_aligned(ui, |ui| {
            if primary(ui, "🔒 Verificar integridad").clicked() {
                match app.db.verify_chain() {
                    Ok(n) => app.notify(format!("Cadena de facturación correcta: {n} registros sin alteraciones.")),
                    Err(e) => app.warn(e),
                }
            }
            if ui.button("⬇ Exportar CSV").clicked() {
                match export_csv(app) {
                    Ok(p) => app.notify(format!("Exportado en {p}")),
                    Err(e) => app.warn(e),
                }
            }
        });
    });
    not_in_aeat_card(app, ui);
    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label("Desde");
            crate::screens::date_picker(ui, "inv_from", &mut app.lists.old_from);
            ui.label("hasta");
            crate::screens::date_picker(ui, "inv_to", &mut app.lists.old_to);
            ui.separator();
            ui.add_sized([240.0, 34.0], egui::TextEdit::singleline(&mut app.lists.inv_text).hint_text("Buscar cliente, NIF o número"));
        });
    });
    ui.add_space(8.0);
    let q = fold(&app.lists.inv_text);
    let mut list: Vec<Invoice> = app
        .db
        .invoices
        .iter()
        .filter(|i| i.date >= app.lists.old_from && i.date <= app.lists.old_to)
        .filter(|i| q.is_empty() || fold(&i.client_name).contains(&q) || fold(&i.client_nif).contains(&q) || fold(&i.code()).contains(&q))
        .cloned()
        .collect();
    list.sort_by_key(|i| std::cmp::Reverse((i.date, i.id)));
    // las anuladas se ven en la lista, pero no son facturación (ni aquí, ni en
    // los informes, ni en el libro)
    let valid: Vec<&Invoice> = list.iter().filter(|i| !crate::verifactu::cancelled(&app.db, i.id)).collect();
    let total: f64 = valid.iter().map(|i| i.total()).sum();
    let rects = valid.iter().filter(|i| i.rectifies.is_some()).count();
    let w = kpi_w(ui, 3);
    ui.horizontal(|ui| {
        kpi(ui, w, "Facturado en el periodo", &money(total), &format!("{} facturas", valid.len() - rects), ACCENT);
        ui.add_space(4.0);
        kpi(ui, w, "Rectificativas", &rects.to_string(), "anulaciones / correcciones", WARN);
        ui.add_space(4.0);
        let chain = app.db.verify_chain();
        kpi(ui, w, "Integridad del registro", if chain.is_ok() { "Correcta" } else { "ALTERADA" }, "huellas SHA-256 encadenadas", if chain.is_ok() { OK } else { DANGER });
    });
    ui.add_space(8.0);
    card(ui, |ui| {
        let tbl = Table::new("inv", vec![("Número", 120.0), ("Fecha", 96.0), ("Tipo", 110.0), ("Cliente", 220.0), ("NIF", 110.0), ("Base", 100.0), ("IVA", 80.0), ("Total", 110.0), ("Huella", 150.0)]);
        tbl.header(ui);
        let mut open = None;
        egui::ScrollArea::vertical().id_salt("invl").auto_shrink([false, false]).show(ui, |ui| {
            if list.is_empty() {
                empty_state(ui, "Sin facturas en el periodo.");
            }
            for (i, f) in list.iter().enumerate() {
                let kind = if crate::verifactu::cancelled(&app.db, f.id) {
                    ("Anulada (VERI*FACTU)", DANGER)
                } else if f.rectifies.is_some() {
                    ("Rectificativa", WARN)
                } else if f.rectified_by.is_some() {
                    ("Anulada", MUTED())
                } else {
                    ("Ordinaria", TEXT)
                };
                let cells = [
                    cell(f.code()),
                    cell(fmt_date(f.date)),
                    cellc(kind.0, kind.1),
                    cell(&f.client_name),
                    cell(&f.client_nif),
                    cell(money(f.base())),
                    cell(money(f.vat())),
                    cellc(money(f.total()), if f.total() < 0.0 { DANGER } else { TEXT }),
                    cellc(format!("{}…", &f.hash[..12.min(f.hash.len())]), MUTED()),
                ];
                if tbl.row(ui, i, false, &cells).clicked() {
                    open = Some(f.id);
                }
            }
        });
        if let Some(id) = open {
            app.dialog = Dialog::Invoice(id);
        }
    });
}

/// Las facturas de versiones anteriores, en la cuenta del paciente (si tiene).
pub fn patient_block(app: &mut App, ui: &mut Ui, pid: u32) {
    let mut invs: Vec<Invoice> = app.db.invoices.iter().filter(|i| i.patient_id == pid).cloned().collect();
    if invs.is_empty() {
        return;
    }
    invs.sort_by_key(|i| std::cmp::Reverse(i.id));
    card(ui, |ui| {
        ui.set_width(ui.available_width());
        section(ui, "Facturas anteriores");
        for f in invs {
            ui.horizontal(|ui| {
                if ui.link(f.code()).clicked() {
                    app.dialog = Dialog::Invoice(f.id);
                }
                ui.label(format!("{} · {}", fmt_date(f.date), money(f.total())));
                if f.rectified_by.is_some() || verifactu::cancelled(&app.db, f.id) {
                    pill(ui, "Anulada", MUTED());
                }
                if f.rectifies.is_some() {
                    pill(ui, "Rectificativa", WARN);
                }
            });
        }
    });
    ui.add_space(10.0);
}

pub fn invoice_dialog(app: &mut App, ctx: &egui::Context, id: u32) -> Dialog {
    let Some(f) = app.db.invoice(id).cloned() else { return Dialog::None };
    let mut open = true;
    let mut to_patient = false;
    let mut goto = None;
    crate::theme::modal("inv_dlg").show(ctx, |ui| {
        ui.set_width(860.0);
        let top = ui.cursor().top();
        ui.horizontal(|ui| {
            title(ui, &format!("{} {}", if f.rectifies.is_some() { "Factura rectificativa" } else { "Factura" }, f.code()), &format!("Fecha de expedición {} · emitida por {}", fmt_date(f.date), f.user));
            right_aligned(ui, |ui| {
                if f.rectified_by.is_some() {
                    pill(ui, "Anulada por rectificativa", DANGER);
                }
            });
        });
        let (_, body) = modal_body(ui, "invoice_body", top, |ui| {
            ui.columns(2, |cols| {
                card(&mut cols[0], |ui| {
                    ui.set_width(ui.available_width());
                    section(ui, "Emisor");
                    ui.label(&app.db.config.name);
                    muted(ui, format!("NIF {}", app.db.config.nif));
                    muted(ui, &app.db.config.address);
                });
                card(&mut cols[1], |ui| {
                    ui.set_width(ui.available_width());
                    section(ui, "Cliente");
                    ui.label(&f.client_name);
                    muted(ui, if f.client_nif.is_empty() { "Sin NIF (factura simplificada)".to_string() } else { format!("NIF {}", f.client_nif) });
                    muted(ui, &f.client_address);
                    if !f.patient_name.is_empty() {
                        muted(ui, format!("Paciente: {}", f.patient_name));
                    }
                });
            });
            ui.add_space(6.0);
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                let tbl = Table::new("invlines", vec![("Código", 64.0), ("Concepto", 300.0), ("Piezas", 90.0), ("Uds.", 50.0), ("Precio", 100.0), ("Dto.", 60.0), ("IVA", 60.0), ("Importe", 100.0)]);
                tbl.header(ui);
                for (i, l) in f.lines.iter().enumerate() {
                    let teeth: Vec<String> = l.teeth.iter().map(|t| t.to_string()).collect();
                    tbl.row(
                        ui,
                        i,
                        false,
                        &[cell(&l.code), cell(&l.description), cell(teeth.join("-")), cell(l.units.to_string()), cell(money(l.price)), cell(format!("{:.0}%", l.discount_pct)), cell(format!("{:.0}%", l.vat_pct)), cell(money(l.base()))],
                    );
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(RichText::new(format!("Base imponible {}  ·  IVA {}", money(f.base()), money(f.vat()))).font(crate::theme::mdf(13.5)).color(MUTED()));
                        ui.label(RichText::new(f.exemption_legend()).font(crate::theme::mdf(12.3)).color(SUBTLE()));
                    });
                    right_aligned(ui, |ui| {
                        let c = if f.total() < 0.0 { DANGER } else { ACCENT_DARK };
                        egui::Frame::new().fill(tint(c, 0.08)).corner_radius(CornerRadius::same(12)).inner_margin(egui::Margin::symmetric(16, 8)).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                // el diseño va de derecha a izquierda: primero el importe
                                ui.label(RichText::new(money(f.total())).font(crate::theme::df(24.0)).color(c));
                                ui.label(RichText::new("TOTAL").font(crate::theme::sbf(12.5)).color(mix(c, MUTED(), 0.4)));
                            });
                        });
                    });
                });
            });
            if let Some(r) = f.rectifies {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("Rectifica a la factura {} · motivo: {}", app.db.invoice(r).map(|i| i.code()).unwrap_or_default(), f.reason)).color(WARN));
                    if crate::theme::small(ui, "Ver original").clicked() {
                        goto = Some(r);
                    }
                });
            }
            if let Some(r) = f.rectified_by {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("Anulada por la rectificativa {}", app.db.invoice(r).map(|i| i.code()).unwrap_or_default())).color(DANGER));
                    if crate::theme::small(ui, "Ver rectificativa").clicked() {
                        goto = Some(r);
                    }
                });
            }
            ui.add_space(6.0);
            invoice_box(app, ui, &f);
            ui.add_space(4.0);
        });
        let (sep, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 9.0), egui::Sense::hover());
        ui.painter().hline(sep.x_range(), sep.center().y, egui::Stroke::new(1.0, HAIRLINE()));
        ui.horizontal(|ui| {
            if primary(ui, "🖨 Imprimir una copia").clicked() {
                match crate::screens::centros::print_invoice(app, ui.ctx(), f.id) {
                    Ok(p) => app.notify(format!("Copia lista para imprimir: {}", p.display())),
                    Err(e) => app.warn(e),
                }
            }
            if ui.button("Ver ficha del paciente").clicked() {
                to_patient = true;
            }
            right_aligned(ui, |ui| {
                if ui.button("Cerrar").clicked() {
                    open = false;
                }
            });
        });
        body.end(ui);
    });
    if let Some(g) = goto {
        return Dialog::Invoice(g);
    }
    if to_patient {
        app.open_patient(f.patient_id, PatTab::Cuenta);
        return Dialog::None;
    }
    if open { Dialog::Invoice(id) } else { app.dialog_take_or_none() }
}

fn state_color(st: &AeatStatus) -> Color32 {
    match st.state.as_str() {
        "Correcto" => OK,
        "AceptadoConErrores" => WARN,
        "Incorrecto" => DANGER,
        "NoAplica" => MUTED(),
        _ => INFO,
    }
}

/// Recuadro del registro de una factura: QR, huellas y lo que contestó la AEAT.
fn invoice_box(app: &App, ui: &mut Ui, f: &Invoice) {
    let sent = app.db.verifactu.active();
    egui::Frame::new().fill(ROW_ALT).stroke(Stroke::new(1.0, HAIRLINE())).corner_radius(CornerRadius::same(14)).inner_margin(egui::Margin::symmetric(18, 14)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_top(|ui| {
            if sent {
                let url = verifactu::qr_url(&app.db.verifactu, f, &app.db.config.nif);
                crate::screens::draw_qr(ui, &url, 112.0).on_hover_text(&url);
                ui.add_space(8.0);
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 5.0;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Registro de facturación").font(sbf(14.5)).color(HEADING));
                    pill(ui, &format!("Tipo {}", f.kind()), INFO);
                    if verifactu::cancelled(&app.db, f.id) {
                        pill(ui, "Factura anulada", DANGER);
                    }
                });
                if sent {
                    // manda el último registro de la factura (alta, subsanación o anulación)
                    let (what, st, created) = match verifactu::latest(&app.db, f.id) {
                        Some(verifactu::Item::Rec(r)) => (Some(r.label()), r.aeat.clone(), r.created),
                        _ => (None, f.aeat.clone(), f.created),
                    };
                    let before = app.db.verifactu.since.is_some_and(|s| created < s);
                    ui.horizontal_wrapped(|ui| {
                        if let Some(w) = what {
                            pill(ui, w, INFO);
                        }
                        if before && st.state.is_empty() {
                            pill(ui, "Anterior a activar VERI*FACTU", MUTED());
                        } else {
                            pill(ui, st.label(), state_color(&st));
                        }
                        if !st.csv.is_empty() {
                            muted(ui, format!("CSV {}", st.csv));
                        }
                        if let Some(t) = st.sent_at {
                            muted(ui, format!("enviado el {}", t.format("%d/%m/%Y %H:%M")));
                        }
                    });
                    if !st.message.is_empty() && st.state != "Correcto" {
                        let (c, code) = (if st.sent_ok() { WARN } else { DANGER }, if st.code.is_empty() { String::new() } else { format!("{}: ", st.code) });
                        ui.label(RichText::new(format!("{code}{}", st.message)).font(mdf(12.5)).color(c));
                    }
                }
                ui.label(RichText::new(format!("Huella: {}", f.hash)).monospace().size(12.0));
                ui.label(RichText::new(format!("Huella anterior: {}", if f.prev_hash.is_empty() { "(primer registro)" } else { &f.prev_hash })).monospace().size(12.0).color(MUTED()));
            });
        });
    });
}

/// Bloque HTML con el QR y la leyenda para la factura impresa (vacío si VERI*FACTU no está activo).
pub fn print_block(db: &Db, f: &Invoice) -> String {
    if !db.verifactu.active() {
        return String::new();
    }
    let url = verifactu::qr_url(&db.verifactu, f, &db.config.nif);
    format!("<div style='display:flex;align-items:center;gap:14px;margin:6px 0 14px 0'>{}<div><b>VERI*FACTU</b><br><span style='font-size:13px'>Factura verificable en la sede electrónica de la AEAT</span></div></div>", verifactu::qr_svg(&url, 35.0))
}

fn out_dir() -> Result<std::path::PathBuf, String> {
    let dir = crate::paths::documents().join(crate::brand::DIR);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

fn export_csv(app: &App) -> Result<String, String> {
    let path = out_dir()?.join(format!("facturas_{}_{}.csv", app.lists.old_from.format("%Y%m%d"), app.lists.old_to.format("%Y%m%d")));
    std::fs::write(&path, csv(&app.db, app.lists.old_from, app.lists.old_to)).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

fn csv(db: &Db, from: chrono::NaiveDate, to: chrono::NaiveDate) -> String {
    let mut s = String::from("Número;Fecha;Tipo;Cliente;NIF;Base;IVA;Total;Huella;Estado\n");
    let mut list: Vec<&Invoice> = db.invoices.iter().filter(|i| i.date >= from && i.date <= to).collect();
    list.sort_by_key(|i| (i.date, i.id));
    let n = |v: f64| format!("{v:.2}").replace('.', ",");
    for f in list {
        s.push_str(&format!(
            "{};{};{};{};{};{};{};{};{};{}\n",
            sheet_cell(&f.code(), ';'),
            fmt_date(f.date),
            f.kind(),
            sheet_cell(&f.client_name, ';'),
            sheet_cell(&f.client_nif, ';'),
            n(f.base()),
            n(f.vat()),
            n(f.total()),
            f.hash,
            if crate::verifactu::cancelled(db, f.id) { "Anulada" } else { "" }
        ));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// El nombre puede venir de una cita pedida por internet: en la hoja de
    /// cálculo es texto, no una fórmula.
    #[test]
    fn the_invoice_book_has_no_formulas() {
        let mut db = crate::facturas_antiguas::sample(today());
        let i = &mut db.invoices[0];
        (i.client_name, i.client_nif) = ("=HYPERLINK(\"http://malo\");x".into(), "@1".into());
        let day = i.date;
        let s = csv(&db, day, day);
        assert!(s.contains(";'=HYPERLINK(") && s.contains(";'@1;"), "{s}");
        assert!(s.lines().all(|l| l.split(';').count() == 10), "{s}");
    }
}
