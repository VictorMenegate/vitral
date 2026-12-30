//! A tabela de atalhos do app: a mesma lista registra as teclas no keymap e preenche o diálogo
//! "Atalhos do teclado", então o que a tela mostra nunca desencontra do que o teclado faz. Cada
//! linha diz as teclas, a ação, o contexto, a parte do app e o que ela faz; rótulo vazio deixa a
//! linha fora da lista (a segunda tecla de uma mesma coisa, como o Ctrl++ do zoom).
//!
//! O que a pessoa troca nas Configurações (`Config::atalhos`: a ação e a tecla nova, ou nenhuma)
//! entra por cima da tabela: a ação trocada deixa as teclas de fábrica e liga a nova, e a lista, a
//! paleta e as dicas mostram a que vale.

use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashSet},
    rc::Rc,
};

use gpui_kit::component::{StyledExt as _, WindowExt as _, h_flex, kbd::Kbd, v_flex};
use gpui_kit::*;

use super::{
    busca_conversa,
    componentes::{CabecalhoDialogo, desenho_teclas},
    composer, visor_imagem,
};
use crate::{
    escolhas::EnviarCom,
    modelo::Config,
    tema::{Cores, Tipo as _, esp, r},
};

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
    /// O nome da ação, como a configuração a guarda ("NovaConversa").
    pub acao: &'static str,
    /// A combinação de fábrica, como vai para o keymap ("ctrl-shift-n").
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

/// Onde vale um atalho que a pessoa pode trocar: o app todo, a janela e a caixa de mensagem. O que
/// só existe num lugar (o menu "/", o visor, o seletor de esforço, o arquivo) segue a tecla do lugar.
const TROCAVEIS: [Option<&str>; 5] = [None, Some("Vitral"), Some("Vitral && !Input"), Some("Vitral && !PaginaMd"), Some("Composer > Input")];

impl Linha {
    /// As teclas uma a uma, para o desenho de tecla: a que a pessoa pôs no lugar (vazia, se tirou o
    /// atalho), o `exibir`, quando há, ou a combinação lida pelo kit (ctrl-shift-n vira Ctrl,
    /// Shift, N).
    pub fn partes(&self) -> Vec<SharedString> {
        match troca(self.acao) {
            Some(nova) if nova.is_empty() => Vec::new(),
            Some(nova) => desenho(&nova),
            None if !self.exibir.is_empty() => self.exibir.split('+').map(SharedString::from).collect(),
            None => desenho(self.teclas),
        }
    }

    /// Esta linha se troca nas Configurações? Um comando com nome na lista e a tecla só dele: o Esc
    /// é o de sempre em todo lugar, e as teclas em série (Alt+1…4) andam juntas.
    pub fn trocavel(&self) -> bool {
        !self.rotulo.is_empty() && self.teclas != "escape" && !self.exibir.contains('…') && TROCAVEIS.contains(&self.contexto)
    }

    /// A pessoa trocou (ou tirou) a tecla desta ação.
    pub fn trocada(&self) -> bool {
        troca(self.acao).is_some()
    }
}

/// Uma combinação ("ctrl-shift-n") em teclas para desenhar, com as setas em setas.
fn desenho(teclas: &str) -> Vec<SharedString> {
    let Some(tecla) = ler(teclas) else {
        return vec![SharedString::from(teclas.to_string())];
    };
    let mut partes = Kbd::new(tecla.clone()).partes();
    let seta = match tecla.key.as_str() {
        "up" => Some("↑"),
        "down" => Some("↓"),
        "left" => Some("←"),
        "right" => Some("→"),
        "pageup" => Some("PgUp"),
        "pagedown" => Some("PgDn"),
        _ => None,
    };
    if let (Some(seta), Some(ultima)) = (seta, partes.last_mut()) {
        *ultima = seta.into();
    }
    partes
}

/// O sistema de agora, para ler e escrever uma tecla no formato da configuração.
const SISTEMA: OperatingSystem = if cfg!(target_os = "windows") {
    OperatingSystem::Windows
} else if cfg!(target_os = "macos") {
    OperatingSystem::Mac
} else {
    OperatingSystem::Linux
};

/// A tecla da configuração ("ctrl-alt-n"), se o app a entende.
fn ler(teclas: &str) -> Option<Keystroke> {
    // O `parse` aceita qualquer texto como tecla, e engole o que vem antes de um "-" no fim.
    let e_palavra = |parte: &str| parte.chars().count() <= 1 || parte.chars().all(|c| c.is_ascii_alphanumeric());
    if !teclas.split('-').all(e_palavra) {
        return None;
    }
    Keystroke::parse_with_os(teclas, SISTEMA).ok()
}

/// O nome que a configuração guarda: o da ação, sem o prefixo do app.
fn sem_prefixo(nome: &'static str) -> &'static str {
    nome.strip_prefix("vitral::").unwrap_or(nome)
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
        /// As teclas de fábrica, uma por linha da tabela. O que é só modificadores não é uma tecla
        /// do keymap (ver `SO_MODIFICADORES`).
        fn de_fabrica() -> Vec<Option<KeyBinding>> {
            vec![$((!SO_MODIFICADORES.contains(&$teclas)).then(|| KeyBinding::new($teclas, $acao, $contexto))),*]
        }

        /// As linhas da tabela, na ordem em que foram registradas.
        pub fn linhas() -> Vec<Linha> {
            vec![$(Linha {
                acao: sem_prefixo(Action::name(&$acao)),
                teclas: $teclas,
                exibir: $exibir,
                rotulo: $rotulo,
                grupo: $grupo,
                contexto: $contexto,
            }),*]
        }

        /// As ações da tabela, na ordem das linhas: a paleta de comandos dispara a da linha
        /// escolhida.
        pub fn acoes() -> Vec<Box<dyn Action>> {
            vec![$(Box::new($acao) as Box<dyn Action>),*]
        }
    };
}

