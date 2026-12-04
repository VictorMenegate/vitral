//! Uma vista própria, desenhada em cache pelo GPUI, para o que anima sozinho (o anel girando, o
//! metal da janela). O compasso dos spinners avisa a vista em que o desenho está; sem isto, essa
//! vista era a Janela inteira, e cada batida (12 por segundo com um chat trabalhando) avisava a
//! Janela, que avisava as mensagens de todos os painéis (ver `ui::vista_mensagens`). Aqui a
//! batida avisa só esta vista pequena: a Janela redesenha como ancestral, mas as mensagens, que
//! não foram avisadas, saem do cache.
//!
//! As vistas ficam num mapa por chave (não no `use_keyed_state`, cujo estado avisa a vista de
//! fora a cada mudança). A que passa um tempo sem ser desenhada sai do mapa.

use std::{collections::HashMap, rc::Rc};

use gpui_kit::*;

type Desenho = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

pub struct VistaViva {
    desenho: Option<Desenho>,
    versao: u64,
}

impl Render for VistaViva {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match self.desenho.clone() {
            Some(desenho) => desenho(window, cx),
            None => div().into_any_element(),
        }
    }
}

#[derive(Default)]
struct VistasVivas {
    vistas: HashMap<String, (Entity<VistaViva>, u64)>,
    quadro: u64,
}

impl Global for VistasVivas {}

/// Conta um quadro da janela (a Janela chama no `render`): o que não foi desenhado nos últimos
/// 600 quadros sai do mapa.
pub fn novo_quadro(cx: &mut App) {
    let vivas = cx.default_global::<VistasVivas>();
    vivas.quadro += 1;
    if vivas.quadro % 600 == 0 {
        let corte = vivas.quadro.saturating_sub(600);
        vivas.vistas.retain(|_, (_, usado)| *usado >= corte);
    }
}

/// Desenha `desenho` numa vista própria de `chave`, laid out em `estilo`. A vista só se redesenha
/// quando ela mesma pede (a batida do compasso) ou quando `versao` muda (o que ela mostra mudou).
pub fn em_vista_propria(
    chave: String,
    estilo: StyleRefinement,
    versao: u64,
    cx: &mut App,
    desenho: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
) -> AnyElement {
    let vista = vista_de(chave, versao, cx, desenho);
    AnyView::from(vista).cached(estilo).into_any_element()
}

/// Como `em_vista_propria`, mas desenhada na camada das animações da janela (`CamadaViva`), por
/// cima de tudo, no lugar que este elemento ocupa (dono, 03/12/2026: "tirar as animações de
/// dentro do painel para uma camada própria"). O GPUI refaz os pais de uma vista avisada: com o
/// anel girando dentro da lista ou do painel, cada batida refazia a lista inteira (uns 5 ms) e o
/// painel (uns 3 ms). Na camada, a batida refaz só a camada e a raiz da janela, que reaproveita a
/// lista e o painel do cache. Aqui fica só o lugar: o tamanho dele (`estilo`), onde ele parou e o
/// recorte de quem está em volta. Sem a camada (a gaveta aberta), é uma vista própria no lugar.
pub fn em_camada(
    chave: String,
    estilo: StyleRefinement,
    versao: u64,
    cx: &mut App,
    desenho: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
) -> AnyElement {
    if !cx.try_global::<Camada>().is_some_and(|c| c.ligada) {
        return em_vista_propria(chave, estilo, versao, cx, desenho);
    }
    let vista = vista_de(chave.clone(), versao, cx, desenho);
    let camada = cx.global_mut::<Camada>();
    match camada.lugares.get_mut(&chave) {
        Some(lugar) => (lugar.vista, lugar.estilo) = (vista, estilo.clone()),
        None => {
            camada.lugares.insert(chave.clone(), NaCamada { vista, estilo: estilo.clone(), limites: Bounds::default(), mascara: ContentMask { bounds: Bounds::default() }, dono: None, visto: 0, opacidade: 0. });
        }
    }
    Lugar { chave, estilo }.into_any_element()
}

/// Liga ou desliga a camada (a Janela chama a cada desenho: com a gaveta aberta por cima da
/// fileira, ela fica desligada, porque desenharia as animações de baixo por cima da gaveta).
/// Diz se mudou: aí a janela se refaz inteira, para os lugares virarem vistas (ou o contrário).
pub fn ligar_camada(ligada: bool, cx: &mut App) -> bool {
    let camada = cx.default_global::<Camada>();
    let mudou = camada.ligada != ligada;
    camada.ligada = ligada;
    if mudou {
        camada.lugares.clear();
    }
    mudou
}

/// Uma animação da camada: a vista dela e onde o lugar dela ficou no último desenho dele.
struct NaCamada {
    vista: Entity<VistaViva>,
    estilo: StyleRefinement,
    limites: Bounds<Pixels>,
    mascara: ContentMask<Pixels>,
    /// A vista em que o lugar foi desenhado (a lista, o painel, o cabeçalho).
    dono: Option<EntityId>,
    /// O desenho da camada em que o lugar foi desenhado por último.
    visto: u64,
    /// A opacidade com que o lugar foi pintado da última vez que o dono se refez: 0 se não foi
    /// pintado (um pai `invisible`, como o estado da linha da lista com o mouse em cima, que dá
    /// lugar ao "…"), ou a dos pais (uma linha esmaecida). Revisão do dono (04/12/2026, "isso aqui
    /// tá bugado"): o anel da camada seguia pintado por cima do "…" da linha.
    opacidade: f32,
}

