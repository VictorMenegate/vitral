//! A mensagem por voz na janela: o botão do microfone da caixa abre a entrada (`crate::voz`) e,
//! enquanto ela ouve, a esfera aparece no meio da conversa do painel (`componentes::orbe`) e o
//! que já foi entendido vai sendo escrito na própria caixa, depois do que estava nela (dono,
//! 27/11/2026: "o texto tem que ir aparecendo no campo de texto mesmo"; antes era uma legenda
//! embaixo da esfera). Embaixo da esfera ficam o Concluir, que para de ouvir e deixa o texto na
//! caixa para revisar e enviar, e o cancelar, que devolve a caixa ao que era (dono, no mesmo dia:
//! "tem que ter um jeito de parar sem cancelar, tipo um botão"). Ao concluir a esfera some na
//! hora: o texto já está na caixa, e o fim da fala (se ainda faltar) entra em seguida. Uma fala
//! por vez na janela.
//!
//! Na primeira vez o modelo de voz é baixado (670 MB), com o progresso no lugar do relógio.

use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use std::time::{Duration, Instant};

use gpui_kit::component::{WindowExt as _, h_flex, v_flex};
use gpui_kit::*;

use super::{
    Janela,
    componentes::{ChaveAviso as _, TamanhoBotao, Tom, aviso, botao_icone, botao_primario, orbe::orbe_da_voz, vista_viva::em_vista_propria},
    movimento,
};
use crate::{
    tema::{Cores, FONTE_MONO, Lucide, Tipo as _, esp, r, raio},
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
    /// O microfone aberto, com a transcrição acompanhando e escrevendo na caixa.
    Ouvindo { microfone: Microfone, desde: Instant, ao_vivo: transcricao::AoVivo, ditado: Ditado },
    /// O fim da fala virando texto.
    Transcrevendo { desde: Instant, ditado: Ditado },
}

