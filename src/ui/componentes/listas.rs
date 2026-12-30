//! Listas: cabeçalho de seção, cartão de lista, linha e grupo de opções e a lista de escolha
//! com busca.

use std::rc::Rc;

use gpui_kit::component::{
    Disableable as _, Icon, IndexPath, Sizable as _,
    command::{Command, CommandGroup, CommandItem, CommandState},
    scroll::{Scrollbar, ScrollbarHandle},
    switch::Switch,
    tooltip::{ManagedTooltipExt as _, Tooltip},
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::base::{Simbolo, texto_arco_iris};
use super::estado::{Selo, Sinal};
use super::superficies::{EstadoVazio, ficha_de_metal};
use crate::tema::{Cores, Lucide, Tipo as _, altura, dentro_da_borda, esp, linear, r, raio, tam};

/// Rótulo de seção (24, mono 11 apagado em caixa alta, com o tracinho), com contagem, ação e recolher: 16 de respiro em cima (4
/// na primeira, ou o `respiro`) e 4 embaixo. O tracinho fica no `recuo` (8 por padrão: na lista, com a peça de 8,
/// cai na guia de 16; na Equipe, `.recuo(12.)` põe na guia de 24), o texto 14 depois dele (o tracinho de 8
/// e o vão de 6) e o chevron, quando há, antes do tracinho.
#[derive(IntoElement)]
pub struct CabecalhoDeSecao {
    titulo: SharedString,
    contagem: Option<usize>,
    cor: Option<Hsla>,
    acao: Option<AnyElement>,
    recolhivel: Option<(bool, Rc<dyn Fn(&mut Window, &mut App)>)>,
    primeira: bool,
    respiro: Option<f32>,
    recuo: f32,
}

impl CabecalhoDeSecao {
    pub fn new(t: impl Into<SharedString>) -> Self {
        CabecalhoDeSecao {
            titulo: t.into(),
            contagem: None,
            cor: None,
            acao: None,
            recolhivel: None,
            primeira: false,
            respiro: None,
            recuo: 8.,
        }
    }

    pub fn contagem(mut self, n: usize) -> Self {
        self.contagem = Some(n);
        self
    }

    /// Contagem na tinta da cor, com o número na cor.
    pub fn tingida(mut self, cor: Hsla) -> Self {
        self.cor = Some(cor);
        self
    }

    pub fn acao(mut self, e: impl IntoElement) -> Self {
        self.acao = Some(e.into_any_element());
        self
    }

    /// O clique alterna; o chevron fica à esquerda do texto, e o hover clareia os dois.
    pub fn recolhivel(mut self, aberto: bool, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.recolhivel = Some((aberto, Rc::new(f)));
        self
    }

    /// A primeira seção visível: 4 em cima.
    pub fn primeira(mut self, sim: bool) -> Self {
        self.primeira = sim;
        self
    }

    /// O espaço em cima, em px a 100%, no lugar dos 16 (ou dos 4 da primeira), para quem mede o
    /// ritmo por fora (a Equipe, na tinta).
    pub fn respiro(mut self, px: f32) -> Self {
        self.respiro = Some(px);
        self
    }

    /// Da borda do cabeçalho até o texto, em px a 100% (8 na lista, 12 na Equipe).
    pub fn recuo(mut self, px: f32) -> Self {
        self.recuo = px;
        self
    }
}

/// Chevron de 12 encostado no texto (o desenho do Lucide já tem folga dos dois lados).
const CHEVRON: f32 = 12.;

/// O título de seção da lista de chats no jeito do Linear (25/11/2026): o nome em letra comum
/// (12, tênue), a contagem apagada ao lado e a seta de recolher logo depois (era à esquerda, num
/// rótulo mono em caixa alta); 28 de altura e 10 em cima. O clique em qualquer parte do título
/// alterna.
#[derive(IntoElement)]
pub struct SecaoDaLista {
    titulo: SharedString,
    /// O que distingue a seção das outras, se o título não bastar (uma pasta que se chame "Fixadas").
    chave: Option<SharedString>,
    contagem: Option<usize>,
    acao: Option<AnyElement>,
    recolhivel: Option<(bool, Rc<dyn Fn(&mut Window, &mut App)>)>,
}

impl SecaoDaLista {
    pub fn new(t: impl Into<SharedString>) -> Self {
        SecaoDaLista { titulo: t.into(), chave: None, contagem: None, acao: None, recolhivel: None }
    }
    pub fn chave(mut self, chave: impl Into<SharedString>) -> Self {
        self.chave = Some(chave.into());
        self
    }
    pub fn contagem(mut self, n: usize) -> Self {
        self.contagem = Some(n);
        self
    }
    pub fn acao(mut self, e: impl IntoElement) -> Self {
        self.acao = Some(e.into_any_element());
        self
    }
    pub fn recolhivel(mut self, aberto: bool, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.recolhivel = Some((aberto, Rc::new(f)));
        self
    }
}

/// A seta de recolher que gira 90° ao abrir e ao fechar (240 ms, o `.secao svg` do protótipo),
/// em vez de trocar de ícone de uma vez.
pub fn seta_que_gira(id: SharedString, aberto: bool, lado: f32, window: &mut Window, cx: &mut App) -> Icon {
    let giro = crate::ui::movimento::valor(id, if aberto { 1f32 } else { 0f32 }, crate::ui::movimento::GIRAR, crate::ui::movimento::Curva::Mover, window, cx);
    Icon::new(Lucide::ChevronRight).with_size(tam(window, lado)).rotate(radians(giro * std::f32::consts::FRAC_PI_2))
}

impl RenderOnce for SecaoDaLista {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        const GRUPO: &str = "secao-da-lista";
        // Protótipo Linear (25/11/2026): 28 de altura, 10 antes e dos lados, o nome no tênue da
        // lista, o número no apagado e a seta de 14 logo depois.
        let chave = self.chave.unwrap_or_else(|| self.titulo.clone());
        let seta = self.recolhivel.as_ref().map(|(aberto, _)| {
            div().flex_none().child(seta_que_gira(SharedString::from(format!("seta-secao-{chave}")), *aberto, 14., window, cx))
        });
        let clique = self.recolhivel.map(|(_, f)| f);
        div()
            .id(SharedString::from(format!("secao-{chave}")))
            .group(GRUPO)
            .flex()
            .flex_none()
            .items_center()
            .gap(esp::E6)
            .h(r(28.))
            .mt(linear::ANTES_DA_SECAO)
            .px(linear::SECAO_LADO)
            .rounded(raio::CONTROLE)
            .text_size(r(12.))
            .line_height(r(16.))
            .text_color(Cores::tenue_da_lista())
            .group_hover(GRUPO, |s| s.text_color(Cores::texto()))
            .when_some(clique, |d, f| d.cursor_pointer().on_click(move |_, window, cx| f(window, cx)))
            // O nome de uma pasta pode não caber: ele corta, e a contagem e a seta ficam.
            .child(div().min_w_0().overflow_hidden().whitespace_nowrap().child(self.titulo))
            .children(self.contagem.map(|n| div().flex_none().text_color(Cores::apagado()).tabular().child(n.to_string())))
            .children(seta)
            .child(div().flex_1())
            .children(self.acao)
    }
}

