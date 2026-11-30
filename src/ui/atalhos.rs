//! A tabela de atalhos do app: a mesma lista registra as teclas no keymap e preenche o diálogo
//! "Atalhos do teclado", então o que a tela mostra nunca desencontra do que o teclado faz. Cada
//! linha diz as teclas, a ação, o contexto, a parte do app e o que ela faz; rótulo vazio deixa a
//! linha fora da lista (a segunda tecla de uma mesma coisa, como o Ctrl++ do zoom).

use gpui_kit::component::{StyledExt as _, WindowExt as _, kbd::Kbd, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{
    busca_conversa,
    componentes::{CabecalhoDialogo, desenho_teclas},
    composer, visor_imagem,
};
use crate::tema::{Cores, Tipo as _, esp, r, raio};

/// A parte do app em que o atalho vale, na ordem das seções do diálogo.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Grupo {
    Conversa,
    Lista,
    Paineis,
    Janela,
}

impl Grupo {
    /// Na ordem em que as seções aparecem.
    pub const TODOS: [Grupo; 4] = [Grupo::Conversa, Grupo::Lista, Grupo::Paineis, Grupo::Janela];

    /// O título na língua de agora.
    pub fn nome(self) -> SharedString {
        SharedString::from(crate::i18n::traduzir(self.titulo()))
    }

    pub fn titulo(self) -> &'static str {
        match self {
            Grupo::Conversa => "Na conversa",
            Grupo::Lista => "Conversas",
            Grupo::Paineis => "Painéis",
            Grupo::Janela => "Janela",
        }
    }
}

/// Uma linha da tabela, do jeito que a lista a mostra.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Linha {
    /// A combinação como vai para o keymap ("ctrl-shift-n").
    pub teclas: &'static str,
    /// O que a lista desenha no lugar das teclas, separado por "+" ("Ctrl+1…9"); vazio desenha
    /// a própria combinação.
    pub exibir: &'static str,
    /// O que o atalho faz; vazio deixa a linha fora da lista.
    pub rotulo: &'static str,
    pub grupo: Grupo,
    /// Onde a tecla vale (o contexto do keymap); `None`, em todo o app. A paleta de comandos usa
    /// para apagar o que só existe num lugar que ela não alcança (o menu "/", o visor).
    pub contexto: Option<&'static str>,
}

impl Linha {
    /// As teclas uma a uma, para o desenho de tecla: o `exibir`, quando há, ou a combinação lida
    /// pelo kit (ctrl-shift-n vira Ctrl, Shift, N).
    pub fn partes(&self) -> Vec<SharedString> {
        if !self.exibir.is_empty() {
            return self.exibir.split('+').map(SharedString::from).collect();
        }
        match Keystroke::parse(self.teclas) {
            Ok(tecla) => Kbd::new(tecla).partes(),
            Err(_) => vec![SharedString::from(self.teclas)],
        }
    }
}

/// As combinações da tabela que são só modificadores, sem tecla: o keymap do GPUI não as conhece,
/// e quem as escuta é a janela (`Janela::modificadores_mudaram`). Ficam na tabela para aparecer
/// na lista de atalhos e na paleta.
pub const SO_MODIFICADORES: &[&str] = &["ctrl-alt"];

/// Registra as teclas no keymap e devolve as linhas da lista, de uma tabela só. A ordem importa:
/// uma combinação registrada depois ganha de uma anterior com o mesmo alcance (o Shift+Tab da
/// caixa ganha do recuo de linha do campo).
macro_rules! tabela {
    ($($teclas:literal, $acao:expr, $contexto:expr, $grupo:expr, $rotulo:expr, $exibir:expr;)*) => {
        /// Liga todos os atalhos do app (chamada uma vez, na abertura).
        pub fn ligar(cx: &mut App) {
            let mut teclas: Vec<KeyBinding> = Vec::new();
            $(
                // O que é só modificadores não é uma tecla do keymap (ver `SO_MODIFICADORES`).
                if !SO_MODIFICADORES.contains(&$teclas) {
                    teclas.push(KeyBinding::new($teclas, $acao, $contexto));
                }
            )*
            cx.bind_keys(teclas);
        }

        /// As linhas da tabela, na ordem em que foram registradas.
        pub fn linhas() -> Vec<Linha> {
            vec![$(Linha { teclas: $teclas, exibir: $exibir, rotulo: $rotulo, grupo: $grupo, contexto: $contexto }),*]
        }

        /// As ações da tabela, na ordem das linhas: a paleta de comandos dispara a da linha
        /// escolhida.
        pub fn acoes() -> Vec<Box<dyn Action>> {
            vec![$(Box::new($acao) as Box<dyn Action>),*]
        }
    };
}