/// O lado da esfera, em px a 100%.
const LADO_DO_ORBE: f32 = 360.;
/// Quanto o fim da fala pode demorar para virar texto sem aviso nenhum na tela.
const DEMORA_DO_FECHO: Duration = Duration::from_millis(700);
/// De quanto em quanto tempo a caixa recebe o que a transcrição já entendeu.
const ENTRE_ESCRITAS: Duration = Duration::from_millis(150);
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
            Some(VozAtiva { painel: do_painel, etapa: Etapa::Ouvindo { microfone, ao_vivo, mut ditado, .. }, geracao }) => {
                let nome = microfone.nome().map(str::to_string);
                let gravado = microfone.fechar();
                let vale = gravado.segundos() >= FALA_MINIMA && !gravado.mudo() && gravado.tem_voz();
                if !vale {
                    // Nada a transcrever: a caixa volta ao que era.
                    self.ditar(do_painel, &mut ditado, "", false, window, cx);
                }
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
                    self.voz = Some(VozAtiva { painel: do_painel, etapa: Etapa::Transcrevendo { desde: Instant::now(), ditado }, geracao: geracao + 1 });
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
                let ditado = Ditado::novo(&self.texto_da_caixa(painel, cx));
                self.voz = Some(VozAtiva { painel, etapa: Etapa::Ouvindo { microfone, desde: Instant::now(), ao_vivo, ditado }, geracao });
                // Enquanto esta fala durar, o que já foi entendido vai para a caixa.
                cx.spawn_in(window, async move |this, cx| {
                    loop {
                        cx.background_executor().timer(ENTRE_ESCRITAS).await;
                        if !this.update_in(cx, |this, window, cx| this.acompanhar_fala(painel, geracao, window, cx)).unwrap_or(false) {
                            break;
                        }
                    }
                })
                .detach();
            }
            Err(erro) => window.push_notification(aviso(Tom::Erro, erro).chave("voz"), cx),
        }
    }

    /// O que está escrito na caixa do painel.
    fn texto_da_caixa(&self, painel: u64, cx: &App) -> String {
        self.paineis.iter().find(|p| p.id == painel).map(|p| p.composer.read(cx).value().to_string()).unwrap_or_default()
    }

    /// Põe na caixa do painel o que o ditado manda para a fala `fala`, se mudou. Com `foco`, a
    /// caixa também ganha o foco (o fim da fala); sem ele, só o texto muda (a fala em curso não
    /// tira o foco de onde a pessoa estiver).
    fn ditar(&mut self, painel: u64, ditado: &mut Ditado, fala: &str, foco: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(novo) = ditado.passo(&self.texto_da_caixa(painel, cx), fala) else {
            return;
        };
        if foco {
            self.escrever_na_caixa(painel, &novo, window, cx);
        } else if let Some(composer) = self.paineis.iter().find(|p| p.id == painel).map(|p| p.composer.clone()) {
            composer.update(cx, |c, cx| super::composer::por_texto(c, novo, window, cx));
            cx.notify();
        }
    }

    /// Uma volta do acompanhamento: escreve na caixa o que a transcrição já entendeu. Devolve se
    /// a fala `geracao` ainda está sendo ouvida (senão, quem chama para).
    fn acompanhar_fala(&mut self, painel: u64, geracao: u64, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(mut voz) = self.voz.take() else {
            return false;
        };
        let segue = voz.geracao == geracao && voz.painel == painel;
        if let (true, Etapa::Ouvindo { ao_vivo, ditado, .. }) = (segue, &mut voz.etapa) {
            let fala = ao_vivo.texto().lock().unwrap_or_else(|e| e.into_inner()).clone();
            self.ditar(painel, ditado, &fala, false, window, cx);
        }
        let segue = segue && matches!(voz.etapa, Etapa::Ouvindo { .. });
        self.voz = Some(voz);
        segue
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

    /// Transcreve no fundo o fim da fala e fecha o texto na caixa do painel, com o cursor depois
    /// dele.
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
                let Some(VozAtiva { etapa: Etapa::Transcrevendo { mut ditado, .. }, .. }) = this.voz.take() else {
                    return;
                };
                match texto {
                    Ok(texto) => {
                        // A mensagem já foi enviada (a caixa esvaziou) antes de o fim da fala
                        // chegar: ele não volta para a caixa vazia.
                        if !(this.texto_da_caixa(painel, cx).is_empty() && !ditado.escrito.is_empty()) {
                            this.ditar(painel, &mut ditado, &texto, true, window, cx);
                        }
                        if texto.is_empty() {
                            window.push_notification(aviso(Tom::Info, tr!("Ouvi som, mas não entendi nenhuma palavra.")).chave("voz"), cx);
                        }
                    }
                    // O que a transcrição ao vivo já tinha escrito fica na caixa.
                    Err(erro) => window.push_notification(aviso(Tom::Erro, erro).chave("voz"), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Esc (ou o X embaixo da esfera) com a voz em curso: larga a fala, e a caixa volta ao que
    /// era antes dela. Devolve se havia o que largar. O download do modelo segue no fundo, só não
    /// abre o microfone no fim.
    pub(super) fn cancelar_voz(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(voz) = self.voz.take() else {
            return false;
        };
        if let Etapa::Ouvindo { mut ditado, .. } | Etapa::Transcrevendo { mut ditado, .. } = voz.etapa {
            self.ditar(voz.painel, &mut ditado, "", false, window, cx);
        }
        cx.notify();
        true
    }

    /// A esfera da voz no meio da conversa do painel, enquanto a voz é dele, com os controles
    /// embaixo: numa vista própria, que se redesenha sozinha a cada quadro sem avisar a conversa.
    pub(super) fn orbe_do_painel(&self, painel: u64, cx: &Context<Self>) -> Option<AnyElement> {
        let voz = self.voz.as_ref().filter(|v| v.painel == painel)?;
        // O que muda a cada quadro vem destas: o som (parado fora do ouvir) e o relógio.
        let (som, desde, baixando, entrada) = match &voz.etapa {
            Etapa::Ouvindo { microfone, desde, .. } => (microfone.som(), *desde, None, microfone.nome().map(SharedString::new)),
            Etapa::Transcrevendo { desde, .. } => (Arc::new(Som::default()), *desde, None, None),
            Etapa::Baixando { feito } => (Arc::new(Som::default()), Instant::now(), Some(feito.clone()), None),
        };
        let ouvindo = matches!(voz.etapa, Etapa::Ouvindo { .. });
        let geracao = voz.geracao;
        let janela = cx.entity().downgrade();
        Some(
            movimento::com_estado(move |_, cx| {
                let janela = janela.clone();
                em_vista_propria(format!("voz-{painel}"), StyleRefinement::default().size_full(), geracao, cx, move |window, cx| {
                    movimento::quadro_seguinte(window, cx);
                    let passou = desde.elapsed();
                    // Depois do Concluir o texto já está na caixa: a esfera some na hora, e o
                    // aviso de que o fim da fala ainda está virando texto só aparece se demorar.
                    let fechando = !ouvindo && baixando.is_none();
                    if fechando && passou < DEMORA_DO_FECHO {
                        return div().into_any_element();
                    }
                    let relogio = format!("{}:{:02}", passou.as_secs() / 60, passou.as_secs() % 60);
                    let (rotulo, numero): (SharedString, String) = match (&baixando, som.erro()) {
                        (Some(feito), _) => {
                            let por_cento = feito.load(Ordering::Relaxed) * 100 / transcricao::tamanho_do_modelo().max(1);
                            (tr!("Baixando o modelo de voz (670 MB)"), format!("{por_cento}%"))
                        }
                        (None, Some(erro)) => (erro.into(), relogio),
                        (None, None) if ouvindo => (tr!("Ouvindo"), relogio),
                        (None, None) => (tr!("Transcrevendo"), relogio),
                    };
                    // O ponto vermelho de "gravando", que pulsa devagar.
                    let pulso = 0.55 + 0.45 * (passou.as_secs_f32() * 3.2).sin();
                    let concluir = ouvindo.then(|| {
                        let janela = janela.clone();
                        botao_primario(("voz-concluir", painel as usize), None, tr!("Concluir"), TamanhoBotao::Caixa, window, cx).on_click(move |_, window, cx| {
                            let _ = janela.update(cx, |this, cx| this.alternar_voz(painel, window, cx));
                        })
                    });
                    let cancelar = {
                        let janela = janela.clone();
                        botao_icone(("voz-cancelar", painel as usize), Lucide::X, tr!("Cancelar"), TamanhoBotao::Caixa, window, cx).on_click(move |_, window, cx| {
                            let _ = janela.update(cx, |this, cx| this.cancelar_voz(window, cx));
                        })
                    };
                    v_flex()
                        .size_full()
                        .items_center()
                        .justify_center()
                        .gap(esp::E8)
                        .children((!fechando).then(|| div().flex_none().size(r(LADO_DO_ORBE)).max_w_full().child(orbe_da_voz(som.clone(), passou.as_secs_f64()))))
                        // Os controles numa cápsula só: o estado à esquerda, os botões à direita.
                        .child(
                            h_flex()
                                .flex_none()
                                .h(r(38.))
                                .max_w_full()
                                .pl(esp::E16)
                                .pr(esp::E6)
                                .gap(esp::E8)
                                .rounded(raio::de(38.))
                                .bg(Cores::preto())
                                .border_1()
                                .border_color(Cores::fio())
                                .occlude()
                                .text_size(r(12.5))
                                .children(ouvindo.then(|| div().flex_none().size(r(8.)).rounded(raio::de(8.)).bg(Cores::vermelho()).opacity(pulso)))
                                .child(div().min_w_0().truncate().text_color(Cores::texto()).child(rotulo))
                                .child(div().flex_none().pr(esp::E8).font_family(FONTE_MONO).tabular().text_color(Cores::tenue()).child(numero))
                                .children(concluir)
                                .child(cancelar),
                        )
                        // Qual microfone está ouvindo: com um fone Bluetooth ligado, a entrada do
                        // sistema muda sem a pessoa ver.
                        .children(entrada.clone().map(|nome| div().flex_none().max_w(r(280.)).truncate().text_size(r(11.5)).text_color(Cores::tenue()).child(nome)))
                        .into_any_element()
                })
            })
            .into_any_element(),
        )
    }
}

/// O que a fala escreve na caixa enquanto é dita: a caixa mostra o que já estava nela (`base`) e,
/// depois, a fala até agora, que a cada passo pode mudar no fim (a frase em curso é provisória).
/// Se a pessoa mexer na caixa no meio da fala, o que ela deixou vira a base nova.
struct Ditado {
    base: String,
    /// Quantas letras do começo da fala não entram: já estavam na caixa quando a pessoa a editou.
    pulo: usize,
    /// A fala do último passo.
    fala: String,
    /// O que o último passo deixou na caixa.
    escrito: String,
}

impl Ditado {
    fn novo(na_caixa: &str) -> Self {
        Ditado { base: na_caixa.to_string(), pulo: 0, fala: String::new(), escrito: na_caixa.to_string() }
    }

    /// A fala passou a ser `fala`, e na caixa está `na_caixa`: devolve o que escrever nela, ou
    /// `None` se já está certo.
    fn passo(&mut self, na_caixa: &str, fala: &str) -> Option<String> {
        if na_caixa != self.escrito {
            // A pessoa mexeu. Se a fala segue inteira no fim, o que vem antes é a base nova;
            // senão ela editou a própria fala: tudo o que está lá fica, e só entra o que vier.
            let mostrado = depois_de(&self.fala, self.pulo);
            match na_caixa.strip_suffix(mostrado.as_str()).filter(|_| !mostrado.is_empty()) {
                Some(antes) => self.base = antes.strip_suffix(' ').unwrap_or(antes).to_string(),
                None => {
                    self.base = na_caixa.to_string();
                    self.pulo = self.fala.chars().count();
                }
            }
        }
        self.fala = fala.to_string();
        let mostrar = depois_de(fala, self.pulo);
        let novo = if mostrar.is_empty() { self.base.clone() } else { juntar(&self.base, &mostrar) };
        self.escrito = novo.clone();
        (novo != na_caixa).then_some(novo)
    }
}

/// A fala sem as `pulo` primeiras letras (e sem o espaço que sobrar na frente).
fn depois_de(fala: &str, pulo: usize) -> String {
    fala.chars().skip(pulo).collect::<String>().trim_start().to_string()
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
    use super::{Ditado, juntar};

    #[test]
    fn a_fala_vai_sendo_escrita_na_caixa_depois_do_que_ja_estava() {
        let mut d = Ditado::novo("Antes disso:");
        // Sem fala ainda, a caixa fica como está.
        assert_eq!(d.passo("Antes disso:", ""), None);
        assert_eq!(d.passo("Antes disso:", "roda os"), Some("Antes disso: roda os".into()));
        // A frase em curso muda no fim: a caixa acompanha.
        assert_eq!(d.passo("Antes disso: roda os", "Roda os testes."), Some("Antes disso: Roda os testes.".into()));
        assert_eq!(d.passo("Antes disso: Roda os testes.", "Roda os testes."), None);
        // Cancelar (a fala vazia) devolve a caixa ao que era.
        assert_eq!(d.passo("Antes disso: Roda os testes.", ""), Some("Antes disso:".into()));
        // Caixa vazia: só a fala.
        let mut d = Ditado::novo("");
        assert_eq!(d.passo("", "Oi."), Some("Oi.".into()));
        assert_eq!(d.passo("Oi.", ""), Some(String::new()));
    }

    #[test]
    fn quem_mexe_na_caixa_no_meio_da_fala_nao_perde_o_que_escreveu() {
        // Mexeu antes da fala: o começo novo fica, a fala segue no fim.
        let mut d = Ditado::novo("Antes:");
        d.passo("Antes:", "roda os");
        assert_eq!(d.passo("Depois: roda os", "roda os testes"), Some("Depois: roda os testes".into()));
        assert_eq!(d.passo("Depois: roda os testes", ""), Some("Depois:".into()));
        // Mexeu na própria fala (ou enviou a mensagem): o que está lá fica, e só entra o que vier.
        let mut d = Ditado::novo("");
        d.passo("", "roda os");
        assert_eq!(d.passo("rode os", "roda os"), None);
        assert_eq!(d.passo("rode os", "roda os testes"), Some("rode os testes".into()));
        let mut d = Ditado::novo("");
        d.passo("", "primeira frase.");
        assert_eq!(d.passo("", "primeira frase. segunda"), Some("segunda".into()));
    }

    #[test]
    fn a_fala_vai_para_o_fim_do_que_ja_estava_na_caixa() {
        assert_eq!(juntar("", "Roda os testes."), "Roda os testes.");
        assert_eq!(juntar("Antes disso:", "roda os testes."), "Antes disso: roda os testes.");
        assert_eq!(juntar("Primeira linha\n", "segunda."), "Primeira linha\nsegunda.");
    }
}
