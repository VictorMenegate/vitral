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
//!
//! Noutro computador (dono, 17/12/2026: "em outro computador o negócio de voz não pegou direito"):
//! o microfone abre fora da janela; a falha passageira do aparelho não vira erro; sem som nenhum,
//! a cápsula diz em 2,5 s; o microfone que cai conclui a fala; e cada fala deixa uma linha no
//! registro (`voz::registrar`), que vai no Copiar diagnóstico.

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
    voz::{self, Gravado, Microfone, Som},
};

/// A voz em curso na janela, e para qual painel.
pub(super) struct VozAtiva {
    pub painel: u64,
    /// A conversa que o painel mostrava ao começar a ouvir: a fala é dela, e não da que entrar no
    /// lugar (com "Enviar ao terminar de falar", ia para a errada; revisão de 30/12/2026). `None`: o
    /// painel não tinha conversa, e vale ele.
    chat: Option<String>,
    etapa: Etapa,
    /// Sobe a cada etapa: o que uma tarefa de fundo devolve só vale se ainda for a mesma.
    geracao: u64,
}

enum Etapa {
    /// O modelo de voz descendo (o download é um só no app: `transcricao::Download`).
    Baixando { download: Arc<transcricao::Download> },
    /// O microfone abrindo, fora da thread da janela: um fone Bluetooth leva uns segundos.
    Abrindo,
    /// O microfone aberto, com a transcrição acompanhando e escrevendo na caixa.
    Ouvindo { microfone: Microfone, desde: Instant, ao_vivo: transcricao::AoVivo, ditado: Ditado },
    /// O fim da fala virando texto.
    Transcrevendo { desde: Instant, ditado: Ditado },
}

/// Onde a fala escreve.
#[derive(Debug, PartialEq, Eq)]
enum Destino {
    Caixa(u64),
    /// Nenhum painel mostra mais a conversa dela: o rascunho, que volta para a caixa com a conversa.
    Rascunho(String),
}

/// O destino da fala que começou no painel `painel` com a conversa `chat`, pelos painéis de agora (o
/// id e a conversa de cada um).
fn destino(painel: u64, chat: Option<&str>, paineis: &[(u64, Option<&str>)]) -> Destino {
    let Some(chat) = chat else { return Destino::Caixa(painel) };
    let com_ela = || paineis.iter().filter(|(_, c)| *c == Some(chat)).map(|(id, _)| *id);
    match com_ela().find(|id| *id == painel).or_else(|| com_ela().next()) {
        Some(id) => Destino::Caixa(id),
        None => Destino::Rascunho(chat.to_string()),
    }
}

/// O lado da esfera, em px a 100%.
const LADO_DO_ORBE: f32 = 360.;
/// Quanto o fim da fala pode demorar para virar texto sem aviso nenhum na tela.
const DEMORA_DO_FECHO: Duration = Duration::from_millis(700);
/// De quanto em quanto tempo a caixa recebe o que a transcrição já entendeu.
const ENTRE_ESCRITAS: Duration = Duration::from_millis(150);
/// Menos que isto não é fala: foi um clique duplo no botão.
const FALA_MINIMA: f32 = 0.4;
/// Ouvindo há tanto tempo sem chegar som nenhum, a cápsula diz que o microfone está mudo, sem
/// esperar a pessoa falar tudo e concluir.
const SEM_SOM: Duration = Duration::from_millis(2500);

/// Um número novo para cada etapa: o que uma tarefa de fundo de outra fala traz não vale nesta.
fn proxima_geracao() -> u64 {
    static PROXIMA: AtomicU64 = AtomicU64::new(1);
    PROXIMA.fetch_add(1, Ordering::Relaxed)
}

impl Janela {
    /// O microfone está ouvindo para o painel `painel` (o botão da caixa vira o parar).
    pub(super) fn ouvindo_no_painel(&self, painel: u64) -> bool {
        self.voz.as_ref().is_some_and(|v| v.painel == painel && matches!(v.etapa, Etapa::Ouvindo { .. }))
    }

    /// O botão do microfone: abre a entrada para o painel (baixando o modelo antes, se falta) ou,
    /// já ouvindo, para e manda transcrever.
    pub(super) fn alternar_voz(&mut self, painel: u64, window: &mut Window, cx: &mut Context<Self>) {
        match self.voz.take() {
            Some(voz) if matches!(voz.etapa, Etapa::Ouvindo { .. }) => self.concluir_a_fala(voz, window, cx),
            // Baixando, abrindo ou transcrevendo: o botão espera.
            Some(ocupada) => self.voz = Some(ocupada),
            None if transcricao::modelo_pronto() => self.abrir_microfone(painel, window, cx),
            None => self.baixar_modelo_de_voz(painel, window, cx),
        }
        cx.notify();
    }

