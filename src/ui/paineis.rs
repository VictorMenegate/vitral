//! Conversas lado a lado: cada painel tem a sua conversa, caixa de mensagem e rolagem. Dá para
//! abrir uma conversa ao lado, arrastar conversas da lista (ou a aba de um painel) para um lado
//! de outro painel e fechar painéis. O painel ativo é o da última interação.

use gpui_kit::component::{
    WindowExt as _, h_flex,
    input::{InputEvent, InputState, TextareaState},
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{
    Janela,
    componentes::{EventoEscolha, Flutuante as _, ListaDeEscolha, MedidaPainel, icone},
    movimento,
};
use crate::tema::{Cores, Lucide, Tipo as _, r, raio};

/// Mais que isso fica apertado na tela (com a janela estreita, cabem menos).
pub const MAX_PAINEIS: usize = 4;

/// Quantas abas um painel guarda no cabeçalho.
pub const MAX_ABAS: usize = 8;

pub struct Painel {
    pub id: u64,
    /// O percurso das mensagens enviadas na seta ↑ (`Config.seta_acima_percorre`).
    pub percurso: super::recordar::Percurso,
    pub chat: Option<String>,
    /// As abas do painel, na ordem em que abriram: os chats que ficam no cabeçalho dele, a um
    /// clique. O `chat` é a aba à vista. Clicar num chat da lista abre uma aba aqui (o `render` da
    /// Janela é quem põe o chat à vista na lista e tira os que sumiram).
    pub abas: Vec<String>,
    pub composer: Entity<TextareaState>,
    /// Máximo de linhas da caixa, que diminui em janela baixa.
    pub linhas_caixa: usize,
    /// A largura da fileira dos controles da caixa no último desenho, em px a 100%: decide o que
    /// entra nela (`fileira::Pecas::na_largura`). Zero antes de medir.
    pub fileira: std::rc::Rc<std::cell::Cell<f32>>,
    pub rolagem: ScrollHandle,
    pub leitura: super::mensagens::Leitura,
    pub seguindo: bool,
    /// Quantos itens da conversa o painel desenha (os últimos; ver `mensagens::ITENS_NA_TELA`).
    /// Subir perto do topo aumenta; trocar de conversa volta ao começo.
    pub mostrar: usize,
    pub mostrar_historico: usize,
    /// Altura anterior e deslocamento, para acrescentar mensagens em cima sem perder a leitura.
    pub preservar_topo: Option<(Pixels, Point<Pixels>)>,
    pub altura_conteudo: Pixels,
    pub fila_aberta: bool,
    /// Um bloco desta conversa acabou de abrir: no próximo desenho o painel fica onde está, em
    /// vez de pular para o fim do que abriu.
    pub manter_lugar: bool,
    /// Largura do cartão medida uma vez por quadro: o nível do painel e a faixa da caixa. Muda
    /// só quando passa de um limite (com folga), e aí o painel redesenha no quadro seguinte.
    pub medida: MedidaPainel,
    /// A aba no Tab (Enter foca a caixa, Delete fecha, Shift+F10 abre o menu).
    pub foco_aba: FocusHandle,
    /// O escopo da seleção de texto das mensagens deste painel: uma seleção começada aqui não
    /// pega o texto dos outros (`conversa::aplicar_escopo_do_clique`).
    pub escopo_selecao: gpui_kit::base::TextSelectionScopeId,
    /// Onde a área das mensagens caiu na janela no último desenho: as barras de ações das
    /// mensagens, pintadas por cima de tudo (`deferred`), são recortadas nela e não passam por cima
    /// da caixa de mensagem (`vista_mensagens::recortada_na_area`).
    pub area_das_mensagens: std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>,
    /// O menu "⋯" do painel está aberto (o Shift+F10 na aba abre o mesmo).
    pub menu_aberto: bool,
    /// A largura da faixa das abas no quadro anterior (zero antes de medir): decide quais abas de
    /// fundo ficam só com o ícone.
    pub largura_abas: Pixels,
    /// O item marcado no menu "/" da caixa (as setas andam, o Enter e o Tab o escolhem) e o menu
    /// fechado pelo Esc. Os dois voltam ao começo a cada mudança no texto.
    pub indice_menu: usize,
    pub menu_dispensado: bool,
    /// A rolagem da lista do menu "/" (as setas a levam até o marcado).
    pub rolagem_menu: ScrollHandle,
    /// O popover de esforço da caixa (as teclas ←/→, Espaço e Enter vão para ele).
    pub foco_esforco: FocusHandle,
    /// A busca do popover de modelo da caixa.
    pub busca_modelo: Entity<ListaDeEscolha>,
    /// A lista do histórico do cabeçalho (os chats para abrir neste painel).
    pub busca_historico: Entity<ListaDeEscolha>,
    /// A busca dentro desta conversa (Ctrl+F): a barra, o termo e as ocorrências.
    pub busca: super::busca_conversa::Busca,
    /// Os blocos da conversa daqui em diante podem entrar com fade: o tamanho dela quando abriu
    /// no painel. Trocar de conversa recomeça, e o que já estava lá nunca anima.
    pub base_animacao: usize,
    /// Até onde os blocos já apareceram: um índice daqui para a frente é novo neste quadro.
    pub vistos: usize,
    /// A pílula do fim estava à vista no quadro anterior (entram uma vez).
    pub pilula_vista: bool,
    /// Acabou de abrir ao lado: o conteúdo entra com fade no primeiro quadro.
    pub entra: bool,
    /// Sobe a cada troca de conversa no painel (aba, lista, histórico); a vista das mensagens guarda
    /// em `troca_vista` a última que desenhou. Diferentes, a conversa entra com fade, uma vez (ver
    /// `Janela::corpo_do_painel`). O painel que nasce (com a janela ou ao lado) começa igual: o
    /// aberto ao lado já entra pelo fade do cartão (`entra`).
    pub troca: u64,
    pub troca_vista: u64,
    /// O que a casca deste painel mostrou no desenho anterior (os pedidos, a fila, cada pílula, o
    /// estado da faixa, a dica do vazio): o que não estava entra com fade (`movimento::JaVistos`).
    /// Na casca, que só é lida (`&self`) por quem desenha esses pedaços.
    pub ja_vistos: std::cell::RefCell<super::movimento::JaVistos>,
    /// Sobe a cada envio, para o pulso do enviar.
    pub envios: u64,
    /// O que o fundo da caixa diz agora (o texto padrão, ou o "Enter continua" depois de um Esc).
    pub dica_caixa: SharedString,
    /// O botão da faixa do turno (Retomar, Tentar de novo): o Ctrl+G põe o foco nele (item 3.4).
    pub foco_faixa: FocusHandle,
    /// Onde a conversa abre no próximo desenho: no começo da resposta nova ou na âncora de leitura
    /// guardada (dono, 16/11/2026: rodada de uso, item 2.2).
    pub alvo: Option<super::mensagens::AlvoDeAbertura>,
    /// No desenho anterior, um espaço de mensagem não montada caiu dentro da área à vista (a
    /// conta das alturas errou, por exemplo logo depois de trocar de chat): este desenho monta
    /// tudo, mede de novo e a conversa não fica com um vão em branco (dono, 27/11/2026: "troquei
    /// de chat e aí o histórico do chat ficou bugado").
    pub montar_tudo: bool,
    /// A âncora de leitura de cada chat que saiu deste painel sem estar no fim: o item no alto e
    /// quanto dele já tinha subido. Só durante a sessão, em memória.
    pub ancoras: std::collections::HashMap<String, super::mensagens::Ancora>,
    /// Até quando o chat estava lido quando abriu com novidade: o separador "Novo" entra antes do
    /// primeiro item (que não seja seu) depois disso.
    pub novo_desde: Option<u64>,
    /// Onde estava cada bloco da conversa no último desenho (o índice do item, o alto e o pé, a
    /// partir do alto da lista): de onde saem a âncora e a abertura no começo da resposta.
    pub posicoes: std::rc::Rc<std::cell::RefCell<Vec<(usize, Pixels, Pixels)>>>,
    /// As mensagens suas do histórico trazido do Claude Code (que não estão nos itens do chat): o
    /// texto e onde cada uma ficou neste desenho (alto e pé, na tela), para a mensagem presa no
    /// alto. O alto da lista na tela fica em `topo_da_lista`.
    pub presa_do_historico: std::rc::Rc<std::cell::RefCell<Vec<(String, Pixels, Pixels)>>>,
    pub topo_da_lista: std::rc::Rc<std::cell::Cell<Pixels>>,
    /// A mensagem presa no alto: a sua mais recente que já subiu além do topo (o texto, o alto
    /// dela no conteúdo e o índice do item; `usize::MAX` no histórico trazido). Decidida no
    /// prepaint da lista, com a rolagem e as posições do mesmo quadro.
    pub presa: Option<(String, Pixels, usize)>,
    /// A faixa presa estava à vista no desenho anterior das mensagens (entra com fade ao aparecer).
    pub presa_vista: bool,
    /// Quanto a faixa da mensagem presa sobe: a sua mensagem seguinte, chegando no alto, a empurra
    /// para fora em vez de passar por baixo dela, como no "sticky" do VS Code (dono, 18/11/2026:
    /// "fica meio bugado quando tá assim", com o "Quero" preso por cima do "Sim").
    pub empurrao_da_presa: Pixels,
    /// A altura da faixa presa no último quadro em que ela apareceu (medida no desenho dela).
    pub altura_da_presa: std::rc::Rc<std::cell::Cell<Pixels>>,
    /// Quanto do alto da conversa a faixa presa cobre no quadro de agora (0 sem faixa): os anéis
    /// da conversa (a bolinha do "Pensando") são recortados por ele, senão passavam por cima da
    /// faixa (dono, 11/12/2026: "a bolinha piscando quando tá em cima atravessa a mensagem").
    pub recorte_da_presa: std::rc::Rc<std::cell::Cell<Pixels>>,
    /// De qual chat a tela "O que vamos fazer?" já entrou neste painel, e quando. As linhas dela
    /// entram uma depois da outra só nessa primeira vez: a entrada toca "uma vez por montagem", e
    /// a lista que sai ou volta (o modo foco, o Ctrl+B) remonta as conversas, o que fazia a tela
    /// piscar a cada ida e volta (dono, 27/11/2026: "essa parte fica piscando").
    pub inicial_em: std::cell::RefCell<Option<(String, std::time::Instant)>>,
    /// A área de mensagens como vista em cache (ver `vista_mensagens`).
    pub vista: Entity<super::vista_mensagens::VistaDasMensagens>,
    /// O cartão do painel e o cabeçalho dele como vistas em cache (ver `vista_mensagens`).
    pub cartao: Entity<super::vista_mensagens::VistaDoCartao>,
    pub cabecalho: Entity<super::vista_mensagens::VistaDoCabecalho>,
    /// A altura que cada bloco da conversa mediu neste painel: o que está longe da vista entra
    /// como um espaço dessa altura, sem ser montado (ver `mensagens::a_vista`).
    pub(in crate::ui) alturas: std::rc::Rc<std::cell::RefCell<super::mensagens::a_vista::Alturas>>,
}

/// O que está sendo arrastado: uma conversa, da lista ou da aba de um painel.
#[derive(Clone)]
pub struct ArrastoChat {
    pub chat: String,
    pub titulo: SharedString,
    /// Painel de onde a aba saiu (para mover em vez de abrir de novo).
    pub de_painel: Option<u64>,
}

/// Onde a conversa arrastada cai num painel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lado {
    Esquerda,
    Centro,
    Direita,
}

