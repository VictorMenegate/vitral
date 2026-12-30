//! As pílulas de cada painel: o que acontece naquele chat. Os passos do agente e o que o turno
//! mudou ficam na fileira dos controles da caixa de mensagem, ao lado do relógio. O "Até terminar"
//! ligado, as frentes, os comandos que o agente deixou no fundo e os subagentes por estado, que são
//! poucas as conversas que têm, abrem a linha de estado (dentro da moldura, embaixo do campo;
//! `Janela::linha_de_estado`).
//! Referência: as "tracks" do Paseo (23/11/2026); o dono as quis embaixo, na caixa (24/11/2026).

use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{
    Janela,
    componentes::{AnelGirando, CorpoPopover, LarguraPopover, TamanhoBotao, botao_fantasma, contagem, popover, variante_fantasma},
    mapa_agentes::{Estado, agentes_do_chat, e_agente, meta_do_agente, ponto},
    mensagens::{icone_de, linhas_da_edicao_gravada, nome_curto, texto_dos_passos},
    movimento::{self, De},
    orquestra::{self, NaLista, NasFrentes},
};
use crate::{
    modelo::{Chat, Item, agora},
    motor::{EstadoDoPasso, Motor, Passo},
    tema::{Cores, FONTE_MONO, Lucide, Tipo as _, esp, r, raio},
};

/// A altura de uma pílula: a da linha de estado da caixa.
const ALTURA_DA_PILULA: f32 = 22.;

/// O estado de um subagente, ou de uma frente, na pílula.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NaPilula {
    Trabalhando,
    /// Pediu uma permissão e espera a sua resposta.
    EsperandoVoce,
    Falhou,
}

/// O que as pílulas de um chat mostram agora. Tudo vazio: não há pílula.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Pilulas {
    /// O "Até terminar" ligado nesta conversa.
    pub lista: Option<NaLista>,
    /// As conversas que fazem partes do trabalho desta.
    pub frentes: Option<NasFrentes>,
    /// Os comandos que o agente deixou rodando no fundo: o id da tarefa e a descrição.
    pub comandos: Vec<(String, String)>,
    /// Os subagentes do turno por estado, na ordem: trabalhando, esperando você, falhou. Só os
    /// estados que têm alguém.
    pub agentes: Vec<(NaPilula, usize)>,
    /// Os passos do agente: quantos feitos e quantos ao todo.
    pub passos: Option<(usize, usize)>,
    /// O que o turno mudou: quantos arquivos, as linhas que entraram e as que saíram.
    pub mudancas: Option<(usize, usize, usize)>,
}

impl Pilulas {
    /// Nada a mostrar.
    #[cfg(test)]
    pub fn vazia(&self) -> bool {
        *self == Self::default()
    }
}

/// As pílulas de um chat. `rodando`: há um turno em andamento; `comandos`: o que o motor diz que
/// está no fundo; `esperando`: as chamadas dos subagentes com pedido de permissão pendente;
/// `passos`: a lista do agente; `itens`: a conversa. Roda a cada desenho da casca de cada painel:
/// só conta, sem copiar nada da conversa.
pub(super) fn montar(rodando: bool, comandos: &[(String, String)], esperando: &[String], passos: &[Passo], itens: &[Item], _agora: u64) -> Pilulas {
    // O turno: o que veio depois da sua última mensagem (como no `mudancas_do_chat`).
    let turno = itens.iter().rposition(|i| matches!(i, Item::Usuario { .. })).unwrap_or(0);
    let mut agentes = Vec::new();
    if rodando {
        // Quem trabalha: a chamada sem resultado e sem aviso depois dela (o turno que para ou
        // falha deixa um aviso), como no `agentes_do_chat`. O que falhou só conta neste turno.
        let ultimo_aviso = itens.iter().rposition(Item::aviso_que_fecha);
        let marco = inicio_do_turno(itens);
        let (mut trabalham, mut esperam, mut falharam) = (0, 0, 0);
        for (posicao, item) in itens.iter().enumerate().filter(|(_, item)| e_agente(item)) {
            let Item::Ferramenta { id, resultado, erro, .. } = item else {
                continue;
            };
            match resultado {
                None if ultimo_aviso.is_some_and(|aviso| aviso > posicao) => {}
                None if esperando.contains(id) => esperam += 1,
                None => trabalham += 1,
                Some(_) if *erro && posicao >= marco => falharam += 1,
                Some(_) => {}
            }
        }
        let por_estado = [(NaPilula::Trabalhando, trabalham), (NaPilula::EsperandoVoce, esperam), (NaPilula::Falhou, falharam)];
        agentes.extend(por_estado.into_iter().filter(|(_, n)| *n > 0));
    }
    // O que o turno editou: cada arquivo uma vez, e as linhas de todas as edições dele.
    let mut arquivos: Vec<&str> = Vec::new();
    let (mut entram, mut saem) = (0, 0);
    for item in itens.iter().skip(turno + 1) {
        let Item::Ferramenta { nome, arquivo, resumo, erro: false, .. } = item else {
            continue;
        };
        if !matches!(nome_curto(nome), "Edit" | "MultiEdit" | "Write" | "NotebookEdit") {
            continue;
        }
        let caminho = arquivo.as_deref().unwrap_or(resumo);
        if !arquivos.contains(&caminho) {
            arquivos.push(caminho);
        }
        let (mais, menos) = linhas_da_edicao_gravada(item).unwrap_or((0, 0));
        (entram, saem) = (entram + mais, saem + menos);
    }
    let feitos = passos.iter().filter(|p| p.estado == EstadoDoPasso::Feito).count();
    Pilulas {
        // Não saem da conversa: quem as sabe é o motor (`pilulas_do_chat`).
        lista: None,
        frentes: None,
        comandos: comandos.to_vec(),
        agentes,
        passos: (rodando && !passos.is_empty()).then_some((feitos, passos.len())),
        mudancas: (!arquivos.is_empty()).then_some((arquivos.len(), entram, saem)),
    }
}

