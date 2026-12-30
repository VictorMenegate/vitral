//! A janela do Vitral: barra lateral com os chats, as conversas no meio e o painel do chat
//! (e o arquivo aberto) à direita, em cartões de vidro como na Stained Glass UI.

pub mod componentes;
mod abas_direita;
mod acentos;
/// O texto sem acento e em minúscula, para comparar nomes (`/conta automática` e "Automatica").
pub fn acentos_normalizados(texto: &str) -> String {
    acentos::normalizar(texto)
}
mod agendar;
pub mod arranjo;
mod boas_vindas;
mod abertura;
pub mod atalhos;
mod atualizacao;
mod avisos_no_app;
mod bifurcar;
mod busca_conversa;
mod caixa_entrada;
mod checagens;
mod colar_html;
mod comentarios_diff;
mod composer;
mod configuracoes;
mod conversa;
mod copias;
mod dialogos;
mod escolha_de_conta;
mod este_chat;
mod edicao;
mod editor_arquivo;
mod enviadas;
mod falas;
mod figuras;
mod fila;
mod fileira;
mod git_da_pasta;
pub(crate) mod imagens;
mod lateral;
mod links_arquivo;
mod mapa_agentes;
mod mcp_servidores;
mod memoria_equipe;
mod mencao;
mod mensagens;
mod menus;
pub mod movimento;
mod orquestra;
mod painel_contas;
mod pilulas;
mod fechar;
mod pagina;
mod pagina_md;
mod painel_arquivo;
mod paleta;
mod pergunta;
mod previa_markdown;
mod bots;
mod interface;
mod navegador;
mod navegador_flutuante;
mod navegador_na_conversa;
mod quadro_ideias;
mod ramo;
pub(crate) mod paineis;
mod rascunhos;
mod resumo;
mod resumo_do_dia;
mod recuperacao;
mod recordar;
mod reenvio;
mod seletor_arquivos;
mod sumario;
mod trilho;
mod onde_uso;
mod uso_plano;
mod visor_imagem;
mod voz;
mod vista_mensagens;
pub mod zoom;

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    time::Duration,
};

use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, ResizableState, WindowExt as _, h_resizable, resizable_panel,
    h_flex, v_flex,
    input::{InputEvent, InputState},
    spinner::compasso_recente,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::{
    escolhas::AoAbrir,
    modelo::{self, Reforco},
    motor::Motor,
    tema::{Cores, Lucide, esp, r, tam},
};
use componentes::{Flutuante as _, TamanhoBotao, botao_icone, metal};

/// O que o app do celular usa daqui (`crate::celular`): a vista em JSON e as escolhas da caixa.
pub(crate) use composer::{escolher_modelo, esforco_existe, modo_existe};
pub(crate) use mensagens::celular as vista_do_celular;

actions!(vitral, [NovaConversa, Buscar, AlternarPainel, AlternarLista]);
actions!(vitral, [IrParaPainel1, IrParaPainel2, IrParaPainel3, IrParaPainel4]);
actions!(vitral, [FecharGaveta]);
actions!(vitral, [AumentarZoom, DiminuirZoom, ZoomPadrao]);
actions!(vitral, [AbrirMenuVitral, AbrirConfiguracoes, ProximaPendencia, PendenciaAnterior, IrAoFim]);
actions!(vitral, [FecharPainel, PainelAnterior, PainelSeguinte, MoverPainelEsquerda, MoverPainelDireita]);
// Ctrl+Tab e Ctrl+Shift+Tab andam pelas abas do painel ativo; Ctrl+Shift+T reabre a última
// fechada; Ctrl+Shift+C copia a última resposta do chat à vista.
actions!(vitral, [AbaSeguinte, AbaAnterior, ReabrirAba, CopiarUltimaResposta]);
// A seta para cima na caixa vazia e o "?" fora de um campo de texto.
actions!(vitral, [EditarUltima, CorrigirUltima, RecordarAnterior, RecordarSeguinte, AbrirAtalhos]);
// Shift+F10 e a tecla Menu: o menu do painel ativo (o "⋯" do cabeçalho saiu; o botão direito no
// cabeçalho e nas abas abre o mesmo).
actions!(vitral, [AbrirMenuDoPainel]);
// Ctrl+I: o quadro de ideias.
actions!(vitral, [AbrirQuadroDeIdeias, AbrirNavegador]);
// Linear (25/11/2026): o modo foco deixa só as conversas na janela (Ctrl+Alt; era Ctrl+.).
actions!(vitral, [AlternarFoco]);
// Teclado e organização (24/11/2026): Alt+↑/↓ pulam de mensagem sua em mensagem sua; PgUp/PgDn
// rolam a conversa; Ctrl+Shift+Enter maximiza o painel; Alt+PgUp/PgDn levam a aba ao painel
// vizinho e Alt+Shift+PgUp/PgDn abrem um painel ao lado com ela; Ctrl+Alt+A arquiva o chat do
// painel ativo e o Ctrl+Z, fora de campo, desfaz enquanto o aviso estiver na tela.
actions!(
    vitral,
    [
        MensagemAnterior,
        MensagemSeguinte,
        PaginaAcima,
        PaginaAbaixo,
        MaximizarPainel,
        MoverAbaEsquerda,
        MoverAbaDireita,
        DividirAbaEsquerda,
        DividirAbaDireita,
        ArquivarChatAtivo,
        DesfazerArquivar
    ]
);


/// Por quanto tempo o Esc armado espera o segundo (item 6.2).
const ESC_ARMADO: Duration = Duration::from_secs(3);

/// Seções da lista que começam recolhidas.
const RECOLHIDAS_DE_INICIO: [&str; 1] = ["Mais antigas"];

/// Larguras normais da lista e do painel da direita, e o mínimo de cada conversa. Todas as
/// medidas das partes são a 100% e crescem com o zoom (a 150%, a lista normal tem 375 px). As do
/// protótipo Linear (`PADRAO` de lá: lista 250, Detalhes 232, arquivo 560; dono, 26/11/2026:
/// "faz os tamanhos padrão das telas ser igual tá no protótipo").
const LATERAL: f32 = 250.;
const DIREITA: f32 = 232.;
/// A largura da direita com um arquivo aberto, guardada à parte (protótipo Linear, 25/11/2026):
/// o código pede mais lugar que os Detalhes.
const ARQUIVO: f32 = 560.;
const MIN_CONVERSA: f32 = 280.;
/// Menos que isso a conversa não se lê: é o mínimo mesmo com a janela apertada.
const MIN_APERTADO: f32 = 200.;
/// Largura que um painel novo precisa ter para valer a pena abrir.
const MIN_NOVO_PAINEL: f32 = 240.;
/// Até onde a lista e o painel da direita vão no arrasto.
const FAIXA_LISTA: (f32, f32) = (200., 400.);
/// A menor largura da lista: no arrasto ela estreita até aqui e fica onde foi deixada, mas não
/// recolhe (dono, 26/11/2026: "não é pra dar pra minimizar a lista mais", e depois "faz esse menu
/// dar pra ficar menor"). Quem a esconde é o modo foco. Antes ela recolhia abaixo de 160.
const LISTA_MINIMA: f32 = 160.;
const FAIXA_DIREITA: (f32, f32) = (200., 380.);
/// A faixa da direita com um arquivo aberto (a do protótipo).
const FAIXA_ARQUIVO: (f32, f32) = (380., 960.);
/// O que a gaveta deixa da conversa à mostra, para o clique fora fechá-la.
const FRESTA_GAVETA: f32 = 40.;

/// Quanto o zoom multiplica as medidas de desenho (1 rem = 15 px a 100%).
pub(super) fn escala(window: &Window) -> f32 {
    window.rem_size().as_f32() / 15.
}

/// Onde fica o painel da direita neste quadro.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Direita {
    /// Ao lado das conversas.
    Ancorada,
    /// Não cabe ao lado: abre por cima, como gaveta.
    Gaveta,
    /// Fechado ou sem nada para mostrar.
    Fechada,
}

/// Gaveta aberta por cima das conversas.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gaveta {
    Lista,
    Direita,
}

/// Os flutuantes que a janela controla (`Janela::so_um_flutuante`): um aberto por vez.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum QualFlutuante {
    /// O menu do logo (F10).
    MenuVitral,
    /// "O que precisa de você", do sino ou do logo recolhido.
    Sino,
    /// Os popovers de modelo e de esforço da caixa (`pop_caixa`).
    Caixa,
    /// O "⋯" do painel.
    MenuPainel(u64),
    /// O histórico do cabeçalho do painel.
    Historico(u64),
}

/// Como a largura da janela se divide entre lista, conversas e painel da direita. As larguras
/// são em px de verdade, já com o zoom.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Orcamento {
    /// Largura para as partes (sem sombra, margem e trilho).
    util: f32,
    /// O zoom em que as medidas a 100% foram multiplicadas.
    escala: f32,
    /// A lista fica ancorada à esquerda (senão, só como gaveta).
    lista: bool,
    direita: Direita,
    /// A lista e o painel da direita caberiam ao lado das conversas, se pedidos.
    cabe_lista: bool,
    cabe_direita: bool,
    min_conversa: f32,
    /// Até onde a lista e o painel da direita podem ser alargados sem empurrar as conversas.
    max_lista: f32,
    max_direita: f32,
    /// O mesmo, com um arquivo aberto à direita.
    max_arquivo: f32,
    /// Quantas conversas cabem lado a lado nesta largura.
    cabem: usize,
}

/// A gaveta fecha quando a parte dela volta a caber ao lado das conversas (ou some).
fn gaveta_fecha_sozinha(gaveta: Gaveta, o: &Orcamento) -> bool {
    match gaveta {
        Gaveta::Lista => o.lista,
        Gaveta::Direita => o.direita != Direita::Gaveta,
    }
}

/// Decide o que fica ancorado: com pouca largura, o painel da direita vira gaveta primeiro,
/// depois a lista, e só então as conversas ficam abaixo de 280 (a 100%). `util` é em px e
/// `escala` é o zoom: a 150% a lista pede 468 px, então numa janela igual ela vira gaveta antes.
fn orcamento(util: f32, escala: f32, n: usize, lista: bool, direita: bool) -> Orcamento {
    let u = |medida: f32| medida * escala;
    let n = n.max(1) as f32;
    let conversas = n * u(MIN_CONVERSA);
    let cabe_lista = u(LATERAL) + conversas <= util;
    let lista = lista && cabe_lista;
    let largura_lista = if lista { u(LATERAL) } else { 0. };
    let cabe_direita = largura_lista + u(DIREITA) + conversas <= util;
    let direita = match (direita, cabe_direita) {
        (false, _) => Direita::Fechada,
        (true, true) => Direita::Ancorada,
        (true, false) => Direita::Gaveta,
    };
    let min_conversa = if conversas <= util {
        u(MIN_CONVERSA)
    } else {
        (util / n).floor().max(u(MIN_APERTADO))
    };
    // O que sobra além das conversas é dividido na proporção das larguras normais.
    let sobra = util - n * min_conversa;
    let ancorado = largura_lista + if direita == Direita::Ancorada { u(DIREITA) } else { 0. };
    let maximo = |normal: f32, (min, max): (f32, f32)| {
        if ancorado > 0. {
            (sobra * u(normal) / ancorado).floor().clamp(u(min), u(max))
        } else {
            u(max)
        }
    };
    // O arquivo e o navegador pedem mais largura que "Detalhes": quando o mínimo deles não cabe ao
    // lado das conversas, ficam com o que sobra, sem passar da borda da janela.
    let sobra_da_direita = (util - largura_lista - n * min_conversa).max(u(DIREITA));
    Orcamento {
        util,
        escala,
        lista,
        direita,
        cabe_lista,
        cabe_direita,
        min_conversa,
        max_lista: maximo(LATERAL, FAIXA_LISTA),
        max_direita: maximo(DIREITA, FAIXA_DIREITA),
        max_arquivo: if direita == Direita::Ancorada { maximo(ARQUIVO, FAIXA_ARQUIVO).min(sobra_da_direita) } else { maximo(ARQUIVO, FAIXA_ARQUIVO) },
        cabem: ((util / u(MIN_NOVO_PAINEL)).floor() as usize).clamp(1, paineis::MAX_PAINEIS),
    }
}

/// Larguras que o usuário deu arrastando as divisórias, a 100%: com outro zoom elas crescem na
/// mesma proporção, e as conversas mantêm a divisão entre elas.
#[derive(Clone, Debug, PartialEq)]
struct Larguras {
    lista: f32,
    direita: f32,
    /// A da direita com um arquivo aberto.
    arquivo: f32,
    /// A divisão das conversas lado a lado (a fração de cada uma no espaço delas), uma por
    /// quantidade de conversas: fechar um painel e abrir de novo volta à divisão que aquela
    /// quantidade tinha (dono, 16/11/2026: "falta lembrar como deixei"). Sem a da quantidade de
    /// agora, partes iguais.
    divisoes: Vec<Vec<f32>>,
}

impl Default for Larguras {
    fn default() -> Self {
        Larguras { lista: LATERAL, direita: DIREITA, arquivo: ARQUIVO, divisoes: Vec::new() }
    }
}

/// Larguras de cada parte num quadro, em px.
#[derive(Clone, Debug, PartialEq)]
struct LargurasPx {
    lista: Option<f32>,
    conversas: Vec<f32>,
    direita: Option<f32>,
}

impl Larguras {
    /// A divisão guardada para `n` conversas lado a lado.
    fn divisao(&self, n: usize) -> Option<&[f32]> {
        self.divisoes.iter().find(|d| d.len() == n).map(Vec::as_slice)
    }

    /// Troca a divisão de `n` conversas (`None` volta às partes iguais).
    fn guardar_divisao(&mut self, n: usize, divisao: Option<Vec<f32>>) {
        self.divisoes.retain(|d| d.len() != n);
        if let Some(d) = divisao.filter(|d| d.len() == n && n > 1) {
            self.divisoes.push(d);
            self.divisoes.sort_by_key(Vec::len);
        }
    }

    /// Guarda o que o arrasto deixou: `tamanhos` em px, na ordem das partes na tela; `antes`, as
    /// larguras com que as partes foram montadas (a lista e a direita, se ancoradas). A lista e a
    /// direita só mudam se o arrasto as mexeu: arrastar a divisória entre duas conversas não troca
    /// a largura pedida da lista pela que o orçamento apertou nesta janela.
    fn guardar(&mut self, tamanhos: &[f32], antes: &LargurasPx, escala: f32, com_arquivo: bool) {
        let mexeu = |agora: f32, antes: f32| (agora - antes).abs() >= 1.;
        let mut resto = tamanhos;
        if let Some(lista) = antes.lista
            && let Some((l, depois)) = resto.split_first()
        {
            if mexeu(*l, lista) {
                self.lista = (l / escala).clamp(LISTA_MINIMA, FAIXA_LISTA.1);
            }
            resto = depois;
        }
        if let Some(direita) = antes.direita
            && let Some((d, antes)) = resto.split_last()
        {
            if mexeu(*d, direita) {
                if com_arquivo {
                    self.arquivo = (d / escala).clamp(FAIXA_ARQUIVO.0, FAIXA_ARQUIVO.1);
                } else {
                    self.direita = (d / escala).clamp(FAIXA_DIREITA.0, FAIXA_DIREITA.1);
                }
            }
            resto = antes;
        }
        let total: f32 = resto.iter().sum();
        if resto.len() > 1 && total > 0. {
            self.guardar_divisao(resto.len(), Some(resto.iter().map(|c| c / total).collect()));
        }
    }

    /// As larguras guardadas neste orçamento, com `n` conversas: a lista e a direita dentro da
    /// faixa que cabe, e as conversas dividindo o resto.
    fn em_px(&self, o: &Orcamento, n: usize) -> LargurasPx {
        self.em_px_com(o, n, false)
    }

    /// O mesmo, com a direita na largura e na faixa do arquivo quando `com_arquivo`.
    fn em_px_com(&self, o: &Orcamento, n: usize, com_arquivo: bool) -> LargurasPx {
        let n = n.max(1);
        let u = |medida: f32| medida * o.escala;
        let lista = o.lista.then(|| u(self.lista).min(o.max_lista).max(u(LISTA_MINIMA)).floor());
        let (largura, minima, maxima) =
            if com_arquivo { (self.arquivo, FAIXA_ARQUIVO.0, o.max_arquivo) } else { (self.direita, FAIXA_DIREITA.0, o.max_direita) };
        let direita = (o.direita == Direita::Ancorada).then(|| u(largura).max(u(minima)).min(maxima).floor());
        let livre = o.util - lista.unwrap_or(0.) - direita.unwrap_or(0.);
        let conversas = if let Some(divisao) = self.divisao(n) {
            divisao.iter().map(|f| (livre * f).floor().max(o.min_conversa)).collect()
        } else {
            vec![(livre / n as f32).floor().max(o.min_conversa); n]
        };
        LargurasPx { lista, conversas, direita }
    }
}

/// Largura da área das partes: a janela menos a sombra e a borda (que somem nos lados
/// ladrilhados) e a margem. O trilho não conta mais: ele é a primeira fileira da lista.
fn largura_util(window: &Window) -> f32 {
    let sombra = gpui_kit::component::window_paddings(window);
    let lado = |s: Pixels| if s > px(0.) { s.as_f32() + 1. } else { 0. };
    let largura = window.viewport_size().width.as_f32() - lado(sombra.left) - lado(sombra.right);
    let margem = tam(window, crate::tema::margem_da_janela().as_f32()).as_f32();
    // Só a da esquerda: a fileira das conversas encosta na direita da janela.
    (largura - margem).max(0.)
}

/// Se `ponto` cai na faixa de redimensionar do kit: 4 px para dentro da borda visível
/// (`RESIZE_HIT_SIZE` em vendor/gpui-component/src/window_border.rs), só nos lados soltos. O
/// `window_paddings` dá 0 no lado ladrilhado e com a decoração do servidor.
fn na_faixa_de_redimensionar(ponto: Point<Pixels>, window: &Window) -> bool {
    const FAIXA: f32 = 4.;
    let folga = gpui_kit::component::window_paddings(window);
    let tamanho = window.viewport_size();
    let perto = |borda: Pixels, distancia: Pixels| borda > px(0.) && distancia <= borda + px(FAIXA);
    perto(folga.top, ponto.y)
        || perto(folga.left, ponto.x)
        || perto(folga.right, tamanho.width - ponto.x)
        || perto(folga.bottom, tamanho.height - ponto.y)
}

/// A margem do cartão das conversas na peça dela: 8 em cima; 8 à direita na última; e, sem a
/// lista (que leva junto a barra de baixo), 8 embaixo e 8 à esquerda na primeira. As duas folgas
/// vão de 0 (lista ancorada) a 1 (sem ela).
fn margem_do_cartao(d: Div, primeira: bool, ultima: bool, esquerda: f32, embaixo: f32) -> Div {
    let folga = |f: f32| crate::tema::r(8. * f.clamp(0., 1.));
    d.pt(esp::E8).when(ultima, |d| d.pr(esp::E8)).pb(folga(embaixo)).when(primeira, |d| d.pl(folga(esquerda)))
}

/// A lista (com a barra de baixo) saindo de vista e voltando: o modo foco e o Ctrl+B (dono,
/// 27/11/2026: "faz a animação do modo foco direito").
///
/// O que dá para animar é pouco: mexer no cartão das conversas, na largura ou só no lugar, refaz
/// o desenho de cada conversa a cada quadro (uns 45 ms por conversa, medido com o
/// `VITRAL_QUADROS`), e a troca de largura refaz a quebra de todo o texto à vista (mais de 100 ms
/// com três conversas). As três primeiras tentativas esbarraram nisso: alargar a fileira aos
/// poucos saía em dois ou três saltos ("tá dando umas flicadas"), e deslizar só a lista deixava
/// as conversas pularem para o tamanho novo à vista ("o BO é o texto dos chats bugando").
///
/// Então as conversas nunca se mexem durante a animação, e a troca de tamanho delas acontece
/// escondida. No quadro da mudança a fileira já vai para o tamanho final, com um véu na cor do
/// cartão fechado por cima dela; daí em diante, num relógio só e na mesma curva, o véu abre e a
/// lista e a barra de baixo deslizam para fora (ou para dentro), tudo em vistas próprias (a
/// batida avisa só elas; as conversas saem do cache). Uma versão em etapas, com o véu num tempo
/// e o deslize em outro, lia como peças soltas (dono: "cada um tá com um tempo diferente"). O
/// relógio só começa no quadro seguinte ao da mudança, que é o pesado.
#[derive(Clone, Copy)]
struct Recolhe {
    /// O alvo do último desenho (1 com a lista ancorada, 0 sem ela); NaN antes do primeiro.
    visto: f32,
    fase: FaseDoRecolhe,
    /// Sobe a cada mudança de fase: as vistas do que anima se redesenham quando ela muda.
    geracao: u64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum FaseDoRecolhe {
    Parado,
    /// A fileira já no tamanho final, o véu abrindo, e a lista e a barra deslizando para fora
    /// (`saindo`) ou para dentro. `inicio`: quando o relógio começou; `None` no quadro da mudança.
    Desliza { saindo: bool, inicio: Option<std::time::Instant> },
}

/// O que a Janela faz depois de um passo do `Recolhe`.
#[derive(Clone, Copy, PartialEq, Debug)]
enum PassoDoRecolhe {
    Nada,
    /// Redesenhar no quadro seguinte: é nele que o relógio começa.
    ProximoQuadro,
    /// Redesenhar quando a animação acabar. No meio dela a Janela não é avisada.
    Daqui(std::time::Duration),
}

impl Default for Recolhe {
    fn default() -> Self {
        Recolhe { visto: f32::NAN, fase: FaseDoRecolhe::Parado, geracao: 0 }
    }
}

impl Recolhe {
    const DESLIZE: std::time::Duration = std::time::Duration::from_millis(320);

    /// Um desenho da Janela com o alvo `real`, no instante `agora`.
    fn passo(&mut self, real: f32, agora: std::time::Instant) -> PassoDoRecolhe {
        use FaseDoRecolhe::*;
        let antes = std::mem::replace(&mut self.visto, real);
        let (fase, passo) = if !antes.is_nan() && antes != real {
            (Desliza { saindo: real == 0., inicio: None }, PassoDoRecolhe::ProximoQuadro)
        } else {
            match self.fase {
                Desliza { saindo, inicio: None } => (Desliza { saindo, inicio: Some(agora) }, PassoDoRecolhe::Daqui(Self::DESLIZE)),
                Desliza { inicio: Some(i), .. } if agora.saturating_duration_since(i) >= Self::DESLIZE => (Parado, PassoDoRecolhe::Nada),
                outra => (outra, PassoDoRecolhe::Nada),
            }
        };
        if fase != self.fase {
            self.fase = fase;
            self.geracao += 1;
        }
        passo
    }