impl RenderOnce for CabecalhoDeSecao {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        const GRUPO: &str = "cabecalho-de-secao";
        let contagem = self.contagem.map(|n| {
            let selo = Selo::contagem(n);
            match self.cor {
                Some(cor) => selo.tingida(cor),
                None => selo,
            }
        });
        let clicavel = self.recolhivel.is_some();
        let seta = self.recolhivel.as_ref().map(|(aberto, _)| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(r(self.recuo - CHEVRON))
                .flex()
                .items_center()
                .group_hover(GRUPO, |s| s.text_color(Cores::texto()))
                .child(seta_que_gira(SharedString::from(format!("seta-cabecalho-{}", self.titulo)), *aberto, CHEVRON, window, cx))
        });
        let linha = div()
            .id(SharedString::from(format!("secao-{}", self.titulo)))
            .group(GRUPO)
            .relative()
            .flex()
            .items_center()
            .gap(esp::E6)
            .h(r(24.))
            .mt(match self.respiro {
                Some(px) => r(px),
                None if self.primeira => esp::E4,
                None => esp::ANTES_DE_SECAO,
            })
            .mb(esp::E4)
            .pl(r(self.recuo))
            .pr(esp::E8)
            .rotulo_secao()
            .children(seta)
            .child(
                div()
                    .when(clicavel, |d| d.group_hover(GRUPO, |s| s.text_color(Cores::texto())))
                    .child(self.titulo.clone()),
            )
            .children(contagem)
            .child(div().flex_1())
            .children(self.acao);
        match self.recolhivel {
            Some((_, f)) => linha.cursor_pointer().on_click(move |_, window, cx| f(window, cx)).into_any_element(),
            None => linha.into_any_element(),
        }
    }
}

/// Barra de rolagem fina, como a do GNOME: 4 px quase colada na borda e 6 com o ponteiro em
/// cima. Vai como último filho de uma área que chega até a borda da peça e guarda 6 de margem à
/// direita do conteúdo, e assim, parada, não cobre os cartões.
pub fn barra_de_rolagem<H: ScrollbarHandle + Clone>(id: impl Into<ElementId>, rolagem: &H) -> Div {
    div().absolute().inset_0().child(
        Scrollbar::vertical(rolagem)
            .id(id)
            .viewport_from_layout()
            .styles(|s| {
                s.track(|t| t.width(px(8.)))
                    .thumb(|t| t.width(px(4.)).inset(px(1.)))
                    .thumb_hover(|t| t.width(px(6.)).inset(px(1.)))
                    .thumb_active(|t| t.width(px(6.)).inset(px(1.)))
            }),
    )
}

/// Grupo de hover do `CartaoDeLista`, para o que aparece com o ponteiro no cartão.
pub const GRUPO_DO_CARTAO: &str = "cartao-de-lista";

/// A altura, a 100%, da linha de chat da lista corrida (uma linha, fora da árvore): 32, a do
/// protótipo Linear (25/11/2026), ou a da escolha em "Altura das linhas". A lista usa a mesma
/// medida no espaço que guarda o lugar dos cartões fora da vista.
pub fn altura_da_linha_de_chat() -> f32 {
    use crate::escolhas::Densidade;
    match crate::escolhas::na_tela().densidade {
        Densidade::Compacta => 26.,
        Densidade::Normal => 32.,
        Densidade::Folgada => 40.,
    }
}

/// Cartão de uma lista (conversas, trabalhadores, arquivos, contas, rotinas): 52 com duas
/// linhas ou 32 com uma. O conteúdo fica a 8 da borda (o símbolo de uma lista com a peça de 8
/// cai na guia de 16) e o título, a 12 do símbolo de 30 (8 do de 16, numa linha). As ações
/// aparecem no hover no lugar da meta, que tem largura reservada.
///
/// No nível 1 (o trabalhador embaixo do coordenador), a coluna do símbolo tem os mesmos 30 do
/// avatar do pai, com o ponto de estado no meio (o `sinal`, quando há; senão o `simbolo`, que
/// na lista é um ponto de 8 na cor do estado) sobre o traço da árvore, que passa no centro dela e
/// do avatar do pai, e a palavra do estado na `dica_do_ponto`. O título cai na coluna do título
/// do pai. O traço supõe 2 entre os cartões (`esp::E2`).
#[derive(IntoElement)]
pub struct CartaoDeLista {
    id: ElementId,
    titulo: SharedString,
    titulo_rico: Option<StyledText>,
    simbolo: Option<Simbolo>,
    sinal: Option<Sinal>,
    subtitulo: Option<AnyElement>,
    meta: Option<AnyElement>,
    meta_inferior: Option<AnyElement>,
    acoes: Vec<AnyElement>,
    acao_fixa: Option<AnyElement>,
    selecionado: bool,
    fundo_por_fora: bool,
    nao_lido: bool,
    realce: bool,
    nivel: u8,
    ramo: (bool, bool),
    dica_do_ponto: Option<SharedString>,
    uma_linha: bool,
    titulo_no_meio: bool,
    ao_clicar: Option<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
}

impl CartaoDeLista {
    pub fn new(id: impl Into<ElementId>, titulo: impl Into<SharedString>) -> Self {
        CartaoDeLista {
            id: id.into(),
            titulo: titulo.into(),
            titulo_rico: None,
            simbolo: None,
            sinal: None,
            subtitulo: None,
            meta: None,
            meta_inferior: None,
            acoes: Vec::new(),
            acao_fixa: None,
            selecionado: false,
            fundo_por_fora: false,
            nao_lido: false,
            realce: false,
            nivel: 0,
            ramo: (false, false),
            dica_do_ponto: None,
            uma_linha: false,
            titulo_no_meio: false,
            ao_clicar: None,
        }
    }

    pub fn simbolo(mut self, s: Simbolo) -> Self {
        self.simbolo = Some(s);
        self
    }

    /// Ponto no canto do símbolo.
    pub fn sinal(mut self, s: Option<Sinal>) -> Self {
        self.sinal = s;
        self
    }

    /// No nível 1, a dica do ponto sobre o traço (a palavra do estado e a explicação).
    pub fn dica_do_ponto(mut self, d: impl Into<SharedString>) -> Self {
        self.dica_do_ponto = Some(d.into());
        self
    }

    /// Título com o trecho da busca em forte.
    pub fn titulo_rico(mut self, t: StyledText) -> Self {
        self.titulo_rico = Some(t);
        self
    }

    pub fn subtitulo(mut self, e: impl IntoElement) -> Self {
        self.subtitulo = Some(e.into_any_element());
        self
    }

    /// Linha 1 da coluna da direita (horário, pílula compacta).
    pub fn meta(mut self, e: impl IntoElement) -> Self {
        self.meta = Some(e.into_any_element());
        self
    }

    /// Linha 2 da coluna da direita: no máximo 2 itens.
    pub fn meta_inferior(mut self, e: impl IntoElement) -> Self {
        self.meta_inferior = Some(e.into_any_element());
        self
    }

    /// Até 2 botões de 24 (ou o gatilho de um menu, como o "…"), no hover, no foco e no realce,
    /// no lugar da meta.
    pub fn acao(mut self, b: impl IntoElement) -> Self {
        if self.acoes.len() < 2 {
            self.acoes.push(b.into_any_element());
        }
        self
    }

    /// Sempre visível (o interruptor da rotina).
    pub fn acao_fixa(mut self, e: impl IntoElement) -> Self {
        self.acao_fixa = Some(e.into_any_element());
        self
    }