thread_local! {
    /// As teclas do kit (o campo de texto, os menus, os diálogos), guardadas na abertura: trocar um
    /// atalho refaz o keymap do zero, com elas antes das nossas.
    static DO_KIT: RefCell<Vec<KeyBinding>> = const { RefCell::new(Vec::new()) };
    /// O que veio da configuração, para saber se mudou.
    static PEDIDAS: RefCell<BTreeMap<String, String>> = const { RefCell::new(BTreeMap::new()) };
    /// O que vale dela: a ação que se troca e uma tecla que o app entende (vazia tira o atalho).
    static TROCAS: RefCell<BTreeMap<String, String>> = const { RefCell::new(BTreeMap::new()) };
    /// Com qual tecla a caixa envia: muda as linhas do Enter na lista.
    static ENVIA: Cell<EnviarCom> = const { Cell::new(EnviarCom::Enter) };
}

/// A tecla que a pessoa pôs no lugar da de fábrica; vazia, ela tirou o atalho.
fn troca(acao: &str) -> Option<String> {
    TROCAS.with_borrow(|t| t.get(acao).cloned())
}

/// A tecla de agora de `acao`, para um texto ("Ctrl+Shift+B"); `None`, ela ficou sem atalho.
pub fn de_agora(acao: &str) -> Option<String> {
    linhas().into_iter().find(|l| l.acao == acao && !l.rotulo.is_empty()).map(|l| l.partes().join("+")).filter(|teclas| !teclas.is_empty())
}

/// O Ctrl+Alt sozinho ainda é o modo foco? (Trocado ou tirado, a janela deixa de escutá-lo.)
pub fn foco_pelos_modificadores() -> bool {
    troca("AlternarFoco").is_none()
}

/// Liga todos os atalhos do app (chamada uma vez, na abertura, depois de o kit ligar os dele).
pub fn ligar(cx: &mut App) {
    let do_kit: Vec<KeyBinding> = cx.key_bindings().borrow().bindings().cloned().collect();
    DO_KIT.set(do_kit);
    let nossas = teclas(cx);
    cx.bind_keys(nossas);
    super::links_arquivo::ligar(cx);
}

/// O que a configuração pede dos atalhos é outra coisa desde a última vez?
pub fn mudaram(config: &Config) -> bool {
    ENVIA.get() != config.enviar_com || PEDIDAS.with_borrow(|p| *p != config.atalhos)
}

/// Põe em uso o que a configuração diz: o keymap se refaz, e a lista e a paleta já mostram a tecla
/// nova. Fora de um desenho (`cx.defer`), porque mexe no keymap que ele consulta.
pub fn aplicar(config: &Config, cx: &mut App) {
    if !mudaram(config) {
        return;
    }
    let novas = que_valem(&config.atalhos);
    ENVIA.set(config.enviar_com);
    PEDIDAS.set(config.atalhos.clone());
    if TROCAS.with_borrow(|t| *t == novas) {
        return cx.refresh_windows();
    }
    TROCAS.set(novas);
    let do_kit = DO_KIT.with_borrow(Clone::clone);
    let nossas = teclas(cx);
    cx.clear_key_bindings();
    cx.bind_keys(do_kit);
    cx.bind_keys(nossas);
}

/// Da configuração, só o que serve: uma ação que se troca e uma tecla que a tela aceitaria. O resto
/// (um nome de outra versão, uma tecla escrita à mão que o app não entende ou que é do campo de texto)
/// fica como de fábrica.
fn que_valem(pedidas: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    if pedidas.is_empty() {
        return BTreeMap::new();
    }
    let linhas = linhas();
    let serve = |acao: &str, nova: &str| nova.is_empty() || e_de_fabrica(acao, nova) || ler(nova).is_some_and(|t| proibida(&linhas, acao, &t).is_none());
    pedidas
        .iter()
        .filter(|(acao, nova)| linhas.iter().any(|l| l.acao == acao.as_str() && l.trocavel()) && serve(acao, nova))
        .map(|(acao, nova)| (acao.clone(), nova.clone()))
        .collect()
}