/// Onde o turno de agora começa: depois da sua última mensagem ou da última entrega (de outro
/// chat, ou do Vitral pedindo a revisão da memória). Zero sem nenhuma.
fn inicio_do_turno(itens: &[Item]) -> usize {
    itens.iter().rposition(|i| matches!(i, Item::Usuario { .. } | Item::Entrega { .. })).map_or(0, |i| i + 1)
}

/// As pílulas do chat agora, pelo que o motor sabe. A conversa de um subagente, que é só para
/// ler, não tem linha.
pub(super) fn pilulas_do_chat(motor: &Motor, chat: &Chat) -> Pilulas {
    if crate::motor::subconversa::partes_do_id(&chat.id).is_some() {
        return Pilulas::default();
    }
    let rodando = motor.execucao(&chat.id).rodando();
    let esperando = if rodando { motor.subagentes_esperando(&chat.id) } else { Vec::new() };
    Pilulas {
        lista: orquestra::na_lista(motor, &chat.id),
        frentes: orquestra::nas_frentes(motor, &chat.id),
        ..montar(rodando, motor.comandos_no_fundo(&chat.id), &esperando, motor.passos(&chat.id), &chat.itens, agora())
    }
}

/// A linha de baixo de um subagente na lista da pílula: o que ele faz agora, com as mesmas
/// palavras da linha dele na conversa; depois de terminar, quanto levou e quanto usou.
fn meta_na_lista(a: &super::mapa_agentes::Agente) -> String {
    match a.estado {
        Estado::Rodando => super::mensagens::no_fundo::acao_ao_vivo(&a.atividade),
        _ => meta_do_agente(a),
    }
}

/// "2 comandos no fundo"; no painel estreito, só o número (o ícone diz o resto).
pub(super) fn rotulo_dos_comandos(n: usize, curto: bool) -> String {
    if curto { n.to_string() } else { contagem(n, &tr!("comando no fundo"), &tr!("comandos no fundo")) }
}

/// O que um estado diz na pílula: "2 trabalhando"; no painel estreito, só o número.
fn rotulo_do_estado(estado: NaPilula, n: usize, curto: bool) -> String {
    if curto {
        return n.to_string();
    }
    match estado {
        NaPilula::Trabalhando => tr!("{n} trabalhando", n = n).to_string(),
        NaPilula::EsperandoVoce => tr!("{n} esperando você", n = n).to_string(),
        NaPilula::Falhou if n == 1 => tr!("1 falhou").to_string(),
        NaPilula::Falhou => tr!("{n} falharam", n = n).to_string(),
    }
}

/// "2 trabalhando · 1 esperando você"; no painel estreito, só os números (a marca de cada estado
/// diz o resto).
pub(super) fn rotulo_dos_agentes(agentes: &[(NaPilula, usize)], curto: bool) -> String {
    agentes.iter().map(|(estado, n)| rotulo_do_estado(*estado, *n, curto)).collect::<Vec<_>>().join(" · ")
}

/// "3/5".
pub(super) fn rotulo_dos_passos((feitos, total): (usize, usize)) -> String {
    format!("{feitos}/{total}")
}

/// "+40 −12" (o lado zerado não aparece; sem linha contada, "2 arquivos").
pub(super) fn rotulo_das_mudancas((arquivos, entram, saem): (usize, usize, usize)) -> String {
    let linhas: Vec<String> = [(entram, '+'), (saem, '−')].into_iter().filter(|(n, _)| *n > 0).map(|(n, sinal)| format!("{sinal}{n}")).collect();
    if linhas.is_empty() { contagem(arquivos, &tr!("arquivo"), &tr!("arquivos")) } else { linhas.join(" ") }
}

/// As pílulas que abrem a linha de estado, na ordem em que ela as desenha: o "Até terminar", as
/// frentes, os comandos no fundo e os subagentes, que têm o que parar ou abrir.
pub(super) fn na_linha(pilulas: &Pilulas) -> Vec<&'static str> {
    [
        ("lista", pilulas.lista.is_some()),
        ("frentes", pilulas.frentes.is_some()),
        ("comandos", !pilulas.comandos.is_empty()),
        ("agentes", !pilulas.agentes.is_empty()),
    ]
    .into_iter()
    .filter_map(|(tipo, ha)| ha.then_some(tipo))
    .collect()
}

/// As pílulas da fileira dos controles: os passos (só com o turno rodando) e o que ele mudou. Fora
/// do painel largo cabe uma, e a que diz quanto falta vale mais que a que diz o que já mudou. Numa
/// linha só delas, a caixa ficava 22 px mais alta que a do painel ao lado.
pub(super) fn na_fileira(pilulas: &Pilulas, largo: bool) -> Vec<&'static str> {
    let ha = [("passos", pilulas.passos.is_some()), ("mudancas", pilulas.mudancas.is_some())];
    ha.into_iter().filter_map(|(tipo, ha)| ha.then_some(tipo)).take(if largo { 2 } else { 1 }).collect()
}

