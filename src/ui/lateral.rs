//! Lista da esquerda, numa peça de vidro de leitura: no alto, o logo e as abas Conversas ·
//! Arquivos; os chats numa lista corrida ("Esperando você", "Rodando agora", "Fixadas" e todos os
//! outros, do mais recente ao mais antigo, uma linha cada); a árvore de arquivos da pasta do chat
//! aberto; no pé, as arquivadas, os agentes rodando, o sino, a busca e o "+".

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui_kit::component::{
    ElementExt as _, Selectable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Enter, Escape, InputState, MoveDown, MoveUp},
    list::ListItem,
    menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem},
    tooltip::{ManagedTooltipExt as _, Tooltip},
    tree::{TreeEntry, TreeEvent, TreeItem, TreeState, tree},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{
    AbaLateral, Buscar, Filtro, Gaveta, Janela, NovaConversa,
    componentes::{
        BotaoRedondo, CabecalhoDeSecao, CartaoDeLista, SecaoDaLista, barra_de_rolagem, EstadoVazio,
        PreviaArrasto, Sinal, TamanhoBotao, Tom, altura_da_linha_de_chat,
        Reflexo as _, VarianteRedonda, aviso, aviso_com_acao, botao_fantasma, botao_icone, campo_de_busca_de,
        campo_de_busca_pequeno,
        contagem, icone, motivo_curto, numero_painel, sinal_do_chat, variante_fantasma,
    },
    dialogos::{com_til, nome_da_pasta},
    duracao, menus,
    mensagens::nome_de_quem_mandou,
    movimento::{self, De},
    paineis::ArrastoChat,
    sem_arrastar, tempo_relativo,
};
use crate::{
    escolhas::{Agrupar, Ordem, TempoNaLista, na_tela},
    i18n::traduzir,
    modelo::{Agente, Chat, Execucao, Item, agora},
    motor::Motor,
    tema::{Cores, Lucide, Tipo as _, esp, linear, r, raio, tam},
};

/// Larguras da lista, a 100% (a conta é a mesma em qualquer zoom, porque o texto cresce junto).
/// Abaixo de cada uma, algo dá lugar ao título em vez de ser cortado no meio. As abas e as ações
/// das seções foram medidas com a peça de 6; a de 8 tira 4 da largura útil, e os limites sobem 4.
const LIMITE_ROTULOS: f32 = 288.;
const LIMITE_ESTREITA: f32 = 276.;
const LIMITE_APERTADA: f32 = 260.;
/// Abaixo disto a hora comia metade do título ("Integraç… 1 d"): o título fica com a linha.
const LIMITE_MINIMA: f32 = 220.;

/// O que cabe na lista nesta largura.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Aperto {
    /// Abaixo de 288: no hover, o cartão fica só com o "…" (que também tem Abrir ao lado).
    sem_rotulos: bool,
    /// Abaixo de 276: abas só com ícone e a prévia com o rótulo curto do motivo (o sinal já diz
    /// qual é).
    estreita: bool,
    /// Abaixo de 260: a busca de arquivos diz só "Buscar" e "Retomar tudo"
    /// ficam só com o ícone.
    apertada: bool,
    /// Abaixo de 220: a hora sai da linha e vai para a dica, e o título fica com o lugar dela. É a
    /// largura em que a lista mora com três painéis: sobravam 8 ou 10 letras de cada nome.
    minima: bool,
}

impl Aperto {
    fn de(largura_a_100: f32) -> Aperto {
        Aperto {
            sem_rotulos: largura_a_100 < LIMITE_ROTULOS,
            estreita: largura_a_100 < LIMITE_ESTREITA,
            apertada: largura_a_100 < LIMITE_APERTADA,
            minima: largura_a_100 < LIMITE_MINIMA,
        }
    }
}


/// O marcador foi desenhado com uma medida que não vale mais: a linha escolhida está noutro lugar (ou
/// não tinha medida nenhuma).
fn marcador_saiu_do_lugar(usado: Option<(f32, f32)>, agora: (f32, f32)) -> bool {
    usado.is_none_or(|(y, alto)| (y - agora.0).abs() > 0.5 || (alto - agora.1).abs() > 0.5)
}

/// Onde uma conversa aparece na lista.
#[derive(PartialEq)]
enum Secao {
    EsperandoVoce,
    Rodando,
    Fixadas,
    Conversas,
}

/// Faixas de data das conversas paradas, pela última atividade, no jeito do Linear (25/11/2026):
/// Hoje, Esta semana e Mais antigas, cada uma com o título à vista.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Faixa {
    Hoje,
    EstaSemana,
    Antigas,
}

impl Faixa {
    const TODAS: [Faixa; 3] = [Faixa::Hoje, Faixa::EstaSemana, Faixa::Antigas];

    fn nome(self) -> &'static str {
        match self {
            Faixa::Hoje => "Hoje",
            Faixa::EstaSemana => "Esta semana",
            Faixa::Antigas => "Mais antigas",
        }
    }

    /// `hoje` é a meia-noite local de hoje; os 7 dias contam a partir dela.
    fn de(instante: u64, hoje: u64) -> Faixa {
        const DIA: u64 = 86_400;
        if instante >= hoje {
            Faixa::Hoje
        } else if instante >= hoje.saturating_sub(7 * DIA) {
            Faixa::EstaSemana
        } else {
            Faixa::Antigas
        }
    }
}

/// Meia-noite, no fuso local, do dia de `instante`. Num dia em que o horário de verão começa à
/// meia-noite, ela não existe e vale a 1h (como no `mktime`).
pub(super) fn meia_noite_local(instante: u64) -> u64 {
    use chrono::{Local, TimeDelta};
    let dia = crate::modelo::no_fuso_local(instante as i64).date_naive().and_time(chrono::NaiveTime::MIN);
    let inicio = [dia, dia + TimeDelta::hours(1)].into_iter().find_map(|hora| hora.and_local_timezone(Local).earliest());
    match inicio.map(|i| i.timestamp()) {
        Some(inicio) if inicio >= 0 => inicio as u64,
        _ => instante - instante % 86_400,
    }
}

/// A faixa de data de uma conversa parada, pela posição dela na lista (`Faixa::TODAS`).
pub(super) fn faixa(instante: u64, hoje: u64) -> u64 {
    Faixa::de(instante, hoje) as u64
}

/// O que decide a seção de uma conversa parada: quando (a atividade ou a criação, pela ordem), a
/// pasta (`None` na conversa sem pasta) e o agente.
struct Parada<'a> {
    quando: u64,
    pasta: Option<&'a Path>,
    agente: Agente,
}

/// Uma seção das conversas paradas: a chave (a dos recolhidos e da animação), o nome na tela e as
/// posições das linhas dela, na ordem em que chegaram.
#[derive(Debug, PartialEq)]
struct Grupo {
    chave: String,
    nome: String,
    linhas: Vec<usize>,
}

/// A chave da seção única de "Agrupar: Nada", que também é o nome dela.
const TODAS_AS_CONVERSAS: &str = "Conversas";
const CHAVE_SEM_PASTA: &str = "pasta:";

fn chave_da_pasta(pasta: &Path) -> String {
    format!("{CHAVE_SEM_PASTA}{}", pasta.display())
}

fn chave_do_agente(agente: Agente) -> String {
    format!("agente:{}", agente.nome())
}

/// As conversas paradas (já na ordem da lista) nas seções da escolha "Agrupar". As datas e os
/// agentes têm ordem fixa; as pastas vêm na da conversa que as pôs ali (a mexida por último em cima)
/// ou, por nome, em ordem alfabética, com as sem pasta no fim.
fn agrupadas(agrupar: Agrupar, ordem: Ordem, paradas: &[Parada], hoje: u64) -> Vec<Grupo> {
    let mut grupos: Vec<(usize, Option<&Path>, Grupo)> = Vec::new();
    for (i, p) in paradas.iter().enumerate() {
        let (posicao, chave) = match agrupar {
            Agrupar::Data => {
                let faixa = Faixa::de(p.quando, hoje);
                (faixa as usize, faixa.nome().to_string())
            }
            Agrupar::Pasta => p.pasta.map_or((1, CHAVE_SEM_PASTA.to_string()), |pasta| (0, chave_da_pasta(pasta))),
            Agrupar::Agente => (Agente::TODOS.iter().position(|a| *a == p.agente).unwrap_or(usize::MAX), chave_do_agente(p.agente)),
            Agrupar::Nada => (0, TODAS_AS_CONVERSAS.to_string()),
        };
        if let Some((.., grupo)) = grupos.iter_mut().find(|(.., g)| g.chave == chave) {
            grupo.linhas.push(i);
            continue;
        }
        let nome = match agrupar {
            Agrupar::Data => traduzir(Faixa::de(p.quando, hoje).nome()).into_owned(),
            Agrupar::Pasta => p.pasta.map_or_else(|| traduzir("Sem pasta").into_owned(), nome_da_pasta),
            Agrupar::Agente => p.agente.nome().to_string(),
            Agrupar::Nada => traduzir(TODAS_AS_CONVERSAS).into_owned(),
        };
        grupos.push((posicao, p.pasta.filter(|_| agrupar == Agrupar::Pasta), Grupo { chave, nome, linhas: vec![i] }));
    }
    // Duas pastas com o mesmo nome: a de cima diz qual é ("wt/loja").
    let nomes: Vec<String> = grupos.iter().map(|(.., g)| g.nome.clone()).collect();
    for (i, (_, pasta, grupo)) in grupos.iter_mut().enumerate() {
        let repetido = nomes.iter().enumerate().any(|(j, nome)| j != i && *nome == nomes[i]);
        if let Some(pai) = pasta.filter(|_| repetido).and_then(|p| p.parent()?.file_name()) {
            grupo.nome = format!("{}/{}", pai.to_string_lossy(), grupo.nome);
        }
    }
    let por_nome = agrupar == Agrupar::Pasta && ordem == Ordem::Nome;
    grupos.sort_by_cached_key(|(posicao, _, g)| (*posicao, if por_nome { super::acentos::normalizar(&g.nome) } else { String::new() }));
    grupos.into_iter().map(|(.., g)| g).collect()
}

/// O que a ordem da lista compara, depois do quanto a busca casou: a que mexeu por último (ou a mais
/// nova) primeiro, ou o nome sem acento.
fn chave_da_ordem(ordem: Ordem, c: &Chat) -> (String, std::cmp::Reverse<u64>) {
    match ordem {
        Ordem::Atividade => (String::new(), std::cmp::Reverse(c.atualizado_em)),
        Ordem::Criacao => (String::new(), std::cmp::Reverse(c.criado_em)),
        Ordem::Nome => (super::acentos::normalizar(&c.titulo), std::cmp::Reverse(c.atualizado_em)),
    }
}

/// Uma conversa da lista e o que ela espera de você.
type DaLista<'a> = (&'a Chat, Option<Motivo>);

/// Por que uma conversa está em "Esperando você" (a regra única fica no motor).
pub(super) use crate::motor::Espera as Motivo;
#[cfg(test)]
use crate::motor::espera as motivo;
use crate::motor::Pendencia as PendenciaDoMotor;

/// O que a conversa espera de você, como aparece na lista: a resposta nova da conversa aberta
/// não conta, porque você já está lendo.
fn pendencia_visivel(motor: &Motor, chat: &Chat, selecionado: Option<&str>) -> Option<Motivo> {
    let aberta = selecionado == Some(chat.id.as_str());
    motor.espera_do_chat(chat).filter(|m| !(aberta && *m == Motivo::Nova))
}

/// O que uma pendência pede, com o que a frase dela precisa. A mesma na lista e no sino.
pub(super) enum Causa {
    /// O resumo da ferramenta ("Bash · npm test").
    Permissao(String),
    Plano,
    /// A pergunta com opções que o agente fez (o texto dela).
    Pergunta(String),
    /// O motivo já curto ("Vitral fechou").
    Parada(String),
    /// O texto do erro: vale a primeira linha.
    Erro(String),
}

impl Causa {
    /// A de uma linha do sino; a resposta nova não tem.
    pub(super) fn da_pendencia(p: &PendenciaDoMotor) -> Option<Causa> {
        Some(match p {
            PendenciaDoMotor::Permissao { resumo, .. } => Causa::Permissao(resumo.clone()),
            PendenciaDoMotor::Plano { .. } => Causa::Plano,
            PendenciaDoMotor::Pergunta { pergunta, .. } => Causa::Pergunta(pergunta.clone()),
            PendenciaDoMotor::Parada { motivo, .. } => Causa::Parada(motivo_curto(motivo)),
            PendenciaDoMotor::Erro { texto, .. } => Causa::Erro(texto.clone()),
            PendenciaDoMotor::Nova { .. } => return None,
        })
    }

    /// O rótulo, na língua da interface, e o detalhe dele ("Permissão" e "Bash · ls").
    pub(super) fn em_palavras(&self) -> (String, String) {
        let (_, rotulo, detalhe) = self.partes();
        (crate::i18n::traduzir(rotulo).into_owned(), detalhe)
    }

    /// O sinal, o rótulo e o detalhe que vem depois dele.
    fn partes(&self) -> (Sinal, &'static str, String) {
        match self {
            Causa::Permissao(resumo) => (Sinal::Pedido, "Permissão", resumo.clone()),
            Causa::Plano => (Sinal::Pedido, "Plano para aprovar", String::new()),
            Causa::Pergunta(pergunta) => (Sinal::Pedido, "Pergunta", pergunta.clone()),
            Causa::Parada(porque) => (Sinal::Parada, "Interrompida", porque.clone()),
            Causa::Erro(texto) => (Sinal::Erro, "Erro", primeira_linha(texto)),
        }
    }
}

/// O motivo de um cartão em "Esperando você", antes do texto da prévia: o ponto do sinal e o
/// rótulo ("Interrompida"). A resposta nova não tem: o ponto azul e o título em forte já dizem.
pub(super) struct MotivoDaPrevia {
    sinal: Sinal,
    rotulo: &'static str,
}

impl MotivoDaPrevia {
    /// O motivo de uma causa e o detalhe que vai depois dele.
    pub(super) fn de(causa: &Causa) -> (MotivoDaPrevia, String) {
        let (sinal, rotulo, detalhe) = causa.partes();
        (MotivoDaPrevia { sinal, rotulo }, detalhe)
    }

    /// O curto (lista estreita) fica sem rótulo: o sinal já diz o quê.
    fn rotulo(&self, curto: bool) -> String {
        if curto { String::new() } else { crate::i18n::traduzir(self.rotulo).into_owned() }
    }
}

/// O que a prévia mostra: o rótulo do motivo (o curto na lista estreita, quando há detalhe para
/// ele abrir mão) e o texto, com o " · " quando vem depois de um rótulo.
fn partes_da_previa(motivo: Option<&MotivoDaPrevia>, texto: &str, estreita: bool) -> (Option<String>, String) {
    let curto = estreita && !texto.is_empty();
    let rotulo = motivo.map(|m| m.rotulo(curto)).filter(|r| !r.is_empty());
    let texto = if rotulo.is_some() && !texto.is_empty() { format!("· {texto}") } else { texto.to_string() };
    (rotulo, texto)
}

fn primeira_linha(texto: &str) -> String {
    texto
        .lines()
        .map(|l| l.trim().trim_start_matches('#').trim())
        .find(|l| !l.is_empty())
        .unwrap_or_default()
        .chars()
        .take(120)
        .collect()
}

/// Onde a busca aparece em `texto`, ignorando maiúsculas e acento, em bytes de `texto`: a primeira
/// ocorrência de qualquer uma das palavras dela (rodada de uso, item 4.3).
fn trecho(texto: &str, busca: &str) -> Option<Range<usize>> {
    let palavras = super::acentos::palavras(busca);
    match palavras.as_slice() {
        [] => None,
        [uma] => super::acentos::primeira(texto, uma),
        varias => super::acentos::faixas_das_palavras(texto, varias).into_iter().next(),
    }
}

/// O termo achado, em forte: no título, no nome do arquivo e no recorte da prévia.
fn realce_da_busca() -> HighlightStyle {
    HighlightStyle { font_weight: Some(FontWeight::SEMIBOLD), color: Some(Cores::forte()), ..Default::default() }
}

/// Título com o peso do não lido ou com as palavras da busca em forte (cada uma, no texto
/// original); `None` quando é o simples.
fn titulo_rico(titulo: &str, busca: &str, nao_lido: bool) -> Option<StyledText> {
    let faixas = if nao_lido {
        vec![0..titulo.len()]
    } else {
        super::acentos::faixas_das_palavras(titulo, &super::acentos::palavras(busca))
    };
    if faixas.is_empty() {
        return None;
    }
    Some(StyledText::new(titulo.to_string()).with_highlights(faixas.into_iter().map(|f| (f, realce_da_busca()))))
}

/// Onde a busca casou num chat: no título (ou na pasta) ou só no texto das falas. Os que casam no
/// título vêm antes (rodada de uso, item 4.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Casou {
    NoTitulo,
    NoTexto,
}

/// O texto de um chat preparado para a busca, sem acento e em minúsculas, guardado até os itens
/// mudarem: o título com a pasta e as falas.
#[derive(Clone)]
pub(super) struct Preparado {
    assinatura: (usize, u64, String),
    /// O tamanho da última fala lida: se ela mudou (o Editar trocou a mensagem do fim), refaz tudo.
    ultima: Option<usize>,
    titulo: String,
    falas: String,
}

/// O texto de um item que entra na busca (as falas; ferramentas e resultados, não).
fn fala_do_item(item: &Item) -> Option<&str> {
    match item {
        Item::Usuario { texto, .. } | Item::Assistente { texto, .. } | Item::Entrega { texto, .. } => Some(texto),
        _ => None,
    }
}

impl Preparado {
    fn de(chat: &Chat) -> Preparado {
        let pasta = chat.cwd.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mut preparado = Preparado {
            assinatura: (0, chat.atualizado_em, chat.titulo.clone()),
            ultima: None,
            titulo: super::acentos::normalizar(&format!("{}\n{pasta}", chat.titulo)),
            falas: String::new(),
        };
        preparado.acrescentar(chat);
        preparado
    }

    /// Prepara só os itens que chegaram depois da última vez: o chat que trabalha e casa com a
    /// busca não é refeito inteiro a cada item novo.
    fn acrescentar(&mut self, chat: &Chat) {
        for item in &chat.itens[self.assinatura.0.min(chat.itens.len())..] {
            if let Some(texto) = fala_do_item(item) {
                self.falas.push_str(&super::acentos::normalizar(texto));
                self.falas.push('\n');
                self.ultima = Some(texto.len());
            }
        }
        self.assinatura = (chat.itens.len(), chat.atualizado_em, chat.titulo.clone());
    }

    /// Dá para seguir deste: mesmo título, nenhum item tirado e a última fala lida igual.
    fn serve_para(&self, chat: &Chat) -> bool {
        let (lidos, _, titulo) = &self.assinatura;
        *titulo == chat.titulo
            && *lidos <= chat.itens.len()
            && chat.itens[..*lidos].iter().rev().find_map(fala_do_item).map(str::len) == self.ultima
    }

    /// Cada palavra aparece no título, na pasta ou numa fala, em qualquer ordem.
    pub(super) fn casa(&self, palavras: &[String]) -> Option<Casou> {
        if super::acentos::tem_todas(&self.titulo, palavras) {
            return Some(Casou::NoTitulo);
        }
        palavras
            .iter()
            .all(|p| self.titulo.contains(p.as_str()) || self.falas.contains(p.as_str()))
            .then_some(Casou::NoTexto)
    }
}

/// Casa com a busca: sem acento dos dois lados e por palavras soltas. O texto preparado de cada
/// chat fica guardado em `cache` e só é refeito quando os itens mudam.
pub(super) fn casa_com_a_busca(
    cache: &std::cell::RefCell<std::collections::HashMap<String, Rc<Preparado>>>,
    c: &Chat,
    palavras: &[String],
) -> Option<Casou> {
    if palavras.is_empty() {
        return Some(Casou::NoTitulo);
    }
    preparado(cache, c).casa(palavras)
}