    pub fn selecionado(mut self, s: bool) -> Self {
        self.selecionado = s;
        self
    }

    /// O fundo do escolhido vem de fora (o marcador que desliza atrás da lista): a linha fica só
    /// com o texto do escolhido.
    pub fn fundo_por_fora(mut self, f: bool) -> Self {
        self.fundo_por_fora = f;
        self
    }

    /// Aberto em outro painel: a barra a 40%.
    pub fn nao_lido(mut self, n: bool) -> Self {
        self.nao_lido = n;
        self
    }

    /// Realce do teclado: mostra as ações como no hover.
    pub fn realce(mut self, r: bool) -> Self {
        self.realce = r;
        self
    }

    /// 1: trabalhador, na árvore do coordenador.
    pub fn nivel(mut self, n: u8) -> Self {
        self.nivel = n;
        self
    }

    /// Onde o cartão de nível 1 fica no ramo: o primeiro leva o traço até o avatar do pai (o
    /// cartão de 52 logo acima) e o último termina o traço no ponto.
    pub fn ramo(mut self, primeiro: bool, ultimo: bool) -> Self {
        self.ramo = (primeiro, ultimo);
        self
    }

    /// 32 de altura, raio de controle.
    pub fn uma_linha(mut self) -> Self {
        self.uma_linha = true;
        self
    }

    /// Título cortado no meio (e-mail, caminho): o começo e o fim é que dizem qual é.
    pub fn titulo_no_meio(mut self) -> Self {
        self.titulo_no_meio = true;
        self
    }

    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.ao_clicar = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for CartaoDeLista {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        const GRUPO: &str = GRUPO_DO_CARTAO;
        let arvore = self.nivel > 0;
        let uma_linha = self.uma_linha || arvore;
        // A linha de chat da lista corrida (uma linha, fora da árvore): a do protótipo Linear
        // (25/11/2026), 32 de altura, título de 14 em 500, 11 na esquerda, 9 na direita e 7 entre
        // as partes, no canto de 10 das linhas de lista.
        let folgada = self.uma_linha && !arvore;
        let (altura, lado_simbolo) = match (uma_linha, folgada) {
            (true, true) => (altura_da_linha_de_chat(), 16.),
            (true, false) => (32., 16.),
            _ => (52., 30.),
        };
        // O canto do realce é o dos controles, 45% da altura, como as abas e os botões (dono,
        // 18/11/2026: o hover "tá com os cantos quadrados" na lista das contas).
        let raio_cartao: AbsoluteLength = if folgada { raio::CONTROLE.into() } else { raio::de(altura).into() };
        let vao = if folgada { linear::CHAT_VAO } else if uma_linha { esp::E8 } else { esp::E12 };
        let forte = self.nao_lido || self.selecionado;
        let simbolo = if arvore {
            Some(coluna_da_arvore(self.simbolo, self.sinal, self.dica_do_ponto, self.ramo, window))
        } else {
            self.simbolo.map(|s| {
                div()
                    .relative()
                    .flex_none()
                    .child(s.desenhar(lado_simbolo, window))
                    .when_some(self.sinal, |d, sinal| {
                        d.child(div().absolute().top(r(-3.)).right(r(-3.)).child(sinal.ponto(8.)))
                    })
                    .into_any_element()
            })
        };
        let titulo = div()
            .min_w_0()
            .map(|d| {
                if self.titulo_no_meio {
                    d.overflow_hidden().whitespace_nowrap().text_ellipsis_middle()
                } else {
                    // Cortado seco, sem as reticências, como o título das abas (dono, 17/11/2026:
                    // "tira os 3 pontinhos daqui também").
                    d.overflow_hidden().whitespace_nowrap()
                }
            })
            .text_size(r(if self.nivel > 0 { 13. } else { 14. }))
            .line_height(r(20.))
            .font_weight(FontWeight::MEDIUM)
            // A linha de chat no texto da lista (um pouco abaixo do corpo); a escolhida no corpo.
            .text_color(if folgada {
                if forte { Cores::texto() } else { Cores::texto_da_lista() }
            } else if forte {
                Cores::forte()
            } else {
                Cores::texto()
            })
            .map(|d| match self.titulo_rico {
                Some(rico) => d.child(rico),
                None => d.child(self.titulo.clone()),
            });
        let tem_acoes = !self.acoes.is_empty();
        // O lugar das ações: 24 cada, com 4 entre elas.
        let lugar_acoes = match self.acoes.len() {
            0 => 0.,
            n => n as f32 * 28. - 4.,
        };
        let mostra_acoes = self.realce;
        // O lugar das ações só fica reservado com elas na tela (hover, realce): fora disso, o
        // título vai até a meta. O id deixa o hover do grupo valer já no layout.
        let direita = (self.meta.is_some() || self.meta_inferior.is_some() || tem_acoes).then(|| {
            div()
                .id("lugar-acoes")
                .relative()
                .flex_none()
                .min_w(r(if mostra_acoes { lugar_acoes } else { 0. }))
                .when(tem_acoes && !mostra_acoes, |d| d.group_hover(GRUPO, |s| s.min_w(r(lugar_acoes))))
                .h_full()
                .child(
                    div()
                        .h_full()
                        .flex()
                        .flex_col()
                        .items_end()
                        .justify_center()
                        .gap(r(2.))
                        .metadado()
                        .text_color(Cores::apagado())
                        .group_hover(GRUPO, |s| s.text_color(Cores::tenue()))
                        .when(tem_acoes, |d| d.group_hover(GRUPO, |s| s.invisible()))
                        .when(tem_acoes && mostra_acoes, |d| d.invisible())
                        .children(self.meta)
                        .children(self.meta_inferior),
                )
                .when(tem_acoes, |d| {
                    // Opacidade, e não `invisible`: o menu aberto do "…" continua na tela quando o
                    // ponteiro sai do cartão.
                    d.child(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .right_0()
                            .flex()
                            .items_center()
                            .gap(r(4.))
                            .when(!mostra_acoes, |d| d.opacity(0.).group_hover(GRUPO, |s| s.opacity(1.)))
                            .children(self.acoes),
                    )
                })
        });
        // Só o escolhido tem fundo. O aberto noutro painel fica só com o número dele, como no
        // protótipo: com o fundo do hover, dois seguidos (um escolhido, outro aberto) emendavam
        // um no outro (dono, 26/11/2026).
        let (fundo, hover) = match self.selecionado {
            true if self.fundo_por_fora => (transparent_black(), transparent_black()),
            // Na lista (a linha de uma linha só), o escolhido é o da lista: as cores dela podem ser
            // outras (Configurações › Aparência › Cores da lista).
            true if folgada => (Cores::selecao_da_lista(), Cores::selecao_da_lista()),
            true => (Cores::selecao(), Cores::selecao()),
            false => (transparent_black(), Cores::hover()),
        };
        div()
            .id(self.id)
            .group(GRUPO)
            .relative()
            .flex()
            .items_center()
            .gap(vao)
            .h(r(altura))
            .px(dentro_da_borda(8.))
            // Sem símbolo (os chats da lista), o título fica a 12 da borda; a linha de chat, com
            // 11 e 9.
            .when(simbolo.is_none(), |d| d.pl(dentro_da_borda(12.)))
            .when(folgada, |d| d.pl(dentro_da_borda(11.)).pr(dentro_da_borda(9.)))
            .rounded(raio_cartao)
            .bg(fundo)
            .border_1()
            .border_color(transparent_black())
            .when(self.realce, |d| d.border_color(Cores::destaque_borda()))
            .hover(move |s| s.bg(hover))
            .when(self.ao_clicar.is_some(), |d| d.cursor_pointer())
            .children(simbolo)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .justify_center()
                    .child(titulo)
                    .when_some(self.subtitulo.filter(|_| !uma_linha), |d, sub| {
                        d.child(
                            div()
                                .min_w_0()
                                .truncate()
                                .metadado()
                                .text_color(Cores::tenue())
                                .child(sub),
                        )
                    }),
            )
            .children(direita)
            .children(self.acao_fixa)
            .when_some(self.ao_clicar, |d, f| d.on_click(move |ev, window, cx| f(ev, window, cx)))
    }
}