/// As larguras das pílulas da fileira (`fileira::Pecas`), em px a 100%: os passos, as mudanças e o
/// "3 arquivos" que elas ganham com sobra. `texto` mede um texto na letra delas (o `metadado`).
pub(super) fn larguras_na_fileira(pilulas: &Pilulas, largo: bool, texto: impl Fn(&str) -> f32) -> (Option<f32>, Option<f32>, Option<f32>) {
    // A folga de 8 de cada lado, o ícone de 12 e o vão de 4 depois dele.
    const CASCA: f32 = 2. * 8. + 12. + 4. + super::fileira::VAO;
    let ha = na_fileira(pilulas, largo);
    let passos = pilulas.passos.filter(|_| ha.contains(&"passos")).map(|p| CASCA + texto(&rotulo_dos_passos(p)));
    let Some((arquivos, entram, saem)) = pilulas.mudancas.filter(|_| ha.contains(&"mudancas")) else {
        return (passos, None, None);
    };
    // "+40 −12": um número de cada lado, com 6 entre eles.
    let linhas: Vec<f32> = [(entram, '+'), (saem, '−')].into_iter().filter(|(n, _)| *n > 0).map(|(n, sinal)| texto(&format!("{sinal}{n}"))).collect();
    if linhas.is_empty() {
        return (passos, Some(CASCA + texto(&arquivos.to_string())), largo.then(|| texto(&contagem(arquivos, &tr!("arquivo"), &tr!("arquivos")))));
    }
    let vao = if linhas.len() > 1 { 6. } else { 0. };
    let mudancas = CASCA + linhas.iter().sum::<f32>() + vao;
    (passos, Some(mudancas), largo.then(|| texto(&contagem(arquivos, &tr!("arquivo"), &tr!("arquivos"))) + 4.))
}

/// A linha de estado da caixa existe por causa das pílulas.
pub(super) fn linha_existe(pilulas: &Pilulas) -> bool {
    !na_linha(pilulas).is_empty()
}

/// Quantas pílulas cabem na linha do painel estreito com a lista e as frentes pelo nome.
const COM_NOME: usize = 2;

/// Uma pílula: o botão baixo e redondo, com a dica. Serve de gatilho de popover.
pub(super) fn pilula(id: impl Into<ElementId>, dica: impl Into<SharedString>, conteudo: impl IntoElement, cx: &App) -> Button {
    Button::new(id)
        .custom(variante_fantasma(cx))
        .h(r(ALTURA_DA_PILULA))
        .px(esp::E8)
        .rounded(raio::de(ALTURA_DA_PILULA))
        .tooltip(dica)
        .child(h_flex().gap(esp::E4).metadado().text_color(Cores::texto()).child(conteudo))
}

/// A marca de um estado na pílula dos subagentes e na das frentes: o anel girando de quem trabalha, o
/// ponto azul-claro de quem espera você e o vermelho de quem falhou.
/// `chave`: a do anel, única na tela (`componentes::vista_viva`).
pub(super) fn marca_do_estado(estado: NaPilula, chave: String) -> AnyElement {
    let ponto = |cor: Hsla| div().flex_none().size(r(7.)).rounded_full().bg(cor).into_any_element();
    match estado {
        NaPilula::Trabalhando => AnelGirando::new(11.).cor(Cores::destaque_texto()).vivo(chave).into_any_element(),
        NaPilula::EsperandoVoce => ponto(Cores::espera()),
        NaPilula::Falhou => ponto(Cores::vermelho()),
    }
}

/// O título de um popover da linha.
pub(super) fn titulo_do_popover(texto: impl Into<SharedString>, conta: Option<String>) -> Div {
    h_flex()
        .gap(esp::E6)
        .child(div().rotulo().text_color(Cores::forte()).child(texto.into()))
        .children(conta.map(|c| div().font_family(FONTE_MONO).metadado().text_color(Cores::apagado()).child(c)))
}

impl Janela {
    /// As pílulas da linha de estado da caixa: um grupo só, que não encolhe. `linha_nova`: a linha
    /// acabou de aparecer (quem entra, nesse quadro, é ela); com a linha já à vista, a pílula que
    /// aparece depois entra sozinha, com fade e 8 px de baixo. `curto`: painel estreito, só ícone e
    /// número.
    pub(super) fn pilulas_da_linha(&self, chat: &str, pilulas: &Pilulas, painel_id: u64, linha_nova: bool, curto: bool, cx: &Context<Self>) -> Option<AnyElement> {
        let tipos = na_linha(pilulas);
        if tipos.is_empty() {
            return None;
        }
        // A lista e as frentes dizem o nome enquanto couber: um placar ao lado do outro não diz qual é qual.
        let sem_nome = curto && tipos.len() > COM_NOME;
        let filhos: Vec<AnyElement> = tipos
            .into_iter()
            .filter_map(|tipo| {
                let pilula = match tipo {
                    "lista" => self.pilula_da_lista(pilulas.lista.as_ref()?, chat, painel_id, sem_nome, cx),
                    "frentes" => self.pilula_das_frentes(pilulas.frentes.as_ref()?, chat, painel_id, sem_nome, cx),
                    "comandos" => self.pilula_dos_comandos(&pilulas.comandos, chat, painel_id, curto, cx),
                    _ => self.pilula_dos_agentes(&pilulas.agentes, chat, painel_id, curto, cx),
                };
                Some(self.pilula_que_entra(tipo, painel_id, linha_nova, De::Baixo, pilula))
            })
            .collect();
        Some(h_flex().flex_none().gap(esp::E6).children(filhos).into_any_element())
    }