/// Onde a tecla trocada vale. Os lugares que a de fábrica evita (o Ctrl+Z do campo, o Ctrl+B da
/// página) eram por causa dela: a nova vale na janela toda, e o campo e a página, mais fundos,
/// continuam ganhando com as teclas deles.
fn onde_vale(contexto: Option<&'static str>) -> Option<&'static str> {
    match contexto {
        Some("Vitral && !Input" | "Vitral && !PaginaMd") => Some("Vitral"),
        outro => outro,
    }
}

/// As teclas de agora: as de fábrica e, na ação trocada, a nova no lugar de todas as dela (uma por
/// lugar em que valia).
fn teclas(cx: &App) -> Vec<KeyBinding> {
    let mut postas = HashSet::new();
    let mut teclas = Vec::new();
    for ((linha, acao), de_fabrica) in linhas().into_iter().zip(acoes()).zip(de_fabrica()) {
        let Some(nova) = troca(linha.acao) else {
            teclas.extend(de_fabrica);
            continue;
        };
        let onde = onde_vale(linha.contexto);
        if nova.is_empty() || !postas.insert((linha.acao, onde)) {
            continue;
        }
        let onde = onde.and_then(|c| KeyBindingContextPredicate::parse(c).ok()).map(Rc::new);
        teclas.extend(KeyBinding::load(&nova, acao, onde, false, None, cx).ok());
    }
    teclas
}

/// Por que uma tecla apertada nas Configurações não serve para um atalho.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recusa {
    /// Sozinha (ou só com o Shift) ela escreve ou move o cursor.
    Escreve,
    /// A caixa de mensagem já a usa: copiar, andar por palavra, enviar.
    DaCaixa,
    /// Já é de outra ação. `solta`: dá para tirar dela.
    De { acao: &'static str, rotulo: &'static str, solta: bool },
}

/// Duas teclas iguais, sem olhar o que elas escreveriam.
fn mesma(a: &Keystroke, b: &Keystroke) -> bool {
    a.modifiers == b.modifiers && a.key == b.key
}

/// A tecla apertada, do jeito que a configuração a guarda.
pub fn em_texto(tecla: &Keystroke) -> String {
    tecla.unparse(SISTEMA)
}

/// Uma tecla da configuração como a lista a escreve ("Ctrl+Shift+N").
pub fn na_tela(teclas: &str) -> String {
    desenho(teclas).join("+")
}

/// `teclas` é uma das de fábrica de `acao`?
pub fn e_de_fabrica(acao: &str, teclas: &str) -> bool {
    ler(teclas).is_some_and(|tecla| as_de_fabrica(acao).any(|l| ler(l.teclas).is_some_and(|t| mesma(&t, &tecla))))
}

/// As linhas da tabela que uma troca de `acao` substitui.
fn as_de_fabrica(acao: &str) -> impl Iterator<Item = Linha> {
    linhas().into_iter().filter(move |l| l.acao == acao && TROCAVEIS.contains(&l.contexto))
}

/// A tecla de fábrica de `acao` que a pessoa deu a outro comando, com a recusa que diz qual.
pub fn de_quem_e_a_de_fabrica(acao: &str) -> Option<(String, Recusa)> {
    as_de_fabrica(acao).find_map(|l| {
        let recusa = recusa(acao, &ler(l.teclas)?).filter(|r| matches!(r, Recusa::De { .. }))?;
        Some((l.teclas.to_string(), recusa))
    })
}

/// Só um modificador apertado e solto: ainda não é um atalho.
pub fn so_modificador(tecla: &Keystroke) -> bool {
    matches!(tecla.key.as_str(), "" | "shift" | "control" | "alt" | "platform" | "function" | "capslock")
}

/// Por que `tecla` não pode ser o atalho de `acao`; `None` se pode.
pub fn recusa(acao: &str, tecla: &Keystroke) -> Option<Recusa> {
    let linhas = linhas();
    // A de fábrica da própria ação sempre serve, a menos que uma troca a tenha dado a outra.
    let propria = as_de_fabrica(acao).any(|l| ler(l.teclas).is_some_and(|t| mesma(&t, tecla)));
    if !propria && let Some(recusa) = proibida(&linhas, acao, tecla) {
        return Some(recusa);
    }
    let dona = linhas.iter().position(|l| l.acao != acao && tem(l, tecla) && (!propria || l.trocada()))?;
    Some(Recusa::De { acao: linhas[dona].acao, rotulo: nome_da_linha(&linhas, dona), solta: true })
}

/// O que nenhuma troca põe em `acao`: a tecla que escreve, a do campo de texto e a de um comando que
/// não se troca (o Ctrl+S do arquivo, o Ctrl+B da página, o Alt+2). A trocada vale na janela toda, e
/// passaria por cima deles (revisão de 30/12/2026: o Ctrl+S numa ação parava de salvar o arquivo).
fn proibida(linhas: &[Linha], acao: &str, tecla: &Keystroke) -> Option<Recusa> {
    let m = &tecla.modifiers;
    let de_funcao = tecla.key.strip_prefix('f').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    if !(m.control || m.alt || m.platform || de_funcao) {
        return Some(Recusa::Escreve);
    }
    // O Ctrl+Enter e o Alt+Enter são do envio, que se escolhe em "Enviar com".
    if da_caixa(tecla) || (tecla.key == "enter" && !(m.control && m.shift)) {
        return Some(Recusa::DaCaixa);
    }
    let se_troca = |l: &Linha| linhas.iter().any(|o| o.acao == l.acao && o.trocavel());
    let fixa = linhas.iter().position(|l| l.acao != acao && tem(l, tecla) && !se_troca(l))?;
    Some(Recusa::De { acao: linhas[fixa].acao, rotulo: nome_da_linha(linhas, fixa), solta: false })
}

/// `tecla` é a de agora desta linha?
fn tem(linha: &Linha, tecla: &Keystroke) -> bool {
    let nova = troca(linha.acao);
    ler(nova.as_deref().unwrap_or(linha.teclas)).is_some_and(|t| mesma(&t, tecla))
}