tabela! {
    // ---------- na conversa ----------
    "escape", composer::PararTurno, Some("Caixa"), Grupo::Conversa, "Parar o turno (ou fechar o menu “/”, sem apagar o que foi escrito)", "";
    // Fora da caixa (um clique na conversa), o Esc também para o turno do painel ativo.
    "escape", composer::PararTurno, Some("Vitral"), Grupo::Conversa, "", "";
    // Registrado depois do shift-tab do campo (recuar a linha), ganha dele dentro da caixa. Só
    // no campo da mensagem: a busca de um popover da caixa continua recuando.
    "shift-tab", composer::AlternarModo, Some("Composer > Input"), Grupo::Conversa, "Passar para o próximo modo de permissão", "";
    // Só com a caixa vazia (o "Vazia" sai do contexto quando há texto): a seta continua movendo
    // o cursor enquanto se escreve.
    "up", super::EditarUltima, Some("Vazia > Input"), Grupo::Conversa, "Corrigir a última mensagem (caixa vazia)", "↑";
    // Com “Percorrer as enviadas” e a caixa com o texto trazido (o “Recordando” sai do contexto
    // quando o texto muda): ↑ vai à mais antiga, ↓ volta até a caixa vazia.
    "up", super::RecordarAnterior, Some("Recordando > Input"), Grupo::Conversa, "", "";
    "down", super::RecordarSeguinte, Some("Recordando > Input"), Grupo::Conversa, "", "";
    "ctrl-up", super::CorrigirUltima, Some("Composer > Input"), Grupo::Conversa, "Corrigir a última mensagem, com a caixa como estiver (útil com “Percorrer as enviadas”)", "Ctrl+↑";
    // Com o menu "/" à vista (o "Menu" só existe aí): as setas andam nele e o Tab completa. Fora
    // dele, as setas movem o cursor e o Tab segue o caminho de sempre.
    "up", composer::MenuAcima, Some("Menu > Input"), Grupo::Conversa, "Andar pelo menu “/”", "↑+↓";
    "down", composer::MenuAbaixo, Some("Menu > Input"), Grupo::Conversa, "", "";
    "tab", composer::MenuEscolher, Some("Menu > Input"), Grupo::Conversa, "Completar o comando marcado no menu “/” (ou Enter)", "";
    "ctrl-o", composer::AbrirSkill, Some("Menu > Input"), Grupo::Conversa, "Ver o arquivo da skill marcada no menu “/”", "";
    // Com a caixa vazia e a sugestão da próxima mensagem à vista (sem ela, o Tab segue adiante).
    "tab", composer::AceitarSugestao, Some("Vazia > Input"), Grupo::Conversa, "Aceitar a sugestão da próxima mensagem (caixa vazia)", "";
    // O campo do kit liga o Ctrl+F ao `Search` dele, que ninguém atende: o evento segue para cá.
    "ctrl-f", busca_conversa::BuscarNaConversa, None, Grupo::Conversa, "Buscar nesta conversa", "";
    "f3", busca_conversa::AchadoSeguinte, None, Grupo::Conversa, "Ir ao achado seguinte", "";
    "shift-f3", busca_conversa::AchadoAnterior, None, Grupo::Conversa, "Ir ao achado anterior", "";
    "escape", busca_conversa::FecharBuscaConversa, Some("BuscaConversa"), Grupo::Conversa, "", "";
    "ctrl-shift-m", composer::AbrirModelo, Some("Vitral"), Grupo::Conversa, "Escolher o modelo", "";
    "ctrl-e", composer::AbrirEsforco, Some("Vitral"), Grupo::Conversa, "Escolher o esforço", "";
    // Dentro do popover de esforço (Lote 1).
    "left", gpui_kit::base::actions::SelectLeft, Some("Esforco"), Grupo::Conversa, "", "";
    "right", gpui_kit::base::actions::SelectRight, Some("Esforco"), Grupo::Conversa, "", "";
    "home", gpui_kit::base::actions::SelectFirst, Some("Esforco"), Grupo::Conversa, "", "";
    "end", gpui_kit::base::actions::SelectLast, Some("Esforco"), Grupo::Conversa, "", "";
    "u", composer::AlternarUltracode, Some("Esforco"), Grupo::Conversa, "Ligar o Ultracode (no popover de esforço)", "";
    "enter", gpui_kit::base::actions::Confirm { secondary: false }, Some("Esforco"), Grupo::Conversa, "", "";
    "ctrl-r", super::enviadas::BuscarEnviadas, None, Grupo::Conversa, "Buscar nas suas mensagens já enviadas (o Enter põe na caixa)", "";
    "ctrl-end", super::IrAoFim, None, Grupo::Conversa, "Ir ao fim da conversa", "";
    // Nenhuma das duas é do campo de texto (o kit só liga o Alt+Shift+↑/↓ a cursores extras).
    "alt-up", super::MensagemAnterior, None, Grupo::Conversa, "Pular para a sua mensagem anterior", "Alt+↑";
    "alt-down", super::MensagemSeguinte, None, Grupo::Conversa, "Pular para a sua mensagem seguinte (depois da última, vai ao fim)", "Alt+↓";
    // O PgUp e o PgDn do campo movem o cursor: fora dele e na caixa vazia (onde não há o que
    // mover) rolam a conversa; na caixa com texto continuam sendo do texto.
    "pageup", super::PaginaAcima, Some("Vitral"), Grupo::Conversa, "Rolar a conversa uma página para cima", "PgUp";
    "pagedown", super::PaginaAbaixo, Some("Vitral"), Grupo::Conversa, "Rolar a conversa uma página para baixo", "PgDn";
    "pageup", super::PaginaAcima, Some("Vazia > Input"), Grupo::Conversa, "", "";
    "pagedown", super::PaginaAbaixo, Some("Vazia > Input"), Grupo::Conversa, "", "";
    "ctrl-shift-c", super::CopiarUltimaResposta, None, Grupo::Conversa, "Copiar a última resposta", "";
    // No visor de imagem (o Esc que fecha é o do diálogo).
    "left", visor_imagem::ImagemAnterior, Some("Visor"), Grupo::Conversa, "Imagem anterior e seguinte no visor", "←+→";
    "right", visor_imagem::ImagemSeguinte, Some("Visor"), Grupo::Conversa, "", "";
    "+", visor_imagem::AproximarImagem, Some("Visor"), Grupo::Conversa, "Aproximar e afastar a imagem no visor", "+ e −";
    "=", visor_imagem::AproximarImagem, Some("Visor"), Grupo::Conversa, "", "";
    "-", visor_imagem::AfastarImagem, Some("Visor"), Grupo::Conversa, "", "";
    "0", visor_imagem::CaberImagem, Some("Visor"), Grupo::Conversa, "Caber na janela e tamanho real no visor", "0 e 1";
    "1", visor_imagem::TamanhoRealImagem, Some("Visor"), Grupo::Conversa, "", "";
    "ctrl-c", visor_imagem::CopiarImagem, Some("Visor"), Grupo::Conversa, "Copiar a imagem do visor", "Ctrl+C";

    // ---------- conversas ----------
    // O Ctrl+Z é do texto dentro de um campo (o "!Input" o tira de quem está escrevendo): fora dele
    // desfaz o arquivar enquanto o aviso estiver na tela.
    "ctrl-alt-a", super::ArquivarChatAtivo, None, Grupo::Lista, "Arquivar o chat do painel ativo", "";
    "ctrl-z", super::DesfazerArquivar, Some("Vitral && !Input"), Grupo::Lista, "Desfazer o arquivar (fora da caixa de mensagem)", "";
    "ctrl-n", super::NovaConversa, None, Grupo::Lista, "Nova conversa", "";
    "ctrl-k", super::Buscar, None, Grupo::Lista, "Buscar conversas", "";
    // Sem contexto, a tecla valeria como a do contexto mais fundo e ganharia do negrito da página
    // do .md; no da janela, a página (mais funda) fica com ela enquanto um bloco está em edição.
    "ctrl-b", super::AlternarLista, Some("Vitral && !PaginaMd"), Grupo::Lista, "Mostrar a lista", "";
    "ctrl-g", super::ProximaPendencia, None, Grupo::Lista, "Ir à próxima pendência (dá a volta)", "";
    "ctrl-shift-g", super::PendenciaAnterior, None, Grupo::Lista, "Ir à pendência anterior", "";
    "ctrl-i", super::AbrirQuadroDeIdeias, Some("Vitral && !PaginaMd"), Grupo::Lista, "Ideias", "";
    "ctrl-shift-b", super::AbrirNavegador, Some("Vitral"), Grupo::Lista, "Navegador", "";

    // ---------- painéis ----------
    "ctrl-j", super::AlternarPainel, None, Grupo::Paineis, "Mostrar ou fechar o painel da direita", "";
    // Ctrl+Alt, apertados e soltos sem outra tecla (dono, 27/11/2026: "faz ser ctrl + alt pra o
    // modo foco"; era Ctrl+.).
    "ctrl-alt", super::AlternarFoco, None, Grupo::Paineis, "Modo foco: só as conversas", "Ctrl+Alt";
    "alt-1", super::IrParaPainel1, None, Grupo::Paineis, "Ir ao painel 1 a 4", "Alt+1…4";
    "alt-2", super::IrParaPainel2, None, Grupo::Paineis, "", "";
    "alt-3", super::IrParaPainel3, None, Grupo::Paineis, "", "";
    "alt-4", super::IrParaPainel4, None, Grupo::Paineis, "", "";
    "escape", super::FecharGaveta, Some("Gaveta"), Grupo::Paineis, "Recolher a gaveta", "";
    "shift-f10", super::AbrirMenuDoPainel, Some("Vitral"), Grupo::Paineis, "Menu do painel ativo (também no botão direito do cabeçalho e das abas)", "Shift+F10";
    "menu", super::AbrirMenuDoPainel, Some("Vitral"), Grupo::Paineis, "", "";
    "ctrl-w", super::FecharPainel, None, Grupo::Paineis, "Fechar a aba à vista e, na última, o painel (a conversa fica na lista)", "";
    "ctrl-tab", super::AbaSeguinte, None, Grupo::Paineis, "Aba seguinte do painel ativo (com Shift, a anterior)", "";
    "ctrl-shift-tab", super::AbaAnterior, None, Grupo::Paineis, "", "";
    "ctrl-shift-t", super::ReabrirAba, None, Grupo::Paineis, "Reabrir a última aba fechada", "";
    // Como o Ctrl+P do VS Code: a lista dos arquivos da pasta do chat ativo, e o Enter abre à direita.
    "ctrl-p", super::paleta::AbrirArquivoPeloNome, None, Grupo::Paineis, "Abrir um arquivo da pasta pelo nome", "";
    // Com o foco no painel do arquivo (um clique nele), o Ctrl+F é dele: registrado depois do da
    // conversa e num contexto mais fundo, ganha dela. O Esc fecha a barra antes de parar o turno.
    "ctrl-f", super::painel_arquivo::BuscarNoArquivo, Some("Arquivo"), Grupo::Paineis, "Buscar no arquivo aberto (com o foco nele)", "";
    "escape", super::painel_arquivo::FecharBuscaNoArquivo, Some("Arquivo"), Grupo::Paineis, "", "";
    // Um clique no texto do arquivo abre o editor: ele grava sozinho, e o Ctrl+S grava na hora.
    "ctrl-s", super::painel_arquivo::SalvarArquivo, Some("Arquivo"), Grupo::Paineis, "Salvar o arquivo que você está editando (ele também se salva sozinho)", "";
    // Na página do .md, com um bloco em edição: negrito, itálico e código em volta da seleção.
    "ctrl-b", super::pagina::NegritoNaPagina, Some("PaginaMd"), Grupo::Paineis, "", "";
    "ctrl-i", super::pagina::ItalicoNaPagina, Some("PaginaMd"), Grupo::Paineis, "", "";
    "ctrl-e", super::pagina::CodigoNaPagina, Some("PaginaMd"), Grupo::Paineis, "", "";
    "ctrl-pageup", super::PainelAnterior, None, Grupo::Paineis, "Painel anterior", "";
    "ctrl-pagedown", super::PainelSeguinte, None, Grupo::Paineis, "Painel seguinte", "";
    // Ctrl+Shift+Enter: o campo não liga essa combinação (o Enter dele é o do envio).
    "ctrl-shift-enter", super::MaximizarPainel, Some("Vitral"), Grupo::Paineis, "Maximizar o painel ativo e voltar (o Esc também volta)", "";
    // Como soltar a aba no painel vizinho com o mouse; na ponta, abre um painel novo daquele lado.
    "alt-pageup", super::MoverAbaEsquerda, None, Grupo::Paineis, "Levar a aba para o painel da esquerda (na ponta, abre um painel novo)", "Alt+PgUp";
    "alt-pagedown", super::MoverAbaDireita, None, Grupo::Paineis, "Levar a aba para o painel da direita (na ponta, abre um painel novo)", "Alt+PgDn";
    "alt-shift-pageup", super::DividirAbaEsquerda, None, Grupo::Paineis, "Abrir a aba num painel novo à esquerda", "Alt+Shift+PgUp";
    "alt-shift-pagedown", super::DividirAbaDireita, None, Grupo::Paineis, "Abrir a aba num painel novo à direita", "Alt+Shift+PgDn";
    "ctrl-shift-pageup", super::MoverPainelEsquerda, None, Grupo::Paineis, "Mover o painel para a esquerda", "";
    "ctrl-shift-pagedown", super::MoverPainelDireita, None, Grupo::Paineis, "Mover o painel para a direita", "";
    "ctrl-alt-pagedown", super::arranjo::salvos::ArranjoSeguinte, None, Grupo::Paineis, "Arranjo de painéis seguinte (dá a volta)", "";
    "ctrl-alt-pageup", super::arranjo::salvos::ArranjoAnterior, None, Grupo::Paineis, "Arranjo de painéis anterior", "";
    "ctrl-alt-s", super::arranjo::salvos::SalvarArranjo, None, Grupo::Paineis, "Salvar o arranjo de painéis atual…", "";

    // ---------- janela ----------
    "ctrl-=", super::AumentarZoom, None, Grupo::Janela, "Aumentar o zoom", "";
    "ctrl-+", super::AumentarZoom, None, Grupo::Janela, "", "";
    "ctrl-add", super::AumentarZoom, None, Grupo::Janela, "", "";
    "ctrl--", super::DiminuirZoom, None, Grupo::Janela, "Diminuir o zoom", "";
    "ctrl-subtract", super::DiminuirZoom, None, Grupo::Janela, "", "";
    "ctrl-0", super::ZoomPadrao, None, Grupo::Janela, "Zoom de 100%", "";
    "f10", super::AbrirMenuVitral, None, Grupo::Janela, "Abrir o menu do Vitral", "";
    "ctrl-,", super::AbrirConfiguracoes, None, Grupo::Janela, "Abrir as Configurações", "";
    "ctrl-shift-p", super::paleta::AbrirPaleta, None, Grupo::Janela, super::paleta::ROTULO_DA_PALETA, "";
    // Fora de campo de texto (o "!Input" tira a tecla de quem está escrevendo).
    "?", super::AbrirAtalhos, Some("Vitral && !Input"), Grupo::Janela, "Esta lista de atalhos", "";
}