    /// As pílulas da fileira dos controles da caixa: os passos e as mudanças que cabem nela
    /// (`fileira::Cabe`), em qualquer momento da conversa, sempre no mesmo lugar.
    pub(super) fn pilulas_da_fileira(
        &self,
        motor: &Motor,
        chat: &Chat,
        painel_id: u64,
        pilulas: &Pilulas,
        cabe: super::fileira::Cabe,
        cx: &Context<Self>,
    ) -> Vec<(&'static str, AnyElement)> {
        // A conversa que acabou de abrir no painel já vem com as pílulas dela, sem fade.
        let abriu = self.paineis.iter().find(|p| p.id == painel_id).is_some_and(|p| p.ja_vistos.borrow_mut().novo("fileira"));
        let passos = pilulas.passos.filter(|_| cabe.passos).map(|p| ("passos", self.pilula_dos_passos(p, motor.passos(&chat.id), &chat.id, painel_id, cx)));
        let mudancas = pilulas.mudancas.filter(|_| cabe.mudancas).map(|m| ("mudancas", self.pilula_das_mudancas(m, painel_id, !cabe.arquivos, cx)));
        [passos, mudancas]
            .into_iter()
            .flatten()
            .map(|(tipo, pilula)| (tipo, self.pilula_que_entra(tipo, painel_id, abriu, De::Parado, pilula)))
            .collect()
    }

    /// A pílula que não estava no desenho anterior aparece com fade (e deslize, na linha dela), menos
    /// quando tudo em volta também acabou de aparecer (`junto`).
    fn pilula_que_entra(&self, tipo: &str, painel_id: u64, junto: bool, de: De, pilula: AnyElement) -> AnyElement {
        let aparece = self.paineis.iter().find(|p| p.id == painel_id).is_some_and(|p| p.ja_vistos.borrow_mut().novo(format!("pilula:{tipo}")));
        let id = SharedString::from(format!("entra-pilula-{tipo}-{painel_id}"));
        movimento::entrada(id, aparece && !junto, de, div().flex_none().child(pilula)).into_any_element()
    }

    /// Os comandos que o agente deixou rodando no fundo: quantos; o clique lista e deixa parar
    /// cada um (o `stop_task` dele) ou todos.
    fn pilula_dos_comandos(&self, comandos: &[(String, String)], chat: &str, painel: u64, curto: bool, cx: &Context<Self>) -> AnyElement {
        let n = comandos.len();
        let dica = tr!("{quantos}\nClique para ver e parar", quantos = contagem(n, &tr!("comando rodando no fundo"), &tr!("comandos rodando no fundo")));
        let gatilho = pilula(
            ("pilula-comandos", painel as usize),
            dica,
            h_flex().gap(esp::E4).child(icone_de(Lucide::Terminal, 12.).text_color(Cores::tenue())).child(rotulo_dos_comandos(n, curto)),
            cx,
        );
        let (motor, chat) = (self.motor.clone(), chat.to_string());
        let lista = popover(("pop-comandos", painel as usize)).anchor(Anchor::BottomLeft).offset(px(8.)).trigger(gatilho).content(move |_, window, cx| {
            let Some(motor) = motor.clone() else {
                return div().into_any_element();
            };
            let comandos = motor.read(cx).comandos_no_fundo(&chat).to_vec();
            let linhas: Vec<AnyElement> = comandos
                .iter()
                .enumerate()
                .map(|(i, (tarefa, descricao))| {
                    let (motor, chat, tarefa) = (motor.clone(), chat.clone(), tarefa.clone());
                    h_flex()
                        .gap(esp::E8)
                        .child(icone_de(Lucide::Terminal, 14.).text_color(Cores::tenue()))
                        .child(div().flex_1().min_w_0().truncate().font_family(FONTE_MONO).metadado().text_color(Cores::codigo()).child(descricao.clone()))
                        .child(
                            botao_fantasma(("parar-comando", i), Some(Lucide::Square.into()), tr!("Parar"), TamanhoBotao::Linha, window, cx)
                                .tooltip(tr!("Parar este comando"))
                                .on_click(move |_, _, cx| motor.update(cx, |m, cx| m.parar_comando_no_fundo(&chat, &tarefa, cx))),
                        )
                        .into_any_element()
                })
                .collect();
            let corpo = CorpoPopover::new(LarguraPopover::P360)
                .child(titulo_do_popover(tr!("Rodando no fundo"), Some(comandos.len().to_string())))
                .child(v_flex().gap(esp::E6).children(linhas));
            if comandos.len() < 2 {
                return corpo.into_any_element();
            }
            let (motor, chat) = (motor.clone(), chat.clone());
            corpo
                .rodape(
                    h_flex().justify_end().child(
                        botao_fantasma("parar-comandos", Some(Lucide::Square.into()), tr!("Parar todos"), TamanhoBotao::Barra, window, cx)
                            .on_click(move |_, _, cx| motor.update(cx, |m, cx| m.parar_comandos_no_fundo(&chat, cx))),
                    ),
                )
                .into_any_element()
        });
        div().flex_none().child(lista).into_any_element()
    }

