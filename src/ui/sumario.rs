//! "Sumário", nos Detalhes: o sumário da conversa, com uma linha por mensagem sua (a hora e
//! o começo do texto) e, embaixo, o que o turno fez ("3 editados · 12 comandos", a conta de
//! `falas.rs`). O clique rola a conversa até a mensagem, trazendo antes as anteriores se ela está
//! fora das que o painel desenha, e a realça por um instante. A mensagem que está sendo lida
//! fica marcada no sumário enquanto a conversa rola.
//!
//! Tudo sai dos itens do chat, na hora. O que veio do histórico de uma conversa trazida do Claude
//! Code (que não está nos itens) fica de fora.

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{
    Janela,
    mensagens::{AlvoDeAbertura, Ancora},
};
use crate::{
    modelo::{Chat, Item},
    tema::{Cores, FONTE_MONO, esp, linear, r, raio},
};

/// Até quantas letras do começo da mensagem a linha guarda (a tela mostra duas linhas dela).
const MAX_DO_COMECO: usize = 160;

/// Uma mensagem conta como "à vista" quando começa até aqui abaixo do alto da conversa: a que o
/// sumário acabou de trazer para o alto (com o respiro dela) já é a marcada.
const FOLGA_DA_VISTA: Pixels = px(120.);

/// Quanto a mensagem fica abaixo do alto da conversa depois do clique: o lugar da faixa da
/// mensagem presa (a anterior gruda lá) e um respiro.
const RESPIRO_DO_ALTO: Pixels = px(84.);

/// Por quanto tempo a mensagem fica realçada depois do clique.
const REALCE: Duration = Duration::from_millis(1600);

/// Quantos itens antes da mensagem clicada o painel também desenha.
const ITENS_ANTES: usize = 6;

/// A altura da lista do sumário (a 100%): passando disso, ela rola por dentro.
const ALTURA_DA_LISTA: f32 = 232.;

/// Uma linha do sumário: a mensagem sua (o índice do item), quando foi, o começo do texto e o que
/// o turno dela fez.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct LinhaDoSumario {
    pub item: usize,
    /// Unix, em segundos; 0 nas conversas de antes da hora nas mensagens.
    pub em: u64,
    pub texto: String,
    /// "3 editados · 12 comandos"; vazio quando o turno só respondeu.
    pub fez: String,
}

/// A linha casa com o `termo` (já normalizado): no texto inteiro da mensagem, e não só no começo
/// que a linha mostra; a de só anexos, no "N anexos".
fn linha_tem(chat: &Chat, linha: &LinhaDoSumario, termo: &str) -> bool {
    let texto = match chat.itens.get(linha.item) {
        Some(Item::Usuario { texto, .. }) if !texto.trim().is_empty() => texto.as_str(),
        _ => linha.texto.as_str(),
    };
    super::acentos::normalizar(texto).contains(termo)
}

/// O começo de uma mensagem numa linha: as primeiras linhas com texto, juntas, em até 160 letras.
fn comeco(texto: &str) -> String {
    let junto = texto.lines().map(str::trim).filter(|l| !l.is_empty()).take(3).collect::<Vec<_>>().join(" ");
    if junto.chars().count() > MAX_DO_COMECO {
        format!("{}…", junto.chars().take(MAX_DO_COMECO - 1).collect::<String>().trim_end())
    } else {
        junto
    }
}

/// As linhas do sumário: uma por mensagem sua com texto (a que só tem anexos diz quantos são).
pub(super) fn linhas_do_sumario(itens: &[Item]) -> Vec<LinhaDoSumario> {
    let suas: Vec<usize> = itens.iter().enumerate().filter(|(_, i)| matches!(i, Item::Usuario { .. })).map(|(k, _)| k).collect();
    suas.iter()
        .enumerate()
        .filter_map(|(n, &item)| {
            let Item::Usuario { texto, anexos, em, .. } = &itens[item] else { return None };
            let texto = match (comeco(texto), anexos.len()) {
                (t, 0) if t.is_empty() => return None,
                (t, n) if t.is_empty() => super::componentes::contagem(n, &tr!("anexo"), &tr!("anexos")),
                (t, _) => t,
            };
            // O turno vai até a sua mensagem seguinte: a conta é a das chamadas desse pedaço.
            let fim = suas.get(n + 1).copied().unwrap_or(itens.len());
            Some(LinhaDoSumario { item, em: *em, texto, fez: super::falas::o_que_o_turno_fez(&itens[..fim]) })
        })
        .collect()
}