    /// Quanto da lista e da barra está à vista (de 0 a 1) no caminho de uma fase que desliza, e
    /// o pedido do próximo quadro. É a única conta de tempo da animação: o véu é o que falta.
    fn a_vista(saindo: bool, inicio: Option<std::time::Instant>, window: &mut Window, cx: &mut App) -> f32 {
        let andou = inicio.map_or(0., |i| movimento::progresso_desde(i, Self::DESLIZE, movimento::Curva::Entrar, window, cx));
        if saindo { 1. - andou } else { andou }
    }
}

/// O orçamento desta janela. A margem da esquerda só existe com a lista ancorada (dono,
/// 16/11/2026: "sem a lista tem que ficar sem a borda da esquerda também"): sem ela, as conversas
/// ganham esses px. A conta sai de novo sem a lista, para não ancorar a lista justo nos px que só
/// sobram porque ela não está lá; o `cabe_lista` fica o da primeira conta (com a margem).
fn orcamento_da_janela(window: &Window, n: usize, lista: bool, direita: bool) -> Orcamento {
    let (util, escala) = (largura_util(window), escala(window));
    let o = orcamento(util, escala, n, lista, direita);
    if o.lista {
        return o;
    }
    let margem = tam(window, crate::tema::margem_da_janela().as_f32()).as_f32();
    Orcamento { cabe_lista: o.cabe_lista, ..orcamento(util + margem, escala, n, false, direita) }
}

/// Os arquivos de uma pasta na aba Arquivos.
struct ArquivosLidos {
    lista: std::rc::Rc<Vec<String>>,
    /// As pastas desses arquivos ("central/src/"), para o "@" mencionar uma pasta.
    pastas: std::rc::Rc<Vec<String>>,
    /// Quando a lista foi lida; `None` pede uma releitura.
    lidos_em: Option<std::time::Instant>,
    /// A pasta da releitura em andamento, uma por vez.
    relendo: Option<PathBuf>,
    /// Com o "Mostrar ignorados" da aba Arquivos: o que o git ignora (as pastas com a barra no
    /// fim) e a lista da árvore com eles juntos, a mesma enquanto nada muda (a árvore não é
    /// refeita à toa).
    ignorados: Option<(std::rc::Rc<seletor_arquivos::Ignorados>, std::rc::Rc<Vec<String>>)>,
    /// As pastas ignoradas que a pessoa abriu na árvore: só elas são lidas por dentro.
    ignoradas_abertas: std::collections::BTreeSet<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AbaLateral {
    Conversas,
    /// Os bots, os canais e os fluxos no lugar das conversas (dono, 30/11/2026: "os bots têm
    /// que estar mais separados das conversas, por isso ter uma aba deles").
    Bots,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Filtro {
    Todos,
    Arquivados,
}

pub struct Janela {
    motor: Option<Entity<Motor>>,
    celular: Entity<crate::celular::Celular>,
    selecionado: Option<String>,
    filtro: Filtro,
    busca: Entity<InputState>,
    /// A busca da aba Arquivos da direita.
    busca_arquivos: Entity<InputState>,
    /// A busca do "Sumário", nos Detalhes.
    busca_sumario: Entity<InputState>,
    /// Conversas abertas lado a lado e qual delas está ativa.
    paineis: Vec<paineis::Painel>,
    ativo: usize,
    /// Painel ativo antes do último clique num cartão (o clique ativa o painel na captura).
    ativo_antes_do_clique: Option<u64>,
    /// O painel que ocupa a área das conversas, com os outros guardados (não fechados): o arranjo
    /// volta inteiro ao desfazer. Segue o painel ativo e some com menos de dois painéis.
    maximizado: Option<u64>,
    /// As abas fechadas, da mais antiga para a mais nova (Ctrl+Shift+T reabre a do fim).
    abas_fechadas: Vec<String>,
    proximo_painel: u64,
    /// Painel, lado e efeito sob o ponteiro enquanto uma conversa é arrastada.
    alvo_arrasto: Option<(u64, paineis::Lado, paineis::Efeito)>,
    /// Painel sob o ponteiro enquanto arquivos de fora são arrastados para a janela.
    arquivos_sobre: Option<u64>,
    /// O texto não enviado de cada conversa que não está aberta num painel. Os das abertas ficam
    /// na própria caixa; `rascunhos::gravar` junta os dois no interface.json.
    rascunhos: HashMap<String, String>,
    /// A gravação dos rascunhos esperando o fim da digitação (ver `rascunhos::agendar`).
    _gravar_rascunhos: Option<Task<()>>,
    /// Arquivos anexados à próxima mensagem de cada conversa.
    anexos: HashMap<String, Vec<PathBuf>>,
    aba: AbaLateral,
    /// A aba da lista do último desenho: trocada, o conteúdo novo entra com fade.
    aba_vista: Option<AbaLateral>,
    /// O que a direita encaixada mostrou no último desenho ("arquivo" ou "chat"; `None` fechada) e
    /// se já apareceu alguma vez: aberta pelo Ctrl+J ou trocada de aba, ela entra com fade (na
    /// abertura do app, pronta).
    direita_vista: Option<String>,
    direita_ja_vista: bool,
    /// Os avisos do canto do último desenho (o que aparece entra com fade).
    vistos_no_canto: movimento::JaVistos,
    rolagem_lista: ScrollHandle,
    /// Seções da lista recolhidas ("Mais antigas" começa assim).
    secoes_recolhidas: HashSet<String>,
    /// Quando as Ideias fecharam: as conversas voltam subindo (o `.colunas` do protótipo).
    voltou_do_quadro_em: Option<std::time::Instant>,
    /// Qual era o chat escolhido no último desenho da lista, onde a linha dele estava (do topo do
    /// conteúdo) e a altura dela, para o marcador que desliza atrás das linhas; e o topo do
    /// conteúdo, que a linha usa na conta. `None` quando a linha não foi desenhada.
    marcador_da_lista: std::rc::Rc<std::cell::Cell<Option<(String, f32, f32)>>>,
    topo_da_lista: std::rc::Rc<std::cell::Cell<f32>>,
    /// Arquivo aberto no painel da direita (a pasta e o caminho relativo a ela).
    arquivo_aberto: Option<(PathBuf, String)>,
    /// A linha que um link da conversa pediu: o painel rola até ela ao abrir e a deixa marcada.
    arquivo_linha: std::cell::Cell<Option<u32>>,
    arquivo_marcada: std::cell::Cell<Option<u32>>,
    /// A edição que o clique numa linha da trilha pediu, à espera do `abrir_arquivo`, e a que o
    /// arquivo aberto mostra (dono, 16/11/2026: "ver a edição"); `None`, o arquivo como está.
    edicao_pedida: Option<std::rc::Rc<edicao::Edicao>>,
    arquivo_edicao: Option<std::rc::Rc<edicao::Edicao>>,
    /// A edição do arquivo aberto quando você passa para "Arquivo" (ou entra no editor): o
    /// "Mudanças" volta a ela.
    edicao_fora: Option<std::rc::Rc<edicao::Edicao>>,
    /// A mudança à vista na edição (as setas passam de uma à outra) e se o painel rola até ela no
    /// próximo quadro.
    edicao_atual: usize,
    edicao_rolar: std::cell::Cell<bool>,
    /// Onde o arquivo da edição aberta está na lista de Mudanças do chat (a posição e quantos a
    /// lista tem), guardado pela edição e pelo tamanho da conversa: as setas passam ao arquivo
    /// seguinte, e a faixa diz "arquivo 2 de 8".
    lugar_no_turno: std::cell::Cell<Option<(usize, usize, Option<(usize, usize)>)>>,
    /// O diff de "Na pasta" sem as mudanças só de espaço em branco (o `-w` do git). Desligado ao
    /// abrir o Vitral (a não ser com "Lembrar o que a aba Arquivos mostra"); liga e desliga no
    /// "…" do arquivo aberto com o diff.
    diff_sem_espaco: bool,
    /// As linhas escolhidas no arquivo aberto (clique no número, Shift+clique estende), para
    /// mencionar o trecho, e a ponta de onde a escolha começou.
    arquivo_selecao: Option<(u32, u32)>,
    arquivo_ancora: Option<u32>,
    cache_arquivos: std::cell::RefCell<HashMap<PathBuf, ArquivosLidos>>,
    /// "Mostrar ignorados" na aba Arquivos: o que o git deixa de fora (arquivo/, dados/, tarefas/)
    /// entra na árvore. Desligado ao abrir o Vitral.
    mostrar_ignorados: bool,
    arquivo_lido: std::cell::RefCell<Option<painel_arquivo::ArquivoLido>>,
    /// A página do .md aberta (`pagina.rs`): os blocos e o que está em edição.
    pagina: std::cell::RefCell<Option<pagina::PaginaAberta>>,
    /// O trecho selecionado por arrasto no código do arquivo aberto.
    selecao_no_codigo: Option<painel_arquivo::SelecaoNoCodigo>,
    /// Os arquivos abertos nas abas da direita, na ordem delas.
    abas_de_arquivo: Vec<abas_direita::AbaDeArquivo>,
    /// As dobras de linhas iguais abertas no arquivo aberto (pela primeira linha delas).
    dobras_abertas: std::cell::RefCell<std::collections::HashSet<usize>>,
    /// O editor aberto sobre o arquivo (um clique no texto): grava sozinho e pergunta quando o
    /// agente muda o mesmo arquivo. `None`, o arquivo está só para ler.
    editor_arquivo: Option<editor_arquivo::Editor>,
    /// O .md ou o .svg aberto mostra a fonte, e não a prévia (o seletor do cabeçalho).
    arquivo_fonte: bool,
    /// A esquerda da lista do código na janela, para o clique no texto saber a coluna.
    codigo_esquerda: std::rc::Rc<std::cell::Cell<Pixels>>,
    /// O foco do painel do arquivo (um clique nele): com ele, o Ctrl+F busca no arquivo.
    foco_arquivo: FocusHandle,
    /// A busca dentro do arquivo aberto: a barra, o termo e os achados.
    busca_arquivo: painel_arquivo::BuscaNoArquivo,
    /// Os comentários por linha do diff (`comentarios_diff`).
    comentarios_diff: comentarios_diff::Estado,
    /// O que está marcado em cada pergunta com opções esperando resposta (AskUserQuestion), pelo
    /// id do pedido.
    perguntas: HashMap<String, pergunta::EstadoDaPergunta>,
    expandidos: HashSet<String>,
    /// O que um clique acabou de abrir na conversa (um grupo da trilha, o "Pensou", a saída de uma
    /// chamada): o conteúdo entra com fade e 6 px de cima, uma vez (`movimento::AbertosAgora`).
    abertos_agora: movimento::AbertosAgora,
    /// Campo de "negar e explicar" aberto num pedido de permissão.
    rolagem_este_chat: ScrollHandle,
    /// O chat para o qual o painel do chat já voltou ao topo: só volta de novo quando o chat
    /// selecionado muda (rolar a cada quadro prenderia a rolagem).
    este_chat_rolado: Option<String>,
    /// O que o git vê mudado na pasta do chat dos Detalhes (a seção "Na pasta").
    git_da_pasta: git_da_pasta::GitDaPasta,
    /// O estado da memória do projeto do chat dos Detalhes (o grupo "Memória do projeto").
    memoria_na_tela: orquestra::MemoriaNaTela,
    /// "Sumário", nos Detalhes: a mensagem marcada, a que o clique realçou e a rolagem.
    sumario: sumario::Sumario,
    painel: bool,
    /// Lista da esquerda (conversas/arquivos) aberta ou recolhida.
    lista: bool,
    /// Modo foco (Linear, 25/11/2026; Ctrl+Alt): só as conversas, sem a lista, a barra de baixo e o
    /// painel da direita. Guarda como a lista e o painel estavam, para voltar igual.
    antes_do_foco: Option<(bool, bool)>,
    /// O trilho de uso (os anéis do canto, à vista no modo foco) pode ser arrastado: quanto ele
    /// andou do lugar de sempre, em px, guardado no interface.json, e o arrasto em curso (onde o
    /// ponteiro desceu e o deslocamento de então).
    deslocamento_trilho: Point<Pixels>,
    arrasto_trilho: Option<uso_plano::ArrastoTrilho>,
    /// O detalhe de uso aberto no trilho (o popover é controlado daqui: ele abre no soltar sem
    /// arrasto, e não no apertar) e o que fechou por último, com a hora, para o clique que o fecha
    /// pelo lado de fora não o abrir de novo no soltar.
    uso_aberto: Option<componentes::Marca>,
    uso_fechado: Option<(componentes::Marca, std::time::Instant)>,
    /// Divisão da largura no último quadro (lista e direita podem estar em gaveta).
    orcamento: Orcamento,
    /// Larguras dadas no arrasto das divisórias, a 100%.
    larguras: Larguras,
    /// Estado das divisórias, recomeçado quando muda a composição, o zoom ou a largura: as partes
    /// voltam às `larguras` na escala nova.
    estado_partes: Entity<ResizableState>,
    chave_partes: Option<(usize, bool, bool, u32, u32, Option<u64>, bool)>,
    /// A largura da lista da última vez em que ela esteve ancorada, em px: é dela que a lista
    /// encolhe quando sai (o orçamento já não a conta).
    lista_vista_px: f32,
    /// A lista e a barra de baixo saindo ou voltando (ver `Recolhe`).
    recolhe: Recolhe,
    /// A mensagem por voz em curso: o microfone aberto e o painel que o pediu (`voz.rs`).
    voz: Option<voz::VozAtiva>,
    gaveta: Option<Gaveta>,
    /// Sobe a cada abertura da gaveta: a entrada dela toca uma vez por abertura.
    geracao_gaveta: u64,
    foco_gaveta: FocusHandle,
    foco: FocusHandle,
    /// O último chat aberto, como foi gravado no interface.json (só grava quando muda).
    ultimo_chat: Option<String>,
    /// A pasta do último chat criado (o próximo, sem chat aberto, nasce nela), também no
    /// interface.json.
    ultimo_destino: Option<PathBuf>,
    /// O histórico de cada conversa trazida do Claude Code, lido do arquivo dela quando ela abre.
    historicos: mensagens::historico::Historicos,
    _assinaturas: Vec<Subscription>,
    _assinatura_motor: Option<Subscription>,
    /// O texto de uma resposta crescendo: só os painéis do chat redesenham (`texto_chegando`).
    _assinatura_texto: Option<Subscription>,
    _assinatura_dialogo: Option<Subscription>,
    _relogio: Task<()>,
    /// Como a janela está (painéis, abas, larguras, tamanho), do jeito que vai para o
    /// interface.json: o `render` compara com o de agora e marca a gravação quando muda.
    arranjo: Option<arranjo::Arranjo>,
    /// A abertura já pôs a janela como estava: daqui em diante o arranjo é acompanhado.
    arranjo_ligado: bool,
    /// Desde quando o Ctrl está apertado (para os números só aparecerem segurando, depois de uns
    /// 150 ms); `None` com ele solto.
    ctrl_desde: Option<std::time::Instant>,
    /// O Ctrl+Alt do modo foco: armado quando os dois estão apertados, sozinhos, e desarmado por
    /// qualquer tecla ou clique no meio (aí é outro atalho, como o Ctrl+Alt+A). Soltar com ele
    /// armado alterna o modo foco. E os modificadores do evento anterior.
    foco_armado: bool,
    modificadores: gpui_kit::Modifiers,
    _gravar_arranjo: Option<Task<()>>,
    /// A imagem anexada que está aberta na "ilha" em cima da caixa (o chat e o arquivo), e a que
    /// o clique fora acabou de fechar (para o clique na própria pílula fechar, e não reabrir).
    ilha: Option<(String, PathBuf)>,
    ilha_fechada: Option<(PathBuf, std::time::Instant)>,
    /// A tela de boas-vindas da primeira abertura, enquanto está aberta.
    boas_vindas: Option<boas_vindas::BoasVindas>,
    /// A tela de boas-vindas acabou de fechar: ela some num fade por cima do app.
    saida_boas_vindas: bool,
    /// O trecho de texto selecionado na janela agora (uma parte de uma resposta, por exemplo):
    /// com ele, o painel ativo mostra o "Responder a este trecho", que o cita na caixa.
    trecho: Option<String>,
    /// Onde o botão esquerdo soltou por último numa conversa: a barra do trecho (Responder e
    /// Copiar) aparece embaixo dele. `None` na seleção pelo teclado; enquanto o botão está
    /// apertado (`segurando_trecho`), a barra não aparece.
    ponto_do_trecho: Option<Point<Pixels>>,
    /// O Copiar da barra do trecho acabou de copiar: ela mostra "Copiado" e fecha depois de
    /// 900 ms, como no protótipo (antes fechava na hora, sem dizer nada).
    trecho_copiado: bool,
    segurando_trecho: bool,
    /// Há texto selecionado na janela (ou uma seleção em curso), conferido a cada desenho: com
    /// ele, as conversas montam todos os blocos, para a seleção alcançar o que saiu da vista.
    selecionando: bool,
    /// O trecho citado na próxima mensagem de cada chat: aparece num cartão em cima do campo e
    /// vai na frente do que for escrito, como citação.
    citacoes: HashMap<String, String>,
    /// O alerta de fechar com chats trabalhando está aberto.
    confirmando_saida: bool,
    /// Conversas com o Ultrathink ligado para a próxima mensagem.
    ultrathink: HashSet<String>,
    /// Conversas com o Ultracode ligado para a próxima mensagem (desligado ao abrir, sempre).
    ultracode: HashSet<String>,
    /// O próximo envio escolheu "Mandar depois": com o turno rodando, a mensagem espera na fila
    /// em vez de entrar nele. Vale para um envio só.
    mandar_depois: bool,
    /// O próximo envio tem hora marcada ("Mandar às…", "quando a janela renovar"): a mensagem vai
    /// para a fila com ela (`agendar.rs`). Vale para um envio só.
    mandar_agendada: Option<u64>,
    /// Menu do Vitral aberto (F10 ou o logo).
    menu_aberto: bool,
    /// O número do sino no último quadro (`None` antes do primeiro) e a geração do pulso dele,
    /// que sobe quando o número aumenta.
    sino_numero: std::cell::Cell<Option<usize>>,
    sino_geracao: std::cell::Cell<u64>,
    /// Caixa "O que precisa de você" aberta a partir do logo do modo recolhido.
    caixa_aberta: bool,
    /// Pedido de permissão com o corpo aberto, quando há vários (id do pedido).
    pedido_aberto: Option<String>,
    /// "Nova conversa ao lado": a próxima conversa criada abre num painel novo.
    nova_ao_lado: bool,
    /// As mensagens com o ponteiro em cima (o grupo de cada uma): elas desenham a barra de ações,
    /// por cima da mensagem de baixo.
    falas_sob_ponteiro: Vec<SharedString>,
    /// Painel cuja aba está sendo arrastada.
    arrastando_aba: Option<u64>,
    /// Árvore de arquivos de cada pasta (aba Arquivos).
    arvores: HashMap<String, Entity<gpui_kit::component::tree::TreeState>>,
    /// Foco e realce da lista pelo teclado (id do chat realçado).
    foco_lista: FocusHandle,
    realce_lista: Option<String>,
    /// O painel da direita está abaixo de 22 rem: desenho estreito da Equipe.
    direita_estreita: bool,
    /// O texto que a busca da lista mostra vazia, que encurta na lista apertada.
    dica_busca: SharedString,
    /// Popover da caixa aberto (um por vez em toda a janela): painel e qual.
    pop_caixa: Option<(u64, composer::PopCaixa)>,
    /// O histórico do cabeçalho de um painel aberto: o id do painel e se é o "+N" da faixa das
    /// abas (só as abas que saíram dela).
    historico_aberto: Option<(u64, bool)>,
    /// A aba (Claude ou Codex) à vista no seletor de modelo do painel; sem ela, a do agente do chat.
    aba_do_modelo: Option<(u64, crate::modelo::Agente)>,
    /// O que está aberto no seletor de modelo do painel ("Outras versões", a conta); sem ele, o de
    /// partida.
    abertos_do_modelo: Option<(u64, composer::AbertosDoModelo)>,
    /// A versão nova pronta esperando o reinício (o ponto no logo e o item do menu) e o último aviso
    /// de atualização mostrado ("pronta 0.3.0"): um por versão.
    atualizacao_pronta: Option<String>,
    atualizacao_avisada: Option<String>,
    /// A aba da direita escolhida por último ("Detalhes" ou o arquivo).
    aba_direita: abas_direita::AbaDireita,
    /// A direita está abaixo de 520 px: com mais de uma aba, elas ficam só com o símbolo.
    direita_compacta: bool,
    /// A largura da direita em rem (de meio em meio), para o cabeçalho do arquivo decidir o que cabe.
    direita_largura: f32,
    /// Os avisos do canto que você dispensou no × (a chave do pedido ou da falha).
    avisos_dispensados: HashSet<String>,
    /// O texto de cada chat preparado para a busca da lista e do histórico (sem acento), refeito só
    /// quando os itens mudam (item 4.3).
    busca_preparada: std::cell::RefCell<HashMap<String, std::rc::Rc<lateral::Preparado>>>,
    /// A lista como vista em cache (ver `vista_mensagens`).
    vista_da_lista: Entity<vista_mensagens::VistaDaLista>,
    /// A casca da janela como vista própria (ver `vista_mensagens::VistaDaCasca`).
    casca: Entity<vista_mensagens::VistaDaCasca>,
    /// A barra de baixo e o painel da direita como vistas em cache (ver `vista_mensagens`).
    vista_da_barra: Entity<vista_mensagens::VistaDaBarra>,
    vista_da_direita: Entity<vista_mensagens::VistaDaDireita>,
    /// O painel da direita acabou de abrir ou trocar (o fade dele, dentro da vista em cache).
    direita_nova: bool,
    /// As Ideias abertas no lugar das conversas (`quadro_ideias`).
    quadro: Option<Entity<quadro_ideias::QuadroDeIdeias>>,
    /// O time (os bots, os canais e os fluxos) aberto no lugar das conversas (`bots`).
    time: Option<Entity<bots::TelaDoTime>>,
    /// O navegador embutido na janela inteira, por cima de tudo (`navegador`).
    navegador: Option<Entity<navegador::TelaDoNavegador>>,
    /// A aba Navegador do painel da direita, com as páginas abertas em miniatura.
    navegador_no_painel: bool,
    /// As faixas "abriu tal página no navegador" que você fechou (o chat e o endereço).
    faixas_do_navegador_fechadas: std::collections::HashSet<String>,
    /// O que a faixa da página de cada painel (pelo id) mostrou por último, e quando.
    faixas_ao_vivo: std::collections::HashMap<u64, (navegador_na_conversa::Mostrado, std::time::Instant)>,
    /// A soma das versões das miniaturas à vista no painel da direita: quando muda, o painel se
    /// refaz (o vídeo da página chega por conta própria, sem o motor avisar).
    marca_das_miniaturas: u64,
    /// O mesmo para a faixa dos bots navegando, na tela do time.
    marca_do_time: u64,
    /// As interfaces A2UI dos chats (o chat e a superfície), com o que o usuário mexeu nelas.
    interfaces: std::collections::HashMap<(String, String), Entity<interface::VistaDaInterface>>,
    /// Os chats com uma página aberta no navegador, da última conferência: quando muda (a página
    /// abriu, ou a aba fechou sozinha por ociosidade), os cartões se refazem, para a bússola da
    /// caixa e a faixa da página aparecerem ou saírem sem esperar outro motivo.
    paginas_abertas: Vec<String>,
    /// A janela flutuante do navegador (uma por vez), com a aba que ela mostra.
    flutuante: Option<(AnyWindowHandle, Entity<navegador_flutuante::NavegadorFlutuante>)>,
    /// Os anexos e as citações de todas as conversas, contados no último quadro: quando mudam (um
    /// print colado, uma pílula tirada), o rascunho vai para o disco (item 1.4).
    assinatura_dos_anexos: (usize, usize, usize, usize),
    /// O Esc que só armou (parar agora derrubaria os agentes em segundo plano ou o Ultracode): o
    /// chat e quando; um segundo Esc em 3 s para (item 6.2).
    esc_armado: Option<(String, std::time::Instant)>,
    /// A mensagem da fila que está sendo editada na própria linha (item 1.3).
    editando_fila: Option<fila::EdicaoNaFila>,
    /// O último filtro do menu "@" (a pasta, o digitado, a lista lida e o arquivo aberto) e o que
    /// achou: o menu é pedido várias vezes por quadro, e a lista tem milhares de arquivos.
    #[allow(clippy::type_complexity)]
    mencoes: std::cell::RefCell<Option<((PathBuf, String, usize, Option<String>), Vec<String>)>>,
}

/// Redesenhos da janela desde a última conta (o `VITRAL_QUADROS`).
static QUADROS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Conta um redesenho para o `VITRAL_QUADROS` (a Janela e a vitrine chamam no `render`).
pub fn contar_quadro() {
    QUADROS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// O tempo de montar a árvore da janela (só o `render`, sem o layout e a pintura do GPUI): a soma e
/// o pior do segundo, em microssegundos, para o `VITRAL_QUADROS`.
static MONTAGEM_TOTAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static MONTAGEM_PIOR: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn medir_montagem(tempo: Duration) {
    let micros = tempo.as_micros() as u64;
    MONTAGEM_TOTAL.fetch_add(micros, std::sync::atomic::Ordering::Relaxed);
    MONTAGEM_PIOR.fetch_max(micros, std::sync::atomic::Ordering::Relaxed);
}

/// O `VITRAL_QUADROS` está ligado (o contador começou).
static MEDINDO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn medindo_quadros() -> bool {
    MEDINDO.load(std::sync::atomic::Ordering::Relaxed)
}

/// Do começo do `render` da Janela até o fim do layout (a montagem, o layout e o prepaint da
/// árvore inteira, com as vistas que se refizeram) e até o fim da pintura: as somas do segundo, em
/// microssegundos. O que sobra do tempo da thread da janela é o GPUI fechando a cena e mandando
/// para a placa.
static LAYOUT_TOTAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static PINTURA_TOTAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn medir_etapa(soma: &std::sync::atomic::AtomicU64, tempo: Duration) {
    soma.fetch_add(tempo.as_micros() as u64, std::sync::atomic::Ordering::Relaxed);
}

/// As conversas desenhadas no segundo, para o `VITRAL_QUADROS`: quantas vezes as mensagens de um
/// painel foram refeitas, quantos blocos elas tinham, quantos foram montados de verdade (os outros
/// entraram como espaço; ver `mensagens::a_vista`) e o tempo do `render` ao fim do `prepaint` (a
/// montagem e o layout delas; a pintura fica de fora), em microssegundos.
static CONVERSAS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static BLOCOS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static BLOCOS_MONTADOS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static CONVERSAS_TEMPO: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Conta uma conversa desenhada para o `VITRAL_QUADROS` (`mensagens` chama no prepaint da lista).
pub(super) fn medir_conversa(blocos: usize, montados: usize, tempo: Duration) {
    use std::sync::atomic::Ordering::Relaxed;
    CONVERSAS.fetch_add(1, Relaxed);
    BLOCOS.fetch_add(blocos as u32, Relaxed);
    BLOCOS_MONTADOS.fetch_add(montados as u32, Relaxed);
    CONVERSAS_TEMPO.fetch_add(tempo.as_micros() as u64, Relaxed);
}

/// O pedaço da linha do `VITRAL_QUADROS` sobre as conversas: "conversas: 12 · blocos: 9 de 31 ·
/// 4.2 ms cada" (as médias por conversa desenhada). Vazio quando nenhuma foi desenhada.
fn linha_das_conversas(conversas: u32, blocos: u32, montados: u32, micros: u64) -> String {
    if conversas == 0 {
        return String::new();
    }
    let n = f64::from(conversas);
    format!(
        " · conversas: {conversas} · blocos: {:.0} de {:.0} · {:.1} ms cada",
        f64::from(montados) / n,
        f64::from(blocos) / n,
        micros as f64 / n / 1000.
    )
}

/// Com `VITRAL_QUADROS=1`, escreve "quadros/s: N" no stderr a cada segundo em que a janela
/// redesenhou: a conferência do orçamento de movimento. Quando o metal refez o campo nesse
/// segundo, a linha leva o tempo médio de um campo (conta, BMP e decodificação):
/// "quadros/s: 8 · campo: 2,1 ms". O timer só lê os contadores, não redesenha nada.
pub fn iniciar_contador_de_quadros(cx: &mut App) {
    static INICIADO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if std::env::var("VITRAL_QUADROS").as_deref() != Ok("1") {
        return;
    }
    if INICIADO.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    MEDINDO.store(true, std::sync::atomic::Ordering::Relaxed);
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let n = QUADROS.swap(0, std::sync::atomic::Ordering::Relaxed);
            let campo = metal::custo_do_campo();
            let total = MONTAGEM_TOTAL.swap(0, std::sync::atomic::Ordering::Relaxed);
            let pior = MONTAGEM_PIOR.swap(0, std::sync::atomic::Ordering::Relaxed);
            let conversas = linha_das_conversas(
                CONVERSAS.swap(0, std::sync::atomic::Ordering::Relaxed),
                BLOCOS.swap(0, std::sync::atomic::Ordering::Relaxed),
                BLOCOS_MONTADOS.swap(0, std::sync::atomic::Ordering::Relaxed),
                CONVERSAS_TEMPO.swap(0, std::sync::atomic::Ordering::Relaxed),
            );
            let layout = LAYOUT_TOTAL.swap(0, std::sync::atomic::Ordering::Relaxed);
            let pintura = PINTURA_TOTAL.swap(0, std::sync::atomic::Ordering::Relaxed);
            if n > 0 {
                let por_quadro = |micros: u64| micros as f64 / f64::from(n) / 1000.;
                eprintln!(
                    "{} · montagem: média {:.1} ms, pior {:.1} ms · até o layout: {:.1} ms · até a pintura: {:.1} ms{conversas}",
                    linha_dos_quadros(n, campo),
                    por_quadro(total),
                    pior as f64 / 1000.,
                    por_quadro(layout),
                    por_quadro(pintura),
                );
            }
        }
    })
    .detach();
}

/// A linha do `VITRAL_QUADROS`: os redesenhos do segundo e, se o metal refez o campo, o tempo
/// médio de um campo, com vírgula.
fn linha_dos_quadros(quadros: u32, campo: Option<(u32, Duration)>) -> String {
    match campo {
        Some((_, tempo)) => {
            let decimos = (tempo.as_secs_f64() * 10_000.).round() as u64;
            format!("quadros/s: {quadros} · campo: {},{} ms", decimos / 10, decimos % 10)
        }
        None => format!("quadros/s: {quadros}"),
    }
}

impl Janela {
    pub fn new(motor: Entity<Motor>, celular: Entity<crate::celular::Celular>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        iniciar_contador_de_quadros(cx);
        // As miniaturas do navegador ao vivo: confere 10 vezes por segundo se o vídeo de alguma
        // página à vista no painel mudou (02/12/2026). Sem navegador, sai na hora.
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(std::time::Duration::from_millis(100)).await;
                if this.update(cx, |janela, cx| janela.acompanhar_miniaturas(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        let busca = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Buscar")));
        let mut assinaturas = vec![cx.subscribe_in(&busca, window, |this, _, evento, _, cx| {
            if matches!(evento, InputEvent::Change) {
                // Termo novo: a marca volta ao primeiro resultado (rodada de uso, item 4.1).
                this.realce_lista = None;
                cx.notify();
            }
        })];
        // A busca da aba Arquivos da direita: filtra a árvore enquanto se digita.
        let busca_arquivos = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Buscar arquivo")));
        assinaturas.push(cx.subscribe_in(&busca_arquivos, window, |_, _, evento, _, cx| {
            if matches!(evento, InputEvent::Change) {
                cx.notify();
            }
        }));
        // A busca do "Sumário": filtra as mensagens enquanto se digita.
        let busca_sumario = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Buscar nas mensagens")));
        assinaturas.push(cx.subscribe_in(&busca_sumario, window, |_, _, evento, _, cx| {
            if matches!(evento, InputEvent::Change) {
                cx.notify();
            }
        }));
        // A busca dentro do arquivo aberto à direita: o Enter anda pelos achados.
        let busca_no_arquivo = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Buscar no arquivo")));
        assinaturas.push(cx.subscribe_in(&busca_no_arquivo, window, |this, _, evento, _, cx| match evento {
            InputEvent::PressEnter { shift, .. } => this.andar_na_busca_do_arquivo(if *shift { -1 } else { 1 }, cx),
            InputEvent::Change => cx.notify(),
            _ => {}
        }));
        // O campo do comentário na linha do diff: o Enter guarda.
        let (campo_dos_comentarios, assinatura_dos_comentarios) = comentarios_diff::campo_novo(window, cx);
        assinaturas.push(assinatura_dos_comentarios);
        assinaturas.push(cx.observe_window_activation(window, |this, window, cx| {
            let ativa = window.is_window_active();
            // Ao voltar à janela, a versão pronta é relida: outra abertura pode ter instalado uma.
            if ativa {
                this.atualizacao_mudou(window, cx);
            }
            // Sair grava a hora.
            if let Some(motor) = &this.motor {
                motor.update(cx, |m, _| {
                    m.janela_ativa = ativa;
                    if !ativa {
                        m.usuario_saiu();
                    }
                });
            }
            // Sem foco, os spinners e o brilho param na fase em que estavam; na volta, voltam a bater.
            if ativa {
                cx.notify();
            }
        }));
        // O metal desta janela sai do mapa quando ela fecha.
        let id_da_janela = window.window_handle().window_id();
        assinaturas.push(cx.on_release(move |_, cx| metal::esquecer_janela(id_da_janela, cx)));
        // O GNOME manda o button-layout depois que a janela abre (e quando muda no Ajustes).
        assinaturas.push(cx.observe_button_layout_changed(window, |_, _, cx| cx.notify()));
        // A Janela avisada avisa as vistas das mensagens (em cache): o estado delas mora aqui.
        assinaturas.push(cx.observe_self(|this, cx| this.avisar_vistas(cx)));
        // A rede do foco: o elemento focado saiu da árvore (o Retomar e o Tentar de novo somem
        // quando o turno começa) e nada mais tem foco. Sem isto as teclas iam para a raiz, onde os
        // atalhos da janela não valem, até um clique. O foco volta para a caixa do painel ativo.
        assinaturas.push(cx.on_focus_lost(window, |this, window, cx| {
            // Com um diálogo aberto, o foco fica nele: na caixa de trás, o Esc não o fecharia e o que
            // se digita iria para a conversa.
            if window.focus_active_dialog(cx) {
                return;
            }
            if this.composer_ativo().is_some() {
                this.focar_composer(window, cx);
            } else {
                window.focus(&this.foco, cx);
            }
        }));
        assinaturas.push(cx.on_app_quit(|this, cx| {
            // O que você escreveu e não enviou vai para o disco antes de tudo: é o que você
            // espera encontrar na caixa quando o Vitral abrir de novo.
            this.gravar_ao_sair(cx);
            // O que falta gravar no editor do arquivo também.
            this.gravar_editor_ao_sair(cx);
            // E como a janela estava, para ela voltar igual.
            this.gravar_arranjo_ao_sair();
            if let Some(motor) = &this.motor {
                motor.update(cx, |m, _| {
                    m.usuario_saiu();
                    m.encerrar_tudo();
                });
            }
            async {}
        }));
        // A atualização só redesenha a janela quando a versão pronta muda.
        assinaturas.push(cx.observe_global_in::<crate::atualizacao::Atualizacoes>(window, |this, window, cx| {
            this.atualizacao_mudou(window, cx)
        }));
        // Os avisos precisam da raiz da janela, que só existe depois do primeiro quadro.
        cx.on_next_frame(window, |this, window, cx| this.atualizacao_ao_abrir(window, cx));
        Self::vigiar_fechamento(window, cx);

        // Redesenha a cada segundo enquanto houver algo rodando ou uma nova tentativa marcada
        // (o tempo decorrido e a contagem da faixa do turno). Com o compasso dos spinners batendo,
        // a batida já redesenha a duração.
        let _relogio = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let Ok(()) = this.update(cx, |this, cx| {
                    let rodando = this.motor.as_ref().is_some_and(|m| m.read(cx).trabalhando() > 0);
                    // A conversa de um subagente aberta numa aba acompanha o arquivo dele.
                    if rodando && let Some(motor) = this.motor.clone() {
                        motor.update(cx, |m, cx| {
                            m.conferir_subconversas(cx);
                            // E a última ação de cada agente em segundo plano, o fim do arquivo dele.
                            m.conferir_segundo_plano(cx);
                        });
                    }
                    if rodando && compasso_recente(cx).is_none() {
                        cx.notify();
                    } else if rodando {
                        this.andar_os_relogios(cx);
                        // E a lista, pelo tempo de quem roda ("12 s"): só no cache, ela ficava no
                        // "0 s" enquanto a conversa dizia 8 (segunda revisão, 11/12/2026).
                        this.vista_da_lista.update(cx, |_, cx| cx.notify());
                    }
                }) else {
                    break;
                };
            }
        });