    /// Os subagentes do turno por estado ("2 trabalhando · 1 esperando você"), cada estado com a
    /// marca dele; o clique lista os subagentes deste turno, e o clique num deles abre a conversa
    /// inteira dele numa aba.
    fn pilula_dos_agentes(&self, agentes: &[(NaPilula, usize)], chat: &str, painel: u64, curto: bool, cx: &Context<Self>) -> AnyElement {
        let dica = tr!("Subagentes desta resposta: {estados}\nClique para ver cada um e abrir a conversa dele", estados = rotulo_dos_agentes(agentes, false));
        let segmentos: Vec<Div> = agentes
            .iter()
            .map(|(estado, n)| h_flex().gap(esp::E4).child(marca_do_estado(*estado, format!("pilula-agentes-{painel}"))).child(rotulo_do_estado(*estado, *n, curto)))
            .collect();
        let gatilho = pilula(("pilula-agentes", painel as usize), dica, h_flex().gap(esp::E8).children(segmentos), cx);
        let (motor, janela, chat) = (self.motor.clone(), cx.entity().downgrade(), chat.to_string());
        let lista = popover(("pop-agentes", painel as usize)).anchor(Anchor::BottomLeft).offset(px(8.)).trigger(gatilho).content(move |_, _, cx| {
            let pop = cx.entity().downgrade();
            let Some(m) = motor.as_ref().map(|m| m.read(cx)) else {
                return div().into_any_element();
            };
            let Some(c) = m.chat(&chat) else {
                return div().into_any_element();
            };
            let esperando = m.subagentes_esperando(&chat);
            // Só os deste turno (e quem ainda trabalha, se uma mensagem sua entrou no meio dele):
            // o mapa dos agentes, no menu da conversa, tem todos.
            let marco = inicio_do_turno(&c.itens);
            let de_antes = c.itens[..marco].iter().filter(|item| e_agente(item)).count();
            let do_turno: Vec<_> = agentes_do_chat(&c.itens, m.execucao(&chat).rodando(), agora())
                .into_iter()
                .enumerate()
                .filter(|(i, a)| *i >= de_antes || a.estado == Estado::Rodando)
                .map(|(_, a)| a)
                .collect();
            let linhas: Vec<AnyElement> = do_turno
                .iter()
                .enumerate()
                .map(|(i, a)| {
                    let espera = a.estado == Estado::Rodando && esperando.contains(&a.id);
                    let (meta, cor) = if espera { (tr!("Esperando a sua resposta").to_string(), Cores::espera()) } else { (meta_na_lista(a), Cores::tenue()) };
                    let (janela, pop, chat, chamada) = (janela.clone(), pop.clone(), chat.clone(), a.id.clone());
                    h_flex()
                        .id(("agente-do-turno", i))
                        .gap(esp::E8)
                        .px(esp::E8)
                        .py(esp::E6)
                        .mx(r(-8.))
                        .rounded(raio::CONTROLE)
                        .cursor_pointer()
                        .hover(|s| s.bg(Cores::hover()))
                        .child(ponto(a.estado))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(div().truncate().corpo_ui().text_color(Cores::forte()).child(a.titulo.clone()))
                                .child(div().truncate().metadado().text_color(cor).child(meta)),
                        )
                        .child(icone_de(Lucide::ChevronRight, 14.).text_color(Cores::apagado()))
                        .on_click(move |_, window, cx| {
                            if let Some(pop) = pop.upgrade() {
                                pop.update(cx, |p, cx| p.dismiss(window, cx));
                            }
                            let _ = janela.update(cx, |this, cx| this.abrir_subagente(painel, chat.clone(), chamada.clone(), window, cx));
                        })
                        .into_any_element()
                })
                .collect();
            CorpoPopover::new(LarguraPopover::P360)
                .child(titulo_do_popover(tr!("Subagentes desta resposta"), Some(do_turno.len().to_string())))
                .child(v_flex().id("agentes-do-turno").max_h(r(320.)).overflow_y_scroll().children(linhas))
                .into_any_element()
        });
        div().flex_none().child(lista).into_any_element()
    }

    /// Os passos do agente ("3/5"): a lista inteira na dica, e no clique com o que está fazendo
    /// em destaque.
    fn pilula_dos_passos(&self, passos: (usize, usize), lista: &[Passo], chat: &str, painel: u64, cx: &Context<Self>) -> AnyElement {
        let gatilho = pilula(
            ("pilula-passos", painel as usize),
            texto_dos_passos(lista),
            h_flex().gap(esp::E4).child(icone_de(Lucide::ListChecks, 12.).text_color(Cores::tenue())).child(rotulo_dos_passos(passos)),
            cx,
        );
        let (motor, chat) = (self.motor.clone(), chat.to_string());
        let lista = popover(("pop-passos", painel as usize)).anchor(Anchor::BottomLeft).offset(px(8.)).trigger(gatilho).content(move |_, _, cx| {
            let Some(m) = motor.as_ref().map(|m| m.read(cx)) else {
                return div().into_any_element();
            };
            let lista = m.passos(&chat);
            let feitos = lista.iter().filter(|p| p.estado == EstadoDoPasso::Feito).count();
            let linhas: Vec<Div> = lista.iter().map(super::este_chat::linha_do_passo).collect();
            CorpoPopover::new(LarguraPopover::P360)
                .child(titulo_do_popover(tr!("Passos"), Some(tr!("{feitos} de {total}", feitos = feitos, total = lista.len()).to_string())))
                .child(v_flex().id("passos-do-turno").max_h(r(320.)).overflow_y_scroll().gap(esp::E8).children(linhas))
                .into_any_element()
        });
        div().flex_none().child(lista).into_any_element()
    }

    /// O que o turno mudou ("+40 −12"): o clique abre a lista, à direita, em "Detalhes".
    fn pilula_das_mudancas(&self, mudancas: (usize, usize, usize), painel: u64, curto: bool, cx: &Context<Self>) -> AnyElement {
        let (arquivos, entram, saem) = mudancas;
        let dica = tr!(
            "{quantos} nesta resposta: {mudancas}\nClique para ver a lista, à direita. O que um comando mudou não aparece aqui.",
            quantos = contagem(arquivos, &tr!("arquivo mudado"), &tr!("arquivos mudados")),
            mudancas = rotulo_das_mudancas(mudancas)
        );
        let contadas = entram + saem > 0;
        let conteudo = h_flex()
            .gap(esp::E4)
            .child(icone_de(Lucide::FileDiff, 12.).text_color(Cores::tenue()))
            // Com lugar, quantos arquivos; as linhas vão sempre que foram contadas.
            .when(!curto || !contadas, |s| s.child(if curto { arquivos.to_string() } else { contagem(arquivos, &tr!("arquivo"), &tr!("arquivos")) }))
            .when(contadas, |s| s.child(super::este_chat::mais_e_menos(entram, saem)));
        let gatilho = pilula(("pilula-mudancas", painel as usize), dica, conteudo, cx).on_click(cx.listener(|this, _, window, cx| {
            this.aba_direita = super::abas_direita::AbaDireita::Chat;
            this.mostrar_direita(window, cx);
        }));
        div().flex_none().child(gatilho).into_any_element()
    }
}