/// A sua mensagem que está sendo lida: entre as desenhadas (`posicoes`: o índice do item, o alto
/// e o pé de cada bloco, a partir do alto da lista), a última que começa até a folga abaixo do
/// `topo` da vista; com o topo antes de todas, a primeira.
pub(super) fn mensagem_a_vista(posicoes: &[(usize, Pixels, Pixels)], sua: impl Fn(usize) -> bool, topo: Pixels) -> Option<usize> {
    let mut suas = posicoes.iter().filter(|(item, ..)| sua(*item));
    let primeira = suas.next()?;
    let lida = std::iter::once(primeira).chain(suas).take_while(|(_, alto, _)| *alto <= topo + FOLGA_DA_VISTA).last();
    Some(lida.unwrap_or(primeira).0)
}

/// A sua mensagem vizinha de `a_vista` (o índice do item), entre as `suas` (os índices de todas as
/// mensagens suas, em ordem): `passo` -1 é a anterior, 1 é a seguinte; `None` na ponta.
pub(super) fn mensagem_vizinha(suas: &[usize], a_vista: usize, passo: i32) -> Option<usize> {
    if passo < 0 {
        suas.iter().rev().find(|i| **i < a_vista).copied()
    } else {
        suas.iter().find(|i| **i > a_vista).copied()
    }
}

/// O deslocamento da rolagem depois de uma página (PgUp/PgDn): quase uma tela, para sobrar um
/// pedaço da anterior à vista, sem passar das pontas. O deslocamento é negativo quando desce;
/// `maximo` é o quanto o conteúdo rola; `direcao` -1 sobe, 1 desce.
pub(super) fn offset_da_pagina(offset_y: Pixels, altura: Pixels, maximo: Pixels, direcao: i32) -> Pixels {
    let pagina = altura * 0.9;
    let novo = if direcao < 0 { offset_y + pagina } else { offset_y - pagina };
    novo.clamp(-maximo.max(px(0.)), px(0.))
}

/// Quantos itens o painel precisa desenhar (os últimos) para o item `item` estar entre eles, com
/// alguns antes dele (a mensagem não fica colada no alto da lista).
fn mostrar_ate(itens: usize, item: usize, mostrar: usize) -> usize {
    mostrar.max(itens.saturating_sub(item) + ITENS_ANTES)
}

/// O que o sumário guarda entre um desenho e outro.
#[derive(Default)]
pub(super) struct Sumario {
    /// A mensagem marcada no último desenho (o chat e o item): a rolagem só avisa a janela quando
    /// ela muda.
    a_vista: Option<(String, usize)>,
    /// O sumário foi desenhado no último desenho da Janela (os Detalhes estão à vista): sem isso a
    /// rolagem não tem marca nenhuma a mudar.
    pub(super) desenhado: bool,
    /// A mensagem para a qual o clique levou, realçada até a hora guardada.
    realce: Option<(String, usize, Instant)>,
    rolagem: ScrollHandle,
    /// O chat que a lista mostrou por último e quantos desenhos ela ainda desce até a última linha:
    /// ao trocar de chat ela abre no fim, nas mensagens mais novas (dono, 26/11/2026: "tá focando
    /// em cima e não sempre no último"). Alguns desenhos seguidos, porque no primeiro as linhas
    /// ainda não foram medidas.
    descer: (Option<String>, u8),
    /// As linhas do último desenho, com o chat e o número de itens dele: a conversa que não
    /// cresceu não refaz a conta a cada quadro.
    linhas: Option<(String, usize, Rc<Vec<LinhaDoSumario>>)>,
}