/// O texto preparado de um chat, do guardado (ou feito agora, se os itens mudaram).
pub(super) fn preparado(cache: &std::cell::RefCell<std::collections::HashMap<String, Rc<Preparado>>>, c: &Chat) -> Rc<Preparado> {
    let assinatura = (c.itens.len(), c.atualizado_em, c.titulo.clone());
    let mut cache = cache.borrow_mut();
    match cache.get_mut(&c.id) {
        Some(p) if p.assinatura == assinatura => p.clone(),
        Some(p) if p.serve_para(c) => {
            Rc::make_mut(p).acrescentar(c);
            p.clone()
        }
        _ => {
            let p = Rc::new(Preparado::de(c));
            cache.insert(c.id.clone(), p.clone());
            p
        }
    }
}

/// As conversas arquivadas que casam com a busca: as que casam no título primeiro, cada grupo da
/// mais recente para a mais antiga. Sem busca, nenhuma: fora dela, as arquivadas ficam em
/// Arquivadas.
fn arquivadas_que_casam<'a>(
    chats: impl Iterator<Item = &'a Chat>,
    cache: &std::cell::RefCell<std::collections::HashMap<String, Rc<Preparado>>>,
    palavras: &[String],
) -> Vec<&'a Chat> {
    if palavras.is_empty() {
        return Vec::new();
    }
    let mut lista: Vec<(Casou, &Chat)> =
        chats.filter(|c| c.arquivado).filter_map(|c| Some((casa_com_a_busca(cache, c, palavras)?, c))).collect();
    lista.sort_by_key(|(onde, c)| (*onde, std::cmp::Reverse(c.atualizado_em)));
    lista.into_iter().map(|(_, c)| c).collect()
}

/// Letras de contexto antes do termo, no recorte da prévia: poucas, para o termo caber na lista
/// estreita (com 24, "loja · …" mais o contexto empurravam o termo para fora da linha).
const ANTES_DO_TERMO: usize = 12;

/// Numa linha só: cada sequência de espaços e quebras vira um espaço.
fn uma_linha(texto: &str) -> String {
    let mut saida = String::with_capacity(texto.len());
    let mut espaco = false;
    for c in texto.chars() {
        if c.is_whitespace() {
            if !espaco {
                saida.push(' ');
            }
            espaco = true;
        } else {
            saida.push(c);
            espaco = false;
        }
    }
    saida
}

/// O pedaço de `texto` em volta de onde `busca` casou, numa linha: até 24 letras antes (a partir
/// do começo de uma palavra, com "…" quando corta) e o resto depois. A faixa é a do termo, já no
/// recorte.
fn recorte(texto: &str, busca: &str) -> Option<(String, Range<usize>)> {
    let faixa = trecho(texto, busca)?;
    let antes = &texto[..faixa.start];
    let letras: Vec<usize> = antes.char_indices().map(|(i, _)| i).collect();
    let mut inicio = letras.len().checked_sub(ANTES_DO_TERMO).map_or(0, |k| letras[k]);
    let no_meio_da_palavra = antes[..inicio].chars().next_back().is_some_and(|c| !c.is_whitespace());
    if no_meio_da_palavra && let Some(espaco) = antes[inicio..].find(char::is_whitespace) {
        inicio += espaco;
    }
    let mut saida = if inicio > 0 { "…".to_string() } else { String::new() };
    saida.push_str(&uma_linha(antes[inicio..].trim_start()));
    let comeco = saida.len();
    saida.push_str(&uma_linha(&texto[faixa.clone()]));
    let fim = saida.len();
    saida.extend(uma_linha(&texto[faixa.end..]).chars().take(160));
    Some((saida, comeco..fim))
}

/// Onde a busca casou numa conversa cujo título não casa: a fala mais recente com o termo ("Você:
/// …", ou o título da outra conversa numa mensagem que veio dela).
fn achado_na_conversa(chat: &Chat, busca: &str) -> Option<(String, Range<usize>)> {
    let (ix, texto) = fala_com_o_termo(chat, busca)?;
    let (pedaco, faixa) = recorte(texto, busca)?;
    let prefixo = match &chat.itens[ix] {
        Item::Usuario { .. } => format!("{}: ", tr!("Você")),
        Item::Entrega { de, .. } => format!("{}: ", nome_de_quem_mandou(de)),
        _ => String::new(),
    };
    let deslocar = prefixo.len();
    Some((prefixo + &pedaco, faixa.start + deslocar..faixa.end + deslocar))
}

/// A fala mais recente com o termo: o item dela e o texto.
fn fala_com_o_termo<'a>(chat: &'a Chat, busca: &str) -> Option<(usize, &'a str)> {
    chat.itens.iter().enumerate().rev().find_map(|(ix, item)| match item {
        Item::Usuario { texto, .. } | Item::Entrega { texto, .. } | Item::Assistente { texto, .. } => trecho(texto, busca).map(|_| (ix, texto.as_str())),
        _ => None,
    })
}

/// Para onde o resultado da busca leva: o item da fala e o termo como está escrito nela (com
/// várias palavras, a que casou). Nada quando o título já casa: aí o resultado é a conversa.
fn destino_do_resultado(chat: &Chat, busca: &str) -> Option<(usize, String)> {
    if busca.trim().is_empty() || trecho(&chat.titulo, busca).is_some() {
        return None;
    }
    let (ix, texto) = fala_com_o_termo(chat, busca)?;
    Some((ix, texto[trecho(texto, busca)?].to_string()))
}

/// Para a próxima posição do realce com `tecla`, numa lista de `n` cartões.
fn posicao_do_realce(n: usize, atual: Option<usize>, tecla: &str) -> Option<usize> {
    if n == 0 {
        return None;
    }
    match tecla {
        "down" => Some(atual.map_or(0, |i| (i + 1).min(n - 1))),
        "up" => Some(atual.map_or(0, |i| i.saturating_sub(1))),
        "home" => Some(0),
        "end" => Some(n - 1),
        _ => None,
    }
}

/// "3 rodando": a pasta inteira, sem filtro; nada quando nada roda. Saiu do rodapé da lista no
/// Linear (a seção Rodando já conta); fica para os testes.
#[cfg(test)]
fn texto_agentes(rodando: usize) -> Option<String> {
    (rodando > 0).then(|| format!("{rodando} rodando"))
}

/// "1.234": o milhar separado por ponto.
pub(super) fn milhar(n: usize) -> String {
    let digitos = n.to_string();
    let mut texto = String::new();
    for (i, c) in digitos.chars().enumerate() {
        if i > 0 && (digitos.len() - i) % 3 == 0 {
            texto.push('.');
        }
        texto.push(c);
    }
    texto
}

/// Uma pasta ou um arquivo da árvore, com os filhos já em ordem (pastas antes, sem caixa).
#[derive(Debug, PartialEq)]
struct No {
    nome: String,
    caminho: String,
    pasta: bool,
    filhos: Vec<No>,
}

/// A árvore dos caminhos relativos ("src/ui/lateral.rs").
fn montar_arvore(caminhos: &[String]) -> Vec<No> {
    #[derive(Default)]
    struct Pasta {
        pastas: BTreeMap<String, Pasta>,
        arquivos: Vec<String>,
    }
    fn converter(pasta: Pasta, prefixo: &str) -> Vec<No> {
        let junta = |nome: &str| if prefixo.is_empty() { nome.to_string() } else { format!("{prefixo}/{nome}") };
        let mut pastas: Vec<No> = pasta
            .pastas
            .into_iter()
            .map(|(nome, p)| {
                let caminho = junta(&nome);
                No { filhos: converter(p, &caminho), nome, caminho, pasta: true }
            })
            .collect();
        let mut arquivos: Vec<No> = pasta
            .arquivos
            .into_iter()
            .map(|nome| No { caminho: junta(&nome), nome, pasta: false, filhos: Vec::new() })
            .collect();
        pastas.sort_by_key(|n| n.nome.to_lowercase());
        arquivos.sort_by_key(|n| n.nome.to_lowercase());
        pastas.extend(arquivos);
        pastas
    }
    let mut raiz = Pasta::default();
    for caminho in caminhos {
        let mut partes: Vec<&str> = caminho.split('/').filter(|p| !p.is_empty()).collect();
        // Com a barra no fim é uma pasta sem nada dentro ainda (a ignorada, lida ao abrir).
        let arquivo = if caminho.ends_with('/') { None } else { partes.pop() };
        if arquivo.is_none() && partes.is_empty() {
            continue;
        }
        let mut atual = &mut raiz;
        for parte in partes {
            atual = atual.pastas.entry(parte.to_string()).or_default();
        }
        if let Some(arquivo) = arquivo {
            atual.arquivos.push(arquivo.to_string());
        }
    }
    converter(raiz, "")
}

/// No fim do caminho de uma linha da árvore que só avisa ("Lendo…", "Pasta vazia"): não é
/// arquivo, não abre e não tem ações.
const MARCA_DE_AVISO: char = '\u{1}';

/// Põe uma linha de aviso em cada pasta sem nada dentro (só acontece com as ignoradas, que são
/// lidas ao abrir): "Lendo…" até a leitura chegar e "Pasta vazia" na que foi lida e não tem nada.
/// Sem um filho, a árvore do kit a trataria como arquivo, e não haveria como abri-la.
fn avisos_das_pastas_vazias(nos: &mut [No], carregadas: &std::collections::BTreeSet<String>) {
    for no in nos.iter_mut().filter(|n| n.pasta) {
        if no.filhos.is_empty() {
            let lida = carregadas.contains(&format!("{}/", no.caminho));
            no.filhos.push(No {
                nome: if lida { tr!("Pasta vazia") } else { tr!("Lendo…") }.to_string(),
                caminho: format!("{}/{MARCA_DE_AVISO}", no.caminho),
                pasta: false,
                filhos: Vec::new(),
            });
        } else {
            avisos_das_pastas_vazias(&mut no.filhos, carregadas);
        }
    }
}

/// Os itens do `Tree` do kit: abertas as pastas que já estavam e o caminho até o arquivo aberto.
fn itens_da_arvore(nos: Vec<No>, abertas: &HashSet<String>, aberto: Option<&str>) -> Vec<TreeItem> {
    nos.into_iter()
        .map(|no| {
            let abrir = no.pasta
                && (abertas.contains(&no.caminho)
                    || aberto.is_some_and(|a| a.starts_with(&format!("{}/", no.caminho))));
            TreeItem::new(no.caminho, no.nome)
                .children(itens_da_arvore(no.filhos, abertas, aberto))
                .expanded(abrir)
        })
        .collect()
}

/// As pastas abertas de uma árvore (para mantê-las ao reler os arquivos).
fn pastas_abertas(arvore: &TreeState) -> HashSet<String> {
    (0..)
        .map_while(|ix| arvore.entry(ix))
        .filter(|e| e.is_folder() && e.is_expanded())
        .map(|e| e.item().id.to_string())
        .collect()
}

/// O que a lista precisa saber em todo cartão.
struct Contexto {
    busca: String,
    aperto: Aperto,
    /// A lista tem o foco e a última entrada veio do teclado: o realce aparece.
    teclado: bool,
    motor: Entity<Motor>,
    janela: WeakEntity<Janela>,
    /// Quanto cada seção está aberta (0 a 1), andando quando ela abre ou fecha.
    aberturas: HashMap<String, f32>,
    /// Onde o marcador desliza atrás das linhas neste desenho (o topo e a altura medidos no
    /// anterior): com ele, a linha escolhida fica sem fundo.
    marcador: Option<(f32, f32)>,
}

/// Um cartão que o teclado alcança: o chat, a posição entre os filhos da lista (para rolar até
/// ele) e se o Enter também foca a caixa.
struct Navegavel {
    chat: String,
    indice: usize,
    pendencia: bool,
}

/// Os filhos da lista de conversas, numa sequência só (assim a rolagem chega a cada um).
#[derive(Default)]
struct Montagem {
    itens: Vec<AnyElement>,
    navegaveis: Vec<Navegavel>,
    /// As posições (entre os filhos da lista) que estão perto da área à vista: fora delas, o cartão
    /// vira um espaço da mesma altura. `None` desenha tudo.
    a_vista: Option<Range<usize>>,
}

/// Quanto uma seção da lista está aberta (0 a 1): anda em 280 ms quando ela abre ou fecha, como a
/// altura das seções do protótipo (dono, 27/11/2026: "tá faltando um monte de animações").
fn abertura_da_secao(nome: &str, aberta: bool, window: &mut Window, cx: &mut App) -> f32 {
    movimento::valor(SharedString::from(format!("abertura-secao-{nome}")), if aberta { 1f32 } else { 0f32 }, movimento::DESLIZAR, movimento::Curva::Mover, window, cx)
}

/// As posições da lista corrida que ficam perto da área à vista, com uma tela de folga para cada
/// lado. A lista redesenha a cada tecla e a cada evento de qualquer chat: com 130 chats, montar
/// todos os cartões (menu, arrasto, botões, dica) era o que mais pesava com a lista aberta. Sem
/// o tamanho da área (o primeiro quadro), tudo é desenhado.
fn linhas_a_vista(rolado: f32, visivel: f32, altura: f32, margem: f32) -> Option<Range<usize>> {
    if altura < 8. || visivel <= 0. {
        return None;
    }
    let passo = altura + margem;
    let folga = visivel.max(passo * 12.);
    let de = ((rolado - folga) / passo).floor().max(0.) as usize;
    let ate = ((rolado + visivel + folga) / passo).ceil().max(0.) as usize + 1;
    Some(de..ate)
}

impl Montagem {
    /// O título de uma seção.
    fn secao(&mut self, s: SecaoDaLista) {
        self.itens.push(s.into_any_element());
    }

    /// As linhas de uma seção que abre ou fecha (`t` de 0 a 1): cada uma na altura de `t` vezes a
    /// dela, com o fade, como a seção inteira abrindo na altura no protótipo (as linhas da lista têm
    /// todas a mesma altura). Parada e aberta, nada muda.
    fn na_altura(&mut self, ini: usize, t: f32) {
        if t >= 1. {
            return;
        }
        for item in &mut self.itens[ini..] {
            let linha = std::mem::replace(item, div().into_any_element());
            *item = div().flex_none().overflow_hidden().h(r(altura_da_linha_de_chat() * t)).opacity(t).child(linha).into_any_element();
        }
    }

    fn navegavel(&mut self, e: AnyElement, chat: &str, pendencia: bool) {
        self.navegaveis.push(Navegavel { chat: chat.to_string(), indice: self.itens.len(), pendencia });
        self.itens.push(e);
    }
}

/// O que a aba Arquivos mostra: a pasta do chat aberto, os arquivos dela e, com busca, os que
/// casam.
struct Arquivos {
    pasta: Option<PathBuf>,
    lista: Rc<Vec<String>>,
    /// Com o "Mostrar ignorados" e a leitura já feita: o que o git ignora.
    ignorados: Option<Rc<super::seletor_arquivos::Ignorados>>,
    achados: Option<Rc<Vec<String>>>,
    arvore: Option<Entity<TreeState>>,
    rolagem: UniformListScrollHandle,
}

/// Linha de 20 (na altura do título) ou 16 (na da prévia) da coluna da meta.
fn linha_meta(altura: f32) -> Div {
    div().h(r(altura)).flex().items_center().justify_end().gap(esp::E4)
}

/// A hora de um cartão ("12 min", "3 d"): metadado com dígitos tabulares, para os números ficarem
/// numa coluna só. Era mono de 11 apagado, que dava 2,6 a 3,4:1 e um espaço largo em "5  d"
/// (relatório de design, 16/11/2026).
fn hora_do_cartao() -> Div {
    // 12,5 no tênue da lista (protótipo Linear, 25/11/2026).
    linha_meta(20.).metadado().text_size(r(12.5))
}

/// A hora da última atividade, ou o dia quando não foi hoje: "14:32", "12/10".
fn hora_ou_data(instante: u64, agora: u64) -> String {
    if crate::modelo::dia_local(instante) == crate::modelo::dia_local(agora) {
        crate::modelo::hora_local(instante)
    } else {
        crate::modelo::data_curta(instante)
    }
}

/// As chaves de todas as seções que a lista pode mostrar agora: cada uma tem a animação dela, e
/// a montagem da lista só lê.
fn chaves_das_secoes(motor: &Motor) -> Vec<String> {
    let mut chaves: Vec<String> = ["Rodando", "Esperando você", "Fixadas"].map(str::to_string).into();
    match motor.config.lista_agrupar {
        Agrupar::Data => chaves.extend(Faixa::TODAS.map(|f| f.nome().to_string())),
        Agrupar::Pasta => {
            let pastas: HashSet<&Path> = motor.chats_da_lista().filter(|c| c.bot.is_none() && !motor.sem_pasta(c)).map(|c| c.cwd.as_path()).collect();
            chaves.extend(pastas.into_iter().map(chave_da_pasta));
            chaves.push(CHAVE_SEM_PASTA.to_string());
        }
        Agrupar::Agente => chaves.extend(Agente::TODOS.map(chave_do_agente)),
        Agrupar::Nada => chaves.push(TODAS_AS_CONVERSAS.to_string()),
    }
    chaves
}

/// A prévia: o motivo (o ponto do sinal e o rótulo em texto) e o texto tênue cortado, separados
/// por " · ". Na lista estreita o rótulo sai quando há texto, porque o sinal basta. O sino usa a
/// mesma.
pub(super) fn previa_elemento(motivo: Option<&MotivoDaPrevia>, texto: String, estreita: bool) -> Div {
    let (rotulo, texto) = partes_da_previa(motivo, &texto, estreita);
    div()
        .flex()
        .items_center()
        .gap(esp::E4)
        .min_w_0()
        .when_some(motivo, |d, m| d.child(m.sinal.ponto(6.)))
        .when_some(rotulo, |d, rotulo| {
            // O rótulo vem antes do texto e, sem lugar, encolhe com reticências; o curto não.
            d.child(
                div()
                    .when(estreita, |d| d.flex_none())
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(Cores::texto())
                    .child(rotulo),
            )
        })
        .child(div().flex_1().min_w_0().truncate().child(texto))
}

/// A busca da lista: o `campo_de_busca` sem o atalho e com o texto curto; o que ela acha e o
/// Ctrl+K ficam na dica.
fn campo_da_lista(estado: &Entity<InputState>, aba: AbaLateral, estreita: bool, window: &Window, cx: &App) -> Stateful<Div> {
    let focado = estado.read(cx).focus_handle(cx).is_focused(window);
    let conversas = aba == AbaLateral::Conversas;
    // O atalho ("Ctrl" "K") à direita, com o campo vazio e sem foco; abaixo de 276 de lista, nada.
    // Só na aba Conversas: o Ctrl+K leva a ela, então na busca de arquivos ele enganaria.
    let atalho: Option<Box<dyn Action>> = (!estreita && conversas).then(|| Box::new(Buscar) as Box<dyn Action>);
    // No alto da lista, a busca e o "+" com 30 (protótipo Linear, 25/11/2026).
    campo_de_busca_de("busca-lista", estado, atalho, 30., window, cx)
        // Com o cursor no campo, a dica sairia por cima dos resultados.
        .when(!focado, |s| {
            s.dica_no_ponteiro(move |window, cx| {
                if conversas {
                    Tooltip::new(tr!("Buscar nas conversas\nNos títulos e nas mensagens, também das arquivadas")).action(&Buscar, None).build(window, cx)
                } else {
                    Tooltip::new(tr!("Buscar nos arquivos da pasta")).build(window, cx)
                }
            })
        })
}

/// Botão pequeno de texto no cabeçalho de uma seção ("Retomar tudo"); na
/// lista apertada, só o ícone, com o rótulo na dica.
fn botao_de_secao(
    id: &'static str,
    rotulo: SharedString,
    icone_: Lucide,
    apertada: bool,
    window: &Window,
    cx: &App,
) -> Button {
    if apertada {
        return botao_icone(id, icone_, rotulo, TamanhoBotao::Linha, window, cx).h(r(20.));
    }
    Button::new(id)
        .custom(variante_fantasma(cx).foreground(Cores::tenue()))
        .h(r(20.))
        .px(esp::E6)
        .rounded(raio::de(20.))
        .child(div().metadado().font_weight(FontWeight::MEDIUM).child(rotulo))
}

/// Onde as seções recolhidas ficam no `interface.json`: a lista volta como estava.
pub(super) const CHAVE_DAS_RECOLHIDAS: &str = "secoes_recolhidas";

