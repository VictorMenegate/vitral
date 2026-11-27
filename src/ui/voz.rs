//! A mensagem por voz na janela: o botão do microfone da caixa abre a entrada (`crate::voz`),
//! enquanto ela ouve o círculo aparece no meio da conversa do painel (`componentes::orbe`) e, ao
//! parar, o que foi falado é transcrito na própria máquina (`crate::transcricao`) e vai para o fim
//! do que já estava na caixa, para revisar e enviar. Uma fala por vez na janela.
//!
//! Na primeira vez o modelo de voz é baixado (670 MB), com o progresso no lugar do relógio.

use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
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
    transcricao,
    voz::{Microfone, Som},
};

/// A voz em curso na janela, e para qual painel.
pub(super) struct VozAtiva {
    pub painel: u64,
    etapa: Etapa,
    /// Sobe a cada etapa: o que uma tarefa de fundo devolve só vale se ainda for a mesma.
    geracao: u64,
}

enum Etapa {
    /// O modelo de voz descendo: os bytes já no disco.
    Baixando { feito: Arc<AtomicU64> },
    /// O microfone aberto, com a transcrição acompanhando.
    Ouvindo { microfone: Microfone, desde: Instant, ao_vivo: transcricao::AoVivo },
    /// A fala virando texto.
    Transcrevendo { desde: Instant },
}

/// O lado do círculo, em px a 100%.
const LADO_DO_ORBE: f32 = 320.;
/// Menos que isto não é fala: foi um clique duplo no botão.
const FALA_MINIMA: f32 = 0.4;

impl Janela {
    /// O microfone está ouvindo para o painel `painel` (o botão da caixa vira o parar).
    pub(super) fn ouvindo_no_painel(&self, painel: u64) -> bool {
        self.voz.as_ref().is_some_and(|v| v.painel == painel && matches!(v.etapa, Etapa::Ouvindo { .. }))
    }

    /// O botão do microfone: abre a entrada para o painel (baixando o modelo antes, se falta) ou,
    /// já ouvindo, para e manda transcrever.
    pub(super) fn alternar_voz(&mut self, painel: u64, window: &mut Window, cx: &mut Context<Self>) {
        match self.voz.take() {
            Some(VozAtiva { painel: do_painel, etapa: Etapa::Ouvindo { microfone, ao_vivo, .. }, geracao }) => {
                let nome = microfone.nome().map(str::to_string);
                let gravado = microfone.fechar();
                if gravado.segundos() >= FALA_MINIMA && gravado.mudo() {
                    // A entrada não entregou som: dizer qual é, em vez de transcrever o silêncio.
                    let frase = match nome {
                        Some(nome) => tr!("O microfone \"{nome}\" não captou som. Troque a entrada de áudio do sistema e fale de novo.", nome = nome),
                        None => tr!("O microfone não captou som. Confira a entrada de áudio do sistema e fale de novo."),
                    };
                    window.push_notification(aviso(Tom::Erro, frase).chave("voz"), cx);
                } else if gravado.segundos() >= FALA_MINIMA && !gravado.tem_voz() {
                    // Veio som, mas não voz: o zumbido de um microfone que não está captando.
                    let frase = match nome {
                        Some(nome) => tr!("O microfone \"{nome}\" só mandou ruído, sem voz. Confira se ele está ligado ou troque a entrada de áudio do sistema.", nome = nome),
                        None => tr!("O microfone só mandou ruído, sem voz. Confira se ele está ligado ou troque a entrada de áudio do sistema."),
                    };
                    window.push_notification(aviso(Tom::Erro, frase).chave("voz"), cx);
                } else if gravado.segundos() >= FALA_MINIMA {
                    self.voz = Some(VozAtiva { painel: do_painel, etapa: Etapa::Transcrevendo { desde: Instant::now() }, geracao: geracao + 1 });
                    self.transcrever_fala(do_painel, geracao + 1, gravado, ao_vivo, window, cx);
                }
            }
            // Baixando ou transcrevendo: o botão espera.
            Some(ocupada) => self.voz = Some(ocupada),
            None if transcricao::modelo_pronto() => self.abrir_microfone(painel, 0, window, cx),
            None => self.baixar_modelo_de_voz(painel, window, cx),
        }
        cx.notify();
    }