#[cfg(test)]
mod testes {
    // Sem o `use super::*`: ele traria o `test` do GPUI (do `gpui_kit::*` lá de cima), e o
    // `#[test]` daqui deixaria de ser o do Rust.
    use super::{
        NaPilula, Pilulas, larguras_na_fileira, linha_existe, montar, na_fileira, na_linha, rotulo_das_mudancas, rotulo_dos_agentes, rotulo_dos_comandos,
        rotulo_dos_passos,
    };
    use crate::{
        modelo::{Item, Mudanca},
        motor::{EstadoDoPasso, Passo},
        ui::orquestra::{NaLista, NasFrentes, Seguindo},
    };

    fn chamada(id: &str, nome: &str, resumo: &str, resultado: Option<&str>, erro: bool, mudanca: Option<Mudanca>) -> Item {
        Item::Ferramenta {
            id: id.into(),
            nome: nome.into(),
            resumo: resumo.into(),
            resultado: resultado.map(str::to_string),
            erro,
            em: 100,
            detalhe: None,
            arquivo: mudanca.map(|_| resumo.to_string()),
            sub: None,
            mudanca,
            durou: 0,
            imagens: Vec::new(),
        }
    }

    fn agente(id: &str, resultado: Option<&str>, erro: bool) -> Item {
        chamada(id, "Task", "Task · Explorar o carrinho", resultado, erro, None)
    }

    fn edicao(arquivo: &str, entram: u32, saem: u32) -> Item {
        chamada("e", "Edit", arquivo, Some("ok"), false, Some(Mudanca { entram, saem, novo: false }))
    }

    fn sua(texto: &str) -> Item {
        Item::Usuario { texto: texto.into(), anexos: Vec::new(), ultrathink: false, ultracode: false, em: 90, marca: None }
    }

    fn passo(estado: EstadoDoPasso) -> Passo {
        Passo { id: String::new(), texto: "Corrigir o desconto".into(), fazendo: "Corrigindo o desconto".into(), estado }
    }

    /// "A linha só existe quando há pílula."
    #[test]
    fn sem_nada_a_mostrar_a_linha_nao_existe() {
        let conversa = [sua("oi"), Item::Assistente { texto: "olá".into(), em: 95 }];
        assert!(montar(false, &[], &[], &[], &conversa, 200).vazia());
        // Rodando, mas sem comando no fundo, subagente, passos nem edição: também não.
        assert!(montar(true, &[], &[], &[], &conversa, 200).vazia());
        assert!(montar(true, &[], &[], &[], &[], 200).vazia());
        assert_eq!(montar(false, &[], &[], &[], &conversa, 200), Pilulas::default());
    }

    /// "Subagentes por estado (2 trabalhando · 1 esperando você)."
    #[test]
    fn subagentes_por_estado() {
        let conversa = [
            // De um turno anterior: o que falhou lá não volta a aparecer.
            sua("antes"),
            agente("velho", Some("deu ruim"), true),
            sua("agora"),
            agente("a", None, false),
            agente("b", None, false),
            agente("c", None, false),
            agente("d", Some("pronto"), false),
        ];
        let p = montar(true, &[], &["c".to_string()], &[], &conversa, 200);
        assert_eq!(p.agentes, [(NaPilula::Trabalhando, 2), (NaPilula::EsperandoVoce, 1)]);
        assert_eq!(rotulo_dos_agentes(&p.agentes, false), "2 trabalhando · 1 esperando você");
        assert_eq!(rotulo_dos_agentes(&p.agentes, true), "2 · 1");
        // O que falhou neste turno fica à vista enquanto o turno roda.
        let com_falha = [sua("agora"), agente("a", None, false), agente("b", Some("deu ruim"), true)];
        let p = montar(true, &[], &[], &[], &com_falha, 200);
        assert_eq!(p.agentes, [(NaPilula::Trabalhando, 1), (NaPilula::Falhou, 1)]);
        assert_eq!(rotulo_dos_agentes(&p.agentes, false), "1 trabalhando · 1 falhou");
        // Todos terminaram bem: nada a dizer. E com o turno parado ninguém trabalha.
        assert!(montar(true, &[], &[], &[], &[sua("agora"), agente("d", Some("pronto"), false)], 200).agentes.is_empty());
        assert!(montar(false, &[], &[], &[], &conversa, 200).agentes.is_empty());
    }