/// O que acontece ao soltar uma conversa num painel. A faixa mostra isso e `soltar` faz o mesmo.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Efeito {
    /// Sem nenhum painel: abre no lugar vazio.
    Abrir,
    AbrirAoLado(Lado),
    /// A conversa abre neste painel, como mais uma aba dele (saindo do painel de origem, se havia,
    /// que fecha quando era a única aba dele). `cheio` quando veio da borda, mas não cabe outro
    /// painel ao lado.
    Trocar { origem: Option<u64>, cheio: bool },
    /// Muda de lugar o painel em que a conversa já está.
    Mover { origem: u64, lado: Lado },
    Nenhum,
}

impl Efeito {
    fn rotulo(self) -> Option<(Lucide, SharedString)> {
        Some(match self {
            Efeito::Abrir => (Lucide::Plus, tr!("Abrir aqui")),
            Efeito::AbrirAoLado(Lado::Esquerda) => (Lucide::PanelLeft, tr!("Abrir ao lado")),
            Efeito::AbrirAoLado(_) => (Lucide::PanelRight, tr!("Abrir ao lado")),
            Efeito::Trocar { .. } => (Lucide::Plus, tr!("Abrir aqui, como aba")),
            Efeito::Mover { lado: Lado::Esquerda, .. } => (Lucide::ArrowLeft, tr!("Mover para cá")),
            Efeito::Mover { .. } => (Lucide::ArrowRight, tr!("Mover para cá")),
            Efeito::Nenhum => return None,
        })
    }
}

/// Efeito de soltar no `lado` do painel `painel`, com os painéis na ordem `ids`. `origem` é o
/// painel em que a conversa já está aberta (a aba arrastada ou a conversa da lista);
/// `origem_com_outras_abas`, se esse painel tem mais abas além dela.
fn efeito_de(
    ids: &[u64],
    origem: Option<u64>,
    painel: u64,
    lado: Lado,
    cabe_mais: bool,
    origem_com_outras_abas: bool,
) -> Efeito {
    if ids.is_empty() {
        return Efeito::Abrir;
    }
    let origem = origem.filter(|o| ids.contains(o));
    // Como no VS Code: uma aba que sai de um painel com outras abas, solta na borda de um painel
    // (até do próprio), vira um painel novo daquele lado; o de origem fica com as outras abas.
    if origem.is_some() && origem_com_outras_abas && lado != Lado::Centro {
        return match (cabe_mais, origem == Some(painel)) {
            (true, _) => Efeito::AbrirAoLado(lado),
            (false, true) => Efeito::Nenhum,
            (false, false) => Efeito::Trocar { origem, cheio: true },
        };
    }
    if origem == Some(painel) {
        return Efeito::Nenhum;
    }
    match (origem, lado) {
        (_, Lado::Centro) => Efeito::Trocar { origem, cheio: false },
        (Some(origem), lado) => match posicao_ao_mover(ids, origem, painel, lado) {
            // Na borda que já encosta na origem, a ordem não muda.
            Some(ix) if ids.get(ix) != Some(&origem) => Efeito::Mover { origem, lado },
            _ => Efeito::Nenhum,
        },
        (None, _) if !cabe_mais => Efeito::Trocar { origem: None, cheio: true },
        (None, lado) => Efeito::AbrirAoLado(lado),
    }
}

/// Posição em que o painel `origem` fica ao ser movido para o `lado` de `destino`.
fn posicao_ao_mover(ids: &[u64], origem: u64, destino: u64, lado: Lado) -> Option<usize> {
    let sem_origem: Vec<u64> = ids.iter().copied().filter(|id| *id != origem).collect();
    let alvo = sem_origem.iter().position(|id| *id == destino)?;
    Some(if lado == Lado::Esquerda { alvo } else { alvo + 1 })
}

/// Os índices dos painéis que a janela desenha: todos, ou só o maximizado. O maximizado que não
/// existe mais, ou com menos de dois painéis, não esconde nada.
pub(super) fn paineis_a_mostrar(ids: &[u64], maximizado: Option<u64>) -> Vec<usize> {
    // No jeito do VS Code (Linear, 25/11/2026: "tinha que dar pra ver os outros ainda"), o
    // maximizado não esconde os outros: eles ficam estreitos (`LARGURA_ESPREMIDA`), à vista.
    let _ = maximizado;
    (0..ids.len()).collect()
}

/// A largura de uma conversa ao lado da maximizada, a 100% (no protótipo, 190).
pub(super) const LARGURA_ESPREMIDA: f32 = 190.;

/// As larguras das conversas com uma maximizada: as outras ficam com `espremida` (ou menos, se
/// não couber) e a maximizada com o resto do `total`.
pub(super) fn larguras_maximizadas(total: f32, n: usize, maximizada: usize, espremida: f32, minimo: f32) -> Vec<f32> {
    if n < 2 || maximizada >= n {
        return vec![total / n.max(1) as f32; n.max(1)];
    }
    let outras = (n - 1) as f32;
    let espremida = espremida.min(((total - minimo) / outras).max(0.));
    (0..n).map(|k| if k == maximizada { total - espremida * outras } else { espremida }).collect()
}

/// O que o atalho de maximizar faz: com um painel maximizado, devolve o arranjo; senão maximiza o
/// ativo (se há mais de um).
pub(super) fn alternar_maximizado(atual: Option<u64>, ativo: u64, paineis: usize) -> Option<u64> {
    match atual {
        Some(_) => None,
        None => (paineis > 1).then_some(ativo),
    }
}

/// Levar a aba do painel `origem` para o painel vizinho do `lado` (como soltar a aba no meio dele);
/// na ponta, sem vizinho, abre um painel novo daquele lado se a aba não é a única do painel e cabe
/// outro. Devolve o painel em que o efeito vale e o efeito (os mesmos do arrasto).
pub(super) fn destino_da_aba(
    ids: &[u64],
    origem: u64,
    lado: Lado,
    cabe_mais: bool,
    origem_com_outras_abas: bool,
) -> Option<(u64, Efeito)> {
    let de = ids.iter().position(|id| *id == origem)?;
    let vizinho = match lado {
        Lado::Esquerda => de.checked_sub(1),
        Lado::Direita => de.checked_add(1),
        Lado::Centro => None,
    }
    .and_then(|ix| ids.get(ix).copied());
    match vizinho {
        Some(vizinho) => {
            let efeito = efeito_de(ids, Some(origem), vizinho, Lado::Centro, cabe_mais, origem_com_outras_abas);
            (efeito != Efeito::Nenhum).then_some((vizinho, efeito))
        }
        None => divisao_da_aba(ids, origem, lado, cabe_mais, origem_com_outras_abas),
    }
}

/// Abrir um painel novo do `lado` com a aba do painel `origem`: só se ele tem outras abas (senão
/// ficaria vazio) e se cabe outro painel.
pub(super) fn divisao_da_aba(
    ids: &[u64],
    origem: u64,
    lado: Lado,
    cabe_mais: bool,
    origem_com_outras_abas: bool,
) -> Option<(u64, Efeito)> {
    let efeito = efeito_de(ids, Some(origem), origem, lado, cabe_mais, origem_com_outras_abas);
    matches!(efeito, Efeito::AbrirAoLado(_)).then_some((origem, efeito))
}

/// Onde fica o painel da posição `de` depois de andar `passo` casas entre `n` (nada nas pontas).
fn destino_ao_mover(de: usize, passo: isize, n: usize) -> Option<usize> {
    de.checked_add_signed(passo).filter(|ix| *ix < n)
}

/// Por que não cabe outro painel: o máximo de lado a lado ou a largura da janela.
pub(super) fn motivo_sem_lugar(abertos: usize) -> String {
    if abertos >= MAX_PAINEIS {
        tr!("Já há {abertos} lado a lado", abertos = abertos).to_string()
    } else {
        tr!("Não cabe outro nesta largura").to_string()
    }
}

/// Quantos blocos uma conversa tem agora: os itens e, com o streaming, o texto que vai pousar no
/// índice seguinte. É a base das entradas (E5): o que já está na tela não anima.
pub(super) fn tamanho_da_conversa(itens: usize, escrevendo: bool) -> usize {
    itens + usize::from(escrevendo)
}

/// Índice do painel ativo depois de fechar o painel `fechado`: os da direita andam uma casa.
fn ativo_apos_fechar(ativo: usize, fechado: usize, restantes: usize) -> usize {
    let ativo = if fechado < ativo { ativo - 1 } else { ativo };
    ativo.min(restantes.saturating_sub(1))
}

/// O que cai num painel durante um arrasto: uma conversa (com o efeito) ou arquivos de fora.
#[derive(Clone, PartialEq, Debug)]
pub enum Soltura {
    Conversa(Efeito, Option<String>),
    Arquivos,
}

/// A forma da soltura por cima do cartão: metade para abrir ao lado, barra de inserção para
/// mover, o painel inteiro para trocar ou anexar. O rótulo é opaco, e tudo entra em 120 ms.
#[derive(IntoElement)]
pub struct FormaSoltura {
    id: ElementId,
    soltura: Soltura,
    /// O raio dos cantos da esquerda da peça por baixo (os da direita são sempre retos: a fileira
    /// das conversas encosta na direita da janela), para o realce casar com ela.
    raio_esquerdo: Pixels,
}

impl FormaSoltura {
    pub fn new(id: impl Into<ElementId>, soltura: Soltura) -> Self {
        FormaSoltura { id: id.into(), soltura, raio_esquerdo: crate::tema::raio_da_peca() }
    }

    /// Os cantos da esquerda da peça (`tema::raio_encostado`).
    pub fn raio_esquerdo(mut self, raio: Pixels) -> Self {
        self.raio_esquerdo = raio;
        self
    }
}

impl RenderOnce for FormaSoltura {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (icone_rotulo, texto, detalhe) = match &self.soltura {
            Soltura::Arquivos => (Lucide::File, tr!("Solte para anexar à mensagem"), None),
            Soltura::Conversa(efeito, detalhe) => match efeito.rotulo() {
                Some((i, t)) => (i, t, detalhe.clone()),
                None => return div().into_any_element(),
            },
        };
        let duas = detalhe.is_some();
        let rotulo = div()
            .flex()
            .flex_col()
            .items_center()
            .flutuante(cx)
            .map(|s| {
                if duas {
                    s.rounded(raio::CARTAO).py(r(8.)).px(r(12.)).gap(r(2.))
                } else {
                    s.rounded(raio::de(32.)).h(r(32.)).justify_center().px(r(12.))
                }
            })
            .child(
                h_flex()
                    .gap(r(6.))
                    .child(icone(icone_rotulo, 16., window).text_color(Cores::destaque_texto()))
                    .child(div().rotulo().text_color(Cores::forte()).child(texto)),
            )
            .when_some(detalhe, |s, d| s.child(div().metadado().text_color(Cores::tenue()).child(d)));
        // Os cantos seguem os da peça: só os da esquerda podem ser redondos, e a metade da
        // direita, que começa no meio dela, é reta.
        let raio = self.raio_esquerdo;
        let base = || div().absolute().top_0().bottom_0().flex().items_center().justify_center();
        let metade = |lado: Lado| match lado {
            Lado::Esquerda => base().left_0().w(relative(0.5)).rounded_l(raio),
            _ => base().right_0().w(relative(0.5)),
        };
        let realce = |s: Div| s.bg(Cores::selecao()).border_2().border_color(Cores::destaque());
        let forma = match self.soltura {
            Soltura::Arquivos => realce(base().left_0().right_0().rounded_l(raio)).border_dashed(),
            Soltura::Conversa(Efeito::AbrirAoLado(lado), _) => realce(metade(lado)),
            Soltura::Conversa(Efeito::Mover { lado, .. }, _) => {
                let barra = div()
                    .absolute()
                    .top(r(12.))
                    .bottom(r(12.))
                    .w(px(4.))
                    .rounded_full()
                    .bg(Cores::destaque())
                    .map(|b| if lado == Lado::Esquerda { b.left_0() } else { b.right_0() });
                metade(lado).bg(Cores::hover()).child(barra)
            }
            Soltura::Conversa(..) => realce(base().left_0().right_0()),
        };
        forma
            .child(rotulo)
            .with_animation(self.id, movimento::animacao(movimento::COR, movimento::Curva::Sair), |s, delta| s.opacity(delta))
            .into_any_element()
    }
}

