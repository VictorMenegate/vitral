//! A mensagem por voz na janela: o botão do microfone da caixa abre e fecha a entrada
//! (`crate::voz`), e enquanto ela ouve o círculo aparece no meio da conversa do painel
//! (`componentes::orbe`). Uma fala por vez na janela.
//!
//! Etapa 1 (27/11/2026): ouvir e mostrar. A transcrição do que foi falado é a etapa seguinte: por
//! enquanto, parar só diz quanto ouviu.

use std::time::Instant;

use gpui_kit::component::{WindowExt as _, h_flex, v_flex};
use gpui_kit::*;

use super::{
    Janela,
    componentes::{ChaveAviso as _, Tom, aviso, orbe::orbe_da_voz, vista_viva::em_vista_propria},
    movimento,
};
use crate::{
    tema::{Cores, FONTE_MONO, Tipo as _, esp, r, raio},
    voz::Microfone,
};

/// A fala em curso.
pub(super) struct VozAtiva {
    pub painel: u64,
    pub microfone: Microfone,
    pub desde: Instant,
}

/// O lado do círculo, em px a 100%.
const LADO_DO_ORBE: f32 = 232.;

impl Janela {
    /// O microfone está ouvindo para o painel `painel`.
    pub(super) fn ouvindo_no_painel(&self, painel: u64) -> bool {
        self.voz.as_ref().is_some_and(|v| v.painel == painel)
    }

    /// O botão do microfone: abre a entrada para o painel ou, já ouvindo, para.
    pub(super) fn alternar_voz(&mut self, painel: u64, window: &mut Window, cx: &mut Context<Self>) {
        match self.voz.take() {
            Some(voz) => {
                let gravado = voz.microfone.fechar();
                let segundos = format!("{:.1}", gravado.segundos()).replace('.', ",");
                window.push_notification(aviso(Tom::Info, tr!("Ouvi {segundos} s. A transcrição entra na próxima etapa.", segundos = segundos)).chave("voz"), cx);
            }
            None => match Microfone::abrir() {
                Ok(microfone) => self.voz = Some(VozAtiva { painel, microfone, desde: Instant::now() }),
                Err(erro) => window.push_notification(aviso(Tom::Erro, erro).chave("voz"), cx),
            },
        }
        cx.notify();
    }

    /// Esc com o microfone aberto: larga a fala. Devolve se havia o que largar.
    pub(super) fn cancelar_voz(&mut self, cx: &mut Context<Self>) -> bool {
        let havia = self.voz.take().is_some();
        if havia {
            cx.notify();
        }
        havia
    }

    /// O círculo da voz no meio da conversa do painel, enquanto o microfone ouve por ele: numa
    /// vista própria, que se redesenha sozinha a cada quadro sem avisar a conversa.
    pub(super) fn orbe_do_painel(&self, painel: u64) -> Option<AnyElement> {
        let voz = self.voz.as_ref().filter(|v| v.painel == painel)?;
        let (som, desde) = (voz.microfone.som(), voz.desde);
        Some(
            movimento::com_estado(move |_, cx| {
                em_vista_propria(format!("voz-{painel}"), StyleRefinement::default().size_full(), painel, cx, move |window, cx| {
                    movimento::quadro_seguinte(window, cx);
                    let passou = desde.elapsed();
                    let relogio = format!("{}:{:02}", passou.as_secs() / 60, passou.as_secs() % 60);
                    let parou = som.erro();
                    v_flex()
                        .size_full()
                        .items_center()
                        .justify_center()
                        .gap(esp::E8)
                        .child(div().flex_none().size(r(LADO_DO_ORBE)).child(orbe_da_voz(som.clone(), passou.as_secs_f64())))
                        .child(
                            h_flex()
                                .flex_none()
                                .h(r(26.))
                                .px(esp::E12)
                                .gap(esp::E8)
                                .rounded(raio::de(26.))
                                .bg(Cores::preto())
                                .text_size(r(12.5))
                                .child(div().text_color(Cores::texto()).child(match parou {
                                    Some(erro) => SharedString::from(erro),
                                    None => tr!("Ouvindo"),
                                }))
                                .child(div().font_family(FONTE_MONO).tabular().text_color(Cores::tenue()).child(relogio))
                                .child(div().text_color(Cores::apagado()).child(tr!("Esc cancela"))),
                        )
                        .into_any_element()
                })
            })
            .into_any_element(),
        )
    }
}
