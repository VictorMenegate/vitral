//! A orquestração na tela: a lista do "Até terminar", as frentes que a conversa abriu e a memória do
//! projeto. Cada uma aparece só quando existe: em grupos dos Detalhes e em duas pílulas na linha de
//! estado da caixa (a lista ligada muda o que a conversa faz sozinha, então ela fica à vista).
//!
//! As regras moram em `crate::ate_terminar`, `crate::frentes` e `crate::memoria_do_projeto`; o que
//! acontece, em `motor/ate_terminar.rs`, `motor/frentes.rs` e `motor/memoria_do_projeto.rs`.

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use gpui_kit::component::{
    WindowExt as _, h_flex,
    tooltip::{ManagedTooltipExt as _, Tooltip},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{
    Janela,
    componentes::{AnelGirando, CorpoPopover, LarguraPopover, Selo, TamanhoBotao, Tom, aviso, botao_fantasma, contagem, icone, popover},
    este_chat::{grupo_da_direita, linha_da_direita, simbolo_da_linha},
    mensagens::{abrir_chat, icone_de},
    pilulas::{NaPilula, marca_do_estado, pilula, titulo_do_popover},
};
use crate::{
    ate_terminar::{AteTerminar, Estado as EstadoDoItem, ItemDaLista},
    frentes::Estado as EstadoDaFrente,
    memoria_do_projeto::{self, Saude},
    modelo::{Chat, agora},
    motor::{FrenteNaTela, Motor},
    tema::{Cores, Lucide, Tipo as _, esp, linear, r, raio},
};

/// De quanto em quanto tempo a memória do projeto é medida de novo, com os Detalhes à vista: ela lê
/// todas as notas, e muda poucas vezes por dia.
const MEDIR_A_CADA: Duration = Duration::from_secs(60);

/// Quantas frentes que já entregaram os Detalhes mostram.
const MAX_ENTREGUES: usize = 8;

// ---------- o que as pílulas mostram ----------

/// Como está o "Até terminar" ligado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Seguindo {
    Sim,
    /// Você parou a resposta: volta quando você escrever.
    Pausada,
    /// Parou sozinha, com o porquê.
    Parou,
    /// Outro agente confere o que foi feito.
    Conferindo,
}

/// A pílula da lista: como ela está, os itens fechados e quantos ao todo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct NaLista {
    pub seguindo: Seguindo,
    pub fechados: usize,
    pub total: usize,
}

/// A pílula das frentes: as que acabaram, quantas ao todo e o que mais pede atenção nelas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct NasFrentes {
    pub acabaram: usize,
    pub total: usize,
    pub marca: Option<NaPilula>,
}

fn seguindo(lista: &AteTerminar, conferindo: bool) -> Seguindo {
    if conferindo {
        Seguindo::Conferindo
    } else if !lista.parou.is_empty() {
        Seguindo::Parou
    } else if lista.pausada {
        Seguindo::Pausada
    } else {
        Seguindo::Sim
    }
}

pub(super) fn na_lista(motor: &Motor, chat: &str) -> Option<NaLista> {
    let lista = motor.lista_ligada(chat)?;
    Some(NaLista { seguindo: seguindo(lista, motor.conferindo_a_lista(chat)), fechados: lista.fechados(), total: lista.total() })
}

pub(super) fn nas_frentes(motor: &Motor, chat: &str) -> Option<NasFrentes> {
    resumo_das_frentes(&motor.frentes_na_tela(chat))
}

fn resumo_das_frentes(frentes: &[FrenteNaTela]) -> Option<NasFrentes> {
    let aberta = |f: &&FrenteNaTela| matches!(f.estado, EstadoDaFrente::Esperando | EstadoDaFrente::Rodando);
    let abertas = frentes.iter().filter(aberta).count();
    let marca = if frentes.iter().any(|f| f.espera_voce) {
        Some(NaPilula::EsperandoVoce)
    } else if abertas > 0 {
        Some(NaPilula::Trabalhando)
    } else if frentes.iter().any(|f| f.estado == EstadoDaFrente::ComErro) {
        Some(NaPilula::Falhou)
    } else {
        None
    };
    (!frentes.is_empty()).then_some(NasFrentes { acabaram: frentes.len() - abertas, total: frentes.len(), marca })
}

/// "Até terminar 2/5"; no painel estreito, só o placar. Sem lista escrita ainda, só o nome.
pub(super) fn rotulo_da_lista(l: &NaLista, curto: bool) -> String {
    match (l.total, curto) {
        (0, true) => String::new(),
        (0, false) => tr!("Até terminar").to_string(),
        (total, true) => format!("{}/{total}", l.fechados),
        (total, false) => format!("{} {}/{total}", tr!("Até terminar"), l.fechados),
    }
}