impl Janela {
    /// O painel que mostra o chat: o ativo, se é ele; senão, o primeiro que o tem à vista.
    fn painel_do_sumario(&self, chat: &str) -> Option<usize> {
        let mostra = |ix: &usize| self.paineis[*ix].chat.as_deref() == Some(chat);
        Some(self.ativo).filter(|ix| *ix < self.paineis.len()).filter(mostra).or_else(|| (0..self.paineis.len()).find(mostra))
    }

    /// A mensagem do chat que está sendo lida no painel dele, pelas posições do último desenho.
    fn a_vista_no_painel(&self, chat: &Chat) -> Option<usize> {
        let p = &self.paineis[self.painel_do_sumario(&chat.id)?];
        // Com a conversa no fim (acompanhando o que chega), a marca é a sua última mensagem, e a
        // lista desce até ela. Pela posição, a marcada era a última que começa no alto da vista,
        // quase sempre uma de antes (dono, 26/11/2026: "tá focando em cima e não sempre no último").
        let no_fim = p.seguindo || -p.rolagem.offset().y >= p.rolagem.max_offset().y - px(2.);
        if no_fim {
            return chat.itens.iter().rposition(|i| matches!(i, Item::Usuario { .. }));
        }
        let topo = -p.rolagem.offset().y;
        mensagem_a_vista(&p.posicoes.borrow(), |i| matches!(chat.itens.get(i), Some(Item::Usuario { .. })), topo)
    }

    /// A conversa de um painel rolou: se a mensagem lida passou a ser outra, a janela redesenha
    /// (o sumário muda a marca). Só com os Detalhes do mesmo chat, e só com o sumário na tela: com
    /// a direita fechada a marca guardada nunca era atualizada, e cada passo da roda no painel
    /// ativo redesenhava a janela inteira (visto em 23/11/2026).
    pub(super) fn acompanhar_sumario(&mut self, painel_id: u64, cx: &mut Context<Self>) {
        if !self.sumario.desenhado {
            return;
        }
        let Some(chat_id) = self.paineis.iter().find(|p| p.id == painel_id).and_then(|p| p.chat.clone()) else { return };
        if self.selecionado.as_deref() != Some(chat_id.as_str()) {
            return;
        }
        let Some(motor) = self.motor.clone() else { return };
        let a_vista = motor.read(cx).chat(&chat_id).and_then(|chat| self.a_vista_no_painel(chat)).map(|item| (chat_id, item));
        if self.sumario.a_vista != a_vista {
            cx.notify();
        }
    }

    /// Alt+↑ e Alt+↓: pula para a sua mensagem anterior ou seguinte do painel ativo, como o clique
    /// no sumário (rola até ela e a realça). Depois da última, o Alt+↓ vai ao fim da conversa.
    pub(super) fn pular_mensagem(&mut self, passo: i32, cx: &mut Context<Self>) {
        let Some(painel_id) = self.paineis.get(self.ativo).filter(|_| !self.tela_na_frente()).map(|p| p.id) else { return };
        let Some(chat_id) = self.paineis[self.ativo].chat.clone() else { return };
        let Some(motor) = self.motor.clone() else { return };
        let (suas, base) = {
            let Some(chat) = motor.read(cx).chat(&chat_id) else { return };
            let suas: Vec<usize> =
                chat.itens.iter().enumerate().filter(|(_, i)| matches!(i, Item::Usuario { .. })).map(|(k, _)| k).collect();
            // O último pulo ainda realçado vale como ponto de partida: a tecla repetida não espera
            // o painel desenhar o salto anterior.
            let pulo = self.sumario.realce.as_ref().filter(|(c, _, ate)| *c == chat_id && *ate > Instant::now()).map(|(_, i, _)| *i);
            (suas, pulo.or_else(|| self.a_vista_no_painel(chat)))
        };
        let alvo = match base {
            Some(base) => mensagem_vizinha(&suas, base, passo),
            // Nada medido ainda: o Alt+↑ começa pela última e o Alt+↓ não tem para onde ir.
            None if passo < 0 => suas.last().copied(),
            None => None,
        };
        match alvo {
            Some(item) => self.ir_a_mensagem_do_sumario(&chat_id, item, cx),
            None if passo > 0 && !suas.is_empty() => self.ir_para_o_fim(painel_id, cx),
            None => {}
        }
    }

