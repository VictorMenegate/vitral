//! A página que o agente usa, em cima da caixa da conversa dele (estudo do OpenBot, 30/11/2026: lá
//! a conversa avisa "abriu tal página"). Enquanto ele age nela, a faixa cresce e vira a página ao
//! vivo, com o cursor dele, o que ele faz agora e os dois passos de antes: dá para acompanhar sem
//! sair da conversa (dono, 17/12/2026: "mais integrado à interface e útil para ver o que está
//! fazendo"). Parado, ela volta a uma linha: a miniatura, o título e o Ver.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{
    Janela,
    componentes::{TamanhoBotao, botao_fantasma, botao_icone, metal},
    movimento::{self, Curva},
    navegador::{alvo_a_mostrar, chave_da_miniatura, cursor_sobre_a_pagina, icone_do_passo, tem_pagina, texto_do_passo, titulo_da_pagina},
};
use crate::{
    escolhas::{Previa, na_tela},
    modelo::agora,
    motor::Motor,
    navegador::{Acao, Estado, Foto, Navegador},
    tema::{Cores, FONTE_MONO, Lucide, esp, r, raio},
};

/// A altura da miniatura com a página parada.
const PARADA: f32 = 30.;
/// A altura do vídeo com o agente na página, na caixa larga e na estreita.
const AO_VIVO: (f32, f32) = (112., 76.);
/// O vídeo na proporção da página, sem passar disto (a 100%).
const LARGURA_MAXIMA: f32 = 190.;
/// Quanto depois da última ação a faixa continua ao vivo (s): entre uma ação e outra ele pensa, e a
/// faixa não fica abrindo e fechando.
const SEGUE_AO_VIVO: u64 = 45;
/// De quanto em quanto tempo o vídeo se refaz aqui: a caixa inteira se desenha junto.
const RITMO: Duration = Duration::from_millis(200);

/// O que uma faixa mostrou por último: quando muda, o painel dela se refaz.
#[derive(Clone, Default, PartialEq)]
pub(super) struct Mostrado {
    foto: u64,
    acao: Option<Acao>,
    contorno: bool,
    ao_vivo: bool,
}

/// O agente está usando a página agora: o turno roda e a última ação dele nela é recente. Com a
/// prévia em "Uma linha", a faixa nunca cresce.
fn ao_vivo(estado: &Estado, rodando: bool) -> bool {
    na_tela().previa == Previa::AoVivo && rodando && estado.acao.as_ref().is_some_and(|a| a.em_curso || agora().saturating_sub(a.quando) < SEGUE_AO_VIVO)
}

/// O tamanho do vídeo na altura `altura`: na proporção da página, sem passar da largura máxima.
fn tamanho_do_video(pagina: (u32, u32), altura: f32) -> (f32, f32) {
    let proporcao = pagina.0.max(1) as f32 / pagina.1.max(1) as f32;
    let largura = altura * proporcao;
    if largura > LARGURA_MAXIMA { (LARGURA_MAXIMA, LARGURA_MAXIMA / proporcao) } else { (largura, altura) }
}

/// A foto reduzida a `largura` por `altura` (px da tela): o quadro inteiro encolhido pela placa de
/// vídeo saía serrilhado neste tamanho.
fn reduzida(foto: &Foto, largura: u32, altura: u32) -> Vec<u8> {
    match image::RgbaImage::from_raw(foto.largura, foto.altura, foto.bgra.as_ref().clone()) {
        Some(inteira) => image::imageops::thumbnail(&inteira, largura, altura).into_raw(),
        None => vec![0; (largura * altura * 4) as usize],
    }
}

impl Janela {
    /// A faixa aparece: o chat tem uma página aberta, ela não está à vista na direita e você não a
    /// ocultou.
    fn faixa_a_vista(&self, motor: &Motor, chat: &str, estado: &Estado) -> bool {
        let na_direita = self.navegador_no_painel
            && self.aba_visivel(motor) == super::abas_direita::AbaDireita::Navegador
            && (self.direita_visivel() || self.gaveta == Some(super::Gaveta::Direita));
        // "Prévia na conversa: Não" (Configurações › Navegador).
        na_tela().previa != Previa::Nada && !na_direita && tem_pagina(estado) && !self.faixas_do_navegador_fechadas.contains(&chave_da_faixa(chat, estado))
    }

