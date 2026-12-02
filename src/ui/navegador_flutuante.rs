//! A janela flutuante do navegador (dono, 02/12/2026: "deixar flutuando pra mim ir vendo o que
//! está fazendo"): uma janela pequena do sistema, fora da do Vitral, com a página de um chat ao
//! vivo, o cursor e o contorno do agente e o que ele faz agora. Um clique na página abre o
//! navegador na janela do Vitral, na aba dele.
//!
//! Ficar por cima das outras janelas não tem protocolo no Wayland. A janela abre com o título das
//! janelas de vídeo flutuante dos navegadores ("Picture-in-Picture"), que os compositores costumam
//! tratar à parte: no Hyprland do dono, a regra dessas janelas já as faz flutuar, ficar por cima de
//! tudo e ir para o canto, sem mexer na configuração dele. No Windows, a janela é do tipo que fica
//! por cima (`WindowKind::PopUp`, com `WS_EX_TOPMOST`).

use std::{cell::Cell, rc::Rc, sync::Arc, time::Duration};

use gpui_kit::component::h_flex;

use gpui_kit::*;

use super::{
    Janela,
    componentes::{
        TamanhoBotao, botao_icone, metal,
        rosto::{Olhar, rosto},
    },
    navegador::{acao_curta, alvo_a_mostrar, chave_da_miniatura, cursor_sobre_a_pagina, marca_do_dono, quem_e, tem_pagina, titulo_da_pagina},
};
use crate::{
    motor::Motor,
    navegador::{Acao, Navegador},
    tema::{Cores, Lucide, esp, r},
};

/// O título com que a janela abre: o das janelas de vídeo flutuante dos navegadores.
pub const TITULO: &str = "Picture-in-Picture · Vitral";

/// De quanto em quanto tempo a janela confere se o vídeo da página mudou.
const CONFERIR_A_CADA: Duration = Duration::from_millis(50);

pub struct NavegadorFlutuante {
    motor: Entity<Motor>,
    janela: WeakEntity<Janela>,
    /// A janela do Vitral: o clique na página a traz para a frente.
    principal: AnyWindowHandle,
    navegador: Arc<Navegador>,
    /// A aba mostrada: a de um chat ("" é a sua).
    pub(super) dono: String,
    /// O que a janela mostrou por último (a versão da foto, a ação e o contorno): quando muda,
    /// ela redesenha.
    marca: (u64, Option<Acao>, bool),
    area: Rc<Cell<Bounds<Pixels>>>,
    base: Rc<Cell<Point<Pixels>>>,
    _relogio: Task<()>,
}

impl NavegadorFlutuante {
    fn new(motor: Entity<Motor>, janela: WeakEntity<Janela>, principal: AnyWindowHandle, dono: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let navegador = motor.update(cx, |m, _| m.navegador());
        let relogio = cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(CONFERIR_A_CADA).await;
                if this.update(cx, |tela, cx| tela.conferir(cx)).is_err() {
                    break;
                }
            }
        });
        NavegadorFlutuante {
            motor,
            janela,
            principal,
            navegador,
            dono,
            marca: (0, None, false),
            area: Rc::new(Cell::new(Bounds::default())),
            base: Rc::new(Cell::new(Point::default())),
            _relogio: relogio,
        }
    }

    fn conferir(&mut self, cx: &mut Context<Self>) {
        let estado = self.navegador.estado(&self.dono);
        let contorno = estado.acao.as_ref().and_then(alvo_a_mostrar).is_some();
        let marca = (estado.foto.as_ref().map_or(0, |f| f.versao), estado.acao, contorno);
        if marca != self.marca {
            self.marca = marca;
            cx.notify();
        }
    }

    /// Abre a página no navegador da janela do Vitral e a traz para a frente.
    fn abrir_na_janela(&mut self, cx: &mut Context<Self>) {
        let (dono, janela) = (self.dono.clone(), self.janela.clone());
        let _ = self.principal.update(cx, |_, window, cx| {
            window.activate_window();
            let _ = janela.update(cx, |j, cx| {
                if dono.is_empty() {
                    j.abrir_navegador_cheio(String::new(), window, cx);
                } else {
                    j.ver_pagina_do_chat(&dono, window, cx);
                }
            });
        });
    }
}