        let eu = cx.entity().downgrade();
        let casca = cx.new(|_| vista_mensagens::VistaDaCasca::new(eu.clone()));
        let vista_da_lista = cx.new(|_| vista_mensagens::VistaDaLista::new(eu.clone()));
        let vista_da_barra = cx.new(|_| vista_mensagens::VistaDaBarra::new(eu.clone()));
        let vista_da_direita = cx.new(|_| vista_mensagens::VistaDaDireita::new(eu));
        let mut janela = Self {
            vista_da_lista,
            casca,
            vista_da_barra,
            vista_da_direita,
            direita_nova: false,
            quadro: None,
            time: None,
            navegador: None,
            navegador_no_painel: false,
            faixas_do_navegador_fechadas: std::collections::HashSet::new(),
            faixas_ao_vivo: std::collections::HashMap::new(),
            marca_das_miniaturas: 0,
            marca_do_time: 0,
            interfaces: std::collections::HashMap::new(),
            paginas_abertas: Vec::new(),
            flutuante: None,
            motor: None,
            celular,
            selecionado: None,
            filtro: Filtro::Todos,
            busca,
            busca_arquivos,
            busca_sumario,
            paineis: Vec::new(),
            ativo: 0,
            ativo_antes_do_clique: None,
            maximizado: None,
            abas_fechadas: Vec::new(),
            proximo_painel: 0,
            alvo_arrasto: None,
            arquivos_sobre: None,
            rascunhos: HashMap::new(),
            _gravar_rascunhos: None,
            anexos: HashMap::new(),
            aba: AbaLateral::Conversas,
            aba_vista: None,
            direita_vista: None,
            direita_ja_vista: false,
            vistos_no_canto: Default::default(),
            rolagem_lista: ScrollHandle::new(),
            secoes_recolhidas: RECOLHIDAS_DE_INICIO.map(str::to_string).into(),
            voltou_do_quadro_em: None,
            marcador_da_lista: std::rc::Rc::new(std::cell::Cell::new(None)),
            topo_da_lista: std::rc::Rc::new(std::cell::Cell::new(0.)),
            arquivo_aberto: None,
            arquivo_linha: Default::default(),
            arquivo_marcada: Default::default(),
            edicao_pedida: None,
            arquivo_edicao: None,
            edicao_fora: None,
            edicao_atual: 0,
            edicao_rolar: Default::default(),
            lugar_no_turno: Default::default(),
            diff_sem_espaco: false,
            arquivo_selecao: None,
            arquivo_ancora: None,
            cache_arquivos: Default::default(),
            mostrar_ignorados: false,
            arquivo_lido: Default::default(),
            pagina: Default::default(),
            dobras_abertas: Default::default(),
            abas_de_arquivo: Vec::new(),
            selecao_no_codigo: None,
            editor_arquivo: None,
            arquivo_fonte: false,
            codigo_esquerda: Default::default(),
            foco_arquivo: cx.focus_handle(),
            busca_arquivo: painel_arquivo::BuscaNoArquivo::nova(busca_no_arquivo),
            comentarios_diff: comentarios_diff::Estado::novo(campo_dos_comentarios),
            perguntas: HashMap::new(),
            expandidos: HashSet::new(),
            abertos_agora: Default::default(),
            rolagem_este_chat: ScrollHandle::new(),
            este_chat_rolado: None,
            git_da_pasta: Default::default(),
            memoria_na_tela: Default::default(),
            sumario: Default::default(),
            // Fechado até você pedir (Ctrl+J, ou um arquivo citado na conversa): a conversa fica com a
            // largura toda. O que você escolheu fica lembrado no interface.json.
            painel: false,
            lista: true,
            antes_do_foco: None,
            deslocamento_trilho: Point::default(),
            arrasto_trilho: None,
            uso_aberto: None,
            uso_fechado: None,
            orcamento: orcamento_da_janela(window, 1, true, false),
            larguras: Larguras::default(),
            estado_partes: cx.new(|_| ResizableState::default()),
            chave_partes: None,
            lista_vista_px: 0.,
            recolhe: Recolhe::default(),
            voz: None,
            gaveta: None,
            geracao_gaveta: 0,
            foco_gaveta: cx.focus_handle(),
            foco: cx.focus_handle(),
            ultimo_chat: None,
            ultimo_destino: None,
            historicos: Default::default(),
            _assinaturas: assinaturas,
            _assinatura_motor: None,
            _assinatura_texto: None,
            _assinatura_dialogo: None,
            _relogio,
            ilha: None,
            ilha_fechada: None,
            boas_vindas: None,
            saida_boas_vindas: false,
            trecho: None,
            ponto_do_trecho: None,
            trecho_copiado: false,
            segurando_trecho: false,
            selecionando: false,
            citacoes: HashMap::new(),
            arranjo: None,
            arranjo_ligado: false,
            ctrl_desde: None,
            foco_armado: false,
            modificadores: Default::default(),
            _gravar_arranjo: None,
            confirmando_saida: false,
            ultrathink: HashSet::new(),
            ultracode: HashSet::new(),
            mandar_depois: false,
            mandar_agendada: None,
            menu_aberto: false,
            sino_numero: Default::default(),
            sino_geracao: Default::default(),
            caixa_aberta: false,
            pedido_aberto: None,
            nova_ao_lado: false,
            falas_sob_ponteiro: Vec::new(),
            arrastando_aba: None,
            arvores: HashMap::new(),
            foco_lista: cx.focus_handle(),
            realce_lista: None,
            direita_estreita: false,
            dica_busca: tr!("Buscar"),
            pop_caixa: None,
            historico_aberto: None,
            aba_do_modelo: None,
            abertos_do_modelo: None,
            atualizacao_pronta: None,
            atualizacao_avisada: None,
            aba_direita: abas_direita::AbaDireita::Chat,
            direita_compacta: true,
            direita_largura: 0.,
            avisos_dispensados: HashSet::new(),
            mencoes: Default::default(),
            editando_fila: None,
            busca_preparada: Default::default(),
            assinatura_dos_anexos: (0, 0, 0, 0),
            esc_armado: None,
        };
        window.focus(&janela.foco, cx);
        janela.ligar_motor(motor, window, cx);
        janela
    }

    /// Esc que chegou à janela: com o turno do painel ativo rodando, para; fora disso (ou com a
    /// lista em foco, onde o Esc volta à busca), a tecla segue adiante.
    fn esc_na_janela(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Com as Ideias, os Bots ou o navegador na frente, o Esc é da tela que está à vista.
        if self.tela_na_frente() {
            cx.propagate();
            return;
        }
        let rodando = self
            .paineis
            .get(self.ativo)
            .and_then(|p| p.chat.clone())
            .zip(self.motor.clone())
            .filter(|(chat, motor)| motor.read(cx).da_para_parar(chat));
        match rodando {
            Some((chat, _)) if !self.foco_lista.is_focused(window) => self.esc_no_turno(&chat, cx),
            // Painel maximizado, sem turno para parar: o Esc devolve o arranjo.
            _ if self.maximizado.is_some() => self.sair_do_maximizado(cx),
            _ => cx.propagate(),
        }
    }