    /// PgUp e PgDn: rola a conversa do painel ativo uma página.
    pub(super) fn rolar_pagina(&mut self, direcao: i32, cx: &mut Context<Self>) {
        let Some(p) = self.paineis.get(self.ativo).filter(|_| !self.tela_na_frente()) else { return };
        let altura = p.rolagem.bounds().size.height;
        let novo = offset_da_pagina(p.rolagem.offset().y, altura, p.rolagem.max_offset().y, direcao);
        p.rolagem.set_offset(point(px(0.), novo));
        self.acompanhar_rolagem(cx);
        cx.notify();
    }

    /// O clique numa linha do sumário: o painel passa a desenhar até a mensagem, rola até ela e a
    /// realça por um instante.
    fn ir_a_mensagem_do_sumario(&mut self, chat: &str, item: usize, cx: &mut Context<Self>) {
        let Some(ix) = self.painel_do_sumario(chat) else { return };
        let itens = self.motor.as_ref().and_then(|m| m.read(cx).chat(chat).map(|c| c.itens.len())).unwrap_or(0);
        let p = &mut self.paineis[ix];
        p.mostrar = mostrar_ate(itens, item, p.mostrar);
        // A abertura na âncora faz o resto no próximo desenho, já com os blocos medidos: põe o
        // item no alto, abaixo do lugar da mensagem presa.
        // A primeira da conversa não tem o que mostrar acima dela.
        let desloc = if item == 0 { px(0.) } else { -RESPIRO_DO_ALTO };
        p.alvo = Some(AlvoDeAbertura::Ancora(Ancora { item, desloc }));
        p.seguindo = false;
        let painel_id = p.id;
        self.sumario.realce = Some((chat.to_string(), item, Instant::now() + REALCE));
        cx.spawn(async move |janela, cx| {
            cx.background_executor().timer(REALCE).await;
            let _ = janela.update(cx, |this, cx| {
                if this.sumario.realce.as_ref().is_some_and(|(_, _, ate)| *ate <= Instant::now()) {
                    this.sumario.realce = None;
                    this.avisar_vista(painel_id, cx);
                }
            });
        })
        .detach();
        self.avisar_vista(painel_id, cx);
        cx.notify();
    }

    /// O bloco da mensagem para a qual o sumário acabou de levar ganha o realce por cima, que
    /// some sozinho (chamado ao montar cada bloco da conversa).
    pub(super) fn com_realce_do_sumario(&self, caixa: Div, chat: &str, indice: Option<usize>) -> Div {
        let realcado = self
            .sumario
            .realce
            .as_ref()
            .is_some_and(|(c, item, ate)| c == chat && Some(*item) == indice && *ate > Instant::now());
        if !realcado {
            return caixa;
        }
        caixa.relative().child(
            div()
                .absolute()
                .top(-esp::E4)
                .bottom(-esp::E4)
                .left(-esp::E8)
                .right(-esp::E8)
                .rounded(raio::CARTAO)
                .border_1()
                .border_color(Cores::destaque_borda())
                .bg(Cores::destaque().opacity(0.10)),
        )
    }