impl Render for NavegadorFlutuante {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let estado = self.navegador.estado(&self.dono);
        let (quem, bot) = quem_e(self.motor.read(cx), &self.dono);
        let em_curso = estado.acao.as_ref().filter(|a| a.em_curso);
        let linha: SharedString = match em_curso {
            Some(acao) => format!("{quem}: {}", acao_curta(acao)).into(),
            None if tem_pagina(&estado) => titulo_da_pagina(&estado).into(),
            None => tr!("{quem} não tem página aberta", quem = quem),
        };
        let pintura = {
            let (area, base, foto, chave) = (self.area.clone(), self.base.clone(), estado.foto.clone(), chave_da_miniatura(&self.dono) ^ 0x0100_0000);
            canvas(
                |_, _, _| {},
                move |limites, _, window, cx| {
                    base.set(limites.origin);
                    let Some(foto) = &foto else {
                        area.set(Bounds::default());
                        return;
                    };
                    let (pagina_l, pagina_a) = (foto.pagina.0.max(1) as f32, foto.pagina.1.max(1) as f32);
                    let escala = (limites.size.width.as_f32() / pagina_l).min(limites.size.height.as_f32() / pagina_a);
                    let tamanho = size(px(pagina_l * escala), px(pagina_a * escala));
                    let onde = Bounds { origin: point(limites.origin.x + (limites.size.width - tamanho.width) / 2., limites.origin.y + (limites.size.height - tamanho.height) / 2.), size: tamanho };
                    area.set(onde);
                    metal::pintar_imagem_guardada(onde, (foto.largura, foto.altura, chave), (foto.versao, None, 0), window, cx, || foto.bgra.as_ref().clone());
                },
            )
            .absolute()
            .inset_0()
        };
        let cursor = estado.acao.as_ref().and_then(alvo_a_mostrar).zip(estado.foto.as_ref()).and_then(|(caixa, foto)| cursor_sobre_a_pagina(self.area.get(), self.base.get(), &self.dono, caixa, foto.pagina, window, cx));
        let marca = match bot.as_ref() {
            Some(b) => rosto(b, 18., if em_curso.is_some() { Olhar::Trabalhando } else { Olhar::Parado }).into_any_element(),
            None => marca_do_dono(None, &self.dono, 16., window),
        };
        // Em cima: quem é, o que faz agora (arrastar por ali move a janela), abrir na janela do
        // Vitral e fechar.
        let topo = h_flex()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(r(32.))
            .pl(esp::E8)
            .pr(esp::E4)
            .gap(esp::E6)
            .bg(Cores::flutuante().opacity(0.94))
            .border_b_1()
            .border_color(Cores::linha())
            .child(marca)
            .child(
                div()
                    .id("arrastar-flutuante")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
                    .child(div().min_w_0().truncate().text_size(r(12.)).text_color(if em_curso.is_some() { Cores::destaque_texto() } else { Cores::texto() }).child(linha)),
            )
            .child(botao_icone("flutuante-abrir", Lucide::Maximize, tr!("Abrir no Vitral"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(|this, _, _, cx| this.abrir_na_janela(cx))))
            .child(botao_icone("flutuante-fechar", Lucide::X, tr!("Fechar"), TamanhoBotao::Linha, window, cx).on_click(|_, window, _| window.remove_window()));
        div()
            .size_full()
            .relative()
            .bg(Cores::preto())
            .child(
                div()
                    .id("pagina-flutuante")
                    .absolute()
                    .top(r(32.))
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| this.abrir_na_janela(cx)))
                    .child(pintura)
                    .children(cursor),
            )
            .child(topo)
    }
}

impl Janela {
    /// Deixa a página de `dono` flutuando numa janela pequena, por cima das outras. Uma por vez: a
    /// que já flutuava fecha.
    pub(super) fn abrir_flutuante(&mut self, dono: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(motor) = self.motor.clone() else {
            return;
        };
        if let Some((janela, _)) = self.flutuante.take() {
            let _ = janela.update(cx, |_, window, _| window.remove_window());
        }
        let principal = window.window_handle();
        let eu = cx.entity().downgrade();
        let tamanho = size(px(480.), px(332.));
        let opcoes = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, tamanho, cx))),
            titlebar: Some(TitlebarOptions { title: Some(TITULO.into()), appears_transparent: true, ..Default::default() }),
            window_decorations: Some(WindowDecorations::Client),
            window_background: WindowBackgroundAppearance::Opaque,
            window_min_size: Some(size(px(240.), px(166.))),
            app_id: Some("vitral-navegador".into()),
            kind: if cfg!(windows) { WindowKind::PopUp } else { WindowKind::Normal },
            focus: false,
            ..Default::default()
        };
        let aberta = gpui_kit::open_window(opcoes, cx, move |window, cx| {
            window.set_window_title(TITULO);
            cx.new(|cx| NavegadorFlutuante::new(motor, eu, principal, dono, window, cx))
        });
        if let Ok(aberta) = aberta {
            self.flutuante = Some(aberta);
        }
        cx.notify();
    }

    /// A aba que está flutuando, se a janela dela ainda está aberta (fechada pelo X dela, sai).
    pub(super) fn aba_flutuante(&mut self, cx: &mut Context<Self>) -> Option<String> {
        let (janela, tela) = self.flutuante.as_ref()?;
        if !cx.windows().iter().any(|w| w.window_id() == janela.window_id()) {
            self.flutuante = None;
            return None;
        }
        Some(tela.read(cx).dono.clone())
    }
}
