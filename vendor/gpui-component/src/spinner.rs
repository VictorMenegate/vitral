use std::collections::{HashMap, hash_map::Entry};

use crate::{Icon, IconName, Sizable, Size};
use gpui::{
    App, EntityId, Global, Hsla, IntoElement, ParentElement, RenderOnce, Styled as _,
    Transformation, Window, WindowId, div, ease_in_out, percentage, prelude::FluentBuilder as _,
};
use instant::{Duration, Instant};

/// Vitral: batidas por segundo do compasso que move spinners e brilhos (e, de carona, os laços
/// do app: o metal e o anel girando). Eram 12; subiu para 30 (dono, 18/11/2026: "sobe o anel pra
/// 30 quadros") depois que as mensagens e a lista viraram vistas em cache e a batida deixou de
/// redesenhar a janela inteira. Desceu para 20 (dono, 02/12/2026: "pode deixar em 20"), porque
/// cada batida refazia a lista e o cartão do painel. Voltou a 30 (dono, 03/12/2026: "mantém 30 e
/// quer o passo maior") com as animações numa camada própria da janela
/// (`vitral::ui::componentes::vista_viva::CamadaViva`): a batida não refaz mais nem a lista nem o
/// painel.
pub const BATIDAS_POR_SEGUNDO: u32 = 30;

/// Vitral (01/12/2026): as batidas com a janela sem foco. Cada batida refaz o cartão do painel
/// em que o spinner está (o GPUI refaz os pais de quem mudou), e com um chat trabalhando a 30 por
/// segundo o Vitral gastava de 60% a 90% de um núcleo enquanto o dono usava outra janela. Sem
/// foco, tudo continua andando (parado, o dono via "travado"), só que a 10 por segundo.
pub const BATIDAS_SEM_FOCO: u32 = 10;

/// Vitral: as batidas por segundo agora, pelo foco da janela.
pub fn batidas_agora(window: &Window) -> u32 {
    if window.is_window_active() {
        BATIDAS_POR_SEGUNDO
    } else {
        BATIDAS_SEM_FOCO
    }
}

/// Vitral: um compasso só para todos os spinners (e o brilho do texto) da janela. Com uma
/// animação limitada por spinner, cada um agendava o próprio redesenho, e spinners que surgiam em
/// momentos diferentes somavam 12 redesenhos por segundo cada.
struct Compasso {
    inicio: Instant,
    /// Janelas com batida agendada e as views a redesenhar nela.
    pendentes: HashMap<WindowId, Vec<EntityId>>,
    /// Vitral: quando algum spinner ou brilho pediu o compasso pela última vez.
    ultimo_pedido: Option<Instant>,
}

impl Global for Compasso {}

/// Vitral: inscreve a view que está desenhando na próxima batida da janela (agendando a batida se
/// ainda não houver) e devolve o tempo do compasso, para todos ficarem na mesma fase.
pub fn compasso(window: &mut Window, cx: &mut App) -> Duration {
    let view = window.current_view();
    inscrever(window, [view], true, cx)
}

/// Vitral (02/12/2026): avisa estas views na próxima batida da janela, no mesmo quadro dos
/// spinners (agendando a batida se não houver). É como o texto chegando entra na conversa: num
/// quadro à parte, cada pedaço refazia o cartão do painel fora da grade, uns 16 quadros por
/// segundo a mais.
pub fn na_proxima_batida(window: &mut Window, views: impl IntoIterator<Item = EntityId>, cx: &mut App) {
    inscrever(window, views, false, cx);
}

fn inscrever(window: &mut Window, views: impl IntoIterator<Item = EntityId>, de_spinner: bool, cx: &mut App) -> Duration {
    let agora = cx.background_executor().now();
    if !cx.has_global::<Compasso>() {
        cx.set_global(Compasso {
            inicio: agora,
            pendentes: HashMap::new(),
            ultimo_pedido: None,
        });
    }
    let janela = window.window_handle().window_id();
    // Vitral (26/11/2026): o compasso bate também com a janela sem foco; parado, o anel girando
    // congelava enquanto o dono mexia em outra janela.
    let estado = cx.global_mut::<Compasso>();
    if de_spinner {
        estado.ultimo_pedido = Some(agora);
    }
    let decorrido = agora.saturating_duration_since(estado.inicio);
    let mut views = views.into_iter().peekable();
    if views.peek().is_none() {
        return decorrido;
    }
    let agendar = match estado.pendentes.entry(janela) {
        Entry::Occupied(mut lista) => {
            for view in views {
                if !lista.get().contains(&view) {
                    lista.get_mut().push(view);
                }
            }
            false
        }
        Entry::Vacant(vaga) => {
            vaga.insert(views.collect());
            true
        }
    };
    if agendar {
        let intervalo = Duration::from_secs(1) / batidas_agora(window);
        // Na grade do compasso: janelas diferentes batem juntas.
        let resto = decorrido.as_nanos() % intervalo.as_nanos();
        let espera = intervalo - Duration::from_nanos(resto as u64);
        // Vitral (01/12/2026): a batida vale até meio quadro antes da hora (`esperar_batida`), e o
        // redesenho dela pedia a seguinte ainda antes do ponto da grade que acabou de servir: o
        // mesmo ponto batia de novo no quadro seguinte. Eram 36 a 45 batidas por segundo em vez de
        // 30 (medido com `VITRAL_QUADROS`). Perto demais do ponto, vale o próximo.
        let espera = if espera < intervalo / 2 { espera + intervalo } else { espera };
        esperar_batida(window, janela, agora + espera);
    }
    decorrido
}