/// A coluna de 30 do nível 1: o traço da árvore no meio (do topo do cartão ao fundo, mais a fresta
/// de 2 até o próximo; no primeiro, também os 13 até o avatar do pai, que fica a 11 do fundo do
/// cartão de 52; no último, só até o ponto) e o ponto por cima. O aro de rodando é vazado, então
/// o traço para a 2 dele; com dica, o ponto tem a dele (a palavra do estado).
fn coluna_da_arvore(
    simbolo: Option<Simbolo>,
    sinal: Option<Sinal>,
    dica: Option<SharedString>,
    ramo: (bool, bool),
    window: &Window,
) -> AnyElement {
    let (primeiro, ultimo) = ramo;
    let traco = || div().absolute().left_0().w(px(1.)).bg(Cores::traco());
    let vao = r(if sinal.is_some_and(Sinal::vazado) { 12. } else { 0. });
    let linha = div()
        .absolute()
        .left(relative(0.5))
        .w(px(1.))
        .top(px(-1.))
        .bottom(px(-1.))
        .flex()
        .flex_col()
        .child(div().flex_1().bg(Cores::traco()))
        .child(div().flex_none().h(vao))
        .child(div().flex_1().when(!ultimo, |d| d.bg(Cores::traco())))
        .when(!ultimo, |d| d.child(traco().top(relative(1.)).h(esp::E2)))
        .when(primeiro, |d| d.child(traco().bottom(relative(1.)).h(r(13.))));
    let ponto = match (sinal, simbolo) {
        (Some(sinal), _) => Some(sinal.ponto(8.).into_any_element()),
        (None, Some(s)) => Some(s.desenhar(20., window)),
        (None, None) => None,
    };
    let ponto = match (ponto, dica) {
        (Some(ponto), Some(dica)) => Some(
            div()
                .id("ponto-da-arvore")
                .flex_none()
                .size(r(30.))
                .flex()
                .items_center()
                .justify_center()
                .child(ponto)
                .dica_no_ponteiro(move |window, cx| Tooltip::new(dica.clone()).build(window, cx))
                .into_any_element(),
        ),
        (ponto, _) => ponto,
    };
    div()
        .relative()
        .flex_none()
        .w(r(30.))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .child(linha)
        .children(ponto)
        .into_any_element()
}

/// O que vai à direita de uma linha de opção.
pub enum Controle {
    Interruptor { ligado: bool, ao_mudar: Rc<dyn Fn(bool, &mut Window, &mut App)> },
    Elemento(AnyElement),
    Nenhum,
}

/// Linha de preferência no estilo do libadwaita: título, descrição e controle à direita.
#[derive(IntoElement)]
pub struct LinhaDeOpcao {
    id: ElementId,
    titulo: SharedString,
    arco_iris: bool,
    simbolo: Option<(Lucide, Hsla)>,
    /// O glifo colorido de uma IA antes do título (a lista das IAs nas Configurações).
    marca: Option<super::base::Marca>,
    descricao: Option<AnyElement>,
    aviso: Option<SharedString>,
    info: Option<SharedString>,
    controle: Controle,
    campo: Option<AnyElement>,
    desabilitada: Option<SharedString>,
    embaixo: bool,
    /// Outras palavras pelas quais a busca das Configurações acha a linha ("fonte" para a Letra).
    chaves: SharedString,
    /// Os campos do `Config` que a linha muda: com eles, as Configurações sabem se ela está no
    /// padrão.
    campos: &'static [&'static str],
    /// O ↺ ao lado do controle: o valor não é o de fábrica, e o clique volta a ele.
    voltar: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
    /// A linha inteira leva a outro lugar (a seta à direita é só o sinal).
    abrir: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
    /// O peso e a cor do título: o comum, o de cabeça de um grupo de cores (600) ou o de uma linha
    /// que pertence à de cima (tênue), como nas Cores da Aparência do protótipo.
    realce: RealceDoTitulo,
}

#[derive(Clone, Copy, PartialEq)]
enum RealceDoTitulo {
    Comum,
    Cabeca,
    Secundario,
}

impl LinhaDeOpcao {
    pub fn new(id: impl Into<ElementId>, titulo: impl Into<SharedString>) -> Self {
        LinhaDeOpcao {
            id: id.into(),
            titulo: titulo.into(),
            arco_iris: false,
            simbolo: None,
            marca: None,
            descricao: None,
            aviso: None,
            info: None,
            controle: Controle::Nenhum,
            campo: None,
            desabilitada: None,
            embaixo: false,
            chaves: SharedString::default(),
            campos: &[],
            voltar: None,
            abrir: None,
            realce: RealceDoTitulo::Comum,
        }
    }

    /// O título em 600: a linha que abre um grupo (Tema, Cores da lista, Fundo animado).
    pub fn cabeca(mut self) -> Self {
        self.realce = RealceDoTitulo::Cabeca;
        self
    }

    /// O título no tênue: a linha que detalha a de cima (Destaque, Fundo, Contraste).
    pub fn secundaria(mut self) -> Self {
        self.realce = RealceDoTitulo::Secundario;
        self
    }

    /// Texto, ou um elemento ("Medindo…" com o spinner), embaixo do título.
    pub fn descricao(mut self, d: impl IntoElement) -> Self {
        self.descricao = Some(d.into_any_element());
        self
    }

    /// Texto longo numa dica no (i), ao lado do título.
    pub fn info(mut self, d: impl Into<SharedString>) -> Self {
        self.info = Some(d.into());
        self
    }

    /// A linha inteira alterna o interruptor.
    pub fn interruptor(mut self, ligado: bool, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.controle = Controle::Interruptor { ligado, ao_mudar: Rc::new(f) };
        self
    }

    /// Menu, segmentado ou contador à direita.
    pub fn controle(mut self, e: impl IntoElement) -> Self {
        self.controle = Controle::Elemento(e.into_any_element());
        self
    }

    /// Campo embaixo do título (linha vertical).
    pub fn campo(mut self, e: impl IntoElement) -> Self {
        self.campo = Some(e.into_any_element());
        self
    }

    /// Só "Ultrathink".
    pub fn arco_iris(mut self) -> Self {
        self.arco_iris = true;
        self
    }

    /// Ícone antes do título, com o título na mesma cor (o Ultracode, em violeta).
    pub fn simbolo(mut self, icone: Lucide, cor: Hsla) -> Self {
        self.simbolo = Some((icone, cor));
        self
    }

    /// O glifo colorido de uma IA antes do título.
    pub fn marca(mut self, marca: super::base::Marca) -> Self {
        self.marca = Some(marca);
        self
    }