    /// Para de ouvir e manda transcrever o que falta.
    fn concluir_a_fala(&mut self, voz: VozAtiva, window: &mut Window, cx: &mut Context<Self>) {
        let (onde, a_vista) = self.destino_da_fala(&voz);
        let VozAtiva { painel, chat, etapa: Etapa::Ouvindo { microfone, ao_vivo, mut ditado, .. }, .. } = voz else {
            return;
        };
        let nome = microfone.nome().map(str::to_string);
        let som = microfone.som();
        let gravado = microfone.fechar();
        let curta = gravado.segundos() < FALA_MINIMA;
        if !curta && !gravado.mudo() && gravado.tem_voz() {
            let geracao = proxima_geracao();
            let como_foi = linha_do_registro(&gravado, &som, nome.as_deref());
            self.voz = Some(VozAtiva { painel, chat, etapa: Etapa::Transcrevendo { desde: Instant::now(), ditado }, geracao });
            return self.transcrever_fala(geracao, gravado, como_foi, ao_vivo, window, cx);
        }
        // Nada a transcrever: a caixa volta ao que era.
        self.ditar(&onde, &mut ditado, "", false, window, cx);
        if curta {
            return;
        }
        // Sem som, ou só o zumbido de um microfone que não está captando: dizer qual é, em vez de
        // transcrever o silêncio. Quem trocou de conversa sem falar não precisa saber.
        let mudo = gravado.mudo();
        voz::registrar(&format!("{}: {}", linha_do_registro(&gravado, &som, nome.as_deref()), if mudo { "sem som" } else { "só ruído" }));
        if a_vista {
            let frase = match (mudo, nome) {
                (true, Some(nome)) => tr!("O microfone “{nome}” não captou som. {o_que_fazer}", nome = nome, o_que_fazer = trocar_de_microfone()),
                (true, None) => tr!("O microfone não captou som. {o_que_fazer}", o_que_fazer = trocar_de_microfone()),
                (false, Some(nome)) => tr!("O microfone “{nome}” só mandou ruído. {o_que_fazer}", nome = nome, o_que_fazer = trocar_de_microfone()),
                (false, None) => tr!("O microfone só mandou ruído. {o_que_fazer}", o_que_fazer = trocar_de_microfone()),
            };
            window.push_notification(aviso(Tom::Erro, frase).chave("voz"), cx);
        }
    }