/// A cor do garfo quando ele é a marca toda da pílula.
fn cor_da_marca(marca: Option<NaPilula>) -> Hsla {
    match marca {
        Some(NaPilula::Trabalhando) => Cores::destaque_texto(),
        Some(NaPilula::EsperandoVoce) => Cores::espera(),
        Some(NaPilula::Falhou) => Cores::vermelho(),
        None => Cores::tenue(),
    }
}

/// "Frentes 1/3"; no painel estreito, só o placar.
pub(super) fn rotulo_das_frentes(f: &NasFrentes, curto: bool) -> String {
    let placar = format!("{}/{}", f.acabaram, f.total);
    if curto { placar } else { format!("{} {placar}", tr!("Frentes")) }
}

// ---------- as linhas, iguais no popover e nos Detalhes ----------

/// Um item da lista: o símbolo do estado e o texto; no que ficou com você, o que falta de você.
fn linha_do_item(item: &ItemDaLista) -> Div {
    let (simbolo, cor) = match item.estado {
        EstadoDoItem::Feito => (Lucide::CircleCheck, Cores::verde()),
        EstadoDoItem::ComVoce => (Lucide::CircleUserRound, Cores::espera()),
        EstadoDoItem::Falta => (Lucide::Circle, Cores::apagado()),
    };
    let com_voce = item.estado == EstadoDoItem::ComVoce;
    let texto = match item.estado {
        EstadoDoItem::Feito => Cores::tenue(),
        EstadoDoItem::ComVoce => Cores::forte(),
        EstadoDoItem::Falta => Cores::texto_da_fala(),
    };
    h_flex()
        .w_full()
        .items_start()
        .gap(linear::PASSO_VAO)
        .child(div().flex_none().mt(linear::GRUPO_LINHAS).child(icone_de(simbolo, 15.).text_color(cor)))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .text_size(r(12.5))
                .line_height(r(17.))
                .child(div().text_color(texto).child(item.texto.clone()))
                .when(com_voce && !item.prova.is_empty(), |s| s.child(div().text_color(Cores::tenue()).child(item.prova.clone()))),
        )
}

/// O que a dica de um item diz: o critério, a prova, e o que voltou da conferência.
fn dica_do_item(item: &ItemDaLista) -> Option<String> {
    let campo = |vale: bool, texto: SharedString| vale.then(|| texto.to_string());
    let feito = item.estado == EstadoDoItem::Feito;
    let partes: Vec<String> = [
        campo(!item.pronto_quando.is_empty(), tr!("Pronto quando: {criterio}", criterio = item.pronto_quando)),
        campo(feito && !item.prova.is_empty(), tr!("Prova: {prova}", prova = item.prova)),
        campo(feito && item.conferido, tr!("Conferido por outro agente")),
        campo(item.aberto() && !item.motivo.is_empty(), tr!("Voltou da conferência: {motivo}", motivo = item.motivo)),
    ]
    .into_iter()
    .flatten()
    .collect();
    (!partes.is_empty()).then(|| partes.join("\n"))
}

/// O anel de quem trabalha. `chave`: fora dos popovers ele gira numa vista própria, para a batida
/// não refazer o painel em volta (`componentes::vista_viva`).
fn anel(lado: f32, chave: Option<String>) -> AnyElement {
    let anel = AnelGirando::new(lado).cor(Cores::destaque());
    match chave {
        Some(chave) => anel.vivo(chave).into_any_element(),
        None => anel.into_any_element(),
    }
}

/// O que a lista diz de si mesma, quando não está só seguindo: por que parou, que está sendo
/// conferida, que já foi. `chave`: a do anel, fora dos popovers.
fn recado_da_lista(lista: &AteTerminar, conferindo: bool, chave: Option<String>) -> Option<(AnyElement, SharedString)> {
    let ponto = |cor: Hsla| div().size(r(7.)).rounded_full().bg(cor).into_any_element();
    let icone = |i: Lucide, cor: Hsla| icone_de(i, 15.).text_color(cor).into_any_element();
    if !lista.ligada() {
        return lista.conferida().then(|| (icone(Lucide::CheckCheck, Cores::verde()), tr!("Conferida por outro agente")));
    }
    match seguindo(lista, conferindo) {
        Seguindo::Conferindo => Some((anel(15., chave), tr!("Outro agente está conferindo"))),
        Seguindo::Parou => Some((ponto(Cores::espera()), tr!("Parou: {motivo}", motivo = lista.parou))),
        Seguindo::Pausada => Some((icone(Lucide::Pause, Cores::tenue()), tr!("Pausada até você escrever"))),
        Seguindo::Sim => lista.itens.is_empty().then(|| (icone(Lucide::ListTodo, Cores::tenue()), tr!("O agente escreve a lista na próxima resposta"))),
    }
}