    /// Item 2: a pílula "N trabalhando" conta os agentes que continuam em segundo plano depois da
    /// resposta do turno (o `result`), quando a conversa já tem a resposta e o aviso de que eles
    /// seguem.
    #[test]
    fn os_agentes_que_seguem_depois_da_resposta_contam_como_trabalhando() {
        let resposta = |texto: &str| Item::Assistente { texto: texto.into(), em: 110 };
        let segue = Item::Aviso { texto: crate::modelo::AGENTES_SEGUEM.into(), erro: false, em: 111 };
        let conversa = [sua("lance os dois"), agente("a", None, false), agente("b", None, false), resposta("Lancei os dois."), segue.clone()];
        let p = montar(true, &[], &[], &[], &conversa, 200);
        assert_eq!(p.agentes, [(NaPilula::Trabalhando, 2)]);
        assert_eq!(rotulo_dos_agentes(&p.agentes, false), "2 trabalhando");
        // Um terminou (a linha do fim dele entrou na conversa, e o Claude comentou): o outro segue.
        let um_terminou = [
            sua("lance os dois"),
            agente("a", Some("Dois lugares mexem no cupom."), false),
            agente("b", None, false),
            resposta("Lancei os dois."),
            segue.clone(),
            Item::FimDoAgente { chamada: "a".into(), descricao: "Explorar o carrinho".into(), erro: false, durou: 60, em: 170 },
            resposta("O primeiro terminou."),
        ];
        assert_eq!(montar(true, &[], &[], &[], &um_terminou, 200).agentes, [(NaPilula::Trabalhando, 1)]);
        // O turno que parou de verdade deixa outro aviso, e aí ninguém mais trabalha.
        let parou = [sua("lance os dois"), agente("a", None, false), segue, Item::Aviso { texto: "Interrompido.".into(), erro: false, em: 180 }];
        assert!(montar(true, &[], &[], &[], &parou, 200).agentes.is_empty());
    }

    /// Item 2: "a lista dela deve mostrar a mesma última ação" que a linha da conversa.
    #[test]
    fn a_lista_da_pilula_diz_a_mesma_ultima_acao_da_linha() {
        use crate::ui::{
            mapa_agentes::{Agente, Estado},
            mensagens::no_fundo::acao_ao_vivo,
        };
        let rodando = Agente {
            id: "a".into(),
            titulo: "Mapear o carrinho".into(),
            estado: Estado::Rodando,
            ferramentas: Some(3),
            tokens: 0,
            segundos: Some(90),
            atividade: "Bash · cargo test".into(),
            passos: Vec::new(),
            resultado: None,
            em: 0,
            esperando: false,
        };
        assert_eq!(super::meta_na_lista(&rodando), "Rodando cargo test…");
        assert_eq!(super::meta_na_lista(&rodando), acao_ao_vivo(&rodando.atividade));
        assert_eq!(super::meta_na_lista(&Agente { atividade: String::new(), ..rodando.clone() }), "Começando…");
        // Quem terminou diz quanto levou, como antes.
        assert_eq!(super::meta_na_lista(&Agente { estado: Estado::Terminou, ..rodando }), "1 min 30 s · 3 ferramentas");
    }

    /// "Os passos/tarefas do agente (3/5)."
    #[test]
    fn passos_do_agente_enquanto_o_turno_roda() {
        use EstadoDoPasso::*;
        let passos = [passo(Feito), passo(Feito), passo(Feito), passo(Fazendo), passo(Falta)];
        let p = montar(true, &[], &[], &passos, &[sua("oi")], 200);
        assert_eq!(p.passos, Some((3, 5)));
        assert_eq!(rotulo_dos_passos((3, 5)), "3/5");
        assert!(!p.vazia());
        // Com o turno parado a lista continua em "Detalhes", à direita, e não na linha.
        assert_eq!(montar(false, &[], &[], &passos, &[sua("oi")], 200).passos, None);
        // Com as ferramentas de tarefa (TaskCreate e TaskUpdate, um passo por chamada) a conta é
        // a mesma: a lista que elas montam é a que a pílula lê.
        let mut lista = crate::motor::passos::Passos::default();
        for (chamada, assunto) in [("a", "ler"), ("b", "corrigir"), ("c", "testar")] {
            lista.chamada(chamada, "TaskCreate", &serde_json::json!({ "subject": assunto }));
        }
        for (n, chamada) in ["a", "b", "c"].iter().enumerate() {
            lista.resultado(chamada, &format!("Task #{} created successfully: x", n + 1), false);
        }
        assert_eq!(montar(true, &[], &[], lista.lista(), &[sua("oi")], 200).passos, Some((0, 3)));
        lista.chamada("d", "TaskUpdate", &serde_json::json!({ "taskId": "1", "status": "completed" }));
        lista.resultado("d", "Updated task #1 status", false);
        lista.chamada("e", "TaskUpdate", &serde_json::json!({ "taskId": "2", "status": "in_progress" }));
        lista.resultado("e", "Updated task #2 status", false);
        assert_eq!(montar(true, &[], &[], lista.lista(), &[sua("oi")], 200).passos, Some((1, 3)));
    }