    /// A seção "Sumário" dos Detalhes. Nada com menos de duas mensagens suas: não há para
    /// onde ir.
    pub(super) fn secao_do_sumario(&mut self, chat: &Chat, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        let linhas = match &self.sumario.linhas {
            Some((de, itens, linhas)) if *de == chat.id && *itens == chat.itens.len() => linhas.clone(),
            _ => {
                let linhas = Rc::new(linhas_do_sumario(&chat.itens));
                self.sumario.linhas = Some((chat.id.clone(), chat.itens.len(), linhas.clone()));
                linhas
            }
        };
        if linhas.len() < 2 {
            return None;
        }
        self.sumario.desenhado = true;
        let a_vista = self.a_vista_no_painel(chat);
        // A busca da lupa (dono, 26/11/2026): fica só o que tem o termo no texto inteiro da
        // mensagem, sem caixa e sem acento.
        let termo = super::acentos::normalizar(&self.busca_sumario.read(cx).value());
        let total = linhas.len();
        let linhas: Vec<&LinhaDoSumario> = linhas.iter().filter(|l| termo.is_empty() || linha_tem(chat, l, &termo)).collect();
        // O dia entra como um título pequeno onde ele muda, quando a conversa não é só de hoje.
        let horas: Vec<u64> = linhas.iter().map(|l| l.em).collect();
        let dias = super::mensagens::separadores_de_data(&horas, crate::modelo::agora());
        let com_dias = dias.len() > 1 || dias.first().is_some_and(|(_, dia)| dia != "Hoje");
        let mut filhos: Vec<AnyElement> = Vec::with_capacity(linhas.len() + dias.len());
        // Onde a linha marcada ficou entre os filhos (os títulos de dia também contam).
        let mut filho_da_marcada = None;
        for (n, linha) in linhas.iter().enumerate() {
            if com_dias && let Some((_, dia)) = dias.iter().find(|(posicao, _)| *posicao == n) {
                filhos.push(
                    div().flex_none().px(esp::E8).pt(esp::E6).text_size(r(11.)).text_color(Cores::apagado()).child(dia.clone()).into_any_element(),
                );
            }
            let lida = a_vista == Some(linha.item);
            if lida {
                filho_da_marcada = Some(filhos.len());
            }
            let quando = if linha.em == 0 { String::new() } else { crate::modelo::hora_local(linha.em) };
            let (chat_id, item) = (chat.id.clone(), linha.item);
            // A mensagem em 12,5, em até duas linhas, com a largura toda; embaixo, o que o turno
            // fez à esquerda e a hora, em mono, no canto de baixo à direita (dono, 26/11/2026:
            // "fazer a hora ficar no canto inferior direito pra caber mais o resto"; era uma
            // coluna de 36 à esquerda). A que está à vista na conversa na cor cheia do escolhido.
            let filho = div()
                .id(("linha-do-sumario", n))
                .relative()
                .flex()
                .flex_col()
                .flex_none()
                .px(esp::E8)
                .py(linear::CAIXA_BAIXO)
                .rounded(raio::CONTROLE)
                .cursor_pointer()
                .text_size(r(12.5))
                .line_height(r(16.))
                .font_weight(FontWeight::MEDIUM)
                .when(lida, |s| s.bg(Cores::selecao()))
                .when(!lida, |s| s.hover(|s| s.bg(Cores::hover())))
                .child(div().line_clamp(2).text_ellipsis().text_color(if lida { Cores::forte() } else { Cores::texto_da_fala() }).child(linha.texto.clone()))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(linear::PASSO_VAO)
                        .text_size(r(11.))
                        .text_color(Cores::tenue())
                        .child(div().flex_1().min_w_0().truncate().child(linha.fez.clone()))
                        .child(
                            div()
                                .flex_none()
                                .font_family(FONTE_MONO)
                                .text_color(if lida { Cores::texto() } else { Cores::tenue() })
                                .child(quando),
                        ),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.ir_a_mensagem_do_sumario(&chat_id, item, cx)));
            filhos.push(filho.into_any_element());
        }
        if self.sumario.descer.0.as_deref() != Some(chat.id.as_str()) {
            self.sumario.descer = (Some(chat.id.clone()), 3);
        }
        if self.sumario.descer.1 > 0 && !filhos.is_empty() {
            self.sumario.descer.1 -= 1;
            self.sumario.rolagem.scroll_to_item(filhos.len() - 1);
        }
        let marcada = a_vista.map(|item| (chat.id.clone(), item));
        if self.sumario.a_vista != marcada {
            // A marca mudou: a lista do sumário rola até a linha dela.
            if let Some(filho) = filho_da_marcada {
                self.sumario.rolagem.scroll_to_item(filho);
            }
            self.sumario.a_vista = marcada;
        }
        let contagem = if termo.is_empty() { total.to_string() } else { tr!("{feitos} de {total}", feitos = linhas.len(), total = total).to_string() };
        let vazio = linhas.is_empty().then(|| {
            div()
                .px(esp::E8)
                .py(esp::E4)
                .text_size(r(12.5))
                .text_color(Cores::tenue())
                .child(tr!("Nenhuma mensagem com “{termo}”", termo = self.busca_sumario.read(cx).value().trim()))
        });
        // A lista rola por dentro e a rolagem fica nela: no GPUI a roda vai a todo rolável embaixo
        // do ponteiro, e o painel dos Detalhes rolava junto com ela (dono, 26/11/2026: "melhora a
        // rolagem disso").
        let lista = div()
            .id("lista-do-sumario-contida")
            .relative()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .id("lista-do-sumario")
                    .max_h(r(ALTURA_DA_LISTA))
                    .overflow_y_scroll()
                    .track_scroll(&self.sumario.rolagem)
                    .flex()
                    .flex_col()
                    .gap(linear::GRUPO_LINHAS)
                    .children(filhos)
                    .children(vazio)
                    .vertical_scrollbar(&self.sumario.rolagem),
            );
        let busca = div()
            .flex_none()
            .mb(esp::E4)
            .on_action(cx.listener(|this, _: &gpui_kit::component::input::Escape, window, cx| {
                if this.busca_sumario.read(cx).value().is_empty() {
                    this.focar_composer(window, cx);
                } else {
                    this.busca_sumario.update(cx, |b, cx| b.set_value("", window, cx));
                }
            }))
            .child(super::componentes::campo_de_busca_pequeno("busca-do-sumario", &self.busca_sumario, window, cx));
        Some(super::este_chat::grupo_da_direita(
            tr!("Sumário"),
            Some(contagem),
            None,
            vec![busca.into_any_element(), lista.into_any_element()],
        ))
    }
}