/// O que uma tecla digitada fora de um campo de texto (na lista, na conversa, numa aba) faz com a
/// caixa do painel ativo: a letra vai para ela, e o Ctrl+V cola nela.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ParaACaixa {
    Letra(String),
    Colar,
}

/// A regra única de "digitar em qualquer ponto escreve na caixa" (dono, 16/11/2026: rodada de uso,
/// item 1.1; antes valia só na lista). Uma tecla imprimível sem Ctrl, Alt ou Super vai para a
/// caixa; o Espaço e o Enter ficam com o botão focado, e o "?" abre os atalhos. As setas, PgUp,
/// PgDn, Home e End não imprimem nada e ficam de fora sozinhas. O Ctrl+V cola na caixa.
pub(super) fn tecla_para_a_caixa(tecla: &Keystroke) -> Option<ParaACaixa> {
    let m = &tecla.modifiers;
    if m.control && !(m.alt || m.shift || m.platform || m.function) && tecla.key == "v" {
        return Some(ParaACaixa::Colar);
    }
    if m.control || m.alt || m.platform || m.function {
        return None;
    }
    let letra = tecla.key_char.clone().filter(|l| !l.is_empty() && !l.chars().any(char::is_control))?;
    (letra != " " && letra != "?").then_some(ParaACaixa::Letra(letra))
}