/// O nome de uma linha para dizer de quem é a tecla. A segunda tecla de uma ação não tem rótulo: quem
/// dá o nome é a linha dela que tem, ou a de cima (o Alt+2 é do "Ir ao painel 1 a 4").
fn nome_da_linha(linhas: &[Linha], i: usize) -> &'static str {
    let dela = linhas.iter().find(|l| l.acao == linhas[i].acao && !l.rotulo.is_empty());
    dela.or_else(|| linhas[..i].iter().rev().find(|l| !l.rotulo.is_empty())).map_or("", |l| l.rotulo)
}

/// O campo de texto do kit usa esta tecla? Menos o Ctrl+F dele, que ninguém atende (a busca é a nossa).
fn da_caixa(tecla: &Keystroke) -> bool {
    let Ok(campo) = KeyContext::parse("Input") else { return false };
    DO_KIT.with_borrow(|teclas| {
        teclas.iter().any(|t| {
            t.match_keystrokes(std::slice::from_ref(tecla)) == Some(false)
                && t.predicate().is_some_and(|onde| onde.eval(std::slice::from_ref(&campo)))
                && !t.action().name().ends_with("::Search")
        })
    })
}

tabela! {
    // ---------- na conversa ----------
    "escape", composer::PararTurno, Some("Caixa"), Grupo::Conversa, "Parar a resposta", "";
    // Fora da caixa (um clique na conversa), o Esc também para o turno do painel ativo.
    "escape", composer::PararTurno, Some("Vitral"), Grupo::Conversa, "", "";
    // Registrado depois do shift-tab do campo (recuar a linha), ganha dele dentro da caixa. Só
    // no campo da mensagem: a busca de um popover da caixa continua recuando.
    "shift-tab", composer::AlternarModo, Some("Composer > Input"), Grupo::Conversa, "Trocar o modo de permissão", "";
    // Só com a caixa vazia (o "Vazia" sai do contexto quando há texto): a seta continua movendo
    // o cursor enquanto se escreve.
    "up", super::EditarUltima, Some("Vazia > Input"), Grupo::Conversa, "Corrigir a última mensagem", "↑";
    // Com “Percorrer as enviadas” e a caixa com o texto trazido (o “Recordando” sai do contexto
    // quando o texto muda): ↑ vai à mais antiga, ↓ volta até a caixa vazia.
    "up", super::RecordarAnterior, Some("Recordando > Input"), Grupo::Conversa, "", "";
    "down", super::RecordarSeguinte, Some("Recordando > Input"), Grupo::Conversa, "", "";
    "ctrl-up", super::CorrigirUltima, Some("Composer > Input"), Grupo::Conversa, "Corrigir a última com texto na caixa", "Ctrl+↑";
    // O outro jeito de mandar (agora ou pela fila), que com "Enviar com: Ctrl+Enter" não tem o
    // Ctrl+Enter para ele. A lista o mostra nas `fixas`.
    "alt-enter", composer::MandarNoOutro, Some("Composer > Input"), Grupo::Conversa, "", "";
    // Com o menu "/" à vista (o "Menu" só existe aí): as setas andam nele e o Tab completa. Fora
    // dele, as setas movem o cursor e o Tab segue o caminho de sempre.
    "up", composer::MenuAcima, Some("Menu > Input"), Grupo::Conversa, "Andar pelo menu “/”", "↑+↓";
    "down", composer::MenuAbaixo, Some("Menu > Input"), Grupo::Conversa, "", "";
    "tab", composer::MenuEscolher, Some("Menu > Input"), Grupo::Conversa, "Completar o comando do menu “/”", "";
    "ctrl-o", composer::AbrirSkill, Some("Menu > Input"), Grupo::Conversa, "Ver a skill marcada no menu “/”", "";
    // Com a caixa vazia e a sugestão da próxima mensagem à vista (sem ela, o Tab segue adiante).
    "tab", composer::AceitarSugestao, Some("Vazia > Input"), Grupo::Conversa, "Aceitar a mensagem sugerida", "";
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
    "u", composer::AlternarUltracode, Some("Esforco"), Grupo::Conversa, "Ligar o Ultracode no menu do esforço", "";
    "enter", gpui_kit::base::actions::Confirm { secondary: false }, Some("Esforco"), Grupo::Conversa, "", "";
    "ctrl-r", super::enviadas::BuscarEnviadas, None, Grupo::Conversa, "Buscar nas suas mensagens enviadas", "";
    "ctrl-end", super::IrAoFim, None, Grupo::Conversa, "Ir ao fim da conversa", "";
    // Nenhuma das duas é do campo de texto (o kit só liga o Alt+Shift+↑/↓ a cursores extras).
    "alt-up", super::MensagemAnterior, None, Grupo::Conversa, "Ir à sua mensagem anterior", "Alt+↑";
    "alt-down", super::MensagemSeguinte, None, Grupo::Conversa, "Ir à sua mensagem seguinte", "Alt+↓";
    // O PgUp e o PgDn do campo movem o cursor: fora dele e na caixa vazia (onde não há o que
    // mover) rolam a conversa; na caixa com texto continuam sendo do texto.
    "pageup", super::PaginaAcima, Some("Vitral"), Grupo::Conversa, "Rolar uma página para cima", "PgUp";
    "pagedown", super::PaginaAbaixo, Some("Vitral"), Grupo::Conversa, "Rolar uma página para baixo", "PgDn";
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
    "ctrl-alt-a", super::ArquivarChatAtivo, None, Grupo::Lista, "Arquivar a conversa do painel ativo", "";
    "ctrl-z", super::DesfazerArquivar, Some("Vitral && !Input"), Grupo::Lista, "Desfazer o arquivar", "";
    "ctrl-n", super::NovaConversa, None, Grupo::Lista, "Nova conversa", "";
    "ctrl-k", super::Buscar, None, Grupo::Lista, "Buscar conversas", "";
    // Sem contexto, a tecla valeria como a do contexto mais fundo e ganharia do negrito da página
    // do .md; no da janela, a página (mais funda) fica com ela enquanto um bloco está em edição.
    "ctrl-b", super::AlternarLista, Some("Vitral && !PaginaMd"), Grupo::Lista, "Mostrar a lista", "";
    "ctrl-g", super::ProximaPendencia, None, Grupo::Lista, "Ir à próxima pendência", "";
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
    "shift-f10", super::AbrirMenuDoPainel, Some("Vitral"), Grupo::Paineis, "Menu do painel ativo", "Shift+F10";
    "menu", super::AbrirMenuDoPainel, Some("Vitral"), Grupo::Paineis, "", "";
    "ctrl-w", super::FecharPainel, None, Grupo::Paineis, "Fechar a aba", "";
    "ctrl-tab", super::AbaSeguinte, None, Grupo::Paineis, "Aba seguinte", "";
    "ctrl-shift-tab", super::AbaAnterior, None, Grupo::Paineis, "Aba anterior", "";
    "ctrl-shift-t", super::ReabrirAba, None, Grupo::Paineis, "Reabrir a última aba fechada", "";
    // Como o Ctrl+P do VS Code: a lista dos arquivos da pasta do chat ativo, e o Enter abre à direita.
    "ctrl-p", super::paleta::AbrirArquivoPeloNome, None, Grupo::Paineis, "Abrir um arquivo da pasta pelo nome", "";
    // Com o foco no painel do arquivo (um clique nele), o Ctrl+F é dele: registrado depois do da
    // conversa e num contexto mais fundo, ganha dela. O Esc fecha a barra antes de parar o turno.
    "ctrl-f", super::painel_arquivo::BuscarNoArquivo, Some("Arquivo"), Grupo::Paineis, "Buscar no arquivo aberto", "";
    "escape", super::painel_arquivo::FecharBuscaNoArquivo, Some("Arquivo"), Grupo::Paineis, "", "";
    // Um clique no texto do arquivo abre o editor: ele grava sozinho, e o Ctrl+S grava na hora.
    "ctrl-s", super::painel_arquivo::SalvarArquivo, Some("Arquivo"), Grupo::Paineis, "Salvar o arquivo aberto", "";
    // Na página do .md, com um bloco em edição: negrito, itálico e código em volta da seleção.
    "ctrl-b", super::pagina::NegritoNaPagina, Some("PaginaMd"), Grupo::Paineis, "Negrito, itálico e código na página", "Ctrl+B, I, E";
    "ctrl-i", super::pagina::ItalicoNaPagina, Some("PaginaMd"), Grupo::Paineis, "", "";
    "ctrl-e", super::pagina::CodigoNaPagina, Some("PaginaMd"), Grupo::Paineis, "", "";
    "ctrl-pageup", super::PainelAnterior, None, Grupo::Paineis, "Painel anterior", "";
    "ctrl-pagedown", super::PainelSeguinte, None, Grupo::Paineis, "Painel seguinte", "";
    // Ctrl+Shift+Enter: o campo não liga essa combinação (o Enter dele é o do envio).
    "ctrl-shift-enter", super::MaximizarPainel, Some("Vitral"), Grupo::Paineis, "Maximizar o painel e voltar", "";
    // Como soltar a aba no painel vizinho com o mouse; na ponta, abre um painel novo daquele lado.
    "alt-pageup", super::MoverAbaEsquerda, None, Grupo::Paineis, "Levar a aba para a esquerda", "Alt+PgUp";
    "alt-pagedown", super::MoverAbaDireita, None, Grupo::Paineis, "Levar a aba para a direita", "Alt+PgDn";
    "alt-shift-pageup", super::DividirAbaEsquerda, None, Grupo::Paineis, "Abrir a aba num painel novo à esquerda", "Alt+Shift+PgUp";
    "alt-shift-pagedown", super::DividirAbaDireita, None, Grupo::Paineis, "Abrir a aba num painel novo à direita", "Alt+Shift+PgDn";
    "ctrl-shift-pageup", super::MoverPainelEsquerda, None, Grupo::Paineis, "Mover o painel para a esquerda", "";
    "ctrl-shift-pagedown", super::MoverPainelDireita, None, Grupo::Paineis, "Mover o painel para a direita", "";
    "ctrl-alt-pagedown", super::arranjo::salvos::ArranjoSeguinte, None, Grupo::Paineis, "Arranjo de painéis seguinte", "";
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
    "?", super::AbrirAtalhos, Some("Vitral && !Input"), Grupo::Janela, "Atalhos do teclado", "";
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

/// Teclas que não são do keymap, mas que todo mundo procura nesta lista: as do Enter da caixa, que
/// seguem o "Enviar com" (`opcoes::enter_da_caixa`), e o Ctrl+clique, que abre ao lado.
fn fixas(envia: EnviarCom) -> [(&'static str, &'static str, Grupo); 4] {
    let (enviar, depois, quebrar) = match envia {
        EnviarCom::Enter => ("Enter", "Ctrl+Enter", "Shift+Enter"),
        EnviarCom::CtrlEnter => ("Ctrl+Enter", "Alt+Enter", "Enter"),
    };
    [
        (enviar, "Enviar a mensagem", Grupo::Conversa),
        (depois, "Mandar depois: durante uma resposta, a mensagem espera na fila", Grupo::Conversa),
        (quebrar, "Quebrar a linha sem enviar", Grupo::Conversa),
        ("Ctrl+clique", "Abrir a conversa num painel ao lado", Grupo::Lista),
    ]
}

/// As teclas fixas de um grupo, prontas para desenhar.
pub fn fixas_do_grupo(grupo: Grupo) -> Vec<(Vec<SharedString>, &'static str)> {
    fixas(ENVIA.get())
        .into_iter()
        .filter(|(.., g)| *g == grupo)
        .map(|(teclas, rotulo, _)| (teclas.split('+').map(SharedString::from).collect(), rotulo))
        .collect()
}

/// As linhas de um grupo, na ordem da tabela: primeiro as do keymap com rótulo (menos as que a
/// pessoa deixou sem tecla), depois as fixas.
pub fn do_grupo(grupo: Grupo) -> Vec<(Vec<SharedString>, &'static str)> {
    let mut linhas: Vec<(Vec<SharedString>, &'static str)> = linhas()
        .into_iter()
        .filter(|l| l.grupo == grupo && !l.rotulo.is_empty())
        .map(|l| (l.partes(), l.rotulo))
        .filter(|(teclas, _)| !teclas.is_empty())
        .collect();
    linhas.extend(fixas_do_grupo(grupo));
    linhas
}

/// A largura do diálogo da lista: em duas colunas de 320, as frases quebravam em duas linhas.
const LARGURA_DA_LISTA: f32 = 760.;

/// O diálogo "Atalhos do teclado": as seções na ordem dos grupos, em duas colunas quando cabe.
/// Abre com `?` fora de um campo de texto e pelo menu do logo.
pub fn abrir(window: &mut Window, cx: &mut App) {
    window.open_dialog(cx, move |dialogo, window, _| {
        let duas = !super::dialogos::estreito(window, LARGURA_DA_LISTA);
        let colunas = colunas(if duas { 2 } else { 1 });
        super::dialogos::moldura(dialogo, LARGURA_DA_LISTA, window)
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
                        h_flex().items_start().gap(esp::E24).children(
                            colunas
                                .into_iter()
                                .map(|grupos| v_flex().flex_1().min_w_0().children(grupos.into_iter().map(|grupo| secao(grupo, do_grupo(grupo))))),
                        ),
                    ),
            )
    });
}