    /// Outras palavras pelas quais a busca das Configurações acha a linha.
    pub fn chaves(mut self, palavras: impl Into<SharedString>) -> Self {
        self.chaves = palavras.into();
        self
    }

    /// Os campos do `Config` que a linha muda.
    pub fn campos(mut self, campos: &'static [&'static str]) -> Self {
        self.campos = campos;
        self
    }

    /// Mostra o ↺, que volta o valor ao de fábrica.
    pub fn voltar(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.voltar = Some(Rc::new(f));
        self
    }

    /// O clique em qualquer ponto da linha. Um botão dentro dela segue com o dele.
    pub fn abrir(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.abrir = Some(Rc::new(f));
        self
    }

    pub fn id(&self) -> ElementId {
        self.id.clone()
    }

    pub fn campos_que_muda(&self) -> &'static [&'static str] {
        self.campos
    }

    /// O interruptor não precisa do ↺: um clique nele já é a volta.
    pub fn de_interruptor(&self) -> bool {
        matches!(self.controle, Controle::Interruptor { .. })
    }

    /// O que a busca lê: o nome, as outras palavras e a explicação da dica.
    pub fn textos_da_busca(&self) -> [&str; 3] {
        [&self.titulo, &self.chaves, self.info.as_deref().unwrap_or_default()]
    }

    /// Uma linha em âmbar embaixo da descrição (custo, carga); some com a linha desabilitada.
    pub fn aviso(mut self, a: impl Into<SharedString>) -> Self {
        self.aviso = Some(a.into());
        self
    }

    /// O título e o controle a 0,45, com o motivo no lugar da descrição, legível.
    pub fn desabilitada(mut self, motivo: impl Into<SharedString>) -> Self {
        self.desabilitada = Some(motivo.into());
        self
    }
}

/// Quanto o nome de uma linha pede antes de o controle descer: com menos que isso ele seria cortado.
/// Pela conta das letras (a 12,5, cada uma tem uns 6,6), com um teto para o nome comprido.
fn largura_do_nome(nome: &str) -> f32 {
    (nome.chars().count() as f32 * 6.6).clamp(120., 240.)
}