/// O recado numa linha que quebra (o porquê de ter parado passa da largura).
fn linha_do_recado((simbolo, texto): (AnyElement, SharedString)) -> Div {
    h_flex()
        .w_full()
        .items_start()
        .gap(linear::PASSO_VAO)
        .child(simbolo_da_linha(simbolo).mt(linear::GRUPO_LINHAS))
        .child(div().flex_1().min_w_0().text_size(r(12.5)).line_height(r(17.)).text_color(Cores::texto()).child(texto))
}

/// O símbolo de uma frente, no lado de 15 das linhas. `chave`: a do anel, fora dos popovers.
fn simbolo_da_frente(f: &FrenteNaTela, chave: Option<String>) -> AnyElement {
    let ponto = |cor: Hsla| div().size(r(8.)).rounded_full().bg(cor).into_any_element();
    if f.espera_voce {
        return ponto(Cores::espera());
    }
    match f.estado {
        EstadoDaFrente::Rodando => anel(13., chave),
        EstadoDaFrente::Esperando => icone_de(Lucide::Clock, 14.).text_color(Cores::apagado()).into_any_element(),
        EstadoDaFrente::Pronta => icone_de(Lucide::CircleCheck, 15.).text_color(Cores::verde()).into_any_element(),
        EstadoDaFrente::ComErro => ponto(Cores::vermelho()),
        EstadoDaFrente::Parada => icone_de(Lucide::Pause, 14.).text_color(Cores::tenue()).into_any_element(),
    }
}

/// "Trabalhando · 4 min 10 s", "Espera a vez", "Esperando a sua resposta".
fn situacao_da_frente(f: &FrenteNaTela) -> SharedString {
    if f.espera_voce {
        return tr!("Esperando a sua resposta");
    }
    match f.estado {
        EstadoDaFrente::Esperando => tr!("Espera a vez"),
        EstadoDaFrente::Rodando => tr!("Trabalhando · {tempo}", tempo = super::duracao(f.desde)),
        EstadoDaFrente::Pronta => tr!("Pronta"),
        EstadoDaFrente::ComErro => tr!("Parou antes de terminar"),
        EstadoDaFrente::Parada => tr!("Parada por você"),
    }
}

/// "2 de 5", ou nada sem lista.
fn placar((fechados, total): (usize, usize)) -> Option<String> {
    (total > 0).then(|| tr!("{feitos} de {total}", feitos = fechados, total = total).to_string())
}

// ---------- a memória do projeto ----------

/// A última medida da memória do projeto dos Detalhes e de que conversa ela é.
#[derive(Default)]
pub(super) struct MemoriaNaTela {
    cwd: Option<PathBuf>,
    medida_em: Option<Instant>,
    achada: Option<(PathBuf, Saude)>,
    medindo: bool,
}

/// "22 de 25 KB", "190 de 200 linhas".
fn tamanho_do_indice(saude: &Saude) -> SharedString {
    let (usado, limite, em_linhas) = saude.ocupado();
    if em_linhas { tr!("{n} de {total} linhas", n = usado, total = limite) } else { tr!("{n} de {total} KB", n = usado, total = limite) }
}

/// Os achados da medição, cada um com a cor do ponto, o texto e os nomes para a dica.
fn achados_da_memoria(saude: &Saude) -> Vec<(Hsla, String, String)> {
    let nomes = |lista: &[String]| {
        let mais = lista.len().saturating_sub(12);
        let primeiros = lista.iter().take(12).cloned().collect::<Vec<_>>().join("\n");
        if mais > 0 { format!("{primeiros}\n+{mais}") } else { primeiros }
    };
    let mut achados = Vec::new();
    if saude.passou() {
        let dica = tr!("Só o começo do índice entra numa conversa nova: o resto o agente não vê.");
        achados.push((Cores::espera(), tr!("Índice passou do limite · {tamanho}", tamanho = tamanho_do_indice(saude)).to_string(), dica.to_string()));
    } else if saude.quase_cheio() {
        let dica = tr!("Só o começo do índice entra numa conversa nova. Perto do limite, a próxima nota pode ficar de fora.");
        achados.push((Cores::tenue(), tr!("Índice quase cheio · {tamanho}", tamanho = tamanho_do_indice(saude)).to_string(), dica.to_string()));
    }
    if !saude.fora_do_indice.is_empty() {
        let quantas = contagem(saude.fora_do_indice.len(), &tr!("nota fora do índice"), &tr!("notas fora do índice"));
        achados.push((Cores::tenue(), quantas, nomes(&saude.fora_do_indice)));
    }
    if !saude.quebrados.is_empty() {
        let quantos = contagem(saude.quebrados.len(), &tr!("link para nota que não existe"), &tr!("links para notas que não existem"));
        achados.push((Cores::tenue(), quantos, nomes(&saude.quebrados)));
    }
    achados
}

