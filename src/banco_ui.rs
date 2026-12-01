//! Botón del instrumento de un canal de NN Banco: muestra su nombre y abre el explorador de
//! instrumentos para cambiarlo (el mismo de «+ Instrumento»).
use super::*;
use crate::banco;

impl StudioApp {
    pub(super) fn banco_boton(&mut self, ui: &mut Ui, id: u32) {
        let Some(prog) = self.p.channel(id).map(|c| c.gm) else { return };
        if ui.button(banco::nombre(prog)).on_hover_text("Cambiar el instrumento (NN Banco: 128 instrumentos reales y una batería)").clicked() {
            self.abrir_instrumentos(ParaQue::Cambiar(id));
        }
    }
}