impl RenderOnce for LinhaDeOpcao {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let desabilitada = self.desabilitada.is_some();
        let nome = self.titulo.clone();
        let voltar = self.voltar.map(|f| {
            super::botao_icone(SharedString::from(format!("{}-voltar", self.id)), Lucide::RotateCcw, tr!("Voltar ao padrão"), super::TamanhoBotao::Linha, window, cx)
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    f(window, cx)
                })
        });
        let descricao = self.desabilitada.map(IntoElement::into_any_element).or(self.descricao);
        let aviso = self.aviso.filter(|_| !desabilitada);
        // Protótipo Linear (25/11/2026): o título em 12,5, a explicação longa na dica do título (sem
        // o ícone de informação) e o valor curto, quando há, embaixo em 11,5.
        let titulo = div()
            .id("titulo")
            .flex()
            .items_center()
            .gap(r(6.))
            .text_size(r(12.5))
            .line_height(r(16.))
            .font_weight(if self.realce == RealceDoTitulo::Cabeca { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
            .text_color(match (self.simbolo, self.realce) {
                (Some((_, cor)), _) => cor,
                (None, RealceDoTitulo::Secundario) => Cores::tenue(),
                (None, _) => Cores::texto(),
            })
            .map(|d| {
                if self.arco_iris {
                    d.child(texto_arco_iris(&self.titulo))
                } else {
                    d.min_w_0().child(div().min_w_0().truncate().child(self.titulo.clone()))
                }
            })
            .when_some(self.info, |d, info| d.dica_no_ponteiro(move |window, cx| Tooltip::new(info.clone()).build(window, cx)));
        // O ícone (ou o glifo da IA) numa coluna dele, na altura do título: a descrição fica embaixo
        // do nome, e não embaixo do ícone.
        let simbolo = match (self.simbolo, self.marca) {
            (Some((icone, cor)), _) => Some(div().text_color(cor).child(Icon::new(icone).with_size(tam(window, 14.))).into_any_element()),
            (None, Some(marca)) => Some(marca.glifo(14.).into_any_element()),
            (None, None) => None,
        }
        .map(|s| div().flex_none().h(r(16.)).flex().items_center().child(s));
        let mut controle_embaixo = None;
        let (direita, alternar) = match self.controle {
            Controle::Interruptor { ligado, ao_mudar } => {
                let f = ao_mudar.clone();
                let switch = Switch::new(SharedString::from(format!("{}-interruptor", self.id)))
                    .checked(ligado)
                    .color(Cores::ligado())
                    .disabled(desabilitada)
                    .on_click(move |novo, window, cx| f(*novo, window, cx));
                (Some(switch.into_any_element()), Some((ligado, ao_mudar)))
            }
            Controle::Elemento(e) if self.embaixo => {
                controle_embaixo = Some(div().flex().child(e));
                (None, None)
            }
            Controle::Elemento(e) => (Some(e), None),
            Controle::Nenhum => (None, None),
        };
        // Desabilitada, só o título e o controle apagam: com a linha inteira a 0,45, o motivo dava
        // 2,45:1 e não se lia. Ele vai em `apagado` cheio (relatório de design, 16/11/2026).
        let apagar = |d: Div| d.when(desabilitada, |d| d.opacity(crate::tema::opacidade::DESABILITADO));
        let titulo = apagar(div().min_w_0().child(titulo));
        let com_descricao = descricao.is_some() || aviso.is_some();
        div()
            .id(self.id)
            .flex()
            .flex_col()
            .justify_center()
            .gap(esp::E6)
            .min_h(r(36.))
            // Com duas linhas de texto, 4 em cima e embaixo as encostavam no fio.
            .py(if com_descricao { esp::E8 } else { esp::E4 })
            .pl(dentro_da_borda(12.))
            .pr(linear::ITEM_LADO)
            .child(
                div()
                    .flex()
                    // Um controle largo num lugar estreito desce para a linha de baixo, em vez de
                    // espremer o nome até sobrar uma letra por linha.
                    .flex_wrap()
                    .items_center()
                    .gap(esp::E8)
                    .when_some(simbolo, |d, s| {
                        // O vão do ícone ao nome é 6: o resto do vão da linha é do controle. Com
                        // descrição, o ícone fica na linha do nome; sem ela, no meio, como o nome.
                        d.child(apagar(div().flex_none().when(com_descricao, |d| d.self_start()).mr(-esp::E2).child(s)))
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(r(largura_do_nome(&nome)))
                            .child(titulo)
                            .when_some(descricao, |d, t| {
                                d.child(
                                    div()
                                        .text_size(r(11.5))
                                        .line_height(r(15.))
                                        .text_color(if desabilitada { Cores::apagado() } else { Cores::tenue() })
                                        .child(t),
                                )
                            })
                            .when_some(aviso, |d, t| d.child(div().text_size(r(11.5)).text_color(Cores::ambar()).child(t))),
                    )
                    .children(match (voltar, direita) {
                        (None, direita) => direita.map(|e| apagar(div().flex_none().max_w_full().ml_auto().child(e))),
                        // O ↺ fica fora do controle, encostado nele: o controle não muda de lugar.
                        (Some(voltar), direita) => Some(
                            div()
                                .flex()
                                .flex_none()
                                .max_w_full()
                                .ml_auto()
                                .items_center()
                                .gap(esp::E4)
                                .child(voltar)
                                .children(direita.map(|e| div().min_w_0().child(e))),
                        ),
                    }),
            )
            .children(self.campo.map(|e| apagar(div().child(e))))
            .children(controle_embaixo.map(apagar))
            .when_some(alternar.filter(|_| !desabilitada), |d, (ligado, f)| {
                d.cursor_pointer().on_click(move |_, window, cx| f(!ligado, window, cx))
            })
            .when_some(self.abrir.filter(|_| !desabilitada), |d, f| {
                d.cursor_pointer().hover(|s| s.bg(Cores::hover())).on_click(move |_, window, cx| f(window, cx))
            })
    }
}

/// Uma linha de um grupo: a de opção, que a busca e o "voltar ao padrão" das Configurações sabem
/// ler, ou outra coisa (a conta com a bolinha, o QR code).
pub enum LinhaDoGrupo {
    Opcao(Box<LinhaDeOpcao>),
    Outra(AnyElement),
}

impl From<LinhaDeOpcao> for LinhaDoGrupo {
    fn from(linha: LinhaDeOpcao) -> Self {
        LinhaDoGrupo::Opcao(Box::new(linha))
    }
}

impl From<AnyElement> for LinhaDoGrupo {
    fn from(elemento: AnyElement) -> Self {
        LinhaDoGrupo::Outra(elemento)
    }
}

impl From<Div> for LinhaDoGrupo {
    fn from(elemento: Div) -> Self {
        LinhaDoGrupo::Outra(elemento.into_any_element())
    }
}

impl From<Stateful<Div>> for LinhaDoGrupo {
    fn from(elemento: Stateful<Div>) -> Self {
        LinhaDoGrupo::Outra(elemento.into_any_element())
    }
}

/// Grupo de preferências: rótulo de seção e as linhas numa caixa com divisórias.
#[derive(IntoElement)]
pub struct GrupoDeOpcoes {
    titulo: Option<SharedString>,
    linhas: Vec<LinhaDoGrupo>,
    /// O clique no título (o resultado da busca leva à parte de onde ele veio).
    ao_clicar_no_titulo: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
}

impl GrupoDeOpcoes {
    pub fn new(titulo: Option<SharedString>) -> Self {
        GrupoDeOpcoes { titulo, linhas: Vec::new(), ao_clicar_no_titulo: None }
    }

    pub fn linha(mut self, l: impl Into<LinhaDoGrupo>) -> Self {
        self.linhas.push(l.into());
        self
    }

    pub fn titulo(&self) -> Option<&SharedString> {
        self.titulo.as_ref()
    }

    pub fn sem_titulo(mut self) -> Self {
        self.titulo = None;
        self
    }

    /// Troca o título e o faz levar a algum lugar.
    pub fn com_titulo(mut self, titulo: impl Into<SharedString>, ao_clicar: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.titulo = Some(titulo.into());
        self.ao_clicar_no_titulo = Some(Rc::new(ao_clicar));
        self
    }

    /// As linhas de opção, na ordem.
    pub fn opcoes(&self) -> impl Iterator<Item = &LinhaDeOpcao> {
        self.linhas.iter().filter_map(|l| match l {
            LinhaDoGrupo::Opcao(linha) => Some(&**linha),
            LinhaDoGrupo::Outra(_) => None,
        })
    }

    /// Só as linhas de opção que `serve` aceita; `None` se não sobra nenhuma.
    pub fn so_as(mut self, serve: impl Fn(&LinhaDeOpcao) -> bool) -> Option<Self> {
        self.linhas.retain(|l| matches!(l, LinhaDoGrupo::Opcao(l) if serve(l)));
        (!self.linhas.is_empty()).then_some(self)
    }

    /// Passa cada linha de opção por `f`.
    pub fn cada_opcao(mut self, f: impl Fn(LinhaDeOpcao) -> LinhaDeOpcao) -> Self {
        self.linhas = self
            .linhas
            .into_iter()
            .map(|l| match l {
                LinhaDoGrupo::Opcao(l) => f(*l).into(),
                outra => outra,
            })
            .collect();
        self
    }
}

impl RenderOnce for GrupoDeOpcoes {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let n = self.linhas.len();
        let mut filhos: Vec<AnyElement> = Vec::with_capacity(n * 2);
        for (i, linha) in self.linhas.into_iter().enumerate() {
            filhos.push(match linha {
                LinhaDoGrupo::Opcao(linha) => linha.into_any_element(),
                LinhaDoGrupo::Outra(elemento) => elemento,
            });
            // Entre as linhas, um fio quase sumido.
            if i + 1 < n {
                filhos.push(div().h(px(1.)).bg(Cores::forte().opacity(0.04)).into_any_element());
            }
        }
        // Protótipo Linear (25/11/2026): o rótulo em 11/600 no tênue, a 5 do cartão no fundo da
        // caixa, de canto 14, sem fio. Ele começa na coluna dos títulos das linhas (eram três
        // margens na mesma página: a do nome dela, a do rótulo e a das linhas).
        div()
            .flex()
            .flex_col()
            .gap(linear::CONTEXTO_VAO)
            .when_some(self.titulo, |d, t| {
                let rotulo = div()
                    .px(dentro_da_borda(12.))
                    .pt(esp::E2)
                    .text_size(r(11.))
                    .line_height(r(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(Cores::tenue());
                d.child(match self.ao_clicar_no_titulo {
                    None => rotulo.child(t).into_any_element(),
                    Some(f) => div()
                        .flex()
                        .child(
                            rotulo
                                .id(SharedString::from(format!("titulo-{t}")))
                                .cursor_pointer()
                                .hover(|s| s.text_color(Cores::texto()))
                                .on_click(move |_, window, cx| f(window, cx))
                                .child(t),
                        )
                        .into_any_element(),
                })
            })
            .child(div().flex().flex_col().rounded(raio::CARTAO).bg(Cores::caixa_preta()).overflow_hidden().children(filhos))
    }
}

/// Um item da lista de escolha.
pub struct ItemDeEscolha {
    pub chave: SharedString,
    pub simbolo: Option<Simbolo>,
    pub titulo: SharedString,
    pub descricao: Option<SharedString>,
    pub selos: Vec<Selo>,
    pub desabilitado: Option<SharedString>,
    /// Outras palavras que a busca encontra.
    pub termos: Option<SharedString>,
    /// O atalho que faz o mesmo, em teclas, à direita (a linha de ação "Nova conversa").
    pub teclas: Option<Vec<SharedString>>,
    /// A linha abre outras no lugar ("Outras versões" do seletor de modelo): a seta logo depois do
    /// título, para a direita fechada e para baixo aberta.
    pub seta: Option<bool>,
}

impl ItemDeEscolha {
    pub fn new(chave: impl Into<SharedString>, titulo: impl Into<SharedString>) -> Self {
        ItemDeEscolha {
            chave: chave.into(),
            simbolo: None,
            titulo: titulo.into(),
            descricao: None,
            selos: Vec::new(),
            desabilitado: None,
            termos: None,
            teclas: None,
            seta: None,
        }
    }
}

pub struct GrupoDeEscolha {
    pub titulo: Option<SharedString>,
    pub itens: Vec<ItemDeEscolha>,
}

pub enum EventoEscolha {
    Escolheu(SharedString),
    Fechou,
}

/// Lista com busca (modelo, "/", "@", "Ir para…"), sobre o `Command` do kit: busca sempre com o
/// foco, ↑/↓ pulando os desabilitados, Enter escolhe, Esc em dois tempos.
pub struct ListaDeEscolha {
    estado: Entity<CommandState>,
    placeholder: SharedString,
    grupos: Rc<Vec<GrupoDeEscolha>>,
    filtrados: Option<Rc<Vec<GrupoDeEscolha>>>,
    escolhido: Option<SharedString>,
    filtro: Option<Rc<dyn Fn(&str) -> Vec<GrupoDeEscolha>>>,
    rodape: Option<Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>>,
    simbolos_dos_grupos: Vec<(SharedString, Rc<Simbolo>)>,
    /// O escolhido vai na ficha de metal, como nos popovers de escolha (o seletor de modelo).
    ficha_no_escolhido: bool,
    /// Onde o realce do teclado começa ao abrir, quando não é no escolhido (no "+" do painel, a
    /// linha de criar: o Enter cria, e o visto fica no chat à vista).
    cursor: Option<SharedString>,
    /// Num diálogo (a paleta, as mensagens, a pasta da conversa nova): a busca é o topo dele, e a
    /// lista é mais alta que num popover.
    em_dialogo: bool,
    /// Sem o campo de busca (o seletor de modelo do protótipo: a lista é curta).
    sem_busca: bool,
    /// Cada item numa linha só, o título e a descrição lado a lado (o seletor de modelo e os
    /// diálogos de lista).
    uma_linha: bool,
}

impl EventEmitter<EventoEscolha> for ListaDeEscolha {}

impl Focusable for ListaDeEscolha {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.estado.read(cx).focus_handle(cx)
    }
}

impl ListaDeEscolha {
    pub fn new(placeholder: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        ListaDeEscolha {
            estado: cx.new(|cx| CommandState::new(window, cx)),
            placeholder: placeholder.to_string().into(),
            grupos: Rc::new(Vec::new()),
            filtrados: None,
            escolhido: None,
            filtro: None,
            rodape: None,
            simbolos_dos_grupos: Vec::new(),
            ficha_no_escolhido: false,
            cursor: None,
            em_dialogo: false,
            sem_busca: false,
            uma_linha: false,
        }
    }

    /// Sem o campo de busca: as setas e o Enter continuam valendo.
    pub fn sem_busca(&mut self, sim: bool) {
        self.sem_busca = sim;
    }

    /// Cada item numa linha só (ver `uma_linha`).
    pub fn uma_linha(&mut self, sim: bool) {
        self.uma_linha = sim;
    }

    /// A lista de um diálogo inteiro (`dialogos::dialogo_de_lista`): a busca é o topo dele, e a
    /// lista tem mais altura que num popover. Cada item vai numa linha: na mesma lista, os
    /// arquivos da raiz tinham uma e os de uma pasta duas, e a altura mudava de item para item.
    pub fn em_dialogo(&mut self) {
        self.em_dialogo = true;
        self.uma_linha = true;
    }

    /// O realce do teclado começa nesta chave ao abrir (sem ela, no escolhido).
    pub fn cursor_em(&mut self, chave: Option<SharedString>) {
        self.cursor = chave;
    }

    /// O escolhido na ficha de metal (o visto continua), como nos popovers de escolha.
    pub fn ficha_no_escolhido(&mut self, sim: bool) {
        self.ficha_no_escolhido = sim;
    }

    /// Símbolo 16 antes do rótulo do grupo de título `titulo` (o logo do Claude no grupo
    /// "Claude", e os itens sem símbolo).
    pub fn simbolo_do_grupo(&mut self, titulo: impl Into<SharedString>, simbolo: Simbolo) {
        let titulo = titulo.into();
        self.simbolos_dos_grupos.retain(|(t, _)| *t != titulo);
        self.simbolos_dos_grupos.push((titulo, Rc::new(simbolo)));
    }

    pub fn definir(&mut self, grupos: Vec<GrupoDeEscolha>, escolhido: Option<SharedString>, cx: &mut Context<Self>) {
        self.grupos = Rc::new(grupos);
        self.filtrados = None;
        self.escolhido = escolhido;
        cx.notify();
    }

    /// O que está escrito na busca agora (para redefinir a lista sem perder o filtro).
    pub fn busca(&self, cx: &App) -> String {
        self.estado.read(cx).query(cx).to_string()
    }

    /// Busca própria (arquivos: o nome antes da pasta); a lista mostra o que ela devolver.
    pub fn filtro_proprio(&mut self, f: impl Fn(&str) -> Vec<GrupoDeEscolha> + 'static) {
        self.filtro = Some(Rc::new(f));
    }

    pub fn rodape(&mut self, e: impl Fn(&mut Window, &mut App) -> AnyElement + 'static) {
        self.rodape = Some(Rc::new(e));
    }

    /// Limpa a busca, realça o escolhido e foca a busca.
    pub fn abrir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.filtrados = None;
        let escolhido = self.cursor.clone().or_else(|| self.escolhido.clone()).and_then(|chave| posicao(&self.grupos, &chave));
        let com_busca = !self.sem_busca;
        self.estado.update(cx, |estado, cx| {
            estado.set_searchable(com_busca);
            estado.set_query("", window, cx);
            estado.set_selected_index(escolhido, window, cx);
        });
        self.estado.update(cx, |estado, cx| estado.focus(window, cx));
        cx.notify();
    }
}