/// Recolhe ou mostra a seção de chave `chave`.
fn alternar_secao(janela: WeakEntity<Janela>, chave: String) -> impl Fn(&mut Window, &mut App) + 'static {
    move |_, cx| {
        let _ = janela.update(cx, |this, cx| {
            if !this.secoes_recolhidas.remove(&chave) {
                this.secoes_recolhidas.insert(chave.clone());
            }
            super::gravar_interface(CHAVE_DAS_RECOLHIDAS, serde_json::json!(this.secoes_recolhidas), cx);
            cx.notify();
        });
    }
}

/// Menu de um arquivo ou pasta da aba Arquivos (o "…" do hover e o clique direito).
fn menu_do_arquivo(
    menu: PopupMenu,
    janela: WeakEntity<Janela>,
    pasta_do_chat: PathBuf,
    caminho: String,
    pasta: bool,
) -> PopupMenu {
    let completo = pasta_do_chat.join(&caminho);
    let onde = if pasta {
        completo.clone()
    } else {
        completo.parent().map(Path::to_path_buf).unwrap_or_else(|| pasta_do_chat.clone())
    };
    let (mencao, copia) = (caminho.clone(), caminho);
    menu.when(!pasta, |menu| {
        menu.item(PopupMenuItem::new(tr!("Mencionar na conversa")).icon(Lucide::AtSign).on_click(
            move |_, window, cx| {
                let _ = janela.update(cx, |this, cx| this.mencionar(&mencao, window, cx));
            },
        ))
        .separator()
    })
    .item(
        PopupMenuItem::new(tr!("Abrir no {editor}", editor = crate::sistema::programas::editor().nome))
            .icon(Lucide::CodeXml)
            .external()
            .on_click(move |_, _, _| crate::sistema::abrir_no_editor(&completo, None)),
    )
    .item(PopupMenuItem::new(tr!("Copiar o caminho")).icon(Lucide::Copy).on_click(move |_, window, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(copia.clone()));
        window.push_notification(aviso(Tom::Pronto, tr!("Caminho copiado")), cx);
    }))
    .item(
        PopupMenuItem::new(tr!("Mostrar na pasta"))
            .icon(Lucide::FolderOpen)
            .external()
            .on_click(move |_, _, cx| crate::sistema::abrir_pasta(&onde, cx)),
    )
}

/// Mencionar e "…" de um arquivo, no hover da linha do `grupo`.
fn acoes_do_arquivo(
    grupo: &'static str,
    ix: usize,
    janela: WeakEntity<Janela>,
    pasta: PathBuf,
    caminho: String,
    window: &Window,
    cx: &App,
) -> Stateful<Div> {
    let (j, c) = (janela.clone(), caminho.clone());
    // O lugar das ações só fica reservado no hover da linha, como no cartão da lista de chats: o
    // id faz o `group_hover` valer já no layout. Fora dele, o nome vai até o fim da linha; as
    // ações, invisíveis, ocupavam 50 px e cortavam "AGENTS…" e "README…" ao lado de pastas
    // inteiras (relatório de aparência, 16/11/2026, V14). Os botões ficam absolutos na ponta
    // direita (com o menu aberto, a âncora não anda).
    div()
        .id(("acoes-arquivo", ix))
        .relative()
        .flex_none()
        .h_full()
        .min_w(r(0.))
        .group_hover(grupo, |s| s.min_w(r(50.)))
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .right_0()
                .flex()
                .items_center()
                .gap(esp::E2)
                .opacity(0.)
                .group_hover(grupo, |s| s.opacity(1.))
                .child(
                    botao_icone(("mencionar-arquivo", ix), Lucide::AtSign, tr!("Mencionar na conversa"), TamanhoBotao::Linha, window, cx)
                        .on_click(move |_, window, cx| {
                            let _ = j.update(cx, |this, cx| this.mencionar(&c, window, cx));
                        }),
                )
                .child(
                    botao_icone(("mais-do-arquivo", ix), Lucide::Ellipsis, tr!("Mais opções do arquivo\nTambém no clique direito"), TamanhoBotao::Linha, window, cx)
                        .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                            menu_do_arquivo(menu, janela.clone(), pasta.clone(), caminho.clone(), false)
                        }),
                ),
        )
}