#[cfg(test)]
mod testes {
    // Sem `use super::*`: ele traria o `test` do gpui, e o #[test] viraria recursão.
    use gpui_kit::px;

    use super::{LinhaDoSumario, comeco, linhas_do_sumario, mensagem_a_vista, mensagem_vizinha, mostrar_ate, offset_da_pagina};
    use crate::modelo::Item;

    fn usuario(texto: &str, em: u64) -> Item {
        Item::Usuario { texto: texto.into(), anexos: Vec::new(), ultrathink: false, ultracode: false, em, marca: None }
    }

    fn ferramenta(nome: &str, arquivo: Option<&str>) -> Item {
        Item::Ferramenta {
            id: "f".into(),
            nome: nome.into(),
            resumo: String::new(),
            resultado: Some("ok".into()),
            erro: false,
            em: 0,
            detalhe: None,
            arquivo: arquivo.map(str::to_string),
            sub: None,
            mudanca: None,
            imagens: Vec::new(),
            durou: 0,
        }
    }

    #[test]
    fn uma_linha_por_mensagem_sua_com_o_que_o_turno_fez() {
        let itens = vec![
            usuario("arruma o frete\n\ne roda os testes", 100),
            ferramenta("Edit", Some("src/frete.rs")),
            ferramenta("Edit", Some("src/cep.rs")),
            ferramenta("Bash", None),
            Item::Assistente { texto: "Pronto.".into(), em: 110 },
            usuario("   ", 120),
            usuario("e o deploy?", 130),
            Item::Assistente { texto: "Ainda não.".into(), em: 131 },
            Item::Usuario { texto: String::new(), anexos: vec!["/tmp/a.png".into(), "/tmp/b.png".into()], ultrathink: false, ultracode: false, em: 140, marca: None },
            ferramenta("Bash", None),
        ];
        let linhas = linhas_do_sumario(&itens);
        let linha = |item: usize, em: u64, texto: &str, fez: &str| LinhaDoSumario { item, em, texto: texto.into(), fez: fez.into() };
        assert_eq!(
            linhas,
            [
                // O que o turno fez é só o do turno dela, não o do seguinte.
                linha(0, 100, "arruma o frete e roda os testes", "2 editados · 1 comando"),
                // A mensagem vazia não entra; a que só respondeu não diz nada embaixo.
                linha(6, 130, "e o deploy?", ""),
                linha(8, 140, "2 anexos", "1 comando"),
            ]
        );
        assert!(linhas_do_sumario(&[]).is_empty());
        let longa = "palavra ".repeat(60);
        assert!(comeco(&longa).chars().count() <= 160);
        assert!(comeco(&longa).ends_with('…'));
    }