/// Os grupos em `n` colunas, cada um na que está mais curta até ali. Em pares, um do lado do outro,
/// o grupo pequeno deixava um vazio do tamanho do vizinho.
fn colunas(n: usize) -> Vec<Vec<Grupo>> {
    let mut colunas: Vec<(usize, Vec<Grupo>)> = vec![(0, Vec::new()); n.max(1)];
    for grupo in Grupo::TODOS {
        let curta = colunas.iter().enumerate().min_by_key(|(_, (linhas, _))| *linhas).map_or(0, |(i, _)| i);
        // O título e o vão de baixo contam como duas linhas.
        colunas[curta].0 += do_grupo(grupo).len() + 2;
        colunas[curta].1.push(grupo);
    }
    colunas.into_iter().map(|(_, grupos)| grupos).collect()
}

/// Uma seção da lista: o título do grupo e as linhas, com as teclas à direita.
fn secao(grupo: Grupo, linhas: Vec<(Vec<SharedString>, &'static str)>) -> AnyElement {
    v_flex()
        .w_full()
        .min_w_0()
        .pb(esp::E16)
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
                .child(div().flex_1().min_w_0().corpo_ui().text_color(Cores::texto()).child(SharedString::from(crate::i18n::traduzir(rotulo))))
                .child(desenho_teclas(teclas))
        }))
        .into_any_element()
}