/// Uma linha da árvore de arquivos no jeito do Linear (25/11/2026): 24 de altura, 14 de recuo por
/// nível, a seta de 12 no apagado, o ícone de 14 e o nome em 12,5; à direita, a letra do git (M,
/// A); a pasta com mudança dentro fica com o nome âmbar.
#[allow(clippy::too_many_arguments)]
fn linha_da_arvore(
    ix: usize,
    entrada: &TreeEntry,
    pasta: &Path,
    aberto: Option<&str>,
    ignorados: Option<&super::seletor_arquivos::Ignorados>,
    marcas: Option<&super::git_da_pasta::MarcasDoGit>,
    janela: &WeakEntity<Janela>,
    window: &Window,
    cx: &App,
) -> ListItem {
    const GRUPO: &str = "linha-da-arvore";
    let caminho = entrada.item().id.to_string();
    let recuo = 6. + 14. * entrada.depth() as f32;
    // A linha que só avisa, dentro de uma pasta ignorada: "Lendo…" ou "Pasta vazia".
    if caminho.ends_with(MARCA_DE_AVISO) {
        return ListItem::new(ix).h(r(24.)).py_0().pl(r(recuo + 18.)).pr(esp::E8).child(
            div().text_size(r(12.)).text_color(Cores::apagado()).child(entrada.item().label.clone()),
        );
    }
    let e_pasta = entrada.is_folder();
    let expandida = entrada.is_expanded();
    // O que o git ignora aparece em tom tênue: é o que não vai para o commit.
    let ignorado = ignorados.is_some_and(|i| {
        i.entradas.binary_search(&caminho).is_ok() || i.entradas.binary_search(&format!("{caminho}/")).is_ok()
    });
    let marca = marcas.and_then(|m| m.arquivos.get(&caminho)).filter(|_| !e_pasta).copied();
    let mudou_dentro = e_pasta && marcas.is_some_and(|m| m.pastas.contains(&caminho));
    let escolhido = aberto == Some(caminho.as_str());
    let simbolo = match e_pasta {
        true => Lucide::Folder,
        // Uma imagem se acha na árvore pelo ícone, antes de abrir.
        _ if crate::claude::imagem_de_ver(Path::new(&caminho)) => Lucide::FileImage,
        _ => Lucide::File,
    };
    // A seta gira ao abrir e fechar a pasta (220 ms no protótipo), em vez de trocar de ícone.
    let seta = e_pasta.then(|| {
        let id = SharedString::from(format!("seta-arvore-{caminho}"));
        movimento::com_estado(move |window, cx| super::componentes::seta_que_gira(id, expandida, 12., window, cx).into_any_element())
    });
    let cor_do_nome = if mudou_dentro {
        Cores::ambar()
    } else if ignorado {
        Cores::tenue()
    } else {
        Cores::texto_da_fala()
    };
    let item = ListItem::new(ix)
        .group(GRUPO)
        .h(r(24.))
        .py_0()
        .pl(r(recuo))
        .pr(esp::E8)
        .rounded(raio::de(20.))
        .when(escolhido, |l| l.bg(Cores::selecao()))
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .gap(esp::E6)
                .child(div().flex_none().w(r(12.)).text_color(Cores::apagado()).children(seta))
                .child(div().flex_none().text_color(Cores::tenue()).child(icone(simbolo, 14., window)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        // O arquivo corta no meio, para a extensão ficar à vista; a pasta, no fim.
                        .map(|s| if e_pasta { s.truncate() } else { s.overflow_hidden().whitespace_nowrap().text_ellipsis_middle() })
                        .text_size(r(12.5))
                        .line_height(r(16.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(cor_do_nome)
                        .child(entrada.item().label.clone()),
                )
                .children(marca.map(|(letra, cor)| {
                    div().flex_none().font_family(crate::tema::FONTE_MONO).text_size(r(10.5)).font_weight(FontWeight::SEMIBOLD).text_color(cor).child(letra)
                }))
                .when(!e_pasta, |d| {
                    d.child(acoes_do_arquivo(GRUPO, ix, janela.clone(), pasta.to_path_buf(), caminho.clone(), window, cx))
                }),
        );
    if e_pasta {
        return item;
    }
    let (janela, raiz) = (janela.clone(), pasta.to_path_buf());
    item.on_click(move |_, window, cx| {
        let _ = janela.update(cx, |this, cx| this.abrir_arquivo(raiz.clone(), caminho.clone(), window, cx));
    })
}

/// Um resultado da busca de arquivos: o nome com o trecho em forte e a pasta cortada no meio.
#[allow(clippy::too_many_arguments)]
fn linha_achada(
    ix: usize,
    caminho: &str,
    termo: &str,
    pasta: &Path,
    aberto: Option<&str>,
    janela: &WeakEntity<Janela>,
    window: &Window,
    cx: &App,
) -> AnyElement {
    const GRUPO: &str = "linha-achada";
    let (dir, nome) = match caminho.rsplit_once('/') {
        Some((d, n)) => (format!("{d}/"), n.to_string()),
        None => (String::new(), caminho.to_string()),
    };
    let escolhido = aberto == Some(caminho);
    let nome_rico = match trecho(&nome, termo) {
        Some(faixa) => StyledText::new(nome.clone()).with_highlights([(faixa, realce_da_busca())]),
        None => StyledText::new(nome.clone()),
    };
    let dica = SharedString::from(caminho.to_string());
    let (j_clique, j_menu) = (janela.clone(), janela.clone());
    let (p_clique, c_clique, c_menu) = (pasta.to_path_buf(), caminho.to_string(), caminho.to_string());
    let pasta_menu = pasta.to_path_buf();
    div()
        .id(("arquivo-achado", ix))
        .group(GRUPO)
        .relative()
        .flex()
        .items_center()
        .gap(esp::E8)
        .h(r(32.))
        .px(esp::E8)
        .rounded(raio::CONTROLE)
        .cursor_pointer()
        .when(escolhido, |d| d.bg(Cores::selecao()))
        .when(!escolhido, |d| d.hover(|s| s.bg(Cores::hover())))
        .child(div().flex_none().text_color(Cores::tenue()).child(icone(Lucide::FileText, 16., window)))
        // O nome corta no meio para a extensão continuar à vista; a pasta some antes.
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis_middle()
                .corpo_ui()
                .text_color(Cores::texto())
                .child(nome_rico),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis_middle()
                .metadado()
                .text_color(Cores::apagado())
                .child(dir),
        )
        .child(acoes_do_arquivo(GRUPO, ix, janela.clone(), pasta.to_path_buf(), caminho.to_string(), window, cx))
        .dica_no_ponteiro(move |window, cx| Tooltip::new(dica.clone()).build(window, cx))
        .on_click(move |_, window, cx| {
            let _ = j_clique.update(cx, |this, cx| this.abrir_arquivo(p_clique.clone(), c_clique.clone(), window, cx));
        })
        .context_menu(move |menu, _, _| menu_do_arquivo(menu, j_menu.clone(), pasta_menu.clone(), c_menu.clone(), false))
        .into_any_element()
}

impl Janela {
    pub(super) fn lateral(
        &mut self,
        motor_entidade: &Entity<Motor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        // A largura vem do quadro anterior (a divisória redimensiona a lista), guardada a 100%:
        // com o zoom mudando, a lista cresce junto e a conta já sai certa no primeiro quadro.
        let inicial = self.larguras.lista;
        let largura = window.use_keyed_state("largura-da-lista", cx, move |_, _| inicial);
        let largura_atual = *largura.read(cx);
        let aperto = Aperto::de(largura_atual);
        // O texto da busca: "Buscar", e o resto na dica do campo (com o Ctrl+K).
        let dica = tr!("Buscar");
        if self.dica_busca != dica {
            self.dica_busca = dica.clone();
            self.busca.update(cx, |b, cx| b.set_placeholder(dica, window, cx));
        }
        let busca = self.busca.read(cx).value().to_lowercase();
        // A aba Arquivos mostra a pasta do chat aberto.
        let conversas = self.aba == AbaLateral::Conversas;
        let dos_bots = self.aba == AbaLateral::Bots;
        let arquivos = (!conversas && !dos_bots).then(|| {
            let pasta = self.selecionado.as_ref().and_then(|id| motor_entidade.read(cx).chat(id)).map(|c| c.cwd.clone());
            self.preparar_arquivos(pasta, &busca, window, cx)
        });
        // Com texto na busca e o cursor nela, o resultado marcado aparece mesmo sem o foco na lista:
        // é o que o Enter abre (rodada de uso, item 4.1).
        let busca_ativa = !busca.is_empty() && self.busca.read(cx).focus_handle(cx).is_focused(window);
        let teclado = (self.foco_lista.is_focused(window) && window.last_input_was_keyboard()) || busca_ativa;
        // Quanto cada seção da lista está aberta, andando quando ela abre ou fecha: calculado aqui,
        // onde há a janela para guardar o estado (a montagem da lista só lê).
        let aberturas: HashMap<String, f32> = chaves_das_secoes(motor_entidade.read(cx))
            .into_iter()
            .map(|chave| {
                let aberta = !(busca.is_empty() && self.secoes_recolhidas.contains(&chave));
                let t = abertura_da_secao(&chave, aberta, window, cx);
                (chave, t)
            })
            .collect();
        // O escolhido desliza (o `.marcador` do `#chats` do protótipo; dono, 27/11/2026: "tá
        // faltando um monte de animações"): a linha dele foi medida no desenho anterior, e o
        // marcador anda até lá. Sem a medida (a linha não está na tela), a linha pinta o fundo.
        // Com outro chat escolhido desde aquele desenho, a medida ainda é da linha de antes: ela só diz
        // de onde o marcador sai, e vale por um quadro. A linha nova pode nem estar na lista (numa
        // seção recolhida, arquivada, de um bot), e aí ninguém mais pedia desenho: o marcador ficava
        // pintado atrás da conversa errada.
        let medido = self.marcador_da_lista.replace(None);
        if medido.as_ref().is_some_and(|(chat, ..)| self.selecionada_a_vista() != Some(chat.as_str())) {
            let janela = cx.entity().downgrade();
            window.on_next_frame(move |_, cx| {
                let _ = janela.update(cx, |_, cx| cx.notify());
            });
        }
        let medido = medido.map(|(_, y, alto)| (y, alto));
        // A altura vai junto: com duas linhas (na busca, num rascunho), ele cobria só a primeira.
        let marcador_y = medido.map(|(alvo, alto)| (movimento::valor("marcador-dos-chats", alvo, movimento::DESLIZAR, movimento::Curva::Mover, window, cx), alto));
        let motor = motor_entidade.read(cx);
        let ctx = Contexto {
            marcador: medido,
            aberturas,
            busca: busca.clone(),
            aperto,
            teclado,
            motor: motor_entidade.clone(),
            janela: cx.entity().downgrade(),
        };

        let abas = self.abas_da_lista(motor, &ctx, conversas, window, cx);
        let montagem = if conversas { self.lista_conversas(motor, &ctx, window, cx) } else { Montagem::default() };
        // Com a busca ativa, o primeiro resultado já vem marcado: o realce que saiu da lista (o
        // termo mudou) volta ao primeiro, no quadro seguinte.
        if busca_ativa
            && conversas
            && let Some(primeiro) = montagem.navegaveis.first()
            && !self.realce_lista.as_ref().is_some_and(|r| montagem.navegaveis.iter().any(|n| n.chat == *r))
        {
            self.realce_lista = Some(primeiro.chat.clone());
            window.refresh();
        }
        let linha_busca = self.linha_da_busca(&montagem, &ctx, window, cx);
        let escopo = self.linha_escopo(motor, arquivos.as_ref(), &ctx, window, cx);
        let conteudo = match &arquivos {
            _ if dos_bots => self.conteudo_dos_bots(motor, &ctx, window, cx),
            Some(a) => self.conteudo_arquivos(a, &ctx, &self.busca.clone(), None, window, cx),
            None => {
                let navegaveis = Rc::new(montagem.navegaveis);
                let lista = v_flex()
                    .id("lista-lateral")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.rolagem_lista)
                    .track_focus(&self.foco_lista)
                    .on_key_down(cx.listener(move |this, ev: &KeyDownEvent, window, cx| {
                        this.tecla_na_lista(&navegaveis, ev, window, cx)
                    }))
                    // O topo do conteúdo (rola junto), para a linha escolhida medir onde está.
                    .child({
                        let topo = self.topo_da_lista.clone();
                        div().flex_none().h_0().on_prepaint(move |limites, _, _| topo.set(f32::from(limites.origin.y)))
                    })
                    .children(marcador_y.map(|(y, alto)| {
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top(px(y))
                            .h(px(alto))
                            .rounded(raio::controle())
                            .bg(Cores::selecao_da_lista())
                    }))
                    .children(montagem.itens)
                    .child(div().flex_none().h(esp::E16));
                // A área vai até a borda da peça (a barra fina fica ali) e devolve os 8 de margem.
                // A barra é irmã da lista, como a dos achados: dentro dela, rolava junto com os
                // cartões e o trilho saía do lugar (dono, 16/11/2026: "a barra de rolagem daqui
                // tá bugada ainda").
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .mr(r(-8.))
                    .pr(esp::PECA)
                    // Sem o degradê no pé (dono, 25/11/2026: "tá com uma sombra aqui embaixo"):
                    // no protótipo Linear a lista corta seca em cima da barra de baixo.
                    .child(lista)
                    .child(barra_de_rolagem("barra-lista", &self.rolagem_lista))
                    .into_any_element()
            }
        };

        // Conversas ↔ Arquivos: o conteúdo novo entra com fade (a pílula do segmentado já anda).
        let aba = self.aba;
        let trocou = self.aba_vista.replace(aba).is_some_and(|antes| antes != aba);
        let id_aba = if aba == AbaLateral::Conversas { "lista-entra-conversas" } else { "lista-entra-arquivos" };
        let conteudo = movimento::entrada(id_aba, trocou, De::Parado, div().flex_1().min_h_0().w_full().flex().flex_col().child(conteudo));
        v_flex()
            .size_full()
            .min_w_0()
            .pl(linear::LISTA_ESQUERDA)
            .pr(linear::LISTA_DIREITA)
            .rounded(crate::tema::raio_da_peca())
            .on_prepaint(move |limites, window, _| {
                let nova = limites.size.width.as_f32() / super::escala(window);
                if (nova - largura_atual).abs() > 0.5 {
                    window.on_next_frame(move |_, cx| {
                        largura.update(cx, |l, cx| {
                            *l = nova;
                            cx.notify();
                        })
                    });
                }
            })
            // Linear (25/11/2026): a busca e o "+" no alto, na fileira de cima; logo abaixo,
            // Conversas e Ideias (os Arquivos saíram daqui em 27/11/2026 e ficam só na direita). O logo, as Arquivadas e o sino foram para a
            // barra de baixo da janela.
            .child(self.topo_da_lista(linha_busca))
            .child(abas)
            .children(escopo)
            .child(conteudo)
            .child(div().flex_none().h(esp::E8))
            // Sem fundo nem aresta: a lista é a própria base da janela (duas camadas: a base com
            // a lista e a borda, e os cartões por cima). Na gaveta, a superfície é a da gaveta.
    }

    /// Conversas e Ideias, um embaixo do outro, no jeito do Linear (25/11/2026), no lugar
    /// do segmentado Conversas · Arquivos: o escolhido na cor cheia. Ideias (Ctrl+I) abre o quadro
    /// no lugar das conversas, e Conversas volta a elas. O ponto azul-claro na de Conversas quando algo
    /// espera você e você está nos arquivos ou nas Ideias.
    fn abas_da_lista(&self, motor: &Motor, ctx: &Contexto, conversas: bool, window: &Window, cx: &Context<Self>) -> Div {
        let pendentes = motor.precisa_de_voce().numero();
        // 32 de altura, 9 dos lados e entre o ícone e o nome, texto de 13,5 (protótipo Linear).
        let linha = |id: &'static str, simbolo: Lucide, nome: SharedString, escolhido: bool| {
            div()
                .id(id)
                .flex()
                .flex_none()
                .items_center()
                .gap(linear::ITEM_LADO)
                .h(r(32.))
                .px(linear::ITEM_LADO)
                .rounded(raio::CONTROLE)
                .text_size(r(13.5))
                .font_weight(FontWeight::MEDIUM)
                .cursor_pointer()
                .text_color(Cores::texto())
                // O fundo do escolhido é o marcador, que desliza atrás dos itens (abaixo).
                .when(!escolhido, |d| d.hover(|s| s.bg(Cores::hover())))
                .child(div().flex_none().text_color(if escolhido { Cores::texto() } else { Cores::tenue_da_lista() }).child(icone(simbolo, 16., window)))
                .child(div().flex_1().min_w_0().truncate().child(nome))
        };
        let trocar = |aba: AbaLateral| {
            let janela = ctx.janela.clone();
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                let _ = janela.update(cx, |this, cx| {
                    this.rolagem_lista.set_offset(point(px(0.), px(0.)));
                    this.realce_lista = None;
                    this.trocar_aba(aba, window, cx);
                });
            }
        };
        let no_quadro = self.quadro.is_some();
        let dos_bots = self.aba == AbaLateral::Bots;
        // O fluxo que espera a sua aprovação acende o ponto do item Bots.
        let ponto_do_time = (motor.fluxos_esperando() > 0).then(|| div().flex_none().size(r(7.)).rounded_full().bg(Cores::espera()));
        let ponto = ((!conversas || no_quadro) && pendentes > 0).then(|| div().flex_none().size(r(7.)).rounded_full().bg(Cores::espera()));
        let atalho = (!ctx.aperto.estreita).then(|| div().flex_none().text_size(r(11.)).text_color(Cores::tenue_da_lista()).child("Ctrl I"));
        let _ = cx;
        // O marcador do escolhido desliza entre Conversas e Ideias (o `.marcador` do protótipo):
        // itens de 32 com 2 de vão.
        let escolhido = if no_quadro { Some(1) } else if dos_bots { Some(2) } else if conversas { Some(0) } else { None };
        v_flex()
            .relative()
            .flex_none()
            .mt(linear::ANTES_DA_SECAO)
            .gap(esp::E2)
            .mb(esp::E4)
            .child(super::movimento::marcador("marcador-da-lista", escolhido, 0., 34., 32., Cores::selecao_da_lista(), raio::controle()))
            .child(linha("lista-conversas", Lucide::MessagesSquare, tr!("Conversas"), conversas && !no_quadro).children(ponto).on_click({
                let trocar = trocar(AbaLateral::Conversas);
                let janela = ctx.janela.clone();
                move |ev: &ClickEvent, window: &mut Window, cx: &mut App| {
                    let _ = janela.update(cx, |this, cx| this.fechar_quadro(window, cx));
                    trocar(ev, window, cx);
                }
            }))
            // Sem o item "Arquivos" (dono, 27/11/2026: "tira esse Arquivos"): eles moram na direita,
            // na aba deles do painel, que continua lá.
            .child(
                linha("lista-quadro", Lucide::Lightbulb, tr!("Ideias"), no_quadro)
                    .children(atalho)
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(super::AbrirQuadroDeIdeias), cx)),
            )
            // O time (dono, 27/11/2026: "um tipo o OpenBot"), numa aba só dele: a lista passa a
            // mostrar os bots, os canais e os fluxos no lugar das conversas (dono, 30/11/2026: "os
            // bots têm que estar mais separados das conversas, por isso ter uma aba deles").
            .child(linha("lista-time", Lucide::Bot, tr!("Bots"), dos_bots && !no_quadro).children(ponto_do_time).on_click({
                let janela = ctx.janela.clone();
                move |_, window: &mut Window, cx: &mut App| {
                    let _ = janela.update(cx, |this, cx| this.abrir_aba_dos_bots(window, cx));
                }
            }))
            // O navegador embutido mora no painel da direita, como os arquivos (dono, 30/11/2026:
            // "faz o navegador ficar na parte da direita invés da esquerda"): não tem item aqui.
    }

    /// A aba dos bots: no lugar das conversas, os bots (cada um com o rosto dele ao lado), os
    /// canais e os fluxos. O bot abre a conversa com ele; o canal e o fluxo, a tela deles. O "…" da
    /// linha (e o clique direito) leva aos campos do bot, nas Configurações, e apaga. Os bots vêm
    /// primeiro, sem título: a aba já se chama Bots, e o + dela fica no alto, no lugar do da
    /// conversa nova.
    fn conteudo_dos_bots(&self, motor: &Motor, ctx: &Contexto, window: &Window, cx: &Context<Self>) -> AnyElement {
        use super::bots::Escolha;
        use super::componentes::rosto::{Olhar, rosto};
        use crate::bots::EstadoDaCorrida;
        let time = motor.time();
        let na_tela = self.escolha_no_time(cx);
        // Com as Ideias, o navegador ou um canal na frente, nenhum bot está "aberto".
        let conversa_a_vista = self.time.is_none() && self.quadro.is_none();
        let secao = |titulo: SharedString, botoes: Vec<AnyElement>| {
            h_flex()
                .flex_none()
                .h(r(30.))
                .pl(esp::E8)
                .gap(esp::E2)
                .child(div().flex_1().min_w_0().truncate().text_size(r(12.5)).text_color(Cores::tenue_da_lista()).child(titulo))
                .children(botoes)
        };
        let botao = |id: &'static str, simbolo: Lucide, dica: SharedString, acao: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let janela = ctx.janela.clone();
            super::componentes::botao_icone(id, simbolo, dica, super::componentes::TamanhoBotao::Linha, window, cx)
                .on_click(move |_, window, cx| {
                    let _ = janela.update(cx, |this, cx| acao(this, window, cx));
                })
                .into_any_element()
        };
        // Uma linha de duas alturas, no jeito de uma lista de conversas (estudo do OpenBot,
        // 30/11/2026): a marca de 32 à esquerda; em cima o nome, o papel e a hora; embaixo a
        // última fala ou o estado. Não lido: o nome em destaque e o ponto na marca.
        let minima = ctx.aperto.minima;
        let linha = |id: String, alvo: Escolha, marca: AnyElement, nome: String, papel: String, hora: String, previa: SharedString, cor_previa: Hsla, nao_lido: bool, escolhida: bool, abrir: fn(&mut Self, Escolha, &mut Window, &mut Context<Self>)| {
            let grupo = SharedString::from(format!("grupo-{id}"));
            let (janela, para_abrir) = (ctx.janela.clone(), alvo.clone());
            let (menu_janela, menu_motor, do_menu) = (ctx.janela.clone(), ctx.motor.clone(), alvo.clone());
            let (mais_janela, mais_motor) = (ctx.janela.clone(), ctx.motor.clone());
            let mais = super::componentes::botao_icone(
                SharedString::from(format!("mais-{id}")),
                Lucide::Ellipsis,
                tr!("Mais opções\nTambém no clique direito"),
                super::componentes::TamanhoBotao::Linha,
                window,
                cx,
            )
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, window, cx| super::bots::menu_da_linha(menu, mais_janela.clone(), &mais_motor, alvo.clone(), window, cx));
            // O papel só cabe ao lado de um nome curto: com os dois longos, o nome cortava.
            let cabe = !minima && nome.chars().count() + papel.chars().count() <= 17;
            let papel = (!papel.trim().is_empty() && cabe).then(|| {
                div().flex_none().px(esp::E4).rounded(raio::de(16.)).bg(Cores::hover()).text_size(r(11.)).line_height(r(16.)).text_color(Cores::tenue_da_lista()).child(papel)
            });
            h_flex()
                .id(SharedString::from(id))
                .group(grupo.clone())
                .relative()
                .flex_none()
                .h(r(52.))
                .px(esp::E8)
                .gap(esp::E8)
                .rounded(raio::controle())
                .cursor_pointer()
                .when(escolhida, |s| s.bg(Cores::selecao_da_lista()))
                .when(!escolhida, |s| s.hover(|s| s.bg(Cores::hover())))
                .child(
                    div()
                        .relative()
                        .flex_none()
                        .size(r(32.))
                        .child(marca)
                        .children(nao_lido.then(|| div().absolute().top(r(-2.)).right(r(-2.)).size(r(9.)).rounded_full().bg(Cores::destaque()).border_2().border_color(Cores::preto()))),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(
                            h_flex()
                                .gap(esp::E6)
                                .child(
                                    // Cortado a seco, sem as reticências, como o título das conversas.
                                    div()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_size(r(13.5))
                                        .line_height(r(18.))
                                        .font_weight(if nao_lido { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                                        .text_color(if nao_lido { Cores::forte() } else { Cores::texto() })
                                        .child(if nome.trim().is_empty() { tr!("Sem nome").to_string() } else { nome }),
                                )
                                .children(papel)
                                .child(div().flex_1())
                                // Na lista mínima, o nome fica com o lugar da hora, como nas conversas.
                                .when(!minima, |s| s.child(div().flex_none().group_hover(grupo.clone(), |s| s.opacity(0.)).text_size(r(11.5)).text_color(Cores::tenue_da_lista()).child(hora))),
                        )
                        .child(div().min_w_0().truncate().text_size(r(12.5)).line_height(r(17.)).text_color(cor_previa).child(previa)),
                )
                // No ponteiro, o "…" no lugar da hora, como nas conversas.
                .child(div().absolute().top(esp::E4).right(esp::E4).invisible().group_hover(grupo, |s| s.visible()).rounded(raio::de(24.)).bg(Cores::cartao_opaco()).child(mais))
                .on_click(move |_, window, cx| {
                    let _ = janela.update(cx, |this, cx| abrir(this, para_abrir.clone(), window, cx));
                })
                .context_menu(move |menu, window, cx| super::bots::menu_da_linha(menu, menu_janela.clone(), &menu_motor, do_menu.clone(), window, cx))
                .into_any_element()
        };
        let abrir_o_bot = |this: &mut Self, alvo: Escolha, window: &mut Window, cx: &mut Context<Self>| {
            if let Escolha::Bot(id) = alvo {
                this.abrir_bot(&id, window, cx);
            }
        };
        let abrir_a_tela = |this: &mut Self, alvo: Escolha, window: &mut Window, cx: &mut Context<Self>| this.abrir_no_time(Some(alvo), window, cx);
        let simbolo = |simbolo: Lucide| {
            div()
                .size(r(32.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(raio::de(32.))
                .bg(Cores::hover())
                .text_color(Cores::tenue_da_lista())
                .child(super::componentes::icone(simbolo, 16., window))
                .into_any_element()
        };
        // A última fala de um chat, numa linha.
        let ultima_fala = |chat: &crate::modelo::Chat| -> Option<String> {
            chat.itens.iter().rev().find_map(|item| match item {
                crate::modelo::Item::Assistente { texto, .. } | crate::modelo::Item::Usuario { texto, .. } if !texto.trim().is_empty() => Some(crate::bots::uma_linha(texto, 140)),
                _ => None,
            })
        };
        let bots: Vec<AnyElement> = time
            .bots
            .iter()
            .map(|b| {
                let chat = b.chat.as_deref().and_then(|c| motor.chat_gravado(c));
                let execucao = b.chat.as_deref().map(|c| motor.execucao(c));
                let nao_lido = chat.is_some_and(|c| motor.nao_lido(c));
                // O bot mexendo numa página agora: a lista diz o que ele faz nela (02/12/2026).
                let navegando = b.chat.as_deref().and_then(|c| motor.navegador_aberto().map(|n| n.estado(c))).and_then(|e| e.acao.filter(|a| a.em_curso));
                let (olhar, previa, cor): (Olhar, SharedString, Hsla) = match (execucao, navegando.as_ref()) {
                    (Some(Execucao::EsperandoVoce), _) => (Olhar::EsperandoVoce, tr!("esperando você"), Cores::espera()),
                    (_, Some(acao)) => (Olhar::Trabalhando, super::navegador::acao_curta(acao), Cores::destaque_texto()),
                    (Some(Execucao::Rodando { .. }), _) => (Olhar::Trabalhando, tr!("trabalhando…"), Cores::destaque_texto()),
                    (Some(Execucao::Erro(_)), _) => (Olhar::ComErro, tr!("com erro"), Cores::erro_da_lista()),
                    _ => {
                        // Sem conversa, o que ele faz; sem nem isso, diz que falta (a linha ficava vazia).
                        let fala = chat.and_then(ultima_fala).unwrap_or_else(|| crate::bots::uma_linha(&b.instrucoes, 140));
                        let fala = if fala.is_empty() { tr!("Sem instruções") } else { fala.into() };
                        (Olhar::Parado, fala, Cores::tenue_da_lista())
                    }
                };
                let hora = chat.filter(|c| !c.itens.is_empty()).map(|c| super::tempo_relativo_na_tela(c.atualizado_em)).unwrap_or_default();
                let aberto = conversa_a_vista && b.chat.is_some() && b.chat == self.selecionado;
                linha(format!("bot-da-lista-{}", b.id), Escolha::Bot(b.id.clone()), rosto(b, 32., olhar).into_any_element(), b.nome.clone(), b.papel.clone(), hora, previa, cor, nao_lido, aberto, abrir_o_bot)
            })
            .collect();
        let canais: Vec<AnyElement> = time
            .canais
            .iter()
            .map(|c| {
                let escolha = Escolha::Canal(c.id.clone());
                let membros: Vec<&crate::bots::Bot> = c.bots.iter().filter_map(|b| time.bot(b)).collect();
                let previa: SharedString = match c.falas.last() {
                    Some(f) if f.de.is_empty() => format!("{}: {}", tr!("Você"), crate::bots::uma_linha(&f.texto, 120)).into(),
                    Some(f) => format!("{}: {}", f.de, crate::bots::uma_linha(&f.texto, 120)).into(),
                    None => tr!("{n} bots", n = membros.len()),
                };
                let hora = c.falas.last().map(|f| super::tempo_relativo_na_tela(f.quando)).unwrap_or_default();
                let aberto = na_tela.as_ref() == Some(&escolha);
                linha(format!("canal-da-lista-{}", c.id), escolha, rostos_do_canal(&membros, window), c.nome.clone(), String::new(), hora, previa, Cores::tenue_da_lista(), false, aberto, abrir_a_tela)
            })
            .collect();
        let fluxos: Vec<AnyElement> = time
            .fluxos
            .iter()
            .map(|f| {
                let esperando = f.corrida.as_ref().is_some_and(|c| c.estado == EstadoDaCorrida::EsperandoVoce);
                let (previa, cor): (SharedString, Hsla) = match f.corrida.as_ref().map(|c| &c.estado) {
                    Some(EstadoDaCorrida::Rodando) => (tr!("rodando"), Cores::destaque_texto()),
                    Some(EstadoDaCorrida::EsperandoVoce) => (tr!("espera você"), Cores::espera()),
                    Some(EstadoDaCorrida::Falhou(_)) => (tr!("falhou"), Cores::erro_da_lista()),
                    _ if f.com_hora => (f.quando_roda().unwrap_or_default().into(), Cores::tenue_da_lista()),
                    Some(EstadoDaCorrida::Feita) => (tr!("Terminou"), Cores::tenue_da_lista()),
                    _ if f.etapas.len() == 1 => (tr!("1 etapa"), Cores::tenue_da_lista()),
                    _ => (tr!("{n} etapas", n = f.etapas.len()), Cores::tenue_da_lista()),
                };
                let hora = f.passadas.last().map(|p| super::tempo_relativo_na_tela(p.terminou_em)).unwrap_or_default();
                let escolha = Escolha::Fluxo(f.id.clone());
                let aberto = na_tela.as_ref() == Some(&escolha);
                linha(format!("fluxo-da-lista-{}", f.id), escolha, simbolo(Lucide::Workflow), f.nome.clone(), String::new(), hora, previa, cor, esperando, aberto, abrir_a_tela)
            })
            .collect();
        let sem_bots = time.bots.is_empty().then(|| div().px(esp::E8).py(esp::E4).text_size(r(12.5)).text_color(Cores::tenue_da_lista()).child(tr!("Nenhum bot ainda.")));
        v_flex()
            .id("lista-dos-bots")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap(esp::E2)
            .children(bots)
            .children(sem_bots)
            .child(secao(
                tr!("Canais"),
                vec![botao("novo-canal-na-lista", Lucide::Plus, tr!("Novo canal"), |this, window, cx| {
                    let novo = this.motor.clone().map(|m| m.update(cx, |m, cx| m.novo_canal(cx)));
                    this.abrir_no_time(novo.map(Escolha::Canal), window, cx);
                })],
            ))
            .children(canais)
            .child(secao(
                tr!("Fluxos"),
                vec![botao("novo-fluxo-na-lista", Lucide::Plus, tr!("Novo fluxo"), |this, window, cx| {
                    let novo = this.motor.clone().map(|m| m.update(cx, |m, cx| m.novo_fluxo(cx)));
                    this.abrir_no_time(novo.map(Escolha::Fluxo), window, cx);
                })],
            ))
            .children(fluxos)
            .into_any_element()
    }

    /// Abre o chat da linha. Com texto na busca da lista e o termo só numa fala, a conversa já
    /// abre nela, com o termo marcado: antes o resultado mostrava o trecho e abria no fim.
    fn abrir_resultado(&mut self, chat: String, window: &mut Window, cx: &mut Context<Self>) {
        let busca = self.busca.read(cx).value().to_lowercase();
        let destino = self.motor.as_ref().and_then(|m| m.read(cx).chat(&chat)).and_then(|c| destino_do_resultado(c, &busca));
        match destino {
            Some((item, termo)) => self.abrir_no_achado(chat, item, termo, window, cx),
            None => self.selecionar(Some(chat), window, cx),
        }
    }

    /// Busca (↓ entra na lista, Esc limpa e depois volta à caixa) e o + de nova conversa.
    fn linha_da_busca(&self, montagem: &Montagem, ctx: &Contexto, window: &Window, cx: &Context<Self>) -> Div {
        let conversas = self.aba == AbaLateral::Conversas;
        let primeiro = montagem.navegaveis.first().map(|n| (n.chat.clone(), n.indice));
        let navegaveis: Rc<Vec<(String, usize)>> = Rc::new(montagem.navegaveis.iter().map(|n| (n.chat.clone(), n.indice)).collect());
        // O marcado com a busca ativa: o realce, se está entre os resultados; senão o primeiro.
        let marcado = {
            let navegaveis = navegaveis.clone();
            move |this: &Janela| -> Option<(String, usize)> {
                this.realce_lista
                    .as_ref()
                    .and_then(|r| navegaveis.iter().find(|(c, _)| c == r).cloned())
                    .or_else(|| navegaveis.first().cloned())
            }
        };
        // As setas com texto na busca movem a marca sem tirar o cursor do campo: refinar o termo
        // continua sendo digitar (rodada de uso, item 4.1). Com o campo vazio, a ↓ leva à lista.
        let mover = {
            let navegaveis = navegaveis.clone();
            move |this: &mut Janela, tecla: &str, cx: &mut Context<Janela>| {
                let atual = this.realce_lista.as_ref().and_then(|r| navegaveis.iter().position(|(c, _)| c == r));
                if let Some(ix) = posicao_do_realce(navegaveis.len(), atual, tecla) {
                    this.realce_lista = Some(navegaveis[ix].0.clone());
                    this.rolagem_lista.scroll_to_item(navegaveis[ix].1);
                    cx.notify();
                }
            }
        };
        let mover_abaixo = mover.clone();
        let campo = div()
            .flex_1()
            .min_w_0()
            .capture_action(cx.listener({
                let primeiro = primeiro.clone();
                move |this, _: &MoveDown, window, cx| {
                    let Some((chat, indice)) = primeiro.clone().filter(|_| this.aba == AbaLateral::Conversas) else {
                        return;
                    };
                    cx.stop_propagation();
                    if !this.busca.read(cx).value().is_empty() {
                        mover_abaixo(this, "down", cx);
                        return;
                    }
                    this.realce_lista = Some(chat);
                    this.rolagem_lista.scroll_to_item(indice);
                    window.focus(&this.foco_lista, cx);
                    cx.notify();
                }
            }))
            .capture_action(cx.listener(move |this, _: &MoveUp, _, cx| {
                if this.aba == AbaLateral::Conversas && !this.busca.read(cx).value().is_empty() {
                    cx.stop_propagation();
                    mover(this, "up", cx);
                }
            }))
            // Enter abre o marcado (o primeiro, até as setas andarem; Ctrl+Enter, ao lado) e põe o
            // cursor na caixa dele: antes era preciso ↓ e Enter (teste de usabilidade, 16/11/2026).
            .capture_action(cx.listener({
                let marcado = marcado.clone();
                move |this, acao: &Enter, window, cx| {
                    let Some((chat, _)) = marcado(this).filter(|_| this.aba == AbaLateral::Conversas) else {
                        return;
                    };
                    cx.stop_propagation();
                    if acao.secondary {
                        this.abrir_ao_lado(chat, None, window, cx);
                    } else {
                        this.abrir_resultado(chat, window, cx);
                    }
                    this.focar_composer(window, cx);
                    cx.notify();
                }
            }))
            // F2 renomeia o marcado, como na lista.
            .on_key_down(cx.listener(move |this, ev: &KeyDownEvent, window, cx| {
                if ev.keystroke.key == "f2"
                    && this.aba == AbaLateral::Conversas
                    && !this.busca.read(cx).value().is_empty()
                    && let Some((chat, _)) = marcado(this)
                {
                    cx.stop_propagation();
                    this.dialogo_renomear(chat, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Escape, window, cx| this.esc_na_busca(window, cx)))
            .child(campo_da_lista(&self.busca, self.aba, ctx.aperto.estreita, window, cx));
        // O + abre um chat novo na hora, na pasta do chat aberto (como no VS Code); na aba dos bots,
        // no mesmo lugar, um bot novo.
        let nova = match self.aba {
            _ if conversas => Some(
                BotaoRedondo::new("nova-conversa", Some(Lucide::Plus.into()), tr!("Nova conversa"))
                    .dica_acao(Box::new(NovaConversa), None)
                    .variante(VarianteRedonda::Primario)
                    .diametro(30.)
                    .on_click(cx.listener(|this, _, window, cx| this.novo_chat_direto(window, cx))),
            ),
            AbaLateral::Bots => Some(
                BotaoRedondo::new("novo-bot-na-lista", Some(Lucide::Plus.into()), tr!("Novo bot"))
                    .variante(VarianteRedonda::Primario)
                    .diametro(30.)
                    .on_click(cx.listener(|this, _, window, cx| this.abrir_no_time(Some(super::bots::Escolha::NovoBot), window, cx))),
            ),
            _ => None,
        };
        h_flex().flex_none().gap(esp::E6).child(campo).children(nova)
    }

    /// Linha de escopo (36): nos Arquivos, de qual pasta (ou da cópia do chat aberto) e o ↻; nas
    /// Arquivadas, como sair.
    fn linha_escopo(
        &self,
        _motor: &Motor,
        arquivos: Option<&Arquivos>,
        ctx: &Contexto,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        if let Some(a) = arquivos {
            let pasta = a.pasta.clone()?;
            let recarregar = {
                let pasta = pasta.clone();
                botao_icone("escopo-recarregar", Lucide::RefreshCw, tr!("Recarregar a lista de arquivos"), TamanhoBotao::Linha, window, cx)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.reler_arquivos(&pasta);
                        cx.notify();
                    }))
            };
            // "Mostrar ignorados": o que o git deixa de fora (arquivo/, dados/, tarefas/) entra na
            // árvore, em tom tênue. Desligado por padrão; ligado, o olho fica aberto e em destaque.
            let ignorados = {
                let pasta = pasta.clone();
                let ligado = self.mostrar_ignorados;
                let (simbolo, dica) = if ligado {
                    (Lucide::Eye, tr!("Esconder os ignorados\nVolta a mostrar só o que o git acompanha"))
                } else {
                    (Lucide::EyeOff, tr!("Mostrar ignorados\nOs arquivos e as pastas que o git deixa de fora, como prints e exports"))
                };
                botao_icone("escopo-ignorados", simbolo, dica, TamanhoBotao::Linha, window, cx)
                    .when(ligado, |b| b.text_color(Cores::destaque_texto()))
                    .on_click(cx.listener(move |this, _, _, cx| this.alternar_ignorados(&pasta, cx)))
            };
            let caminho = div()
                .flex_1()
                .min_w_0()
                .pl(esp::E8)
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis_start()
                .metadado()
                .text_color(Cores::tenue())
                .child(com_til(&pasta));
            return Some(
                h_flex()
                    .flex_none()
                    .h(r(36.))
                    .gap(esp::E8)
                    .child(caminho)
                    .when(!ctx.aperto.estreita, |s| {
                        s.child(sem_arrastar().flex().flex_none().items_center().gap(esp::E2).child(ignorados).child(recarregar))
                    })
                    .into_any_element(),
            );
        }
        if self.filtro != Filtro::Arquivados {
            return None;
        }
        let sair = botao_icone("escopo-sair-arquivadas", Lucide::X, tr!("Voltar às conversas"), TamanhoBotao::Linha, window, cx)
            .on_click(cx.listener(|this, _, _, cx| {
                this.filtro = Filtro::Todos;
                cx.notify();
            }));
        let nome = tr!("Arquivadas");
        let simbolo = div()
            .flex_none()
            .size(r(24.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(raio::de(24.))
            .bg(Cores::recuo())
            .text_color(Cores::tenue())
            .child(icone(Lucide::Archive, 14., window));
        Some(
            h_flex()
                .flex_none()
                .h(r(36.))
                .px(esp::E8)
                .gap(esp::E8)
                .child(simbolo)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(r(14.))
                        .line_height(r(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(Cores::forte())
                        .child(nome),
                )
                .child(sem_arrastar().flex().flex_none().items_center().gap(esp::E2).child(sair))
                .into_any_element(),
        )
    }

    /// As Arquivadas na barra de baixo (Linear, 25/11/2026; antes no rodapé da lista): o ícone,
    /// com o número na dica; o clique mostra as arquivadas na lista, e de novo volta às conversas.
    /// Some sem nenhuma arquivada (a não ser vendo-as).
    pub(super) fn botao_arquivadas(&self, motor: &Motor, window: &Window, cx: &Context<Self>) -> Option<Button> {
        let n = motor.chats_da_lista().filter(|c| c.arquivado).count();
        let vendo = self.filtro == Filtro::Arquivados;
        (n > 0 || vendo).then(|| {
            Button::new("barra-arquivadas")
                .custom(variante_fantasma(cx))
                .h(r(24.))
                .flex_none()
                .px(esp::E6)
                .rounded(raio::de(24.))
                .selected(vendo)
                .child(div().flex_none().text_color(Cores::tenue()).child(icone(Lucide::Archive, 14., window)))
                .tooltip(if vendo { tr!("Voltar às conversas").to_string() } else { tr!("Arquivadas: {n}", n = milhar(n)).to_string() })
                .on_click(cx.listener(move |this, _, window, cx| {
                    if this.aba != AbaLateral::Conversas {
                        this.trocar_aba(AbaLateral::Conversas, window, cx);
                    }
                    this.filtro = if vendo { Filtro::Todos } else { Filtro::Arquivados };
                    this.rolagem_lista.set_offset(point(px(0.), px(0.)));
                    this.realce_lista = None;
                    cx.notify();
                }))
        })
    }

    fn lista_conversas(&self, motor: &Motor, ctx: &Contexto, window: &Window, cx: &Context<Self>) -> Montagem {
        let busca = ctx.busca.as_str();
        let palavras = super::acentos::palavras(busca);
        // O guardado da busca acompanha os chats que existem (o apagado não fica ocupando memória).
        if self.busca_preparada.borrow().len() > motor.chats.len() {
            let vivos: HashSet<&str> = motor.chats.iter().map(|c| c.id.as_str()).collect();
            self.busca_preparada.borrow_mut().retain(|id, _| vivos.contains(id.as_str()));
        }
        let combina = |c: &Chat| casa_com_a_busca(&self.busca_preparada, c, &palavras);
        // A que espera as frentes dela, ou a conferência da lista, também trabalha.
        let rodando = |c: &Chat| motor.execucao(&c.id).rodando() || motor.trabalha_desde(&c.id).is_some();

        let mostrar_arquivados = self.filtro == Filtro::Arquivados;
        let geral = !mostrar_arquivados;
        let (agrupar, ordem) = (motor.config.lista_agrupar, motor.config.lista_ordem);
        // Na busca, os que casam no título antes dos que casam só no texto; dentro de cada grupo,
        // na ordem escolhida (rodada de uso, item 4.3).
        let mut achados: Vec<(Casou, &Chat)> = motor
            .chats_da_lista()
            .filter(|c| c.arquivado == mostrar_arquivados)
            // O chat de um bot mora na aba dos bots, não entre as suas conversas.
            .filter(|c| c.bot.is_none())
            .filter_map(|c| Some((combina(c)?, c)))
            .collect();
        achados.sort_by_cached_key(|(onde, c)| (*onde, chave_da_ordem(ordem, c)));
        let chats: Vec<&Chat> = achados.into_iter().map(|(_, c)| c).collect();
        let linhas: Vec<DaLista> = chats
            .into_iter()
            .map(|c| (c, pendencia_visivel(motor, c, self.selecionado.as_deref())))
            .collect();
        // A resposta nova só sobe para "Esperando você" se a pessoa quer ("Respostas novas no alto");
        // sem isso ela fica no lugar dela, com o ponto azul.
        let novas_no_alto = motor.config.novas_no_alto;
        let secao_de = |(c, pendencia): &DaLista| {
            if pendencia.as_ref().is_some_and(|m| novas_no_alto || *m != Motivo::Nova) {
                Secao::EsperandoVoce
            } else if rodando(c) {
                Secao::Rodando
            } else if c.fixado {
                Secao::Fixadas
            } else {
                Secao::Conversas
            }
        };
        let da_secao = |secao: Secao| linhas.iter().filter(|f| secao_de(f) == secao).collect::<Vec<_>>();
        let mut m = Montagem::default();
        // Só na lista corrida e sem busca: é onde todos os cartões têm uma linha, da mesma altura.
        if geral && busca.is_empty() {
            let px_de = |rems: Rems| rems.to_pixels(window.rem_size()).as_f32();
            let rolado = -self.rolagem_lista.offset().y.as_f32();
            let visivel = self.rolagem_lista.bounds().size.height.as_f32();
            m.a_vista = linhas_a_vista(rolado, visivel, px_de(r(altura_da_linha_de_chat())), 0.);
        }

        // Linear (25/11/2026): cada seção com o título à vista (nome, contagem e a seta de recolher
        // à direita do nome), na ordem do protótipo: Rodando, Esperando você, Fixadas e as paradas,
        // de fábrica por data (Hoje, Esta semana, Mais antigas). Na busca, nada recolhe. Recolhida,
        // a seção ainda mostra as conversas abertas num painel (`linhas_da_secao`).
        let secao = |chave: &str, nome: String, n: usize| {
            let sec = SecaoDaLista::new(nome).chave(chave.to_string()).contagem(n);
            if !busca.is_empty() {
                return sec;
            }
            sec.recolhivel(!self.secoes_recolhidas.contains(chave), alternar_secao(ctx.janela.clone(), chave.to_string()))
        };
        let fixa = |nome: &'static str, n: usize| secao(nome, traduzir(nome).into_owned(), n);
        // Quanto cada seção está aberta neste desenho (`Contexto::aberturas`).
        let t_de = |chave: &str| ctx.aberturas.get(chave).copied().unwrap_or(1.);

        let rodando_agora = da_secao(Secao::Rodando);
        if !rodando_agora.is_empty() {
            m.secao(fixa("Rodando", rodando_agora.len()));
            self.linhas_da_secao(&mut m, motor, rodando_agora, t_de("Rodando"), ctx, window, cx);
        }

        // Pedidos, paradas e erros primeiro; as respostas novas depois (cada grupo por data).
        let mut esperando = da_secao(Secao::EsperandoVoce);
        esperando.sort_by_key(|f| f.1 == Some(Motivo::Nova));
        // Os chats parados no freio de ciclo vêm primeiro.
        let de_ciclo = if geral && busca.is_empty() { super::resumo::esperas_de_ciclo(motor) } else { Vec::new() };
        if !esperando.is_empty() || !de_ciclo.is_empty() {
            let paradas: Vec<&&DaLista> = esperando.iter().filter(|f| f.1 == Some(Motivo::Parada)).collect();
            let mut sec = fixa("Esperando você", esperando.len() + de_ciclo.len());
            if paradas.len() >= 2 {
                let retomar: Vec<String> =
                    paradas.iter().map(|f| f.0).filter(|c| motor.precisa_retomar(&c.id)).map(|c| c.id.clone()).collect();
                let botao = botao_de_secao("retomar-tudo", tr!("Retomar tudo"), Lucide::Play, ctx.aperto.apertada, window, cx);
                sec = sec.acao(botao.on_click(cx.listener(
                    move |this, _, _, cx| {
                        if let Some(entidade) = &this.motor {
                            entidade.update(cx, |motor, cx| {
                                for id in &retomar {
                                    motor.retomar(id, cx);
                                }
                            });
                        }
                    },
                )));
            }
            m.secao(sec);
            let t = t_de("Esperando você");
            if t > 0. {
                let ini = m.itens.len();
                m.itens.extend(self.linhas_de_ciclo(motor, de_ciclo, window, cx));
                m.na_altura(ini, t);
            }
            self.linhas_da_secao(&mut m, motor, esperando, t, ctx, window, cx);
        }

        let fixadas = da_secao(Secao::Fixadas);
        if !fixadas.is_empty() {
            m.secao(fixa("Fixadas", fixadas.len()));
            self.linhas_da_secao(&mut m, motor, fixadas, t_de("Fixadas"), ctx, window, cx);
        }

        // Os outros, nas seções escolhidas em "Agrupar" (também nas Arquivadas).
        let paradas = da_secao(Secao::Conversas);
        let medidas: Vec<Parada> = paradas
            .iter()
            .map(|(c, _)| Parada {
                quando: if ordem == Ordem::Criacao { c.criado_em } else { c.atualizado_em },
                pasta: (!motor.sem_pasta(c)).then_some(c.cwd.as_path()),
                agente: c.agente,
            })
            .collect();
        for grupo in agrupadas(agrupar, ordem, &medidas, meia_noite_local(agora())) {
            let membros: Vec<&DaLista> = grupo.linhas.iter().map(|i| paradas[*i]).collect();
            m.secao(secao(&grupo.chave, grupo.nome, membros.len()));
            self.linhas_da_secao(&mut m, motor, membros, t_de(&grupo.chave), ctx, window, cx);
        }

        // Na busca, as arquivadas que casam vêm no fim, tênues; fora dela, ficam em Arquivadas.
        if !mostrar_arquivados {
            let arquivadas = arquivadas_que_casam(motor.chats_da_lista(), &self.busca_preparada, &palavras);
            if !arquivadas.is_empty() {
                m.secao(SecaoDaLista::new(tr!("Arquivadas")).contagem(arquivadas.len()));
                for c in arquivadas {
                    let aberta = self.selecionado.as_deref() == Some(c.id.as_str());
                    let cartao = self.cartao_conversa(motor, c, None, ctx, window, cx);
                    let tenue = div().when(!aberta, |d| d.opacity(0.6).hover(|s| s.opacity(1.))).child(cartao);
                    m.navegavel(tenue.into_any_element(), &c.id, false);
                }
            }
        }

        if m.itens.is_empty() {
            m.itens.push(self.lista_vazia(ctx, window, cx));
        }
        m
    }

    /// O estado vazio certo para o que está sendo visto.
    fn lista_vazia(&self, ctx: &Contexto, window: &Window, cx: &Context<Self>) -> AnyElement {
        let vazio = if !ctx.busca.is_empty() {
            let digitado = self.busca.read(cx).value().trim().to_string();
            EstadoVazio::new(Lucide::Search, tr!("Nada encontrado para “{termo}”", termo = digitado))
                .texto(tr!("A busca olha títulos, mensagens e pastas, também das arquivadas."))
                .acao(self.botao_limpar_busca(window, cx))
        } else if self.filtro == Filtro::Arquivados {
            EstadoVazio::new(Lucide::Archive, tr!("Nada arquivado")).acao(
                botao_fantasma("vazio-voltar", None, tr!("Voltar às conversas"), TamanhoBotao::Controle, window, cx)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.filtro = Filtro::Todos;
                        cx.notify();
                    })),
            )
        } else {
            // Sem botão: o "+" está logo acima, e o painel ao lado já convida.
            EstadoVazio::new(Lucide::MessagesSquare, tr!("Nenhuma conversa ainda"))
        };
        div().px(esp::E8).child(vazio).into_any_element()
    }

    fn botao_limpar_busca(&self, window: &Window, cx: &Context<Self>) -> Button {
        botao_fantasma("vazio-limpar-busca", None, tr!("Limpar busca"), TamanhoBotao::Controle, window, cx)
            .on_click(cx.listener(|this, _, window, cx| this.busca.update(cx, |b, cx| b.set_value("", window, cx))))
    }

    /// As linhas de uma seção na abertura `t` (0 a 1). Recolhida, ficam só as conversas abertas num
    /// painel: a que está na sua frente não some da lista, e o clique no título faz o que promete
    /// (antes, com uma aberta, ele não fazia nada, e a seção recolhia sozinha ao fechá-la).
    #[allow(clippy::too_many_arguments)]
    fn linhas_da_secao(&self, m: &mut Montagem, motor: &Motor, membros: Vec<&DaLista>, t: f32, ctx: &Contexto, window: &Window, cx: &Context<Self>) {
        for f in membros {
            let fica = t >= 1. || self.aberta_em_painel(&f.0.id);
            if t <= 0. && !fica {
                continue;
            }
            let ini = m.itens.len();
            self.linha_da_lista(m, motor, f, ctx, window, cx);
            if !fica {
                m.na_altura(ini, t);
            }
        }
    }

    /// O cartão de uma conversa da lista, que o teclado alcança.
    fn linha_da_lista(
        &self,
        m: &mut Montagem,
        motor: &Motor,
        (chat, pendencia): &DaLista,
        ctx: &Contexto,
        window: &Window,
        cx: &Context<Self>,
    ) {
        // Longe da área à vista, só o espaço do cartão (a posição continua valendo para o teclado
        // rolar até ele; chegando perto, o cartão volta no quadro seguinte).
        // O espaço tem as medidas do cartão (`envolver` e `CartaoDeLista`), nas mesmas unidades:
        // assim o arredondamento do layout é o mesmo e a lista não pula quando o cartão volta.
        if let Some(faixa) = &m.a_vista
            && !faixa.contains(&m.itens.len())
        {
            let espaco = div().flex_none().h(r(altura_da_linha_de_chat())).into_any_element();
            m.navegavel(espaco, &chat.id, pendencia.is_some());
            return;
        }
        let cartao = self.cartao_conversa(motor, chat, *pendencia, ctx, window, cx);
        m.navegavel(cartao, &chat.id, pendencia.is_some());
    }

    /// Arrastar para um painel, clique do meio e clique direito. Todo cartão leva 2 em cima.
    /// `da_dica`: o que a linha deixou de mostrar por falta de lugar (o rascunho, a hora).
    fn envolver(&self, cartao: CartaoDeLista, chat: &Chat, da_dica: Vec<String>, ctx: &Contexto, cx: &Context<Self>) -> AnyElement {
        let arrasto = ArrastoChat { chat: chat.id.clone(), titulo: chat.titulo.clone().into(), de_painel: None };
        let id_meio = chat.id.clone();
        let (janela, entidade, id_menu) = (ctx.janela.clone(), ctx.motor.clone(), chat.id.clone());
        // A dica da linha: a pasta e o ramo do git em que ela está (lido quando a dica aparece). O
        // balão da frente, que levava a pasta na dica, saiu da linha; os botões dela têm a deles.
        // O nome inteiro do chat vem em cima (na lista ele corta; dono, 27/11/2026: "quando passa o
        // mouse em cima tem que aparecer o nome do chat também").
        let pasta_da_dica = (!ctx.motor.read(cx).sem_pasta(chat)).then(|| chat.cwd.clone());
        let titulo_da_dica = chat.titulo.clone();
        div()
            .id(SharedString::from(format!("linha-{}", chat.id)))
            // Sem vão entre as linhas, como no protótipo Linear (25/11/2026).
            .child(cartao)
            .dica_no_ponteiro(move |window, cx| {
                let mut linhas = vec![titulo_da_dica.clone()];
                linhas.extend(pasta_da_dica.as_ref().map(|pasta| super::ramo::com_ramo(&com_til(pasta), pasta)));
                linhas.extend(da_dica.iter().cloned());
                Tooltip::new(linhas.join("\n")).build(window, cx)
            })
            .on_drag(arrasto, move |a, _, _, cx| cx.new(|_| PreviaArrasto { titulo: a.titulo.clone(), simbolo: None }))
            .on_aux_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                if ev.is_middle_click() {
                    this.abrir_ao_lado(id_meio.clone(), None, window, cx);
                }
            }))
            .context_menu(move |menu, window, cx| menus::menu_conversa(menu.min_w(tam(window, 200.)), janela.clone(), &entidade, &id_menu, true, window, cx))
            .into_any_element()
    }

    /// A conversa escolhida, enquanto é ela que está na tela: com as Ideias ou os Bots na frente, o
    /// escolhido é o item deles, e dois acesos na mesma lista não diziam onde se está.
    fn selecionada_a_vista(&self) -> Option<&str> {
        self.selecionado.as_deref().filter(|_| !self.tela_na_frente())
    }

    fn botao_ao_lado(&self, chat: &str, window: &Window, cx: &Context<Self>) -> AnyElement {
        let id = chat.to_string();
        botao_icone(
            SharedString::from(format!("ao-lado-{chat}")),
            Lucide::Columns2,
            tr!("Abrir ao lado\nOu Ctrl+clique, ou arraste para um painel"),
            TamanhoBotao::Linha,
            window,
            cx,
        )
        .on_click(cx.listener(move |this, _, window, cx| this.abrir_ao_lado(id.clone(), None, window, cx)))
        .into_any_element()
    }

    fn botao_menu(&self, chat: &str, ctx: &Contexto, window: &Window, cx: &Context<Self>) -> AnyElement {
        let (janela, entidade, id) = (ctx.janela.clone(), ctx.motor.clone(), chat.to_string());
        botao_icone(
            SharedString::from(format!("mais-{chat}")),
            Lucide::Ellipsis,
            tr!("Mais opções da conversa\nTambém no clique direito"),
            TamanhoBotao::Linha,
            window,
            cx,
        )
        .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, window, cx| {
            menus::menu_conversa(menu.min_w(tam(window, 200.)), janela.clone(), &entidade, &id, true, window, cx)
        })
        .into_any_element()
    }

    /// A ação 1 do hover: Retomar a parada, ou abrir ao lado.
    fn acao_do_cartao(&self, chat: &Chat, pendencia: Option<Motivo>, window: &Window, cx: &Context<Self>) -> AnyElement {
        if pendencia != Some(Motivo::Parada) {
            return self.botao_ao_lado(&chat.id, window, cx);
        }
        let id = chat.id.clone();
        botao_icone(SharedString::from(format!("acao-{}", chat.id)), Lucide::Play, tr!("Retomar o que parou no meio"), TamanhoBotao::Linha, window, cx)
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(entidade) = &this.motor {
                    entidade.update(cx, |motor, cx| motor.retomar(&id, cx));
                }
            }))
            .into_any_element()
    }

    /// Cartão de conversa: uma linha (o balão com o sinal da conversa, o título e a meta: número do
    /// painel, não lido e horário). Na busca que achou no texto, a segunda linha mostra onde.
    fn cartao_conversa(
        &self,
        motor: &Motor,
        chat: &Chat,
        pendencia: Option<Motivo>,
        ctx: &Contexto,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let selecionado = self.selecionada_a_vista() == Some(chat.id.as_str());
        let em_painel = self.painel_da_conversa(&chat.id);
        let nao_lido = !selecionado && motor.nao_lido(chat);
        let realce = ctx.teclado && self.realce_lista.as_deref() == Some(chat.id.as_str());
        // Na busca, quando o termo não está no título, a prévia mostra onde ele casou.
        let achado = if !ctx.busca.is_empty() && trecho(&chat.titulo, &ctx.busca).is_none() {
            achado_na_conversa(chat, &ctx.busca)
        } else {
            None
        };
        // O rascunho de um chat fora de vista: o lápis pequeno na ponta da linha, como na aba, com o
        // começo do texto na dica. Era uma segunda linha ("Rascunho: dei…"), que quebrava o passo da
        // lista por seis letras do texto.
        let rascunho = self.rascunho_fora_de_vista(&chat.id);
        // O chat trabalhando numa página do navegador: a linha de baixo diz o que ele faz nela
        // (02/12/2026, "é pra funcionar com os chats normais também", como na lista dos bots). Vale
        // enquanto ele roda e mexeu na página há menos de 30 s, para a linha não piscar entre
        // uma ação e outra.
        let navegando = (achado.is_none() && matches!(motor.execucao(&chat.id), Execucao::Rodando { .. }))
            .then(|| motor.navegador_aberto().map(|n| n.estado(&chat.id)))
            .flatten()
            .and_then(|e| e.acao)
            .filter(|a| a.em_curso || crate::modelo::agora().saturating_sub(a.quando) < 30)
            .map(|mut a| {
                // Na linha estreita, o site no lugar do endereço inteiro ("Abriu loja.com").
                if a.tipo == crate::navegador::TipoDeAcao::Abrir {
                    a.alvo = crate::navegador::site_do_endereco(&a.alvo).unwrap_or(a.alvo);
                }
                h_flex()
                    .gap(esp::E4)
                    .min_w_0()
                    .text_color(Cores::destaque_texto())
                    .child(div().flex_none().child(icone(Lucide::Compass, 11., window)))
                    .child(div().flex_1().min_w_0().truncate().child(super::navegador::texto_do_passo(&a)))
            });
        // O cartão é uma linha só (o título e a hora); a de baixo volta na busca que achou no texto,
        // para mostrar onde, e com o chat numa página. A pasta vem antes do trecho achado
        // ("loja · …", "Sem pasta · …").
        let subtitulo = achado.map(|(achado, faixa)| {
            let pasta = if motor.sem_pasta(chat) { tr!("Sem pasta").to_string() } else { nome_da_pasta(&chat.cwd) };
            let onde = div().min_w_0().truncate().child(StyledText::new(achado).with_highlights([(faixa, realce_da_busca())]));
            h_flex()
                .gap(esp::E4)
                .min_w_0()
                .child(div().flex_none().max_w(r(96.)).truncate().font_weight(FontWeight::MEDIUM).child(pasta))
                .child(div().flex_none().child("·"))
                .child(div().flex_1().min_w_0().child(onde))
        });
        // Rodando, o tempo de agora aparece sempre; parada, é o que se escolheu ("Tempo").
        let tempo = na_tela().tempo_na_lista;
        let trabalha_desde = motor.trabalha_desde(&chat.id);
        let com_hora = tempo != TempoNaLista::Nada || trabalha_desde.is_some() || motor.execucao(&chat.id).rodando();
        let (hora, dica_da_hora) = match trabalha_desde {
            Some(desde) => (
                hora_do_cartao()
                    .text_color(if selecionado { Cores::texto() } else { Cores::destaque_texto() })
                    .child(duracao(desde)),
                tr!("Rodando há {tempo}", tempo = duracao(desde)).to_string(),
            ),
            None => {
                let quando = tempo_relativo(chat.atualizado_em);
                let dica = if quando == "agora" { tr!("Atualizado agora").to_string() } else { tr!("Atualizado há {quando}", quando = quando).to_string() };
                // Tênue em repouso e texto na selecionada: o apagado ficava abaixo de 3:1
                // (relatório de design, 16/11/2026). Com a janela transparente, o tênue sobre o
                // papel de parede ficava entre 3,1 e 3,8:1; vai o texto a 70% (revisão de design,
                // 23/11/2026).
                let repouso = if crate::tema::transparencia() > 0 { Cores::texto().opacity(0.7) } else { Cores::tenue_da_lista() };
                let texto = match tempo {
                    TempoNaLista::Hora => hora_ou_data(chat.atualizado_em, agora()),
                    _ if quando == "agora" => tr!("agora").to_string(),
                    _ => quando,
                };
                (hora_do_cartao().text_color(repouso).child(texto), dica)
            }
        };
        // Chat aberto num painel: só o número, e a hora vai para a dica. Com 3 painéis a lista fica
        // no mínimo, e número mais hora comiam uns 80 px do título ("Nova co…") (relatório de
        // design, 16/11/2026). Na lista mínima, a hora de todas vai para a dica.
        let quando = (em_painel.is_none() && !ctx.aperto.minima && com_hora).then_some(hora);
        let mut da_dica = rascunho.clone().into_iter().collect::<Vec<_>>();
        if quando.is_none() {
            da_dica.push(dica_da_hora);
        }
        let subtitulo = subtitulo.or(navegando);
        let sinal = sinal_do_chat(motor, chat);
        // A resposta nova já está no ponto do avatar: aqui o azul só entra quando lá vale outro.
        // O número do painel vem por último, para ficar sempre na mesma coluna, encostado na borda.
        // O estado do chat mora aqui, na ponta da linha: o balão da frente saiu para o título ter
        // mais lugar (dono, 17/11/2026: "tira esse logo, só faz dar pra ler menos os títulos"). O
        // anel gira com ele rodando; os outros estados são o ponto da cor deles.
        let estado = sinal.map(|s| match s {
            Sinal::Rodando => super::componentes::icone_de_estado(Some(s), 14.).vivo(format!("lista-{}", chat.id)).into_any_element(),
            _ => s.ponto(8.).into_any_element(),
        });
        let indicadores = linha_meta(16.)
            .gap(linear::CHAT_VAO)
            .children(estado)
            .when(nao_lido && sinal != Some(Sinal::Nova), |d| d.child(Sinal::Nova.ponto(8.)))
            // Sem o alfinete na fixada: a seção "Fixadas" já diz, e ele tirava duas letras do título.
            .when(rascunho.is_some(), |d| d.child(div().text_color(Cores::tenue_da_lista()).child(icone(Lucide::Pencil, 11., window))))
            .children(em_painel.map(|(n, ativo)| {
                // "Só segurando Ctrl": o número guarda o lugar, invisível.
                div().when(!self.numeros_a_vista(cx), |d| d.opacity(0.)).child(numero_painel(n, ativo))
            }));
        // O balão é sempre o pequeno, também no resultado da busca (que tem duas linhas): com uns de
        // 18 e outros de 30 a coluna dos ícones ficava torta. A pasta vai na dica, e a hora junto
        // quando ela saiu da linha.
        let id = chat.id.clone();
        let tem_pendencia = pendencia.is_some();
        let titulo_do_cartao: SharedString = chat.titulo.clone().into();
        let mut cartao = CartaoDeLista::new(SharedString::from(format!("cartao-{}", chat.id)), titulo_do_cartao)
            .fundo_por_fora(selecionado && ctx.marcador.is_some())
            .map(|c| match subtitulo {
                None => c.uma_linha().meta(h_flex().gap(linear::CHAT_VAO).child(indicadores).children(quando)),
                Some(subtitulo) => match quando {
                    Some(quando) => c.subtitulo(subtitulo).meta(quando).meta_inferior(indicadores),
                    None => c.subtitulo(subtitulo).meta_inferior(indicadores),
                },
            })
            .acao(self.acao_do_cartao(chat, pendencia, window, cx))
            .acao(self.botao_menu(&chat.id, ctx, window, cx))
            .selecionado(selecionado)
            .nao_lido(nao_lido)
            .realce(realce)
            .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                if ev.click_count() >= 2 {
                    this.dialogo_renomear(id.clone(), window, cx);
                } else if ev.modifiers().control {
                    this.abrir_ao_lado(id.clone(), None, window, cx);
                } else {
                    this.abrir_resultado(id.clone(), window, cx);
                    if tem_pendencia {
                        this.focar_composer(window, cx);
                    }
                }
            }));
        if let Some(titulo) = titulo_rico(&chat.titulo, &ctx.busca, nao_lido) {
            cartao = cartao.titulo_rico(titulo);
        }
        let linha = self.envolver(cartao, chat, da_dica, ctx, cx);
        if !selecionado {
            return linha;
        }
        // A linha escolhida diz onde está, para o marcador do próximo desenho. Se ela mudou de lugar
        // neste (um chat novo entrou por cima, uma seção abriu), pede esse desenho: sem ele, o
        // marcador ficava parado atrás de outra linha até algo mais mexer na janela.
        let (marcador, topo, usado, janela) = (self.marcador_da_lista.clone(), self.topo_da_lista.clone(), ctx.marcador, ctx.janela.clone());
        let este = chat.id.clone();
        div()
            .on_prepaint(move |limites, window, _| {
                let agora = (f32::from(limites.origin.y) - topo.get(), f32::from(limites.size.height));
                marcador.set(Some((este.clone(), agora.0, agora.1)));
                if marcador_saiu_do_lugar(usado, agora) {
                    window.on_next_frame(move |_, cx| {
                        let _ = janela.update(cx, |_, cx| cx.notify());
                    });
                }
            })
            .child(linha)
            .into_any_element()
    }

    /// Põe o cursor na caixa de mensagem do painel ativo.
    pub(super) fn focar_composer(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(composer) = self.composer_ativo() {
            let foco = composer.read(cx).focus_handle(cx);
            window.focus(&foco, cx);
        }
    }

    /// A busca das conversas, com a lista à vista (em gaveta, se não couber ao lado). Também é
    /// o Esc da lista. Com a lista recolhida (Ctrl+B), ela abre como gaveta por cima dos painéis
    /// e recolhe sozinha ao abrir um chat: o Ctrl+K não a fixa de volta nem espreme os painéis
    /// (rodada de uso, item 4.1).
    pub(super) fn focar_busca(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.lista && self.gaveta != Some(Gaveta::Lista) {
            self.abrir_gaveta(Gaveta::Lista, window, cx);
        } else if !self.orcamento.lista && self.gaveta != Some(Gaveta::Lista) {
            self.mostrar_lista(window, cx);
        }
        if self.aba != AbaLateral::Conversas {
            self.trocar_aba(AbaLateral::Conversas, window, cx);
        }
        let foco = self.busca.read(cx).focus_handle(cx);
        window.focus(&foco, cx);
    }

    /// Esc na busca: na gaveta do Ctrl+K, fecha (o termo fica, para o próximo Ctrl+K o achar
    /// selecionado); fora dela, limpa e, vazia, volta à caixa do painel ativo.
    fn esc_na_busca(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.gaveta == Some(Gaveta::Lista) && !self.lista {
            self.fechar_gaveta(window, cx);
        } else if !self.busca.read(cx).value().is_empty() {
            self.busca.update(cx, |b, cx| b.set_value("", window, cx));
        } else if self.gaveta == Some(Gaveta::Lista) {
            self.fechar_gaveta(window, cx);
        } else {
            self.focar_composer(window, cx);
        }
        cx.notify();
    }

    /// Teclado da lista: ↑/↓, Home/End movem o realce; Enter abre, Ctrl+Enter abre ao lado, F2
    /// renomeia e Esc volta à busca.
    fn tecla_na_lista(&mut self, nav: &[Navegavel], ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let tecla = ev.keystroke.key.as_str();
        if tecla == "escape" {
            cx.stop_propagation();
            self.focar_busca(window, cx);
            return;
        }
        // Uma letra digitada com a lista em foco (depois de clicar num chat) vai para a caixa do
        // painel ativo, que passa a ter o cursor: antes ela se perdia (teste de usabilidade,
        // 16/11/2026). As setas, o Enter e o F2 continuam da lista. A regra é a mesma da conversa
        // (`atalhos::tecla_para_a_caixa`).
        if self.tecla_para_a_caixa(ev, window, cx) {
            return;
        }
        let atual = self.realce_lista.as_ref().and_then(|id| nav.iter().position(|n| n.chat == *id));
        if let Some(ix) = posicao_do_realce(nav.len(), atual, tecla) {
            self.realce_lista = Some(nav[ix].chat.clone());
            self.rolagem_lista.scroll_to_item(nav[ix].indice);
            cx.stop_propagation();
            cx.notify();
            return;
        }
        let Some(n) = atual.map(|ix| &nav[ix]) else {
            return;
        };
        match tecla {
            // O painel novo pode empurrar a lista para fora: o foco vai para a caixa dele, senão o
            // teclado ficava sem dono até um clique (teste de usabilidade, 16/11/2026).
            "enter" if ev.keystroke.modifiers.control => {
                self.abrir_ao_lado(n.chat.clone(), None, window, cx);
                self.focar_composer(window, cx);
            }
            "enter" => {
                self.selecionar(Some(n.chat.clone()), window, cx);
                if n.pendencia {
                    self.focar_composer(window, cx);
                }
            }
            "f2" => self.dialogo_renomear(n.chat.clone(), window, cx),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn abrir_arquivo(&mut self, pasta: PathBuf, caminho: String, window: &mut Window, cx: &mut Context<Self>) {
        // Outro arquivo: o de agora guarda o estado na aba dele, e o novo ganha a sua.
        if self.arquivo_aberto.as_ref().is_none_or(|(p, c)| *p != pasta || *c != caminho) {
            self.guardar_aba_de_arquivo();
        }
        self.aba_para_o_arquivo(&pasta, &caminho);
        // O editor é do arquivo que estava aberto: grava o que falta e sai.
        self.largar_editor(window, cx);
        // A marca de linha é do link que a pediu: outro arquivo (ou o mesmo, pela árvore) abre sem ela.
        if self.arquivo_linha.get().is_none() {
            self.arquivo_marcada.set(None);
        }
        // A edição é do clique na trilha que a pediu (`abrir_edicao`): abrir de outro jeito mostra o
        // arquivo como está. A escolha de linhas não passa de uma abertura para a outra.
        self.arquivo_edicao = self.edicao_pedida.take();
        self.edicao_fora = None;
        self.dobras_abertas.borrow_mut().clear();
        self.selecao_no_codigo = None;
        self.esquecer_vista();
        self.lugar_no_turno.set(None);
        self.edicao_atual = 0;
        self.edicao_rolar.set(self.arquivo_edicao.is_some());
        self.arquivo_selecao = None;
        self.arquivo_ancora = None;
        // A busca é do arquivo em que foi aberta: outro arquivo abre sem ela (e o markdown, renderizado).
        if self.arquivo_aberto.as_ref().is_some_and(|(p, c)| *p != pasta || *c != caminho) {
            self.busca_arquivo.aberta = false;
            // Outro arquivo abre na prévia.
            self.arquivo_fonte = false;
        }
        self.arquivo_aberto = Some((pasta, caminho));
        self.aba_direita = super::abas_direita::AbaDireita::Arquivo(0);
        self.mostrar_direita(window, cx);
    }

    /// A pasta da aba Arquivos (a do chat aberto), os arquivos dela e a árvore, ou os que casam com
    /// a busca.
    fn preparar_arquivos(
        &mut self,
        pasta: Option<PathBuf>,
        busca: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Arquivos {
        let rolagem = window
            .use_keyed_state("rolagem-dos-arquivos", cx, |_, _| UniformListScrollHandle::new())
            .read(cx)
            .clone();
        let pasta = pasta.filter(|p| p.is_dir());
        let lista = match &pasta {
            Some(p) => self.arquivos_da_pasta(p, cx),
            None => Rc::new(Vec::new()),
        };
        // Com o "Mostrar ignorados", a árvore e a busca levam também o que o git ignora (as
        // pastas ignoradas entram com a barra no fim e só são lidas por dentro quando abertas).
        let (ignorados, da_arvore) = match pasta.as_deref().and_then(|p| self.ignorados_da_pasta(p)) {
            Some((ignorados, juntos)) => (Some(ignorados), juntos),
            None => (None, lista.clone()),
        };
        let termos: Vec<&str> = busca.split_whitespace().collect();
        let achados = (!termos.is_empty()).then(|| {
            let mut achados: Vec<String> = da_arvore
                .iter()
                .filter(|a| {
                    let baixo = a.to_lowercase();
                    !a.ends_with('/') && termos.iter().all(|t| baixo.contains(t))
                })
                .cloned()
                .collect();
            achados.sort_by_key(|a| a.len());
            Rc::new(achados)
        });
        let arvore = match (&pasta, &achados) {
            (Some(p), None) if !da_arvore.is_empty() => Some(self.arvore(p, &da_arvore, ignorados.as_deref(), window, cx)),
            _ => None,
        };
        Arquivos { pasta, lista, ignorados, achados, arvore, rolagem }
    }

    /// A árvore da pasta, refeita quando a lista de arquivos é relida (as pastas abertas ficam).
    fn arvore(
        &mut self,
        pasta: &Path,
        lista: &Rc<Vec<String>>,
        ignorados: Option<&super::seletor_arquivos::Ignorados>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TreeState> {
        let chave = pasta.display().to_string();
        let fonte = window.use_keyed_state(
            SharedString::from(format!("fonte-da-arvore-{chave}")),
            cx,
            |_, _| None::<Rc<Vec<String>>>,
        );
        let em_dia = fonte.read(cx).as_ref().is_some_and(|f| Rc::ptr_eq(f, lista));
        if em_dia && let Some(arvore) = self.arvores.get(&chave) {
            return arvore.clone();
        }
        let abertas = self.arvores.get(&chave).map(|a| pastas_abertas(a.read(cx))).unwrap_or_default();
        let aberto = self.arquivo_aberto.as_ref().filter(|(p, _)| p == pasta).map(|(_, c)| c.clone());
        let mut nos = montar_arvore(lista);
        if let Some(ignorados) = ignorados {
            avisos_das_pastas_vazias(&mut nos, &ignorados.carregadas);
        }
        let itens = itens_da_arvore(nos, &abertas, aberto.as_deref());
        let arvore = match self.arvores.get(&chave) {
            Some(a) => {
                a.update(cx, |a, cx| a.set_items(itens, cx));
                a.clone()
            }
            None => {
                let a = cx.new(|cx| TreeState::new(cx).items(itens));
                // Abrir uma pasta ignorada pede a leitura do que há dentro dela.
                let da_arvore = pasta.to_path_buf();
                self._assinaturas.push(cx.subscribe(&a, move |this, _, evento: &TreeEvent, cx| {
                    if let TreeEvent::Expanded(id) = evento {
                        this.pasta_aberta_na_arvore(&da_arvore, id, cx);
                    }
                }));
                self.arvores.insert(chave, a.clone());
                a
            }
        };
        fonte.update(cx, |f, _| *f = Some(lista.clone()));
        arvore
    }

    /// Aba Arquivos: a árvore da pasta escolhida ou os resultados da busca.
    fn conteudo_arquivos(
        &self,
        a: &Arquivos,
        ctx: &Contexto,
        busca: &Entity<InputState>,
        marcas: Option<Rc<super::git_da_pasta::MarcasDoGit>>,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let Some(pasta) = a.pasta.clone() else {
            let texto = if self.selecionado.is_some() {
                tr!("A pasta desta conversa não está mais no disco.")
            } else {
                tr!("Abra uma conversa para ver os arquivos da pasta dela.")
            };
            let vazio = EstadoVazio::new(Lucide::FolderX, tr!("Sem pasta")).texto(texto);
            return div().flex_1().px(esp::E8).child(vazio).into_any_element();
        };
        // A primeira leitura agora é em segundo plano (rodada de uso, item 1.2).
        if a.lista.is_empty() && self.lendo_arquivos(&pasta) {
            let vazio = EstadoVazio::new(Lucide::FolderOpen, tr!("Lendo a pasta…")).texto(pasta.display().to_string());
            return div().flex_1().px(esp::E8).child(vazio).into_any_element();
        }
        if a.lista.is_empty() {
            let destino = pasta.clone();
            let abrir = botao_fantasma(
                "vazio-abrir-pasta",
                Some(Lucide::ExternalLink.into()),
                tr!("Abrir a pasta"),
                TamanhoBotao::Controle,
                window,
                cx,
            )
            .on_click(move |_, _, cx| crate::sistema::abrir_pasta(&destino, cx));
            let vazio = EstadoVazio::new(Lucide::FolderOpen, tr!("Nenhum arquivo nesta pasta"))
                .texto(pasta.display().to_string())
                .acao(abrir);
            return div().flex_1().px(esp::E8).child(vazio).into_any_element();
        }
        let aberto = self.arquivo_aberto.clone().filter(|(p, _)| *p == pasta).map(|(_, c)| c);
        if let Some(achados) = &a.achados {
            if achados.is_empty() {
                let digitado = busca.read(cx).value().trim().to_string();
                let campo = busca.clone();
                let limpar = botao_fantasma("vazio-limpar-busca", None, tr!("Limpar busca"), TamanhoBotao::Controle, window, cx)
                    .on_click(move |_, window, cx| campo.update(cx, |b, cx| b.set_value("", window, cx)));
                let vazio = EstadoVazio::new(Lucide::Search, tr!("Nenhum arquivo com “{termo}”", termo = digitado)).acao(limpar);
                return div().flex_1().px(esp::E8).child(vazio).into_any_element();
            }
            let termo = ctx.busca.split_whitespace().next().unwrap_or_default().to_string();
            let (achados, janela) = (achados.clone(), ctx.janela.clone());
            let n = achados.len();
            let lista = uniform_list("arquivos-achados", n, move |faixa, window, cx| {
                faixa
                    .map(|ix| linha_achada(ix, &achados[ix], &termo, &pasta, aberto.as_deref(), &janela, window, cx))
                    .collect::<Vec<_>>()
            })
            .track_scroll(&a.rolagem)
            .size_full();
            return v_flex()
                .flex_1()
                .min_h_0()
                .child(CabecalhoDeSecao::new(contagem(n, &tr!("arquivo"), &tr!("arquivos"))).primeira(true))
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .mr(r(-8.))
                        .pr(esp::PECA)
                        .child(lista)
                        .child(barra_de_rolagem("barra-achados", &a.rolagem)),
                )
                .into_any_element();
        }
        let Some(arvore) = &a.arvore else {
            return div().flex_1().into_any_element();
        };
        let (janela, janela_menu) = (ctx.janela.clone(), ctx.janela.clone());
        let pasta_menu = pasta.clone();
        let ignorados = a.ignorados.clone();
        let arvore = tree(arvore, move |ix, entrada, _, window, cx| {
            linha_da_arvore(ix, entrada, &pasta, aberto.as_deref(), ignorados.as_deref(), marcas.as_deref(), &janela, window, cx)
        })
        .context_menu(move |_, entrada, menu, _, _| {
            // A linha que só avisa ("Lendo…") não tem o que fazer.
            if entrada.item().id.ends_with(MARCA_DE_AVISO) {
                return menu;
            }
            menu_do_arquivo(menu, janela_menu.clone(), pasta_menu.clone(), entrada.item().id.to_string(), entrada.is_folder())
        });
        div().flex_1().min_h_0().pb(esp::E8).child(arvore).into_any_element()
    }
}

impl Janela {
    /// Abre a aba Arquivos da direita com o cursor na busca (o item Arquivos da lista).
    pub(super) fn abrir_aba_arquivos(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.aba_direita = super::abas_direita::AbaDireita::Arquivos;
        self.mostrar_direita(window, cx);
        let foco = self.busca_arquivos.read(cx).focus_handle(cx);
        window.focus(&foco, cx);
        cx.notify();
    }

    /// A aba Arquivos da direita (protótipo Linear, 25/11/2026): a busca de 28, a pasta de
    /// trabalho (ou, sem ela, a do chat aberto) e a árvore, com as marcas do git do chat.
    pub(super) fn painel_de_arquivos(&mut self, motor_entidade: &Entity<Motor>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (raiz, pasta_do_chat) = {
            let motor = motor_entidade.read(cx);
            let do_chat = self.selecionado.as_ref().and_then(|id| motor.chat(id)).map(|c| c.cwd.clone()).filter(|p| p.is_dir());
            let raiz = motor.config.pasta_de_trabalho.clone().filter(|p| p.is_dir()).or_else(|| do_chat.clone());
            (raiz, do_chat)
        };
        let termo = self.busca_arquivos.read(cx).value().to_lowercase();
        let marcas = match (&raiz, &pasta_do_chat) {
            (Some(raiz), Some(chat)) => self.marcas_do_git(raiz, chat, cx),
            _ => None,
        };
        let arquivos = self.preparar_arquivos(raiz.clone(), &termo, window, cx);
        let ctx = Contexto {
            busca: termo,
            aperto: Aperto::de(self.direita_largura * 15.),
            teclado: false,
            motor: motor_entidade.clone(),
            janela: cx.entity().downgrade(),
            aberturas: HashMap::new(),
            marcador: None,
        };
        let busca_e = self.busca_arquivos.clone();
        let conteudo = self.conteudo_arquivos(&arquivos, &ctx, &busca_e, marcas, window, cx);
        let cabecalho = self.barra_de_abas(motor_entidade.read(cx), super::abas_direita::AbaDireita::Arquivos, false, "arrastar-arquivos", window, cx);
        // A busca a 2 da coluna das linhas, com 4 em cima e 6 embaixo.
        let busca = div()
            .flex_none()
            .mx(esp::E2)
            .mt(esp::E4)
            .mb(esp::E6)
            .on_action(cx.listener(|this, _: &Escape, window, cx| {
                if this.busca_arquivos.read(cx).value().is_empty() {
                    this.focar_composer(window, cx);
                } else {
                    this.busca_arquivos.update(cx, |b, cx| b.set_value("", window, cx));
                }
            }))
            .child(campo_de_busca_pequeno("busca-arquivos-direita", &busca_e, window, cx));
        // A pasta de cima, em mono; no hover, o mostrar ignorados e o recarregar.
        let topo = raiz.as_ref().map(|raiz| {
            let (r_ign, r_rec) = (raiz.clone(), raiz.clone());
            let ligado = self.mostrar_ignorados;
            let (simbolo, dica) = if ligado {
                (Lucide::Eye, tr!("Esconder os ignorados"))
            } else {
                (Lucide::EyeOff, tr!("Mostrar ignorados\nO que o git deixa de fora, como prints e exports"))
            };
            h_flex()
                .id("raiz-dos-arquivos")
                .group("raiz-dos-arquivos")
                .flex_none()
                .h(r(19.))
                .px(esp::E8)
                .gap(esp::E4)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis_start()
                        .font_family(crate::tema::FONTE_MONO)
                        .text_size(r(11.5))
                        .text_color(Cores::tenue())
                        .child(com_til(raiz)),
                )
                .child(
                    sem_arrastar()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(esp::E2)
                        .when(!ligado, |s| s.invisible().group_hover("raiz-dos-arquivos", |s| s.visible()))
                        .child(
                            botao_icone("arquivos-ignorados", simbolo, dica, TamanhoBotao::Linha, window, cx)
                                .size(r(18.))
                                .when(ligado, |b| b.text_color(Cores::destaque_texto()))
                                .on_click(cx.listener(move |this, _, _, cx| this.alternar_ignorados(&r_ign, cx))),
                        )
                        .child(
                            botao_icone("arquivos-recarregar", Lucide::RefreshCw, tr!("Recarregar a lista de arquivos"), TamanhoBotao::Linha, window, cx)
                                .size(r(18.))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.reler_arquivos(&r_rec);
                                    cx.notify();
                                })),
                        ),
                )
        });
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .when(self.gaveta == Some(super::Gaveta::Direita), |s| s.rounded(crate::tema::raio_da_peca()))
            .when(self.gaveta != Some(super::Gaveta::Direita), |s| s.bg(Cores::cartao()).rounded_r(crate::tema::raio_da_peca()))
            .when_some(crate::tema::bordas_finas().filter(|_| self.gaveta != Some(super::Gaveta::Direita)), |s, anel| s.shadow(vec![anel]))
            .overflow_hidden()
            .child(cabecalho)
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .px(esp::E6)
                    .child(busca)
                    .children(topo)
                    .child(div().flex_1().min_h_0().flex().flex_col().child(conteudo)),
            )
            .when(self.gaveta != Some(super::Gaveta::Direita), |s| s.aresta_encostada(crate::tema::Esquerda::Emendada))
            .on_prepaint(self.medir_direita(cx))
            .into_any_element()
    }
}