    /// O Esc que para o turno (na caixa ou fora dela). Quando parar derrubaria o processo inteiro
    /// (agentes em segundo plano, Ultracode), o primeiro Esc só arma, e a linha de estado diz "Esc
    /// de novo para parar os N agentes" por 3 s; o botão Parar continua parando direto (dono,
    /// 16/11/2026: rodada de uso, item 6.2). "Esc para parar" pode pedir sempre um, ou sempre dois.
    pub(super) fn esc_no_turno(&mut self, chat: &str, cx: &mut Context<Self>) {
        let Some(motor) = self.motor.clone() else {
            return;
        };
        let armado = self.esc_armado.as_ref().is_some_and(|(c, quando)| c == chat && quando.elapsed() < ESC_ARMADO);
        let para = {
            let m = motor.read(cx);
            crate::opcoes::para_no_primeiro_esc(m.config.esc_para, m.parar_custa_caro(chat))
        };
        if !para && !armado {
            self.esc_armado = Some((chat.to_string(), std::time::Instant::now()));
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(ESC_ARMADO).await;
                let _ = this.update(cx, |this, cx| {
                    if this.esc_armado.as_ref().is_some_and(|(_, q)| q.elapsed() >= ESC_ARMADO) {
                        this.esc_armado = None;
                        cx.notify();
                    }
                });
            })
            .detach();
            cx.notify();
            return;
        }
        self.esc_armado = None;
        motor.update(cx, |m, cx| m.parar(chat, cx));
    }

    /// Algum flutuante da janela está aberto (menu do logo, sino, popover da caixa, histórico ou
    /// menu de um painel): a tecla fora de campo é dele, e não da caixa.
    fn flutuante_aberto(&self) -> bool {
        self.menu_aberto
            || self.caixa_aberta
            || self.pop_caixa.is_some()
            || self.historico_aberto.is_some()
            || self.paineis.iter().any(|p| p.menu_aberto)
    }

    /// A tecla vai para a caixa do painel ativo (`atalhos::tecla_para_a_caixa`): a letra entra nela
    /// e o Ctrl+V cola nela, com o cursor já lá. Devolve `true` quando a tecla foi usada.
    pub(super) fn tecla_para_a_caixa(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(acao) = atalhos::tecla_para_a_caixa(&ev.keystroke) else {
            return false;
        };
        let Some(composer) = self.composer_ativo() else {
            return false;
        };
        cx.stop_propagation();
        let foco = composer.read(cx).focus_handle(cx);
        window.focus(&foco, cx);
        match acao {
            atalhos::ParaACaixa::Letra(letra) => composer.update(cx, |c, cx| c.insert(letra, window, cx)),
            // O campo cola (um print copiado vira pílula, pelo `on_paste` da caixa).
            atalhos::ParaACaixa::Colar => window.dispatch_action(Box::new(gpui_kit::component::input::Paste), cx),
        }
        true
    }

    /// Uma tecla que subiu até a raiz da janela. Vale com o foco na própria raiz (um clique no vazio
    /// da conversa), numa aba ou dentro da conversa sem ser num campo de texto (o cabeçalho de uma
    /// trilha, a linha "Trabalhou…" e o texto selecionável de uma mensagem têm foco próprio e o
    /// pegam no clique; conferência na bancada, 16/11/2026), sem diálogo nem flutuante aberto (dono,
    /// 16/11/2026: rodada de uso, item 1.1). O Tab, o Enter e o Espaço continuam de quem tem o foco
    /// (`tecla_para_a_caixa` não os pega), os atalhos com Ctrl ou Alt já foram para o keymap antes, e
    /// o Ctrl+C e o Esc da conversa não passam por aqui.
    fn tecla_na_janela(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let numa_aba = self.paineis.iter().any(|p| p.foco_aba.is_focused(window));
        let contextos = window.context_stack();
        let na_conversa = contextos.iter().any(|c| c.contains(mensagens::CONTEXTO_DA_CONVERSA))
            && !contextos.iter().any(|c| c.contains("Input"));
        // O clique no arquivo aberto à direita leva o foco para ele (é o que faz o Ctrl+F buscar
        // nele); digitar ali continua escrevendo na caixa.
        let no_arquivo = self.foco_arquivo.is_focused(window);
        if !(self.foco.is_focused(window) || numa_aba || na_conversa || no_arquivo) || window.has_active_dialog(cx) || self.flutuante_aberto() {
            return;
        }
        self.tecla_para_a_caixa(ev, window, cx);
    }

    /// Abre um flutuante controlado pela janela e fecha os outros: um por vez. Com o mouse o
    /// clique fora já fechava o anterior; pelo atalho, não, e o Ctrl+E abria o esforço por cima
    /// do sino aberto (relatório de design, 16/11/2026). Quem abre chama antes de ligar o seu.
    pub(super) fn so_um_flutuante(&mut self, abre: QualFlutuante) {
        if abre != QualFlutuante::MenuVitral {
            self.menu_aberto = false;
        }
        if abre != QualFlutuante::Sino {
            self.caixa_aberta = false;
        }
        if abre != QualFlutuante::Caixa {
            self.pop_caixa = None;
        }
        for painel in &mut self.paineis {
            if abre != QualFlutuante::MenuPainel(painel.id) {
                painel.menu_aberto = false;
            }
        }
        if self.historico_aberto.is_some_and(|(p, _)| abre != QualFlutuante::Historico(p)) {
            self.historico_aberto = None;
        }
    }

    pub(super) fn trocar_aba(&mut self, aba: AbaLateral, window: &mut Window, cx: &mut Context<Self>) {
        // O texto da busca acompanha a aba e a largura da lista (`lateral`).
        self.aba = aba;
        self.busca.update(cx, |b, cx| b.set_value("", window, cx));
        cx.notify();
    }

    /// A lista está na janela, ao lado das conversas ou na gaveta.
    pub(super) fn lista_a_vista(&self) -> bool {
        self.orcamento.lista || self.gaveta == Some(Gaveta::Lista)
    }

    /// Ctrl+B e o botão da lista: mostra a lista. Ela não recolhe mais (dono, 26/11/2026: "não é
    /// pra dar pra minimizar a lista mais"); quem a esconde é o modo foco, e aqui ele sai. Sem
    /// lugar ao lado das conversas, ela abre por cima, como gaveta, e o Ctrl+B a fecha de novo.
    pub(super) fn alternar_lista(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.gaveta == Some(Gaveta::Lista) {
            self.fechar_gaveta(window, cx);
        } else if self.antes_do_foco.is_some() {
            self.alternar_foco(window, cx);
            return;
        } else if self.orcamento.lista {
            // À vista: fica.
        } else {
            // Pedida também na gaveta: ao alargar a janela, ela fica ao lado e a gaveta fecha.
            self.lista = true;
            if !self.orcamento.cabe_lista {
                self.abrir_gaveta(Gaveta::Lista, window, cx);
            }
        }
        cx.notify();
    }

    /// Modo foco (Linear, 25/11/2026; Ctrl+Alt): só as conversas, sem a lista, a barra de baixo e o
    /// painel da direita; o uso dos agentes flutua no canto. De novo, volta como estava.
    pub(super) fn alternar_foco(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((lista, painel)) = self.antes_do_foco.take() {
            if lista {
                self.mostrar_lista(window, cx);
            }
            if painel {
                self.mostrar_direita(window, cx);
            }
        } else {
            self.antes_do_foco = Some((self.lista, self.painel));
            if self.gaveta.is_some() {
                self.fechar_gaveta(window, cx);
            }
            self.lista = false;
            self.painel = false;
        }
        cx.notify();
    }

    /// Marca o próximo desenho da Janela que o `Recolhe` pediu.
    fn acompanhar_recolhe(&mut self, passo: PassoDoRecolhe, window: &mut Window, cx: &mut Context<Self>) {
        match passo {
            PassoDoRecolhe::Nada => {}
            PassoDoRecolhe::ProximoQuadro => {
                let janela = cx.entity().downgrade();
                window.on_next_frame(move |_, cx| {
                    let _ = janela.update(cx, |_, cx| cx.notify());
                });
            }
            PassoDoRecolhe::Daqui(quanto) => {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(quanto + std::time::Duration::from_millis(16)).await;
                    let _ = this.update(cx, |_, cx| cx.notify());
                })
                .detach();
            }
        }
    }

    /// Se o modo foco está ligado.
    pub(super) fn em_foco(&self) -> bool {
        self.antes_do_foco.is_some()
    }

    /// Ctrl+J e o botão do painel: o mesmo para o painel da direita.
    pub(super) fn alternar_painel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.orcamento.direita {
            _ if self.gaveta == Some(Gaveta::Direita) => self.fechar_gaveta(window, cx),
            Direita::Ancorada => self.painel = false,
            Direita::Gaveta => self.abrir_gaveta(Gaveta::Direita, window, cx),
            Direita::Fechada if self.painel => self.painel = false,
            Direita::Fechada => self.mostrar_direita(window, cx),
        }
        // Só o que você pediu aqui fica lembrado: o painel que um link abriu não muda a preferência.
        gravar_interface("painel", serde_json::Value::Bool(self.painel), cx);
        cx.notify();
    }

    /// Mostra o painel da direita: ao lado das conversas, se couber; senão, como gaveta.
    pub(super) fn mostrar_direita(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.painel = true;
        if !self.orcamento.cabe_direita {
            self.abrir_gaveta(Gaveta::Direita, window, cx);
        }
        cx.notify();
    }

    /// Mostra a lista: ao lado das conversas, ou como gaveta quando não cabe.
    pub(super) fn mostrar_lista(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.lista = true;
        if !self.orcamento.cabe_lista && self.gaveta != Some(Gaveta::Lista) {
            self.abrir_gaveta(Gaveta::Lista, window, cx);
        }
        cx.notify();
    }

    /// O foco vai para a gaveta, para o Esc fechá-la.
    pub(super) fn abrir_gaveta(&mut self, gaveta: Gaveta, window: &mut Window, cx: &mut Context<Self>) {
        self.gaveta = Some(gaveta);
        self.geracao_gaveta += 1;
        window.focus(&self.foco_gaveta, cx);
        cx.notify();
    }

    /// Fecha a gaveta e devolve o foco à caixa do painel ativo, se estava nela.
    pub(super) fn fechar_gaveta(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tirar_gaveta(window, cx);
        cx.notify();
    }

    /// O mesmo, sem pedir outro quadro (serve dentro do render).
    fn tirar_gaveta(&mut self, window: &mut Window, cx: &mut App) {
        self.gaveta = None;
        if self.foco_gaveta.contains_focused(window, cx) {
            let foco = match self.composer_ativo() {
                Some(composer) => composer.read(cx).focus_handle(cx),
                None => self.foco.clone(),
            };
            window.focus(&foco, cx);
        }
    }

    /// Escolher uma conversa na gaveta da lista recolhe a gaveta.
    pub(super) fn recolher_gaveta_da_lista(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.gaveta == Some(Gaveta::Lista) {
            self.fechar_gaveta(window, cx);
        }
    }

    /// Botão de recolher/mostrar a lista da esquerda, com o Ctrl+B tirado do keymap.
    pub(super) fn botao_lista(&self, id: &'static str, window: &Window, cx: &Context<Self>) -> impl IntoElement + use<> {
        let aberta = self.lista_a_vista();
        let (icone, dica) = if aberta {
            (Lucide::PanelLeftClose, tr!("Recolher a lista"))
        } else {
            (Lucide::PanelLeftOpen, tr!("Mostrar a lista"))
        };
        sem_arrastar().child(
            botao_icone(id, icone, dica.clone(), TamanhoBotao::Barra, window, cx)
                .tooltip_with_action(dica, &AlternarLista, None)
                .on_click(cx.listener(|this, _, window, cx| this.alternar_lista(window, cx))),
        )
    }

    /// Arquivos de uma pasta, lidos em segundo plano: a primeira leitura também (com os
    /// repositórios de dentro, a de ~/eita passa de mil arquivos e travaria a janela; rodada de
    /// uso, item 1.2), e depois a cada 20 segundos (ou no ↻), com a anterior na tela enquanto isso.
    /// Enquanto a primeira não chega, a lista vem vazia e `lendo_arquivos` diz que está lendo.
    pub(super) fn arquivos_da_pasta(&self, pasta: &std::path::Path, cx: &Context<Self>) -> std::rc::Rc<Vec<String>> {
        self.ler_arquivos(pasta, cx);
        self.cache_arquivos.borrow().get(pasta).map(|l| l.lista.clone()).unwrap_or_default()
    }

    /// Os arquivos e as pastas já lidos de uma pasta (sem pedir leitura): o "@" da caixa.
    pub(super) fn arquivos_e_pastas_lidos(&self, pasta: &std::path::Path) -> Option<(std::rc::Rc<Vec<String>>, std::rc::Rc<Vec<String>>)> {
        let cache = self.cache_arquivos.borrow();
        let lidos = cache.get(pasta)?;
        Some((lidos.lista.clone(), lidos.pastas.clone()))
    }

    /// A primeira leitura da pasta ainda não chegou.
    pub(super) fn lendo_arquivos(&self, pasta: &std::path::Path) -> bool {
        self.cache_arquivos.borrow().get(pasta).is_none_or(|l| l.lista.is_empty() && l.relendo.is_some())
    }

    /// Pede a leitura da pasta em segundo plano, se a lista venceu (ou nunca foi lida).
    pub(super) fn ler_arquivos(&self, pasta: &std::path::Path, cx: &Context<Self>) {
        let mut cache = self.cache_arquivos.borrow_mut();
        let lidos = cache.entry(pasta.to_path_buf()).or_insert_with(|| ArquivosLidos {
            lista: Default::default(),
            pastas: Default::default(),
            lidos_em: None,
            relendo: None,
            ignorados: None,
            ignoradas_abertas: Default::default(),
        });
        let vencida = lidos.lidos_em.is_none_or(|q| q.elapsed() >= Duration::from_secs(20));
        if vencida && lidos.relendo.is_none() {
            lidos.relendo = Some(pasta.to_path_buf());
            let pasta = pasta.to_path_buf();
            // Com o "Mostrar ignorados", a leitura traz também o que o git ignora e o que há
            // dentro das pastas ignoradas que estão abertas na árvore.
            let com_ignorados = self.mostrar_ignorados;
            let abertas = lidos.ignoradas_abertas.clone();
            cx.spawn(async move |this, cx| {
                let (lida, pastas, ignorados) = {
                    let (pasta, abertas) = (pasta.clone(), abertas.clone());
                    cx.background_spawn(async move {
                        let (lida, ignorados) = if com_ignorados {
                            let (lida, ignorados) = seletor_arquivos::listar_com_ignorados(&pasta, &abertas, seletor_arquivos::TETO);
                            (lida, Some(ignorados))
                        } else {
                            (seletor_arquivos::listar(&pasta), None)
                        };
                        let pastas = seletor_arquivos::pastas_dos_arquivos(&lida);
                        (lida, pastas, ignorados)
                    })
                    .await
                };
                let _ = this.update(cx, |this, cx| {
                    let mudou = {
                        let mut cache = this.cache_arquivos.borrow_mut();
                        // A leitura de um cache limpo no meio do caminho não vale mais.
                        let Some(lidos) = cache.get_mut(&pasta).filter(|l| l.relendo.as_ref() == Some(&pasta)) else {
                            return;
                        };
                        lidos.relendo = None;
                        let primeira = lidos.lidos_em.is_none() && lidos.lista.is_empty();
                        // O que foi pedido enquanto ela rodava (ligar os ignorados, abrir uma
                        // pasta ignorada) pede outra leitura já.
                        let em_dia = this.mostrar_ignorados == com_ignorados && lidos.ignoradas_abertas == abertas;
                        lidos.lidos_em = em_dia.then(std::time::Instant::now);
                        // A mesma lista fica com o mesmo Rc: a árvore não é refeita à toa.
                        let mudou = *lidos.lista != lida;
                        if mudou {
                            lidos.lista = std::rc::Rc::new(lida);
                            lidos.pastas = std::rc::Rc::new(pastas);
                        }
                        let mudaram_os_ignorados = lidos.ignorados.as_ref().map(|(i, _)| i.as_ref()) != ignorados.as_ref();
                        if mudou || mudaram_os_ignorados {
                            lidos.ignorados = ignorados.map(|ignorados| {
                                // A lista da árvore: os arquivos e os ignorados juntos.
                                let mut juntos = lidos.lista.as_ref().clone();
                                juntos.extend(ignorados.entradas.iter().cloned());
                                (std::rc::Rc::new(ignorados), std::rc::Rc::new(juntos))
                            });
                        }
                        mudou || mudaram_os_ignorados || primeira || !em_dia
                    };
                    if mudou {
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }

    /// Os ignorados de uma pasta e a lista da árvore com eles, quando o "Mostrar ignorados" está
    /// ligado e a leitura já chegou.
    fn ignorados_da_pasta(
        &self,
        pasta: &std::path::Path,
    ) -> Option<(std::rc::Rc<seletor_arquivos::Ignorados>, std::rc::Rc<Vec<String>>)> {
        if !self.mostrar_ignorados {
            return None;
        }
        self.cache_arquivos.borrow().get(pasta)?.ignorados.clone()
    }

    /// O botão "Mostrar ignorados" da aba Arquivos: liga ou desliga e relê a pasta.
    pub(super) fn alternar_ignorados(&mut self, pasta: &std::path::Path, cx: &mut Context<Self>) {
        self.mostrar_ignorados = !self.mostrar_ignorados;
        let valor = self.mostrar_ignorados;
        if let Some(motor) = self.motor.clone() {
            motor.update(cx, |m, cx| m.mudar_config(|c| c.arquivos_mostrar_ignorados = valor, cx));
        }
        self.reler_arquivos(pasta);
        cx.notify();
    }

    /// Uma pasta foi aberta na árvore: se é uma ignorada ainda não lida, a próxima leitura traz o
    /// que há dentro dela (um nível).
    pub(super) fn pasta_aberta_na_arvore(&mut self, pasta: &std::path::Path, id: &str, cx: &mut Context<Self>) {
        if !self.mostrar_ignorados {
            return;
        }
        let chave = format!("{id}/");
        let pedir = {
            let mut cache = self.cache_arquivos.borrow_mut();
            let Some(lidos) = cache.get_mut(pasta) else {
                return;
            };
            let por_ler = lidos
                .ignorados
                .as_ref()
                .is_some_and(|(i, _)| i.entradas.binary_search(&chave).is_ok() && !i.carregadas.contains(&chave));
            let pedir = por_ler && lidos.ignoradas_abertas.insert(chave);
            if pedir {
                lidos.lidos_em = None;
            }
            pedir
        };
        if pedir {
            cx.notify();
        }
    }

    /// O ↻ da aba Arquivos: a próxima vez que a lista for pedida, ela é relida.
    pub(super) fn reler_arquivos(&self, pasta: &std::path::Path) {
        if let Some(lidos) = self.cache_arquivos.borrow_mut().get_mut(pasta) {
            lidos.lidos_em = None;
        }
    }

    /// Antes de abrir um diálogo: o foco vai para a caixa do painel ativo (ou para a janela). O kit
    /// devolve o foco, ao fechar, a quem o tinha na abertura; vindo de um menu, que já foi embora,
    /// ninguém ficaria com ele, e os atalhos parariam.
    pub(super) fn foco_antes_do_dialogo(&self, window: &mut Window, cx: &mut Context<Self>) {
        let foco = match self.composer_ativo() {
            Some(composer) => composer.read(cx).focus_handle(cx),
            None => self.foco.clone(),
        };
        window.focus(&foco, cx);
    }

    /// Grava o último chat aberto, quando muda (a abertura volta nele).
    fn lembrar_ultimo_chat(&mut self, cx: &mut Context<Self>) {
        if self.selecionado.is_some() && self.selecionado != self.ultimo_chat {
            self.ultimo_chat = self.selecionado.clone();
            let valor = serde_json::Value::String(self.ultimo_chat.clone().unwrap_or_default());
            gravar_interface("ultimo_chat", valor, cx);
        }
    }

    /// Os relógios de cada painel com uma resposta rodando, uma vez por segundo: o da chamada
    /// ("Rodando cargo test 00:42", o do subagente) mora nas mensagens, e o da resposta, na caixa. As
    /// duas são vistas em cache, que o compasso dos spinners só refaz quando há um anel à vista
    /// nelas: com a conversa rolada para cima e sem chamada rodando, o relógio da caixa parava. A
    /// Janela, a lista e os outros painéis ficam no cache.
    fn andar_os_relogios(&self, cx: &mut Context<Self>) {
        let Some(motor) = self.motor.as_ref().map(|m| m.read(cx)) else {
            return;
        };
        let mut mensagens = Vec::new();
        let mut cartoes = Vec::new();
        for painel in &self.paineis {
            let Some(id) = painel.chat.as_deref().filter(|id| motor.execucao(id).rodando()) else {
                continue;
            };
            // As mensagens moram dentro do cartão: avisadas, o cartão em volta se refaz junto.
            if motor.chat(id).is_some_and(|c| crate::motor::tem_chamada_rodando(&c.itens)) {
                mensagens.push(painel.vista.clone());
            } else {
                cartoes.push(painel.cartao.clone());
            }
        }
        for vista in mensagens {
            vista.update(cx, |_, cx| cx.notify());
        }
        for cartao in cartoes {
            cartao.update(cx, |_, cx| cx.notify());
        }
    }

    /// O texto de uma resposta cresceu nestes chats e nada mais mudou (`motor::TextoChegando`): só
    /// as mensagens dos painéis que os mostram são redesenhadas. A Janela não é avisada, e por
    /// isso a lista e os outros painéis saem do cache (eram os três painéis e a lista refeitos a
    /// cada pedaço de texto, uns 20 por segundo).
    /// As mensagens entram na próxima batida do compasso dos spinners, no mesmo quadro das
    /// animações (dono, 02/12/2026: com o texto chegando o Vitral gastava 73% de um núcleo): eram
    /// uns 16 quadros por segundo a mais, fora da grade, cada um refazendo o cartão do painel.
    fn texto_chegando(&mut self, chats: &[String], window: &mut Window, cx: &mut Context<Self>) {
        // Uma rolagem pela barra ainda não desenhada não pode ser desfeita pelo fim abaixo.
        self.acompanhar_rolagem(cx);
        let motor = self.motor.clone();
        let mut vistas = Vec::new();
        for painel in &self.paineis {
            let Some(id) = painel.chat.as_ref().filter(|id| chats.contains(id)) else {
                continue;
            };
            if painel.seguindo {
                painel.rolagem.scroll_to_bottom();
                // O que chega nas conversas abertas já conta como visto (se o painel está no fim).
                if let Some(motor) = &motor {
                    motor.update(cx, |m, _| m.marcar_lido(id));
                }
            }
            vistas.push(painel.vista.entity_id());
        }
        gpui_kit::component::spinner::na_proxima_batida(window, vistas, cx);
    }

    /// Liga a janela ao motor (uma vez, ao abrir) e abre na conversa mais recente.
    fn ligar_motor(&mut self, motor: Entity<Motor>, window: &mut Window, cx: &mut Context<Self>) {
        self._assinatura_texto = Some(cx.subscribe_in(&motor, window, |this, _, evento: &crate::motor::TextoChegando, window, cx| {
            this.texto_chegando(&evento.chats, window, cx);
        }));
        self._assinatura_motor = Some(cx.observe_in(&motor, window, |this, motor, window, cx| {
            // O clique numa notificação: a conversa abre como no sino, e a janela vem para a frente
            // (ou o GNOME avisa que o Vitral está pronto).
            if let Some(chat) = motor.update(cx, |m, _| m.pedido_de_abrir.take()) {
                this.selecionar(Some(chat), window, cx);
                window.activate_window();
            }
            let aberturas = motor.update(cx, |m, _| std::mem::take(&mut m.aberturas));
            for abertura in aberturas {
                this.aplicar_abertura(abertura, window, cx);
                window.activate_window();
            }
            // Um chat espera você numa página (a senha, o CAPTCHA): o navegador vem para a frente.
            if let Some(chat) = motor.update(cx, |m, _| m.ajuda_a_mostrar.take()) {
                this.ver_pagina_do_chat(&chat, window, cx);
            }
            // Os chats que outro chat pôs para trabalhar: uma aba de fundo, sem trocar o que está
            // à vista e sem trazer a janela para a frente.
            let trazidos = motor.update(cx, |m, _| std::mem::take(&mut m.chats_trazidos));
            for chat in trazidos {
                this.trazer_aba(chat, window, cx);
            }
            // Os avisos que chegam depois de aberta (o resultado da importação do Claude Code).
            let avisos = motor.update(cx, |m, _| std::mem::take(&mut m.avisos_ao_abrir));
            if !avisos.is_empty() {
                cx.on_next_frame(window, move |_, window, cx| {
                    for texto in avisos {
                        window.push_notification(componentes::aviso(componentes::Tom::Info, crate::i18n::traduzir_texto(&texto)), cx);
                    }
                });
            }
            // O fundo da caixa diz que o Enter continua, logo depois de um Esc (item 6.2).
            this.acertar_dicas_das_caixas(window, cx);
            // Uma rolagem pela barra ainda não desenhada não pode ser desfeita pelo fim abaixo.
            this.acompanhar_rolagem(cx);
            for painel in &this.paineis {
                if painel.seguindo {
                    painel.rolagem.scroll_to_bottom();
                }
                // O que chega nas conversas abertas já conta como visto (se o painel está no fim).
                if let Some(id) = painel.chat.as_ref().filter(|_| painel.seguindo) {
                    motor.update(cx, |m, _| m.marcar_lido(id));
                }
            }
            cx.notify();
        }));
        // Abre como a pessoa escolheu ("Ao abrir"); os avisos da abertura vão para a tela.
        let m = motor.read(cx);
        let ao_abrir = m.config.ao_abrir;
        let interface = zoom::interface();
        let lido = |chave: &str| interface.as_ref().and_then(|i| i.get(chave)?.as_str().map(str::to_string));
        // Abre no último chat aberto e, sem ele, no mais recente.
        let ultimo = lido("ultimo_chat").filter(|id| m.chat(id).is_some_and(|c| !c.arquivado));
        let recente = ultimo.clone().or_else(|| {
            m.chats
                .iter()
                .filter(|c| !c.arquivado)
                .max_by_key(|c| c.atualizado_em)
                .map(|c| c.id.clone())
        });
        self.ultimo_chat = ultimo;
        // A conversa mais recente ainda está vazia: ela é a "nova" de quem abre numa conversa nova
        // (senão cada abertura deixaria mais uma vazia na lista).
        let recente_vazia = recente.as_ref().and_then(|id| m.chat(id)).is_some_and(|c| c.itens.is_empty() && c.bot.is_none());
        // As seções da lista como ficaram.
        if let Some(recolhidas) = interface.as_ref().and_then(|i| i.get(lateral::CHAVE_DAS_RECOLHIDAS)?.as_array()) {
            self.secoes_recolhidas = recolhidas.iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
        }
        // A aba Arquivos abre como ficou, se "Lembrar o que a aba Arquivos mostra" está ligado.
        let c = &m.config;
        self.mostrar_ignorados = crate::opcoes::valor_ao_abrir(c.lembrar_arquivos, c.arquivos_mostrar_ignorados);
        self.diff_sem_espaco = crate::opcoes::valor_ao_abrir(c.lembrar_arquivos, c.diff_sem_espaco);
        // Como a janela estava ao fechar, e quais chats de lá ainda dá para abrir (os apagados e
        // os arquivados nesse meio tempo ficam de fora). Sem "Como estava", nenhum: do arranjo
        // ficam as larguras e o tamanho da janela.
        let guardado = arranjo::Arranjo::ler(interface.as_ref());
        let abriveis: HashSet<String> = m
            .chats
            .iter()
            .filter(|c| !c.arquivado && ao_abrir == AoAbrir::Arranjo)
            .map(|c| c.id.clone())
            .collect();
        self.painel = interface.as_ref().and_then(|i| i.get("painel")?.as_bool()).unwrap_or(false);
        // Onde o trilho de uso foi deixado (Linear, 25/11/2026).
        if let Some([x, y]) = interface.as_ref().and_then(|i| {
            let v = i.get("trilho")?.as_array()?;
            Some([v.first()?.as_f64()? as f32, v.get(1)?.as_f64()? as f32])
        }) {
            self.deslocamento_trilho = point(px(x), px(y));
        }
        // Os rascunhos antes do `selecionar`: é ele que leva o do chat que abre para a caixa.
        let rascunhos_lidos = rascunhos::ler(interface.as_ref(), |id| m.chat(id).is_some());
        self.restaurar_rascunhos(rascunhos_lidos);
        // O último destino de um chat novo é uma pasta; o das versões com projetos (um id de projeto,
        // ou "avulsos") não vale mais.
        self.ultimo_destino = lido("ultimo_destino").map(PathBuf::from).filter(|p| p.is_absolute());
        let com_rascunho = self.rascunhos.keys().chain(self.anexos.keys()).chain(self.citacoes.keys()).cloned().collect();
        motor.update(cx, |m, _| m.com_rascunho = com_rascunho);
        let avisos = motor.update(cx, |m, _| std::mem::take(&mut m.avisos_ao_abrir));
        let aberturas = motor.update(cx, |m, _| std::mem::take(&mut m.aberturas));
        // A janela abre para a conversa de um aviso clicado, ou para a pasta de `vitral <pasta>`: a
        // "Nova conversa" do abrir só deixaria uma vazia na lista.
        let ja_pediram = !aberturas.is_empty() || motor.read(cx).pedido_de_abrir.is_some();
        self.motor = Some(motor);
        // A janela volta como estava (as conversas lado a lado, as abas, as larguras); sem nada
        // guardado, abre no último chat. Numa conversa nova, ela nasce no quadro seguinte: sem
        // pasta conhecida, o "+" pergunta, e o diálogo precisa da raiz da janela montada.
        if !self.reabrir_arranjo(guardado, |id| abriveis.contains(id), window, cx) {
            if ao_abrir == AoAbrir::Nova && !recente_vazia && !ja_pediram {
                cx.on_next_frame(window, |this, window, cx| this.novo_chat_direto(window, cx));
            } else if recente.is_some() {
                self.selecionar(recente, window, cx);
            }
        }
        self.arranjo_ligado = true;
        // `VITRAL_TELA=bots` (ou `bots:canal`, `bots:fluxo`) abre o time já na frente, para ver o
        // desenho sem clicar (as capturas da bancada).
        if let Ok(tela) = std::env::var("VITRAL_TELA")
            && tela.starts_with("bots")
        {
            self.tela_da_bancada(tela.split(':').nth(1).unwrap_or_default(), window, cx);
        }
        // `VITRAL_TELA=config:<n>` abre as Configurações na parte `n` da coluna.
        if let Ok(tela) = std::env::var("VITRAL_TELA")
            && let Some(n) = tela.strip_prefix("config:").and_then(|n| n.parse().ok())
        {
            // O diálogo só abre depois de a janela montar a raiz dela: no quadro seguinte.
            cx.on_next_frame(window, move |this, window, cx| this.configuracoes_na_parte(n, window, cx));
        }
        // `VITRAL_TELA=navegador:<endereço>` abre o navegador embutido já numa página.
        if let Ok(tela) = std::env::var("VITRAL_TELA")
            && let Some(resto) = tela.strip_prefix("navegador")
        {
            let dono = self.chat_ao_lado_do_navegador(cx).unwrap_or_default();
            self.abrir_navegador_cheio(dono, window, cx);
            if let (Some(navegador), Some(endereco)) = (self.navegador.clone(), resto.strip_prefix(':')) {
                navegador.update(cx, |n, _| n.abrir(endereco));
            }
        }
        // `VITRAL_TELA=marcar:<endereço>`: a página abre na tela cheia, na aba do chat à vista, e
        // a marcação começa com uma marca no meio dela.
        if let Ok(tela) = std::env::var("VITRAL_TELA")
            && let Some(endereco) = tela.strip_prefix("marcar:")
        {
            let dono = self.chat_ao_lado_do_navegador(cx).unwrap_or_default();
            if let Some(motor) = self.motor.clone() {
                motor.update(cx, |m, cx| m.abrir_na_aba_do_chat(&dono, endereco, cx));
            }
            self.abrir_navegador_cheio(dono, window, cx);
            cx.spawn_in(window, async move |this, cx| {
                for _ in 0..80 {
                    cx.background_executor().timer(std::time::Duration::from_millis(500)).await;
                    let comecou = this
                        .update_in(cx, |janela, window, cx| janela.navegador.clone().is_some_and(|tela| tela.update(cx, |t, cx| t.marcar_para_a_bancada(window, cx))))
                        .unwrap_or(true);
                    if comecou {
                        break;
                    }
                }
            })
            .detach();
        }
        // `VITRAL_TELA=pagina:<endereço>`: a página abre na aba do chat à vista, e a conversa
        // fica (a bússola aparece na caixa dele).
        if let Ok(tela) = std::env::var("VITRAL_TELA")
            && let Some(endereco) = tela.strip_prefix("pagina:")
            && let Some(motor) = self.motor.clone()
        {
            let dono = self.chat_ao_lado_do_navegador(cx).unwrap_or_default();
            motor.update(cx, |m, cx| m.abrir_na_aba_do_chat(&dono, endereco, cx));
            // O endereço chega na aba depois: a conversa se refaz quando ele chegar.
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(std::time::Duration::from_secs(8)).await;
                let _ = this.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }
        // `VITRAL_TELA=visor:<segundos>`: o visor abre na última imagem do chat à vista.
        if let Ok(tela) = std::env::var("VITRAL_TELA")
            && let Some(segundos) = tela.strip_prefix("visor:").and_then(|s| s.parse().ok())
        {
            self.visor_da_bancada(segundos, window, cx);
        }
        // `VITRAL_TELA=diff:<segundos>`: o diff das edições dele se abre na conversa.
        if let Ok(tela) = std::env::var("VITRAL_TELA")
            && let Some(segundos) = tela.strip_prefix("diff:").and_then(|s| s.parse().ok())
        {
            self.diffs_da_bancada(segundos, window, cx);
        }
        // `VITRAL_TELA=flutuante:<endereço>`: a página abre na aba do chat à vista e vai para a
        // janela flutuante.
        if let Ok(tela) = std::env::var("VITRAL_TELA")
            && let Some(endereco) = tela.strip_prefix("flutuante:")
        {
            let dono = self.chat_ao_lado_do_navegador(cx).unwrap_or_default();
            if let Some(motor) = self.motor.clone() {
                motor.update(cx, |m, cx| m.abrir_na_aba_do_chat(&dono, endereco, cx));
            }
            self.abrir_flutuante(dono, window, cx);
        }
        // Na primeira abertura (nenhum chat ainda e nenhuma pasta de trabalho escolhida), a tela
        // de boas-vindas; `VITRAL_BOAS_VINDAS=1` a abre de novo, para ver o desenho.
        let primeira_vez = self.motor.as_ref().is_some_and(|m| {
            let m = m.read(cx);
            m.config.pasta_de_trabalho.is_none() && m.chats.is_empty()
        });
        if primeira_vez || std::env::var("VITRAL_BOAS_VINDAS").as_deref() == Ok("1") {
            self.abrir_boas_vindas(cx);
        }
        // O kit só monta a raiz da janela (que guarda avisos e diálogos) depois desta construção:
        // os avisos da abertura e o que ela pede (o chat de `vitral <pasta>`) vão no primeiro
        // quadro.
        cx.on_next_frame(window, move |this, window, cx| {
            // Montados antes de a língua ser lida: a tradução sai aqui.
            for texto in avisos {
                window.push_notification(componentes::aviso(componentes::Tom::Info, crate::i18n::traduzir_texto(&texto)), cx);
            }
            for abertura in aberturas {
                this.aplicar_abertura(abertura, window, cx);
            }
        });
        cx.notify();
    }

    /// O Ctrl+Alt alterna o modo foco (dono, 27/11/2026): arma quando os dois ficam apertados sem
    /// mais nenhum modificador, vindo de menos (não de soltar o Shift de um Ctrl+Alt+Shift), e
    /// dispara quando um deles solta, se nenhuma tecla nem clique passou no meio. Só com a janela
    /// ativa e sem diálogo: um atalho do sistema com Ctrl+Alt costuma levar o foco embora.
    fn modificadores_mudaram(&mut self, agora: gpui_kit::Modifiers, window: &mut Window, cx: &mut Context<Self>) {
        let so_ctrl_alt = |m: &gpui_kit::Modifiers| m.control && m.alt && !m.shift && !m.platform && !m.function;
        let antes = std::mem::replace(&mut self.modificadores, agora);
        if so_ctrl_alt(&agora) {
            self.foco_armado = !(antes.shift || antes.platform || antes.function);
            return;
        }
        let armado = std::mem::take(&mut self.foco_armado);
        let soltou = !(agora.shift || agora.platform || agora.function);
        if armado && soltou && atalhos::foco_pelos_modificadores() && window.is_window_active() && !window.has_active_dialog(cx) {
            self.alternar_foco(window, cx);
        }
    }

    /// O Ctrl foi apertado ou solto. Com "Só segurando Ctrl", os números das abas e da lista
    /// aparecem 150 ms depois de apertar e somem ao soltar (`opcoes::numeros_a_vista`).
    fn ctrl_mudou(&mut self, apertado: bool, cx: &mut Context<Self>) {
        let so_com_ctrl = self.motor.as_ref().is_some_and(|m| m.read(cx).config.numeros_so_com_ctrl);
        match (apertado, self.ctrl_desde) {
            (true, None) => {
                self.ctrl_desde = Some(std::time::Instant::now());
                if so_com_ctrl {
                    cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(crate::opcoes::ESPERA_DO_SELO).await;
                        let _ = this.update(cx, |_, cx| cx.notify());
                    })
                    .detach();
                }
            }
            (false, Some(_)) => {
                self.ctrl_desde = None;
                if so_com_ctrl {
                    cx.notify();
                }
            }
            _ => {}
        }
    }

    /// Os números das abas e da lista aparecem agora?
    pub(super) fn numeros_a_vista(&self, cx: &App) -> bool {
        let so_com_ctrl = self.motor.as_ref().is_some_and(|m| m.read(cx).config.numeros_so_com_ctrl);
        crate::opcoes::numeros_a_vista(so_com_ctrl, self.ctrl_desde.map(|desde| desde.elapsed()))
    }

    /// Envia o que está na caixa do painel ativo.
    fn enviar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(motor), Some(chat), Some(composer)) =
            (self.motor.clone(), self.selecionado.clone(), self.composer_ativo())
        else {
            return;
        };
        // Com o menu "@" à vista, o Enter completa o marcado (o mesmo que o Tab), sempre: a menção
        // ainda não está escrita inteira (rodada de uso, item 1.2).
        let arroba = {
            let ix = self.ativo;
            motor.read(cx).chat(&chat).and_then(|c| self.menu_da_caixa(ix, c, cx)).filter(|(sinal, ..)| *sinal == '@')
        };
        if let Some((_, inicio, lista)) = arroba {
            let ix = self.ativo;
            let marcado = self.paineis[ix].indice_menu.min(lista.len() - 1);
            let (painel, valor) = (self.paineis[ix].id, lista[marcado].valor.clone());
            self.escolher_sugestao(painel, inicio, &valor, window, cx);
            return;
        }
        // Enter com um comando pela metade e o menu "/" à vista completa o item marcado no menu
        // (o mesmo que o Tab), em vez de enviar. Com o nome exato de um comando, ou com o menu
        // fechado pelo Esc, envia como está.
        if let Some(prefixo) = self.prefixo_comando(cx) {
            let ix = self.ativo;
            let escolha = motor.read(cx).chat(&chat).and_then(|c| {
                let (_, inicio, lista) = self.menu_da_caixa(ix, c, cx)?;
                let marcado = self.paineis.get(ix)?.indice_menu;
                let i = composer::escolha_do_enter(&self.comandos_de(c), &prefixo, lista.len(), marcado)?;
                let valor = lista[i].valor.clone();
                composer::enter_completa(inicio, &prefixo, &valor).then_some((inicio, valor))
            });
            if let Some((inicio, valor)) = escolha {
                let painel = self.paineis[ix].id;
                self.escolher_sugestao(painel, inicio, &valor, window, cx);
                return;
            }
        }
        let texto = composer.read(cx).value().to_string();
        if texto.trim().is_empty() && self.anexos.get(&chat).is_none_or(Vec::is_empty) {
            // Logo depois de um Esc, o Enter com a caixa vazia continua o turno (item 6.2).
            if motor.read(cx).parou_por_voce(&chat) {
                motor.update(cx, |m, cx| m.continuar_depois_do_esc(&chat, cx));
            }
            return;
        }
        // O `/mcp` é do Vitral: no `-p` o Claude Code só manda abrir o terminal.
        if texto.trim() == "/mcp" {
            composer.update(cx, |c, cx| c.set_value("", window, cx));
            self.gravar_agora(cx);
            self.abrir_mcp(window, cx);
            return;
        }
        // O `/conta` sem nome mostra as contas para escolher; com uma só, o motor diz isso na conversa.
        if texto.trim() == "/conta" && motor.read(cx).chat(&chat).is_some_and(|c| motor.read(cx).tem_outra_conta(c)) {
            composer.update(cx, |c, cx| c.set_value("", window, cx));
            self.gravar_agora(cx);
            self.abrir_contas_da_caixa(window, cx);
            return;
        }
        // O comando que o Vitral resolve sozinho não leva anexo nenhum: eles continuam na caixa.
        let anexos = if crate::motor::comando_do_vitral(&texto) { Vec::new() } else { self.anexos.remove(&chat).unwrap_or_default() };
        // O trecho citado vai na frente da resposta (um comando de barra não o gasta).
        let texto = match self.citacoes.get(&chat) {
            Some(_) if texto.trim_start().starts_with('/') || texto.trim().is_empty() => texto,
            Some(_) => composer::com_citacao(&self.citacoes.remove(&chat).unwrap_or_default(), &texto),
            None => texto,
        };
        // As chaves do Ultrathink e do Ultracode desligam ao enviar; um comando de barra não as gasta.
        // O Ultracode que deixou de valer (o modelo mudou, por exemplo) sai sem ir, como a caixa mostra.
        let vale_ultracode = {
            let m = motor.read(cx);
            m.chat(&chat).is_some_and(|c| m.motivo_sem_ultracode(c).is_none())
        };
        let reforco = Reforco {
            ultrathink: composer::gastar_chave(&mut self.ultrathink, &chat, &texto),
            ultracode: composer::gastar_chave(&mut self.ultracode, &chat, &texto) && vale_ultracode,
            // "Mandar depois": vale só para este envio.
            depois: std::mem::take(&mut self.mandar_depois),
        };
        self.ilha = None;
        // Com hora marcada, a mensagem vai para a fila e espera por ela.
        let agendada = self.mandar_agendada.take();
        motor.update(cx, |m, cx| match agendada {
            Some(quando) => m.agendar_do_usuario(&chat, texto, anexos, reforco, quando, cx),
            None => m.enviar_do_usuario(&chat, texto, anexos, reforco, cx),
        });
        composer.update(cx, |c, cx| c.set_value("", window, cx));
        // A caixa esvaziada vai para o disco na hora: o `set_value` não avisa a mudança, e o
        // rascunho de antes do envio ficava gravado. Numa queda logo depois, a mensagem já enviada
        // voltava para a caixa ao reabrir (conferência na bancada, 16/11/2026).
        self.gravar_agora(cx);
        if let Some(painel) = self.paineis.get_mut(self.ativo) {
            painel.seguindo = true;
            painel.rolagem.scroll_to_bottom();
        }
        cx.notify();
    }

    /// "Mandar depois": o mesmo envio, mas a mensagem espera na fila em vez de entrar no turno que
    /// está rodando.
    pub(super) fn enviar_depois(&mut self, painel: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.mandar_depois = true;
        self.ativar_painel(painel, cx);
        self.enviar_do_painel(painel, window, cx);
        // Um envio recusado (caixa vazia, issue sem o bloco) não guarda a escolha para o seguinte.
        self.mandar_depois = false;
    }

    /// `vitral --nova <pasta> <mensagem>`: abre uma conversa na pasta já com a primeira mensagem.
    pub fn comecar_conversa(&mut self, pasta: PathBuf, mensagem: String, window: &mut Window, cx: &mut Context<Self>) {
        self.nova_conversa_na_pasta(Some(pasta), window, cx);
        if let Some(composer) = self.composer_ativo() {
            composer.update(cx, |c, cx| c.set_value(mensagem, window, cx));
        }
        self.enviar(window, cx);
    }

    /// Um chat novo direto na pasta; sem pasta, numa pasta vazia só dele.
    pub(super) fn nova_conversa_na_pasta(&mut self, pasta: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(motor) = self.motor.clone() else {
            return;
        };
        let id = match motor.update(cx, |m, cx| m.novo_chat(pasta.as_deref(), "", cx)) {
            Ok(id) => id,
            Err(erro) => {
                window.push_notification(componentes::aviso(componentes::Tom::Erro, tr!("Não abriu a conversa, tente de novo: {erro}", erro = erro)), cx);
                return;
            }
        };
        self.selecionar(Some(id), window, cx);
        if let Some(composer) = self.composer_ativo() {
            let foco = composer.read(cx).focus_handle(cx);
            window.focus(&foco, cx);
        }
    }

    /// Faixa de cima de cada cartão: arrasta a janela e maximiza no clique duplo.
    fn arrastavel(&self, id: &'static str) -> Stateful<Div> {
        self.arrastavel_com_id(id)
    }

    fn arrastavel_com_id(&self, id: impl Into<ElementId>) -> Stateful<Div> {
        let faixa = div().id(id);
        // No Windows quem arrasta é o próprio sistema: a área `Drag` vira a barra de título
        // (HTCAPTION), com o clique duplo, o Aero Snap e o menu do botão direito. Lá o
        // `start_window_move` não faz nada e o `zoom_window` só maximiza. Os botões de dentro da
        // faixa continuam com o `sem_arrastar`: o clique para neles e o sistema não arrasta.
        if cfg!(windows) {
            return faixa.window_control_area(WindowControlArea::Drag);
        }
        faixa
            .on_mouse_down(MouseButton::Left, |evento, window, _| {
                // Na faixa de redimensionar do kit quem age é o fundo da janela: as conversas
                // encostam na beirada, e mover também mandaria dois pedidos ao compositor no mesmo
                // clique (o de mover ganhava, com o cursor de redimensionar à vista).
                if na_faixa_de_redimensionar(evento.position, window) {
                    return;
                }
                if evento.click_count >= 2 {
                    window.zoom_window();
                } else {
                    window.start_window_move();
                }
            })
    }

    /// Botões da janela como no GNOME: os do `button-layout` (no padrão do Fedora, só o ×), na
    /// ordem dele, em círculos como os do libadwaita.
    fn botoes_janela(&self, cx: &Context<Self>) -> Div {
        grupo_botoes_janela(botoes_do_layout(cx.button_layout()), false)
    }

    /// Os mesmos, depois das ações de um painel: o traço de 1×16 os separa, como no painel da
    /// direita, e o grupo fica 8 mais longe. Colado ao "⋯" do cabeçalho da conversa, com o mesmo
    /// cinza e tamanho do × da aba, o × da janela se lia como "fechar este painel" (relatório de
    /// design, 16/11/2026).
    fn botoes_janela_separados(&self, cx: &Context<Self>) -> Div {
        // Sem folga a mais: o traço do grupo já separa o × do "+" do painel (dono, 17/11/2026:
        // "tá muito distante o + do x").
        grupo_botoes_janela(botoes_do_layout(cx.button_layout()), false)
    }

    /// Canto de cima do painel da direita: o recolher (Ctrl+J; na gaveta, o de recolhê-la). Os
    /// botões da janela ficam sempre na última conversa (protótipo Linear, 25/11/2026).
    fn botoes_da_direita(&self, separar: bool, window: &Window, cx: &Context<Self>) -> Div {
        let _ = separar;
        if self.gaveta != Some(Gaveta::Direita) {
            return sem_arrastar().flex_none().child(
                botao_icone("recolher-painel", Lucide::PanelRightClose, tr!("Fechar o painel"), TamanhoBotao::Linha, window, cx)
                    .tooltip_with_action(tr!("Fechar o painel"), &AlternarPainel, None)
                    .on_click(cx.listener(|this, _, window, cx| this.alternar_painel(window, cx))),
            );
        }
        sem_arrastar().flex_none().child(
            botao_icone("recolher-gaveta", Lucide::PanelRightClose, tr!("Recolher o painel"), TamanhoBotao::Linha, window, cx)
                .tooltip_with_action(tr!("Recolher o painel"), &FecharGaveta, Some("Gaveta"))
                .on_click(cx.listener(|this, _, window, cx| this.fechar_gaveta(window, cx))),
        )
    }

    /// O painel da direita foi pedido e tem o que mostrar: a aba do chat ("Detalhes" ou o PR)
    /// pede um chat selecionado; a do arquivo, o arquivo aberto (as outras abas vêm junto).
    fn direita_pedida(&self) -> bool {
        self.painel
            && match self.aba_direita {
                abas_direita::AbaDireita::Arquivo(_) => self.arquivo_aberto.is_some() || self.selecionado.is_some(),
                abas_direita::AbaDireita::Arquivos => true,
                abas_direita::AbaDireita::Navegador => self.navegador_no_painel,
                abas_direita::AbaDireita::Chat => {
                    self.selecionado.is_some() || self.arquivo_aberto.is_some()
                }
            }
    }

    /// O painel da direita está na tela, ao lado das conversas (fora da gaveta).
    pub(super) fn direita_visivel(&self) -> bool {
        self.orcamento.direita == Direita::Ancorada
    }

    /// A gaveta aberta por cima das conversas: um fundo que a fecha no clique e, na borda, a
    /// lista ou o painel da direita, quase opacos para o texto de baixo não aparecer.
    fn gaveta_por_cima(
        &mut self,
        motor: &Entity<Motor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let gaveta = self.gaveta?;
        let (largura, minima, conteudo) = match gaveta {
            Gaveta::Lista => {
                let lista = AnyView::from(self.vista_da_lista.clone()).cached(StyleRefinement::default().size_full());
                (self.larguras.lista, FAIXA_LISTA.0, div().size_full().child(lista).into_any_element())
            }
            // A aba da direita escolhe o conteúdo (o arquivo, o PR ou "Detalhes"), na gaveta também.
            Gaveta::Direita => {
                let com_arquivo = matches!(self.aba_visivel(motor.read(cx)), abas_direita::AbaDireita::Arquivo(_) | abas_direita::AbaDireita::Navegador);
                let (largura, minima) =
                    if com_arquivo { (self.larguras.arquivo, FAIXA_ARQUIVO.0) } else { (self.larguras.direita, FAIXA_DIREITA.0) };
                (largura, minima, self.conteudo_da_direita(motor, window, cx))
            }
        };
        let largura = px(largura_da_gaveta(largura, minima, &self.orcamento));
        // Entra deslizando 24 px da borda, com o véu em fade junto (uma vez por abertura).
        let t = movimento::abertura(("gaveta", self.geracao_gaveta as usize), window, cx);
        let de = match gaveta {
            Gaveta::Lista => movimento::De::Esquerda,
            Gaveta::Direita => movimento::De::Direita,
        };
        Some(
            div()
                .absolute()
                .inset_0()
                .child(
                    div()
                        .id("fundo-gaveta")
                        .absolute()
                        .inset_0()
                        // Cobre a janela inteira, sem curva: com a lista ancorada, entra também pela
                        // margem da esquerda (a lista não tem cartão para uma curva casar; com
                        // o véu só nas partes sobrava uma faixa clara e um retângulo redondo).
                        .when(self.orcamento.lista, |s| s.left(-crate::tema::margem_da_janela()))
                        .bg(Cores::veu().opacity(0.5 * t))
                        .occlude()
                        .on_any_mouse_down(
                            cx.listener(|this, _, window, cx| this.fechar_gaveta(window, cx)),
                        ),
                )
                .child(
                    div()
                        .id("gaveta")
                        .key_context("Gaveta")
                        .track_focus(&self.foco_gaveta)
                        .on_action(cx.listener(|this, _: &FecharGaveta, window, cx| {
                            this.fechar_gaveta(window, cx)
                        }))
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .map(|s| match gaveta {
                            Gaveta::Lista => s.left_0(),
                            Gaveta::Direita => s.right_0(),
                        })
                        .w(largura)
                        .flutuante(cx)
                        // Encosta no topo e embaixo da janela: sem a luz de 1 px no topo nem a
                        // sombra de 1 px na base do popover.
                        .shadow(crate::tema::sombra_da_gaveta())
                        .bg(Cores::gaveta())
                        // Curva só no lado solto: a gaveta encosta na beirada da janela (a da lista
                        // na esquerda, que fica sem margem com a lista recolhida; a da direita na
                        // direita).
                        .rounded(crate::tema::raio_da_peca())
                        .map(|s| {
                            let reto = px(0.);
                            match gaveta {
                                Gaveta::Lista => s.rounded_l(reto),
                                Gaveta::Direita => s.rounded_r(reto),
                            }
                        })
                        .occlude()
                        .map(|s| movimento::deslizar_gaveta(s, de, t))
                        .child(conteudo),
                ),
        )
    }
}

impl Render for Janela {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        // Tudo o que a Janela desenha mora na vista da casca (ver `vista_mensagens::VistaDaCasca`).
        AnyView::from(self.casca.clone())
    }
}