/// Onde está a chave, nas coordenadas do `Command` (grupo, item).
fn posicao(grupos: &[GrupoDeEscolha], chave: &str) -> Option<IndexPath> {
    grupos.iter().enumerate().find_map(|(g, grupo)| {
        let i = grupo.itens.iter().position(|item| item.chave == chave)?;
        Some(IndexPath::new(i).section(g))
    })
}

/// Passo de 48 com descrição e 32 sem; o check fica à direita, na coluna dos selos. Com `ficha`,
/// o escolhido vai na ficha de metal, que sangra pela margem de 8 da linha do `Command` até a
/// borda dela (em cima do véu, só `forte` e `texto`). Com `uma_linha`, o jeito do seletor de
/// modelo do protótipo: 28 de altura, símbolo 16, o título e a descrição lado a lado, e a seta de
/// abrir na coluna da direita (com a `ficha`, o título em seminegrito, como nele).
fn linha_de_escolha(item: &ItemDeEscolha, escolhido: bool, ficha: bool, uma_linha: bool, window: &Window) -> Div {
    if uma_linha {
        return linha_unica(item, escolhido, ficha, window);
    }
    let descrito = item.descricao.is_some();
    let na_ficha = ficha && escolhido;
    let sangria = tam(window, 8.);
    div()
        .relative()
        .when(na_ficha, |d| {
            let lado = if descrito { 40. } else { 28. };
            d.child(div().absolute().top_0().bottom_0().left(-sangria).right(-sangria).child(ficha_de_metal(lado)))
        })
        .flex()
        .items_center()
        // O mesmo vão com e sem descrição: numa lista que mistura as duas (os arquivos da raiz e os
        // de uma pasta), os nomes ficavam em colunas diferentes.
        .gap(esp::E8)
        .w_full()
        // Mais baixas que antes (48 e 32), com o título em 13: cabe mais no popover (dono,
        // 18/11/2026: "deixa os menus menor").
        .h(if descrito { altura::ESCOLHA_2 } else { altura::BARRA })
        .children(item.simbolo.as_ref().and_then(Simbolo::copia).map(|s| s.desenhar(18., window)))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(esp::E4)
                        .min_w_0()
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(r(13.))
                                .line_height(r(18.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if escolhido { Cores::forte() } else { Cores::texto() })
                                .child(item.titulo.clone()),
                        )
                        .when_some(item.seta, |d, aberta| {
                            d.child(
                                div()
                                    .flex_none()
                                    .text_color(Cores::tenue())
                                    .child(Icon::new(if aberta { Lucide::ChevronDown } else { Lucide::ChevronRight }).with_size(tam(window, 14.))),
                            )
                        }),
                )
                .when_some(item.descricao.clone(), |d, t| {
                    d.child(
                        div()
                            .truncate()
                            .metadado()
                            .text_color(if na_ficha { Cores::texto() } else { Cores::tenue() })
                            .child(t),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(esp::E4)
                .children(item.selos.iter().cloned())
                .children(item.teclas.clone().map(super::desenho_teclas))
                .when(escolhido, |d| {
                    d.child(
                        div()
                            .text_color(if na_ficha { Cores::forte() } else { Cores::destaque_texto() })
                            .child(Icon::new(Lucide::Check).with_size(tam(window, 16.))),
                    )
                }),
        )
}

fn linha_unica(item: &ItemDeEscolha, escolhido: bool, ficha: bool, window: &Window) -> Div {
    let na_ficha = ficha && escolhido;
    let sangria = tam(window, 8.);
    div()
        .relative()
        .when(na_ficha, |d| d.child(div().absolute().top_0().bottom_0().left(-sangria).right(-sangria).child(ficha_de_metal(28.))))
        .flex()
        .items_center()
        .gap(esp::E8)
        .w_full()
        .h(altura::BARRA)
        .children(item.simbolo.as_ref().and_then(Simbolo::copia).map(|s| s.desenhar(16., window)))
        .child(
            div()
                .flex_none()
                .max_w(relative(if item.descricao.is_some() { 0.7 } else { 0.9 }))
                .truncate()
                .text_size(r(13.))
                .line_height(r(18.))
                .font_weight(if ficha { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                .text_color(if escolhido { Cores::forte() } else { Cores::texto() })
                .child(item.titulo.clone()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .metadado()
                .text_color(if na_ficha { Cores::texto() } else { Cores::tenue() })
                .children(item.descricao.clone()),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(esp::E4)
                .children(item.selos.iter().cloned())
                .children(item.teclas.clone().map(super::desenho_teclas))
                .when(escolhido, |d| {
                    d.child(
                        div()
                            .text_color(if na_ficha { Cores::forte() } else { Cores::tenue() })
                            .child(Icon::new(Lucide::Check).with_size(tam(window, 14.))),
                    )
                })
                .when_some(item.seta, |d, aberta| {
                    d.child(
                        div()
                            .text_color(Cores::tenue())
                            .child(Icon::new(if aberta { Lucide::ChevronDown } else { Lucide::ChevronRight }).with_size(tam(window, 14.))),
                    )
                }),
        )
}

impl Render for ListaDeEscolha {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Até 440, mas cabendo na janela com o resto do popover em volta (abas, rodapé, a caixa
        // embaixo): com zoom alto, o popover de modelo passava da borda e cortava o rodapé
        // (relatório de design, 17/11/2026).
        let teto = if self.em_dialogo {
            // Com a busca em cima e as margens do diálogo em volta, sem passar da janela.
            (window.viewport_size().height - r(260.).to_pixels(window.rem_size())).min(r(460.).to_pixels(window.rem_size())).max(px(200.))
        } else {
            (window.viewport_size().height - px(360.)).min(r(440.).to_pixels(window.rem_size())).max(px(160.))
        };
        let lista = cx.entity().downgrade();
        let grupos = self.filtrados.clone().unwrap_or_else(|| self.grupos.clone());
        let escolhido = self.escolhido.clone();
        let ficha = self.ficha_no_escolhido;
        let uma_linha = self.uma_linha;
        let mut comando = Command::new(&self.estado)
            .searchable(!self.sem_busca)
            .placeholder(self.placeholder.clone())
            .bordered(false)
            .max_h(teto)
            .empty(|estado, _, cx| {
                EstadoVazio::new(Lucide::Search, tr!("Nada encontrado para “{termo}”", termo = estado.query(cx)))
            });
        for (g, grupo) in grupos.iter().enumerate() {
            let mut grupo_cmd = CommandGroup::new();
            if let Some(titulo) = &grupo.titulo {
                grupo_cmd = grupo_cmd.label(titulo.clone());
                if let Some((_, simbolo)) = self.simbolos_dos_grupos.iter().find(|(t, _)| t == titulo) {
                    let simbolo = simbolo.clone();
                    grupo_cmd = grupo_cmd.label_prefix(move |window, _| {
                        simbolo.copia().map(|s| s.desenhar(16., window)).unwrap_or_else(|| div().into_any_element())
                    });
                }
            }
            for (i, item) in grupo.itens.iter().enumerate() {
                let marcado = escolhido.as_ref() == Some(&item.chave);
                let grupos = grupos.clone();
                let mut linha = CommandItem::new()
                    .label(item.titulo.clone())
                    .disabled(item.desabilitado.is_some())
                    // O escolhido já tem a ficha de metal: o realce claro do ponteiro não vai
                    // por baixo dela (sobrava nos cantos e lavava o metal).
                    .sem_realce(marcado && ficha)
                    .child(move |window, _| linha_de_escolha(&grupos[g].itens[i], marcado, ficha, uma_linha, window));
                if let Some(termos) = &item.termos {
                    linha = linha.keywords([termos.clone()]);
                }
                grupo_cmd = grupo_cmd.item(linha);
            }
            comando = comando.group(grupo_cmd);
        }
        let ao_escolher = grupos.clone();
        comando = comando
            .on_confirm({
                let lista = lista.clone();
                move |ix, _, cx| {
                    let Some(item) = ao_escolher.get(ix.section).and_then(|g| g.itens.get(ix.row)) else {
                        return;
                    };
                    let chave = item.chave.clone();
                    let _ = lista.update(cx, |_, cx| cx.emit(EventoEscolha::Escolheu(chave)));
                }
            })
            .on_cancel({
                let lista = lista.clone();
                move |_, cx| {
                    let _ = lista.update(cx, |_, cx| cx.emit(EventoEscolha::Fechou));
                }
            });
        if let Some(filtro) = self.filtro.clone() {
            comando = comando.filterable(false).on_query(move |busca, _, cx| {
                let resultado = Rc::new(filtro(busca));
                let _ = lista.update(cx, |l, cx| {
                    l.filtrados = Some(resultado);
                    cx.notify();
                });
            });
        }
        if let Some(rodape) = self.rodape.clone() {
            comando = comando.footer(move |_, window, cx| rodape(window, cx));
        }
        if !self.em_dialogo {
            return div().w_full().child(comando);
        }
        // O Command do kit pinta o fundo do popover por cima de tudo: no diálogo, ele fica
        // transparente, e o que aparece é o fundo do diálogo.
        div().w_full().child(comando.no_dialogo(true).bg(gpui_kit::transparent_black()))
    }
}