/// Vitral (26/11/2026): a batida cai num vsync da tela, o primeiro a menos de meio quadro dela.
/// Antes era um timer até a batida, e o desenho saía no vsync seguinte: numa tela de 60 Hz os
/// 30 por segundo viravam um passo de 16 e outro de 50 ms quando o timer caía perto do vsync, e o
/// anel girando tropeçava. Agora, com 60 Hz, é um quadro sim e outro não, sempre.
fn esperar_batida(window: &mut Window, janela: WindowId, batida: Instant) {
    window.on_next_frame(move |window, cx| {
        let agora = cx.background_executor().now();
        if agora + MEIO_QUADRO < batida {
            esperar_batida(window, janela, batida);
            return;
        }
        let views = cx
            .global_mut::<Compasso>()
            .pendentes
            .remove(&janela)
            .unwrap_or_default();
        for view in views {
            cx.notify(view);
        }
    });
}

/// Vitral: meio quadro de uma tela de 60 Hz, a folga com que um vsync já vale pela batida.
const MEIO_QUADRO: Duration = Duration::from_millis(8);

/// Vitral: o tempo do compasso, só enquanto ele bate (um spinner ou brilho pediu a batida nos
/// últimos 150 ms). Não agenda nada: é para o que anda de carona, como o ponto de "rodando" que
/// respira. Sem compasso (nada girando, ou movimento reduzido), `None`.
pub fn compasso_recente(cx: &App) -> Option<Duration> {
    let estado = cx.try_global::<Compasso>()?;
    let agora = cx.background_executor().now();
    let recente = agora.saturating_duration_since(estado.ultimo_pedido?) <= Duration::from_millis(150);
    (recente && !cx.reduce_motion()).then(|| agora.saturating_duration_since(estado.inicio))
}

/// A cycling loading spinner.
#[derive(IntoElement)]
pub struct Spinner {
    size: Size,
    icon: Icon,
    speed: Duration,
    easing: Box<dyn Fn(f32) -> f32>,
    color: Option<Hsla>,
}

impl Spinner {
    /// Create a new loading spinner.
    pub fn new() -> Self {
        Self {
            size: Size::Medium,
            speed: Duration::from_secs_f64(0.8),
            easing: Box::new(ease_in_out),
            icon: Icon::new(IconName::Loader),
            color: None,
        }
    }

    /// Set specified icon for the spinner.
    ///
    /// Default is [`IconName::Loader`].
    ///
    /// Please ensure the icon used is suitable for a loading spinner.
    pub fn icon(mut self, icon: impl Into<Icon>) -> Self {
        self.icon = icon.into();
        self
    }

    /// Set the icon color.
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }

    /// Set the easing function.
    pub fn ease(mut self, easing: impl Fn(f32) -> f32 + 'static) -> Self {
        self.easing = Box::new(easing);
        self
    }
}

impl Sizable for Spinner {
    fn with_size(mut self, size: impl Into<Size>) -> Self {
        self.size = size.into();
        self
    }
}

impl RenderOnce for Spinner {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // Vitral: gira no compasso da janela, a 12 quadros por segundo para todos os spinners
        // juntos. Com movimento reduzido fica parado e não agenda nada.
        let fase = if cx.reduce_motion() {
            0.
        } else {
            let volta = self.speed.as_nanos().max(1);
            (compasso(window, cx).as_nanos() % volta) as f32 / volta as f32
        };
        div()
            .child(
                self.icon
                    .with_size(self.size)
                    .when_some(self.color, |this, color| this.text_color(color))
                    .transform(Transformation::rotate(percentage((self.easing)(fase)))),
            )
            .into_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Render, TestAppContext, px, size};
    use std::{cell::Cell, rc::Rc};

    struct SpinnerHost;

    impl Render for SpinnerHost {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            Spinner::new()
        }
    }

    struct VariosSpinners {
        quantos: usize,
        desenhos: Rc<Cell<usize>>,
    }

    impl Render for VariosSpinners {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            self.desenhos.set(self.desenhos.get() + 1);
            div().children((0..self.quantos).map(|_| Spinner::new()))
        }
    }

    #[gpui::test]
    fn spinners_que_surgem_em_momentos_diferentes_dividem_o_compasso(cx: &mut TestAppContext) {
        let desenhos = Rc::new(Cell::new(0));
        let window = cx.open_window(size(px(100.), px(100.)), {
            let desenhos = desenhos.clone();
            move |_, _| VariosSpinners {
                quantos: 1,
                desenhos,
            }
        });
        cx.run_until_parked();
        // Mais três spinners, cada um surgindo fora da batida dos anteriores.
        for _ in 0..3 {
            cx.executor().advance_clock(Duration::from_millis(30));
            cx.run_until_parked();
            window
                .update(cx, |view, _, cx| {
                    view.quantos += 1;
                    cx.notify();
                })
                .unwrap();
            cx.run_until_parked();
        }
        desenhos.set(0);
        for _ in 0..100 {
            cx.executor().advance_clock(Duration::from_millis(10));
            cx.run_until_parked();
        }
        // Um segundo: 12 batidas para os quatro juntos, não 12 para cada.
        let n = desenhos.get();
        assert!((11..=13).contains(&n), "{n} desenhos em um segundo");
    }

    #[gpui::test]
    fn reduced_motion_spinner_is_static_and_requests_no_frame(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_reduce_motion(true));
        let window = cx.open_window(size(px(100.), px(100.)), |_, _| SpinnerHost);
        cx.run_until_parked();

        assert_eq!(
            window
                .update(cx, |_, window, cx| window.simulate_next_frame(cx))
                .unwrap(),
            0
        );
    }
}