impl Janela {
    /// Número (1, 2…) do painel em que a conversa está aberta e se é o ativo, quando há mais
    /// de um painel (com um só, a marca de selecionada basta).
    pub(super) fn painel_da_conversa(&self, chat: &str) -> Option<(usize, bool)> {
        if self.paineis.len() < 2 {
            return None;
        }
        let ix = self.paineis.iter().position(|p| p.chat.as_deref() == Some(chat))?;
        Some((ix + 1, ix == self.ativo))
    }

    /// A conversa está aberta em algum painel.
    pub(super) fn aberta_em_painel(&self, chat: &str) -> bool {
        self.paineis.iter().any(|p| p.chat.as_deref() == Some(chat))
    }

    pub(super) fn criar_painel(
        &mut self,
        chat: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Painel {
        self.proximo_painel += 1;
        let id = self.proximo_painel;
        let composer = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, super::composer::LINHAS_CAIXA)
                .submit_on_enter(true)
                .placeholder(tr!("Mensagem"))
        });
        self._assinaturas.push(cx.subscribe_in(
            &composer,
            window,
            move |this, estado, evento, window, cx| match evento {
                // Ctrl+Enter (o "secundário" do kit) manda depois: com o turno rodando, a
                // mensagem espera a vez na fila em vez de entrar nele.
                InputEvent::PressEnter { shift: false, secondary } => {
                    this.enviar_pela_caixa(id, *secondary, window, cx);
                }
                InputEvent::Focus => this.ativar_painel(id, cx),
                InputEvent::Change => {
                    let texto = estado.read(cx).value().to_string();
                    this.ativar_painel(id, cx);
                    // O menu "/" recomeça do primeiro item e volta a aparecer.
                    if let Some(p) = this.paineis.iter_mut().find(|p| p.id == id) {
                        p.indice_menu = 0;
                        p.menu_dispensado = false;
                    }
                    // O rascunho vai para o disco pouco depois de a digitação parar.
                    this.agendar_gravacao(cx);
                    // O "@" no começo ou depois de um espaço abre o menu "@" na própria caixa; a
                    // pasta do chat é lida em segundo plano, de novo a cada "@" novo (item 1.2). O
                    // diálogo ficou só no "Arquivo da pasta…" do clipe.
                    if let Some(super::composer::Gatilho { sinal: '@', digitado, .. }) = super::composer::gatilho_em(&texto, estado.read(cx).cursor())
                        && let Some(cwd) = this
                            .selecionado
                            .as_ref()
                            .and_then(|c| this.motor.as_ref()?.read(cx).chat(c).map(|c| c.cwd.clone()))
                    {
                        if digitado.is_empty() {
                            this.reler_arquivos(&cwd);
                        }
                        this.ler_arquivos(&cwd, cx);
                    }
                    // Só a casca: o texto da caixa não aparece nas mensagens nem na lista (o
                    // rascunho só vai para a lista com o chat fora dos painéis), e avisar a
                    // Janela refazia as conversas de todos os painéis a cada tecla.
                    this.redesenhar_a_casca(cx);
                }
                _ => {}
            },
        ));
        // O menu "/" e o "@" seguem a palavra sob o cursor: andar com as setas ou clicar noutra
        // palavra, sem mudar o texto, também refaz o menu (só a casca, e só quando o cursor andou).
        let ultimo_cursor = std::rc::Rc::new(std::cell::Cell::new(usize::MAX));
        self._assinaturas.push(cx.observe(&composer, move |this, estado, cx| {
            let cursor = estado.read(cx).cursor();
            if ultimo_cursor.replace(cursor) != cursor {
                this.redesenhar_a_casca(cx);
            }
        }));
        // A busca dentro da conversa (Ctrl+F): digitar refaz o índice no desenho seguinte, e o
        // Enter (com Shift, para trás) anda entre os achados sem sair do campo.
        let busca_na_conversa = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Buscar na conversa")));
        self._assinaturas.push(cx.subscribe_in(
            &busca_na_conversa,
            window,
            move |this, _, evento, _, cx| match evento {
                InputEvent::PressEnter { shift, .. } => this.andar_na_busca(if *shift { -1 } else { 1 }, cx),
                InputEvent::Change => {
                    this.ativar_painel(id, cx);
                    cx.notify();
                }
                _ => {}
            },
        ));
        // O histórico do cabeçalho: escolher um chat mostra ele neste painel, como uma aba.
        let busca_historico = cx.new(|cx| ListaDeEscolha::new(&tr!("Buscar conversa"), window, cx));
        self._assinaturas.push(cx.subscribe_in(&busca_historico, window, move |this, _, evento: &EventoEscolha, window, cx| {
            this.escolheu_no_historico(id, evento, window, cx)
        }));
        // A aba alcançada pelo Tab ativa o painel dela: o Ctrl+W e o menu valem para ele.
        let foco_aba = cx.focus_handle();
        self._assinaturas.push(cx.on_focus(&foco_aba, window, move |this, _, cx| this.ativar_painel(id, cx)));
        let eu = cx.entity().downgrade();
        let vista = cx.new(|_| super::vista_mensagens::VistaDasMensagens::new(eu.clone(), id));
        let cartao = cx.new(|_| super::vista_mensagens::VistaDoCartao::new(eu.clone(), id));
        let cabecalho = cx.new(|_| super::vista_mensagens::VistaDoCabecalho::new(eu, id));
        let mut painel = Painel {
            percurso: Default::default(),
            id,
            vista,
            cartao,
            cabecalho,
            chat: None,
            abas: Vec::new(),
            composer,
            linhas_caixa: super::composer::LINHAS_CAIXA,
            fileira: Default::default(),
            rolagem: ScrollHandle::new(),
            mostrar_historico: crate::importar::ITENS_POR_VEZ,
            preservar_topo: None,
            altura_conteudo: px(0.),
            fila_aberta: false,
            leitura: Default::default(),
            seguindo: true,
            manter_lugar: false,
            medida: MedidaPainel::default(),
            foco_aba,
            escopo_selecao: gpui_kit::base::TextSelectionScopeId::new(),
            area_das_mensagens: Default::default(),
            menu_aberto: false,
            largura_abas: px(0.),
            indice_menu: 0,
            menu_dispensado: false,
            rolagem_menu: ScrollHandle::new(),
            foco_esforco: cx.focus_handle(),
            busca_modelo: cx.new(|cx| ListaDeEscolha::new(&tr!("Buscar modelo"), window, cx)),
            busca_historico,
            busca: super::busca_conversa::Busca::nova(busca_na_conversa),
            base_animacao: 0,
            vistos: 0,
            pilula_vista: false,
            entra: false,
            troca: 0,
            troca_vista: 0,
            ja_vistos: Default::default(),
            envios: 0,
            mostrar: super::mensagens::ITENS_NA_TELA,
            foco_faixa: cx.focus_handle(),
            dica_caixa: tr!("Mensagem"),
            alvo: None,
            montar_tudo: false,
            ancoras: Default::default(),
            novo_desde: None,
            posicoes: Default::default(),
            presa_do_historico: Default::default(),
            topo_da_lista: Default::default(),
            presa: None,
            presa_vista: false,
            empurrao_da_presa: px(0.),
            altura_da_presa: Default::default(),
            recorte_da_presa: Default::default(),
            inicial_em: Default::default(),
            alturas: Default::default(),
        };
        if let Some(chat) = chat {
            self.preparar_composer(&mut painel, None, Some(chat), window, cx);
        }
        // O painel que nasce aparece pronto (o aberto ao lado entra pelo fade do cartão).
        painel.troca_vista = painel.troca;
        painel
    }

    /// Troca a conversa de um painel guardando o rascunho da anterior.
    fn preparar_composer(
        &mut self,
        painel: &mut Painel,
        antigo: Option<String>,
        novo: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let texto = painel.composer.read(cx).value().to_string();
        if let Some(antigo) = antigo {
            // Quem lia o meio de uma resposta não perde o lugar ao trocar de aba: a âncora (o item
            // no alto e quanto dele já subiu) volta com o chat. No fim, nada a guardar.
            let ancora = (!painel.seguindo)
                .then(|| super::mensagens::ancora_de(&painel.posicoes.borrow(), -painel.rolagem.offset().y))
                .flatten();
            match ancora {
                Some(ancora) => painel.ancoras.insert(antigo.clone(), ancora),
                None => painel.ancoras.remove(&antigo),
            };
            self.guardar_rascunho(antigo, texto, cx);
        }
        let rascunho = novo
            .as_ref()
            .and_then(|c| self.rascunhos.remove(c))
            .unwrap_or_default();
        // "Mensagem", com pasta ou sem (protótipo Linear, 25/11/2026). E se o chat tem resposta
        // que você não viu, até quando ele estava lido.
        let (_com_pasta, tamanho, novidade, itens) = novo
            .as_ref()
            .and_then(|id| {
                let m = self.motor.as_ref()?.read(cx);
                let chat = m.chat(id)?;
                let novidade = m.nao_lido(chat).then_some(chat.lido_em);
                let tamanho = tamanho_da_conversa(chat.itens.len(), m.parcial(id).is_some());
                Some((!m.sem_pasta(chat), tamanho, novidade, chat.itens.len()))
            })
            .unwrap_or((false, 0, None, 0));
        let dica = tr!("Mensagem");
        // As menções do rascunho voltam como pílulas (dono, 16/11/2026).
        let pasta = novo.as_ref().and_then(|id| self.motor.as_ref()?.read(cx).chat(id).map(|c| c.cwd.clone()));
        let conteudo = match &pasta {
            Some(pasta) => super::composer::conteudo_com_mencoes(&rascunho, pasta),
            None => rascunho.into(),
        };
        painel.composer.update(cx, |c, cx| {
            c.set_value(conteudo, window, cx);
            c.set_placeholder(dica.clone(), window, cx);
        });
        painel.dica_caixa = dica;
        // Trocar de chat tira a oferta de continuar depois do Esc (item 6.2).
        if let (Some(antigo), Some(motor)) = (painel.chat.clone(), self.motor.clone()) {
            motor.update(cx, |m, _| m.esquecer_parada_por_voce(&antigo));
        }
        // Abrir não marca mais como lido: o chat só conta como lido com o fim à vista (ou depois do
        // Ctrl+End), e "não lido" passa a querer dizer "não vi" (rodada de uso, item 2.2).
        // Com novidade, a conversa abre no começo da resposta nova (se ela não couber na tela) e o
        // separador "Novo" marca onde ela começa; sem novidade, onde você parou de ler neste painel.
        let ancora = novo.as_ref().and_then(|id| painel.ancoras.remove(id));
        painel.alvo = match (novidade, ancora) {
            (Some(_), _) => Some(super::mensagens::AlvoDeAbertura::InicioDaResposta),
            (None, Some(ancora)) => Some(super::mensagens::AlvoDeAbertura::Ancora(ancora)),
            (None, None) => None,
        };
        painel.novo_desde = novidade;
        painel.posicoes.borrow_mut().clear();
        painel.chat = novo;
        painel.mostrar = super::mensagens::ITENS_NA_TELA;
        painel.mostrar_historico = crate::importar::ITENS_POR_VEZ;
        painel.preservar_topo = None;
        painel.altura_conteudo = px(0.);
        painel.fila_aberta = false;
        // Com um alvo, o painel não segue o fim (seguir marcaria como lido); o primeiro quadro
        // ainda mostra o fim, e o seguinte já vai ao alvo. A pílula diz "Novas mensagens" só com
        // novidade.
        painel.seguindo = painel.alvo.is_none();
        painel.leitura.marcar_vista(if novidade.is_some() { (0, 0) } else { (itens, 0) });
        painel.rolagem.scroll_to_bottom();
        painel.base_animacao = tamanho;
        painel.vistos = tamanho;
        painel.pilula_vista = false;
        // A conversa nova entra com fade (uma vez), e o que a casca mostra dela entra junto.
        painel.troca += 1;
        painel.ja_vistos.borrow_mut().esquecer();
    }

    /// O fundo da caixa de cada painel: com um pedido aberto, o que escrever ali faz com ele
    /// (`composer::pede_na_caixa`); logo depois de um Esc, "O que fazer em vez disso? Enter
    /// continua"; com a sugestão da próxima mensagem, ela e o Tab que a aceita; fora disso, o
    /// texto de sempre (item 6.2).
    pub(super) fn acertar_dicas_das_caixas(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(motor) = self.motor.clone() else {
            return;
        };
        for painel in &mut self.paineis {
            let Some(chat) = painel.chat.clone() else {
                continue;
            };
            let (pedido, parou, sugestao) = {
                let m = motor.read(cx);
                (super::composer::pede_na_caixa(super::composer::enter_no_turno(m, &chat)), m.parou_por_voce(&chat), m.sugestao(&chat).map(str::to_string))
            };
            let dica: SharedString = if let Some(pedido) = pedido {
                pedido
            } else if parou {
                tr!("O que fazer em vez disso? Enter continua")
            } else if let Some(sugestao) = sugestao {
                format!("{sugestao}  ·  Tab").into()
            } else {
                tr!("Mensagem")
            };
            if painel.dica_caixa != dica {
                painel.dica_caixa = dica.clone();
                painel.composer.update(cx, |c, cx| c.set_placeholder(dica, window, cx));
            }
        }
    }

    /// Envia o que está na caixa do painel e, se foi mesmo (a caixa esvaziou e os anexos saíram;
    /// completar um comando de barra não conta), sobe a geração do pulso do enviar.
    pub(super) fn enviar_do_painel(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(composer) = self.paineis.iter().find(|p| p.id == id).map(|p| p.composer.clone()) else {
            return;
        };
        let chat = self.selecionado.clone();
        // A conversa de um subagente é só para ler (a caixa nem aparece nela).
        if chat.as_deref().is_some_and(|c| crate::motor::subconversa::partes_do_id(c).is_some()) {
            return;
        }
        let anexos = |this: &Self| {
            chat.as_ref().is_some_and(|c| this.anexos.get(c).is_some_and(|a| !a.is_empty()))
        };
        let tinha = !composer.read(cx).value().trim().is_empty() || anexos(self);
        self.enviar(window, cx);
        let foi = tinha && composer.read(cx).value().is_empty() && !anexos(self);
        if foi && let Some(p) = self.paineis.iter_mut().find(|p| p.id == id) {
            p.envios += 1;
        }
    }

    /// Manda o que está na caixa do painel, agora ou pela fila (`enter_manda_depois`). `no_outro`: do
    /// jeito que não é o de "Enter durante resposta" (o Ctrl+Enter).
    pub(super) fn enviar_pela_caixa(&mut self, painel: u64, no_outro: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.ativar_painel(painel, cx);
        if self.enter_manda_depois(painel, no_outro, cx) {
            self.enviar_depois(painel, window, cx);
        } else {
            self.enviar_do_painel(painel, window, cx);
        }
    }

    /// Com "Enviar com: Ctrl+Enter", o Enter da caixa antes de chegar ao campo (que envia nele).
    /// Devolve se foi tratado aqui.
    pub(super) fn enter_da_caixa(&mut self, painel: u64, enter: &gpui_kit::component::input::Enter, menu: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        use crate::opcoes::EnterDaCaixa;
        let Some(composer) = self.paineis.iter().find(|p| p.id == painel).map(|p| p.composer.clone()) else {
            return false;
        };
        let vazia = composer.read(cx).value().trim().is_empty();
        match crate::opcoes::enter_da_caixa(self.enviar_com(cx), enter.secondary, enter.shift, vazia, menu) {
            EnterDaCaixa::DoCampo => return false,
            EnterDaCaixa::QuebraALinha => composer.update(cx, |c, cx| c.insert("\n", window, cx)),
            EnterDaCaixa::Envia => self.enviar_pela_caixa(painel, false, window, cx),
        }
        true
    }

    /// A tecla que envia, das Configurações.
    pub(super) fn enviar_com(&self, cx: &App) -> crate::escolhas::EnviarCom {
        self.motor.as_ref().map(|m| m.read(cx).config.enviar_com).unwrap_or_default()
    }

    /// Composer do painel ativo.
    pub(super) fn composer_ativo(&self) -> Option<Entity<TextareaState>> {
        self.paineis.get(self.ativo).map(|p| p.composer.clone())
    }

    /// As Ideias, os Bots ou o navegador na janela inteira cobrem as conversas: os atalhos delas não
    /// agem no que não está à vista (o Ctrl+W fechava a aba escondida, e o Esc parava a resposta).
    pub(super) fn tela_na_frente(&self) -> bool {
        self.quadro.is_some() || self.time.is_some() || self.navegador.is_some()
    }

    /// Fecha a tela que cobre as conversas e devolve o cursor à caixa. Devolve se havia uma.
    pub(super) fn fechar_a_tela_da_frente(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.navegador.is_some() {
            self.fechar_navegador_cheio(window, cx);
        } else if self.quadro.is_some() || self.time.is_some() {
            self.fechar_quadro(window, cx);
        } else {
            return false;
        }
        true
    }

    /// Abrir uma conversa (da lista, de um aviso, de um cartão) tira da frente a tela que a cobre,
    /// sem mexer no cursor.
    fn largar_a_tela_da_frente(&mut self, cx: &mut Context<Self>) {
        if self.quadro.take().is_some() | self.time.take().is_some() {
            self.vista_da_lista.update(cx, |_, cx| cx.notify());
        }
        if self.navegador.take().is_some()
            && let Some(motor) = self.motor.clone()
        {
            motor.update(cx, |m, cx| m.devolver_paginas(cx));
        }
    }

    /// Depois de trocar o painel ativo: o cursor na caixa de outro painel traria o ativo de volta para
    /// ele (a caixa com o foco ativa o painel dela), como no clique de uma notificação, que abria a
    /// conversa certa e escrevia na antiga.
    fn trazer_o_cursor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let noutro = self
            .paineis
            .iter()
            .enumerate()
            .any(|(ix, p)| ix != self.ativo && p.composer.read(cx).focus_handle(cx).is_focused(window));
        if noutro {
            self.focar_composer(window, cx);
        }
    }

    /// Alt+1…4: põe o foco na caixa de mensagem do painel com esse número.
    pub(super) fn focar_painel(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(painel) = self.paineis.get(ix) else {
            return;
        };
        let id = painel.id;
        let foco = painel.composer.read(cx).focus_handle(cx);
        // Ir a um painel com as Ideias, os Bots ou o navegador na frente é voltar às conversas.
        self.fechar_a_tela_da_frente(window, cx);
        // A caixa pode estar embaixo de uma gaveta.
        if self.gaveta.take().is_some() {
            cx.notify();
        }
        window.focus(&foco, cx);
        self.ativar_painel(id, cx);
    }

    /// Qualquer clique num cartão ativa o painel, lembrando qual era o ativo antes.
    pub(super) fn clique_no_painel(&mut self, id: u64, cx: &mut Context<Self>) {
        self.ativo_antes_do_clique = self.paineis.get(self.ativo).map(|p| p.id);
        self.ativar_painel(id, cx);
    }

    pub(super) fn ativar_painel(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(ix) = self.paineis.iter().position(|p| p.id == id)
            && ix != self.ativo
        {
            self.ativo = ix;
            self.selecionado = self.paineis[ix].chat.clone();
            self.visitar_selecionado(cx);
            cx.notify();
        }
    }

    /// Chegar a um chat (abrir pela lista ou ativar o painel dele) solta o "marcar como não lido".
    pub(super) fn visitar_selecionado(&self, cx: &mut Context<Self>) {
        if let (Some(chat), Some(motor)) = (self.selecionado.as_deref(), self.motor.as_ref()) {
            motor.update(cx, |m, _| m.visitar(chat));
        }
    }

    /// Abre a conversa no painel ativo (ou num novo, se não houver nenhum).
    pub fn selecionar(&mut self, chat: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if chat.is_some() {
            self.largar_a_tela_da_frente(cx);
        }
        // Escolher o chat que já estava à vista (o clique na lista, no mesmo chat) não é visita.
        let ja_a_vista = chat.is_some() && chat == self.selecionado;
        // "Nova conversa ao lado": a conversa que o diálogo acabou de criar vai para um painel novo.
        if std::mem::take(&mut self.nova_ao_lado)
            && let Some(chat) = chat.clone().filter(|_| !self.paineis.is_empty() && self.cabe_outro_painel())
        {
            return self.abrir_ao_lado(chat, None, window, cx);
        }
        if self.paineis.is_empty() {
            let painel = self.criar_painel(chat.clone(), window, cx);
            self.paineis.push(painel);
            self.ativo = 0;
        } else {
            // Se a conversa já está aberta noutro painel, só ativa ele.
            if let Some(ix) = chat
                .as_ref()
                .and_then(|c| self.paineis.iter().position(|p| p.chat.as_ref() == Some(c)))
            {
                self.ativo = ix;
            } else {
                let ix = self.ativo.min(self.paineis.len() - 1);
                let mut painel = self.paineis.remove(ix);
                let antigo = painel.chat.clone();
                self.preparar_composer(&mut painel, antigo, chat.clone(), window, cx);
                self.paineis.insert(ix, painel);
                self.ativo = ix;
            }
        }
        self.selecionado = self.paineis[self.ativo].chat.clone();
        if !ja_a_vista {
            self.visitar_selecionado(cx);
        }
        // Só com o ativo já trocado: a gaveta devolve o foco à caixa dele (o foco na caixa
        // antiga, no quadro seguinte, ativaria de novo o painel antigo).
        self.recolher_gaveta_da_lista(window, cx);
        self.trazer_o_cursor(window, cx);
        // O chat que espera uma resposta já abre com o convite dela na caixa.
        self.acertar_dicas_das_caixas(window, cx);
        cx.notify();
    }

    /// Ainda cabe um painel a mais lado a lado: até 4, se a largura da janela der.
    pub(super) fn cabe_outro_painel(&self) -> bool {
        self.paineis.len() < self.orcamento.cabem
    }

    /// Abre a conversa num painel novo ao lado do ativo (ou de `perto`, do lado pedido).
    pub(super) fn abrir_ao_lado(
        &mut self,
        chat: String,
        perto: Option<(u64, Lado)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.largar_a_tela_da_frente(cx);
        if let Some(ix) = self.paineis.iter().position(|p| p.chat.as_deref() == Some(chat.as_str())) {
            self.ativo = ix;
            self.selecionado = Some(chat);
        } else if !self.cabe_outro_painel() {
            let aviso = if self.paineis.len() >= MAX_PAINEIS {
                tr!("Cabem até {max} conversas lado a lado; feche uma para abrir outra.", max = MAX_PAINEIS).to_string()
            } else {
                tr!("Não cabe outro painel nesta largura. Aumente a janela ou feche um painel.").to_string()
            };
            window.push_notification(aviso, cx);
        } else {
            let (alvo, lado) = perto
                .and_then(|(id, lado)| Some((self.paineis.iter().position(|p| p.id == id)?, lado)))
                .unwrap_or((self.ativo, Lado::Direita));
            let ix = match lado {
                Lado::Esquerda => alvo,
                _ => (alvo + 1).min(self.paineis.len()),
            };
            let mut painel = self.criar_painel(Some(chat.clone()), window, cx);
            painel.entra = true;
            self.paineis.insert(ix, painel);
            self.ativo = ix;
            self.selecionado = Some(chat);
        }
        // Como em `selecionar`: a gaveta só fecha com o ativo certo, e o cursor vai junto.
        self.recolher_gaveta_da_lista(window, cx);
        self.trazer_o_cursor(window, cx);
        self.acertar_dicas_das_caixas(window, cx);
        cx.notify();
    }

    /// "Perguntar também ao Codex" (ou ao Claude): a mensagem da caixa vai para este chat e para um
    /// chat novo do outro agente, na mesma pasta, aberto num painel ao lado. São duas raias com o
    /// mesmo pedido, para comparar as respostas (referência do dono: 21st.dev, "Agent Lanes"). A
    /// raia nova só lê (ver `Motor::abrir_raia`).
    pub(super) fn enviar_aos_dois(&mut self, painel: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.ativar_painel(painel, cx);
        let (Some(motor), Some(chat), Some(composer)) = (self.motor.clone(), self.selecionado.clone(), self.composer_ativo()) else {
            return;
        };
        let texto = composer.read(cx).value().to_string();
        // Comando de barra é de um agente só.
        if texto.trim().is_empty() || texto.trim_start().starts_with('/') {
            return;
        }
        if !self.cabe_outro_painel() {
            window.push_notification(tr!("Não cabe outro painel para a segunda resposta. Aumente a janela ou feche um painel."), cx);
            return;
        }
        let raia = match motor.update(cx, |m, cx| m.abrir_raia(&chat, &texto, cx)) {
            Ok(id) => id,
            Err(erro) => {
                window.push_notification(super::componentes::aviso(super::componentes::Tom::Erro, tr!("Não abriu a segunda resposta: {erro}", erro = erro)), cx);
                return;
            }
        };
        // O mesmo que este chat vai receber: os anexos e o trecho citado, que o `enviar` gasta.
        let anexos = self.anexos.get(&chat).cloned().unwrap_or_default();
        let pedido = match self.citacoes.get(&chat) {
            Some(trecho) => super::composer::com_citacao(trecho, &texto),
            None => texto,
        };
        self.enviar(window, cx);
        motor.update(cx, |m, cx| m.enviar_do_usuario(&raia, pedido, anexos, crate::modelo::Reforco::default(), cx));
        self.abrir_ao_lado(raia, Some((painel, Lado::Direita)), window, cx);
        // O foco fica onde o usuário estava escrevendo.
        self.ativar_painel(painel, cx);
        self.trazer_o_cursor(window, cx);
    }

    pub(super) fn fechar_painel(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(ix) = self.paineis.iter().position(|p| p.id == id) else {
            return;
        };
        let painel = self.paineis.remove(ix);
        // As abas do painel vão para o Ctrl+Shift+T, a que estava à vista por último.
        for aba in painel.abas.iter().filter(|a| painel.chat.as_ref() != Some(*a)) {
            lembrar_fechada(&mut self.abas_fechadas, aba);
        }
        if let Some(chat) = painel.chat {
            lembrar_fechada(&mut self.abas_fechadas, &chat);
            let texto = painel.composer.read(cx).value().to_string();
            self.guardar_rascunho(chat, texto, cx);
        }
        self.ativo = ativo_apos_fechar(self.ativo, ix, self.paineis.len());
        self.selecionado = self.paineis.get(self.ativo).and_then(|p| p.chat.clone());
        cx.notify();
    }

    /// Ctrl+W: fecha a aba à vista do painel ativo; na última aba, fecha o painel (a conversa
    /// continua na lista) e põe o cursor na caixa do que fica ativo. Com as Ideias, os Bots ou o
    /// navegador na frente, é essa tela que fecha.
    pub(super) fn fechar_painel_ativo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.fechar_a_tela_da_frente(window, cx) {
            return;
        }
        let Some(painel) = self.paineis.get(self.ativo) else {
            return;
        };
        let id = painel.id;
        let chat = painel.chat.clone().filter(|_| painel.abas.len() > 1);
        // Pelo teclado não há "painel ativo antes do clique" para voltar.
        self.ativo_antes_do_clique = None;
        match chat {
            Some(chat) => self.fechar_aba_do_usuario(id, &chat, window, cx),
            None => {
                // A última aba: o painel fecha, e o turno do chat para como no × da aba.
                if let Some(chat) = self.paineis.iter().find(|p| p.id == id).and_then(|p| p.chat.clone()) {
                    self.fechar_parando(id, &chat, |this, id, _, window, cx| this.fechar_e_focar(id, window, cx), window, cx);
                } else {
                    self.fechar_e_focar(id, window, cx);
                }
            }
        }
    }

    /// Ctrl+Tab (`passo` 1) e Ctrl+Shift+Tab (-1): a aba vizinha do painel ativo, dando a volta.
    pub(super) fn andar_nas_abas(&mut self, passo: i32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(painel) = self.paineis.get(self.ativo).filter(|_| !self.tela_na_frente()) else {
            return;
        };
        let (id, n) = (painel.id, painel.abas.len() as i32);
        if n < 2 {
            return;
        }
        let atual = painel.chat.as_ref().and_then(|c| painel.abas.iter().position(|a| a == c)).unwrap_or(0) as i32;
        let alvo = painel.abas[(atual + passo).rem_euclid(n) as usize].clone();
        self.abrir_aba(id, alvo, window, cx);
        self.focar_composer(window, cx);
    }

    /// Ctrl+Shift+T: a última aba fechada volta no painel ativo (a que já está aberta, ou que não
    /// existe mais, é pulada).
    pub(super) fn reabrir_aba(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(motor) = self.motor.clone() else { return };
        while let Some(chat) = self.abas_fechadas.pop() {
            let aberta = self.paineis.iter().any(|p| p.abas.contains(&chat) || p.chat.as_ref() == Some(&chat));
            if aberta || motor.read(cx).chat(&chat).is_none() {
                continue;
            }
            self.selecionar(Some(chat), window, cx);
            self.focar_composer(window, cx);
            return;
        }
        window.push_notification(super::componentes::aviso(super::componentes::Tom::Info, tr!("Nenhuma aba fechada para reabrir")), cx);
    }

    /// Ctrl+Shift+C: a última resposta do chat à vista vai para a área de transferência.
    pub(super) fn copiar_ultima_resposta(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tela_na_frente() {
            return;
        }
        let Some(motor) = self.motor.clone() else { return };
        let chat = self.paineis.get(self.ativo).and_then(|p| p.chat.clone());
        let texto = chat.and_then(|id| {
            motor.read(cx).chat(&id)?.itens.iter().rev().find_map(|item| match item {
                crate::modelo::Item::Assistente { texto, .. } if !texto.trim().is_empty() => Some(texto.trim().to_string()),
                _ => None,
            })
        });
        let aviso = match texto {
            Some(texto) => {
                cx.write_to_clipboard(ClipboardItem::new_string(texto));
                tr!("Última resposta copiada")
            }
            None => tr!("Esta conversa ainda não tem resposta para copiar"),
        };
        window.push_notification(super::componentes::aviso(super::componentes::Tom::Info, aviso), cx);
    }

    /// Abre numa aba do painel a conversa inteira do subagente que a chamada `chamada` do chat
    /// `chat` abriu, só para ler: o motor a monta com o arquivo que o Claude Code gravou. A aba do
    /// chat continua no painel; se a conversa já está à vista noutro painel, só ativa ele.
    pub(super) fn abrir_subagente(&mut self, painel_id: u64, chat: String, chamada: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(motor) = self.motor.clone() else {
            return;
        };
        let Some(id) = motor.update(cx, |m, cx| m.abrir_subconversa(&chat, &chamada, cx)) else {
            return;
        };
        self.abrir_aba(painel_id, id, window, cx);
    }

    /// Chamado a cada `render`, depois do `acertar_abas`: a conversa de subagente que não está
    /// mais em aba nenhuma sai da memória do motor (o arquivo dela continua no Claude Code).
    pub(super) fn soltar_subconversas(&mut self, cx: &mut Context<Self>) {
        let Some(motor) = self.motor.clone() else {
            return;
        };
        let sem_aba: Vec<String> = motor
            .read(cx)
            .subconversas_abertas()
            .filter(|id| !self.paineis.iter().any(|p| p.chat.as_deref() == Some(*id) || p.abas.iter().any(|a| a.as_str() == *id)))
            .filter(|id| motor.read(cx).subconversa_do_mapa() != Some(*id))
            .map(str::to_string)
            .collect();
        if !sem_aba.is_empty() {
            motor.update(cx, |m, _| sem_aba.iter().for_each(|id| m.fechar_subconversa(id)));
        }
    }

    /// Um chat que outro chamou aparece numa aba do painel ativo, de fundo: o que está à vista fica
    /// como está, e a aba mostra o estado pelo contorno. Já à vista ou já aba, nada; sem painel,
    /// abre como qualquer chat.
    pub(super) fn trazer_aba(&mut self, chat: String, window: &mut Window, cx: &mut Context<Self>) {
        let vistas: Vec<(Option<&str>, &[String])> =
            self.paineis.iter().map(|p| (p.chat.as_deref(), p.abas.as_slice())).collect();
        match onde_entra_a_aba(&chat, &vistas, self.ativo) {
            LugarDaAba::JaTem => {}
            LugarDaAba::Fundo(ix) => {
                self.paineis[ix].abas.push(chat);
                // Passou de `MAX_ABAS`: a mais antiga que não está à vista sai (`acertar_abas`).
                if let Some(motor) = self.motor.clone() {
                    self.acertar_abas(motor.read(cx));
                }
                cx.notify();
            }
            LugarDaAba::Abrir => self.selecionar(Some(chat), window, cx),
        }
    }

    /// O Enter (ou o Ctrl+Enter, `secondary`) do painel manda depois, para a fila? Com "Enter vai
    /// para a fila" ligado os dois se trocam, só onde o turno recebe mensagem (`opcoes::manda_depois`).
    pub(super) fn enter_manda_depois(&self, painel: u64, secondary: bool, cx: &App) -> bool {
        let Some(motor) = self.motor.as_ref().map(|m| m.read(cx)) else {
            return secondary;
        };
        let recebe = self
            .paineis
            .iter()
            .find(|p| p.id == painel)
            .and_then(|p| p.chat.as_deref())
            .is_some_and(|chat| matches!(super::composer::enter_no_turno(motor, chat), super::composer::Enter::Dirige));
        crate::opcoes::manda_depois(motor.config.enter_na_fila, secondary, recebe)
    }

    /// Clique numa aba que não está à vista: o painel passa a mostrar esse chat.
    pub(super) fn abrir_aba(&mut self, painel_id: u64, chat: String, window: &mut Window, cx: &mut Context<Self>) {
        self.ativar_painel(painel_id, cx);
        self.selecionar(Some(chat), window, cx);
    }

    /// O × da aba e o Ctrl+W: fecha a aba e, com "Fechar a aba para o chat" ligado, para o turno do
    /// chat que está trabalhando e não continua à vista noutro painel ou aba (pelo mesmo caminho
    /// do botão Parar). Se parar derrubaria agentes em segundo plano, pergunta antes. Soltar a aba
    /// em outro painel e arquivar não passam por aqui: o chat segue trabalhando.
    pub(super) fn fechar_aba_do_usuario(&mut self, painel_id: u64, chat: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.fechar_parando(painel_id, chat, Self::fechar_aba, window, cx);
    }

    /// O fechar de `fechar_aba_do_usuario` com o jeito de fechar à escolha (`fechar`: a aba, ou o
    /// painel inteiro no Ctrl+W da última aba).
    fn fechar_parando(
        &mut self,
        painel_id: u64,
        chat: &str,
        fechar: fn(&mut Self, u64, &str, &mut Window, &mut Context<Self>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(motor) = self.motor.clone() else {
            return fechar(self, painel_id, chat, window, cx);
        };
        let (ligada, rodando, custa_caro, agentes) = {
            let m = motor.read(cx);
            (
                // A frente e a conversa em "Até terminar" seguem sem ninguém olhando: é para isso
                // que servem, e a aba delas é só uma espiada.
                m.config.fechar_aba_para_o_chat && !m.fica_rodando_sem_aba(chat),
                matches!(m.execucao(chat), crate::modelo::Execucao::Rodando { .. }),
                m.parar_custa_caro(chat),
                m.agentes_no_fundo(chat),
            )
        };
        let continua = self
            .paineis
            .iter()
            .any(|p| p.id != painel_id && (p.chat.as_deref() == Some(chat) || p.abas.iter().any(|a| a == chat)));
        match ao_fechar_a_aba(ligada, rodando, continua, custa_caro) {
            AoFecharAAba::SoFecha => fechar(self, painel_id, chat, window, cx),
            AoFecharAAba::Para => {
                motor.update(cx, |m, cx| m.parar(chat, cx));
                fechar(self, painel_id, chat, window, cx);
            }
            AoFecharAAba::Pergunta => {
                let (fraca, chat) = (cx.weak_entity(), chat.to_string());
                let quem = if agentes == 1 { tr!("o agente") } else { tr!("os {n} agentes", n = agentes) };
                let texto = if agentes > 0 {
                    tr!("Fechar esta aba para a resposta e {quem} em segundo plano. O que parou fica em Esperando você, com o botão Retomar.", quem = quem)
                } else {
                    tr!("Fechar esta aba para a resposta inteira, com o que roda em segundo plano. O que parou fica em Esperando você, com o botão Retomar.")
                };
                super::componentes::confirmar(
                    super::componentes::Confirmacao {
                        tom: super::componentes::TomConfirmacao::Atencao,
                        icone: Lucide::TriangleAlert.into(),
                        titulo: tr!("Parar esta conversa?"),
                        texto: texto.into(),
                        detalhes: Vec::new(),
                        ok: tr!("Fechar e parar"),
                        cancelar: tr!("Manter a aba"),
                        ok_perigo: true,
                    },
                    move |window, cx| {
                        let (motor, chat) = (motor.clone(), chat.clone());
                        let _ = fraca.update(cx, |this, cx| {
                            motor.update(cx, |m, cx| m.parar(&chat, cx));
                            fechar(this, painel_id, &chat, window, cx);
                        });
                    },
                    None,
                    window,
                    cx,
                );
            }
        }
    }

    /// Fecha uma aba do painel (a conversa continua na lista). Se era a que estava à vista, o
    /// painel mostra a vizinha (a de antes; sem ela, a de depois); se era a última, o painel fecha.
    pub(super) fn fechar_aba(&mut self, painel_id: u64, chat: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(painel) = self.paineis.iter_mut().find(|p| p.id == painel_id) else {
            return;
        };
        let a_vista = painel.chat.as_deref() == Some(chat);
        let lugar = painel.abas.iter().position(|a| a == chat);
        painel.abas.retain(|a| a != chat);
        lembrar_fechada(&mut self.abas_fechadas, chat);
        if !a_vista {
            cx.notify();
            return;
        }
        // A vizinha que passa a aparecer: a de antes ou, sem ela, a primeira; nunca um chat que já
        // está à vista noutro painel (um chat só aparece num lugar).
        let restantes = painel.abas.clone();
        let a_vista_noutro =
            |id: &String| self.paineis.iter().any(|p| p.id != painel_id && p.chat.as_ref() == Some(id));
        let vizinha = lugar
            .and_then(|i| restantes.get(i.saturating_sub(1)))
            .filter(|id| !a_vista_noutro(id))
            .or_else(|| restantes.iter().find(|id| !a_vista_noutro(id)))
            .cloned();
        match vizinha {
            Some(vizinha) => self.abrir_aba(painel_id, vizinha, window, cx),
            None => self.fechar_painel_clicado(painel_id, window, cx),
        }
    }

    /// Chamado a cada `render`: cada painel tem o chat à vista entre as abas, sem aba de chat que
    /// sumiu, e no máximo `MAX_ABAS` (a mais antiga que não está à vista sai primeiro).
    pub(super) fn acertar_abas(&mut self, motor: &crate::motor::Motor) {
        // O que cada painel mostra agora: um chat à vista num painel não fica como aba de fundo
        // em outro (a aba não abriria: um chat só aparece num lugar por vez).
        let a_vista: Vec<(u64, String)> = self.paineis.iter().filter_map(|p| Some((p.id, p.chat.clone()?))).collect();
        for painel in &mut self.paineis {
            let id_do_painel = painel.id;
            painel.abas.retain(|id| {
                motor.chat(id).is_some() && !a_vista.iter().any(|(outro, chat)| *outro != id_do_painel && chat == id)
            });
            // Sem chat à vista (o painel vazio que sobra quando o último chat sai), sem abas.
            if painel.chat.is_none() {
                painel.abas.clear();
            }
            if let Some(chat) = &painel.chat
                && !painel.abas.contains(chat)
            {
                painel.abas.push(chat.clone());
            }
            while painel.abas.len() > MAX_ABAS {
                let Some(velha) = painel.abas.iter().position(|a| Some(a) != painel.chat.as_ref()) else {
                    break;
                };
                painel.abas.remove(velha);
            }
        }
    }

    /// Fecha o painel pelo teclado ou pelo menu e põe o foco na caixa do que fica ativo.
    pub(super) fn fechar_e_focar(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.fechar_painel(id, cx);
        if !self.paineis.is_empty() {
            self.focar_painel(self.ativo, window, cx);
        }
    }

    /// "Nova conversa ao lado": um chat novo na hora, como o "+" (na pasta do chat deste painel),
    /// aberto num painel novo (`selecionar` consome a marca). O dono viu a paleta de pastas aqui
    /// e disse "tá o antigo ainda" (13/11/2026). Só sem ter de onde tirar a pasta a paleta
    /// pergunta; fechada sem criar nada, a marca cai.
    // Saiu do menu do painel no Linear (25/11/2026, a pedido do dono); fica para o "+" ou a paleta.
    #[allow(dead_code)]
    pub(super) fn nova_conversa_ao_lado(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.nova_ao_lado = true;
        self.novo_chat_direto(window, cx);
        if !self.nova_ao_lado {
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(std::time::Duration::from_millis(300)).await;
                let segue = this.update_in(cx, |this, window, cx| {
                    let aberto = this.nova_ao_lado && window.has_active_dialog(cx);
                    if !aberto {
                        this.nova_ao_lado = false;
                    }
                    aberto
                });
                if !matches!(segue, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    /// Ctrl+PgUp e Ctrl+PgDn: o foco vai para a caixa do painel vizinho, dando a volta nas pontas.
    pub(super) fn painel_vizinho(&mut self, passo: isize, window: &mut Window, cx: &mut Context<Self>) {
        let n = self.paineis.len() as isize;
        if n > 1 && !self.tela_na_frente() {
            let ix = (self.ativo as isize + passo).rem_euclid(n) as usize;
            self.focar_painel(ix, window, cx);
        }
    }

    /// Ctrl+Shift+PgUp e Ctrl+Shift+PgDn: o painel ativo troca de lugar com o vizinho.
    pub(super) fn mover_painel(&mut self, passo: isize, cx: &mut Context<Self>) {
        if let Some(id) = self.paineis.get(self.ativo).filter(|_| !self.tela_na_frente()).map(|p| p.id) {
            self.mover_este_painel(id, passo, cx);
        }
    }

    /// Maximiza o painel ativo, ou devolve o arranjo (Ctrl+Shift+Enter e o menu do painel).
    pub(super) fn alternar_maximizado_ativo(&mut self, cx: &mut Context<Self>) {
        let Some(ativo) = self.paineis.get(self.ativo).filter(|_| !self.tela_na_frente()).map(|p| p.id) else {
            return;
        };
        self.maximizado = alternar_maximizado(self.maximizado, ativo, self.paineis.len());
        cx.notify();
    }

    /// Devolve o arranjo (o Esc de um painel maximizado).
    pub(super) fn sair_do_maximizado(&mut self, cx: &mut Context<Self>) {
        if self.maximizado.take().is_some() {
            cx.notify();
        }
    }

    /// O maximizado acompanha o painel ativo (Alt+2 com um painel maximizado mostra o 2º, e ele
    /// passa a ser o maximizado) e some quando já não há dois painéis.
    pub(super) fn normalizar_maximizado(&mut self) {
        if self.paineis.len() < 2 {
            self.maximizado = None;
        } else if self.maximizado.is_some() {
            self.maximizado = self.paineis.get(self.ativo).map(|p| p.id);
        }
    }

    /// O painel `ix` encosta na borda da direita da janela: é o último à vista e a direita não
    /// está ancorada ao lado das conversas. É ali que os anéis de uso flutuam.
    pub(super) fn painel_na_borda_da_janela(&self, ix: usize) -> bool {
        !self.direita_visivel() && self.ultima_conversa(ix)
    }

    /// O painel `ix` é a última conversa à vista: os botões da janela moram nele, com a direita
    /// aberta ou não (protótipo Linear, 25/11/2026).
    pub(super) fn ultima_conversa(&self, ix: usize) -> bool {
        let ids: Vec<u64> = self.paineis.iter().map(|p| p.id).collect();
        paineis_a_mostrar(&ids, self.maximizado).last() == Some(&ix)
    }

    /// A aba à vista do painel ativo vai para o painel vizinho do `lado` (Alt+PgUp/PgDn) ou, com
    /// `dividir`, abre num painel novo do lado (Alt+Shift+PgUp/PgDn). Faz o mesmo que soltar a aba
    /// ali com o mouse.
    pub(super) fn mover_aba_do_ativo(&mut self, lado: Lado, dividir: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((origem, Some(chat), com_outras)) =
            self.paineis.get(self.ativo).filter(|_| !self.tela_na_frente()).map(|p| (p.id, p.chat.clone(), p.abas.len() > 1))
        else {
            return;
        };
        let ids: Vec<u64> = self.paineis.iter().map(|p| p.id).collect();
        let cabe = self.cabe_outro_painel();
        let destino = if dividir {
            divisao_da_aba(&ids, origem, lado, cabe, com_outras)
        } else {
            destino_da_aba(&ids, origem, lado, cabe, com_outras)
        };
        let Some((painel, efeito)) = destino else {
            return;
        };
        let arrasto = ArrastoChat { chat, titulo: SharedString::default(), de_painel: Some(origem) };
        self.soltar(&arrasto, painel, efeito, window, cx);
    }

    /// O painel `id` anda `passo` casas (o menu "⋯" e os atalhos), e fica ativo.
    pub(super) fn mover_este_painel(&mut self, id: u64, passo: isize, cx: &mut Context<Self>) {
        let Some(de) = self.paineis.iter().position(|p| p.id == id) else {
            return;
        };
        let Some(para) = destino_ao_mover(de, passo, self.paineis.len()) else {
            return;
        };
        let movido = self.paineis.remove(de);
        self.paineis.insert(para, movido);
        self.ativo = para;
        self.selecionado = self.paineis[para].chat.clone();
        cx.notify();
    }

    /// Guarda a medida do cartão do painel quando ela muda de nível ou de faixa: no quadro
    /// seguinte, porque avisar a janela durante o desenho não a redesenha.
    pub(super) fn medir_painel(
        janela: WeakEntity<Janela>,
        painel: u64,
        atual: MedidaPainel,
    ) -> impl FnOnce(Bounds<Pixels>, &mut Window, &mut App) + 'static {
        move |limites, window, _| {
            let mut nova = atual;
            if !nova.atualizar(limites.size.width, window.rem_size()) {
                return;
            }
            window.on_next_frame(move |_, cx| {
                let _ = janela.update(cx, |this, cx| {
                    if let Some(p) = this.paineis.iter_mut().find(|p| p.id == painel) {
                        p.medida = nova;
                        cx.notify();
                    }
                });
            });
        }
    }

    /// × ou clique do meio na aba: o clique ativou o painel, então ao fechá-lo o ativo volta a
    /// ser o de antes, como ao fechar uma aba de fundo. Se o foco estava no painel fechado (ou
    /// sumiu com ele), vai para a caixa do que fica ativo, como no Ctrl+W.
    pub(super) fn fechar_painel_clicado(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let antes = self.ativo_antes_do_clique.take().filter(|a| *a != id);
        let tinha_foco = self.paineis.iter().find(|p| p.id == id).is_some_and(|p| {
            p.foco_aba.contains_focused(window, cx)
                || p.foco_esforco.contains_focused(window, cx)
                || p.composer.read(cx).focus_handle(cx).contains_focused(window, cx)
        });
        self.fechar_painel(id, cx);
        if let Some(ix) = antes.and_then(|a| self.paineis.iter().position(|p| p.id == a)) {
            self.ativo = ix;
            self.selecionado = self.paineis[ix].chat.clone();
        }
        if !self.paineis.is_empty() && (tinha_foco || window.focused(cx).is_none()) {
            self.focar_painel(self.ativo, window, cx);
        }
    }

    /// O que soltar a conversa no `lado` do painel faria agora.
    pub(super) fn efeito_soltura(&self, arrasto: &ArrastoChat, painel: u64, lado: Lado) -> Efeito {
        // Da lista, uma conversa já aberta noutro painel se comporta como a aba dele.
        let origem = self.origem_do_arrasto(arrasto);
        let ids: Vec<u64> = self.paineis.iter().map(|p| p.id).collect();
        let com_outras_abas =
            origem.and_then(|o| self.paineis.iter().find(|p| p.id == o)).is_some_and(|p| p.abas.len() > 1);
        efeito_de(&ids, origem, painel, lado, self.cabe_outro_painel(), com_outras_abas)
    }

    /// O painel em que a conversa arrastada já está: o da aba arrastada ou, vinda da lista, o que
    /// a mostra agora. A faixa da soltura e a soltura usam a mesma conta (com contas diferentes, a
    /// conversa da lista que estava à vista num painel de várias abas fechava o painel inteiro).
    fn origem_do_arrasto(&self, arrasto: &ArrastoChat) -> Option<u64> {
        arrasto.de_painel.filter(|id| self.paineis.iter().any(|p| p.id == *id)).or_else(|| {
            self.paineis.iter().find(|p| p.chat.as_deref() == Some(arrasto.chat.as_str())).map(|p| p.id)
        })
    }

    /// O painel de origem da conversa arrastada, se ele tem outras abas além dela.
    fn painel_com_outras_abas(&self, arrasto: &ArrastoChat) -> Option<u64> {
        let origem = self.origem_do_arrasto(arrasto)?;
        self.paineis
            .iter()
            .find(|p| p.id == origem && p.abas.len() > 1 && p.abas.contains(&arrasto.chat))
            .map(|p| p.id)
    }

    /// Solta uma conversa arrastada num painel fazendo o que a faixa mostrou.
    pub(super) fn soltar(
        &mut self,
        arrasto: &ArrastoChat,
        painel: u64,
        efeito: Efeito,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.alvo_arrasto = None;
        match efeito {
            Efeito::Nenhum => cx.notify(),
            Efeito::Abrir => self.selecionar(Some(arrasto.chat.clone()), window, cx),
            Efeito::AbrirAoLado(lado) => {
                // A aba que sai de um painel com outras abas: ele fica com as outras, e ela abre
                // num painel novo.
                if let Some(origem) = self.painel_com_outras_abas(arrasto) {
                    self.fechar_aba(origem, &arrasto.chat, window, cx);
                }
                self.abrir_ao_lado(arrasto.chat.clone(), Some((painel, lado)), window, cx)
            }
            // O painel inteiro muda de lugar.
            Efeito::Mover { origem, lado } => {
                let ids: Vec<u64> = self.paineis.iter().map(|p| p.id).collect();
                if let (Some(de), Some(ix)) = (
                    self.paineis.iter().position(|p| p.id == origem),
                    posicao_ao_mover(&ids, origem, painel, lado),
                ) {
                    let movido = self.paineis.remove(de);
                    let ix = ix.min(self.paineis.len());
                    self.paineis.insert(ix, movido);
                    self.ativo = ix;
                    self.selecionado = self.paineis[ix].chat.clone();
                }
                cx.notify();
            }
            Efeito::Trocar { origem, .. } => {
                // A conversa sai da origem antes (a aba, se o painel tem outras; senão o painel
                // inteiro): os índices andam, e o destino é achado de novo pelo id.
                if let Some(origem) = origem {
                    match self.painel_com_outras_abas(arrasto) {
                        Some(com_abas) if com_abas == origem => self.fechar_aba(origem, &arrasto.chat, window, cx),
                        _ => self.fechar_painel(origem, cx),
                    }
                }
                if let Some(ix) = self.paineis.iter().position(|p| p.id == painel) {
                    self.ativo = ix;
                }
                // Abre como mais uma aba do painel (as que já estavam ficam).
                self.selecionar(Some(arrasto.chat.clone()), window, cx);
            }
        }
    }

    /// Zona de soltura de um painel: guarda o lado sob o ponteiro e mostra o que vai acontecer.
    pub(super) fn zona_de_soltura(
        &self,
        painel: u64,
        conteudo: AnyElement,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let alvo = self
            .alvo_arrasto
            .filter(|(id, ..)| *id == painel)
            .map(|(_, _, efeito)| efeito);
        let abertos = self.paineis.len();
        let raio = crate::tema::raio_encostado(self.esquerda_do_painel(self.paineis.iter().position(|p| p.id == painel)));
        div()
            .id(("painel", painel as usize))
            .relative()
            .size_full()
            .child(conteudo)
            .on_drag_move(cx.listener(move |this, evento: &DragMoveEvent<ArrastoChat>, _, cx| {
                // A aba de origem fica marcada enquanto o arrasto dura (só a que está à vista: uma
                // aba compacta arrastada não traceja a vizinha).
                let arrasto = evento.drag(cx);
                let origem = arrasto
                    .de_painel
                    .filter(|id| this.paineis.iter().any(|p| p.id == *id && p.chat.as_deref() == Some(arrasto.chat.as_str())));
                if this.arrastando_aba != origem {
                    this.arrastando_aba = origem;
                    cx.notify();
                }
                let limites = evento.bounds;
                let x = evento.event.position.x;
                if !limites.contains(&evento.event.position) {
                    if this.alvo_arrasto.is_some_and(|(id, ..)| id == painel) {
                        this.alvo_arrasto = None;
                        cx.notify();
                    }
                    return;
                }
                let terco = limites.size.width / 3.;
                let lado = if x < limites.origin.x + terco {
                    Lado::Esquerda
                } else if x > limites.origin.x + terco * 2. {
                    Lado::Direita
                } else {
                    Lado::Centro
                };
                let novo = Some((painel, lado, this.efeito_soltura(evento.drag(cx), painel, lado)));
                if this.alvo_arrasto != novo {
                    this.alvo_arrasto = novo;
                    cx.notify();
                }
            }))
            .on_drop(cx.listener(move |this, arrasto: &ArrastoChat, window, cx| {
                this.arrastando_aba = None;
                let efeito = match this.alvo_arrasto.filter(|(id, ..)| *id == painel) {
                    Some((_, _, efeito)) => efeito,
                    None => this.efeito_soltura(arrasto, painel, Lado::Centro),
                };
                this.soltar(arrasto, painel, efeito, window, cx);
            }))
            .when_some(alvo.filter(|e| *e != Efeito::Nenhum), |s, efeito| {
                // Da borda, sem lugar para outro painel, a soltura troca e diz por quê.
                let detalhe = matches!(efeito, Efeito::Trocar { cheio: true, .. }).then(|| motivo_sem_lugar(abertos));
                s.child(
                    FormaSoltura::new(("soltura", painel as usize), Soltura::Conversa(efeito, detalhe))
                        .raio_esquerdo(raio),
                )
            })
    }
}

#[cfg(test)]
mod testes_soltura {
    use super::{Efeito, Lado, ativo_apos_fechar, destino_ao_mover, efeito_de, motivo_sem_lugar, posicao_ao_mover};

    const A: u64 = 1;
    const B: u64 = 2;
    const C: u64 = 3;
    const D: u64 = 4;

    #[test]
    fn sem_paineis_abre_no_lugar_vazio() {
        assert_eq!(efeito_de(&[], None, 0, Lado::Esquerda, true, false), Efeito::Abrir);
    }

    #[test]
    fn aba_no_meio_de_outro_painel_troca_e_fecha_a_origem() {
        assert_eq!(
            efeito_de(&[A, B, C], Some(A), B, Lado::Centro, true, false),
            Efeito::Trocar { origem: Some(A), cheio: false }
        );
    }

    #[test]
    fn soltar_no_proprio_painel_ou_onde_ja_esta_nao_faz_nada() {
        for lado in [Lado::Esquerda, Lado::Centro, Lado::Direita] {
            assert_eq!(efeito_de(&[A, B], Some(A), A, lado, true, false), Efeito::Nenhum);
        }
        // A já encosta na esquerda de B, e C na direita.
        assert_eq!(efeito_de(&[A, B, C], Some(A), B, Lado::Esquerda, true, false), Efeito::Nenhum);
        assert_eq!(efeito_de(&[A, B, C], Some(C), B, Lado::Direita, true, false), Efeito::Nenhum);
    }

    #[test]
    fn aba_na_borda_move_o_painel() {
        assert_eq!(
            efeito_de(&[A, B, C], Some(A), B, Lado::Direita, true, false),
            Efeito::Mover { origem: A, lado: Lado::Direita }
        );
        // Com 4 painéis mover continua valendo: não abre painel novo.
        assert_eq!(
            efeito_de(&[A, B, C, D], Some(D), A, Lado::Esquerda, false, false),
            Efeito::Mover { origem: D, lado: Lado::Esquerda }
        );
    }

    #[test]
    fn da_lista_abre_ao_lado_ou_troca_quando_nao_cabe() {
        assert_eq!(
            efeito_de(&[A, B], None, B, Lado::Direita, true, false),
            Efeito::AbrirAoLado(Lado::Direita)
        );
        assert_eq!(
            efeito_de(&[A, B, C, D], None, B, Lado::Direita, false, false),
            Efeito::Trocar { origem: None, cheio: true }
        );
        assert_eq!(
            efeito_de(&[A, B, C, D], None, B, Lado::Centro, false, false),
            Efeito::Trocar { origem: None, cheio: false }
        );
        // Origem que não está mais na tela conta como conversa da lista.
        assert_eq!(
            efeito_de(&[A, B], Some(9), A, Lado::Esquerda, true, false),
            Efeito::AbrirAoLado(Lado::Esquerda)
        );
    }

    #[test]
    fn posicao_ao_mover_conta_sem_a_origem() {
        // [A, B, C, D]: A para a direita de C fica [B, C, A, D].
        assert_eq!(posicao_ao_mover(&[A, B, C, D], A, C, Lado::Direita), Some(2));
        assert_eq!(posicao_ao_mover(&[A, B, C, D], D, A, Lado::Esquerda), Some(0));
        assert_eq!(posicao_ao_mover(&[A, B], A, 9, Lado::Esquerda), None);
    }

    #[test]
    fn mover_o_painel_para_nas_pontas() {
        assert_eq!(destino_ao_mover(0, 1, 3), Some(1));
        assert_eq!(destino_ao_mover(2, -1, 3), Some(1));
        assert_eq!(destino_ao_mover(0, -1, 3), None);
        assert_eq!(destino_ao_mover(2, 1, 3), None);
        assert_eq!(destino_ao_mover(0, 1, 1), None);
    }

    #[test]
    fn sem_lugar_diz_se_e_o_maximo_ou_a_largura() {
        assert_eq!(motivo_sem_lugar(4), "Já há 4 lado a lado");
        assert_eq!(motivo_sem_lugar(2), "Não cabe outro nesta largura");
    }

    #[test]
    fn fechar_a_esquerda_do_ativo_mantem_o_mesmo_painel_ativo() {
        // [A, B, C] com C ativo: fechar A deixa C (agora no índice 1) ativo.
        assert_eq!(ativo_apos_fechar(2, 0, 2), 1);
        // Fechar o ativo passa para o vizinho da direita, ou o da esquerda se era o último.
        assert_eq!(ativo_apos_fechar(0, 0, 2), 0);
        assert_eq!(ativo_apos_fechar(2, 2, 2), 1);
        assert_eq!(ativo_apos_fechar(1, 2, 2), 1);
        assert_eq!(ativo_apos_fechar(0, 0, 0), 0);
    }

    #[test]
    fn aba_de_painel_com_outras_abas_vira_painel_novo_na_borda() {
        // Na borda de outro painel e na do próprio, se couber mais um.
        assert_eq!(efeito_de(&[A, B], Some(A), B, Lado::Direita, true, true), Efeito::AbrirAoLado(Lado::Direita));
        assert_eq!(efeito_de(&[A, B], Some(A), A, Lado::Esquerda, true, true), Efeito::AbrirAoLado(Lado::Esquerda));
        // No meio de outro painel entra como aba dele; no meio do próprio, nada.
        assert_eq!(efeito_de(&[A, B], Some(A), B, Lado::Centro, true, true), Efeito::Trocar { origem: Some(A), cheio: false });
        assert_eq!(efeito_de(&[A, B], Some(A), A, Lado::Centro, true, true), Efeito::Nenhum);
    }

    #[test]
    fn aba_de_painel_com_outras_abas_sem_lugar_para_mais_um() {
        assert_eq!(efeito_de(&[A, B, C, D], Some(A), A, Lado::Direita, false, true), Efeito::Nenhum);
        assert_eq!(
            efeito_de(&[A, B, C, D], Some(A), B, Lado::Direita, false, true),
            Efeito::Trocar { origem: Some(A), cheio: true }
        );
    }
}

/// Guarda uma aba fechada para o Ctrl+Shift+T: sem repetir (a reaberta e fechada de novo vai
/// para o fim) e com as últimas 20.
fn lembrar_fechada(fechadas: &mut Vec<String>, chat: &str) {
    fechadas.retain(|c| c != chat);
    fechadas.push(chat.to_string());
    if fechadas.len() > 20 {
        fechadas.remove(0);
    }
}

/// Onde entra a aba de um chat que outro chat chamou (`Motor.chats_trazidos`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LugarDaAba {
    /// Já está à vista ou já é aba de algum painel: nada a fazer.
    JaTem,
    /// Aba de fundo no painel (a posição dele em `Janela.paineis`), sem trocar o que está à vista.
    Fundo(usize),
    /// Sem painel nenhum: abre como qualquer chat.
    Abrir,
}

/// Decide onde entra a aba do chat chamado por outro. `paineis`: o chat à vista e as abas de cada
/// painel, na ordem da janela; `ativo`: o painel ativo. A aba vai para o painel ativo (o primeiro,
/// se o ativo não existe mais).
pub(super) fn onde_entra_a_aba(chat: &str, paineis: &[(Option<&str>, &[String])], ativo: usize) -> LugarDaAba {
    if paineis.is_empty() {
        return LugarDaAba::Abrir;
    }
    if paineis.iter().any(|(a_vista, abas)| *a_vista == Some(chat) || abas.iter().any(|a| a == chat)) {
        return LugarDaAba::JaTem;
    }
    LugarDaAba::Fundo(if ativo < paineis.len() { ativo } else { 0 })
}

/// O que fechar a aba de um chat faz com o turno dele.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AoFecharAAba {
    /// Só fecha a aba (a conversa continua na lista).
    SoFecha,
    /// Fecha e para o turno, como o botão Parar.
    Para,
    /// Parar derrubaria agentes em segundo plano: pergunta antes, como o Esc armado.
    Pergunta,
}