/// O que o aviso de "arquivada" ainda pode desfazer, para o Ctrl+Z (fora de campo de texto)
/// fazer o mesmo que o botão Desfazer enquanto o aviso estiver na tela. Um aviso novo troca o
/// anterior; o fechamento de um aviso velho não leva o novo junto (a senha é de cada aviso).
#[derive(Default)]
pub(super) struct ArquivadasPendentes {
    proxima: u64,
    atual: Option<(u64, Vec<String>)>,
}

impl gpui_kit::Global for ArquivadasPendentes {}

/// A marca do aviso de "arquivada" (um aviso novo troca o anterior; o Ctrl+Z o tira da tela).
pub(super) struct AvisoDeArquivada;

impl ArquivadasPendentes {
    /// Guarda as `ids` do aviso que acabou de subir e devolve a senha dele.
    pub(super) fn guardar(&mut self, ids: Vec<String>) -> u64 {
        self.proxima += 1;
        self.atual = Some((self.proxima, ids));
        self.proxima
    }

    /// O aviso `senha` saiu da tela (Desfazer, × ou troca): se ainda é o atual, não há mais o que
    /// desfazer.
    pub(super) fn fechar(&mut self, senha: u64) {
        if self.atual.as_ref().is_some_and(|(s, _)| *s == senha) {
            self.atual = None;
        }
    }