#[cfg(test)]
mod testes {
    use super::{Grupo, Recusa, do_grupo, fixas, linhas, que_valem, recusa, so_modificador};
    use crate::escolhas::EnviarCom;
    use gpui_kit::{KeyBinding, Keystroke};
    use std::collections::BTreeMap;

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
        assert_eq!(listadas, com_rotulo + fixas(EnviarCom::Enter).len());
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

    fn com_trocas(trocas: &[(&str, &str)]) {
        let pedidas: BTreeMap<String, String> = trocas.iter().map(|(a, t)| (a.to_string(), t.to_string())).collect();
        super::TROCAS.set(que_valem(&pedidas));
    }

    fn linha(acao: &str) -> super::Linha {
        linhas().into_iter().find(|l| l.acao == acao && !l.rotulo.is_empty()).unwrap_or_else(|| panic!("sem a ação {acao}"))
    }

    fn partes(acao: &str) -> Vec<String> {
        linha(acao).partes().iter().map(|p| p.to_string()).collect()
    }

    #[test]
    fn a_tecla_trocada_aparece_no_lugar_da_de_fabrica() {
        assert_eq!(partes("NovaConversa"), ["Ctrl", "N"]);
        com_trocas(&[("NovaConversa", "ctrl-alt-up"), ("Buscar", "")]);
        assert_eq!(partes("NovaConversa"), ["Ctrl", "Alt", "↑"]);
        assert_eq!(super::de_agora("NovaConversa").as_deref(), Some("Ctrl+Alt+↑"));
        assert_eq!(super::de_agora("Buscar"), None);
        // Sem tecla, a linha sai da lista de atalhos, e só ela.
        assert!(linha("Buscar").partes().is_empty());
        let listados: Vec<&str> = do_grupo(Grupo::Lista).into_iter().map(|(_, rotulo)| rotulo).collect();
        assert!(listados.contains(&"Nova conversa") && !listados.contains(&"Buscar conversas"), "{listados:?}");
        com_trocas(&[]);
        assert_eq!(partes("NovaConversa"), ["Ctrl", "N"]);
    }