/// Decide o que o fechar da aba faz. `rodando` é um turno de verdade em andamento (não o chat
/// esperando a resposta do usuário); `continua_a_vista` é o chat ainda à vista em outro painel ou
/// aba depois de fechar esta; `custa_caro` é o `Motor::parar_custa_caro`.
pub(super) fn ao_fechar_a_aba(ligada: bool, rodando: bool, continua_a_vista: bool, custa_caro: bool) -> AoFecharAAba {
    if !ligada || !rodando || continua_a_vista {
        return AoFecharAAba::SoFecha;
    }
    if custa_caro { AoFecharAAba::Pergunta } else { AoFecharAAba::Para }
}

#[cfg(test)]
mod testes_aba_trazida {
    use super::{AoFecharAAba, LugarDaAba, ao_fechar_a_aba, onde_entra_a_aba};

    fn abas(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn sem_painel_abre_normalmente() {
        assert_eq!(onde_entra_a_aba("x", &[], 0), LugarDaAba::Abrir);
    }

    #[test]
    fn chat_a_vista_ou_ja_aba_nao_faz_nada() {
        let (a, b) = (abas(&["c1", "c2"]), abas(&["c3"]));
        let paineis = [(Some("c1"), a.as_slice()), (Some("c3"), b.as_slice())];
        assert_eq!(onde_entra_a_aba("c1", &paineis, 0), LugarDaAba::JaTem, "à vista");
        assert_eq!(onde_entra_a_aba("c2", &paineis, 1), LugarDaAba::JaTem, "aba de outro painel");
        assert_eq!(onde_entra_a_aba("c3", &paineis, 0), LugarDaAba::JaTem);
    }

    #[test]
    fn chat_novo_entra_de_fundo_no_painel_ativo() {
        let (a, b) = (abas(&["c1"]), abas(&["c3"]));
        let paineis = [(Some("c1"), a.as_slice()), (Some("c3"), b.as_slice())];
        assert_eq!(onde_entra_a_aba("c9", &paineis, 1), LugarDaAba::Fundo(1));
        assert_eq!(onde_entra_a_aba("c9", &paineis, 0), LugarDaAba::Fundo(0));
        // O painel ativo que não existe mais: o primeiro.
        assert_eq!(onde_entra_a_aba("c9", &paineis, 7), LugarDaAba::Fundo(0));
    }

    #[test]
    fn fechar_a_aba_so_para_o_turno_que_roda_e_nao_aparece_em_outro_lugar() {
        use AoFecharAAba::*;
        assert_eq!(ao_fechar_a_aba(true, true, false, false), Para);
        assert_eq!(ao_fechar_a_aba(true, true, false, true), Pergunta, "derrubaria agentes");
        assert_eq!(ao_fechar_a_aba(false, true, false, false), SoFecha, "opção desligada");
        assert_eq!(ao_fechar_a_aba(true, false, false, false), SoFecha, "parado ou esperando você");
        assert_eq!(ao_fechar_a_aba(true, true, true, false), SoFecha, "continua à vista noutro lugar");
        assert_eq!(ao_fechar_a_aba(true, true, true, true), SoFecha);
    }
}

#[cfg(test)]
mod testes_teclado {
    use super::{Efeito, Lado, alternar_maximizado, destino_da_aba, paineis_a_mostrar};