impl Janela {
    /// A janela inteira, montada pela vista da casca a cada desenho.
    pub(super) fn montar_casca(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let inicio = std::time::Instant::now();
        let janela = self.montar_janela(window, cx);
        medir_montagem(inicio.elapsed());
        if !medindo_quadros() {
            return janela;
        }
        // Com o `VITRAL_QUADROS`, uma caixa em volta da janela anota quando o layout da árvore
        // inteira acabou (o prepaint dela vem depois do dos filhos) e quando a pintura acabou (a
        // tela dela é o último filho a pintar).
        use gpui_kit::component::ElementExt as _;
        div()
            .size_full()
            .child(janela)
            .on_prepaint(move |_, _, _| medir_etapa(&LAYOUT_TOTAL, inicio.elapsed()))
            .child(canvas(|_, _, _| (), move |_, _, _, _| medir_etapa(&PINTURA_TOTAL, inicio.elapsed())).absolute().size_0())
            .into_any_element()
    }

    /// Redesenha a casca sem avisar a Janela: para o que muda só fora das mensagens e da lista
    /// (o texto da caixa de mensagem). As vistas em cache ficam como estão.
    pub(super) fn redesenhar_a_casca(&self, cx: &mut Context<Self>) {
        self.casca.update(cx, |_, cx| cx.notify());
    }