    /// "As mudanças do turno (+N −M)."
    #[test]
    fn mudancas_do_turno() {
        let conversa = [
            sua("antes"),
            edicao("velho.rs", 100, 50),
            sua("agora"),
            edicao("a.rs", 5, 2),
            edicao("b.rs", 3, 0),
            edicao("a.rs", 1, 1),
        ];
        // Só o que este turno mudou, cada arquivo uma vez; vale com o turno rodando e depois dele.
        assert_eq!(montar(true, &[], &[], &[], &conversa, 200).mudancas, Some((2, 9, 3)));
        assert_eq!(montar(false, &[], &[], &[], &conversa, 200).mudancas, Some((2, 9, 3)));
        // É a mesma conta da seção Mudanças de "Detalhes" (a lista que o clique abre).
        let neste_turno = crate::ui::mensagens::mudancas_do_chat(&conversa).0;
        assert_eq!(Some(crate::ui::mensagens::total_das_mudancas(&neste_turno)), montar(true, &[], &[], &[], &conversa, 200).mudancas);
        assert_eq!(rotulo_das_mudancas((2, 9, 3)), "+9 −3");
        assert_eq!(rotulo_das_mudancas((1, 4, 0)), "+4");
        assert_eq!(rotulo_das_mudancas((1, 0, 7)), "−7");
        // A edição de antes de as linhas serem contadas: diz os arquivos.
        assert_eq!(rotulo_das_mudancas((2, 0, 0)), "2 arquivos");
        assert_eq!(rotulo_das_mudancas((1, 0, 0)), "1 arquivo");
        // O turno que não editou nada não tem a pílula.
        assert_eq!(montar(true, &[], &[], &[], &[sua("antes"), edicao("velho.rs", 1, 1), sua("agora")], 200).mudancas, None);
    }

    /// "Comandos em segundo plano (quantos)": também depois do turno, enquanto eles rodam.
    #[test]
    fn comandos_no_fundo() {
        let comandos = [("b1".to_string(), "npm run dev".to_string()), ("b2".to_string(), "cargo watch".to_string())];
        for rodando in [true, false] {
            let p = montar(rodando, &comandos, &[], &[], &[sua("oi")], 200);
            assert_eq!(p.comandos, comandos);
            assert!(!p.vazia());
        }
        assert_eq!(rotulo_dos_comandos(2, false), "2 comandos no fundo");
        assert_eq!(rotulo_dos_comandos(1, false), "1 comando no fundo");
        assert_eq!(rotulo_dos_comandos(2, true), "2");
    }

    /// Os comandos no fundo e os subagentes abrem a linha de estado da caixa; os passos e as mudanças
    /// ficam na fileira dos controles e não mudam a altura dela, com o turno rodando ou não.
    #[test]
    fn cada_pilula_no_lugar_dela() {
        let comandos = [("b1".to_string(), "npm run dev".to_string())];
        let conversa = [sua("agora"), agente("a", None, false), edicao("a.rs", 5, 2)];
        let tudo = montar(true, &comandos, &[], &[passo(EstadoDoPasso::Fazendo)], &conversa, 200);
        assert_eq!(na_linha(&tudo), ["comandos", "agentes"]);
        assert_eq!(na_fileira(&tudo, true), ["passos", "mudancas"]);
        // Fora do painel largo, só a que mais diz.
        assert_eq!(na_fileira(&tudo, false), ["passos"]);
        // Um turno comum, que lê e edita, não abre a linha: a caixa fica do mesmo tamanho.
        let comum = montar(true, &[], &[], &[passo(EstadoDoPasso::Fazendo)], &[sua("agora"), edicao("a.rs", 5, 2)], 200);
        assert!(!linha_existe(&comum) && !linha_existe(&Pilulas::default()));
        let parado = montar(false, &comandos, &[], &[], &conversa, 200);
        assert_eq!(na_linha(&parado), ["comandos"]);
        assert!(linha_existe(&parado));
        assert_eq!(na_fileira(&parado, false), ["mudancas"]);
        assert!(na_fileira(&Pilulas::default(), true).is_empty());
        // O "Até terminar" e as frentes vêm primeiro na linha, e bastam para ela existir.
        let lista = NaLista { seguindo: Seguindo::Sim, fechados: 0, total: 0 };
        let orquestra = Pilulas { lista: Some(lista), frentes: Some(NasFrentes { acabaram: 0, total: 2, marca: None }), ..tudo };
        assert_eq!(na_linha(&orquestra), ["lista", "frentes", "comandos", "agentes"]);
        assert!(linha_existe(&Pilulas { lista: Some(lista), ..Pilulas::default() }));
    }

    /// Quanto cada pílula pede na fileira: a casca (33) e o texto dela, com 7 px por letra na conta.
    #[test]
    fn a_largura_de_cada_pilula_na_fileira() {
        let texto = |t: &str| t.chars().count() as f32 * 7.;
        let p = Pilulas { passos: Some((3, 7)), mudancas: Some((3, 120, 45)), ..Pilulas::default() };
        // "3/7"; "+120" e "−45" com 6 no meio; "3 arquivos" e os 4 até o número.
        assert_eq!(larguras_na_fileira(&p, true, texto), (Some(33. + 21.), Some(33. + 28. + 21. + 6.), Some(70. + 4.)));
        // Fora do painel largo só vai a primeira, e sem os arquivos por extenso.
        assert_eq!(larguras_na_fileira(&p, false, texto), (Some(33. + 21.), None, None));
        let so_mudou = Pilulas { mudancas: Some((1, 5, 0)), ..Pilulas::default() };
        assert_eq!(larguras_na_fileira(&so_mudou, false, texto), (None, Some(33. + 14.), None));
        // Sem linha contada, a pílula é o número de arquivos.
        let sem_linhas = Pilulas { mudancas: Some((2, 0, 0)), ..Pilulas::default() };
        assert_eq!(larguras_na_fileira(&sem_linhas, false, texto), (None, Some(33. + 7.), None));
        assert_eq!(larguras_na_fileira(&Pilulas::default(), true, texto), (None, None, None));
    }
}