    #[test]
    fn da_configuracao_so_entra_o_que_serve() {
        com_o_campo();
        let valem = |pedidas: &[(&str, &str)]| -> Vec<String> {
            que_valem(&pedidas.iter().map(|(a, t)| (a.to_string(), t.to_string())).collect()).into_keys().collect()
        };
        // O Esc que para a resposta é fixo; ação desconhecida e tecla errada ficam como de fábrica.
        let pedidas = [("NovaConversa", "ctrl-alt-n"), ("PararTurno", "ctrl-q"), ("DeOutraVersao", "ctrl-q"), ("Buscar", "isto não é tecla-"), ("AlternarLista", "")];
        assert_eq!(valem(&pedidas), ["AlternarLista", "NovaConversa"]);
        // Escrita à mão, a letra solta, a do campo de texto e a de um comando fixo tomariam o lugar
        // deles na janela toda.
        assert!(valem(&[("Buscar", "a"), ("NovaConversa", "ctrl-z"), ("AbrirPaleta", "ctrl-s"), ("AlternarPainel", "ctrl-enter")]).is_empty());
        // A de fábrica da própria ação passa, mesmo a que só ela pode ter.
        assert_eq!(valem(&[("AlternarModo", "shift-tab"), ("DesfazerArquivar", "ctrl-z")]), ["AlternarModo", "DesfazerArquivar"]);
    }

    #[test]
    fn o_que_so_existe_num_lugar_nao_se_troca() {
        for fixa in ["PararTurno", "EditarUltima", "MenuAcima", "AlternarUltracode", "ImagemAnterior", "IrParaPainel1", "BuscarNoArquivo", "SalvarArquivo"] {
            assert!(!linha(fixa).trocavel(), "{fixa} se troca");
        }
        for livre in ["NovaConversa", "AlternarModo", "AlternarFoco", "AumentarZoom", "AbrirAtalhos", "PaginaAcima", "SalvarArranjo", "AbaAnterior"] {
            assert!(linha(livre).trocavel(), "{livre} não se troca");
        }
    }

    #[test]
    fn a_tecla_de_outro_comando_diz_de_quem_e() {
        com_trocas(&[]);
        let tecla = |t: &'static str| Keystroke::parse(t).unwrap();
        // Livre.
        assert_eq!(recusa("NovaConversa", &tecla("ctrl-alt-n")), None);
        assert_eq!(recusa("NovaConversa", &tecla("f8")), None);
        // A própria tecla dela não é conflito.
        assert_eq!(recusa("NovaConversa", &tecla("ctrl-n")), None);
        // Sozinha, escreve ou move o cursor.
        for sozinha in ["a", "shift-a", "pageup", "enter"] {
            assert_eq!(recusa("NovaConversa", &tecla(sozinha)), Some(Recusa::Escreve), "{sozinha}");
        }
        // De outro comando: com o nome dele, e se dá para tirar.
        assert_eq!(recusa("NovaConversa", &tecla("ctrl-k")), Some(Recusa::De { acao: "Buscar", rotulo: "Buscar conversas", solta: true }));
        assert_eq!(recusa("NovaConversa", &tecla("ctrl-+")), Some(Recusa::De { acao: "AumentarZoom", rotulo: "Aumentar o zoom", solta: true }));
        assert_eq!(recusa("NovaConversa", &tecla("alt-3")), Some(Recusa::De { acao: "IrParaPainel3", rotulo: "Ir ao painel 1 a 4", solta: false }));
        // As do envio são da caixa.
        for da_caixa in ["ctrl-enter", "alt-enter"] {
            assert_eq!(recusa("NovaConversa", &tecla(da_caixa)), Some(Recusa::DaCaixa), "{da_caixa}");
        }
        // Trocada, a tecla de fábrica fica livre e a nova é dela.
        com_trocas(&[("Buscar", "ctrl-alt-k")]);
        assert_eq!(recusa("NovaConversa", &tecla("ctrl-k")), None);
        assert_eq!(recusa("NovaConversa", &tecla("ctrl-alt-k")), Some(Recusa::De { acao: "Buscar", rotulo: "Buscar conversas", solta: true }));
        com_trocas(&[]);
        // Um modificador sozinho ainda não é atalho.
        assert!(so_modificador(&tecla("shift")) && !so_modificador(&tecla("ctrl-n")));
    }

    /// As teclas do campo de texto, que no app vêm do kit.
    fn com_o_campo() {
        super::DO_KIT.set(["ctrl-z", "ctrl-c", "ctrl-end"].map(|t| KeyBinding::new(t, crate::ui::NovaConversa, Some("Input"))).to_vec());
    }