    const A: u64 = 1;
    const B: u64 = 2;
    const C: u64 = 3;

    #[test]
    fn maximizar_mostra_so_o_painel_e_o_arranjo_volta_inteiro() {
        assert_eq!(paineis_a_mostrar(&[A, B, C], None), vec![0, 1, 2]);
        // Maximizado no jeito do VS Code: os outros continuam à vista (estreitos).
        assert_eq!(paineis_a_mostrar(&[A, B, C], Some(B)), vec![0, 1, 2]);
        // O painel maximizado que fechou (ou sobrou um só): tudo à vista, sem estado preso.
        assert_eq!(paineis_a_mostrar(&[A, B, C], Some(9)), vec![0, 1, 2]);
        assert_eq!(paineis_a_mostrar(&[A], Some(A)), vec![0]);
    }

    #[test]
    fn o_atalho_maximiza_o_ativo_e_repetido_volta() {
        assert_eq!(alternar_maximizado(None, B, 3), Some(B));
        assert_eq!(alternar_maximizado(Some(B), B, 3), None);
        // Maximizado outro e o ativo mudou: o atalho desfaz, não troca.
        assert_eq!(alternar_maximizado(Some(A), B, 3), None);
        // Com um painel só não há o que maximizar.
        assert_eq!(alternar_maximizado(None, A, 1), None);
    }