    /// O Ctrl+Z: as conversas do aviso que continuam arquivadas (a que você já desarquivou fica
    /// como está). Só vale uma vez.
    pub(super) fn tomar(&mut self, ainda_arquivada: impl Fn(&str) -> bool) -> Vec<String> {
        let Some((_, ids)) = self.atual.take() else { return Vec::new() };
        ids.into_iter().filter(|id| ainda_arquivada(id)).collect()
    }
}

/// O aviso de quem acabou de arquivar, com Desfazer: devolve as `ids` que ainda estão
/// arquivadas (a que você já desarquivou fica como está). O Ctrl+Z desfaz o mesmo enquanto o aviso
/// estiver na tela (`desfazer_arquivar`, da Janela).
pub(super) fn avisar_arquivadas(motor: Entity<Motor>, ids: Vec<String>, texto: String, window: &mut Window, cx: &mut App) {
    let senha = cx.default_global::<ArquivadasPendentes>().guardar(ids.clone());
    let nota = aviso_com_acao(Tom::Info, texto, "Desfazer", move |_, cx| {
        cx.default_global::<ArquivadasPendentes>().fechar(senha);
        motor.update(cx, |m, cx| {
            let voltar: Vec<String> = ids.iter().filter(|id| m.chat(id).is_some_and(|c| c.arquivado)).cloned().collect();
            for id in &voltar {
                m.alternar_arquivado(id, cx);
            }
        })
    })
    .id::<AvisoDeArquivada>()
    .on_close(move |_, cx| cx.default_global::<ArquivadasPendentes>().fechar(senha));
    window.push_notification(nota, cx);
}

