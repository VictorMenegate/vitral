//! A tela do navegador embutido (o item **Navegador** da lista), no lugar das conversas como as
//! Ideias e os Bots: em cima, as abas (a sua e a de cada chat que usa o navegador), depois
//! voltar, avançar, recarregar e o endereço; embaixo, a página da aba escolhida.
//!
//! A página é a foto que `crate::navegador` tira do Chromium sem janela, pintada inteira e sem
//! deformar. O clique, a roda e o teclado de quem está com o foco nela vão para a página, no
//! ponto certo. Você vê a aba de um bot enquanto ele trabalha, e pode mexer nela.

use std::{cell::Cell, rc::Rc, sync::Arc, time::Duration};

use gpui_kit::component::{
    Sizable as _, h_flex,
    input::{Input, InputEvent, InputState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{
    Janela,
    componentes::{
        TamanhoBotao, botao_fantasma, botao_icone, botao_primario, metal,
        rosto::{Olhar, rosto},
    },
};
use crate::{
    motor::Motor,
    navegador::{ALTURA, Acao, LARGURA, Navegador, Pedido, TipoDeAcao},
    tema::{Cores, Lucide, Tipo as _, esp, r, raio},
};

/// De quanto em quanto tempo a tela confere se há foto nova.
const CONFERIR_A_CADA: Duration = Duration::from_millis(200);

/// O que a tela mostrou por último: quando muda, ela redesenha.
#[derive(Clone, Default, PartialEq)]
struct Vista {
    foto: u64,
    url: String,
    erro: Option<String>,
    carregando: bool,
    donos: Vec<String>,
    /// O pedido de ajuda aberto na aba à vista (o chat espera você fazer algo na página).
    ajuda: Option<String>,
}

pub(super) struct TelaDoNavegador {
    motor: Entity<Motor>,
    janela: WeakEntity<Janela>,
    navegador: Arc<Navegador>,
    /// A aba à vista: "" é a sua; o id de um chat, a dele.
    dono: String,
    endereco: Entity<InputState>,
    /// A caixa de falar com o chat dono da aba sem sair da página (a doca do OpenBot).
    mensagem: Entity<InputState>,
    /// O chat que está à vista ao lado (a janela conta a cada desenho): com o dono da aba à vista,
    /// a caixa flutuante não aparece, que a dele está ali do lado.
    pub(super) chat_ao_lado: Option<String>,
    /// O foco da página: com ele, o teclado vai para ela.
    foco: FocusHandle,
    vista: Vista,
    /// Onde a foto foi pintada no último quadro: leva o clique ao ponto certo da página.
    area: Rc<Cell<Bounds<Pixels>>>,
    _assinaturas: Vec<Subscription>,
    _relogio: Task<()>,
}

/// O ponto da página (em pontos dela) debaixo de `posicao`, se o ponteiro está em cima da foto.
fn ponto_da_pagina(area: Bounds<Pixels>, posicao: Point<Pixels>) -> Option<(f32, f32)> {
    let (largura, altura) = (area.size.width.as_f32(), area.size.height.as_f32());
    if largura <= 1. || altura <= 1. {
        return None;
    }
    let (x, y) = ((posicao.x - area.origin.x).as_f32() / largura, (posicao.y - area.origin.y).as_f32() / altura);
    ((0. ..=1.).contains(&x) && (0. ..=1.).contains(&y)).then_some((x * LARGURA as f32, y * ALTURA as f32))
}

/// A tecla que não escreve letra, como a página a espera: o nome e o código.
fn tecla_especial(tecla: &str) -> Option<(&'static str, i64)> {
    Some(match tecla {
        "enter" => ("Enter", 13),
        "backspace" => ("Backspace", 8),
        "tab" => ("Tab", 9),
        "escape" => ("Escape", 27),
        "delete" => ("Delete", 46),
        "left" => ("ArrowLeft", 37),
        "up" => ("ArrowUp", 38),
        "right" => ("ArrowRight", 39),
        "down" => ("ArrowDown", 40),
        "pageup" => ("PageUp", 33),
        "pagedown" => ("PageDown", 34),
        "home" => ("Home", 36),
        "end" => ("End", 35),
        _ => return None,
    })
}

impl TelaDoNavegador {
    fn new(motor: Entity<Motor>, janela: WeakEntity<Janela>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let navegador = motor.update(cx, |m, _| m.navegador());
        navegador.olhar(Some(""));
        navegador.pedir("", Pedido::Acordar);
        let endereco = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Endereço ou busca (Enter abre)")));
        let ao_enter = cx.subscribe_in(&endereco, window, |this, campo, evento: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = evento {
                let texto = campo.read(cx).value().to_string();
                this.navegador.pedir(&this.dono, Pedido::Abrir(texto));
                // O foco passa para a página: o teclado segue nela, e o campo mostra onde ela parou.
                window.focus(&this.foco, cx);
                this.vista.url.clear();
            }
        });
        let relogio = cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(CONFERIR_A_CADA).await;
                if this.update_in(cx, |tela, window, cx| tela.conferir(window, cx)).is_err() {
                    break;
                }
            }
        });
        let mensagem = cx.new(|cx| InputState::new(window, cx));
        let ao_mandar = cx.subscribe_in(&mensagem, window, |this, campo, evento: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = evento {
                let texto = campo.read(cx).value().to_string();
                if !texto.trim().is_empty() && !this.dono.is_empty() {
                    let chat = this.dono.clone();
                    this.motor.update(cx, |m, cx| m.enviar_do_usuario(&chat, texto, Vec::new(), crate::modelo::Reforco::default(), cx));
                    campo.update(cx, |c, cx| c.set_value("", window, cx));
                }
            }
        });
        let foco = endereco.read(cx).focus_handle(cx);
        window.focus(&foco, cx);
        // Com um chat usando o navegador, a tela abre na aba dele: é para ver o que o bot vê.
        // Com um chat esperando você numa página, na dele antes de qualquer outra.
        let donos = navegador.donos();
        let pedindo = motor.read(cx).chat_pedindo_ajuda().filter(|c| donos.contains(c));
        let dono = pedindo.or_else(|| donos.into_iter().find(|d| !d.is_empty())).unwrap_or_default();
        navegador.olhar(Some(&dono));
        let mut tela = TelaDoNavegador {
            motor,
            janela,
            navegador,
            dono: String::new(),
            endereco,
            mensagem,
            chat_ao_lado: None,
            foco: cx.focus_handle(),
            vista: Vista::default(),
            area: Rc::new(Cell::new(Bounds::default())),
            _assinaturas: vec![ao_enter, ao_mandar],
            _relogio: relogio,
        };
        tela.dono = dono;
        tela.acertar_dica_da_mensagem(window, cx);
        tela
    }

    /// Há foto nova, a página mudou de endereço ou uma aba abriu ou fechou: a tela redesenha, e o
    /// campo do endereço acompanha (menos com você escrevendo nele).
    fn conferir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let estado = self.navegador.estado(&self.dono);
        let agora = Vista { foto: estado.foto.as_ref().map_or(0, |f| f.versao), url: estado.url, erro: estado.erro, carregando: estado.carregando, donos: self.navegador.donos(), ajuda: self.motor.read(cx).ajuda_no_navegador(&self.dono).map(|(pedido, _)| pedido) };
        if agora == self.vista {
            return;
        }
        // A aba à vista fechou (o bot terminou e ela ficou parada): volta para a sua.
        if !self.dono.is_empty() && !agora.donos.contains(&self.dono) {
            self.ver(String::new(), window, cx);
            return;
        }
        // Com a sua aba em branco, a aba que um agente acabou de abrir vem para a frente: é ela
        // que se quer ver.
        if self.dono.is_empty()
            && matches!(agora.url.as_str(), "" | "about:blank")
            && let Some(nova) = agora.donos.iter().find(|d| !d.is_empty() && !self.vista.donos.contains(d)).cloned()
            && !self.vista.donos.is_empty()
        {
            self.ver(nova, window, cx);
            return;
        }
        // Com o foco no campo e algo escrito nele, é você escrevendo: o endereço não entra por cima.
        let escrevendo = self.endereco.read(cx).focus_handle(cx).is_focused(window) && !self.endereco.read(cx).value().is_empty();
        if agora.url != self.vista.url && !escrevendo && agora.url != "about:blank" {
            let url = agora.url.clone();
            self.endereco.update(cx, |campo, cx| campo.set_value(url, window, cx));
        }
        self.vista = agora;
        cx.notify();
    }

    /// A faixa do pedido de ajuda: o chat da aba à vista espera você fazer algo na página (a
    /// senha, o código, o CAPTCHA). "Pronto" devolve a página a ele; o que você digitou não vai.
    fn faixa_da_ajuda(&self, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        let motor = self.motor.read(cx);
        let (pedido, motivo) = motor.ajuda_no_navegador(&self.dono)?;
        let quem = motor.chat(&self.dono).map(|c| c.titulo.clone()).unwrap_or_default();
        let responder = |permitir: bool| {
            let (motor, pedido) = (self.motor.clone(), pedido.clone());
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| motor.update(cx, |m, cx| m.responder_permissao(&pedido, permitir, None, cx))
        };
        Some(
            h_flex()
                .flex_none()
                .mx(esp::E12)
                .mb(esp::E8)
                .px(esp::E12)
                .py(esp::E8)
                .gap(esp::E8)
                .rounded(raio::controle())
                .bg(Cores::cartao_elevado())
                .child(div().flex_1().min_w_0().text_size(r(13.)).line_height(r(19.)).text_color(Cores::texto()).child(tr!("{quem} pede você nesta página: {motivo}", quem = quem, motivo = motivo)))
                .child(botao_fantasma("ajuda-nao-vou", None, tr!("Não vou fazer"), TamanhoBotao::Linha, window, cx).on_click(responder(false)))
                .child(botao_primario("ajuda-pronto", None, tr!("Pronto"), TamanhoBotao::Linha, window, cx).on_click(responder(true)))
                .into_any_element(),
        )
    }

    /// Quem é o dono de uma aba: o nome (o do bot, o título do chat, ou "Você") e o bot, se é o
    /// chat de um.
    fn quem(&self, dono: &str, cx: &App) -> (SharedString, Option<crate::bots::Bot>) {
        if dono.is_empty() {
            return (tr!("Você"), None);
        }
        let motor = self.motor.read(cx);
        let chat = motor.chat(dono);
        let bot = chat.and_then(|c| motor.bot_do_chat(c)).cloned();
        let nome = bot.as_ref().map(|b| b.nome.clone()).or_else(|| chat.map(|c| c.titulo.clone())).unwrap_or_else(|| dono.to_string());
        (nome.into(), bot)
    }

    /// A dica da caixa de falar com o dono da aba à vista.
    fn acertar_dica_da_mensagem(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (nome, _) = self.quem(&self.dono.clone(), cx);
        let dica = tr!("Mensagem para {nome}", nome = nome);
        self.mensagem.update(cx, |c, cx| c.set_placeholder(dica, window, cx));
    }

    /// Passa a mostrar a aba de `dono`.
    fn ver(&mut self, dono: String, window: &mut Window, cx: &mut Context<Self>) {
        self.navegador.olhar(Some(&dono));
        self.dono = dono;
        self.acertar_dica_da_mensagem(window, cx);
        self.vista = Vista::default();
        let url = self.navegador.estado(&self.dono).url;
        self.endereco.update(cx, |campo, cx| campo.set_value(if url == "about:blank" { String::new() } else { url }, window, cx));
        cx.notify();
    }

    /// Abre um endereço na sua aba (o `VITRAL_TELA=navegador:<endereço>` da bancada).
    pub(super) fn abrir(&mut self, endereco: &str) {
        self.navegador.pedir("", Pedido::Abrir(endereco.to_string()));
    }

    fn fechar(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let _ = self.janela.update(cx, |j, cx| j.fechar_navegador(cx));
    }

    fn tecla(&mut self, evento: &KeyDownEvent, cx: &mut Context<Self>) {
        let tecla = &evento.keystroke;
        let pedir = |pedido: Pedido| self.navegador.pedir(&self.dono, pedido);
        // Ctrl+A e Ctrl+V valem na página; o resto com Ctrl, Alt ou a tecla do sistema é atalho
        // do Vitral e passa adiante.
        if tecla.modifiers.control && !tecla.modifiers.alt && !tecla.modifiers.shift {
            match tecla.key.as_str() {
                "a" => pedir(Pedido::SelecionarTudo),
                "v" => match cx.read_from_clipboard().and_then(|item| item.text()) {
                    Some(texto) if !texto.is_empty() => pedir(Pedido::Texto(texto)),
                    _ => return,
                },
                _ => return,
            }
            cx.stop_propagation();
            return;
        }
        if tecla.modifiers.control || tecla.modifiers.alt || tecla.modifiers.platform {
            return;
        }
        if let Some((nome, codigo)) = tecla_especial(&tecla.key) {
            // O Shift vai junto (Shift+Tab volta um campo).
            pedir(Pedido::Tecla { nome, codigo, modificadores: if tecla.modifiers.shift { 8 } else { 0 } });
            cx.stop_propagation();
            return;
        }
        let texto = tecla.key_char.clone().or_else(|| (tecla.key == "space").then(|| " ".to_string()));
        if let Some(texto) = texto.filter(|t| !t.is_empty() && !t.chars().any(char::is_control)) {
            pedir(Pedido::Texto(texto));
            cx.stop_propagation();
        }
    }

    /// As abas: a sua e a de cada chat com página aberta. Só aparece quando há mais que a sua.
    /// As abas: a sua e a de cada chat, com o rosto do bot (ou o símbolo do chat), o nome e o
    /// título da página.
    fn abas(&self, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        let donos = self.navegador.donos();
        if !donos.iter().any(|d| !d.is_empty()) {
            return None;
        }
        let mut todos = vec![String::new()];
        todos.extend(donos.into_iter().filter(|d| !d.is_empty()));
        let abas: Vec<AnyElement> = todos
            .into_iter()
            .map(|dono| {
                let escolhida = dono == self.dono;
                let (nome, bot) = self.quem(&dono, cx);
                let titulo = self.navegador.estado(&dono).titulo;
                let marca: AnyElement = match &bot {
                    Some(b) => rosto(b, 16., Olhar::Parado).into_any_element(),
                    None => div().text_color(Cores::tenue()).child(super::componentes::icone(if dono.is_empty() { Lucide::Compass } else { Lucide::MessageCircle }, 14., window)).into_any_element(),
                };
                let chave: SharedString = format!("aba-do-navegador-{dono}").into();
                let (para_ver, para_fechar) = (dono.clone(), dono.clone());
                let fechar = (!dono.is_empty()).then(|| {
                    let chave_x: SharedString = format!("fechar-aba-{dono}").into();
                    botao_icone(chave_x, Lucide::X, tr!("Fechar a aba"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.navegador.fechar_aba(&para_fechar);
                        cx.notify();
                    }))
                });
                h_flex()
                    .id(chave)
                    .flex_none()
                    .max_w(r(260.))
                    .h(r(30.))
                    .pl(esp::E8)
                    .pr(if dono.is_empty() { esp::E12 } else { esp::E2 })
                    .gap(esp::E6)
                    .rounded(raio::controle())
                    .cursor_pointer()
                    .when(escolhida, |s| s.bg(Cores::selecao()))
                    .when(!escolhida, |s| s.hover(|s| s.bg(Cores::hover())))
                    .child(marca)
                    .child(div().flex_none().text_size(r(12.5)).font_weight(FontWeight::MEDIUM).text_color(if escolhida { Cores::forte() } else { Cores::texto() }).child(nome))
                    .children((!titulo.is_empty()).then(|| div().min_w_0().truncate().text_size(r(12.)).text_color(Cores::tenue()).child(titulo)))
                    .children(fechar)
                    .on_click(cx.listener(move |this, _, window, cx| this.ver(para_ver.clone(), window, cx)))
                    .into_any_element()
            })
            .collect();
        Some(h_flex().id("abas-do-navegador").flex_none().w_full().px(esp::E12).pt(esp::E8).gap(esp::E4).overflow_x_scroll().children(abas).into_any_element())
    }

    /// A linha do que o agente faz agora na aba (ou acabou de fazer).
    fn linha_da_acao(&self, acao: &Acao, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        if self.dono.is_empty() || (!acao.em_curso && crate::modelo::agora().saturating_sub(acao.quando) > 20) {
            return None;
        }
        let (quem, bot) = self.quem(&self.dono, cx);
        let alvo = crate::bots::uma_linha(&acao.alvo, 60);
        let texto = match (acao.tipo, acao.em_curso) {
            (TipoDeAcao::Abrir, true) => tr!("{quem} está abrindo {alvo}", quem = quem, alvo = alvo),
            (TipoDeAcao::Abrir, false) => tr!("{quem} abriu {alvo}", quem = quem, alvo = alvo),
            (TipoDeAcao::Ler, true) => tr!("{quem} está lendo a página", quem = quem),
            (TipoDeAcao::Ler, false) => tr!("{quem} leu a página", quem = quem),
            (TipoDeAcao::Clicar, true) => tr!("{quem} está clicando em “{alvo}”", quem = quem, alvo = alvo),
            (TipoDeAcao::Clicar, false) => tr!("{quem} clicou em “{alvo}”", quem = quem, alvo = alvo),
            (TipoDeAcao::Digitar, true) => tr!("{quem} está escrevendo em “{alvo}”", quem = quem, alvo = alvo),
            (TipoDeAcao::Digitar, false) => tr!("{quem} escreveu em “{alvo}”", quem = quem, alvo = alvo),
            (TipoDeAcao::Foto, _) => tr!("{quem} tirou uma foto da página", quem = quem),
        };
        Some(
            h_flex()
                .flex_none()
                .mx(esp::E12)
                .mb(esp::E8)
                .px(esp::E12)
                .h(r(30.))
                .gap(esp::E8)
                .rounded(raio::controle())
                .bg(Cores::cartao_elevado())
                .children(bot.as_ref().map(|b| rosto(b, 18., if acao.em_curso { Olhar::Trabalhando } else { Olhar::Parado })))
                .child(div().min_w_0().truncate().text_size(r(12.5)).text_color(if acao.em_curso { Cores::destaque_texto() } else { Cores::tenue() }).child(texto))
                .into_any_element(),
        )
    }
}