/// Teclas que não são do keymap, mas que todo mundo procura nesta lista: a caixa envia no Enter
/// (`submit_on_enter`), manda depois no Ctrl+Enter e quebra a linha no Shift+Enter, e o Ctrl+clique
/// abre ao lado.
const FIXAS: [(&str, &str, Grupo); 4] = [
    ("Enter", "Enviar a mensagem", Grupo::Conversa),
    ("Ctrl+Enter", "Mandar depois: com o turno rodando, a mensagem espera na fila", Grupo::Conversa),
    ("Shift+Enter", "Quebrar a linha sem enviar", Grupo::Conversa),
    ("Ctrl+clique", "Abrir a conversa num painel ao lado", Grupo::Lista),
];

/// As linhas de um grupo, na ordem da tabela: primeiro as do keymap com rótulo, depois as fixas.
pub fn do_grupo(grupo: Grupo) -> Vec<(Vec<SharedString>, &'static str)> {
    let mut linhas: Vec<(Vec<SharedString>, &'static str)> = linhas()
        .into_iter()
        .filter(|l| l.grupo == grupo && !l.rotulo.is_empty())
        .map(|l| (l.partes(), l.rotulo))
        .collect();
    linhas.extend(
        FIXAS
            .iter()
            .filter(|(.., g)| *g == grupo)
            .map(|(teclas, rotulo, _)| (teclas.split('+').map(SharedString::from).collect(), *rotulo)),
    );
    linhas
}

/// O diálogo "Atalhos do teclado": as seções na ordem dos grupos, em duas colunas quando cabe.
/// Abre com `?` fora de um campo de texto e pelo menu do logo.
pub fn abrir(window: &mut Window, cx: &mut App) {
    window.open_dialog(cx, move |dialogo, window, _| {
        // Largo como as Configurações: em duas colunas de 320, as frases quebravam em duas linhas.
        let largura_do_dialogo = super::configuracoes::LARGURA_DAS_CONFIGURACOES;
        let duas = !super::dialogos::estreito(window, largura_do_dialogo);
        let secoes: Vec<AnyElement> = Grupo::TODOS
            .iter()
            .map(|grupo| secao(*grupo, do_grupo(*grupo)))
            .collect();
        super::dialogos::moldura(dialogo, largura_do_dialogo, window)
            .title(super::dialogos::topo(
                CabecalhoDialogo::new(tr!("Atalhos do teclado"))
                    .subtitulo(div().font_weight(FontWeight::NORMAL).child(tr!("Com o foco fora de um campo de texto, ? abre esta lista"))),
            ))
            .child(
                div()
                    .id("atalhos-lista")
                    .max_h(window.viewport_size().height * 0.62)
                    .overflow_y_scroll()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_start()
                            // Metade cada, com o vão dentro dela: 50% mais um vão de fora passavam de
                            // 100%, e a quebra jogava cada seção para baixo da outra (revisão de
                            // design, 23/11/2026).
                            .children(secoes.into_iter().enumerate().map(move |(i, s)| {
                                div()
                                    .when(duas, |d| {
                                        d.w(relative(0.5)).max_w(relative(0.5)).map(|d| if i % 2 == 0 { d.pr(esp::E12) } else { d.pl(esp::E12) })
                                    })
                                    .child(s)
                            })),
                    ),
            )
    });
}