    /// Abre a entrada no fundo e, pronta, começa a ouvir.
    fn abrir_microfone(&mut self, painel: u64, window: &mut Window, cx: &mut Context<Self>) {
        let geracao = proxima_geracao();
        self.voz = Some(VozAtiva { painel, chat: None, etapa: Etapa::Abrindo, geracao });
        let escolhido = self.motor.as_ref().map(|m| m.read(cx).config.microfone.clone()).unwrap_or_default();
        cx.spawn_in(window, async move |this, cx| {
            let aberto = cx.background_executor().spawn(async move { Microfone::abrir(&escolhido) }).await;
            let ouvindo = this.update_in(cx, |this, window, cx| {
                // O Esc enquanto abria: o microfone que chegou se fecha sozinho.
                if !this.voz.as_ref().is_some_and(|v| v.geracao == geracao) {
                    return false;
                }
                cx.notify();
                match aberto {
                    Ok(microfone) => {
                        // O painel que fechou enquanto o microfone abria: não há onde escrever.
                        let Some(chat) = this.paineis.iter().find(|p| p.id == painel).map(|p| p.chat.clone()) else {
                            this.voz = None;
                            return false;
                        };
                        let ao_vivo = transcricao::AoVivo::comecar(microfone.som());
                        let ditado = Ditado::novo(&this.texto_do(&Destino::Caixa(painel), cx));
                        this.voz = Some(VozAtiva { painel, chat, etapa: Etapa::Ouvindo { microfone, desde: Instant::now(), ao_vivo, ditado }, geracao });
                        true
                    }
                    Err(erro) => {
                        this.voz = None;
                        voz::registrar(&format!("{}: não abriu ({erro})", quando()));
                        window.push_notification(aviso(Tom::Erro, erro).chave("voz"), cx);
                        false
                    }
                }
            });
            // Enquanto esta fala durar, o que já foi entendido vai para a caixa.
            while ouvindo.is_ok() && *ouvindo.as_ref().unwrap_or(&false) {
                cx.background_executor().timer(ENTRE_ESCRITAS).await;
                if !this.update_in(cx, |this, window, cx| this.acompanhar_fala(geracao, window, cx)).unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    /// Onde a fala de `voz` escreve agora, e se ainda é a caixa em que ela começou, à vista.
    fn destino_da_fala(&self, voz: &VozAtiva) -> (Destino, bool) {
        let paineis: Vec<_> = self.paineis.iter().map(|p| (p.id, p.chat.as_deref())).collect();
        let onde = destino(voz.painel, voz.chat.as_deref(), &paineis);
        let a_vista = onde == Destino::Caixa(voz.painel) && paineis.iter().any(|(id, _)| *id == voz.painel);
        (onde, a_vista)
    }

    /// O que está escrito no destino da fala.
    fn texto_do(&self, onde: &Destino, cx: &App) -> String {
        let texto = match onde {
            Destino::Caixa(painel) => self.paineis.iter().find(|p| p.id == *painel).map(|p| p.composer.read(cx).value().to_string()),
            Destino::Rascunho(chat) => self.rascunhos.get(chat).cloned(),
        };
        texto.unwrap_or_default()
    }

    /// Põe no destino da fala o que o ditado manda para `fala`, se mudou. Com `foco`, a caixa também
    /// ganha o foco (o fim da fala); sem ele, só o texto muda (a fala em curso não tira o foco de
    /// onde a pessoa estiver).
    fn ditar(&mut self, onde: &Destino, ditado: &mut Ditado, fala: &str, foco: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(novo) = ditado.passo(&self.texto_do(onde, cx), fala) else {
            return;
        };
        match onde {
            Destino::Caixa(painel) if foco => self.escrever_na_caixa(*painel, &novo, window, cx),
            Destino::Caixa(painel) => {
                if let Some(composer) = self.paineis.iter().find(|p| p.id == *painel).map(|p| p.composer.clone()) {
                    composer.update(cx, |c, cx| super::composer::por_texto(c, novo, window, cx));
                    cx.notify();
                }
            }
            // A conversa apagada no meio da fala leva o rascunho junto.
            Destino::Rascunho(chat) if self.titulo_da(chat, cx).is_some() => {
                self.guardar_rascunho(chat.clone(), novo, cx);
                self.vista_da_lista.update(cx, |_, cx| cx.notify());
            }
            Destino::Rascunho(_) => {}
        }
    }

    fn titulo_da(&self, chat: &str, cx: &App) -> Option<String> {
        self.motor.as_ref()?.read(cx).chat(chat).map(|c| c.titulo.clone())
    }

    /// Uma volta do acompanhamento: escreve na caixa o que a transcrição já entendeu. Devolve se
    /// a fala `geracao` ainda está sendo ouvida (senão, quem chama para).
    fn acompanhar_fala(&mut self, geracao: u64, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(mut voz) = self.voz.take() else {
            return false;
        };
        let (onde, a_vista) = self.destino_da_fala(&voz);
        let parou = match &mut voz.etapa {
            Etapa::Ouvindo { microfone, desde, ao_vivo, ditado } if voz.geracao == geracao => {
                let fala = ao_vivo.texto().lock().unwrap_or_else(|e| e.into_inner()).clone();
                self.ditar(&onde, ditado, &fala, false, window, cx);
                // O microfone caiu no meio (saiu da tomada), ou a fala chegou ao máximo: conclui com
                // o que já foi dito, em vez de seguir "ouvindo" nada.
                match microfone.som().erro() {
                    Some(erro) => Some(aviso(Tom::Erro, erro)),
                    None if desde.elapsed() >= voz::TETO_DA_FALA => Some(aviso(Tom::Info, tr!("Parei de ouvir: uma fala vai até dez minutos."))),
                    None => None,
                }
            }
            // É outra fala, ou ela já se concluiu.
            _ => {
                self.voz = Some(voz);
                return false;
            }
        };
        // Outra conversa entrou no painel (ou ele fechou): a fala se conclui na dela.
        if a_vista && parou.is_none() {
            self.voz = Some(voz);
            return true;
        }
        self.concluir_a_fala(voz, window, cx);
        if let Some(aviso) = parou {
            window.push_notification(aviso.chave("voz-parou"), cx);
        }
        cx.notify();
        false
    }

    /// A primeira fala: baixa o modelo no fundo e, pronto, abre o microfone. Se já há um download
    /// em curso (a pessoa tinha cancelado), volta a ele.
    fn baixar_modelo_de_voz(&mut self, painel: u64, window: &mut Window, cx: &mut Context<Self>) {
        let (geracao, download) = (proxima_geracao(), transcricao::Download::do_modelo());
        self.voz = Some(VozAtiva { painel, chat: None, etapa: Etapa::Baixando { download: download.clone() }, geracao });
        cx.spawn_in(window, async move |this, cx| {
            let baixado = cx.background_executor().spawn(async move { download.esperar() }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                if !this.voz.as_ref().is_some_and(|v| v.geracao == geracao) {
                    return;
                }
                this.voz = None;
                match baixado {
                    Ok(()) => this.abrir_microfone(painel, window, cx),
                    Err(erro) => {
                        voz::registrar(&format!("{}: {erro}", quando()));
                        window.push_notification(aviso(Tom::Erro, erro).chave("voz"), cx)
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Transcreve no fundo o fim da fala e fecha o texto na caixa em que ela começou, com o cursor
    /// depois dele.
    fn transcrever_fala(
        &mut self,
        geracao: u64,
        gravado: Gravado,
        como_foi: String,
        ao_vivo: transcricao::AoVivo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            // O que a transcrição ao vivo já confirmou fica; só o fim da fala é transcrito agora.
            let texto = cx
                .background_executor()
                .spawn(async move {
                    let comeco = Instant::now();
                    let texto = ao_vivo.terminar(&gravado);
                    let fim = match &texto {
                        Ok(texto) => format!("{} letras", texto.chars().count()),
                        Err(erro) => erro.clone(),
                    };
                    voz::registrar(&format!("{como_foi}: {fim}, fechou em {:.1} s, ritmo {:.2}", comeco.elapsed().as_secs_f32(), transcricao::ritmo()));
                    texto
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                // O Esc no meio largou esta fala.
                if !this.voz.as_ref().is_some_and(|v| v.geracao == geracao) {
                    return;
                }
                let Some(voz) = this.voz.take() else { return };
                let (onde, a_vista) = this.destino_da_fala(&voz);
                let VozAtiva { painel, chat, etapa: Etapa::Transcrevendo { mut ditado, .. }, .. } = voz else {
                    return;
                };
                match texto {
                    Ok(texto) => {
                        // A mensagem já foi enviada (a caixa esvaziou) antes de o fim da fala
                        // chegar: ele não volta para a caixa vazia.
                        if !(this.texto_do(&onde, cx).is_empty() && !ditado.escrito.is_empty()) {
                            this.ditar(&onde, &mut ditado, &texto, a_vista, window, cx);
                            if texto.is_empty() {
                                // O aviso de baixo diz.
                            } else if a_vista {
                                this.enviar_a_fala(painel, window, cx);
                            } else if let Some(conversa) = chat.and_then(|c| this.titulo_da(&c, cx)) {
                                // Quem saiu da conversa no meio da fala não a vê mais na caixa.
                                window.push_notification(aviso(Tom::Info, tr!("A fala ficou na caixa de “{conversa}”.", conversa = conversa)).chave("voz"), cx);
                            }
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

    /// Com "Enviar ao concluir", a fala que virou texto vai sozinha, como se fosse o Enter. Com um
    /// pedido de permissão aberto, não: mandar um texto nega o pedido, e isso é escolha sua.
    fn enviar_a_fala(&mut self, painel: u64, window: &mut Window, cx: &mut Context<Self>) {
        let vai = self.motor.as_ref().is_some_and(|m| {
            let m = m.read(cx);
            let chat = self.paineis.iter().find(|p| p.id == painel).and_then(|p| p.chat.as_deref());
            m.config.voz_envia && chat.is_some_and(|c| !matches!(super::composer::enter_no_turno(m, c), super::composer::Enter::RespondePedido(_)))
        });
        if vai {
            self.enviar_pela_caixa(painel, false, window, cx);
        }
    }

    /// Esc (ou o X embaixo da esfera) com a voz em curso: larga a fala, e a caixa volta ao que
    /// era antes dela. Devolve se havia o que largar. O download do modelo segue no fundo, só não
    /// abre o microfone no fim.
    pub(super) fn cancelar_voz(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(voz) = self.voz.take() else {
            return false;
        };
        let (onde, _) = self.destino_da_fala(&voz);
        if let Etapa::Ouvindo { mut ditado, .. } | Etapa::Transcrevendo { mut ditado, .. } = voz.etapa {
            self.ditar(&onde, &mut ditado, "", false, window, cx);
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
            Etapa::Abrindo => (Arc::new(Som::default()), Instant::now(), None, None),
            Etapa::Baixando { download } => (Arc::new(Som::default()), Instant::now(), Some(download.clone()), None),
        };
        let ouvindo = matches!(voz.etapa, Etapa::Ouvindo { .. });
        let abrindo = matches!(voz.etapa, Etapa::Abrindo);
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
                    let fechando = !ouvindo && !abrindo && baixando.is_none();
                    if fechando && passou < DEMORA_DO_FECHO {
                        return div().into_any_element();
                    }
                    let relogio = format!("{}:{:02}", passou.as_secs() / 60, passou.as_secs() % 60);
                    let mudo = ouvindo && passou > SEM_SOM && !som.ouviu();
                    let (rotulo, numero): (SharedString, Option<String>) = match &baixando {
                        Some(download) => {
                            let por_cento = download.feito() * 100 / transcricao::tamanho_do_modelo().max(1);
                            (tr!("Baixando a voz (670 MB)"), Some(format!("{por_cento}%")))
                        }
                        None if abrindo => (tr!("Abrindo o microfone…"), None),
                        None if mudo => (tr!("Sem som"), Some(relogio)),
                        None if ouvindo => (tr!("Ouvindo"), Some(relogio)),
                        None => (tr!("Transcrevendo"), Some(relogio)),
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
                                .child(div().min_w_0().truncate().text_color(if mudo { Cores::espera() } else { Cores::texto() }).child(rotulo))
                                .children(numero.map(|n| div().flex_none().pr(esp::E8).font_family(FONTE_MONO).tabular().text_color(Cores::tenue()).child(n)))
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

/// O que fazer com um microfone que não capta, pelo lugar onde ele se escolhe.
fn trocar_de_microfone() -> SharedString {
    if voz::ESCOLHE_A_ENTRADA { tr!("Escolha outro em Configurações > Conversas > Voz.") } else { tr!("Troque a entrada de áudio do sistema e fale de novo.") }
}

fn quando() -> String {
    format!("{} · {}", chrono::Local::now().format("%d/%m/%Y %H:%M"), crate::atualizacao::VERSAO)
}

/// Como foi a fala, para o registro (`voz::registrar`): o aparelho e os níveis, nunca o texto.
fn linha_do_registro(gravado: &Gravado, som: &Som, nome: Option<&str>) -> String {
    let extra = match (som.avisos(), som.trocou()) {
        (0, _) => String::new(),
        (n, true) => format!(", {n} avisos (a entrada mudou no meio)"),
        (n, false) => format!(", {n} avisos"),
    };
    format!(
        "{} · {} ({}) · {:.1} s, pico {:.0} dB, voz {:.0} dB{extra}",
        quando(),
        nome.unwrap_or("sem nome"),
        som.formato(),
        gravado.segundos(),
        gravado.pico_db(),
        gravado.nivel_da_voz_db()
    )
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
    use super::{Destino, Ditado, destino, juntar};

    #[test]
    fn a_fala_e_da_conversa_em_que_comecou() {
        // No lugar: a caixa do painel.
        assert_eq!(destino(1, Some("a"), &[(1, Some("a")), (2, Some("b"))]), Destino::Caixa(1));
        // Outra conversa entrou no painel: o rascunho da dela, ou o painel para onde ela foi.
        assert_eq!(destino(1, Some("a"), &[(1, Some("c")), (2, Some("b"))]), Destino::Rascunho("a".into()));
        assert_eq!(destino(1, Some("a"), &[(1, Some("c")), (2, Some("a"))]), Destino::Caixa(2));
        assert_eq!(destino(1, Some("a"), &[]), Destino::Rascunho("a".into()));
        // O painel sem conversa ainda: vale ele, também depois de a mensagem criar uma.
        assert_eq!(destino(1, None, &[(1, Some("nova"))]), Destino::Caixa(1));
    }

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