impl Drop for TelaDoNavegador {
    fn drop(&mut self) {
        // Sem tela, nenhuma aba tira fotos (os agentes continuam podendo usá-las).
        self.navegador.olhar(None);
    }
}

impl Render for TelaDoNavegador {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let estado = self.navegador.estado(&self.dono);
        let pedir = |pedido: fn() -> Pedido| {
            let (navegador, dono) = (self.navegador.clone(), self.dono.clone());
            move |_: &ClickEvent, _: &mut Window, _: &mut App| navegador.pedir(&dono, pedido())
        };
        let barra = h_flex()
            .flex_none()
            .h(r(44.))
            .px(esp::E12)
            .gap(esp::E4)
            .child(botao_icone("navegador-voltar", Lucide::ChevronLeft, tr!("Voltar"), TamanhoBotao::Linha, window, cx).on_click(pedir(|| Pedido::Voltar)))
            .child(botao_icone("navegador-avancar", Lucide::ChevronRight, tr!("Avançar"), TamanhoBotao::Linha, window, cx).on_click(pedir(|| Pedido::Avancar)))
            .child(botao_icone("navegador-recarregar", Lucide::RotateCcw, tr!("Recarregar"), TamanhoBotao::Linha, window, cx).on_click(pedir(|| Pedido::Recarregar)))
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(esp::E6)
                    .pl(esp::E8)
                    .rounded(raio::controle())
                    .bg(Cores::caixa_preta())
                    .child(div().flex_none().text_color(Cores::tenue()).child(super::componentes::icone(if estado.url.starts_with("https://") { Lucide::LockKeyholeOpen } else { Lucide::Compass }, 13., window)))
                    .child(div().flex_1().min_w_0().child(Input::new(&self.endereco).small().appearance(false))),
            )
            .children(estado.carregando.then(|| div().flex_none().metadado().text_color(Cores::tenue()).child(tr!("Abrindo…"))))
            .children((!self.dono.is_empty()).then(|| {
                let chat = self.dono.clone();
                botao_icone("ver-o-chat", Lucide::MessageCircle, tr!("Ver o chat"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(move |this, _, window, cx| {
                    let chat = chat.clone();
                    let _ = this.janela.update(cx, |j, cx| j.selecionar(Some(chat), window, cx));
                }))
            }))
            .child(botao_icone("fechar-navegador", Lucide::X, tr!("Fechar o navegador"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(|this, _, window, cx| this.fechar(window, cx))));
        let aviso = |texto: SharedString, erro: bool| {
            v_flex().size_full().items_center().justify_center().p(esp::E24).child(div().max_w(r(460.)).text_center().text_size(r(13.)).line_height(r(20.)).text_color(if erro { Cores::vermelho() } else { Cores::tenue() }).child(texto))
        };
        // O erro de uma ação (um endereço que não abre) fica numa linha em cima da página que já
        // estava aberta; sem página ainda, no meio.
        let linha_de_erro = estado.foto.as_ref().and(estado.erro.clone()).map(|erro| div().flex_none().px(esp::E12).pb(esp::E6).metadado().text_color(Cores::vermelho()).child(erro));
        let pagina = match (estado.foto, estado.erro) {
            (None, Some(erro)) => aviso(erro.into(), true).into_any_element(),
            // A primeira página leva alguns segundos (o navegador sobe junto): a tela diz que está
            // abrindo, em vez de continuar pedindo um endereço.
            (None, None) if estado.carregando => aviso(tr!("Abrindo a página…"), false).into_any_element(),
            (None, None) => aviso(tr!("Escreva um endereço acima. Os chats e os bots também abrem páginas aqui."), false).into_any_element(),
            (Some(foto), _) => {
                let area = self.area.clone();
                canvas(
                    |_, _, _| {},
                    move |limites, _, window, cx| {
                        // A página inteira, sem deformar, no alto e no meio da largura.
                        let escala = (limites.size.width.as_f32() / foto.largura as f32).min(limites.size.height.as_f32() / foto.altura as f32);
                        let tamanho = size(px(foto.largura as f32 * escala), px(foto.altura as f32 * escala));
                        let onde = Bounds { origin: point(limites.origin.x + (limites.size.width - tamanho.width) / 2., limites.origin.y), size: tamanho };
                        area.set(onde);
                        // A cópia da foto para o atlas só acontece quando a versão muda, e a
                        // versão só muda quando a página muda.
                        metal::pintar_imagem_guardada(onde, (foto.largura, foto.altura, 0x0b07), (foto.versao, None, 0), window, cx, || foto.bgra.as_ref().clone());
                    },
                )
                .size_full()
                .into_any_element()
            }
        };
        let linha_da_acao = estado.acao.as_ref().and_then(|a| self.linha_da_acao(a, window, cx));
        // A caixa de falar com o dono da aba, flutuando em cima da página (a doca do OpenBot).
        let caixa = (!self.dono.is_empty() && self.chat_ao_lado.as_deref() != Some(self.dono.as_str())).then(|| {
            let (_, bot) = self.quem(&self.dono, cx);
            div().absolute().bottom(esp::E16).left_0().right_0().flex().justify_center().child(
                h_flex()
                    .w_full()
                    .max_w(r(560.))
                    .mx(esp::E16)
                    .h(r(44.))
                    .pl(esp::E12)
                    .pr(esp::E6)
                    .gap(esp::E8)
                    .rounded(raio::de(44.))
                    .bg(Cores::cartao_elevado())
                    .border_1()
                    .border_color(Cores::linha())
                    .shadow_lg()
                    .children(bot.as_ref().map(|b| rosto(b, 22., Olhar::Parado)))
                    .child(div().flex_1().min_w_0().child(Input::new(&self.mensagem).appearance(false))),
            )
        });
        v_flex().size_full().relative().children(self.abas(window, cx)).child(barra).children(self.faixa_da_ajuda(window, cx)).children(linha_da_acao).children(linha_de_erro).child(
            div()
                .id("pagina-do-navegador")
                .flex_1()
                .min_h_0()
                .w_full()
                .track_focus(&self.foco)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, evento: &MouseDownEvent, window, cx| {
                        window.focus(&this.foco, cx);
                        if let Some((x, y)) = ponto_da_pagina(this.area.get(), evento.position) {
                            this.navegador.pedir(&this.dono, Pedido::Clique { x, y });
                        }
                    }),
                )
                .on_scroll(cx.listener(|this, evento: &ScrollEvent, window, _| {
                    let dy = -evento.delta.pixel_delta(window.line_height()).y.as_f32();
                    if let Some((x, y)) = ponto_da_pagina(this.area.get(), evento.position) {
                        this.navegador.pedir(&this.dono, Pedido::Rolar { x, y, dy });
                    }
                }))
                .on_key_down(cx.listener(|this, evento: &KeyDownEvent, _, cx| this.tecla(evento, cx)))
                .child(pagina),
        )
        .children(caixa)
    }
}