#[cfg(test)]
mod testes {
    use std::path::Path;

    use super::{
        Agrupar, Aperto, Causa, Faixa, Motivo, MotivoDaPrevia, No, Ordem, Parada, PendenciaDoMotor, achado_na_conversa, agrupadas,
        arquivadas_que_casam, chave_da_ordem, destino_do_resultado, hora_ou_data, meia_noite_local, milhar, montar_arvore,
        motivo, partes_da_previa, posicao_do_realce, texto_agentes, trecho,
    };
    use crate::modelo::{Agente, Chat, Execucao, Item};

    fn conversa(id: &str, titulo: &str, falas: &[&str]) -> Chat {
        let json = format!(
            r#"{{"id": "{id}", "titulo": "{titulo}",
                "sessao": "s", "sessao_criada": false, "cwd": "/tmp/loja", "modelo": null,
                "criado_em": 0, "atualizado_em": 0, "custo_usd": 0.0}}"#
        );
        let mut c: Chat = serde_json::from_str(&json).unwrap();
        c.itens = falas.iter().map(|t| Item::Assistente { texto: t.to_string(), em: 0 }).collect();
        c
    }

    /// As seções de uma lista, como "nome: posições".
    fn secoes(agrupar: Agrupar, ordem: Ordem, paradas: &[Parada], hoje: u64) -> Vec<String> {
        agrupadas(agrupar, ordem, paradas, hoje).into_iter().map(|g| format!("{}: {:?}", g.nome, g.linhas)).collect()
    }

    #[test]
    fn a_lista_se_agrupa_por_data_pasta_agente_ou_nada() {
        const DIA: u64 = 86_400;
        let hoje = 100 * DIA;
        let parada = |quando: u64, pasta: &'static str, agente: Agente| Parada {
            quando,
            pasta: Some(Path::new(pasta)).filter(|p| !p.as_os_str().is_empty()),
            agente,
        };
        let paradas = [
            parada(hoje + 50, "/c/blog", Agente::Codex),
            parada(hoje + 10, "", Agente::Claude),
            parada(hoje - DIA, "/c/api", Agente::Claude),
            parada(hoje - 30 * DIA, "/c/blog", Agente::Gemini),
        ];
        let ver = |agrupar, ordem| secoes(agrupar, ordem, &paradas, hoje);
        assert_eq!(ver(Agrupar::Data, Ordem::Atividade), ["Hoje: [0, 1]", "Esta semana: [2]", "Mais antigas: [3]"]);
        // A pasta mexida por último em cima, e as conversas sem pasta no fim.
        assert_eq!(ver(Agrupar::Pasta, Ordem::Atividade), ["blog: [0, 3]", "api: [2]", "Sem pasta: [1]"]);
        assert_eq!(ver(Agrupar::Pasta, Ordem::Nome), ["api: [2]", "blog: [0, 3]", "Sem pasta: [1]"]);
        // Os agentes sempre na mesma ordem, a das abas.
        assert_eq!(ver(Agrupar::Agente, Ordem::Atividade), ["Claude: [1, 2]", "Codex: [0]", "Gemini: [3]"]);
        assert_eq!(ver(Agrupar::Nada, Ordem::Atividade), ["Conversas: [0, 1, 2, 3]"]);
        assert!(secoes(Agrupar::Pasta, Ordem::Atividade, &[], hoje).is_empty());
    }

    #[test]
    fn as_datas_ficam_na_ordem_delas_mesmo_com_a_lista_por_nome() {
        const DIA: u64 = 86_400;
        let hoje = 100 * DIA;
        let parada = |quando| Parada { quando, pasta: None, agente: Agente::Claude };
        let ver = secoes(Agrupar::Data, Ordem::Nome, &[parada(5), parada(hoje), parada(hoje - DIA), parada(hoje + 1)], hoje);
        assert_eq!(ver, ["Hoje: [1, 3]", "Esta semana: [2]", "Mais antigas: [0]"]);
    }

    #[test]
    fn pastas_de_mesmo_nome_dizem_de_onde_sao() {
        let parada = |pasta: &'static str| Parada { quando: 1, pasta: Some(Path::new(pasta)), agente: Agente::Claude };
        let ver = secoes(Agrupar::Pasta, Ordem::Atividade, &[parada("/c/projetos/loja"), parada("/c/wt/loja"), parada("/c/blog")], 0);
        assert_eq!(ver, ["projetos/loja: [0]", "wt/loja: [1]", "blog: [2]"]);
    }

    #[test]
    fn a_ordem_da_lista_e_a_escolhida() {
        let chat = |titulo: &str, criado: u64, mexido: u64| {
            let mut c = conversa(titulo, titulo, &[]);
            (c.criado_em, c.atualizado_em) = (criado, mexido);
            c
        };
        let chats = [chat("zebra", 3, 10), chat("Água", 1, 30), chat("banco", 2, 20)];
        let ver = |ordem| {
            let mut lista: Vec<&Chat> = chats.iter().collect();
            lista.sort_by_cached_key(|c| chave_da_ordem(ordem, c));
            lista.iter().map(|c| c.titulo.as_str()).collect::<Vec<_>>()
        };
        assert_eq!(ver(Ordem::Atividade), ["Água", "banco", "zebra"]);
        assert_eq!(ver(Ordem::Criacao), ["zebra", "banco", "Água"]);
        // O acento não joga a palavra para o fim.
        assert_eq!(ver(Ordem::Nome), ["Água", "banco", "zebra"]);
    }

    #[test]
    fn a_hora_na_lista_vira_o_dia_quando_nao_foi_hoje() {
        let agora = meia_noite_local(1_790_000_000) + 12 * 3600;
        assert_eq!(hora_ou_data(agora, agora), "12:00");
        assert_eq!(hora_ou_data(agora - 3 * 86_400, agora), crate::modelo::data_curta(agora - 3 * 86_400));
    }

    #[test]
    fn o_ctrl_z_devolve_so_o_que_o_aviso_ainda_guarda() {
        use super::ArquivadasPendentes;
        let mut p = ArquivadasPendentes::default();
        // Sem aviso na tela, nada a desfazer.
        assert!(p.tomar(|_| true).is_empty());
        let t1 = p.guardar(vec!["a".into(), "b".into()]);
        // O que você já desarquivou à mão fica como está.
        assert_eq!(p.tomar(|id| id == "a"), vec!["a".to_string()]);
        // Desfeito uma vez: o segundo Ctrl+Z não repete.
        assert!(p.tomar(|_| true).is_empty());
        // O aviso novo troca o antigo; o fechamento do antigo não leva o novo junto.
        let _ = t1;
        let velho = p.guardar(vec!["c".into()]);
        let novo = p.guardar(vec!["d".into()]);
        p.fechar(velho);
        assert_eq!(p.tomar(|_| true), vec!["d".to_string()]);
        let atual = p.guardar(vec!["e".into()]);
        p.fechar(atual);
        assert!(p.tomar(|_| true).is_empty(), "aviso fechado: o Ctrl+Z já não vale");
        let _ = novo;
    }

    #[test]
    fn a_busca_acompanha_o_chat_sem_refazer_tudo() {
        let cache = std::cell::RefCell::new(std::collections::HashMap::new());
        let palavras = |t: &str| crate::ui::acentos::palavras(t);
        let mut c = conversa("a", "Loja", &["primeira resposta"]);
        assert!(super::casa_com_a_busca(&cache, &c, &palavras("primeira")).is_some());
        // Item novo no fim: casa sem refazer (o texto antigo continua lá).
        c.itens.push(Item::Assistente { texto: "pagamento por Pix".into(), em: 0 });
        c.atualizado_em = 1;
        assert!(super::casa_com_a_busca(&cache, &c, &palavras("pix")).is_some());
        assert!(super::casa_com_a_busca(&cache, &c, &palavras("primeira")).is_some());
        // O Editar trocou a última fala, com o mesmo número de itens: refaz.
        c.itens.pop();
        c.itens.push(Item::Assistente { texto: "boleto".into(), em: 0 });
        c.atualizado_em = 2;
        assert!(super::casa_com_a_busca(&cache, &c, &palavras("pix")).is_none());
        assert!(super::casa_com_a_busca(&cache, &c, &palavras("boleto")).is_some());
        // Conversa cortada (menos itens): refaz.
        c.itens.truncate(1);
        c.atualizado_em = 3;
        assert!(super::casa_com_a_busca(&cache, &c, &palavras("boleto")).is_none());
    }

    #[test]
    fn regra_do_que_precisa_de_voce() {
        let erro = Execucao::Erro("caiu".into());
        assert_eq!(motivo(&Execucao::EsperandoVoce, false, false), Some(Motivo::Pedido));
        // O erro pede atenção até você ver o chat (27/11/2026); visto, sai da espera.
        assert_eq!(motivo(&erro, false, false), None);
        assert_eq!(motivo(&Execucao::Parado, true, false), Some(Motivo::Nova));
        assert_eq!(motivo(&Execucao::Parado, false, false), None);
        // O erro vence a resposta nova.
        assert_eq!(motivo(&erro, true, false), Some(Motivo::Erro));
        assert_eq!(motivo(&Execucao::Rodando { desde: 0 }, false, false), None);
        // O que parou no meio pede Retomar: vem antes do erro e da resposta nova, depois do pedido.
        assert_eq!(motivo(&Execucao::Parado, true, true), Some(Motivo::Parada));
        assert_eq!(motivo(&erro, false, true), Some(Motivo::Parada));
        assert_eq!(motivo(&Execucao::EsperandoVoce, false, true), Some(Motivo::Pedido));
    }

    #[test]
    fn faixas_de_data() {
        const DIA: u64 = 86_400;
        let hoje = 1_000 * DIA;
        // Desde a meia-noite de hoje: "Hoje"; até 7 dias antes dela: "Esta semana"; antes disso,
        // "Mais antigas" (Linear, 25/11/2026).
        assert_eq!(Faixa::de(hoje + 5, hoje), Faixa::Hoje);
        assert_eq!(Faixa::de(hoje, hoje), Faixa::Hoje);
        assert_eq!(Faixa::de(hoje - 1, hoje), Faixa::EstaSemana);
        assert_eq!(Faixa::de(hoje - DIA, hoje), Faixa::EstaSemana);
        assert_eq!(Faixa::de(hoje - 7 * DIA, hoje), Faixa::EstaSemana);
        assert_eq!(Faixa::de(hoje - 7 * DIA - 1, hoje), Faixa::Antigas);
        assert_eq!(Faixa::de(hoje - 30 * DIA - 1, hoje), Faixa::Antigas);
        // Conversa antiga gravada sem data não quebra a conta.
        assert_eq!(Faixa::de(0, hoje), Faixa::Antigas);
        assert_eq!(Faixa::TODAS.map(Faixa::nome), ["Hoje", "Esta semana", "Mais antigas"]);
    }

    #[test]
    fn meia_noite_do_dia() {
        let agora = 1_793_450_000; // fim de outubro de 2026
        let inicio = meia_noite_local(agora);
        assert!(inicio <= agora && agora - inicio < 86_400 + 3_600);
        assert_eq!(meia_noite_local(inicio), inicio);
        assert_eq!(meia_noite_local(inicio + 86_399 - 3_600), inicio);
    }

    #[test]
    fn so_as_linhas_perto_da_vista_sao_desenhadas() {
        use super::linhas_a_vista;
        // Sem medida (o primeiro quadro) ou sem área, tudo é desenhado.
        assert_eq!(linhas_a_vista(0., 800., 0., 2.), None);
        assert_eq!(linhas_a_vista(0., 0., 36., 2.), None);
        // No topo: a tela (800 px, 21 linhas de 38) e mais uma tela de folga embaixo.
        assert_eq!(linhas_a_vista(0., 800., 36., 2.), Some(0..44));
        // Rolado 3.000 px: uma tela de folga para cada lado.
        assert_eq!(linhas_a_vista(3_000., 800., 36., 2.), Some(57..123));
        // Lista baixa: a folga nunca é menor que 12 linhas.
        assert_eq!(linhas_a_vista(0., 100., 36., 2.), Some(0..16));
    }

    #[test]
    fn a_pendencia_do_sino_vira_rotulo_e_detalhe() {
        let partes = |causa: Causa| {
            let (motivo, detalhe) = MotivoDaPrevia::de(&causa);
            partes_da_previa(Some(&motivo), &detalhe, false)
        };
        assert_eq!(partes(Causa::Parada("Vitral fechou".into())), (Some("Interrompida".into()), "· Vitral fechou".into()));
        assert_eq!(partes(Causa::Permissao("Bash · npm test".into())), (Some("Permissão".into()), "· Bash · npm test".into()));
        assert_eq!(partes(Causa::Plano), (Some("Plano para aprovar".into()), String::new()));
        // A pergunta com opções (AskUserQuestion) diz o que foi perguntado.
        assert_eq!(partes(Causa::Pergunta("Qual cor você prefere?".into())), (Some("Pergunta".into()), "· Qual cor você prefere?".into()));
        let pergunta = PendenciaDoMotor::Pergunta { pedido: "p1".into(), chat: "c1".into(), pergunta: "Qual cor?".into() };
        assert!(matches!(Causa::da_pendencia(&pergunta), Some(Causa::Pergunta(texto)) if texto == "Qual cor?"));
        assert_eq!(partes(Causa::Erro("\n# deu ruim\nresto".into())), (Some("Erro".into()), "· deu ruim".into()));
        let do_motor = PendenciaDoMotor::Parada { chat: "c1".into(), motivo: "o Vitral foi fechado no meio do turno".into() };
        let causa = Causa::da_pendencia(&do_motor).unwrap();
        let (motivo, detalhe) = MotivoDaPrevia::de(&causa);
        assert_eq!(partes_da_previa(Some(&motivo), &detalhe, false), (Some("Interrompida".into()), "· Vitral fechou".into()));
        // Na lista estreita, o rótulo sai quando há detalhe (o sinal já diz o quê); sem detalhe, fica.
        assert_eq!(partes_da_previa(Some(&motivo), &detalhe, true), (None, "Vitral fechou".into()));
        let (plano, detalhe) = MotivoDaPrevia::de(&Causa::Plano);
        assert_eq!(partes_da_previa(Some(&plano), &detalhe, true), (Some("Plano para aprovar".into()), String::new()));
        assert!(Causa::da_pendencia(&PendenciaDoMotor::Nova { chat: "c1".into() }).is_none());
    }

    #[test]
    fn trecho_da_busca_sem_caixa_e_com_acento() {
        assert_eq!(trecho("Cupons de desconto", "desc"), Some(10..14));
        assert_eq!(trecho("Página de contato", "página"), Some(0..7));
        assert_eq!(trecho("ÁRVORE de arquivos", "árvore"), Some(0..7));
        assert_eq!(trecho("Validar cupom", "frete"), None);
        assert_eq!(trecho("Validar cupom", ""), None);
        // O fim fica numa fronteira de letra, mesmo com acento depois.
        let texto = "ação";
        let faixa = trecho(texto, "a").unwrap();
        assert_eq!(&texto[faixa], "a");
    }

    #[test]
    fn a_busca_mostra_onde_casou_e_acha_as_arquivadas() {
        let mut cupons = conversa("c1", "Cupons", &["Pronto."]);
        cupons.itens.insert(
            0,
            Item::Usuario {
                texto: "Valide o frete grátis\nno carrinho".into(),
                anexos: Vec::new(),
                ultrathink: false,
                ultracode: false,
                em: 0,
                marca: None,
            },
        );
        // O termo só numa mensagem: a prévia vira o trecho dela, numa linha, com o termo marcado.
        let (texto, faixa) = achado_na_conversa(&cupons, "frete").unwrap();
        assert_eq!(texto, "Você: Valide o frete grátis no carrinho");
        assert_eq!(&texto[faixa], "frete");
        assert_eq!(achado_na_conversa(&cupons, "boleto"), None);
        // Fala longa: o recorte começa numa palavra, pouco antes do termo.
        let longa = conversa("c2", "Loja", &["Conferi o layout inteiro da página de produtos e o Frete ficou certo"]);
        let (texto, faixa) = achado_na_conversa(&longa, "frete").unwrap();
        assert_eq!(texto, "…e o Frete ficou certo");
        assert_eq!(&texto[faixa], "Frete");
        // Abrir o resultado leva à fala, com o termo como está escrito nela; com o termo no título,
        // abre a conversa.
        assert_eq!(destino_do_resultado(&longa, "frete"), Some((0, "Frete".to_string())));
        assert_eq!(destino_do_resultado(&longa, "loja"), None);
        assert_eq!(destino_do_resultado(&longa, " "), None);
        // As arquivadas que casam aparecem só com busca.
        let mut antiga = conversa("c3", "Antiga", &["calculei o frete por CEP"]);
        antiga.arquivado = true;
        let mut outra = conversa("c4", "Frete antigo", &[]);
        (outra.arquivado, outra.atualizado_em) = (true, 10);
        // A busca também olha o nome da pasta do chat.
        let mut na_pasta = conversa("c5", "Ajustes", &[]);
        (na_pasta.arquivado, na_pasta.cwd) = (true, "/p/frete-correios".into());
        let chats = vec![cupons, antiga, outra, na_pasta];
        let cache = Default::default();
        let ids = |busca: &str| -> Vec<String> {
            let palavras = crate::ui::acentos::palavras(busca);
            arquivadas_que_casam(chats.iter(), &cache, &palavras).into_iter().map(|c| c.id.clone()).collect()
        };
        // As que casam no título (ou na pasta) vêm antes das que casam só no texto (item 4.3).
        assert_eq!(ids("frete"), ["c4", "c5", "c3"]);
        assert!(ids("").is_empty());
        // O caminho acima da pasta não conta.
        assert!(ids("/p/").is_empty());
        // Sem acento e por palavras soltas, em qualquer ordem.
        assert_eq!(ids("CEP calculei"), ["c3"]);
        assert_eq!(ids("fréte antigo"), ["c4"]);
    }

    fn achatar(nos: &[No]) -> Vec<(String, bool)> {
        nos.iter()
            .flat_map(|n| std::iter::once((n.caminho.clone(), n.pasta)).chain(achatar(&n.filhos)))
            .collect()
    }

    #[test]
    fn arvore_com_pastas_antes_dos_arquivos() {
        let caminhos: Vec<String> =
            ["README.md", "src/ui/lateral.rs", "src/main.rs", "Cargo.toml", "assets/logo.svg", "src/ui/mod.rs"]
                .map(String::from)
                .to_vec();
        let arvore = montar_arvore(&caminhos);
        let ordem: Vec<(String, bool)> = achatar(&arvore);
        let esperado = [
            ("assets", true),
            ("assets/logo.svg", false),
            ("src", true),
            ("src/ui", true),
            ("src/ui/lateral.rs", false),
            ("src/ui/mod.rs", false),
            ("src/main.rs", false),
            ("Cargo.toml", false),
            ("README.md", false),
        ]
        .map(|(c, p)| (c.to_string(), p));
        assert_eq!(ordem, esperado.to_vec());
        assert_eq!(arvore[1].filhos[0].nome, "ui");
    }

    #[test]
    fn realce_anda_pelas_teclas() {
        assert_eq!(posicao_do_realce(0, None, "down"), None);
        assert_eq!(posicao_do_realce(3, None, "down"), Some(0));
        assert_eq!(posicao_do_realce(3, Some(0), "down"), Some(1));
        assert_eq!(posicao_do_realce(3, Some(2), "down"), Some(2));
        assert_eq!(posicao_do_realce(3, Some(1), "up"), Some(0));
        assert_eq!(posicao_do_realce(3, Some(0), "up"), Some(0));
        assert_eq!(posicao_do_realce(3, Some(1), "home"), Some(0));
        assert_eq!(posicao_do_realce(3, Some(1), "end"), Some(2));
        assert_eq!(posicao_do_realce(3, Some(1), "enter"), None);
    }

    #[test]
    fn texto_do_rodape() {
        // Sem nada rodando, a linha some.
        assert_eq!(texto_agentes(0), None);
        assert_eq!(texto_agentes(1).as_deref(), Some("1 rodando"));
        assert_eq!(texto_agentes(2).as_deref(), Some("2 rodando"));
        assert_eq!(milhar(7), "7");
        assert_eq!(milhar(1234), "1.234");
        assert_eq!(milhar(1_234_567), "1.234.567");
    }

    #[test]
    fn a_lista_estreita_abre_mao_do_que_e_menos_importante_primeiro() {
        // Na largura normal (312) cabe tudo.
        for largura in [288., 312., 560.] {
            let a = Aperto::de(largura);
            assert!(!a.sem_rotulos && !a.estreita && !a.apertada);
        }
        // Encolhendo: o Abrir ao lado do hover sai, depois os rótulos das abas e da prévia e, por
        // último, os das ações das seções.
        let ordem = [(287., (true, false, false)), (275., (true, true, false)), (259., (true, true, true))];
        for (largura, esperado) in ordem {
            let a = Aperto::de(largura);
            assert_eq!((a.sem_rotulos, a.estreita, a.apertada), esperado, "{largura}");
        }
        // A conta é em px a 100%: a lista de 468 px a 150% é a mesma de 312 a 100%, e a de 300
        // px a 150% (a do z01, com a Equipe ao lado) é a de 200, apertada.
        assert_eq!(Aperto::de(468. / 1.5), Aperto::de(312.));
        assert_eq!(Aperto::de(300. / 1.5), Aperto { sem_rotulos: true, estreita: true, apertada: true, minima: true });
        // A hora é a última a sair, já com a lista bem estreita.
        assert!(!Aperto::de(220.).minima && Aperto::de(219.).minima);
    }

    #[test]
    fn o_marcador_pede_outro_desenho_quando_a_linha_muda_de_lugar() {
        use super::marcador_saiu_do_lugar;
        assert!(marcador_saiu_do_lugar(None, (120., 32.)), "sem medida nenhuma");
        assert!(marcador_saiu_do_lugar(Some((120., 32.)), (152., 32.)), "um chat novo entrou por cima");
        assert!(marcador_saiu_do_lugar(Some((120., 32.)), (120., 50.)), "a linha ganhou uma segunda");
        // Parada no lugar, não pede nada: senão a janela nunca descansava.
        assert!(!marcador_saiu_do_lugar(Some((120., 32.)), (120.3, 32.)));
    }

    #[test]
    fn pasta_ignorada_entra_na_arvore_fechada_e_avisa_o_que_tem_dentro() {
        let caminhos: Vec<String> =
            ["src/a.rs", "arquivo/", "node_modules/", "node_modules/pacote/", "arquivo/print.png", "vazia/"].map(String::from).to_vec();
        let mut arvore = montar_arvore(&caminhos);
        let esperado = [
            ("arquivo", true),
            ("arquivo/print.png", false),
            ("node_modules", true),
            ("node_modules/pacote", true),
            ("src", true),
            ("src/a.rs", false),
            ("vazia", true),
        ]
        .map(|(c, p)| (c.to_string(), p));
        assert_eq!(achatar(&arvore), esperado.to_vec());
        // A pasta sem nada dentro ganha uma linha de aviso: lendo, ou vazia se já foi lida.
        let carregadas = ["arquivo/", "node_modules/", "vazia/"].map(String::from).into_iter().collect();
        super::avisos_das_pastas_vazias(&mut arvore, &carregadas);
        let aviso = |caminho: &str| {
            achatar_nomes(&arvore).into_iter().find(|(c, _)| c.starts_with(caminho) && c.ends_with(super::MARCA_DE_AVISO)).map(|(_, n)| n)
        };
        assert_eq!(aviso("node_modules/pacote/").as_deref(), Some("Lendo…"));
        assert_eq!(aviso("vazia/").as_deref(), Some("Pasta vazia"));
        assert_eq!(aviso("arquivo/"), None);
    }

    fn achatar_nomes(nos: &[No]) -> Vec<(String, String)> {
        nos.iter()
            .flat_map(|n| std::iter::once((n.caminho.clone(), n.nome.clone())).chain(achatar_nomes(&n.filhos)))
            .collect()
    }
}