    /// As faixas ao vivo acompanham o vídeo da página: devolve as abas que precisam mandá-lo e
    /// refaz o painel da que mudou. Chamada 10 vezes por segundo (`acompanhar_miniaturas`).
    pub(super) fn acompanhar_faixas(&mut self, navegador: &Arc<Navegador>, cx: &mut Context<Self>) -> Vec<String> {
        // Com outra tela por cima das conversas, nenhuma faixa está à vista.
        let Some(motor) = self.motor.clone().filter(|_| self.navegador.is_none() && self.time.is_none() && self.quadro.is_none()) else {
            return Vec::new();
        };
        let abertas = navegador.donos();
        let mut ao_vivo_agora = Vec::new();
        let mut mudaram = Vec::new();
        for painel in &self.paineis {
            let Some(chat) = painel.chat.as_ref().filter(|c| abertas.contains(c)) else { continue };
            let estado = navegador.estado(chat);
            let motor = motor.read(cx);
            let vivo = self.faixa_a_vista(motor, chat, &estado) && ao_vivo(&estado, motor.execucao(chat).rodando());
            if vivo {
                ao_vivo_agora.push(chat.clone());
            }
            let mostrado = Mostrado {
                foto: estado.foto.as_ref().filter(|_| vivo).map_or(0, |f| f.versao),
                contorno: vivo && estado.acao.as_ref().and_then(alvo_a_mostrar).is_some(),
                acao: estado.acao,
                ao_vivo: vivo,
            };
            let muda = match self.faixas_ao_vivo.get(&painel.id) {
                // Só o vídeo andou: no ritmo da faixa. O que o agente faz aparece na hora.
                Some((antes, quando)) if (Mostrado { foto: mostrado.foto, ..antes.clone() }) == mostrado => antes.foto != mostrado.foto && quando.elapsed() >= RITMO,
                _ => true,
            };
            if muda {
                mudaram.push((painel.id, mostrado, painel.cartao.clone()));
            }
        }
        for (painel, mostrado, cartao) in mudaram {
            self.faixas_ao_vivo.insert(painel, (mostrado, Instant::now()));
            cartao.update(cx, |_, cx| cx.notify());
        }
        ao_vivo_agora
    }