    /// A árvore da janela inteira (o `render`, que só mede quanto ela leva para o `VITRAL_QUADROS`).
    fn montar_janela(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        contar_quadro();
        // O Ctrl solto com a janela fora do caminho do evento (um diálogo com o foco, a janela
        // desativada) não avisa: sem o Ctrl de fato apertado, o relógio dos números zera.
        if !window.modifiers().control {
            self.ctrl_desde = None;
        }
        // O sumário diz se foi desenhado neste desenho (`secao_do_sumario`).
        self.sumario.desenhado = false;
        if let Some(motor) = &self.motor {
            crate::tema::definir_transparencia(motor.read(cx).config.transparencia);
            crate::tema::definir_letra_da_conversa(motor.read(cx).config.letra_da_conversa);
            // As escolhas que mudam o desenho (a largura da conversa, a hora, o que vem aberto): as
            // vistas em cache se refazem.
            if crate::escolhas::aplicar(&motor.read(cx).config) {
                cx.defer(|cx| cx.refresh_windows());
            }
            // Os atalhos trocados: o keymap se refaz fora do desenho, que o consulta.
            if atalhos::mudaram(&motor.read(cx).config) {
                let config = motor.read(cx).config.clone();
                cx.defer(move |cx| atalhos::aplicar(&config, cx));
            }
            // A língua da interface: trocada, todas as vistas se refazem (as em cache também).
            if crate::i18n::definir(crate::i18n::da_configuracao(&motor.read(cx).config.lingua)) {
                cx.defer(|cx| cx.refresh_windows());
            }
            // As cores da Aparência: este desenho já sai com elas; o tema do kit (menus, campos) e
            // as vistas guardadas (a lista, as mensagens) acompanham no seguinte.
            if crate::tema::definir_paleta(&motor.read(cx).config.paleta) {
                cx.defer(|cx| {
                    crate::tema::reaplicar_cores(cx);
                    cx.refresh_windows();
                });
            }
        }
        // O desfoque do sistema acompanha o nível (sem desfoque no Opaco).
        crate::acompanhar_o_fundo(window, crate::tema::transparencia());
        // A chapa de metal atrás de tudo: corre quando um chat dos painéis abertos está
        // trabalhando (o que roda em segundo plano não a acelera).
        let trabalhando = self.motor.as_ref().is_some_and(|motor| {
            let motor = motor.read(cx);
            self.paineis.iter().filter_map(|p| p.chat.as_deref()).any(|chat| motor.execucao(chat).rodando())
        });
        // Nas boas-vindas o metal é o fundo da tela, à vista e andando (dono, 13/11/2026: "faz o
        // shader ficar no fundo"): ele corre como se um chat trabalhasse, e o véu é mais leve.
        let boas_vindas = self.em_boas_vindas();
        // Numa vista própria: a batida do metal (12 por segundo com um chat trabalhando) redesenha
        // só ela, e não avisa a Janela (que avisaria as mensagens; ver `vista_mensagens`).
        componentes::vista_viva::novo_quadro(cx);
        // A camada das animações (`vista_viva::CamadaViva`) fica desligada com a gaveta aberta: ela
        // desenharia as animações de baixo por cima da gaveta. Trocou: a janela se refaz inteira,
        // para os lugares das animações virarem vistas no lugar (ou o contrário).
        if componentes::vista_viva::ligar_camada(self.gaveta.is_none(), cx) {
            window.refresh();
        }
        let vivo = trabalhando || boas_vindas;
        // O fundo animado da Aparência (Smoke ou Mesh drift) cobre a chapa, nas cores do tema ou
        // nas da receita. Anda junto com ela: só com um chat à vista trabalhando (a política do
        // metal; o protótipo anda sempre).
        let fundo_vivo = self.motor.as_ref().and_then(|motor| {
            use crate::paleta::{CoresDoFundo, FundoVivo};
            use componentes::fundo_vivo::{CORES_DO_SMOKE, MESH, SMOKE};
            let paleta = &motor.read(cx).config.paleta;
            let receita = match paleta.fundo_vivo {
                FundoVivo::Smoke => SMOKE,
                FundoVivo::Mesh => MESH,
                FundoVivo::Desligado => return None,
            };
            // Só o Smoke tem cores próprias na receita; o Mesh do protótipo segue sempre o tema.
            let da_receita = paleta.cores_do_fundo == CoresDoFundo::Receita && paleta.fundo_vivo == FundoVivo::Smoke;
            Some((receita, if da_receita { CORES_DO_SMOKE } else { paleta.cores_do_tema_no_fundo() }))
        });
        let com_fundo_vivo = fundo_vivo.is_some();
        let chapa = componentes::vista_viva::em_vista_propria(
            "chapa-da-janela".into(),
            StyleRefinement::default().size_full(),
            u64::from(vivo) ^ metal::assinatura_do_vivo(&fundo_vivo).wrapping_shl(1),
            cx,
            move |window, cx| metal::fundo(vivo, Corners::default(), fundo_vivo, window, cx).into_any_element(),
        );
        let tema = cx.theme();
        let mut base = div()
            .size_full()
            .font_family(tema.font_family.clone())
            .text_color(tema.foreground)
            // A base é meio transparente e fosca (dono, 13/11/2026): o metal perde opacidade e o
            // véu deixa passar o resto, então o que está atrás da janela aparece. Quanto, é a
            // escolha "Transparência" das Configurações (`tema::NIVEIS_DE_TRANSPARENCIA`).
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .opacity(if boas_vindas { 1. } else { crate::tema::opacidade_do_metal() })
                    .child(chapa),
            )
            // O véu da base: a janela inteira é uma camada só (a lista mora direto nela, junto
            // com a borda), e os cartões flutuam por cima.
            // Com o fundo animado, a lista fica sem véu: o fundo é ele (no protótipo, a lista e a
            // janela ficam transparentes por cima dele). Sem, no Opaco, a cor da lista é chapada.
            .when(!com_fundo_vivo, |base| {
                base.child(div().absolute().top_0().left_0().size_full().bg(if boas_vindas {
                    Cores::vidro_leitura().opacity(0.52)
                } else if crate::tema::transparencia() == 0 {
                    Cores::vidro()
                } else {
                    Cores::vidro_leitura()
                }))
            })
            // O grão que faz o transparente ler como fosco; no opaco não há o que foscar.
            .when(crate::tema::transparencia() > 0, |base| base.child(metal::fosco(Corners::default())))
            .child(zoom::captura_roda())
            .children(zoom::pilula(cx))
            // A seleção de texto fica no painel em que o clique caiu (`conversa::aplicar_escopo_do_clique`).
            .capture_any_mouse_down(|_, _, _| conversa::clique_comecou())
            .on_any_mouse_down(conversa::aplicar_escopo_do_clique);
        base.text_style().font_fallbacks =
            Some(FontFallbacks::from_fonts(crate::tema::FONTES_DE_RESERVA.map(String::from).to_vec()));
        // No Wayland, o ponteiro que sai da janela não mexe na posição guardada, e o hover do
        // último lugar (dicas, botões de hover) ficava preso: uma camada por cima tira o hover.
        // Fica fora durante um arrasto, para não tapar a soltura de arquivos de fora. No Windows o
        // problema não existe, e a camada atrapalharia: passar da área do cliente para a faixa de
        // arrastar (que lá é a barra de título do sistema) conta como sair da janela por um instante,
        // e com a camada por cima a faixa deixaria de ser faixa.
        let fora = (cfg!(not(windows)) && !window.is_window_hovered() && !cx.has_active_drag())
            .then(|| div().id("ponteiro-fora").absolute().inset_0().occlude());
        let Some(motor) = self.motor.clone() else {
            return base.children(fora).into_any_element();
        };
        if let Some(leitura) = motor.read(cx).somente_leitura().cloned() {
            return base.child(self.tela_de_recuperacao(leitura, cx)).children(fora).into_any_element();
        }
        // A primeira abertura: a apresentação, a pasta de trabalho e as preferências.
        if self.em_boas_vindas() {
            return base.child(self.tela_de_boas_vindas(window, cx)).children(fora).into_any_element();
        }
        // As conversas dos painéis abertos: o texto parcial das outras não redesenha a janela.
        let visiveis: HashSet<String> = self.paineis.iter().filter_map(|p| p.chat.clone()).collect();
        if motor.read(cx).visiveis != visiveis {
            motor.update(cx, |m, _| m.visiveis = visiveis);
        }
        // O "/" de um chat que ainda não rodou turno aqui: pergunta ao Claude Code, uma vez por
        // pasta e em segundo plano, quais comandos e skills ele oferece nela.
        let sem_comandos: Vec<PathBuf> = {
            let m = motor.read(cx);
            self.paineis
                .iter()
                .filter_map(|p| m.chat(p.chat.as_deref()?))
                // Sem conferir a pasta aqui (seria uma ida ao disco por painel a cada quadro):
                // a pergunta confere, uma vez por validade. Vale também para o chat que já
                // rodou turno: a lista da sessão só tem os nomes, e o menu "/" mostra a
                // descrição, a dica, a origem e o arquivo de cada skill.
                .filter(|c| c.agente == crate::modelo::Agente::Claude)
                .map(|c| c.cwd.clone())
                .collect()
        };
        for pasta in sem_comandos {
            if crate::claude::falta_perguntar_comandos(&pasta) {
                cx.spawn(async move |this, cx| {
                    let achou = cx.background_spawn(async move { crate::claude::atualizar_comandos_da_pasta(&pasta) }).await;
                    if achou {
                        let _ = this.update(cx, |_, cx| cx.notify());
                    }
                })
                .detach();
            }
        }
        // O esforço que o automático usa em cada chat à vista: pergunta ao Claude Code, uma vez
        // por conta e modelo e em segundo plano (o seletor de esforço mostra qual é).
        let sem_esforco: Vec<(Option<PathBuf>, String)> = {
            let m = motor.read(cx);
            self.paineis
                .iter()
                .filter_map(|p| m.chat(p.chat.as_deref()?))
                .filter(|c| c.esforco.is_none())
                .filter_map(|c| m.chave_do_esforco(c))
                .collect()
        };
        for (conta, modelo) in sem_esforco {
            if crate::claude::falta_perguntar_esforco(conta.as_deref(), &modelo) {
                let pasta = motor.read(cx).pasta_das_perguntas();
                cx.spawn(async move |this, cx| {
                    let soube = cx
                        .background_spawn(async move { crate::claude::atualizar_esforco_padrao(&pasta, conta.as_deref(), &modelo) })
                        .await;
                    if soube {
                        let _ = this.update(cx, |_, cx| cx.notify());
                    }
                })
                .detach();
            }
        }
        // O texto selecionado na janela, guardado a cada desenho: o clique no "Responder a este
        // trecho" desfaz a seleção antes de chegar ao botão, e o que vale é o que estava marcado.
        self.selecionando = gpui_kit::base::TextSelection::has_selection(window, cx);
        self.trecho = self
            .selecionando
            .then(|| gpui_kit::base::TextSelection::selected_text(window, cx))
            .filter(|t| !t.trim().is_empty());
        // Antes da lista, para ela já mostrar como lida a conversa que voltou ao fim.
        self.acompanhar_rolagem(cx);
        // As abas de cada painel acompanham o chat à vista (e perdem os chats que sumiram).
        {
            let motor = motor.clone();
            let motor = motor.read(cx);
            self.acertar_abas(motor);
        }
        self.soltar_subconversas(cx);
        // A conversa selecionada pode ter sumido (ex.: troca de pasta).
        if let Some(id) = &self.selecionado
            && motor.read(cx).chat(id).is_none()
        {
            self.selecionado = None;
        }
        // Com as abas acertadas: o que mudou no arranjo da janela fica marcado para gravar.
        self.lembrar_arranjo(window, cx);
        // Um anexo ou uma citação que entrou ou saiu também é rascunho (item 1.4).
        let anexos = (
            self.anexos.values().map(Vec::len).sum::<usize>(),
            self.anexos.len(),
            self.citacoes.values().map(String::len).sum::<usize>(),
            self.citacoes.len(),
        );
        if anexos != self.assinatura_dos_anexos {
            self.assinatura_dos_anexos = anexos;
            if self.arranjo_ligado {
                self.agendar_gravacao(cx);
            }
        }
        // Faixas de soltura só valem durante um arrasto (o sistema não avisa quando ele sai).
        if !cx.has_active_drag() {
            self.alvo_arrasto = None;
            self.arquivos_sobre = None;
            self.arrastando_aba = None;
        }
        // O estado de cada pergunta com opções esperando resposta.
        let perguntas: Vec<(String, usize)> = motor
            .read(cx)
            .permissoes
            .iter()
            .filter(|p| p.ferramenta == "AskUserQuestion")
            .map(|p| (p.id.clone(), pergunta::perguntas_de(&p.entrada).len()))
            .collect();
        if !perguntas.is_empty() || !self.perguntas.is_empty() {
            self.acertar_perguntas(perguntas, window, cx);
        }
        // Com as Ideias no lugar das conversas, a fileira é uma peça só, sem a direita.
        let (pecas, direita) = if self.quadro.is_some() || self.time.is_some() { (1, false) } else { (self.paineis.len(), self.direita_pedida()) };
        self.orcamento = orcamento_da_janela(window, pecas, self.lista, direita);
        // A lista saindo ou voltando (ver `Recolhe`).
        let passo = self.recolhe.passo(if self.orcamento.lista { 1. } else { 0. }, cx.background_executor().now());
        self.acompanhar_recolhe(passo, window, cx);
        // A barra de baixo: parada, fica no fluxo, embaixo da fileira. Deslizando, anda numa vista
        // própria, no relógio da lista: saindo, por cima da fileira (que já tem a altura inteira),
        // numa chapa opaca; voltando, dentro do lugar dela no fluxo, que já está guardado.
        let barra_de_baixo: Option<AnyElement> = match self.recolhe.fase {
            FaseDoRecolhe::Desliza { saindo, inicio } => {
                let da_barra = self.vista_da_barra.clone();
                let desliza = componentes::vista_viva::em_vista_propria(
                    "recolhe-barra".to_string(),
                    StyleRefinement::default().size_full(),
                    self.recolhe.geracao,
                    cx,
                    move |window, cx| {
                        let t = Recolhe::a_vista(saindo, inicio, window, cx);
                        let vista = AnyView::from(da_barra.clone()).cached(StyleRefinement::default().w_full().h(crate::tema::r(34.)).flex_none());
                        let chapa = div().absolute().left_0().right_0().top(crate::tema::r(34. * (1. - t))).h(crate::tema::r(34.)).when(saindo, |d| d.bg(Cores::gaveta()));
                        div().relative().size_full().overflow_hidden().child(chapa.child(vista)).into_any_element()
                    },
                );
                let lugar = div().h(crate::tema::r(34.)).child(desliza);
                Some(if saindo { lugar.absolute().left_0().right_0().bottom_0().into_any_element() } else { lugar.w_full().flex_none().into_any_element() })
            }
            FaseDoRecolhe::Parado if self.lista => Some(
                div()
                    .w_full()
                    .flex_none()
                    .child(AnyView::from(self.vista_da_barra.clone()).cached(StyleRefinement::default().w_full().h(crate::tema::r(34.)).flex_none()))
                    .into_any_element(),
            ),
            FaseDoRecolhe::Parado => None,
        };
        // A lista saiu de vista (um painel novo a empurrou, Ctrl+B, a janela estreitou) com o foco
        // nela: o foco vai para a caixa do painel ativo. Sem isso o foco ficava num elemento fora
        // da árvore e nenhuma tecla chegava às ações da janela até um clique (teste de
        // usabilidade, 16/11/2026).
        if !self.orcamento.lista
            && self.gaveta != Some(Gaveta::Lista)
            && (self.foco_lista.is_focused(window) || self.busca.read(cx).focus_handle(cx).is_focused(window))
        {
            cx.defer_in(window, |this, window, cx| this.focar_composer(window, cx));
        }
        // O mesmo com o arquivo da direita: fechado ou escondido com o foco nele (ou na busca dele).
        let arquivo_a_vista = self.arquivo_aberto.is_some()
            && matches!(self.aba_visivel(motor.read(cx)), abas_direita::AbaDireita::Arquivo(_))
            && (self.direita_visivel() || self.gaveta == Some(Gaveta::Direita));
        if !arquivo_a_vista && self.foco_no_arquivo(window, cx) {
            cx.defer_in(window, |this, window, cx| this.focar_composer(window, cx));
        }
        // A gaveta fecha quando a parte volta a caber ao lado (ou some) e durante um arrasto,
        // em que ela cobriria as zonas de soltura.
        let fecha_gaveta = self.gaveta.is_some_and(|g| gaveta_fecha_sozinha(g, &self.orcamento));
        if self.gaveta.is_some() && (fecha_gaveta || cx.has_active_drag()) {
            self.tirar_gaveta(window, cx);
        }
        let gaveta = self.gaveta_por_cima(&motor, window, cx);
        let janela = base
            .key_context("Vitral")
            .track_focus(&self.foco)
            // Digitar com o foco fora de campo escreve na caixa do painel ativo (item 1.1).
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| this.tecla_na_janela(ev, window, cx)))
            .on_modifiers_changed(cx.listener(|this, ev: &ModifiersChangedEvent, window, cx| {
                this.ctrl_mudou(ev.modifiers.control, cx);
                this.modificadores_mudaram(ev.modifiers, window, cx);
            }))
            // Uma tecla ou um clique com o Ctrl+Alt apertado é outro atalho: o modo foco desarma.
            .capture_key_down(cx.listener(|this, _: &KeyDownEvent, _, _| this.foco_armado = false))
            .capture_any_mouse_down(cx.listener(|this, _: &MouseDownEvent, _, _| this.foco_armado = false))
            .on_action(cx.listener(|this, _: &NovaConversa, window, cx| this.novo_chat_direto(window, cx)))
            // O Ctrl+K seleciona o termo anterior: o que se digita troca a busca, em vez de se
            // somar a ela ("WMSPesagem"). O Esc da lista, que também foca a busca, não seleciona.
            .on_action(cx.listener(|this, _: &Buscar, window, cx| {
                this.focar_busca(window, cx);
                this.busca.update(cx, |b, cx| b.select_all(window, cx));
            }))
            // Ctrl+F e F3: buscar dentro da conversa aberta. O `Search` é o que o campo do kit
            // liga ao Ctrl+F; sem atender aqui, o Ctrl+F na caixa de mensagem se perderia.
            // Com o arquivo aberto na gaveta, por cima das conversas, o Ctrl+F é dele.
            .on_action(cx.listener(|this, _: &busca_conversa::BuscarNaConversa, window, cx| {
                if this.arquivo_na_gaveta(cx) {
                    this.abrir_busca_no_arquivo(window, cx)
                } else {
                    this.abrir_busca_na_conversa(window, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &gpui_kit::component::input::Search, window, cx| {
                this.abrir_busca_na_conversa(window, cx)
            }))
            // Pela paleta de comandos (a tecla, com o foco no arquivo, é atendida no painel dele).
            .on_action(cx.listener(|this, _: &painel_arquivo::BuscarNoArquivo, window, cx| this.abrir_busca_no_arquivo(window, cx)))
            .on_action(cx.listener(|this, _: &busca_conversa::AchadoSeguinte, _, cx| this.andar_na_busca(1, cx)))
            .on_action(cx.listener(|this, _: &busca_conversa::AchadoAnterior, _, cx| this.andar_na_busca(-1, cx)))
            // Esc com o foco fora da caixa (um clique na conversa leva o foco para cá): para o
            // turno do painel ativo, como a linha de estado promete. A caixa, a gaveta, a busca
            // e os diálogos têm o Esc deles antes deste (teste de usabilidade, 16/11/2026).
            .on_action(cx.listener(|this, _: &composer::PararTurno, window, cx| this.esc_na_janela(window, cx)))
            .on_action(cx.listener(|this, _: &AbrirMenuDoPainel, _, cx| {
                if let Some(id) = this.paineis.get(this.ativo).filter(|_| !this.tela_na_frente()).map(|p| p.id) {
                    this.abrir_menu_do_painel(id, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &AlternarPainel, window, cx| {
                this.alternar_painel(window, cx)
            }))
            .on_action(cx.listener(|this, _: &AlternarLista, window, cx| {
                this.alternar_lista(window, cx)
            }))
            .on_action(cx.listener(|this, _: &AlternarFoco, window, cx| this.alternar_foco(window, cx)))
            .on_action(cx.listener(|this, _: &IrParaPainel1, window, cx| this.focar_painel(0, window, cx)))
            .on_action(cx.listener(|this, _: &IrParaPainel2, window, cx| this.focar_painel(1, window, cx)))
            .on_action(cx.listener(|this, _: &IrParaPainel3, window, cx| this.focar_painel(2, window, cx)))
            .on_action(cx.listener(|this, _: &IrParaPainel4, window, cx| this.focar_painel(3, window, cx)))
            // Cada ação chama o método do módulo dono da tela.
            .on_action(cx.listener(|this, _: &AbrirMenuVitral, _, cx| this.abrir_menu_vitral(cx)))
            .on_action(cx.listener(|this, _: &AbrirConfiguracoes, window, cx| {
                this.abrir_configuracoes(window, cx)
            }))
            .on_action(cx.listener(|this, _: &ProximaPendencia, window, cx| this.proxima_pendencia(window, cx)))
            .on_action(cx.listener(|this, _: &PendenciaAnterior, window, cx| this.andar_nas_pendencias(-1, window, cx)))
            .on_action(cx.listener(|this, _: &FecharPainel, window, cx| this.fechar_painel_ativo(window, cx)))
            .on_action(cx.listener(|this, _: &PainelAnterior, window, cx| this.painel_vizinho(-1, window, cx)))
            .on_action(cx.listener(|this, _: &PainelSeguinte, window, cx| this.painel_vizinho(1, window, cx)))
            .on_action(cx.listener(|this, _: &MensagemAnterior, _, cx| this.pular_mensagem(-1, cx)))
            .on_action(cx.listener(|this, _: &MensagemSeguinte, _, cx| this.pular_mensagem(1, cx)))
            .on_action(cx.listener(|this, _: &PaginaAcima, _, cx| this.rolar_pagina(-1, cx)))
            .on_action(cx.listener(|this, _: &PaginaAbaixo, _, cx| this.rolar_pagina(1, cx)))
            .on_action(cx.listener(|this, _: &MaximizarPainel, _, cx| this.alternar_maximizado_ativo(cx)))
            .on_action(cx.listener(|this, _: &MoverAbaEsquerda, window, cx| this.mover_aba_do_ativo(paineis::Lado::Esquerda, false, window, cx)))
            .on_action(cx.listener(|this, _: &MoverAbaDireita, window, cx| this.mover_aba_do_ativo(paineis::Lado::Direita, false, window, cx)))
            .on_action(cx.listener(|this, _: &DividirAbaEsquerda, window, cx| this.mover_aba_do_ativo(paineis::Lado::Esquerda, true, window, cx)))
            .on_action(cx.listener(|this, _: &DividirAbaDireita, window, cx| this.mover_aba_do_ativo(paineis::Lado::Direita, true, window, cx)))
            .on_action(cx.listener(|this, _: &ArquivarChatAtivo, window, cx| this.arquivar_chat_ativo(window, cx)))
            .on_action(cx.listener(|this, _: &DesfazerArquivar, window, cx| this.desfazer_arquivar(window, cx)))
            .on_action(cx.listener(|this, _: &MoverPainelEsquerda, _, cx| this.mover_painel(-1, cx)))
            .on_action(cx.listener(|this, _: &MoverPainelDireita, _, cx| this.mover_painel(1, cx)))
            .on_action(cx.listener(|this, _: &composer::AbrirModelo, window, cx| {
                this.alternar_pop(composer::PopCaixa::Modelo, window, cx)
            }))
            .on_action(cx.listener(|this, _: &composer::AbrirEsforco, window, cx| {
                this.alternar_pop(composer::PopCaixa::Esforco, window, cx)
            }))
            .on_action(cx.listener(|this, _: &IrAoFim, _, cx| this.ir_ao_fim_ativo(cx)))
            .on_action(cx.listener(|this, _: &AbaSeguinte, window, cx| this.andar_nas_abas(1, window, cx)))
            .on_action(cx.listener(|this, _: &AbaAnterior, window, cx| this.andar_nas_abas(-1, window, cx)))
            .on_action(cx.listener(|this, _: &ReabrirAba, window, cx| this.reabrir_aba(window, cx)))
            .on_action(cx.listener(|this, _: &CopiarUltimaResposta, window, cx| this.copiar_ultima_resposta(window, cx)))
            .on_action(cx.listener(|this, _: &AbrirQuadroDeIdeias, window, cx| this.abrir_quadro_de_ideias(window, cx)))
            .on_action(cx.listener(|this, _: &AbrirNavegador, window, cx| this.abrir_navegador(window, cx)))
            .on_action(cx.listener(|this, _: &enviadas::BuscarEnviadas, window, cx| this.buscar_enviadas(window, cx)))
            .on_action(cx.listener(|this, _: &paleta::AbrirPaleta, window, cx| this.abrir_paleta(window, cx)))
            .on_action(cx.listener(|this, _: &paleta::AbrirArquivoPeloNome, window, cx| this.abrir_arquivo_pelo_nome(window, cx)))
            .on_action(cx.listener(|this, _: &arranjo::salvos::ArranjoSeguinte, window, cx| this.andar_nos_arranjos(1, window, cx)))
            .on_action(cx.listener(|this, _: &arranjo::salvos::ArranjoAnterior, window, cx| this.andar_nos_arranjos(-1, window, cx)))
            .on_action(cx.listener(|this, _: &arranjo::salvos::SalvarArranjo, window, cx| this.dialogo_salvar_arranjo(window, cx)))
            .on_action(cx.listener(|this, _: &AbrirAtalhos, window, cx| {
                this.foco_antes_do_dialogo(window, cx);
                atalhos::abrir(window, cx);
            }))
            .on_action(cx.listener(|this, acao: &links_arquivo::AbrirLinkVitral, window, cx| this.abrir_link_vitral(&acao.0, window, cx)))
            .on_action(cx.listener(|this, acao: &links_arquivo::AbrirLinkDaWeb, window, cx| this.abrir_link_da_web(acao, window, cx)))
            .on_action(cx.listener(|this, acao: &edicao::AbrirEdicao, window, cx| this.abrir_edicao(acao, window, cx)))
            .child(
                v_flex()
                    .size_full()
                    .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    // Margem só à esquerda, e só com a lista ancorada: a fileira das conversas
                    // encosta no topo, na direita e embaixo da janela, e sem a lista também na
                    // esquerda (dono, 16/11/2026: "não tenha em cima, na direita e no meio dos
                    // chats", "sem embaixo também" e "sem a lista, sem a da esquerda também").
                    .when(self.orcamento.lista, |d| d.pl(crate::tema::margem_da_janela()))
                    .items_start()
                    // O trilho virou a fileira de cima da lista: a coluna de ícones à esquerda
                    // saiu, e Ctrl+B continua escondendo as duas coisas de uma vez.
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            // Dois cliques na divisória entre duas conversas deixam todas com a
                            // mesma largura. O ouvinte é da janela, na captura: a alça do kit
                            // fica por cima de tudo e não deixa o clique chegar a quem está em
                            // volta. O `canvas` só serve para saber onde as partes começam.
                            .child(
                                canvas(|_, _, _| {}, {
                                    let janela = cx.entity().downgrade();
                                    move |limites, _, window, _| {
                                        let (janela, origem) = (janela.clone(), limites.origin.x);
                                        window.on_mouse_event(move |evento: &MouseDownEvent, fase, window, cx| {
                                            // Só dentro da área das partes, e nunca com um diálogo
                                            // ou uma gaveta por cima (o clique duplo é deles).
                                            if fase != DispatchPhase::Capture
                                                || evento.button != MouseButton::Left
                                                || evento.click_count != 2
                                                || !limites.contains(&evento.position)
                                                || window.has_active_dialog(cx)
                                            {
                                                return;
                                            }
                                            let _ = janela.update(cx, |this, cx| {
                                                if this.gaveta.is_none()
                                                    && this.na_divisoria_de_conversas(evento.position.x - origem, cx)
                                                {
                                                    this.igualar_conversas(cx);
                                                    cx.stop_propagation();
                                                }
                                            });
                                        });
                                    }
                                })
                                .absolute()
                                .top_0()
                                .left_0()
                                .size_full(),
                            )
                            .child(self.partes(&motor, window, cx))
                            .children(gaveta),
                    ),
                    )
                    // Linear (25/11/2026): a barra de baixo da janela, com o logo, o uso, o contexto,
                    // a Revisão, as Arquivadas e os Avisos. Some junto com a lista (Ctrl+B).
                    .children(barra_de_baixo),
            )
            // As animações (o anel girando, os anéis da conversa, o contorno que respira na aba), por
            // cima da fileira, da lista e da barra, e embaixo do que flutua por cima delas.
            .child(componentes::vista_viva::CamadaViva)
            .children(self.faixa_de_gravacao(&motor, cx))
            // O navegador na janela inteira, como no OpenBot: por cima de tudo, até o "Voltar à conversa".
            .children(self.navegador_por_cima())
            // O uso do plano flutua no canto de cima, à direita, embaixo do × (dono, 16/11/2026), só
            // sem a barra de baixo, que já o mostra (Linear, 25/11/2026).
            .children(self.uso_no_canto(cx).filter(|_| !self.lista))
            // O arrasto no código do arquivo: a janela inteira escuta onde o botão solta (mesmo fora
            // da linha em que começou).
            .children(self.selecao_no_codigo.filter(|s| s.arrastando).map(|_| {
                let janela = cx.entity().downgrade();
                canvas(|_, _, _| {}, move |_, _, window, _| {
                    window.on_mouse_event(move |ev: &MouseUpEvent, fase, window, cx| {
                        if fase != DispatchPhase::Capture || ev.button != MouseButton::Left {
                            return;
                        }
                        let _ = janela.update(cx, |this, cx| this.soltou_no_codigo(ev.position, window, cx));
                    });
                })
                .absolute()
                .size_full()
            }))
            // A seleção na conversa: enquanto o botão está apertado, a janela inteira escuta onde
            // ele solta (mesmo fora do cartão), e a barra do trecho aparece embaixo desse ponto.
            .children(self.segurando_trecho.then(|| {
                let janela = cx.entity().downgrade();
                canvas(|_, _, _| {}, move |_, _, window, _| {
                    window.on_mouse_event(move |ev: &MouseUpEvent, fase, _, cx| {
                        if fase != DispatchPhase::Capture || ev.button != MouseButton::Left {
                            return;
                        }
                        let _ = janela.update(cx, |this, cx| {
                            this.segurando_trecho = false;
                            this.ponto_do_trecho = Some(ev.position);
                            cx.notify();
                        });
                    });
                })
                .absolute()
                .size_full()
            }))
            // O arrasto do trilho de uso: enquanto o botão está apertado, a janela inteira escuta o
            // ponteiro (na captura, para nenhum filho segurar o movimento) e o solta no fim.
            .children(self.arrasto_trilho.map(|_| {
                let janela = cx.entity().downgrade();
                canvas(|_, _, _| {}, move |_, _, window, _| {
                    let mover = janela.clone();
                    window.on_mouse_event(move |ev: &MouseMoveEvent, fase, window, cx| {
                        if fase != DispatchPhase::Capture {
                            return;
                        }
                        let tela = window.viewport_size();
                        let limiar = crate::tema::tam(window, 4.);
                        let _ = mover.update(cx, |this, cx| {
                            let Some(arrasto) = this.arrasto_trilho.as_mut() else { return };
                            let andou = ev.position - arrasto.ini;
                            // Só vira arrasto depois de 4 px (o do protótipo): antes disso, o
                            // soltar é um clique no agente.
                            if !arrasto.moveu && andou.x.abs().max(andou.y.abs()) < limiar {
                                return;
                            }
                            arrasto.moveu = true;
                            let novo = arrasto.base + andou;
                            this.deslocamento_trilho = point(
                                novo.x.clamp(-(tela.width - px(80.)), px(0.)),
                                novo.y.clamp(px(-40.), tela.height - px(200.)),
                            );
                            cx.notify();
                        });
                    });
                    let soltar = janela.clone();
                    window.on_mouse_event(move |_: &MouseUpEvent, fase, _, cx| {
                        if fase != DispatchPhase::Capture {
                            return;
                        }
                        let _ = soltar.update(cx, |this, cx| {
                            let Some(arrasto) = this.arrasto_trilho.take() else { return };
                            if arrasto.moveu {
                                let p = this.deslocamento_trilho;
                                gravar_interface("trilho", serde_json::json!([p.x.as_f32(), p.y.as_f32()]), cx);
                            } else if let Some(marca) = arrasto.agente {
                                this.clique_no_agente(marca);
                            }
                            cx.notify();
                        });
                    });
                })
                .absolute()
                .size_full()
            }))
            // Quem espera você, fora de vista: o aviso no canto de baixo (rodada de uso, item 3.1).
            .children(self.avisos_no_canto(window, cx))
            // A tela de boas-vindas que acabou de fechar some por cima do app.
            .when(self.saida_boas_vindas, |s| {
                s.child(movimento::sair(div().absolute().top_0().left_0().size_full().bg(Cores::vidro()), "bv-saida"))
            })
            .children(fora)
            .into_any_element();
        self.lembrar_ultimo_chat(cx);
        janela
    }
}

impl Janela {
    /// A faixa fixa de quando uma gravação falhou: nada novo começa até voltar a gravar (o motor
    /// tenta de novo sozinho). Sem ×: some quando gravar.
    fn faixa_de_gravacao(&self, motor: &Entity<Motor>, cx: &Context<Self>) -> Option<AnyElement> {
        let (erro, _) = motor.read(cx).falha_gravacao.clone()?;
        let texto = tr!("Não consigo gravar ({erro}). Confira o espaço em disco; nada novo começa até lá.", erro = erro);
        Some(
            div()
                .absolute()
                .top(esp::E8)
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .px(esp::E16)
                // Entra com fade e 6 px de cima (ela é absoluta: o deslize vai no de dentro).
                .child(movimento::entrar(div().child(componentes::Alerta::new(componentes::Tom::Erro, texto)), "entra-gravacao", movimento::De::Cima))
                .into_any_element(),
        )
    }

    /// Lista, conversas lado a lado e painel da direita, com divisórias que redimensionam. Só
    /// entram as partes que o orçamento deixou ancoradas; as outras vão para a gaveta.
    fn partes(
        &mut self,
        motor: &Entity<Motor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let voltou_do_quadro = self.voltou_do_quadro_em.is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(150));
        self.normalizar_maximizado();
        let ids: Vec<u64> = self.paineis.iter().map(|p| p.id).collect();
        let visiveis = paineis::paineis_a_mostrar(&ids, self.maximizado);
        // As Ideias, o time ou o navegador: um deles no lugar das conversas.
        let quadro: Option<AnyView> =
            self.quadro.clone().map(AnyView::from).or_else(|| self.time.clone().map(AnyView::from));
        let n = if quadro.is_some() { 1 } else { visiveis.len().max(1) };
        // A lista saindo ou voltando (ver `Recolhe`).
        let o = self.orcamento;
        let fase = self.recolhe.fase;
        let lista = o.lista;
        let painel = o.direita == Direita::Ancorada;
        // Com outra composição, outro zoom ou outra largura de janela, as divisórias recomeçam
        // das larguras guardadas, já na escala nova: nada pula, e o que foi arrastado a 100% fica
        // 1,5× a 150%. A largura entra porque o kit, sozinho, só reparte a diferença na proporção
        // do que já estava: na abertura o primeiro quadro sai na janela ainda não maximizada, com
        // as conversas presas no mínimo, e essa conta torta ficava (dono, 16/11/2026: "falta
        // lembrar como deixei quando fecho e abro"; a divisão de 455/280/420 voltava 432/324/399).
        let maximizado = self.maximizado.filter(|_| self.paineis.len() > 1);
        // Com um arquivo aberto à direita, a largura dela é a do arquivo (guardada à parte).
        let com_arquivo = painel && matches!(self.aba_visivel(motor.read(cx)), abas_direita::AbaDireita::Arquivo(_) | abas_direita::AbaDireita::Navegador);
        // As Ideias mudam quantas peças há: a chave muda com elas, e as larguras recomeçam.
        let pecas = if quadro.is_some() { usize::MAX } else { n };
        let chave = (pecas, painel, lista, (o.escala * 100.).round() as u32, o.util.round() as u32, maximizado, com_arquivo);
        if self.chave_partes != Some(chave) {
            self.chave_partes = Some(chave);
            self.estado_partes.update(cx, |estado, _| estado.clear());
        }
        let mut larguras = self.larguras.em_px_com(&o, n, com_arquivo);
        // A largura da lista inteira: a de agora ou, sem ela na fileira, a da última vez em que
        // esteve (na falta, a guardada nas larguras).
        if let Some(l) = larguras.lista {
            self.lista_vista_px = l;
        } else if self.lista_vista_px <= 0. {
            self.lista_vista_px = (self.larguras.lista.max(LISTA_MINIMA) * o.escala).floor();
        }
        let lista_cheia = self.lista_vista_px;
        // Maximizada no jeito do VS Code: as outras estreitas, a escolhida com o resto. Isso não
        // vira arranjo guardado (o `on_resize` não grava com uma maximizada).
        let espremidas = maximizado.and_then(|m| visiveis.iter().position(|&ix| self.paineis[ix].id == m));
        if let Some(k) = espremidas {
            let total: f32 = larguras.conversas.iter().sum();
            larguras.conversas = paineis::larguras_maximizadas(total, n, k, paineis::LARGURA_ESPREMIDA * o.escala, o.min_conversa);
        }
        let antes = larguras.clone();
        let min_conversa = px(o.min_conversa);
        let u = |medida: f32| px(medida * o.escala);
        let janela = cx.entity().downgrade();
        // A fileira (as conversas e a direita) é um cartão só, como no Linear (25/11/2026): 8 de
        // margem em cima e à direita, e na esquerda e embaixo sem a lista e a barra de baixo. Entre
        // as peças não há vão, só a divisória de 1 px da própria peça (`aresta_encostada`).
        // O id muda com a composição, para o estado de dentro de cada parte não passar a outra.
        let id_do_grupo = if quadro.is_some() {
            format!("partes-quadro-{lista}")
        } else {
            format!("partes-{n}-{painel}-{lista}-{}", espremidas.map_or(-1, |k| k as i64))
        };
        let mut grupo = h_resizable(SharedString::from(id_do_grupo)).with_state(&self.estado_partes);
        // Com as Ideias, as larguras das conversas não estão à vista: nada se grava. Com a lista
        // andando, as larguras são as do caminho, não as suas.
        if quadro.is_none() && fase == FaseDoRecolhe::Parado {
            grupo = grupo.on_resize(move |estado, _, cx| {
                let tamanhos: Vec<f32> = estado.read(cx).sizes().iter().map(|t| t.as_f32()).collect();
                let _ = janela.update(cx, |this, _| {
                    if espremidas.is_none() {
                        this.larguras.guardar(&tamanhos, &antes, o.escala, com_arquivo)
                    }
                });
            });
        }
        if let Some(largura) = larguras.lista {
            grupo = grupo.child(
                // Voltando, o lugar dela fica vazio: quem se vê é a lista que desliza por cima.
                resizable_panel().size(px(largura)).size_range(u(LISTA_MINIMA)..px(o.max_lista)).fixed().child(
                    div()
                        .relative()
                        .size_full()
                        .when(fase == FaseDoRecolhe::Parado, |d| d.child(AnyView::from(self.vista_da_lista.clone()).cached(StyleRefinement::default().size_full()))),
                ),
            );
        }
        // A fileira no lugar de sempre; deslizando, com o véu e a lista por cima dela, numa vista
        // própria. O véu cobre o cartão da fileira: saindo (a fileira já sem a lista), 8 de margem
        // em volta; voltando, da beirada da lista até a barra de baixo. A lista desliza numa
        // chapa opaca quando sai (passa por cima do cartão) e solta quando volta (o lugar dela
        // está vazio). Em px inteiros, para a letra não tremer.
        let por_cima = match fase {
            FaseDoRecolhe::Parado => None,
            FaseDoRecolhe::Desliza { saindo, inicio } => {
                let da_lista = self.vista_da_lista.clone();
                Some(componentes::vista_viva::em_vista_propria(
                    "recolhe-fileira".to_string(),
                    StyleRefinement::default().size_full(),
                    self.recolhe.geracao,
                    cx,
                    move |window, cx| {
                        let t = Recolhe::a_vista(saindo, inicio, window, cx);
                        let fora = px((lista_cheia * (1. - t)).round());
                        let vista = AnyView::from(da_lista.clone()).cached(StyleRefinement::default().size_full());
                        div()
                            .relative()
                            .size_full()
                            .overflow_hidden()
                            .child(div().absolute().top_0().bottom_0().left(-fora).w(px(lista_cheia)).when(saindo, |d| d.bg(Cores::gaveta())).child(vista))
                            .into_any_element()
                    },
                ))
            }
        };
        let no_lugar = move |grupo: gpui_kit::component::resizable::ResizablePanelGroup| -> AnyElement {
            let Some(por_cima) = por_cima else {
                return grupo.into_any_element();
            };
            div()
                .relative()
                .size_full()
                .child(grupo)
                .child(div().absolute().top_0().left_0().size_full().child(por_cima))
                .into_any_element()
        };
        // A margem do cartão: sem a lista, 8 à esquerda e embaixo (deslizando, a fileira já é a
        // de sem a lista).
        let (folga_esquerda, folga_embaixo) = if lista { (0., 0.) } else { (1., 1.) };
        if let Some(quadro) = quadro {
            // As Ideias no lugar das conversas e da direita, num cartão só, como a fileira.
            let cartao = div()
                .size_full()
                .rounded(crate::tema::raio_da_peca())
                .bg(Cores::cartao())
                .when_some(crate::tema::bordas_finas(), |s, anel| s.shadow(vec![anel]))
                .overflow_hidden()
                .child(quadro);
            grupo = grupo.child(
                resizable_panel()
                    .size(px(larguras.conversas.iter().sum::<f32>()))
                    .child(div().size_full().relative().map(|d| margem_do_cartao(d, true, true, folga_esquerda, folga_embaixo)).child(cartao)),
            );
            self.direita_vista = None;
            return no_lugar(grupo);
        }
        if self.paineis.is_empty() {
            // A tela de começar também aceita uma conversa arrastada da lista.
            let conteudo = self.conversa(motor, None, window, cx).into_any_element();
            grupo = grupo.child(
                resizable_panel()
                    .size(px(larguras.conversas[0]))
                    .child(
                        div()
                            .size_full()
                            .relative()
                            .map(|d| margem_do_cartao(d, true, !painel, folga_esquerda, folga_embaixo))
                            .child(self.zona_de_soltura(0, conteudo, cx)),
                    ),
            );
        } else {
            for (k, &ix) in visiveis.iter().enumerate() {
                let id = self.paineis[ix].id;
                // O cartão é uma vista em cache (`vista_mensagens::VistaDoCartao`).
                let conteudo = AnyView::from(self.paineis[ix].cartao.clone()).cached(StyleRefinement::default().size_full()).into_any_element();
                // A estreita ao lado da maximizada tem a largura fixa.
                let faixa = match espremidas {
                    Some(m) if m != k => px(larguras.conversas[k])..px(larguras.conversas[k]),
                    _ => min_conversa.min(px(larguras.conversas[k]))..Pixels::MAX,
                };
                grupo = grupo.child(
                    resizable_panel().size(px(larguras.conversas[k])).size_range(faixa).child(
                        div()
                            .size_full()
                            .relative()
                            .map(|d| margem_do_cartao(d, k == 0, k + 1 == visiveis.len() && !painel, folga_esquerda, folga_embaixo))
                            .child(movimento::entrada_em(
                                ("coluna-volta", id as usize),
                                voltou_do_quadro,
                                movimento::De::Baixo,
                                movimento::SUBIR,
                                div().relative().size_full().child(self.zona_de_soltura(id, conteudo, cx)),
                            )),
                    ),
                );
            }
        }
        if painel {
            // Aberta (Ctrl+J) ou trocada entre o arquivo e os Detalhes, entra com fade, uma vez.
            // Cada arquivo é uma vista: trocar de um para outro também entra com o fade.
            let qual = match self.aba_visivel(motor.read(cx)) {
                abas_direita::AbaDireita::Arquivo(i) => format!("arquivo-{i}"),
                abas_direita::AbaDireita::Arquivos => "arquivos".to_string(),
                abas_direita::AbaDireita::Navegador => "navegador".to_string(),
                abas_direita::AbaDireita::Chat => "chat".to_string(),
            };
            let antes = self.direita_vista.replace(qual.clone());
            let nova = antes.as_deref() != Some(qual.as_str()) && (antes.is_some() || self.direita_ja_vista);
            self.direita_ja_vista = true;
            if nova {
                // Abriu ou trocou: a vista em cache se refaz e toca o fade (`direita_em_vista`).
                self.direita_nova = true;
                self.vista_da_direita.update(cx, |_, cx| cx.notify());
            }
            let conteudo = AnyView::from(self.vista_da_direita.clone()).cached(StyleRefinement::default().size_full());
            let (minima, maxima) = if com_arquivo { (FAIXA_ARQUIVO.0, o.max_arquivo) } else { (FAIXA_DIREITA.0, o.max_direita) };
            grupo = grupo.child(
                resizable_panel()
                    .size(px(larguras.direita.unwrap_or(maxima)))
                    .size_range(u(minima).min(px(maxima))..px(maxima))
                    .fixed()
                    .child(div().size_full().map(|d| margem_do_cartao(d, false, true, folga_esquerda, folga_embaixo)).child(conteudo)),
            );
        } else {
            self.direita_vista = None;
        }
        no_lugar(grupo)
    }
}

impl Janela {
    /// Se `x` (medido do começo das partes) cai numa divisória entre duas conversas lado a lado,
    /// com 6 px de folga.
    fn na_divisoria_de_conversas(&self, x: Pixels, cx: &Context<Self>) -> bool {
        let n = self.paineis.len();
        // Maximizado, só há um painel à vista: não há divisória.
        if n < 2 || self.maximizado.is_some() {
            return false;
        }
        let o = self.orcamento;
        let medidos: Vec<f32> = self.estado_partes.read(cx).sizes().iter().map(|t| t.as_f32()).collect();
        let larguras = self.larguras.em_px(&o, n);
        let antes = usize::from(o.lista);
        // As larguras de agora (as do arrasto, se houve) ou, sem medida, as guardadas.
        let (lista, conversas): (f32, Vec<f32>) = if medidos.len() >= antes + n {
            (medidos[..antes].iter().sum(), medidos[antes..antes + n].to_vec())
        } else {
            (larguras.lista.unwrap_or(0.), larguras.conversas.clone())
        };
        let mut borda = lista;
        conversas[..n - 1].iter().any(|largura| {
            borda += largura;
            (x.as_f32() - borda).abs() <= 6.
        })
    }

    /// As conversas lado a lado voltam a dividir o espaço por igual.
    fn igualar_conversas(&mut self, cx: &mut Context<Self>) {
        self.larguras.guardar_divisao(self.paineis.len(), None);
        // As divisórias recomeçam das larguras guardadas.
        self.chave_partes = None;
        cx.notify();
    }
}

/// Largura da gaveta, em px: a guardada no zoom atual, sem tapar a conversa inteira.
fn largura_da_gaveta(guardada: f32, minima: f32, o: &Orcamento) -> f32 {
    let u = |medida: f32| medida * o.escala;
    u(guardada).min(o.util - u(FRESTA_GAVETA)).max(u(minima)).floor()
}

/// Grava uma chave do interface.json em segundo plano (com fsync, fora da thread da janela).
pub(super) fn gravar_interface(chave: &'static str, valor: serde_json::Value, cx: &App) {
    cx.background_spawn(async move {
        zoom::gravar_na_interface(chave, valor);
    })
    .detach();
}

/// Contêiner para botões dentro de uma faixa arrastável: o clique neles não move a janela.
pub fn sem_arrastar() -> Div {
    div().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// Botões da direita do `button-layout`. Se o usuário pôs todos à esquerda, eles vêm para a
/// direita mesmo assim (o canto esquerdo é do trilho); sem configuração (e fora do Linux, onde o
/// GPUI não lê nenhuma), – □ ×, o mesmo do `WindowButtonLayout::linux_default`.
fn botoes_do_layout(layout: Option<WindowButtonLayout>) -> Vec<WindowButton> {
    let layout = layout.unwrap_or(WindowButtonLayout {
        left: [None; 3],
        right: [Some(WindowButton::Minimize), Some(WindowButton::Maximize), Some(WindowButton::Close)],
    });
    let direita: Vec<WindowButton> = layout.right.into_iter().flatten().collect();
    if direita.is_empty() {
        layout.left.into_iter().flatten().collect()
    } else {
        direita
    }
}

fn grupo_botoes_janela(botoes: Vec<WindowButton>, separar: bool) -> Div {
    // No Windows, os botões são áreas do sistema (`Min`, `Max`, `Close`): o clique vai para ele, que
    // minimiza, maximiza ou restaura e mostra o Snap Layouts no □; o × vira um WM_CLOSE, que passa
    // pela pergunta de `fechar.rs`. Por isso lá nada para o clique no caminho (o `sem_arrastar`
    // pararia, e o sistema nunca o veria), e cada botão tapa a faixa de baixo (`occlude`), senão a
    // área dela, que vem antes, ganharia.
    let grupo = if cfg!(windows) { div() } else { sem_arrastar() };
    grupo
        .flex()
        .flex_none()
        .items_center()
        .gap(esp::E2)
        // O traço fica a 4 do "+" do painel (o vão de 8 do cabeçalho menos 4) e a 4 do ×: com 4 + 8
        // de um lado e 8 do outro, o × parecia de outro lugar (dono, 17/11/2026: "ainda tá muito
        // grande o espaço").
        .when(separar && !botoes.is_empty(), |s| {
            s.ml(r(-4.)).child(div().w(px(1.)).h(r(16.)).mr(r(-4.)).bg(Cores::traco()))
        })
        .children(botoes.into_iter().map(|botao| {
            let (id, icone) = match botao {
                WindowButton::Minimize => ("minimizar", IconName::WindowMinimize),
                WindowButton::Maximize => ("maximizar", IconName::WindowMaximize),
                WindowButton::Close => ("fechar", IconName::WindowClose),
            };
            div()
                .id(id)
                .size(r(24.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(crate::tema::raio::de(24.))
                // Sem disco em repouso: o botão só ganha fundo com o ponteiro em cima.
                // O fechar acende em vermelho e diz o que fecha: é o Vitral inteiro.
                .map(|b| match botao {
                    WindowButton::Close => b.hover(|s| s.bg(Cores::vermelho().opacity(0.55))),
                    _ => b.hover(|s| s.bg(rgba(0xffffff26))),
                })
                .active(|s| s.bg(rgba(0xffffff40)))
                .when(!cfg!(windows), |b| {
                    let dica = match botao {
                        WindowButton::Minimize => tr!("Minimizar"),
                        WindowButton::Maximize => tr!("Maximizar"),
                        WindowButton::Close => tr!("Fechar o Vitral"),
                    };
                    gpui_kit::component::tooltip::ManagedTooltipExt::dica_no_ponteiro(b, move |window, cx| gpui_kit::component::tooltip::Tooltip::new(dica.clone()).build(window, cx))
                })
                .child(Icon::new(icone).size(r(14.)).text_color(Cores::tenue()))
                .map(|b| {
                    if cfg!(windows) {
                        let area = match botao {
                            WindowButton::Minimize => WindowControlArea::Min,
                            WindowButton::Maximize => WindowControlArea::Max,
                            WindowButton::Close => WindowControlArea::Close,
                        };
                        return b.occlude().window_control_area(area);
                    }
                    b.on_click(move |_, window, cx| match botao {
                        WindowButton::Minimize => window.minimize_window(),
                        WindowButton::Maximize => window.zoom_window(),
                        // Pergunta antes se algo está trabalhando (o remove_window não pergunta).
                        WindowButton::Close => fechar::fechar_janela(window, cx),
                    })
                })
        }))
}

/// Quando algo volta, na língua da interface: "às 15:42", "amanhã às 09:00", "em 19/12 às 09:00".
pub fn quando(instante: u64) -> String {
    let hora = modelo::hora_local(instante);
    match dias_ate(instante) {
        0 => tr!("às {hora}", hora = hora).to_string(),
        1 => tr!("amanhã às {hora}", hora = hora).to_string(),
        _ => tr!("em {data} às {hora}", data = modelo::data_curta(instante), hora = hora).to_string(),
    }
}

/// O mesmo para um botão: "Às 15:42", "Amanhã 09:00", "19/12 09:00".
pub fn quando_curto(instante: u64) -> String {
    let hora = modelo::hora_local(instante);
    match dias_ate(instante) {
        0 => tr!("Às {hora}", hora = hora).to_string(),
        1 => tr!("Amanhã {hora}", hora = hora).to_string(),
        _ => format!("{} {hora}", modelo::data_curta(instante)),
    }
}

/// Quantos dias do calendário faltam, no fuso local (negativo no passado).
fn dias_ate(instante: u64) -> i64 {
    let dia = |s: u64| modelo::no_fuso_local(s as i64).date_naive();
    (dia(instante) - dia(modelo::agora())).num_days()
}

/// "agora", "22 min", "3 h", "5 d". Entre o número e a unidade vai o espaço fino inseparável
/// (U+202F): a linha não quebra entre os dois e o espaço não abre como o normal
/// (relatório de design, 16/11/2026).
pub fn tempo_relativo(instante: u64) -> String {
    let passado = modelo::agora().saturating_sub(instante);
    match passado {
        0..60 => "agora".into(),
        60..3600 => format!("{}\u{202f}min", passado / 60),
        3600..86400 => format!("{}\u{202f}h", passado / 3600),
        _ => format!("{}\u{202f}d", passado / 86400),
    }
}

/// Há quanto tempo (o turno, a tarefa): "19 s", "2 min 13 s", "1 h 05 min".
/// O mesmo `tempo_relativo`, com o "agora" na língua de agora (quem compara com "agora" usa o
/// `tempo_relativo`; este é para mostrar).
pub fn tempo_relativo_na_tela(instante: u64) -> String {
    match tempo_relativo(instante) {
        agora if agora == "agora" => tr!("agora").to_string(),
        outro => outro,
    }
}

pub fn duracao(desde: u64) -> String {
    componentes::duracao_curta(modelo::agora().saturating_sub(desde))
}

#[cfg(test)]
mod testes_quadros {
    use super::linha_dos_quadros;
    use std::time::Duration;

    #[test]
    fn linha_do_contador_com_e_sem_o_campo() {
        assert_eq!(linha_dos_quadros(8, None), "quadros/s: 8");
        assert_eq!(linha_dos_quadros(8, Some((8, Duration::from_micros(2_140)))), "quadros/s: 8 · campo: 2,1 ms");
        assert_eq!(linha_dos_quadros(20, Some((20, Duration::from_micros(960)))), "quadros/s: 20 · campo: 1,0 ms");
    }
}

// O `button-layout` (e o `WindowButtonLayout::parse`) é do Linux.
#[cfg(all(test, target_os = "linux"))]
mod testes_botoes_janela {
    use super::botoes_do_layout;
    use gpui_kit::{WindowButton, WindowButtonLayout};

    fn botoes(layout: &str) -> Vec<WindowButton> {
        botoes_do_layout(Some(WindowButtonLayout::parse(layout).unwrap()))
    }

    #[test]
    fn segue_o_layout_do_gnome() {
        // O padrão do Fedora: o menu do app (ignorado) à esquerda e só o × à direita.
        assert_eq!(botoes("appmenu:close"), vec![WindowButton::Close]);
        assert_eq!(
            botoes("appmenu:minimize,maximize,close"),
            vec![WindowButton::Minimize, WindowButton::Maximize, WindowButton::Close]
        );
    }

    #[test]
    fn botoes_a_esquerda_vem_para_a_direita() {
        assert_eq!(botoes("close,minimize:"), vec![WindowButton::Close, WindowButton::Minimize]);
    }

    #[test]
    fn sem_layout_usa_os_tres_e_layout_vazio_nao_mostra_nada() {
        assert_eq!(
            botoes_do_layout(None),
            vec![WindowButton::Minimize, WindowButton::Maximize, WindowButton::Close]
        );
        assert_eq!(botoes_do_layout(None), botoes_do_layout(Some(WindowButtonLayout::linux_default())));
        assert!(botoes(":").is_empty());
    }
}

#[cfg(test)]
mod testes_orcamento {
    use super::{DIREITA, Direita, FAIXA_LISTA, Gaveta, LATERAL, Larguras, LargurasPx, gaveta_fecha_sozinha, largura_da_gaveta, orcamento};

    // Área das partes na janela mínima (960), no tamanho inicial (1440) e em meia tela de
    // 2560 a 100% (1280) e a 125% (1024), com a sombra de 20 px dos dois lados.
    const MINIMA: f32 = 846.;
    const INICIAL: f32 = 1326.;
    const MEIA_100: f32 = 1166.;
    const MEIA_125: f32 = 910.;

    #[test]
    fn com_largura_tudo_fica_ancorado() {
        let o = orcamento(INICIAL, 1., 2, true, true);
        assert!(o.lista);
        assert_eq!(o.direita, Direita::Ancorada);
        assert_eq!(o.min_conversa, 280.);
    }

    #[test]
    fn a_direita_vira_gaveta_antes_da_lista() {
        // Em 700, 250 + 232 + 280 não cabem: a direita sai, a lista fica.
        let o = orcamento(700., 1., 1, true, true);
        assert!(o.lista);
        assert_eq!(o.direita, Direita::Gaveta);
        assert!(!o.cabe_direita);
        // Com 3 conversas em 1200, idem.
        let o = orcamento(1200., 1., 3, true, true);
        assert!(o.lista);
        assert_eq!(o.direita, Direita::Gaveta);
        // Com a lista recolhida, a direita volta para o lado.
        let o = orcamento(700., 1., 1, false, true);
        assert_eq!(o.direita, Direita::Ancorada);
        assert!(o.cabe_lista);
    }

    #[test]
    fn sem_lugar_a_lista_tambem_vira_gaveta() {
        let o = orcamento(MEIA_125, 1., 3, true, true);
        assert!(!o.lista);
        assert!(!o.cabe_lista);
        assert_eq!(o.direita, Direita::Gaveta);
        assert_eq!(o.min_conversa, 280.);
    }

    #[test]
    fn so_entao_as_conversas_ficam_abaixo_de_280() {
        // 4 conversas na janela mínima: 211 px cada, e nada transborda.
        let o = orcamento(MINIMA, 1., 4, true, true);
        assert!(!o.lista);
        assert_eq!(o.direita, Direita::Gaveta);
        assert_eq!(o.min_conversa, 211.);
        assert!(4. * o.min_conversa <= MINIMA);
        // Nunca abaixo de 200, mesmo que transborde.
        assert_eq!(orcamento(500., 1., 4, true, true).min_conversa, 200.);
    }

    #[test]
    fn gaveta_da_lista_fecha_ao_alargar_se_a_lista_foi_pedida() {
        // Ctrl+B em meia tela abre a lista em gaveta; maximizada, ela cabe ao lado.
        assert!(!gaveta_fecha_sozinha(Gaveta::Lista, &orcamento(MEIA_125, 1., 3, true, true)));
        assert!(gaveta_fecha_sozinha(Gaveta::Lista, &orcamento(INICIAL, 1., 3, true, true)));
        // Sem a lista pedida, a gaveta ficaria por cima mesmo com espaço ao lado.
        assert!(!gaveta_fecha_sozinha(Gaveta::Lista, &orcamento(INICIAL, 1., 3, false, true)));
        // A da direita fecha quando cabe ao lado ou não há mais o que mostrar.
        assert!(!gaveta_fecha_sozinha(Gaveta::Direita, &orcamento(700., 1., 1, true, true)));
        assert!(gaveta_fecha_sozinha(Gaveta::Direita, &orcamento(MINIMA, 1., 1, false, true)));
        assert!(gaveta_fecha_sozinha(Gaveta::Direita, &orcamento(MINIMA, 1., 1, true, false)));
    }

    #[test]
    fn direita_fechada_nao_vira_gaveta() {
        let o = orcamento(700., 1., 1, true, false);
        assert_eq!(o.direita, Direita::Fechada);
        assert!(!o.cabe_direita);
    }

    #[test]
    fn cabem_menos_paineis_na_janela_estreita() {
        assert_eq!(orcamento(INICIAL, 1., 1, true, true).cabem, 4);
        assert_eq!(orcamento(MEIA_100, 1., 1, true, true).cabem, 4);
        assert_eq!(orcamento(MEIA_125, 1., 1, true, true).cabem, 3);
        assert_eq!(orcamento(MINIMA, 1., 1, true, true).cabem, 3);
        assert_eq!(orcamento(100., 1., 1, true, true).cabem, 1);
    }

    #[test]
    fn alargar_lista_e_direita_nao_empurra_as_conversas_para_fora() {
        for (util, n) in [(INICIAL, 1), (INICIAL, 2), (MEIA_100, 1), (1800., 3), (2400., 4)] {
            let o = orcamento(util, 1., n, true, true);
            let mut ocupado = n as f32 * o.min_conversa;
            if o.lista {
                assert!(o.max_lista >= LATERAL);
                ocupado += o.max_lista;
            }
            if o.direita == Direita::Ancorada {
                assert!(o.max_direita >= DIREITA);
                ocupado += o.max_direita;
            }
            assert!(ocupado <= util, "{util} com {n}: {ocupado}");
        }
    }

    /// Com duas conversas e o zoom em 120% numa janela de 1280, o navegador da direita pedia mais
    /// que o mínimo dele (380) e saía pela borda da janela.
    #[test]
    fn o_arquivo_a_direita_nunca_passa_da_janela() {
        for (util, escala, n) in [(1272., 1.2, 2), (INICIAL, 1., 2), (1100., 1., 2), (1500., 1.5, 1), (2412., 1.5, 2)] {
            let o = orcamento(util, escala, n, true, true);
            if o.direita != Direita::Ancorada {
                continue;
            }
            let l = Larguras { arquivo: 640., ..Larguras::default() }.em_px_com(&o, n, true);
            let soma = l.lista.unwrap_or(0.) + l.conversas.iter().sum::<f32>() + l.direita.unwrap();
            assert!(soma <= util + 1., "{util} a {escala} com {n}: {soma}");
            assert!(l.direita.unwrap() >= DIREITA * escala - 1.);
        }
    }

    #[test]
    fn a_150_as_partes_pedem_uma_vez_e_meia() {
        // Na janela de 2560 maximizada a 150% (2412 de área), tudo ancorado, com 1,5×.
        let o = orcamento(2412., 1.5, 2, true, true);
        assert!(o.lista);
        assert_eq!(o.direita, Direita::Ancorada);
        assert_eq!(o.min_conversa, 420.);
        let px = Larguras::default().em_px(&o, 2);
        assert_eq!(px.lista, Some(375.));
        assert_eq!(px.direita, Some(348.));
        // Numa janela de 1100 de área a 150%, a direita vira gaveta (375 + 348 + 420 > 1100).
        let o = orcamento(1100., 1.5, 1, true, true);
        assert!(o.lista);
        assert_eq!(o.direita, Direita::Gaveta);
        // O mesmo orçamento a 100% numa janela 1,5× menor dá as mesmas decisões.
        for (util, n) in [(INICIAL, 1), (INICIAL, 3), (MINIMA, 1), (MEIA_125, 3)] {
            let a = orcamento(util, 1., n, true, true);
            let b = orcamento(util * 1.5, 1.5, n, true, true);
            assert_eq!((a.lista, a.direita, a.cabem), (b.lista, b.direita, b.cabem), "{util} com {n}");
            assert!((b.min_conversa - a.min_conversa * 1.5).abs() <= 1.5);
        }
    }

    /// As larguras de montagem de um arrasto que mexeu em tudo (a lista e a direita, se
    /// ancoradas, com um valor que nenhum arrasto deixa).
    fn mexeu_em_tudo(lista: bool, direita: bool) -> LargurasPx {
        LargurasPx { lista: lista.then_some(-10.), conversas: Vec::new(), direita: direita.then_some(-10.) }
    }

    #[test]
    fn o_que_foi_arrastado_cresce_com_o_zoom() {
        // A 100%, a lista foi a 400 e as duas conversas ficaram em 60/40.
        let mut l = Larguras::default();
        l.guardar(&[400., 480., 320., 380.], &mexeu_em_tudo(true, true), 1., false);
        assert_eq!(l.lista, 400.);
        assert_eq!(l.direita, 380.);
        assert_eq!(l.divisao(2), Some(&[0.6, 0.4][..]));
        // A 150%, numa janela que comporta: 600 de lista e a mesma divisão.
        let o = orcamento(2412., 1.5, 2, true, true);
        let px = l.em_px(&o, 2);
        assert_eq!(px.lista, Some(600.));
        assert_eq!(px.direita, Some(570.));
        let livre = 2412. - 600. - 570.;
        assert_eq!(px.conversas, vec![(livre * 0.6f32).floor(), (livre * 0.4f32).floor()]);
        // Guardar a 150% e voltar a 100% devolve o que era.
        let mut de_volta = Larguras::default();
        de_volta.guardar(&[600., 745., 497., 570.], &mexeu_em_tudo(true, true), 1.5, false);
        assert_eq!(de_volta.lista, 400.);
        assert_eq!(de_volta.direita, 380.);
        // Outra quantidade de conversas divide por igual.
        let tres = l.em_px(&orcamento(INICIAL, 1., 3, true, false), 3).conversas;
        assert_eq!(tres.len(), 3);
        assert!(tres.iter().all(|c| *c == tres[0]));
    }

    #[test]
    fn a_lista_estreitada_fica_onde_foi_deixada_sem_recolher() {
        // Solta em 180 (abaixo dos 200 da faixa): guarda 180, e a montagem seguinte (clique duplo,
        // Ctrl+B) devolve os mesmos 180.
        let mut l = Larguras::default();
        l.guardar(&[180., 820.], &mexeu_em_tudo(true, false), 1., false);
        assert_eq!(l.lista, 180.);
        assert_eq!(l.em_px(&orcamento(1000., 1., 1, true, false), 1).lista, Some(180.));
        // Abaixo do mínimo, fica no mínimo (ela não recolhe mais).
        l.guardar(&[120., 880.], &mexeu_em_tudo(true, false), 1., false);
        assert_eq!(l.lista, super::LISTA_MINIMA);
    }

    #[test]
    fn cada_quantidade_de_conversas_lembra_a_sua_divisao() {
        // Duas conversas em 60/40; depois três em 50/25/25; fechar uma volta aos 60/40.
        let mut l = Larguras::default();
        l.guardar(&[600., 400.], &mexeu_em_tudo(false, false), 1., false);
        l.guardar(&[500., 250., 250.], &mexeu_em_tudo(false, false), 1., false);
        assert_eq!(l.divisao(2), Some(&[0.6, 0.4][..]));
        assert_eq!(l.divisao(3), Some(&[0.5, 0.25, 0.25][..]));
        let o = orcamento(1000., 1., 2, false, false);
        assert_eq!(l.em_px(&o, 2).conversas, vec![600., 400.]);
        // Igualar (dois cliques na divisória) esquece só a daquela quantidade.
        l.guardar_divisao(3, None);
        assert_eq!(l.divisao(3), None);
        assert_eq!(l.divisao(2), Some(&[0.6, 0.4][..]));
    }

    #[test]
    fn arrastar_entre_as_conversas_nao_aperta_a_lista_guardada() {
        // A lista pedida é 500, mas nesta janela o orçamento a montou com 340: arrastar a
        // divisória entre as conversas deixa os 340 da lista onde estavam, e os 500 continuam
        // guardados para quando couberem.
        let mut l = Larguras { lista: 500., ..Larguras::default() };
        let antes = LargurasPx { lista: Some(340.), conversas: vec![400., 400.], direita: None };
        l.guardar(&[340., 500., 300.], &antes, 1., false);
        assert_eq!(l.lista, 500.);
        assert_eq!(l.divisao(2), Some(&[0.625, 0.375][..]));
        // Arrastada de fato, a lista guarda a nova.
        l.guardar(&[380., 460., 300.], &antes, 1., false);
        assert_eq!(l.lista, 380.);
    }

    #[test]
    fn larguras_guardadas_ficam_na_faixa_e_no_que_cabe() {
        let mut l = Larguras::default();
        // Sem a direita e sem a lista ancoradas, só as conversas contam.
        l.guardar(&[500., 500.], &mexeu_em_tudo(false, false), 1., false);
        assert_eq!((l.lista, l.direita), (LATERAL, DIREITA));
        assert_eq!(l.divisao(2), Some(&[0.5, 0.5][..]));
        // Arrastada além da faixa, fica no limite; na janela pequena, no máximo que cabe. Uma
        // conversa só não mexe na divisão das duas.
        l.guardar(&[900., 600.], &mexeu_em_tudo(true, false), 1., false);
        assert_eq!(l.lista, FAIXA_LISTA.1);
        assert_eq!(l.divisao(2), Some(&[0.5, 0.5][..]));
        let o = orcamento(MINIMA, 1., 1, true, false);
        let px = l.em_px(&o, 1);
        assert_eq!(px.lista, Some(o.max_lista));
        assert!(px.lista.unwrap() + px.conversas[0] <= MINIMA);
    }

    #[test]
    fn a_gaveta_segue_a_largura_guardada_e_o_zoom() {
        let o = orcamento(MINIMA, 1., 1, true, true);
        assert_eq!(largura_da_gaveta(380., 280., &o), 380.);
        let o = orcamento(MINIMA * 1.5, 1.5, 1, true, true);
        assert_eq!(largura_da_gaveta(380., 280., &o), 570.);
        // Numa janela apertada, deixa a fresta da conversa à mostra, mas não fica abaixo do mínimo.
        let o = orcamento(500., 1.5, 1, true, true);
        assert_eq!(largura_da_gaveta(380., 280., &o), 440.);
        let o = orcamento(300., 1., 1, true, true);
        assert_eq!(largura_da_gaveta(380., 280., &o), 280.);
    }
}

impl Janela {
    /// O conteúdo do painel da direita, desenhado pela vista em cache dele, com o fade de quando
    /// abre ou troca (`direita_nova`, que vale uma vez).
    pub(super) fn direita_em_vista(&mut self, motor: &Entity<Motor>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let qual = self.direita_vista.clone().unwrap_or_else(|| "chat".to_string());
        let nova = std::mem::take(&mut self.direita_nova);
        let conteudo = self.conteudo_da_direita(motor, window, cx);
        movimento::entrada(SharedString::from(format!("direita-entra-{qual}")), nova, movimento::De::Parado, div().size_full().child(conteudo))
            .into_any_element()
    }
}