    #[test]
    fn a_trocada_nao_passa_por_cima_do_campo_do_arquivo_nem_da_pagina() {
        com_trocas(&[]);
        com_o_campo();
        let tecla = |t: &'static str| Keystroke::parse(t).unwrap();
        // O Ctrl+Z é do "Desfazer o arquivar" só fora de um campo: noutra ação ele deixaria de
        // desfazer o texto, então nem se oferece para tirar.
        for do_campo in ["ctrl-z", "ctrl-c", "ctrl-end"] {
            assert_eq!(recusa("NovaConversa", &tecla(do_campo)), Some(Recusa::DaCaixa), "{do_campo}");
        }
        // Os de um lugar só (o arquivo, a página, o menu "/") não se soltam.
        let fixo = |acao, rotulo| Some(Recusa::De { acao, rotulo, solta: false });
        assert_eq!(recusa("NovaConversa", &tecla("ctrl-s")), fixo("SalvarArquivo", "Salvar o arquivo aberto"));
        assert_eq!(recusa("NovaConversa", &tecla("ctrl-f")), fixo("BuscarNoArquivo", "Buscar no arquivo aberto"));
        assert_eq!(recusa("NovaConversa", &tecla("ctrl-o")), fixo("AbrirSkill", "Ver a skill marcada no menu “/”"));
        for (da_pagina, acao) in [("ctrl-b", "NegritoNaPagina"), ("ctrl-i", "ItalicoNaPagina"), ("ctrl-e", "CodigoNaPagina")] {
            assert_eq!(recusa("NovaConversa", &tecla(da_pagina)), fixo(acao, "Negrito, itálico e código na página"));
        }
        // A de fábrica da própria ação serve sempre, mesmo dividida com um desses.
        for (acao, propria) in [("DesfazerArquivar", "ctrl-z"), ("AlternarLista", "ctrl-b"), ("BuscarNaConversa", "ctrl-f"), ("IrAoFim", "ctrl-end"), ("AlternarModo", "shift-tab")] {
            assert_eq!(recusa(acao, &tecla(propria)), None, "{acao}");
        }
        // A menos que uma troca a tenha dado a outra: aí diz de quem ela é.
        com_trocas(&[("NovaConversa", ""), ("Buscar", "ctrl-n")]);
        let (teclas, de_quem) = super::de_quem_e_a_de_fabrica("NovaConversa").unwrap();
        assert_eq!((teclas.as_str(), de_quem), ("ctrl-n", Recusa::De { acao: "Buscar", rotulo: "Buscar conversas", solta: true }));
        com_trocas(&[]);
        assert_eq!(super::de_quem_e_a_de_fabrica("AlternarLista"), None);
    }

    #[test]
    fn as_teclas_do_enter_seguem_o_enviar_com() {
        let teclas = |envia| fixas(envia).map(|(t, ..)| t);
        assert_eq!(teclas(EnviarCom::Enter), ["Enter", "Ctrl+Enter", "Shift+Enter", "Ctrl+clique"]);
        assert_eq!(teclas(EnviarCom::CtrlEnter), ["Ctrl+Enter", "Alt+Enter", "Enter", "Ctrl+clique"]);
    }

    #[test]
    fn as_colunas_tem_todos_os_grupos_e_alturas_parecidas() {
        assert_eq!(super::colunas(1), [Grupo::TODOS.to_vec()]);
        let duas = super::colunas(2);
        assert_eq!(duas.iter().map(Vec::len).sum::<usize>(), Grupo::TODOS.len());
        let altura = |grupos: &[Grupo]| grupos.iter().map(|g| do_grupo(*g).len() + 2).sum::<usize>();
        let (a, b) = (altura(&duas[0]), altura(&duas[1]));
        assert!(a.abs_diff(b) <= a.max(b) / 3, "uma coluna com {a} linhas e a outra com {b}");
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
        assert_eq!(acha("Corrigir a última mensagem"), ["↑"]);
        assert_eq!(acha("Atalhos do teclado"), ["?"]);
    }

    #[test]
    fn abrir_arquivo_pelo_nome_e_buscar_dentro_dele_estao_na_tabela() {
        let acha = |teclas: &str, contexto: Option<&str>| linhas().into_iter().find(|l| l.teclas == teclas && l.contexto == contexto);
        let abrir = acha("ctrl-p", None).expect("o Ctrl+P não está na tabela");
        assert_eq!((abrir.rotulo, abrir.grupo), ("Abrir um arquivo da pasta pelo nome", Grupo::Paineis));
        // O Ctrl+F com o foco no painel do arquivo busca nele; registrado depois do da conversa.
        let no_arquivo = acha("ctrl-f", Some("Arquivo")).expect("o Ctrl+F do arquivo não está na tabela");
        assert_eq!(no_arquivo.rotulo, "Buscar no arquivo aberto");
        let posicao = |contexto: Option<&str>| linhas().iter().position(|l| l.teclas == "ctrl-f" && l.contexto == contexto).unwrap();
        assert!(posicao(Some("Arquivo")) > posicao(None));
    }

    #[test]
    fn salvar_o_arquivo_editado_esta_na_tabela() {
        let salvar = linhas().into_iter().find(|l| l.teclas == "ctrl-s").expect("o Ctrl+S não está na tabela");
        assert_eq!(salvar.contexto, Some("Arquivo"));
        assert_eq!((salvar.rotulo, salvar.grupo), ("Salvar o arquivo aberto", Grupo::Paineis));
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