impl Janela {
    // ---------- os grupos dos Detalhes ----------

    /// Os grupos da orquestração nos Detalhes, na ordem: de quem esta conversa é frente, a lista e as
    /// frentes dela. Nada sem nenhum dos três.
    pub(super) fn grupos_da_orquestra(&self, motor: &Motor, chat: &Chat, window: &Window, cx: &Context<Self>) -> Vec<AnyElement> {
        [self.grupo_da_coordenadora(motor, chat, window, cx), grupo_da_lista(motor, chat), self.grupo_das_frentes(motor, chat, cx)]
            .into_iter()
            .flatten()
            .collect()
    }

    /// Nos Detalhes de uma frente, a conversa que a abriu: o clique volta a ela.
    fn grupo_da_coordenadora(&self, motor: &Motor, chat: &Chat, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        let (id, titulo) = motor.coordenadora(chat)?;
        let so_le = chat.frente.as_ref().is_some_and(|f| f.so_ler);
        let linha = linha_da_direita("orquestra-coordenadora")
            .cursor_pointer()
            .hover(|s| s.bg(Cores::hover()))
            .child(simbolo_da_linha(icone(Lucide::GitFork, 15., window)).text_color(Cores::tenue()))
            .child(div().min_w_0().truncate().child(titulo))
            .when(so_le, |s| s.child(Selo::cor(tr!("só lê"), Cores::tenue())))
            .dica_no_ponteiro(|window, cx| Tooltip::new(tr!("Esta conversa faz uma parte do trabalho dela, e o resultado volta para lá.\nO clique a abre")).build(window, cx))
            .on_click(abrir_chat(id, cx));
        Some(grupo_da_direita(tr!("Frente de"), None, None, vec![linha.into_any_element()]))
    }

    /// Frentes: as da leva em curso e, depois, as que já entregaram. O clique abre a conversa dela.
    fn grupo_das_frentes(&self, motor: &Motor, chat: &Chat, cx: &Context<Self>) -> Option<AnyElement> {
        let abertas = motor.frentes_na_tela(&chat.id);
        let entregues = motor.frentes_entregues(&chat.id);
        if abertas.is_empty() && entregues.is_empty() {
            return None;
        }
        let total = abertas.len() + entregues.len();
        let linha = |id: String| {
            linha_da_direita(SharedString::from(format!("frente-{id}"))).cursor_pointer().hover(|s| s.bg(Cores::hover())).on_click(abrir_chat(id, cx))
        };
        let mut linhas: Vec<AnyElement> = abertas
            .iter()
            .map(|f| {
                let dica = format!("{}\n{}", f.agente.nome(), situacao_da_frente(f));
                linha(f.id.clone())
                    .child(simbolo_da_linha(simbolo_da_frente(f, Some(format!("detalhes-frente-{}", f.id)))))
                    .child(div().flex_1().min_w_0().truncate().child(f.titulo.clone()))
                    .children(placar(f.placar).map(|p| div().flex_none().text_color(Cores::apagado()).child(p)))
                    .dica_no_ponteiro(move |window, cx| Tooltip::new(dica.clone()).build(window, cx))
                    .into_any_element()
            })
            .collect();
        linhas.extend(entregues.into_iter().take(MAX_ENTREGUES).map(|(id, titulo)| {
            linha(id)
                .text_color(Cores::tenue())
                .child(simbolo_da_linha(icone_de(Lucide::Check, 14.).text_color(Cores::apagado())))
                .child(div().flex_1().min_w_0().truncate().child(titulo))
                .into_any_element()
        }));
        Some(grupo_da_direita(tr!("Frentes"), Some(total.to_string()), None, linhas))
    }