/// Uma seção da lista: o título do grupo e as linhas, com as teclas à direita.
fn secao(grupo: Grupo, linhas: Vec<(Vec<SharedString>, &'static str)>) -> AnyElement {
    v_flex()
        .w_full()
        .min_w_0()
        .pb(esp::E8)
        .child(
            div()
                .h(r(24.))
                .flex()
                .items_center()
                .text_size(r(12.))
                .font_semibold()
                .text_color(Cores::tenue())
                .child(grupo.nome()),
        )
        .children(linhas.into_iter().map(|(teclas, rotulo)| {
            div()
                .flex()
                .items_center()
                .gap(esp::E8)
                .min_h(r(26.))
                .px(esp::E4)
                .rounded(raio::CONTROLE)
                .child(div().flex_1().min_w_0().corpo_ui().text_color(Cores::texto()).child(SharedString::from(crate::i18n::traduzir(rotulo))))
                .child(desenho_teclas(teclas))
        }))
        .into_any_element()
}

#[cfg(test)]
mod testes {
    use super::{FIXAS, Grupo, do_grupo, linhas};
    use gpui_kit::Keystroke;

    #[test]
    fn toda_tecla_da_tabela_e_valida_e_cabe_num_grupo() {
        for linha in linhas() {
            assert!(Keystroke::parse(linha.teclas).is_ok(), "tecla inválida: {}", linha.teclas);
            assert!(Grupo::TODOS.contains(&linha.grupo), "grupo fora da lista: {linha:?}");
            assert!(!linha.partes().is_empty(), "sem teclas para desenhar: {linha:?}");
        }
    }

    #[test]
    fn a_lista_mostra_so_as_linhas_com_rotulo_e_nenhuma_duas_vezes() {
        let com_rotulo = linhas().iter().filter(|l| !l.rotulo.is_empty()).count();
        let listadas: usize = Grupo::TODOS.iter().map(|g| do_grupo(*g).len()).sum();
        assert_eq!(listadas, com_rotulo + FIXAS.len());
        // Cada rótulo aparece uma vez só: duas teclas para a mesma coisa deixam a segunda sem rótulo.
        let mut rotulos: Vec<&str> = linhas().iter().map(|l| l.rotulo).filter(|r| !r.is_empty()).collect();
        let total = rotulos.len();
        rotulos.sort_unstable();
        rotulos.dedup();
        assert_eq!(rotulos.len(), total, "rótulo repetido na tabela");
        // Nenhum grupo fica vazio na tela.
        for grupo in Grupo::TODOS {
            assert!(!do_grupo(grupo).is_empty(), "grupo vazio: {grupo:?}");
        }
    }

    #[test]
    fn letra_fora_de_campo_vai_para_a_caixa() {
        use super::{ParaACaixa, tecla_para_a_caixa};
        let tecla = |texto: &'static str, letra: Option<&str>| {
            let mut t = Keystroke::parse(texto).unwrap();
            t.key_char = letra.map(str::to_string);
            t
        };
        assert_eq!(tecla_para_a_caixa(&tecla("a", Some("a"))), Some(ParaACaixa::Letra("a".into())));
        assert_eq!(tecla_para_a_caixa(&tecla("shift-a", Some("A"))), Some(ParaACaixa::Letra("A".into())));
        assert_eq!(tecla_para_a_caixa(&tecla("ctrl-v", None)), Some(ParaACaixa::Colar));
        // Espaço e Enter são do botão focado; o "?" abre os atalhos; setas e atalhos não imprimem.
        assert_eq!(tecla_para_a_caixa(&tecla("space", Some(" "))), None);
        assert_eq!(tecla_para_a_caixa(&tecla("enter", Some("\n"))), None);
        assert_eq!(tecla_para_a_caixa(&tecla("shift-/", Some("?"))), None);
        assert_eq!(tecla_para_a_caixa(&tecla("down", None)), None);
        assert_eq!(tecla_para_a_caixa(&tecla("pageup", None)), None);
        assert_eq!(tecla_para_a_caixa(&tecla("ctrl-c", None)), None);
        assert_eq!(tecla_para_a_caixa(&tecla("alt-a", Some("a"))), None);
        assert_eq!(tecla_para_a_caixa(&tecla("ctrl-shift-v", None)), None);
    }

    #[test]
    fn as_teclas_viram_desenho_de_tecla_uma_a_uma() {
        let acha = |rotulo: &str| {
            linhas()
                .into_iter()
                .find(|l| l.rotulo == rotulo)
                .map(|l| l.partes().iter().map(|p| p.to_string()).collect::<Vec<_>>())
                .unwrap()
        };
        assert_eq!(acha("Escolher o modelo"), ["Ctrl", "Shift", "M"]);
        assert_eq!(acha("Imagem anterior e seguinte no visor"), ["←", "→"]);
        assert_eq!(acha("Corrigir a última mensagem (caixa vazia)"), ["↑"]);
        assert_eq!(acha("Esta lista de atalhos"), ["?"]);
    }

    #[test]
    fn abrir_arquivo_pelo_nome_e_buscar_dentro_dele_estao_na_tabela() {
        let acha = |teclas: &str, contexto: Option<&str>| linhas().into_iter().find(|l| l.teclas == teclas && l.contexto == contexto);
        let abrir = acha("ctrl-p", None).expect("o Ctrl+P não está na tabela");
        assert_eq!((abrir.rotulo, abrir.grupo), ("Abrir um arquivo da pasta pelo nome", Grupo::Paineis));
        // O Ctrl+F com o foco no painel do arquivo busca nele; registrado depois do da conversa.
        let no_arquivo = acha("ctrl-f", Some("Arquivo")).expect("o Ctrl+F do arquivo não está na tabela");
        assert_eq!(no_arquivo.rotulo, "Buscar no arquivo aberto (com o foco nele)");
        let posicao = |contexto: Option<&str>| linhas().iter().position(|l| l.teclas == "ctrl-f" && l.contexto == contexto).unwrap();
        assert!(posicao(Some("Arquivo")) > posicao(None));
    }

    #[test]
    fn salvar_o_arquivo_editado_esta_na_tabela() {
        let salvar = linhas().into_iter().find(|l| l.teclas == "ctrl-s").expect("o Ctrl+S não está na tabela");
        assert_eq!(salvar.contexto, Some("Arquivo"));
        assert_eq!((salvar.rotulo, salvar.grupo), ("Salvar o arquivo que você está editando (ele também se salva sozinho)", Grupo::Paineis));
    }

    #[test]
    fn nenhuma_combinacao_repete_no_mesmo_contexto() {
        let mut vistas = std::collections::HashSet::new();
        for l in linhas() {
            assert!(vistas.insert((l.teclas, l.contexto)), "combinação repetida: {} em {:?}", l.teclas, l.contexto);
        }
    }

    #[test]
    fn os_atalhos_de_teclado_e_organizacao_estao_na_tabela_e_na_lista() {
        let acha = |teclas: &str, contexto: Option<&str>| linhas().into_iter().find(|l| l.teclas == teclas && l.contexto == contexto);
        let com_rotulo = |teclas: &str, contexto: Option<&str>| {
            let l = acha(teclas, contexto).unwrap_or_else(|| panic!("{teclas} {contexto:?} não está na tabela"));
            assert!(!l.rotulo.is_empty(), "{teclas} sem rótulo, fora da lista e da paleta");
        };
        com_rotulo("alt-up", None);
        acha("alt-down", None).expect("Alt+↓");
        com_rotulo("pageup", Some("Vitral"));
        acha("pagedown", Some("Vitral")).expect("PgDn");
        // Com a caixa vazia o PgUp e o PgDn rolam a conversa (a caixa não tem o que mover).
        acha("pageup", Some("Vazia > Input")).expect("PgUp na caixa vazia");
        com_rotulo("ctrl-shift-enter", Some("Vitral"));
        com_rotulo("alt-pageup", None);
        acha("alt-pagedown", None).expect("Alt+PgDn");
        com_rotulo("alt-shift-pageup", None);
        acha("alt-shift-pagedown", None).expect("Alt+Shift+PgDn");
        com_rotulo("ctrl-alt-a", None);
        // O Ctrl+Z do arquivar fora de campo: dentro da caixa ele é do texto.
        let desfazer = acha("ctrl-z", Some("Vitral && !Input")).expect("Ctrl+Z fora de campo");
        assert!(!desfazer.rotulo.is_empty());
        assert!(acha("ctrl-z", None).is_none() && acha("ctrl-z", Some("Vitral")).is_none(), "o Ctrl+Z não pode valer dentro do campo");
    }
}