impl Janela {
    /// Abre o navegador na aba dele do painel da direita, ao lado da conversa (o Ctrl+Shift+B, a
    /// bússola dos bots, o Ver da faixa). O Chromium sobe junto, se ainda não subiu.
    pub(super) fn abrir_navegador(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(motor) = self.motor.clone() else {
            return;
        };
        if self.navegador.is_none() {
            let janela = cx.entity().downgrade();
            self.navegador = Some(cx.new(|cx| TelaDoNavegador::new(motor, janela, window, cx)));
        }
        self.aba_direita = super::abas_direita::AbaDireita::Navegador;
        if !(self.direita_visivel() || self.gaveta == Some(super::Gaveta::Direita)) {
            self.mostrar_direita(window, cx);
        }
        cx.notify();
    }

    /// Fecha o navegador: a aba dele sai da direita, que volta para "Este chat".
    pub(super) fn fechar_navegador(&mut self, cx: &mut Context<Self>) {
        self.navegador = None;
        if self.aba_direita == super::abas_direita::AbaDireita::Navegador {
            self.aba_direita = super::abas_direita::AbaDireita::Chat;
        }
        cx.notify();
    }

    /// O conteúdo da aba do navegador: a faixa das abas da direita e a tela dele.
    pub(super) fn painel_do_navegador(&mut self, motor: &Entity<Motor>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let cabecalho = self.barra_de_abas(motor.read(cx), super::abas_direita::AbaDireita::Navegador, false, "arrastar-navegador", window, cx);
        if let Some(tela) = &self.navegador {
            let ao_lado = self.selecionado.clone();
            tela.update(cx, |t, _| t.chat_ao_lado = ao_lado);
        }
        v_flex()
            .size_full()
            .child(cabecalho)
            .children(self.navegador.clone().map(|tela| div().flex_1().min_h_0().child(tela)))
            .into_any_element()
    }