    fn abrir_microfone(&mut self, painel: u64, geracao: u64, window: &mut Window, cx: &mut Context<Self>) {
        match Microfone::abrir() {
            Ok(microfone) => {
                let ao_vivo = transcricao::AoVivo::comecar(microfone.som());
                self.voz = Some(VozAtiva { painel, etapa: Etapa::Ouvindo { microfone, desde: Instant::now(), ao_vivo }, geracao });
            }
            Err(erro) => window.push_notification(aviso(Tom::Erro, erro).chave("voz"), cx),
        }
    }

    /// A primeira fala: baixa o modelo no fundo e, pronto, abre o microfone.
    fn baixar_modelo_de_voz(&mut self, painel: u64, window: &mut Window, cx: &mut Context<Self>) {
        let feito = Arc::new(AtomicU64::new(0));
        self.voz = Some(VozAtiva { painel, etapa: Etapa::Baixando { feito: feito.clone() }, geracao: 1 });
        cx.spawn_in(window, async move |this, cx| {
            let baixado = cx.background_executor().spawn(async move { transcricao::baixar_modelo(&mut |bytes| feito.store(bytes, Ordering::Relaxed)) }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                if !this.voz.as_ref().is_some_and(|v| v.geracao == 1 && matches!(v.etapa, Etapa::Baixando { .. })) {
                    return;
                }
                this.voz = None;
                match baixado {
                    Ok(()) => this.abrir_microfone(painel, 2, window, cx),
                    Err(erro) => window.push_notification(aviso(Tom::Erro, erro).chave("voz"), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Transcreve no fundo e põe o texto no fim da caixa do painel, com o cursor depois dele.
    fn transcrever_fala(
        &mut self,
        painel: u64,
        geracao: u64,
        gravado: crate::voz::Gravado,
        ao_vivo: transcricao::AoVivo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            // O que a transcrição ao vivo já confirmou fica; só o fim da fala é transcrito agora.
            let texto = cx.background_executor().spawn(async move { ao_vivo.terminar(&gravado) }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                // O Esc no meio largou esta fala.
                if !this.voz.as_ref().is_some_and(|v| v.geracao == geracao) {
                    return;
                }
                this.voz = None;
                match texto {
                    Ok(texto) if texto.is_empty() => window.push_notification(aviso(Tom::Info, tr!("Ouvi som, mas não entendi nenhuma palavra.")).chave("voz"), cx),
                    Ok(texto) => {
                        let ja_escrito = this.paineis.iter().find(|p| p.id == painel).map(|p| p.composer.read(cx).value().to_string()).unwrap_or_default();
                        this.escrever_na_caixa(painel, &juntar(&ja_escrito, &texto), window, cx);
                    }
                    Err(erro) => window.push_notification(aviso(Tom::Erro, erro).chave("voz"), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Esc com a voz em curso: larga a fala (ou o que ela estava virando). Devolve se havia o que
    /// largar. O download do modelo segue no fundo, só não abre o microfone no fim.
    pub(super) fn cancelar_voz(&mut self, cx: &mut Context<Self>) -> bool {
        let havia = self.voz.take().is_some();
        if havia {
            cx.notify();
        }
        havia
    }

    /// O círculo da voz no meio da conversa do painel, enquanto a voz é dele: numa vista própria,
    /// que se redesenha sozinha a cada quadro sem avisar a conversa.
    pub(super) fn orbe_do_painel(&self, painel: u64) -> Option<AnyElement> {
        let voz = self.voz.as_ref().filter(|v| v.painel == painel)?;
        // O que muda a cada quadro vem destas três: o som (parado fora do ouvir), o relógio e o
        // texto da pílula.
        let (som, desde, baixando, entrada, legenda) = match &voz.etapa {
            Etapa::Ouvindo { microfone, desde, ao_vivo } => (microfone.som(), *desde, None, microfone.nome().map(SharedString::new), Some(ao_vivo.texto())),
            Etapa::Transcrevendo { desde } => (Arc::new(Som::default()), *desde, None, None, None),
            Etapa::Baixando { feito } => (Arc::new(Som::default()), Instant::now(), Some(feito.clone()), None, None),
        };
        let ouvindo = matches!(voz.etapa, Etapa::Ouvindo { .. });
        let geracao = voz.geracao;
        Some(
            movimento::com_estado(move |_, cx| {
                em_vista_propria(format!("voz-{painel}"), StyleRefinement::default().size_full(), geracao, cx, move |window, cx| {
                    movimento::quadro_seguinte(window, cx);
                    let passou = desde.elapsed();
                    let relogio = format!("{}:{:02}", passou.as_secs() / 60, passou.as_secs() % 60);
                    let (rotulo, numero, dica): (SharedString, String, Option<SharedString>) = match (&baixando, som.erro()) {
                        (Some(feito), _) => {
                            let por_cento = feito.load(Ordering::Relaxed) * 100 / transcricao::tamanho_do_modelo().max(1);
                            (tr!("Baixando o modelo de voz (670 MB)"), format!("{por_cento}%"), None)
                        }
                        (None, Some(erro)) => (erro.into(), relogio, Some(tr!("Esc cancela"))),
                        (None, None) if ouvindo => (tr!("Ouvindo"), relogio, Some(tr!("Esc cancela"))),
                        (None, None) => (tr!("Transcrevendo"), relogio, None),
                    };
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
                                .child(div().text_color(Cores::texto()).child(rotulo))
                                .child(div().font_family(FONTE_MONO).tabular().text_color(Cores::tenue()).child(numero))
                                .children(dica.map(|d| div().text_color(Cores::apagado()).child(d))),
                        )
                        // Qual microfone está ouvindo: com um fone Bluetooth ligado, a entrada do
                        // sistema muda sem a pessoa ver.
                        .children(entrada.clone().map(|nome| div().flex_none().max_w(r(280.)).truncate().text_size(r(11.5)).text_color(Cores::tenue()).child(nome)))
                        // A legenda: o que já foi entendido, enquanto a pessoa fala. Só o fim cabe
                        // (o texto inteiro vai para a caixa ao parar).
                        .children(legenda.as_ref().map(|l| fim_da_legenda(&l.lock().unwrap_or_else(|e| e.into_inner()))).filter(|l| !l.is_empty()).map(|l| {
                            div()
                                .flex_none()
                                .max_w(r(520.))
                                .mx(esp::E16)
                                .px(esp::E12)
                                .py(esp::E8)
                                .rounded(raio::CONTROLE)
                                .bg(Cores::preto())
                                .text_center()
                                .text_size(r(14.))
                                .line_height(r(21.))
                                .text_color(Cores::texto())
                                .child(l)
                        }))
                        .into_any_element()
                })
            })
            .into_any_element(),
        )
    }
}

/// O fim da legenda que cabe embaixo do círculo: os últimos `LEGENDA` caracteres, a partir de um
/// começo de palavra, com "…" na frente quando houve corte.
fn fim_da_legenda(texto: &str) -> String {
    const LEGENDA: usize = 180;
    let total = texto.chars().count();
    if total <= LEGENDA {
        return texto.to_string();
    }
    let cauda: String = texto.chars().skip(total - LEGENDA).collect();
    match cauda.split_once(' ') {
        Some((_, resto)) => format!("… {resto}"),
        None => format!("…{cauda}"),
    }
}

/// O que já estava na caixa com a fala no fim, separados por um espaço (ou por nada, se a caixa
/// estava vazia ou já terminava em espaço ou quebra de linha).
fn juntar(ja_escrito: &str, fala: &str) -> String {
    if ja_escrito.is_empty() || ja_escrito.ends_with(char::is_whitespace) {
        format!("{ja_escrito}{fala}")
    } else {
        format!("{ja_escrito} {fala}")
    }
}

#[cfg(test)]
mod testes {
    use super::{fim_da_legenda, juntar};

    #[test]
    fn a_legenda_mostra_o_fim_da_fala_a_partir_de_uma_palavra() {
        assert_eq!(fim_da_legenda("Roda os testes."), "Roda os testes.");
        let longa = "palavra ".repeat(40);
        let fim = fim_da_legenda(longa.trim_end());
        assert!(fim.starts_with("… palavra") && fim.ends_with("palavra") && fim.chars().count() <= 182, "{fim}");
    }

    #[test]
    fn a_fala_vai_para_o_fim_do_que_ja_estava_na_caixa() {
        assert_eq!(juntar("", "Roda os testes."), "Roda os testes.");
        assert_eq!(juntar("Antes disso:", "roda os testes."), "Antes disso: roda os testes.");
        assert_eq!(juntar("Primeira linha\n", "segunda."), "Primeira linha\nsegunda.");
    }
}