    #[test]
    fn a_mensagem_a_vista_acompanha_a_rolagem() {
        // Blocos: a mensagem 0, a resposta dela (1), a mensagem 5, a resposta (6), a mensagem 9.
        let posicoes = [(0, px(12.), px(60.)), (1, px(92.), px(900.)), (5, px(932.), px(980.)), (6, px(1012.), px(2000.)), (9, px(2032.), px(2080.))];
        let sua = |i: usize| matches!(i, 0 | 5 | 9);
        let a_vista = |topo: f32| mensagem_a_vista(&posicoes, sua, px(topo));
        assert_eq!(a_vista(0.), Some(0));
        // Lendo a resposta da primeira, ainda é ela; a segunda passa a valer quando chega perto do alto.
        assert_eq!(a_vista(500.), Some(0));
        assert_eq!(a_vista(811.), Some(0));
        assert_eq!(a_vista(812.), Some(5));
        // Logo depois do clique (a mensagem a 84 do alto), é a clicada.
        assert_eq!(a_vista(932. - 84.), Some(5));
        assert_eq!(a_vista(1500.), Some(5));
        assert_eq!(a_vista(3000.), Some(9));
        // As primeiras não estão desenhadas: a primeira desenhada é a que vale no alto.
        assert_eq!(mensagem_a_vista(&posicoes[2..], sua, px(0.)), Some(5));
        assert_eq!(mensagem_a_vista(&posicoes[1..2], sua, px(0.)), None);
        assert_eq!(mensagem_a_vista(&[], sua, px(0.)), None);
    }

    #[test]
    fn o_painel_desenha_ate_a_mensagem_clicada() {
        // 200 itens, 60 desenhados: a primeira mensagem (item 0) pede todos.
        assert!(mostrar_ate(200, 0, 60) >= 200);
        assert_eq!(mostrar_ate(200, 150, 60), 60);
        // Com alguns antes dela, para ela não ficar colada no alto.
        assert_eq!(mostrar_ate(200, 100, 60), 106);
        assert_eq!(mostrar_ate(10, 3, 60), 60);
    }
    #[test]
    fn alt_seta_pula_para_a_mensagem_sua_vizinha() {
        let suas = [0, 5, 9];
        assert_eq!(mensagem_vizinha(&suas, 5, -1), Some(0));
        assert_eq!(mensagem_vizinha(&suas, 5, 1), Some(9));
        // Nas pontas não há para onde ir.
        assert_eq!(mensagem_vizinha(&suas, 0, -1), None);
        assert_eq!(mensagem_vizinha(&suas, 9, 1), None);
        // Sem mensagem sua, nada.
        assert_eq!(mensagem_vizinha(&[], 0, 1), None);
    }

    #[test]
    fn pagina_rola_quase_uma_tela_e_para_nas_pontas() {
        // Tela de 500, conteúdo que rola até 2000. O offset é negativo quando desce.
        let (altura, maximo) = (px(500.), px(2000.));
        let desce = |y: f32| offset_da_pagina(px(y), altura, maximo, 1).as_f32();
        let sobe = |y: f32| offset_da_pagina(px(y), altura, maximo, -1).as_f32();
        // Uma página é um pouco menos que a tela: sobra um pedaço da anterior para se situar.
        assert_eq!(desce(0.), -450.);
        assert_eq!(sobe(-1000.), -550.);
        // No fim e no começo, para.
        assert_eq!(desce(-1900.), -2000.);
        assert_eq!(sobe(-100.), 0.);
        assert_eq!(sobe(0.), 0.);
    }
}
