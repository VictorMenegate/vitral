//! A tela do navegador embutido (o item **Navegador** da lista), no lugar das conversas como as
//! Ideias e os Bots: em cima, voltar, avançar, recarregar e o endereço; embaixo, a página.
//!
//! A página é a foto que `crate::navegador` tira do Chromium sem janela, pintada inteira e sem
//! deformar. O clique, a roda e o teclado de quem está com o foco nela vão para a página, no
//! ponto certo. É a mesma página que os chats e os bots mexem pelas ferramentas `navegador_*`:
//! o que eles abrem aparece aqui.

use std::{cell::Cell, rc::Rc, sync::Arc, time::Duration};

use gpui_kit::component::{
    Sizable as _, h_flex,
    input::{Input, InputEvent, InputState},
    v_flex,
};
use gpui_kit::*;

use super::{
    Janela,
    componentes::{TamanhoBotao, botao_fantasma, botao_icone, metal},
};
use crate::{
    motor::Motor,
    navegador::{ALTURA, LARGURA, Navegador, Pedido},
    tema::{Cores, Lucide, esp, r},
};

/// De quanto em quanto tempo a tela confere se há foto nova.
const CONFERIR_A_CADA: Duration = Duration::from_millis(200);

pub(super) struct TelaDoNavegador {
    janela: WeakEntity<Janela>,
    navegador: Arc<Navegador>,
    endereco: Entity<InputState>,
    /// O foco da página: com ele, o teclado vai para ela.
    foco: FocusHandle,
    /// O que a tela mostrou por último: a versão da foto, o endereço e o erro.
    vista: (u64, String, Option<String>),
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
        navegador.olhar(true);
        let endereco = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Endereço ou busca (Enter abre)")));
        let ao_enter = cx.subscribe_in(&endereco, window, |this, campo, evento: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = evento {
                let texto = campo.read(cx).value().to_string();
                this.navegador.pedir(Pedido::Abrir(texto));
                // O foco passa para a página: o teclado segue nela, e o campo mostra onde ela parou.
                window.focus(&this.foco, cx);
                this.vista.1.clear();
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
        TelaDoNavegador { janela, navegador, endereco, foco: cx.focus_handle(), vista: (0, String::new(), None), area: Rc::new(Cell::new(Bounds::default())), _assinaturas: vec![ao_enter], _relogio: relogio }
    }

    /// Há foto nova, ou a página mudou de endereço: a tela redesenha, e o campo do endereço
    /// acompanha (menos com você escrevendo nele).
    fn conferir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let estado = self.navegador.estado();
        let agora = (estado.foto.as_ref().map_or(0, |f| f.versao), estado.url.clone(), estado.erro.clone());
        if agora == self.vista {
            return;
        }
        // Com o foco no campo e algo escrito nele, é você escrevendo: o endereço não entra por cima.
        let escrevendo = self.endereco.read(cx).focus_handle(cx).is_focused(window) && !self.endereco.read(cx).value().is_empty();
        if agora.1 != self.vista.1 && !escrevendo && agora.1 != "about:blank" {
            let url = agora.1.clone();
            self.endereco.update(cx, |campo, cx| campo.set_value(url, window, cx));
        }
        self.vista = agora;
        cx.notify();
    }

    /// Abre um endereço (o `VITRAL_TELA=navegador:<endereço>` da bancada).
    pub(super) fn abrir(&mut self, endereco: &str) {
        self.navegador.pedir(Pedido::Abrir(endereco.to_string()));
    }

    fn fechar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let _ = self.janela.update(cx, |j, cx| j.fechar_quadro(window, cx));
    }

    fn tecla(&mut self, evento: &KeyDownEvent, cx: &mut Context<Self>) {
        let tecla = &evento.keystroke;
        // Com Ctrl, Alt ou a tecla do sistema é atalho do Vitral: passa adiante.
        if tecla.modifiers.control || tecla.modifiers.alt || tecla.modifiers.platform {
            return;
        }
        if let Some((nome, codigo)) = tecla_especial(&tecla.key) {
            self.navegador.pedir(Pedido::Tecla(nome, codigo));
            cx.stop_propagation();
            return;
        }
        let texto = tecla.key_char.clone().or_else(|| (tecla.key == "space").then(|| " ".to_string()));
        if let Some(texto) = texto.filter(|t| !t.is_empty() && !t.chars().any(char::is_control)) {
            self.navegador.pedir(Pedido::Texto(texto));
            cx.stop_propagation();
        }
    }
}

impl Drop for TelaDoNavegador {
    fn drop(&mut self) {
        // Sem tela, o navegador para de tirar fotos (os agentes continuam podendo usá-lo).
        self.navegador.olhar(false);
    }
}

impl Render for TelaDoNavegador {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let estado = self.navegador.estado();
        let pedir = |pedido: fn() -> Pedido| {
            let navegador = self.navegador.clone();
            move |_: &ClickEvent, _: &mut Window, _: &mut App| navegador.pedir(pedido())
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
            .child(botao_icone("fechar-navegador", Lucide::X, tr!("Voltar às conversas"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(|this, _, window, cx| this.fechar(window, cx))));
        let aviso = |texto: SharedString, erro: bool| {
            v_flex().size_full().items_center().justify_center().p(esp::E24).child(div().max_w(r(460.)).text_center().text_size(r(13.)).line_height(r(20.)).text_color(if erro { Cores::vermelho() } else { Cores::tenue() }).child(texto))
        };
        let pagina = match (estado.foto, estado.erro) {
            (None, Some(erro)) => aviso(erro.into(), true).into_any_element(),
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
                        metal::pintar_imagem_guardada(onde, (foto.largura, foto.altura, 0x0b07), (foto.versao, None, 0), window, cx, || foto.bgra.as_ref().clone());
                    },
                )
                .size_full()
                .into_any_element()
            }
        };
        v_flex().size_full().child(barra).child(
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
                            this.navegador.pedir(Pedido::Clique { x, y });
                        }
                    }),
                )
                .on_scroll_wheel(cx.listener(|this, evento: &ScrollEvent, window, _| {
                    let dy = -evento.delta.pixel_delta(window.line_height()).y.as_f32();
                    if let Some((x, y)) = ponto_da_pagina(this.area.get(), evento.position) {
                        this.navegador.pedir(Pedido::Rolar { x, y, dy });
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