    /// A faixa da página em cima da caixa de um chat.
    pub(super) fn faixa_do_navegador(&self, motor: &Motor, chat: &str, estreita: bool, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        let navegador = motor.navegador_aberto()?;
        if !navegador.donos().iter().any(|d| d == chat) {
            return None;
        }
        let estado = navegador.estado(chat);
        if !self.faixa_a_vista(motor, chat, &estado) {
            return None;
        }
        let vivo = ao_vivo(&estado, motor.execucao(chat).rodando());
        // Sem a primeira foto ainda, a faixa fica numa linha: um quadro preto daquele tamanho não
        // mostra nada.
        let com_video = vivo && estado.foto.is_some();
        let altura_viva = if estreita { AO_VIVO.1 } else { AO_VIVO.0 };
        let (titulo, site) = (titulo_da_pagina(&estado), crate::navegacao::site(&estado.url).unwrap_or_default());
        // A página que ainda não disse o título é o próprio site.
        let site = if site == titulo { String::new() } else { site };
        let (para_ver, para_abrir, para_flutuar, para_fechar) = (chat.to_string(), chat.to_string(), chat.to_string(), chave_da_faixa(chat, &estado));

        // O que está escrito ao lado: ao vivo, a página e os últimos passos, o de agora aceso;
        // parada, o título e o site numa linha.
        let texto = if com_video {
            let quantos = if estreita { 2 } else { 3 };
            let passos: Vec<AnyElement> = estado
                .passos
                .iter()
                .enumerate()
                .skip(estado.passos.len().saturating_sub(quantos))
                .map(|(i, passo)| {
                    // O de agora no destaque; parado, o último claro: é onde ele está.
                    let cor = if passo.em_curso {
                        Cores::destaque_texto()
                    } else if i + 1 == estado.passos.len() {
                        Cores::texto()
                    } else {
                        Cores::apagado()
                    };
                    h_flex()
                        .h(r(19.))
                        .gap(esp::E6)
                        .text_size(r(12.))
                        .text_color(cor)
                        .child(div().flex_none().when(passo.falhou, |s| s.text_color(Cores::vermelho())).child(super::componentes::icone(icone_do_passo(passo.tipo), 12., window)))
                        .child(div().min_w_0().truncate().child(texto_do_passo(passo)))
                        .into_any_element()
                })
                .collect();
            v_flex()
                .flex_1()
                .min_w_0()
                .h(r(altura_viva))
                .justify_between()
                .child(
                    v_flex()
                        .min_w_0()
                        .child(div().min_w_0().truncate().text_size(r(12.5)).text_color(Cores::forte()).child(titulo))
                        .when(!estreita, |s| s.child(div().min_w_0().truncate().font_family(FONTE_MONO).text_size(r(11.)).text_color(Cores::apagado()).child(site))),
                )
                .child(v_flex().min_w_0().children(passos))
                .into_any_element()
        } else {
            h_flex()
                .flex_1()
                .min_w_0()
                .gap(esp::E8)
                .child(div().min_w_0().truncate().text_size(r(12.5)).text_color(Cores::texto()).child(titulo))
                .map(|s| match estado.passos.last().filter(|_| vivo) {
                    Some(passo) => s.child(
                        div()
                            .flex_none()
                            .text_size(r(12.))
                            .text_color(if passo.em_curso { Cores::destaque_texto() } else { Cores::tenue() })
                            .child(texto_do_passo(passo)),
                    ),
                    None if !estreita => s.child(div().flex_none().font_family(FONTE_MONO).text_size(r(11.)).text_color(Cores::apagado()).child(site)),
                    None => s,
                })
                .into_any_element()
        };
        let acoes = h_flex()
            .flex_none()
            .gap(esp::E2)
            .child(
                botao_fantasma("ver-pagina-do-chat", Some(Lucide::Compass.into()), tr!("Ver"), TamanhoBotao::Linha, window, cx)
                    .on_click(cx.listener(move |this, _, window, cx| this.ver_pagina_do_chat(&para_ver.clone(), window, cx))),
            )
            .child(
                botao_icone("flutuar-pagina-do-chat", Lucide::PictureInPicture2, tr!("Deixar flutuando"), TamanhoBotao::Linha, window, cx)
                    .on_click(cx.listener(move |this, _, window, cx| this.abrir_flutuante(para_flutuar.clone(), window, cx))),
            )
            .child(botao_icone("fechar-faixa-do-navegador", Lucide::X, tr!("Ocultar"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.faixas_do_navegador_fechadas.insert(para_fechar.clone());
                    cx.notify();
                },
            )));
        let abrir = cx.listener(move |this, _: &ClickEvent, window, cx| this.ver_pagina_do_chat(&para_abrir.clone(), window, cx));
        let dono = chat.to_string();
        Some(
            movimento::com_estado(move |window, cx| {
                let chave = chave_da_miniatura(&dono);
                // Abre e fecha no mesmo passo da doca: de uma linha à página e de volta.
                let t = movimento::valor(("faixa-ao-vivo", chave as usize), if com_video { 1f32 } else { 0. }, movimento::CARTAO, Curva::Mover, window, cx);
                let pagina = estado.foto.as_ref().map_or((1280, 800), |f| f.pagina);
                let cheio = tamanho_do_video(pagina, altura_viva);
                // Concêntrico com o cartão da faixa.
                let canto = raio::cartao() - esp::E6.to_pixels(window.rem_size());
                let altura = PARADA + (cheio.1 - PARADA).max(0.) * t;
                let largura = altura * cheio.0 / cheio.1;
                let video = match estado.foto.clone() {
                    Some(foto) => {
                        // O cursor e o contorno do agente, no mesmo tamanho do vídeo.
                        let area = Bounds { origin: point(px(0.), px(0.)), size: size(r(largura).to_pixels(window.rem_size()), r(altura).to_pixels(window.rem_size())) };
                        let cursor = estado.acao.as_ref().filter(|_| vivo).and_then(alvo_a_mostrar).and_then(|caixa| cursor_sobre_a_pagina(area, area.origin, &dono, caixa, foto.pagina, window, cx));
                        let real = |lado: f32, window: &Window| (r(lado).to_pixels(window.rem_size()).as_f32() * window.scale_factor()).round().max(1.) as u32;
                        // Reduzida para o tamanho em que vai ficar, não para o do meio da animação.
                        let (l, a) = if com_video { cheio } else { (PARADA * cheio.0 / cheio.1, PARADA) };
                        let (l, a) = (real(l, window).min(foto.largura), real(a, window).min(foto.altura));
                        div()
                            .size_full()
                            .child(
                                canvas(
                                    |_, _, _| {},
                                    move |limites, _, window, cx| {
                                        let guarda = (l, a, chave ^ 0x0300_0000);
                                        metal::pintar_imagem_com_cantos(limites, Corners::all(canto), guarda, (foto.versao, None, 0), window, cx, || reduzida(&foto, l, a));
                                    },
                                )
                                .size_full(),
                            )
                            .children(cursor)
                            .into_any_element()
                    }
                    None => div()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(Cores::tenue())
                        .child(super::componentes::icone(Lucide::Compass, 16., window))
                        .into_any_element(),
                };
                let cartao = h_flex()
                    .w_full()
                    .p(esp::E6)
                    .pr(esp::E8)
                    .gap(esp::E12)
                    .when(com_video, |s| s.items_start())
                    .rounded(raio::cartao())
                    .bg(Cores::cartao_elevado())
                    .child(
                        div()
                            .id("video-da-pagina")
                            .relative()
                            .flex_none()
                            .w(r(largura))
                            .h(r(altura))
                            .rounded(canto)
                            .overflow_hidden()
                            .bg(Cores::preto())
                            .cursor_pointer()
                            .child(video)
                            .child(div().absolute().inset_0().rounded(canto).border_1().border_color(Cores::borda()).hover(|s| s.border_color(Cores::borda_forte())))
                            .on_click(abrir),
                    )
                    .child(texto)
                    .child(acoes);
                // Na coluna da caixa, como o que mais mora junto dela: na largura do painel, ela
                // saía para os lados da conversa.
                super::mensagens::coluna(div(), estreita).flex_none().pb(esp::E6).child(cartao).into_any_element()
            })
            .into_any_element(),
        )
    }
}

