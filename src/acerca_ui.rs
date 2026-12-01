//! Ventana «Acerca de NoName Studio»: logo, versión, autor, licencia y créditos.
//! Se abre tocando el logo de la barra de arriba o desde Archivo > «Acerca de NoName Studio».
use super::*;

const LICENCIA: &str = include_str!("../LICENSE");

impl StudioApp {
    pub(super) fn acerca_window(&mut self, ui: &mut Ui) {
        let movil = self.plat.mobile;
        let ancho = if movil { 460.0 } else { 440.0 };
        ui.set_width(ancho);
        let alto_max = (ui.ctx().content_rect().height() - 140.0).clamp(220.0, 600.0);
        egui::ScrollArea::vertical().max_height(alto_max).auto_shrink([false, true]).show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(6.0);
                if let Some(t) = &self.logo {
                    ui.add(egui::Image::new(t).fit_to_exact_size(Vec2::splat(if movil { 84.0 } else { 76.0 })));
                }
                ui.add_space(6.0);
                ui.label(RichText::new("NoName Studio").strong().size(22.0).color(Color32::WHITE));
                ui.label(RichText::new(format!("Versión {}", env!("CARGO_PKG_VERSION"))).color(DIM));
                ui.add_space(10.0);
                ui.label(RichText::new(format!("Creado por {}", crate::AUTOR)).strong().size(16.0).color(Color32::WHITE));
                ui.label(RichText::new(format!("© {} {}. Todos los derechos reservados.", crate::ANIO, crate::AUTOR)).small().color(DIM));
                ui.add_space(10.0);
            });
            ui.separator();
            ui.add_space(4.0);
            ui.label(RichText::new("Licencia").strong().color(ACCENT2));
            ui.label(RichText::new("Gratis para descargar y usar, y la música que hagas es tuya. No se permite cambiarle el nombre, quitarle los créditos, repartir versiones modificadas ni venderla.").size(13.0));
            egui::CollapsingHeader::new("Ver la licencia completa").id_salt("acerca_licencia").show(ui, |ui| {
                ui.label(RichText::new(LICENCIA).monospace().size(11.0).color(Color32::from_gray(200)));
            });
            ui.add_space(8.0);
            ui.label(RichText::new("Hecho con").strong().color(ACCENT2));
            ui.label(
                RichText::new(
                    "Rust · egui · cpal · symphonia · midir · CLAP · rustysynth · banco de sonidos GeneralUser GS (S. Christian Collins) · DeepFilterNet · audio-separator, Demucs y Mel-Band RoFormer · Basic Pitch",
                )
                .size(12.5)
                .color(Color32::from_gray(200)),
            );
            ui.add_space(8.0);
            ui.hyperlink_to("github.com/NoName-IA/NoNameStudio", "https://github.com/NoName-IA/NoNameStudio");
        });
        ui.add_space(8.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.add(egui::Button::new(RichText::new("Cerrar").strong()).min_size(Vec2::new(110.0, if movil { 38.0 } else { 30.0 }))).clicked() {
                self.wins.retain(|w| *w != Win::AcercaDe);
            }
        });
    }
}