/// Os rostos dos bots de um canal num quadrado de 32 (estudo do OpenBot): um só cheio, dois
/// encavalados, três numa pirâmide e quatro num quadriculado.
pub(super) fn rostos_do_canal(membros: &[&crate::bots::Bot], window: &Window) -> AnyElement {
    use super::componentes::rosto::{Olhar, rosto};
    let caixa = div().relative().flex_none().size(r(32.));
    match membros {
        [] => div()
            .size(r(32.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(raio::de(32.))
            .bg(Cores::hover())
            .text_color(Cores::tenue_da_lista())
            .child(super::componentes::icone(Lucide::MessagesSquare, 16., window))
            .into_any_element(),
        [um] => caixa.child(rosto(um, 32., Olhar::Parado)).into_any_element(),
        [um, dois] => caixa
            .child(div().absolute().top_0().left_0().child(rosto(um, 21., Olhar::Parado)))
            .child(div().absolute().bottom_0().right_0().child(rosto(dois, 21., Olhar::Parado)))
            .into_any_element(),
        varios => caixa
            .children(varios.iter().take(4).enumerate().map(|(i, b)| {
                // Com três, o de baixo vai no meio: no canto, sobrava um buraco ao lado dele.
                let coluna = if varios.len() == 3 && i == 2 { 0.5 } else { (i % 2) as f32 };
                let (x, y) = (coluna * 17., (i / 2) as f32 * 17.);
                div().absolute().left(r(x)).top(r(y)).child(rosto(b, 15., Olhar::Parado))
            }))
            .into_any_element(),
    }
}