    /// A faixa em cima da caixa de um chat que abriu uma página no navegador (estudo do OpenBot,
    /// 30/11/2026: lá a conversa avisa "abriu tal página", com Abrir e Ocultar): a miniatura da
    /// página, o título, o que o agente faz nela agora, e o Ver, que abre o navegador na aba dele.
    pub(super) fn faixa_do_navegador(&self, motor: &Motor, chat: &str, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        // Com o navegador já à vista na direita, a faixa não repete.
        if self.navegador.is_some() && self.aba_visivel(motor) == super::abas_direita::AbaDireita::Navegador && (self.direita_visivel() || self.gaveta == Some(super::Gaveta::Direita)) {
            return None;
        }
        let navegador = motor.navegador_aberto()?;
        if !navegador.donos().iter().any(|d| d == chat) {
            return None;
        }
        let estado = navegador.estado(chat);
        if estado.url.is_empty() || estado.url == "about:blank" {
            return None;
        }
        let chave = format!("{chat}|{}", estado.url);
        if self.faixas_do_navegador_fechadas.contains(&chave) {
            return None;
        }
        let titulo = if estado.titulo.trim().is_empty() { crate::navegador::site_do_endereco(&estado.url).unwrap_or_else(|| estado.url.clone()) } else { estado.titulo.clone() };
        let agora: Option<SharedString> = estado.acao.as_ref().filter(|a| a.em_curso).map(|a| match a.tipo {
            TipoDeAcao::Abrir => tr!("abrindo a página…"),
            TipoDeAcao::Ler => tr!("lendo a página…"),
            TipoDeAcao::Clicar => tr!("clicando em “{alvo}”…", alvo = crate::bots::uma_linha(&a.alvo, 40)),
            TipoDeAcao::Digitar => tr!("escrevendo em “{alvo}”…", alvo = crate::bots::uma_linha(&a.alvo, 40)),
            TipoDeAcao::Foto => tr!("tirando uma foto…"),
        });
        let miniatura = estado.foto.clone().map(|foto| {
            canvas(
                |_, _, _| {},
                move |limites, _, window, cx| {
                    metal::pintar_imagem_guardada(limites, (foto.largura, foto.altura, 0x0b08), (foto.versao, None, 0), window, cx, || foto.bgra.as_ref().clone());
                },
            )
            .flex_none()
            .w(r(48.))
            .h(r(30.))
            .rounded(raio::de(12.))
        });
        let (para_ver, para_fechar) = (chat.to_string(), chave);
        Some(
            h_flex()
                .flex_none()
                .mx(esp::E16)
                .mb(esp::E6)
                .px(esp::E8)
                .py(esp::E6)
                .gap(esp::E8)
                .rounded(raio::cartao())
                .bg(Cores::cartao_elevado())
                .children(miniatura)
                .children(estado.foto.is_none().then(|| div().flex_none().text_color(Cores::tenue()).child(super::componentes::icone(Lucide::Compass, 16., window))))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(div().min_w_0().truncate().text_size(r(12.5)).text_color(Cores::texto()).child(tr!("{titulo} aberta no navegador", titulo = titulo)))
                        .children(agora.map(|a| div().min_w_0().truncate().text_size(r(12.)).text_color(Cores::destaque_texto()).child(a))),
                )
                .child(botao_fantasma("ver-pagina-do-chat", Some(Lucide::Compass.into()), tr!("Ver"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(move |this, _, window, cx| this.ver_pagina_do_chat(&para_ver.clone(), window, cx))))
                .child(botao_icone("fechar-faixa-do-navegador", Lucide::X, tr!("Ocultar"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(move |this, _, _, cx| {
                    this.faixas_do_navegador_fechadas.insert(para_fechar.clone());
                    cx.notify();
                })))
                .into_any_element(),
        )
    }

    /// Um chat pediu para você assumir a página dele (`navegador_pedir_ajuda`): o navegador vem
    /// para a frente, na aba dele. É o caso em que o navegador "precisa" aparecer sozinho.
    pub(super) fn ver_pagina_do_chat(&mut self, chat: &str, window: &mut Window, cx: &mut Context<Self>) {
        // A conversa do chat fica à vista, com o navegador ao lado.
        if self.selecionado.as_deref() != Some(chat) {
            self.selecionar(Some(chat.to_string()), window, cx);
        }
        self.abrir_navegador(window, cx);
        if let Some(tela) = self.navegador.clone() {
            tela.update(cx, |tela, cx| {
                if tela.dono != chat {
                    tela.ver(chat.to_string(), window, cx);
                }
            });
        }
    }
}

#[cfg(test)]
mod testes {
    use super::{ponto_da_pagina, tecla_especial};
    use crate::navegador::{ALTURA, LARGURA};
    use gpui_kit::{Bounds, point, px, size};

    #[test]
    fn o_clique_na_foto_vai_ao_ponto_certo_da_pagina() {
        // A foto pintada pela metade do tamanho, a partir de (100, 50).
        let area = Bounds { origin: point(px(100.), px(50.)), size: size(px(640.), px(400.)) };
        assert_eq!(ponto_da_pagina(area, point(px(100.), px(50.))), Some((0., 0.)));
        assert_eq!(ponto_da_pagina(area, point(px(420.), px(250.))), Some((LARGURA as f32 / 2., ALTURA as f32 / 2.)));
        // Fora da foto (a faixa ao lado dela) não é clique na página.
        assert_eq!(ponto_da_pagina(area, point(px(90.), px(60.))), None);
        assert_eq!(ponto_da_pagina(area, point(px(300.), px(500.))), None);
        assert_eq!(ponto_da_pagina(Bounds::default(), point(px(0.), px(0.))), None);
        assert_eq!(tecla_especial("enter"), Some(("Enter", 13)));
        assert_eq!(tecla_especial("a"), None);
    }
}