/// O que identifica uma faixa ocultada: o chat e o endereço (noutra página ela volta).
fn chave_da_faixa(chat: &str, estado: &Estado) -> String {
    format!("{chat}|{}", estado.url)
}

#[cfg(test)]
mod testes {
    use std::sync::Arc;

    use super::{LARGURA_MAXIMA, SEGUE_AO_VIVO, ao_vivo, reduzida, tamanho_do_video};
    use crate::{
        modelo::agora,
        navegador::{Acao, Estado, Foto, TipoDeAcao},
    };

    fn estado(quando: u64, em_curso: bool) -> Estado {
        Estado {
            url: "https://loja.com".into(),
            acao: Some(Acao { tipo: TipoDeAcao::Clicar, alvo: "Comprar".into(), quando, em_curso, caixa: None, terminou: None, falhou: false }),
            ..Default::default()
        }
    }

    #[test]
    fn a_faixa_so_fica_ao_vivo_com_o_agente_na_pagina() {
        assert!(ao_vivo(&estado(0, true), true));
        assert!(ao_vivo(&estado(agora(), false), true));
        // Parado há tempo, com o turno acabado ou sem nenhuma ação dele: uma linha.
        assert!(!ao_vivo(&estado(agora() - SEGUE_AO_VIVO - 1, false), true));
        assert!(!ao_vivo(&estado(agora(), false), false));
        assert!(!ao_vivo(&Estado::default(), true));
    }

    #[test]
    fn o_video_fica_na_proporcao_da_pagina() {
        assert_eq!(tamanho_do_video((1280, 800), 112.), (179.2, 112.));
        let (largura, altura) = tamanho_do_video((1920, 800), 112.);
        assert!(largura == LARGURA_MAXIMA && (altura - 79.17).abs() < 0.1);
        // Como celular: em pé.
        assert!(tamanho_do_video((390, 844), 112.).0 < 60.);
    }

    #[test]
    fn a_foto_reduzida_tem_o_tamanho_pedido() {
        let foto = Foto { versao: 1, largura: 4, altura: 2, pagina: (4, 2), bgra: Arc::new(vec![9; 32]) };
        assert_eq!(reduzida(&foto, 2, 1), vec![9; 8]);
        // Uma foto pela metade não derruba o app.
        let torta = Foto { bgra: Arc::new(vec![9; 5]), ..foto };
        assert_eq!(reduzida(&torta, 2, 1).len(), 8);
    }
}
