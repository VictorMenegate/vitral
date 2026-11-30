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
    componentes::{TamanhoBotao, botao_fantasma, botao_icone, botao_primario, metal},
};
use crate::{
    motor::Motor,
    navegador::{ALTURA, LARGURA, Navegador, Pedido},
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
        let foco = endereco.read(cx).focus_handle(cx);
        window.focus(&foco, cx);
        // Com um chat usando o navegador, a tela abre na aba dele: é para ver o que o bot vê.
        // Com um chat esperando você numa página, na dele antes de qualquer outra.
        let donos = navegador.donos();
        let pedindo = motor.read(cx).chat_pedindo_ajuda().filter(|c| donos.contains(c));
        let dono = pedindo.or_else(|| donos.into_iter().find(|d| !d.is_empty())).unwrap_or_default();
        navegador.olhar(Some(&dono));
        TelaDoNavegador { motor, janela, navegador, dono, endereco, foco: cx.focus_handle(), vista: Vista::default(), area: Rc::new(Cell::new(Bounds::default())), _assinaturas: vec![ao_enter], _relogio: relogio }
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

    /// Passa a mostrar a aba de `dono`.
    fn ver(&mut self, dono: String, window: &mut Window, cx: &mut Context<Self>) {
        self.navegador.olhar(Some(&dono));
        self.dono = dono;
        self.vista = Vista::default();
        let url = self.navegador.estado(&self.dono).url;
        self.endereco.update(cx, |campo, cx| campo.set_value(if url == "about:blank" { String::new() } else { url }, window, cx));
        cx.notify();
    }

    /// Abre um endereço na sua aba (o `VITRAL_TELA=navegador:<endereço>` da bancada).
    pub(super) fn abrir(&mut self, endereco: &str) {
        self.navegador.pedir("", Pedido::Abrir(endereco.to_string()));
    }

    fn fechar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let _ = self.janela.update(cx, |j, cx| j.fechar_quadro(window, cx));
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
    fn abas(&self, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        let donos = self.navegador.donos();
        if !donos.iter().any(|d| !d.is_empty()) {
            return None;
        }
        let motor = self.motor.read(cx);
        let mut todos = vec![String::new()];
        todos.extend(donos.into_iter().filter(|d| !d.is_empty()));
        let abas: Vec<AnyElement> = todos
            .into_iter()
            .map(|dono| {
                let escolhida = dono == self.dono;
                let nome: SharedString = if dono.is_empty() { tr!("Você") } else { motor.chat(&dono).map(|c| c.titulo.clone()).unwrap_or_else(|| dono.clone()).into() };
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
                    .max_w(r(220.))
                    .h(r(28.))
                    .pl(esp::E12)
                    .pr(if dono.is_empty() { esp::E12 } else { esp::E2 })
                    .gap(esp::E4)
                    .rounded(raio::controle())
                    .cursor_pointer()
                    .when(escolhida, |s| s.bg(Cores::selecao()))
                    .when(!escolhida, |s| s.hover(|s| s.bg(Cores::hover())))
                    .child(div().min_w_0().truncate().text_size(r(12.5)).text_color(if escolhida { Cores::texto() } else { Cores::tenue() }).child(nome))
                    .children(fechar)
                    .on_click(cx.listener(move |this, _, window, cx| this.ver(para_ver.clone(), window, cx)))
                    .into_any_element()
            })
            .collect();
        Some(h_flex().id("abas-do-navegador").flex_none().w_full().px(esp::E12).pt(esp::E8).gap(esp::E4).overflow_x_scroll().children(abas).into_any_element())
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
            .child(botao_fantasma("navegador-voltar", None, tr!("Voltar"), TamanhoBotao::Linha, window, cx).on_click(pedir(|| Pedido::Voltar)))
            .child(botao_fantasma("navegador-avancar", None, tr!("Avançar"), TamanhoBotao::Linha, window, cx).on_click(pedir(|| Pedido::Avancar)))
            .child(botao_icone("navegador-recarregar", Lucide::RotateCcw, tr!("Recarregar"), TamanhoBotao::Linha, window, cx).on_click(pedir(|| Pedido::Recarregar)))
            .child(div().flex_1().min_w_0().child(Input::new(&self.endereco).small()))
            .children(estado.carregando.then(|| div().flex_none().metadado().text_color(Cores::tenue()).child(tr!("Abrindo…"))))
            .child(botao_icone("fechar-navegador", Lucide::X, tr!("Voltar às conversas"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(|this, _, window, cx| this.fechar(window, cx))));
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
        v_flex().size_full().children(self.abas(window, cx)).child(barra).children(self.faixa_da_ajuda(window, cx)).children(linha_de_erro).child(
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
    }
}

impl Janela {
    /// O item Navegador da lista: abre o navegador embutido no lugar das conversas, ou volta a
    /// elas se já está aberto.
    pub(super) fn abrir_navegador(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.navegador.is_some() {
            self.fechar_quadro(window, cx);
            return;
        }
        let Some(motor) = self.motor.clone() else {
            return;
        };
        (self.quadro, self.time) = (None, None);
        let janela = cx.entity().downgrade();
        self.navegador = Some(cx.new(|cx| TelaDoNavegador::new(motor, janela, window, cx)));
        // O item da lista acende (a lista é uma vista em cache).
        self.vista_da_lista.update(cx, |_, cx| cx.notify());
        cx.notify();
    }

    /// Um chat pediu para você assumir a página dele (`navegador_pedir_ajuda`): o navegador vem
    /// para a frente, na aba dele. É o caso em que o navegador "precisa" aparecer sozinho.
    pub(super) fn ver_pagina_do_chat(&mut self, chat: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.navegador.is_none() {
            self.abrir_navegador(window, cx);
        }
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