    /// Memória: só quando há o que arrumar no que o Claude Code guardou deste projeto, com o botão
    /// que abre a arrumação.
    pub(super) fn grupo_da_memoria(&mut self, motor: &Motor, chat: &Chat, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        if !motor.config.memoria_ao_terminar || motor.sem_pasta(chat) {
            return None;
        }
        self.medir_a_memoria_se_preciso(motor, chat, cx);
        // Com a medição de outra pasta ainda em curso, o que se sabe é da outra.
        let medida = Some(&self.memoria_na_tela).filter(|m| m.cwd.as_deref() == Some(chat.cwd.as_path()))?;
        let (_, saude) = medida.achada.as_ref().filter(|(_, s)| s.pede_arrumacao())?;
        let linhas = achados_da_memoria(saude)
            .into_iter()
            .enumerate()
            .map(|(i, (cor, texto, dica))| {
                linha_da_direita(("memoria-achado", i))
                    .child(simbolo_da_linha(div().size(r(7.)).rounded_full().bg(cor)))
                    .child(div().min_w_0().truncate().child(texto))
                    .dica_no_ponteiro(move |window, cx| Tooltip::new(dica.clone()).build(window, cx))
                    .into_any_element()
            })
            .collect();
        let arrumar = botao_fantasma("arrumar-a-memoria", None, tr!("Arrumar"), TamanhoBotao::Linha, window, cx)
            .tooltip(tr!("Abre uma conversa em Planejar que propõe o que juntar, corrigir e tirar. Só mexe com o seu sim, e uma cópia fica guardada antes."))
            .on_click(cx.listener(|this, _, window, cx| this.arrumar_a_memoria(window, cx)));
        Some(grupo_da_direita(tr!("Memória do projeto"), None, Some(arrumar.into_any_element()), linhas))
    }