#[derive(Default)]
struct Camada {
    ligada: bool,
    lugares: HashMap<String, NaCamada>,
    /// Os desenhos da camada até agora.
    quadro: u64,
}

impl Global for Camada {}

/// O lugar de uma animação da camada: ocupa o tamanho dela e anota onde ficou.
struct Lugar {
    chave: String,
    estilo: StyleRefinement,
}

impl IntoElement for Lugar {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for Lugar {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        let mut estilo = Style::default();
        estilo.refine(&self.estilo);
        (window.request_layout(estilo, [], cx), ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, limites: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) {
        let (dono, mascara) = (window.current_view(), window.content_mask());
        let camada = cx.default_global::<Camada>();
        let quadro = camada.quadro + 1;
        if let Some(lugar) = camada.lugares.get_mut(&self.chave) {
            // Até a pintura dizer o contrário, o lugar não aparece (o pai escondido não pinta).
            (lugar.limites, lugar.mascara, lugar.dono, lugar.visto, lugar.opacidade) = (limites, mascara, Some(dono), quadro, 0.);
        }
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        let opacidade = window.vitral_opacidade();
        if let Some(lugar) = cx.default_global::<Camada>().lugares.get_mut(&self.chave) {
            lugar.opacidade = opacidade;
        }
    }
}

/// A camada das animações (`em_camada`): por cima da fileira, da lista e da barra de baixo, e
/// embaixo do que flutua por cima delas (o navegador na janela inteira, os diálogos, os menus).
/// Desenha cada animação onde o lugar dela ficou, com o recorte de quem está em volta dele. O
/// lugar vale enquanto foi desenhado neste quadro, ou enquanto a vista dono dele foi
/// reaproveitada do cache (aí ele está lá, igual); o dono refeito sem ele, ou fora da janela,
/// tira a animação.
pub struct CamadaViva;

impl IntoElement for CamadaViva {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for CamadaViva {
    type RequestLayoutState = ();
    type PrepaintState = Vec<(String, AnyElement, ContentMask<Pixels>)>;

    fn id(&self) -> Option<ElementId> {
        Some("camada-viva".into())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        let mut estilo = Style::default();
        estilo.position = Position::Absolute;
        estilo.inset = Edges { top: px(0.).into(), right: px(0.).into(), bottom: px(0.).into(), left: px(0.).into() };
        (window.request_layout(estilo, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let Some(camada) = cx.try_global::<Camada>() else {
            return Vec::new();
        };
        let agora = camada.quadro + 1;
        let valem: Vec<(String, Entity<VistaViva>, StyleRefinement, Bounds<Pixels>, ContentMask<Pixels>)> = camada
            .lugares
            .iter()
            .filter(|(_, l)| l.visto == agora || l.dono.is_some_and(|d| window.vitral_vista_presente(d) && !window.vitral_vista_fresca(d)))
            .filter(|(_, l)| l.limites.size.width > px(0.) && l.limites.size.height > px(0.))
            .map(|(chave, l)| (chave.clone(), l.vista.clone(), l.estilo.clone(), l.limites, l.mascara.clone()))
            .collect();
        // O que não vale mais sai: o dono refeito sem o lugar, ou fora da janela.
        let camada = cx.global_mut::<Camada>();
        camada.lugares.retain(|_, l| l.visto == agora || l.dono.is_some_and(|d| window.vitral_vista_presente(d) && !window.vitral_vista_fresca(d)) || l.dono.is_none());
        valem
            .into_iter()
            .map(|(chave, vista, estilo, limites, mascara)| {
                let mut elemento = AnyView::from(vista).cached(estilo).into_any_element();
                window.with_content_mask(Some(mascara.clone()), |window| {
                    elemento.layout_as_root(limites.size.into(), window, cx);
                    elemento.prepaint_at(limites.origin, window, cx);
                });
                (chave, elemento, mascara)
            })
            .collect()
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        desenhos: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        // Cada animação na opacidade em que o lugar dela foi pintado: o lugar escondido (o pai
        // `invisible`) não pinta, e a camada também não. A pintura do lugar já aconteceu: a camada
        // vem depois da fileira e da lista.
        for (chave, elemento, mascara) in desenhos.iter_mut() {
            let opacidade = cx.try_global::<Camada>().and_then(|c| c.lugares.get(chave.as_str())).map_or(0., |l| l.opacidade);
            if opacidade <= 0.001 {
                continue;
            }
            window.vitral_com_opacidade(opacidade, |window| {
                window.with_content_mask(Some(mascara.clone()), |window| elemento.paint(window, cx));
            });
        }
        if cx.has_global::<Camada>() {
            cx.global_mut::<Camada>().quadro += 1;
        }
    }
}

/// A vista própria de `chave` (criada se ainda não há), com o desenho de agora; avisada só quando
/// `versao` muda.
fn vista_de(chave: String, versao: u64, cx: &mut App, desenho: impl Fn(&mut Window, &mut App) -> AnyElement + 'static) -> Entity<VistaViva> {
    let quadro = cx.default_global::<VistasVivas>().quadro;
    let existente = cx.default_global::<VistasVivas>().vistas.get(&chave).map(|(v, _)| v.clone());
    let vista = match existente {
        Some(vista) => vista,
        None => cx.new(|_| VistaViva { desenho: None, versao: u64::MAX }),
    };
    cx.default_global::<VistasVivas>().vistas.insert(chave, (vista.clone(), quadro));
    vista.update(cx, |v, cx| {
        v.desenho = Some(Rc::new(desenho));
        if v.versao != versao {
            v.versao = versao;
            cx.notify();
        }
    });
    vista
}