    #[test]
    fn mover_a_aba_vai_para_o_vizinho_e_na_ponta_abre_ao_lado() {
        // Há vizinho: a aba entra nele (e sai do painel de origem).
        assert_eq!(
            destino_da_aba(&[A, B, C], B, Lado::Direita, true, false),
            Some((C, Efeito::Trocar { origem: Some(B), cheio: false }))
        );
        assert_eq!(
            destino_da_aba(&[A, B, C], B, Lado::Esquerda, true, false),
            Some((A, Efeito::Trocar { origem: Some(B), cheio: false }))
        );
        // Na ponta, com outras abas e lugar: painel novo daquele lado.
        assert_eq!(destino_da_aba(&[A, B], B, Lado::Direita, true, true), Some((B, Efeito::AbrirAoLado(Lado::Direita))));
        // Na ponta com a única aba (esvaziaria o painel) ou sem lugar: nada.
        assert_eq!(destino_da_aba(&[A, B], B, Lado::Direita, true, false), None);
        assert_eq!(destino_da_aba(&[A, B], B, Lado::Direita, false, true), None);
        assert_eq!(destino_da_aba(&[A], A, Lado::Esquerda, true, false), None);
    }

    #[test]
    fn dividir_abre_painel_novo_so_se_o_painel_tem_outras_abas_e_cabe() {
        use super::divisao_da_aba;
        assert_eq!(divisao_da_aba(&[A, B], B, Lado::Esquerda, true, true), Some((B, Efeito::AbrirAoLado(Lado::Esquerda))));
        assert_eq!(divisao_da_aba(&[A, B], B, Lado::Esquerda, true, false), None);
        assert_eq!(divisao_da_aba(&[A, B], B, Lado::Esquerda, false, true), None);
    }
}