    /// Mede de novo, em segundo plano, quando a conversa é de outra pasta ou a medida envelheceu.
    fn medir_a_memoria_se_preciso(&mut self, motor: &Motor, chat: &Chat, cx: &Context<Self>) {
        let estado = &mut self.memoria_na_tela;
        let outra = estado.cwd.as_deref() != Some(chat.cwd.as_path());
        let velha = estado.medida_em.is_none_or(|em| em.elapsed() >= MEDIR_A_CADA);
        if estado.medindo || !(outra || velha) {
            return;
        }
        if outra {
            estado.achada = None;
        }
        estado.cwd = Some(chat.cwd.clone());
        estado.medida_em = Some(Instant::now());
        let Some(config) = motor.config_do_claude(chat) else {
            return;
        };
        estado.medindo = true;
        let cwd = chat.cwd.clone();
        cx.spawn(async move |janela, cx| {
            let pasta = cwd.clone();
            let achada = cx
                .background_spawn(async move {
                    let memoria = memoria_do_projeto::pasta(&config, &pasta, dirs::home_dir().as_deref())?;
                    Saude::medir(&memoria).map(|saude| (memoria, saude))
                })
                .await;
            let _ = janela.update(cx, |this, cx| {
                let estado = &mut this.memoria_na_tela;
                estado.medindo = false;
                if estado.cwd.as_deref() == Some(cwd.as_path()) {
                    estado.medida_em = Some(Instant::now());
                    if estado.achada != achada {
                        estado.achada = achada;
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    /// "Arrumar": guarda uma cópia da memória e abre a conversa que vai propor a arrumação.
    fn arrumar_a_memoria(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some((pasta, saude)), Some(chat), Some(motor)) = (self.memoria_na_tela.achada.clone(), self.selecionado.clone(), self.motor.clone()) else {
            return;
        };
        let destino = motor.read(cx).dados.pasta_memorias();
        cx.spawn_in(window, async move |janela, cx| {
            let origem = pasta.clone();
            let copia = cx.background_spawn(async move { memoria_do_projeto::guardar_copia(&origem, &destino, agora()) }).await;
            let _ = janela.update_in(cx, |this, window, cx| {
                let aberta = copia
                    .map_err(|erro| tr!("a cópia de antes não gravou ({erro})", erro = erro).to_string())
                    .and_then(|copia| motor.update(cx, |m, cx| m.abrir_arrumacao_da_memoria(&chat, &pasta, &copia, &saude, cx)));
                match aberta {
                    Ok(id) => this.selecionar(Some(id), window, cx),
                    Err(erro) => window.push_notification(aviso(Tom::Atencao, tr!("Não abri a arrumação: {erro}", erro = erro)), cx),
                }
            });
        })
        .detach();
    }

    // ---------- as pílulas ----------

    /// "Até terminar 2/5": o clique mostra a lista e deixa continuar (quando ela parou) ou desligar.
    pub(super) fn pilula_da_lista(&self, l: &NaLista, chat: &str, painel: u64, curto: bool, cx: &Context<Self>) -> AnyElement {
        let marca = match l.seguindo {
            Seguindo::Sim => icone_de(Lucide::ListTodo, 12.).text_color(Cores::destaque_texto()).into_any_element(),
            Seguindo::Parou | Seguindo::Conferindo if curto => icone_de(Lucide::ListTodo, 12.).text_color(Cores::espera()).into_any_element(),
            Seguindo::Pausada => icone_de(Lucide::Pause, 12.).text_color(Cores::tenue()).into_any_element(),
            Seguindo::Parou => marca_do_estado(NaPilula::EsperandoVoce, String::new()),
            Seguindo::Conferindo => marca_do_estado(NaPilula::Trabalhando, format!("pilula-lista-{painel}")),
        };
        let dica = match l.seguindo {
            Seguindo::Sim => tr!("Esta conversa continua sozinha até fechar a lista\nClique para ver"),
            Seguindo::Pausada => tr!("Pausada até você escrever\nClique para ver a lista"),
            Seguindo::Parou => tr!("Parou antes de terminar\nClique para ver por quê"),
            Seguindo::Conferindo => tr!("Outro agente está conferindo\nClique para ver a lista"),
        };
        let gatilho = pilula(("pilula-lista", painel as usize), dica, h_flex().gap(esp::E4).child(marca).child(rotulo_da_lista(l, curto)), cx);
        let (motor, chat) = (self.motor.clone(), chat.to_string());
        let lista = popover(("pop-lista", painel as usize)).anchor(Anchor::BottomLeft).offset(px(8.)).trigger(gatilho).content(move |_, window, cx| {
            let Some(motor) = motor.clone() else {
                return div().into_any_element();
            };
            let m = motor.read(cx);
            let Some(lista) = m.lista_ligada(&chat) else {
                return div().into_any_element();
            };
            let conferindo = m.conferindo_a_lista(&chat);
            let parada = matches!(seguindo(lista, conferindo), Seguindo::Parou | Seguindo::Pausada) && !m.execucao(&chat).rodando();
            let recado = recado_da_lista(lista, conferindo, None).map(linha_do_recado);
            let itens: Vec<Div> = lista.itens.iter().map(linha_do_item).collect();
            let conta = placar((lista.fechados(), lista.total()));
            let corpo = CorpoPopover::new(LarguraPopover::P360)
                .child(titulo_do_popover(tr!("Até terminar"), conta))
                .children(recado)
                .when(!itens.is_empty(), |s| s.child(v_flex().id("itens-da-lista").max_h(r(320.)).overflow_y_scroll().gap(esp::E8).children(itens)));
            let (motor_c, chat_c) = (motor.clone(), chat.clone());
            let continuar = parada.then(|| {
                botao_fantasma("continuar-a-lista", Some(Lucide::Play.into()), tr!("Continuar"), TamanhoBotao::Barra, window, cx)
                    .on_click(move |_, _, cx| motor_c.update(cx, |m, cx| m.continuar_a_lista(&chat_c, cx)))
            });
            let (motor, chat) = (motor.clone(), chat.clone());
            corpo
                .rodape(
                    h_flex().justify_end().gap(esp::E8).children(continuar).child(
                        botao_fantasma("desligar-a-lista", None, tr!("Desligar"), TamanhoBotao::Barra, window, cx)
                            .on_click(move |_, _, cx| motor.update(cx, |m, cx| m.alternar_ate_terminar(&chat, cx))),
                    ),
                )
                .into_any_element()
        });
        div().flex_none().child(lista).into_any_element()
    }

    /// "Frentes 1/3": o clique lista cada uma (o clique nela abre a conversa) e deixa parar todas.
    pub(super) fn pilula_das_frentes(&self, f: &NasFrentes, chat: &str, painel: u64, curto: bool, cx: &Context<Self>) -> AnyElement {
        let marca = match f.marca {
            Some(marca) if !curto => marca_do_estado(marca, format!("pilula-frentes-{painel}")),
            marca => icone_de(Lucide::GitFork, 12.).text_color(cor_da_marca(marca)).into_any_element(),
        };
        let dica = match f.marca {
            Some(NaPilula::EsperandoVoce) => tr!("Uma frente espera a sua resposta\nClique para ver cada uma"),
            _ => tr!("As conversas que fazem partes deste trabalho\nClique para ver cada uma"),
        };
        let gatilho = pilula(("pilula-frentes", painel as usize), dica, h_flex().gap(esp::E4).child(marca).child(rotulo_das_frentes(f, curto)), cx);
        let (motor, janela, chat) = (self.motor.clone(), cx.entity().downgrade(), chat.to_string());
        let lista = popover(("pop-frentes", painel as usize)).anchor(Anchor::BottomLeft).offset(px(8.)).trigger(gatilho).content(move |_, window, cx| {
            let pop = cx.entity().downgrade();
            let Some(motor) = motor.clone() else {
                return div().into_any_element();
            };
            let frentes = motor.read(cx).frentes_na_tela(&chat);
            let trabalham = frentes.iter().any(|f| matches!(f.estado, EstadoDaFrente::Esperando | EstadoDaFrente::Rodando));
            let linhas: Vec<AnyElement> = frentes
                .iter()
                .enumerate()
                .map(|(i, f)| {
                    let meta = [Some(situacao_da_frente(f).to_string()), placar(f.placar), Some(f.agente.nome().to_string())];
                    let meta = meta.into_iter().flatten().collect::<Vec<_>>().join(" · ");
                    let cor = if f.espera_voce { Cores::espera() } else { Cores::tenue() };
                    let (janela, pop, id) = (janela.clone(), pop.clone(), f.id.clone());
                    h_flex()
                        .id(("frente-da-leva", i))
                        .gap(esp::E8)
                        .px(esp::E8)
                        .py(esp::E6)
                        .mx(r(-8.))
                        .rounded(raio::CONTROLE)
                        .cursor_pointer()
                        .hover(|s| s.bg(Cores::hover()))
                        .child(simbolo_da_linha(simbolo_da_frente(f, None)))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(div().truncate().corpo_ui().text_color(Cores::forte()).child(f.titulo.clone()))
                                .child(div().truncate().metadado().text_color(cor).child(meta)),
                        )
                        .child(icone_de(Lucide::ChevronRight, 14.).text_color(Cores::apagado()))
                        .on_click(move |_, window, cx| {
                            if let Some(pop) = pop.upgrade() {
                                pop.update(cx, |p, cx| p.dismiss(window, cx));
                            }
                            let _ = janela.update(cx, |this, cx| this.abrir_aba(painel, id.clone(), window, cx));
                        })
                        .into_any_element()
                })
                .collect();
            let corpo = CorpoPopover::new(LarguraPopover::P360)
                .child(titulo_do_popover(tr!("Frentes"), Some(frentes.len().to_string())))
                .child(v_flex().id("frentes-da-leva").max_h(r(320.)).overflow_y_scroll().children(linhas));
            if !trabalham {
                return corpo.into_any_element();
            }
            let (motor, chat) = (motor.clone(), chat.clone());
            corpo
                .rodape(
                    h_flex().justify_end().child(
                        botao_fantasma("parar-frentes", Some(Lucide::Square.into()), tr!("Parar todas"), TamanhoBotao::Barra, window, cx)
                            .on_click(move |_, _, cx| motor.update(cx, |m, cx| m.parar_frentes(&chat, cx))),
                    ),
                )
                .into_any_element()
        });
        div().flex_none().child(lista).into_any_element()
    }
}

/// Até terminar: o recado (por que parou, que está sendo conferida) e os itens. A lista que já fechou
/// continua à vista: é onde você vê, ao voltar, o que ficou pronto e o que ficou com você.
fn grupo_da_lista(motor: &Motor, chat: &Chat) -> Option<AnyElement> {
    let lista = chat.ate_terminar.as_ref()?;
    let caixa = |conteudo: Div| div().px(esp::E8).py(esp::E4).child(conteudo);
    let mut linhas: Vec<AnyElement> = Vec::new();
    let recado = recado_da_lista(lista, motor.conferindo_a_lista(&chat.id), Some(format!("detalhes-lista-{}", chat.id)));
    linhas.extend(recado.map(|r| caixa(linha_do_recado(r)).into_any_element()));
    linhas.extend(lista.itens.iter().enumerate().map(|(i, item)| {
        let linha = caixa(linha_do_item(item)).id(("item-da-lista", i));
        match dica_do_item(item) {
            Some(dica) => linha.dica_no_ponteiro(move |window, cx| Tooltip::new(dica.clone()).build(window, cx)).into_any_element(),
            None => linha.into_any_element(),
        }
    }));
    (!linhas.is_empty()).then(|| grupo_da_direita(tr!("Até terminar"), placar((lista.fechados(), lista.total())), None, linhas))
}

#[cfg(test)]
mod testes {
    // Sem `use super::*`: ele traria o `test` do gpui, e o #[test] viraria recursão.
    use super::{NaLista, NaPilula, NasFrentes, Seguindo, dica_do_item, resumo_das_frentes, rotulo_da_lista, rotulo_das_frentes, seguindo, tamanho_do_indice};
    use crate::{
        ate_terminar::{AteTerminar, Estado as EstadoDoItem, ItemDaLista},
        frentes::Estado,
        memoria_do_projeto::Saude,
        modelo::Agente,
        motor::FrenteNaTela,
    };

    fn frente(estado: Estado, espera_voce: bool) -> FrenteNaTela {
        FrenteNaTela { id: "a".into(), titulo: "Página".into(), agente: Agente::Claude, estado, placar: (0, 0), espera_voce, desde: 0 }
    }

    #[test]
    fn a_pilula_das_frentes_diz_o_que_mais_pede_voce() {
        assert_eq!(resumo_das_frentes(&[]), None);
        let leva = [frente(Estado::Rodando, false), frente(Estado::Esperando, false), frente(Estado::Pronta, false)];
        let resumo = resumo_das_frentes(&leva).unwrap();
        assert_eq!(resumo, NasFrentes { acabaram: 1, total: 3, marca: Some(NaPilula::Trabalhando) });
        assert_eq!((rotulo_das_frentes(&resumo, false), rotulo_das_frentes(&resumo, true)), ("Frentes 1/3".to_string(), "1/3".to_string()));
        let esperando = [frente(Estado::Rodando, true), frente(Estado::ComErro, false)];
        assert_eq!(resumo_das_frentes(&esperando).unwrap().marca, Some(NaPilula::EsperandoVoce));
        assert_eq!(resumo_das_frentes(&[frente(Estado::ComErro, false), frente(Estado::Pronta, false)]).unwrap().marca, Some(NaPilula::Falhou));
        assert_eq!(resumo_das_frentes(&[frente(Estado::Parada, false)]).unwrap().marca, None);
    }

    #[test]
    fn a_pilula_da_lista_cabe_no_painel_estreito() {
        let vazia = NaLista { seguindo: Seguindo::Sim, fechados: 0, total: 0 };
        assert_eq!((rotulo_da_lista(&vazia, false), rotulo_da_lista(&vazia, true)), ("Até terminar".to_string(), String::new()));
        let cheia = NaLista { fechados: 2, total: 5, ..vazia };
        assert_eq!((rotulo_da_lista(&cheia, false), rotulo_da_lista(&cheia, true)), ("Até terminar 2/5".to_string(), "2/5".to_string()));
    }

    #[test]
    fn o_estado_da_lista_em_ordem_de_peso() {
        let mut lista = AteTerminar::nova(1);
        assert_eq!(seguindo(&lista, false), Seguindo::Sim);
        lista.pausada = true;
        assert_eq!(seguindo(&lista, false), Seguindo::Pausada);
        lista.parou = "o erro se repetiu".into();
        assert_eq!(seguindo(&lista, false), Seguindo::Parou);
        assert_eq!(seguindo(&lista, true), Seguindo::Conferindo);
    }

    #[test]
    fn a_dica_do_item_diz_o_criterio_e_a_prova() {
        let item = ItemDaLista { pronto_quando: "o teste passa".into(), estado: EstadoDoItem::Feito, prova: "cargo test".into(), conferido: true, ..ItemDaLista::novo("Testes") };
        assert_eq!(dica_do_item(&item).unwrap(), "Pronto quando: o teste passa\nProva: cargo test\nConferido por outro agente");
        assert_eq!(dica_do_item(&ItemDaLista::novo("Página")), None);
        let voltou = ItemDaLista { motivo: "falta o rodapé".into(), ..ItemDaLista::novo("Página") };
        assert_eq!(dica_do_item(&voltou).unwrap(), "Voltou da conferência: falta o rodapé");
    }

    #[test]
    fn o_indice_diz_o_que_esta_mais_perto_do_limite() {
        assert_eq!(tamanho_do_indice(&Saude { linhas: 160, bytes: 22_184, ..Saude::default() }), "22 de 25 KB");
        assert_eq!(tamanho_do_indice(&Saude { linhas: 190, bytes: 9_000, ..Saude::default() }), "190 de 200 linhas");
    }
}
