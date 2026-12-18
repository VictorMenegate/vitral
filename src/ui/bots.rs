//! As telas do time (`crate::bots`, pelo motor em `motor/bots.rs`). Os bots ficam separados das
//! conversas (dono, 30/11/2026: "os bots têm que estar mais separados das conversas, por isso ter
//! uma aba deles; as configurações têm que ficar na parte de configurações, e tem que ter o
//! rostinho deles do lado"):
//!
//! - **A aba Bots da lista** (`lateral.rs`) mostra os bots, cada um com o rosto dele ao lado, os
//!   canais e os fluxos, no lugar das conversas; o chat de um bot não aparece mais entre elas.
//!   Clicar num bot abre a conversa com ele; num canal ou num fluxo, a tela dele aqui
//!   (`Modo::Usar`), no lugar das conversas.
//! - **As Configurações** ganharam a parte Bots (`Modo::Configurar`): a lista dos bots e, do
//!   escolhido, o nome, as instruções, o agente e o modelo, a pasta, a reserva e a permissão.
//!
//! O canal tem o nome, quem participa, o campo de escrever (o Enter manda; `@nome` fala com um bot
//! só) e as falas, a mais nova em cima. O fluxo tem o nome, a hora marcada, as etapas (o bot, o
//! pedido e se espera a sua aprovação) e a passada em curso, com **Rodar agora**, **Aprovar** e
//! **Parar**. Os campos de texto gravam a cada tecla, como na edição de uma ideia.

use std::path::PathBuf;

use gpui_kit::component::{
    Selectable as _, Sizable as _, Size, WindowExt as _, h_flex,
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{
    Janela,
    componentes::{
        BotaoRedondo, ControleSegmentado, GrupoDeOpcoes, VarianteRedonda, LinhaDeOpcao, Segmento, TamanhoBotao, Tom, aviso, botao_fantasma, botao_icone, botao_perigo, botao_primario,
        Marca, Simbolo,
        rosto::{CORES_DO_ROSTO, Olhar, rosto, rosto_com},
    },
    configuracoes::{Opcao, menu_escolha, menu_escolha_campo},
    dialogos::{com_til, nome_da_pasta},
};
use crate::{
    bots::{Bot, Canal, EstadoDaCorrida, Etapa, Fluxo, Horario, Passada, RESERVAS_NO_MAXIMO, Reserva, campos_escritos, intervalo_escrito, ler_intervalo},
    modelo::{Agente, Execucao, data_curta, hora_local},
    motor::Motor,
    tema::{Cores, Lucide, Tipo as _, esp, r, raio},
};

/// Quantas falas de um canal a tela desenha (as mais novas).
const FALAS_A_VISTA: usize = 120;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Escolha {
    /// A criação de um bot: o rosto, a cor, o nome, o que ele faz e a IA, com modelos prontos.
    NovoBot,
    Bot(String),
    Canal(String),
    Fluxo(String),
}

/// Onde a tela está: nas Configurações (a lista dos bots e os campos do escolhido) ou no lugar das
/// conversas (um canal ou um fluxo).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Modo {
    Configurar,
    Usar,
}

/// Os campos de texto do escolhido: nascem ao escolher e escrevem no motor a cada tecla.
enum Campos {
    Nada,
    Bot { nome: Entity<InputState>, papel: Entity<InputState>, instrucoes: Entity<TextareaState>, memoria: Entity<TextareaState> },
    Novo { nome: Entity<InputState>, papel: Entity<InputState>, instrucoes: Entity<TextareaState> },
    Canal { nome: Entity<InputState>, fala: Entity<InputState> },
    Fluxo { nome: Entity<InputState>, hora: Entity<InputState>, intervalo: Entity<InputState>, pedidos: Vec<Entity<TextareaState>>, condicoes: Vec<Entity<InputState>>, campos: Vec<Entity<InputState>> },
}

/// O bot que está nascendo na tela de criação.
struct NovoBot {
    cor: Option<f32>,
    agente: Agente,
    modelo: Option<String>,
    /// O id que ele vai ter: o rosto da tela é o mesmo que ele terá depois de criado.
    semente: String,
    /// O modelo pronto de onde ele partiu (a ficha fica marcada).
    partida: Option<usize>,
}

/// A cor do nome de um bot: a do rosto dele (o destaque girado como a malha do rosto).
fn cor_do_bot(bot: &Bot) -> Hsla {
    let giro = super::componentes::rosto::com_cor(super::componentes::rosto::feicao(&bot.id), bot.cor).giro;
    let mut cor = Cores::destaque_texto();
    cor.h = (cor.h + giro).rem_euclid(1.);
    cor.s = cor.s.max(0.55);
    cor.l = cor.l.clamp(0.62, 0.72);
    cor
}

/// Os modelos prontos de bot (como as sugestões da criação de agente do OpenBot): o nome, o
/// papel, as instruções e a cor do rosto.
fn modelos_de_bot() -> [(SharedString, SharedString, SharedString, f32, Lucide); 5] {
    [
        (tr!("Pesquisador"), tr!("Pesquisa"), tr!("Você descobre como as coisas são: lê o código, os registros e a web, e conta os fatos dizendo de onde vieram."), 0.583, Lucide::Search),
        (tr!("Revisor"), tr!("Revisão"), tr!("Você revisa as mudanças antes de subirem: os testes, os casos de borda e o que pode quebrar. Aponta o problema com o arquivo e a linha."), 0.333, Lucide::ShieldCheck),
        (tr!("Programador"), tr!("Código"), tr!("Você implementa o que pedem na pasta, com testes, e no fim diz o que mudou e como conferir."), 0.75, Lucide::Code),
        (tr!("Redator"), tr!("Textos"), tr!("Você escreve o que o cliente lê: curto, simpático e sem jargão. Entrega o texto pronto para colar."), 0.0, Lucide::Pencil),
        (tr!("Organizador"), tr!("Rotina"), tr!("Você transforma notas e pendências num plano simples, com o próximo passo de cada uma."), 0.166, Lucide::ListChecks),
    ]
}

pub(super) struct TelaDoTime {
    motor: Entity<Motor>,
    janela: WeakEntity<Janela>,
    modo: Modo,
    escolha: Option<Escolha>,
    campos: Campos,
    /// O bot que está nascendo na tela de criação: a cor do rosto, a IA e a semente do rosto.
    novo: NovoBot,
    /// As configurações do canal abertas (o nome, quem participa, o líder).
    ajustes_do_canal: bool,
    /// A rolagem das falas do canal, que desce sozinha quando chega fala nova.
    rolagem_do_canal: ScrollHandle,
    falas_vistas: std::cell::Cell<usize>,
    /// O foco da tela em si (fora de qualquer campo): com ele o Esc volta às conversas; com o foco
    /// num campo, o Esc só sai do campo.
    foco: FocusHandle,
    _assinaturas: Vec<Subscription>,
}

/// A chave de uma IA (agente e modelo) no menu da escolha: "codex|gpt-5.5"; sem modelo, o
/// padrão do agente ("codex|").
fn chave_da_ia(agente: Agente, modelo: Option<&str>) -> String {
    format!("{}|{}", agente.nome().to_lowercase(), modelo.unwrap_or_default())
}

/// O agente e o modelo de uma chave do menu da escolha.
fn ler_chave_da_ia(chave: &str) -> Option<(Agente, Option<String>)> {
    let (agente, modelo) = chave.split_once('|')?;
    let agente = Agente::TODOS.into_iter().find(|a| a.nome().eq_ignore_ascii_case(agente))?;
    Some((agente, (!modelo.trim().is_empty()).then(|| modelo.trim().to_string())))
}

/// Os modelos que cada agente oferece: o valor, o nome e uma linha sobre ele. O do Claude são as
/// famílias (quem escolhe a versão é o Claude Code); os outros, o catálogo do agente instalado.
fn modelos_do_agente(agente: Agente) -> Vec<(String, String, String)> {
    match agente {
        Agente::Claude => super::composer::MODELOS[1..]
            .iter()
            .zip(super::composer::DESCRICOES_DE_MODELO)
            .map(|((valor, nome), descricao)| (valor.to_string(), crate::i18n::traduzir(nome).to_string(), crate::i18n::traduzir(descricao).to_string()))
            .collect(),
        Agente::Codex => crate::agente_codex::modelos().into_iter().map(|m| (m.slug, m.nome, super::composer::descricao_do_codex(&m.descricao).to_string())).collect(),
        outro => crate::agente_gemini::modelos_de(outro).into_iter().map(|m| (m.valor, m.nome, String::new())).collect(),
    }
}

/// O menu da escolha da IA (dono, 30/11/2026: "melhora essa seleção da IA"): no lugar de um
/// menu de agente e um campo de escrever o modelo, um menu só, com os agentes instalados em
/// grupos e, em cada um, o padrão dele e os modelos que ele oferece, cada um com a marca. O que
/// está escolhido e saiu do catálogo continua na lista.
fn opcoes_de_ia(agente_atual: Agente, modelo_atual: Option<&str>) -> Vec<Opcao> {
    let mut agentes = Agente::instalados();
    if !agentes.contains(&agente_atual) {
        agentes.push(agente_atual);
    }
    let mut opcoes = Vec::new();
    for agente in agentes {
        let marca = || Simbolo::Marca(Marca::do_agente(agente));
        let nome = agente.nome();
        opcoes.push(
            Opcao::new(chave_da_ia(agente, None), tr!("Padrão"))
                .descricao(tr!("O que o {agente} usa sem escolher", agente = nome))
                .simbolo(marca())
                .grupo(nome)
                .no_chip(format!("{nome} · {}", tr!("Padrão"))),
        );
        let modelos = modelos_do_agente(agente);
        for (valor, titulo, descricao) in &modelos {
            opcoes.push(Opcao::new(chave_da_ia(agente, Some(valor)), titulo.clone()).descricao(descricao.clone()).simbolo(marca()).grupo(nome).no_chip(format!("{nome} · {titulo}")));
        }
        if let Some(antigo) = modelo_atual.filter(|m| agente == agente_atual && !modelos.iter().any(|(v, ..)| v == m)) {
            opcoes.push(Opcao::new(chave_da_ia(agente, Some(antigo)), antigo.to_string()).descricao(tr!("Escolhido antes")).simbolo(marca()).grupo(nome).no_chip(format!("{nome} · {antigo}")));
        }
    }
    opcoes
}

/// Como está a passada de um fluxo, numa linha.
fn estado_do_fluxo(fluxo: &Fluxo, m: &Motor) -> SharedString {
    let Some(corrida) = &fluxo.corrida else {
        return tr!("Nunca rodou");
    };
    let (n, total) = (corrida.etapa + 1, fluxo.etapas.len());
    match &corrida.estado {
        EstadoDaCorrida::Rodando if corrida.pendentes.len() > 1 => tr!("{quantas} etapas rodando juntas", quantas = corrida.pendentes.len()),
        EstadoDaCorrida::Rodando => {
            // A que está com o bot: no grupo em que só uma rodou, não é a primeira dele.
            let etapa = corrida.pendentes.first().copied().unwrap_or(corrida.etapa);
            let bot = fluxo.etapas.get(etapa).and_then(|e| m.time().bot(&e.bot)).map(|b| b.nome.clone()).unwrap_or_default();
            tr!("Etapa {n} de {total} com {bot}", n = etapa + 1, total = total, bot = bot)
        }
        EstadoDaCorrida::EsperandoVoce => tr!("Etapa {n} espera você aprovar", n = n),
        EstadoDaCorrida::Feita => tr!("Terminou"),
        EstadoDaCorrida::Falhou(erro) => tr!("Falhou na etapa {n}: {erro}", n = n, erro = erro),
        EstadoDaCorrida::Parada => tr!("Parado na etapa {n}", n = n),
    }
}

/// A largura da coluna dos rótulos na tela de um bot.
const COLUNA_DO_ROTULO: f32 = 84.;

/// Quantas passadas do histórico de um fluxo a tela mostra.
const PASSADAS_A_VISTA: usize = 8;

/// Como uma passada do histórico acabou, e a cor disso.
fn estado_da_passada(passada: &Passada) -> (SharedString, Hsla) {
    let n = passada.etapa + 1;
    match &passada.estado {
        EstadoDaCorrida::Feita => (tr!("Terminou"), Cores::tenue()),
        EstadoDaCorrida::Falhou(_) => (tr!("Falhou na etapa {n}", n = n), Cores::espera()),
        _ => (tr!("Parado na etapa {n}", n = n), Cores::tenue()),
    }
}

/// Para onde o rosto do bot olha: para o trabalho quando trabalha, para você quando espera.
pub(super) fn olhar_do_bot(bot: &Bot, m: &Motor) -> Olhar {
    match bot.chat.as_deref().map(|c| m.execucao(c)) {
        Some(Execucao::Rodando { .. }) => Olhar::Trabalhando,
        Some(Execucao::EsperandoVoce) => Olhar::EsperandoVoce,
        Some(Execucao::Erro(_)) => Olhar::ComErro,
        _ => Olhar::Parado,
    }
}

/// A largura de um nó no quadro do fluxo.
const LARGURA_DO_NO: f32 = 480.;

/// Um nó do quadro do fluxo: o rótulo em cima (o símbolo, o tipo e, se houver, a situação) e o
/// cartão. `aceso`: a borda na cor de quando ele trabalha ou espera você.
fn no_do_fluxo(simbolo: Lucide, tipo: SharedString, situacao: Option<(SharedString, Hsla)>, aceso: Option<Hsla>, window: &Window) -> Div {
    v_flex()
        .w(r(LARGURA_DO_NO))
        .gap(esp::E12)
        .p(esp::E16)
        .rounded(raio::cartao())
        .bg(Cores::cartao_elevado())
        .border_1()
        .border_color(aceso.unwrap_or_else(Cores::borda))
        .child(
            h_flex()
                .gap(esp::E6)
                .text_color(Cores::tenue())
                .child(super::componentes::icone(simbolo, 13., window))
                .child(div().metadado().font_weight(FontWeight::MEDIUM).child(tipo))
                .children(situacao.map(|(texto, cor)| div().ml(esp::E4).px(esp::E6).rounded(raio::de(16.)).bg(Cores::preto()).metadado().text_color(cor).child(texto))),
        )
}

/// A ligação entre dois nós: um tracejado com a bolinha no meio.
fn ligacao() -> AnyElement {
    let traco = || v_flex().items_center().gap(px(3.)).children((0..3).map(|_| div().w(px(2.)).h(px(4.)).rounded_full().bg(Cores::tenue().opacity(0.6))));
    v_flex()
        .items_center()
        .py(px(3.))
        .gap(px(3.))
        .child(traco())
        .child(div().size(r(10.)).rounded_full().border_2().border_color(Cores::tenue().opacity(0.8)).bg(Cores::cartao_opaco()))
        .child(traco())
        .into_any_element()
}

/// O fundo pontilhado do quadro do fluxo (o canvas do OpenBot), parado enquanto os nós rolam.
fn pontos_do_quadro() -> AnyElement {
    canvas(
        |_, _, _| {},
        |limites, _, window, _| {
            let passo = 22.;
            let cor = Cores::tenue().opacity(0.16);
            let (largura, altura) = (limites.size.width.as_f32(), limites.size.height.as_f32());
            let mut y = passo / 2.;
            while y < altura {
                let mut x = passo / 2.;
                while x < largura {
                    window.paint_quad(fill(Bounds { origin: point(limites.origin.x + px(x), limites.origin.y + px(y)), size: size(px(1.5), px(1.5)) }, cor));
                    x += passo;
                }
                y += passo;
            }
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

impl TelaDoTime {
    pub(super) fn new(motor: Entity<Motor>, janela: WeakEntity<Janela>, modo: Modo, escolha: Option<Escolha>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // O motor mudou (um bot respondeu, uma etapa andou): a tela redesenha.
        let ao_mudar = cx.observe(&motor, |_, _, cx| cx.notify());
        // Nas Configurações, sem bot pedido, o primeiro já vem escolhido.
        let escolha = escolha.or_else(|| (modo == Modo::Configurar).then(|| motor.read(cx).time().bots.first().map(|b| Escolha::Bot(b.id.clone()))).flatten());
        let agente = Agente::para_novo(motor.read(cx).config.agente_padrao);
        let novo = NovoBot { cor: None, agente, modelo: None, semente: crate::modelo::novo_id(), partida: None };
        let mut tela = TelaDoTime {
            motor,
            janela,
            modo,
            escolha: None,
            campos: Campos::Nada,
            novo,
            ajustes_do_canal: false,
            rolagem_do_canal: ScrollHandle::new(),
            falas_vistas: std::cell::Cell::new(usize::MAX),
            foco: cx.focus_handle(),
            _assinaturas: vec![ao_mudar],
        };
        let no_canal = matches!(escolha, Some(Escolha::Canal(_) | Escolha::NovoBot));
        tela.escolher(escolha, window, cx);
        // No canal o foco já foi para o campo de escrever; no resto, fica na tela (o Esc volta).
        if modo == Modo::Usar && !no_canal {
            window.focus(&tela.foco, cx);
        }
        tela
    }

    /// O que a tela mostra (a lista marca a linha dele).
    pub(super) fn escolha(&self) -> Option<&Escolha> {
        self.escolha.as_ref()
    }

    /// Fecha o diálogo das Configurações, se a tela mora nele.
    fn sair_das_configuracoes(&self, window: &mut Window, cx: &mut App) {
        if self.modo == Modo::Configurar {
            window.close_dialog(cx);
        }
    }

    /// Liga um campo de uma linha ao motor: o que muda nele é gravado.
    fn ligar(&mut self, campo: &Entity<InputState>, window: &mut Window, cx: &mut Context<Self>, gravar: impl Fn(&mut Motor, String, &mut Context<Motor>) + 'static) {
        self._assinaturas.push(cx.subscribe_in(campo, window, move |this, campo, evento: &InputEvent, _, cx| {
            if let InputEvent::Change = evento {
                let texto = campo.read(cx).value().to_string();
                this.motor.update(cx, |m, cx| gravar(m, texto, cx));
            }
        }));
    }

    /// O mesmo, para um campo de várias linhas.
    fn ligar_texto(&mut self, campo: &Entity<TextareaState>, window: &mut Window, cx: &mut Context<Self>, gravar: impl Fn(&mut Motor, String, &mut Context<Motor>) + 'static) {
        self._assinaturas.push(cx.subscribe_in(campo, window, move |this, campo, evento: &InputEvent, _, cx| {
            if let InputEvent::Change = evento {
                let texto = campo.read(cx).value().to_string();
                this.motor.update(cx, |m, cx| gravar(m, texto, cx));
            }
        }));
    }

    /// Mostra o escolhido à direita, com os campos dele.
    fn escolher(&mut self, escolha: Option<Escolha>, window: &mut Window, cx: &mut Context<Self>) {
        self._assinaturas.truncate(1);
        let linha = |valor: String, dica: SharedString, window: &mut Window, cx: &mut Context<Self>| cx.new(|cx| InputState::new(window, cx).placeholder(dica).default_value(valor));
        self.campos = match &escolha {
            None => Campos::Nada,
            Some(Escolha::NovoBot) => {
                let nome = linha(String::new(), tr!("Ex.: Pesquisador"), window, cx);
                let papel = linha(String::new(), tr!("Ex.: Pesquisa"), window, cx);
                let instrucoes = cx.new(|cx| TextareaState::new(window, cx).auto_grow(4, 12).placeholder(tr!("O que ele faz, o que confere e o que nunca faz.")));
                let foco = nome.read(cx).focus_handle(cx);
                window.focus(&foco, cx);
                Campos::Novo { nome, papel, instrucoes }
            }
            Some(Escolha::Bot(id)) => match self.motor.read(cx).time().bot(id).cloned() {
                None => Campos::Nada,
                Some(bot) => {
                    let nome = linha(bot.nome.clone(), tr!("Nome"), window, cx);
                    let instrucoes = cx.new(|cx| {
                        TextareaState::new(window, cx)
                            .auto_grow(6, 18)
                            .placeholder(tr!("O que este bot é e como trabalha: o papel dele, o que confere, o que nunca faz."))
                            .default_value(bot.instrucoes.clone())
                    });
                    let memoria = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 10).placeholder(tr!("Nada ainda. Uma lembrança por linha.")).default_value(bot.memoria.join("\n")));
                    let e = id.clone();
                    self.ligar_texto(&memoria, window, cx, move |m, t, cx| m.mudar_bot(&e, |x| x.memoria = t.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect(), cx));
                    let papel = linha(bot.papel.clone(), tr!("Ex.: Pesquisa"), window, cx);
                    let f = id.clone();
                    self.ligar(&papel, window, cx, move |m, t, cx| m.mudar_bot(&f, |x| x.papel = t.trim().to_string(), cx));
                    let (a, b) = (id.clone(), id.clone());
                    self.ligar(&nome, window, cx, move |m, t, cx| m.mudar_bot(&a, |x| x.nome = t, cx));
                    self.ligar_texto(&instrucoes, window, cx, move |m, t, cx| m.mudar_bot(&b, |x| x.instrucoes = t, cx));
                    Campos::Bot { nome, papel, instrucoes, memoria }
                }
            },
            Some(Escolha::Canal(id)) => match self.motor.read(cx).time().canal(id).cloned() {
                None => Campos::Nada,
                Some(canal) => {
                    let nome = linha(canal.nome.clone(), tr!("Nome"), window, cx);
                    let fala = linha(String::new(), tr!("Mensagem para {canal}", canal = canal.nome.clone()), window, cx);
                    let a = id.clone();
                    self.ligar(&nome, window, cx, move |m, t, cx| m.mudar_canal(&a, |x| x.nome = t, cx));
                    let b = id.clone();
                    self._assinaturas.push(cx.subscribe_in(&fala, window, move |this, campo, evento: &InputEvent, window, cx| {
                        if let InputEvent::PressEnter { .. } = evento {
                            let texto = campo.read(cx).value().to_string();
                            if !texto.trim().is_empty() {
                                this.motor.update(cx, |m, cx| m.falar_no_canal(&b, &texto, cx));
                                campo.update(cx, |c, cx| c.set_value("", window, cx));
                            }
                        }
                    }));
                    // Abrir um canal é para falar nele: o campo de escrever já vem com o foco.
                    let foco = fala.read(cx).focus_handle(cx);
                    window.focus(&foco, cx);
                    Campos::Canal { nome, fala }
                }
            },
            Some(Escolha::Fluxo(id)) => match self.motor.read(cx).time().fluxo(id).cloned() {
                None => Campos::Nada,
                Some(fluxo) => {
                    let nome = linha(fluxo.nome.clone(), tr!("Nome"), window, cx);
                    let hora = linha(fluxo.horario.as_ref().map(Horario::escrito).unwrap_or_else(|| "08:00".into()), "08:00".into(), window, cx);
                    let a = id.clone();
                    self.ligar(&nome, window, cx, move |m, t, cx| m.mudar_fluxo(&a, |x| x.nome = t, cx));
                    let b = id.clone();
                    self.ligar(&hora, window, cx, move |m, t, cx| {
                        // Só a hora escrita por inteiro vale: "1" a caminho de "14:30" não é 01:00.
                        if let Some((hora, minuto)) = Horario::ler_inteira(&t) {
                            let (com_hora, dias) = m.time().fluxo(&b).map(|f| (f.com_hora, f.horario.as_ref().map(|h| h.dias.clone()).unwrap_or_default())).unwrap_or_default();
                            m.marcar_hora_do_fluxo(&b, com_hora, Horario { hora, minuto, dias }, cx);
                        }
                    });
                    let intervalo = linha(fluxo.a_cada.map(intervalo_escrito).unwrap_or_else(|| "30 min".into()), "30 min".into(), window, cx);
                    let i = id.clone();
                    self.ligar(&intervalo, window, cx, move |m, t, cx| {
                        // Só o intervalo escrito por inteiro vale ("3" a caminho de "30 min" não é nada).
                        if let Some(minutos) = ler_intervalo(&t)
                            && m.time().fluxo(&i).is_some_and(|f| f.com_hora && f.a_cada.is_some_and(|a| a != minutos))
                        {
                            m.mudar_fluxo(&i, |f| f.a_cada = Some(minutos), cx);
                        }
                    });
                    let (mut condicoes, mut campos_das_etapas) = (Vec::new(), Vec::new());
                    for (n, etapa) in fluxo.etapas.iter().enumerate() {
                        let se = linha(etapa.se.clone(), tr!("aprovado = sim"), window, cx);
                        let campos = linha(etapa.campos.clone(), tr!("aprovado: sim/não, total: número"), window, cx);
                        let (d, e) = (id.clone(), id.clone());
                        self.ligar(&se, window, cx, move |m, t, cx| {
                            m.mudar_fluxo(
                                &d,
                                |x| {
                                    if let Some(etapa) = x.etapas.get_mut(n) {
                                        etapa.se = t.trim().to_string();
                                    }
                                },
                                cx,
                            )
                        });
                        self.ligar(&campos, window, cx, move |m, t, cx| {
                            m.mudar_fluxo(
                                &e,
                                |x| {
                                    if let Some(etapa) = x.etapas.get_mut(n) {
                                        etapa.campos = t.trim().to_string();
                                    }
                                },
                                cx,
                            )
                        });
                        condicoes.push(se);
                        campos_das_etapas.push(campos);
                    }
                    let mut pedidos = Vec::new();
                    for (n, etapa) in fluxo.etapas.iter().enumerate() {
                        let pedido = cx.new(|cx| {
                            TextareaState::new(window, cx).auto_grow(3, 12).placeholder(tr!("O que o bot desta etapa deve fazer.")).default_value(etapa.pedido.clone())
                        });
                        let c = id.clone();
                        self.ligar_texto(&pedido, window, cx, move |m, t, cx| {
                            m.mudar_fluxo(
                                &c,
                                |x| {
                                    if let Some(e) = x.etapas.get_mut(n) {
                                        e.pedido = t;
                                    }
                                },
                                cx,
                            )
                        });
                        pedidos.push(pedido);
                    }
                    Campos::Fluxo { nome, hora, intervalo, pedidos, condicoes, campos: campos_das_etapas }
                }
            },
        };
        self.escolha = escolha;
        cx.notify();
    }

    fn fechar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let _ = self.janela.update(cx, |j, cx| j.fechar_quadro(window, cx));
    }

    /// Abre a conversa com o bot (e sai das Configurações).
    fn conversar(&mut self, bot: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.sair_das_configuracoes(window, cx);
        let bot = bot.to_string();
        let _ = self.janela.update(cx, |j, cx| j.abrir_bot(&bot, window, cx));
    }

    // ---------- o bot novo ----------

    /// As bolinhas das cores do rosto. `bot`: as de um bot que já existe (a escolha vai para
    /// ele); sem bot, as do bot que está nascendo.
    fn cores_do_rosto(&self, bot: Option<String>, atual: Option<f32>, por_linha: usize, _window: &Window, cx: &Context<Self>) -> AnyElement {
        let bolinhas: Vec<AnyElement> = CORES_DO_ROSTO
            .iter()
            .enumerate()
            .map(|(i, giro)| {
                let giro = *giro;
                let mut cor = Cores::destaque();
                cor.h = (cor.h + giro).rem_euclid(1.);
                let escolhida = atual.is_some_and(|a| (a - giro).abs() < 0.01);
                let bot = bot.clone();
                div()
                    .id(SharedString::from(format!("cor-do-rosto-{i}")))
                    .size(r(16.))
                    .rounded_full()
                    .bg(cor)
                    .cursor_pointer()
                    .border_2()
                    .border_color(if escolhida { Cores::forte() } else { transparent_black() })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        match &bot {
                            Some(id) => this.motor.update(cx, |m, cx| m.mudar_bot(id, |b| b.cor = Some(giro), cx)),
                            None => this.novo.cor = Some(giro),
                        }
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        let mut linhas: Vec<AnyElement> = Vec::new();
        let mut resto = bolinhas.into_iter().peekable();
        while resto.peek().is_some() {
            linhas.push(h_flex().gap(esp::E6).children(resto.by_ref().take(CORES_DO_ROSTO.len().div_ceil(por_linha.max(1)))).into_any_element());
        }
        v_flex().gap(esp::E6).children(linhas).into_any_element()
    }

    /// A criação de um bot (estudo do OpenBot, 30/11/2026). Numa coluna só: o título, os modelos
    /// prontos em fichas (um clique preenche tudo), e o cartão com o rosto e as cores ao lado do
    /// nome e do papel, o que ele faz, a IA e, no rodapé, o Criar. Era o rosto solto no alto, os
    /// campos de alturas diferentes e os modelos embaixo em cartões com o texto cortado.
    fn tela_do_bot_novo(&self, _m: &Motor, window: &Window, cx: &Context<Self>) -> AnyElement {
        let Campos::Novo { nome, papel, instrucoes } = &self.campos else {
            return div().into_any_element();
        };
        let ia = menu_escolha_campo(
            "ia-do-bot-novo",
            Anchor::TopLeft,
            opcoes_de_ia(self.novo.agente, self.novo.modelo.as_deref()),
            &chave_da_ia(self.novo.agente, self.novo.modelo.as_deref()),
            {
                let tela = cx.entity().downgrade();
                move |valor, _, cx| {
                    if let Some((agente, modelo)) = ler_chave_da_ia(&valor) {
                        let _ = tela.update(cx, |t, cx| {
                            (t.novo.agente, t.novo.modelo) = (agente, modelo);
                            cx.notify();
                        });
                    }
                }
            },
            window,
            cx,
        );
        let fichas: Vec<AnyElement> = modelos_de_bot()
            .into_iter()
            .enumerate()
            .map(|(i, (nome_m, papel_m, instrucoes_m, cor, icone))| {
                let mut tom = Cores::destaque_texto();
                tom.h = (tom.h + cor).rem_euclid(1.);
                let escolhida = self.novo.partida == Some(i);
                h_flex()
                    .id(SharedString::from(format!("modelo-de-bot-{i}")))
                    .flex_none()
                    .h(r(30.))
                    .px(esp::E12)
                    .gap(esp::E6)
                    .rounded(raio::de(30.))
                    .border_1()
                    .border_color(if escolhida { tom } else { Cores::borda() })
                    .when(escolhida, |d| d.bg(Cores::selecao()))
                    .when(!escolhida, |d| d.hover(|d| d.bg(Cores::hover())))
                    .cursor_pointer()
                    .child(div().text_color(tom).child(super::componentes::icone(icone, 14., window)))
                    .child(div().rotulo().text_color(if escolhida { Cores::forte() } else { Cores::texto() }).child(nome_m.clone()))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let Campos::Novo { nome, papel, instrucoes } = &this.campos else { return };
                        let (nome, papel, instrucoes) = (nome.clone(), papel.clone(), instrucoes.clone());
                        nome.update(cx, |c, cx| c.set_value(nome_m.clone(), window, cx));
                        papel.update(cx, |c, cx| c.set_value(papel_m.clone(), window, cx));
                        instrucoes.update(cx, |c, cx| c.set_value(instrucoes_m.clone(), window, cx));
                        (this.novo.cor, this.novo.partida) = (Some(cor), Some(i));
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        let campo = |rotulo: SharedString, opcional: bool, controle: AnyElement| {
            v_flex()
                .w_full()
                .gap(esp::E6)
                .child(h_flex().gap(esp::E6).child(Self::rotulo(rotulo)).children(opcional.then(|| Self::dica(tr!("opcional")))))
                .child(controle)
                .into_any_element()
        };
        let cartao = v_flex()
            .w_full()
            .rounded(raio::cartao())
            .bg(Cores::cartao())
            .border_1()
            .border_color(Cores::borda())
            .child(
                v_flex()
                    .p(esp::E24)
                    .gap(esp::E16)
                    .child(
                        h_flex()
                            .items_start()
                            .gap(esp::E24)
                            .child(
                                v_flex()
                                    .flex_none()
                                    .items_center()
                                    .gap(esp::E12)
                                    .child(rosto_com(&self.novo.semente, self.novo.cor, 88., Olhar::Parado))
                                    .child(self.cores_do_rosto(None, self.novo.cor, 2, window, cx)),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(esp::E16)
                                    .child(campo(tr!("Nome"), false, Input::new(nome).into_any_element()))
                                    .child(campo(tr!("Papel"), true, Input::new(papel).into_any_element())),
                            ),
                    )
                    .child(campo(tr!("O que ele faz"), false, Textarea::new(instrucoes).into_any_element()))
                    .child(campo(tr!("IA"), false, h_flex().child(ia).into_any_element())),
            )
            .child(
                h_flex()
                    .px(esp::E24)
                    .py(esp::E12)
                    .gap(esp::E12)
                    .border_t_1()
                    .border_color(Cores::borda())
                    .child(Self::dica(tr!("Dá para mudar tudo depois, nas configurações dele.")))
                    .child(div().flex_1())
                    .child(
                        botao_primario("criar-o-bot", Some(Lucide::Plus.into()), tr!("Criar bot"), TamanhoBotao::Controle, window, cx)
                            .on_click(cx.listener(|this, _, window, cx| this.criar_o_bot_novo(window, cx))),
                    ),
            );
        v_flex()
            .w_full()
            .items_center()
            .pt(esp::E24)
            .child(
                v_flex()
                    .w_full()
                    .max_w(r(600.))
                    .gap(esp::E24)
                    .child(div().titulo_tela().text_color(Cores::forte()).child(tr!("Novo bot")))
                    .child(
                        v_flex()
                            .gap(esp::E8)
                            .child(Self::rotulo(tr!("Começar de um modelo")))
                            .child(h_flex().flex_wrap().gap(esp::E8).children(fichas)),
                    )
                    .child(cartao),
            )
            .into_any_element()
    }

    /// Cria o bot com o que está na tela e abre a conversa com ele.
    fn criar_o_bot_novo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Campos::Novo { nome, papel, instrucoes } = &self.campos else { return };
        let (nome, papel, instrucoes) = (nome.read(cx).value().trim().to_string(), papel.read(cx).value().trim().to_string(), instrucoes.read(cx).value().trim().to_string());
        let (semente, cor, agente, modelo) = (self.novo.semente.clone(), self.novo.cor, self.novo.agente, self.novo.modelo.clone());
        let id = self.motor.update(cx, |m, cx| {
            let id = m.novo_bot_com_id(semente, cx);
            m.mudar_bot(
                &id,
                |b| {
                    if !nome.is_empty() {
                        b.nome = nome;
                    }
                    (b.papel, b.instrucoes, b.cor, b.agente, b.modelo) = (papel, instrucoes, cor, agente, modelo);
                },
                cx,
            );
            id
        });
        (self.novo.semente, self.novo.partida) = (crate::modelo::novo_id(), None);
        let _ = self.janela.update(cx, |j, cx| j.abrir_bot(&id, window, cx));
    }

    // ---------- a lista dos bots (nas Configurações) ----------

    fn lista_de_bots(&self, m: &Motor, window: &Window, cx: &Context<Self>) -> AnyElement {
        let linhas: Vec<AnyElement> = m
            .time()
            .bots
            .iter()
            .map(|b| {
                let escolha = Escolha::Bot(b.id.clone());
                let escolhido = self.escolha.as_ref() == Some(&escolha);
                let id: SharedString = format!("bot-nas-configuracoes-{}", b.id).into();
                h_flex()
                    .id(id)
                    .flex_none()
                    .h(r(34.))
                    .px(esp::E8)
                    .gap(esp::E8)
                    .rounded(raio::controle())
                    .cursor_pointer()
                    .when(escolhido, |s| s.bg(Cores::selecao()))
                    .when(!escolhido, |s| s.hover(|s| s.bg(Cores::hover())))
                    .child(rosto(b, 20., olhar_do_bot(b, m)))
                    .child(div().flex_1().min_w_0().truncate().text_size(r(13.)).text_color(Cores::texto()).child(if b.nome.trim().is_empty() { tr!("Sem nome").to_string() } else { b.nome.clone() }))
                    .on_click(cx.listener(move |this, _, window, cx| this.escolher(Some(escolha.clone()), window, cx)))
                    .into_any_element()
            })
            .collect();
        v_flex()
            .id("lista-de-bots")
            .flex_none()
            // Estreita: nas Configurações os campos do bot é que precisam da largura.
            .w(r(176.))
            .h_full()
            .overflow_y_scroll()
            .pr(esp::E12)
            .gap(esp::E2)
            .children(linhas)
            .child(
                h_flex().pt(esp::E8).child(botao_fantasma("novo-bot", Some(Lucide::Plus.into()), tr!("Novo bot"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(|this, _, window, cx| {
                    let id = this.motor.update(cx, |m, cx| m.novo_bot(cx));
                    this.escolher(Some(Escolha::Bot(id)), window, cx);
                }))),
            )
            .into_any_element()
    }

    // ---------- o escolhido ----------

    fn rotulo(texto: SharedString) -> Div {
        div().flex_none().rotulo().text_color(Cores::texto()).child(texto)
    }

    /// O rótulo de um campo solto na ficha do bot, no desenho do título dos grupos de opções
    /// (`GrupoDeOpcoes`): 11, tênue e 6 para dentro. "Nome" e "Papel" eram brancos de 16, e o
    /// "Cérebro" logo abaixo ficava noutra coluna e noutra letra.
    fn rotulo_de_grupo(texto: SharedString) -> Div {
        div().flex_none().px(esp::E6).pt(esp::E2).text_size(r(11.)).line_height(r(14.)).font_weight(FontWeight::SEMIBOLD).text_color(Cores::tenue()).child(texto)
    }

    fn dica(texto: SharedString) -> Div {
        div().metadado().text_color(Cores::tenue()).child(texto)
    }

    /// Uma linha com o rótulo numa coluna de largura fixa (os controles alinham uns embaixo dos
    /// outros) e, embaixo do controle, a dica.
    fn linha_rotulada(rotulo: SharedString, controle: AnyElement, dica: Option<SharedString>) -> AnyElement {
        h_flex()
            .items_start()
            .gap(esp::E12)
            .child(div().flex_none().w(r(COLUNA_DO_ROTULO)).pt(esp::E4).child(Self::rotulo(rotulo)))
            // O controle no tamanho dele, à esquerda (esticado, o chip centrava o que mostra).
            .child(v_flex().flex_1().min_w_0().items_start().gap(esp::E4).child(controle).children(dica.map(Self::dica)))
            .into_any_element()
    }

    fn tela_do_bot(&self, bot: &Bot, campos: &Campos, m: &Motor, window: &Window, cx: &Context<Self>) -> AnyElement {
        let Campos::Bot { nome, papel, instrucoes, memoria } = campos else {
            return div().into_any_element();
        };
        let id = bot.id.clone();
        let (motor_a, id_a) = (self.motor.clone(), id.clone());
        let ia = menu_escolha_campo(
            "ia-do-bot",
            Anchor::TopLeft,
            opcoes_de_ia(bot.agente, bot.modelo.as_deref()),
            &chave_da_ia(bot.agente, bot.modelo.as_deref()),
            move |valor, _, cx| {
                if let Some((agente, modelo)) = ler_chave_da_ia(&valor) {
                    motor_a.update(cx, |m, cx| m.mudar_bot(&id_a, |b| (b.agente, b.modelo) = (agente, modelo), cx));
                }
            },
            window,
            cx,
        );
        // As reservas, em ordem: a IA de cada uma e o X que a tira.
        let linhas_de_reserva: Vec<AnyElement> = bot
            .reservas
            .iter()
            .enumerate()
            .map(|(n, reserva)| {
                let (motor_r, id_r) = (self.motor.clone(), id.clone());
                let escolha = menu_escolha_campo(
                    SharedString::from(format!("ia-da-reserva-{n}")),
                    Anchor::TopLeft,
                    opcoes_de_ia(reserva.agente, reserva.modelo.as_deref()),
                    &chave_da_ia(reserva.agente, reserva.modelo.as_deref()),
                    move |valor, _, cx| {
                        if let Some((agente, modelo)) = ler_chave_da_ia(&valor) {
                            motor_r.update(cx, |m, cx| {
                                m.mudar_bot(
                                    &id_r,
                                    |b| {
                                        if let Some(r) = b.reservas.get_mut(n) {
                                            (r.agente, r.modelo) = (agente, modelo);
                                        }
                                    },
                                    cx,
                                )
                            });
                        }
                    },
                    window,
                    cx,
                );
                let id_x = id.clone();
                let tirar = botao_icone(SharedString::from(format!("tirar-reserva-{n}")), Lucide::X, tr!("Tirar a reserva"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(move |this, _, window, cx| {
                    this.motor.update(cx, |m, cx| {
                        m.mudar_bot(
                            &id_x,
                            |b| {
                                if n < b.reservas.len() {
                                    b.reservas.remove(n);
                                }
                            },
                            cx,
                        )
                    });
                    this.escolher(this.escolha.clone(), window, cx);
                }));
                h_flex()
                    .gap(esp::E8)
                    .child(div().flex_none().w(r(12.)).metadado().text_color(Cores::tenue()).child(format!("{}", n + 1)))
                    .child(escolha)
                    .child(tirar)
                    .into_any_element()
            })
            .collect();
        let id_n = id.clone();
        let nova_reserva = (bot.reservas.len() < RESERVAS_NO_MAXIMO).then(|| {
            botao_fantasma("nova-reserva", Some(Lucide::Plus.into()), tr!("Adicionar reserva"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(move |this, _, window, cx| {
                this.motor.update(cx, |m, cx| {
                    // A reserva nova nasce num agente instalado que não é o do bot: é para outro
                    // plano.
                    m.mudar_bot(
                        &id_n,
                        |b| {
                            let agente = Agente::instalados().into_iter().find(|a| *a != b.agente && !b.reservas.iter().any(|r| r.agente == *a)).unwrap_or(b.agente);
                            b.reservas.push(Reserva { agente, modelo: None });
                        },
                        cx,
                    )
                });
                this.escolher(this.escolha.clone(), window, cx);
            }))
        });
        // A pasta: as dos chats, a do bot e "Sem pasta".
        let mut pastas = m.pastas_dos_chats();
        if let Some(p) = &bot.pasta
            && !pastas.contains(p)
        {
            pastas.insert(0, p.clone());
        }
        let mut opcoes: Vec<Opcao> = pastas.iter().map(|p| Opcao::new(p.to_string_lossy(), nome_da_pasta(p)).descricao(com_til(p))).collect();
        opcoes.push(Opcao::new("", tr!("Sem pasta")).descricao(tr!("Uma pasta vazia só do chat")));
        let pasta_atual = bot.pasta.as_ref().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
        let (motor_p, id_p) = (self.motor.clone(), id.clone());
        let pasta = menu_escolha(
            "pasta-do-bot",
            Anchor::TopLeft,
            opcoes,
            &pasta_atual,
            &pasta_atual,
            move |valor, _, cx| {
                let pasta = (!valor.is_empty()).then(|| PathBuf::from(valor));
                motor_p.update(cx, |m, cx| m.mudar_bot(&id_p, |b| b.pasta = pasta, cx));
            },
            window,
            cx,
        );
        let (motor_s, id_s) = (self.motor.clone(), id.clone());
        let permissao = ControleSegmentado::new("permissao-do-bot", [Segmento::new(tr!("Pede permissão")), Segmento::new(tr!("Roda sem perguntar"))], usize::from(bot.solto), move |n, _, cx| {
            motor_s.update(cx, |m, cx| m.mudar_bot(&id_s, |b| b.solto = n == 1, cx));
        })
        .with_size(Size::Small);
        let (id_c, id_x) = (id.clone(), id.clone());
        let canais: Vec<String> = m.time().canais.iter().filter(|c| c.bots.contains(&bot.id)).map(|c| c.nome.clone()).collect();
        let fluxos: Vec<String> = m.time().fluxos.iter().filter(|f| f.etapas.iter().any(|e| e.bot == bot.id)).map(|f| f.nome.clone()).collect();
        let valor = |itens: &[String]| div().max_w(r(220.)).truncate().text_size(r(12.)).text_color(Cores::tenue()).child(if itens.is_empty() { tr!("Nenhum").to_string() } else { itens.join(", ") });
        let volta = bot.volta_da_reserva(crate::motor::VOLTA_DA_RESERVA).zip(bot.na_reserva_desde).map(|(volta, desde)| {
            let (motor, alvo) = (self.motor.clone(), bot.id.clone());
            // No mesmo dia basta a hora; o limite da semana volta noutro dia.
            let quando = if data_curta(volta) == data_curta(crate::modelo::agora()) { hora_local(volta) } else { format!("{} {}", data_curta(volta), hora_local(volta)) };
            h_flex()
                .flex_wrap()
                .gap(esp::E8)
                .child(div().metadado().text_color(Cores::espera()).child(tr!("Na reserva desde {hora}. Volta sozinho às {volta}.", hora = hora_local(desde), volta = quando)))
                .child(
                    botao_fantasma("voltar-da-reserva", None, tr!("Voltar agora"), TamanhoBotao::Linha, window, cx)
                        .on_click(move |_, _, cx| motor.update(cx, |m, cx| m.voltar_da_reserva(&alvo, cx))),
                )
        });
        // No jeito das configurações de agente do OpenBot (30/11/2026): o rosto no alto com as
        // cores, o nome, o papel e as instruções, e embaixo os grupos Cérebro (a IA e as reservas),
        // Sabe (a memória e a pasta) e Faz (a permissão, os canais e os fluxos).
        v_flex()
            .w_full()
            .max_w(r(620.))
            .gap(esp::E16)
            .child(
                v_flex()
                    .items_center()
                    .gap(esp::E8)
                    .child(rosto(bot, 72., olhar_do_bot(bot, m)))
                    .child(self.cores_do_rosto(Some(bot.id.clone()), bot.cor, 1, window, cx)),
            )
            .child(v_flex().gap(crate::tema::linear::CONTEXTO_VAO).child(Self::rotulo_de_grupo(tr!("Nome"))).child(Input::new(nome)))
            .child(v_flex().gap(crate::tema::linear::CONTEXTO_VAO).child(Self::rotulo_de_grupo(tr!("Papel"))).child(Input::new(papel)))
            .child(v_flex().gap(crate::tema::linear::CONTEXTO_VAO).child(Self::rotulo_de_grupo(tr!("Instruções"))).child(Textarea::new(instrucoes)))
            .child(
                GrupoDeOpcoes::new(Some(tr!("Cérebro")))
                    .linha(LinhaDeOpcao::new("bot-ia", tr!("IA")).simbolo(Lucide::Brain, Cores::texto()).controle(ia))
                    .linha(
                        LinhaDeOpcao::new("bot-reservas", tr!("Reservas"))
                            .simbolo(Lucide::Shuffle, Cores::texto())
                            .descricao(Self::dica(tr!("Quando o plano bate o limite, o bot passa para a próxima da lista e repete o turno.")))
                            .campo(v_flex().gap(esp::E6).children(linhas_de_reserva).children(nova_reserva.map(|b| h_flex().child(b))).children(volta)),
                    ),
            )
            .child(
                GrupoDeOpcoes::new(Some(tr!("Sabe")))
                    .linha(
                        LinhaDeOpcao::new("bot-memoria", tr!("Memória"))
                            .simbolo(Lucide::NotebookPen, Cores::texto())
                            .descricao(Self::dica(tr!("O que o bot guardou para as próximas conversas. Ele revê sozinho a cada 10 turnos.")))
                            .campo(div().w_full().child(Textarea::new(memoria))),
                    )
                    .linha(
                        LinhaDeOpcao::new("bot-pasta", tr!("Pasta"))
                            .simbolo(Lucide::Folder, Cores::texto())
                            .descricao(Self::dica(tr!("Mudar a pasta abre um chat novo para ele.")))
                            .controle(pasta),
                    ),
            )
            .child(
                GrupoDeOpcoes::new(Some(tr!("Faz")))
                    .linha(
                        LinhaDeOpcao::new("bot-permissao", tr!("Permissão"))
                            .simbolo(Lucide::ShieldCheck, Cores::texto())
                            .descricao(Self::dica(if bot.solto { tr!("Age sem pedir a você.") } else { tr!("Pede antes de comandos e do navegador.") }))
                            .controle(permissao),
                    )
                    .linha(LinhaDeOpcao::new("bot-canais", tr!("Canais")).simbolo(Lucide::MessagesSquare, Cores::texto()).controle(valor(&canais)))
                    .linha(LinhaDeOpcao::new("bot-fluxos", tr!("Fluxos")).simbolo(Lucide::Workflow, Cores::texto()).controle(valor(&fluxos))),
            )
            .child(
                h_flex()
                    .gap(esp::E8)
                    .child(
                        botao_primario("conversar-com-o-bot", Some(Lucide::MessageSquare.into()), tr!("Conversar"), TamanhoBotao::Controle, window, cx)
                            .on_click(cx.listener(move |this, _, window, cx| this.conversar(&id_c, window, cx))),
                    )
                    .child(div().flex_1())
                    .child(botao_perigo("apagar-bot", Some(Lucide::Trash.into()), tr!("Apagar"), TamanhoBotao::Controle, window, cx).on_click(cx.listener(move |this, _, window, cx| {
                        this.motor.update(cx, |m, cx| m.apagar_bot(&id_x, cx));
                        this.escolher(None, window, cx);
                    }))),
            )
            .into_any_element()
    }

    /// O canal é uma conversa (estudo do OpenBot, 30/11/2026: lá o canal é um chat): em cima o
    /// nome com os rostos de quem participa e a engrenagem dos ajustes; no meio as falas, da mais
    /// velha para a mais nova, as suas à direita e as dos bots à esquerda com o rosto e o nome na
    /// cor deles; embaixo a caixa de escrever. Era uma ficha: o nome num campo, os participantes, o
    /// líder e a caixa em cima, e as falas da mais nova para a mais velha.
    fn tela_do_canal(&self, canal: &Canal, m: &Motor, window: &Window, cx: &Context<Self>) -> AnyElement {
        let Campos::Canal { nome, fala } = &self.campos else {
            return div().into_any_element();
        };
        let (nome, fala) = (nome.clone(), fala.clone());
        let id = canal.id.clone();
        let membros: Vec<&Bot> = canal.bots.iter().filter_map(|b| m.time().bot(b)).collect();
        // Fala nova: a conversa desce até ela.
        if self.falas_vistas.get() != canal.falas.len() {
            self.falas_vistas.set(canal.falas.len());
            self.rolagem_do_canal.scroll_to_bottom();
        }
        let lider = m.lider_do_canal(canal);
        let subtitulo: SharedString = match lider {
            Some(l) => tr!("{n} bots · líder {nome}", n = membros.len(), nome = l.nome.clone()),
            None => tr!("{n} bots", n = membros.len()),
        };
        let aberto = self.ajustes_do_canal;
        let cabecalho = h_flex()
            .flex_none()
            .h(r(56.))
            .px(esp::E16)
            .gap(esp::E12)
            .border_b_1()
            .border_color(Cores::linha())
            .child(super::lateral::rostos_do_canal(&membros, window))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().text_size(r(15.)).line_height(r(20.)).font_weight(FontWeight::SEMIBOLD).text_color(Cores::forte()).child(canal.nome.clone()))
                    .child(div().truncate().text_size(r(12.)).line_height(r(16.)).text_color(Cores::tenue()).child(subtitulo)),
            )
            .child(
                botao_icone("ajustes-do-canal", Lucide::Settings, if aberto { tr!("Fechar os ajustes") } else { tr!("Ajustes do canal") }, TamanhoBotao::Linha, window, cx)
                    .when(aberto, |b| b.selected(true))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.ajustes_do_canal = !this.ajustes_do_canal;
                        cx.notify();
                    })),
            )
            .child(botao_icone("fechar-time", Lucide::X, tr!("Voltar às conversas (Esc)"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(|this, _, window, cx| this.fechar(window, cx))));
        // Os ajustes: o nome, quem participa, o líder e o apagar.
        let ajustes = aberto.then(|| {
            let participantes: Vec<AnyElement> = m
                .time()
                .bots
                .iter()
                .map(|b| {
                    let dentro = canal.bots.contains(&b.id);
                    let (motor, canal_id, bot_id) = (self.motor.clone(), id.clone(), b.id.clone());
                    let chave: SharedString = format!("bot-no-canal-{}", b.id).into();
                    h_flex()
                        .id(chave)
                        .flex_none()
                        .h(r(28.))
                        .pl(esp::E4)
                        .pr(esp::E8)
                        .gap(esp::E6)
                        .rounded(raio::de(28.))
                        .border_1()
                        .border_color(if dentro { Cores::destaque_borda() } else { Cores::linha() })
                        .when(dentro, |d| d.bg(Cores::selecao()))
                        .cursor_pointer()
                        .hover(|d| d.bg(Cores::hover()))
                        .child(rosto(b, 20., Olhar::Parado))
                        .child(div().text_size(r(12.5)).text_color(if dentro { Cores::forte() } else { Cores::tenue() }).child(b.nome.clone()))
                        .on_click(move |_, _, cx| {
                            motor.update(cx, |m, cx| {
                                m.mudar_canal(
                                    &canal_id,
                                    |c| {
                                        if dentro {
                                            c.bots.retain(|x| *x != bot_id);
                                        } else {
                                            c.bots.push(bot_id.clone());
                                        }
                                    },
                                    cx,
                                )
                            });
                        })
                        .into_any_element()
                })
                .collect();
            let mut opcoes = vec![Opcao::new("", tr!("Todos respondem"))];
            opcoes.extend(membros.iter().map(|b| Opcao::new(b.id.clone(), b.nome.clone())));
            let atual = lider.map(|b| b.id.clone()).unwrap_or_default();
            let (motor_l, id_l) = (self.motor.clone(), id.clone());
            let escolha_do_lider = menu_escolha_campo(
                "lider-do-canal",
                Anchor::TopLeft,
                opcoes,
                &atual,
                move |valor, _, cx| motor_l.update(cx, |m, cx| m.mudar_canal(&id_l, |c| c.lider = Some(valor).filter(|v| !v.is_empty()), cx)),
                window,
                cx,
            );
            let id_x = id.clone();
            v_flex()
                .flex_none()
                .mx(esp::E16)
                .mt(esp::E12)
                .p(esp::E12)
                .gap(esp::E12)
                .rounded(raio::cartao())
                .bg(Cores::cartao_elevado())
                .child(Self::linha_rotulada(tr!("Nome"), div().w_full().child(Input::new(&nome).small()).into_any_element(), None))
                .child(Self::linha_rotulada(
                    tr!("Bots"),
                    h_flex().flex_wrap().gap(esp::E6).children(participantes).into_any_element(),
                    m.time().bots.is_empty().then(|| tr!("Crie um bot primeiro.")),
                ))
                .child(Self::linha_rotulada(
                    tr!("Líder"),
                    escolha_do_lider,
                    Some(match lider {
                        Some(bot) => tr!("A fala sem @nome vai só para {nome}, que responde ou passa a um colega.", nome = bot.nome.clone()),
                        None => tr!("A fala sem @nome vai para todos os bots do canal."),
                    }),
                ))
                .child(h_flex().child(botao_perigo("apagar-canal", Some(Lucide::Trash.into()), tr!("Apagar o canal"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(move |this, _, window, cx| {
                    this.motor.update(cx, |m, cx| m.apagar_canal(&id_x, cx));
                    this.escolher(None, window, cx);
                }))))
        });
        let mut falas: Vec<AnyElement> = Vec::new();
        let inicio = canal.falas.len().saturating_sub(FALAS_A_VISTA);
        let mut de_antes: Option<&str> = None;
        for f in &canal.falas[inicio..] {
            let de_voce = f.de.is_empty();
            // Falas seguidas do mesmo autor: o rosto e o nome só na primeira.
            let seguida = de_antes == Some(f.de.as_str());
            de_antes = Some(f.de.as_str());
            if de_voce {
                falas.push(
                    v_flex()
                        .w_full()
                        .items_end()
                        .when(!seguida, |d| d.pt(esp::E8))
                        .child(
                            div()
                                .max_w(r(560.))
                                .px(esp::E12)
                                .py(esp::E8)
                                .rounded(raio::cartao())
                                .bg(Cores::balao())
                                .text_size(r(13.5))
                                .line_height(r(20.))
                                .text_color(Cores::forte())
                                .child(f.texto.clone()),
                        )
                        .into_any_element(),
                );
                continue;
            }
            let bot = m.time().achar_bot(&f.de);
            let cor = bot.map_or(Cores::destaque_texto(), cor_do_bot);
            falas.push(
                h_flex()
                    .w_full()
                    .items_start()
                    .gap(esp::E8)
                    .when(!seguida, |d| d.pt(esp::E8))
                    .child(div().flex_none().w(r(28.)).children((!seguida).then(|| match bot {
                        Some(b) => rosto(b, 28., Olhar::Parado).into_any_element(),
                        None => rosto_com(&f.de, None, 28., Olhar::Parado).into_any_element(),
                    })))
                    .child(
                        v_flex()
                            .min_w_0()
                            .max_w(r(600.))
                            .gap(esp::E2)
                            .children((!seguida).then(|| {
                                h_flex()
                                    .gap(esp::E6)
                                    .child(div().text_size(r(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(cor).child(f.de.clone()))
                                    .child(div().metadado().text_color(Cores::apagado()).child(hora_local(f.quando)))
                            }))
                            .child(
                                div()
                                    .px(esp::E12)
                                    .py(esp::E8)
                                    .rounded(raio::cartao())
                                    .bg(Cores::cartao_elevado())
                                    .text_size(r(13.5))
                                    .line_height(r(20.))
                                    .text_color(Cores::texto())
                                    .child(f.texto.clone()),
                            ),
                    )
                    .into_any_element(),
            );
        }
        let vazio = canal.falas.is_empty().then(|| {
            v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap(esp::E8)
                .child(super::lateral::rostos_do_canal(&membros, window))
                .child(div().text_size(r(13.)).text_color(Cores::tenue()).child(tr!("Os bots do canal respondem aqui.")))
        });
        let id_m = id.clone();
        let mandar = cx.listener(move |this, _: &ClickEvent, window, cx| {
            let Campos::Canal { fala, .. } = &this.campos else { return };
            let fala = fala.clone();
            let texto = fala.read(cx).value().to_string();
            if !texto.trim().is_empty() {
                this.motor.update(cx, |m, cx| m.falar_no_canal(&id_m, &texto, cx));
                fala.update(cx, |c, cx| c.set_value("", window, cx));
            }
        });
        v_flex()
            .size_full()
            .child(cabecalho)
            .children(ajustes)
            .child(
                div()
                    .id("falas-do-canal")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.rolagem_do_canal)
                    .flex()
                    .flex_col()
                    .child(v_flex().flex_none().w_full().max_w(r(820.)).mx_auto().px(esp::E16).py(esp::E12).gap(esp::E4).children(falas))
                    .children(vazio),
            )
            .child(
                // A caixa dos chats: a moldura preta com 3 de folga e o miolo um degrau mais claro,
                // com o enviar redondo dentro. Era um campo vazado com o botão solto ao lado, outra
                // peça que a da conversa.
                div().flex_none().w_full().max_w(r(820.)).mx_auto().px(esp::E16).pb(esp::E16).pt(esp::E8).child(
                    div().rounded(raio::moldura()).bg(Cores::preto()).p(crate::tema::linear::MOLDURA_FOLGA).child(
                        h_flex()
                            .min_w_0()
                            .rounded(raio::cartao())
                            .bg(crate::tema::gradiente_quente())
                            .py(crate::tema::linear::CAIXA_BAIXO)
                            .pr(crate::tema::linear::CAIXA_DIREITA)
                            .gap(esp::E8)
                            .child(div().flex_1().min_w_0().child(Input::new(&fala).appearance(false)))
                            .child(BotaoRedondo::new("mandar-no-canal", Some(Lucide::ArrowUp.into()), tr!("Mandar")).variante(VarianteRedonda::Primario).diametro(26.67).on_click(mandar)),
                    ),
                ),
            )
            .into_any_element()
    }

    /// O fluxo como um quadro (estudo do OpenBot, 30/11/2026: lá o fluxo é um canvas pontilhado
    /// com nós ligados, Gatilho, Agente, Aprovação e Saída; dono: "esse fluxo tem que melhorar
    /// bastante"). Em cima, o nome, como está a passada e as ações; no quadro, de cima para baixo,
    /// o nó do gatilho (a hora marcada), um nó de aprovação antes da etapa que espera você, os nós
    /// das etapas (as que rodam juntas lado a lado), e o "Adicionar etapa". Embaixo, as passadas.
    /// Era uma ficha: o nome num campo, a hora num segmentado solto e as etapas em cartões
    /// iguais, com a aprovação num segmentado de cada uma.
    fn tela_do_fluxo(&self, fluxo: &Fluxo, campos: &Campos, m: &Motor, window: &Window, cx: &Context<Self>) -> AnyElement {
        let Campos::Fluxo { nome, hora, intervalo, pedidos, condicoes, campos: campos_das_etapas } = campos else {
            return div().into_any_element();
        };
        let id = fluxo.id.clone();
        let corrida = fluxo.corrida.as_ref();
        let viva = corrida.is_some_and(|c| c.viva());
        let esperando = corrida.is_some_and(|c| c.estado == EstadoDaCorrida::EsperandoVoce);
        let mut acoes: Vec<AnyElement> = Vec::new();
        if esperando {
            let (motor, alvo) = (self.motor.clone(), id.clone());
            acoes.push(
                botao_primario("aprovar-etapa", Some(Lucide::CircleCheckBig.into()), tr!("Aprovar"), TamanhoBotao::Controle, window, cx)
                    .on_click(move |_, _, cx| motor.update(cx, |m, cx| m.aprovar_etapa(&alvo, cx)))
                    .into_any_element(),
            );
        }
        if viva {
            let (motor, alvo) = (self.motor.clone(), id.clone());
            acoes.push(
                botao_fantasma("parar-fluxo", Some(Lucide::Square.into()), tr!("Parar"), TamanhoBotao::Controle, window, cx)
                    .on_click(move |_, _, cx| motor.update(cx, |m, cx| m.parar_fluxo(&alvo, cx)))
                    .into_any_element(),
            );
        } else {
            // A passada que falhou ou foi parada continua da etapa em que estava.
            if let Some(n) = corrida.filter(|c| c.da_para_continuar(fluxo.etapas.len())).map(|c| c.etapa + 1) {
                let alvo = id.clone();
                acoes.push(
                    botao_fantasma("continuar-fluxo", Some(Lucide::Play.into()), tr!("Continuar da etapa {n}", n = n), TamanhoBotao::Controle, window, cx)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if let Err(erro) = this.motor.update(cx, |m, cx| m.continuar_fluxo(&alvo, cx)) {
                                window.push_notification(aviso(Tom::Erro, erro), cx);
                            }
                        }))
                        .into_any_element(),
                );
            }
            let alvo = id.clone();
            acoes.push(
                botao_primario("rodar-fluxo", Some(Lucide::CirclePlay.into()), tr!("Rodar agora"), TamanhoBotao::Controle, window, cx)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Err(erro) = this.motor.update(cx, |m, cx| m.rodar_fluxo(&alvo, cx)) {
                            window.push_notification(aviso(Tom::Erro, erro), cx);
                        }
                    }))
                    .into_any_element(),
            );
        }
        let id_x = id.clone();
        // O topo do canal: 16 dos lados (o X na mesma coluna do canal e das Ideias) e o mesmo fio.
        let cabecalho = h_flex()
            .flex_none()
            .w_full()
            .min_h(r(56.))
            .px(esp::E16)
            .py(esp::E6)
            .gap(esp::E12)
            .border_b_1()
            .border_color(Cores::linha())
            .child(div().flex_none().size(r(36.)).rounded(raio::de(36.)).bg(Cores::cartao_elevado()).flex().items_center().justify_center().text_color(Cores::destaque_texto()).child(super::componentes::icone(Lucide::Workflow, 18., window)))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    // O campo do kit tem 12 de folga dos lados (em px, sem o zoom): o nome e o
                    // estado começam na mesma coluna, a 12 do símbolo.
                    .ml(px(-12.))
                    .child(div().titulo_cartao().child(Input::new(nome).appearance(false)))
                    .child(div().px(px(12.)).metadado().text_color(if esperando { Cores::espera() } else { Cores::tenue() }).child(estado_do_fluxo(fluxo, m))),
            )
            .children(acoes)
            .child(botao_icone("apagar-fluxo", Lucide::Trash, tr!("Apagar o fluxo"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(move |this, _, window, cx| {
                this.motor.update(cx, |m, cx| m.apagar_fluxo(&id_x, cx));
                this.escolher(None, window, cx);
            })))
            .child(botao_icone("fechar-time", Lucide::X, tr!("Voltar às conversas (Esc)"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(|this, _, window, cx| this.fechar(window, cx))));

        // O nó do gatilho: sem hora, todo dia, dias úteis ou a cada tanto.
        let uteis = fluxo.horario.as_ref().is_some_and(|h| h.dias == [0, 1, 2, 3, 4]);
        let quando = match (fluxo.com_hora, fluxo.a_cada.is_some(), uteis) {
            (false, ..) => 0,
            (true, true, _) => 3,
            (true, false, false) => 1,
            (true, false, true) => 2,
        };
        let (motor_h, id_h) = (self.motor.clone(), id.clone());
        let escolha_da_hora = ControleSegmentado::new("hora-do-fluxo", [Segmento::new(tr!("Sem hora")), Segmento::new(tr!("Todo dia")), Segmento::new(tr!("Dias úteis")), Segmento::new(tr!("A cada"))], quando, move |n, _, cx| {
            motor_h.update(cx, |m, cx| {
                if n == 3 {
                    let minutos = m.time().fluxo(&id_h).and_then(|f| f.a_cada).unwrap_or(30);
                    m.marcar_intervalo_do_fluxo(&id_h, minutos, cx);
                    return;
                }
                let mut horario = m.time().fluxo(&id_h).and_then(|f| f.horario.clone()).unwrap_or(Horario { hora: 8, minuto: 0, dias: Vec::new() });
                horario.dias = if n == 2 { vec![0, 1, 2, 3, 4] } else { Vec::new() };
                m.marcar_hora_do_fluxo(&id_h, n > 0, horario, cx);
            });
        })
        .with_size(Size::Small);
        let proxima = match fluxo.horario.as_ref().filter(|_| fluxo.com_hora && fluxo.a_cada.is_none()) {
            _ if fluxo.com_hora && fluxo.a_cada.is_some() => tr!("Roda a cada {tempo}. Com o Vitral fechado, roda uma vez ao abrir.", tempo = intervalo_escrito(fluxo.a_cada.unwrap_or_default())),
            Some(horario) => {
                use chrono::Datelike as _;
                let local = crate::modelo::no_fuso_local(crate::modelo::agora() as i64);
                let hoje = (local.year(), local.ordinal());
                match horario.dias_ate_rodar(local.weekday().num_days_from_monday() as u8, fluxo.dia_da_ultima == Some(hoje)) {
                    0 => tr!("Roda hoje às {hora}. Com o Vitral fechado na hora, roda ao abrir.", hora = horario.escrito()),
                    1 => tr!("Roda amanhã às {hora}.", hora = horario.escrito()),
                    dias => tr!("Roda em {dias} dias, às {hora}.", dias = dias, hora = horario.escrito()),
                }
            }
            None => tr!("Roda pelo “Rodar agora” ou pela linha de comando."),
        };
        let gatilho = no_do_fluxo(Lucide::Zap, tr!("Gatilho"), None, None, window).child(
            v_flex()
                .gap(esp::E12)
                .child(escolha_da_hora)
                .children(fluxo.com_hora.then(|| {
                    h_flex()
                        .gap(esp::E8)
                        .child(div().flex_none().metadado().text_color(Cores::tenue()).child(if fluxo.a_cada.is_some() { tr!("A cada") } else { tr!("Às") }))
                        .child(div().w(r(96.)).child(Input::new(if fluxo.a_cada.is_some() { intervalo } else { hora }).small()))
                }))
                .child(h_flex().gap(esp::E6).items_start().child(div().flex_none().pt(px(2.)).text_color(Cores::tenue()).child(super::componentes::icone(Lucide::Clock, 13., window))).child(div().flex_1().min_w_0().metadado().text_color(Cores::tenue()).child(proxima)))
                .child(div().px(esp::E8).py(esp::E6).rounded(raio::controle()).bg(Cores::preto()).mono_pequeno().text_color(Cores::tenue()).child(format!("vitral --fluxo \"{}\"", fluxo.nome))),
        );

        // As etapas em grupos: a primeira de cada grupo e as que rodam junto com ela.
        let mut grupos: Vec<Vec<usize>> = Vec::new();
        for (n, etapa) in fluxo.etapas.iter().enumerate() {
            match grupos.last_mut() {
                Some(grupo) if etapa.junto && n > 0 => grupo.push(n),
                _ => grupos.push(vec![n]),
            }
        }
        let no_da_etapa = |n: usize, etapa: &Etapa, largura: f32| -> AnyElement {
            let mut opcoes: Vec<Opcao> = m.time().bots.iter().map(|b| Opcao::new(b.id.clone(), b.nome.clone())).collect();
            if m.time().bot(&etapa.bot).is_none() {
                opcoes.insert(0, Opcao::new("", tr!("Escolha o bot")));
            }
            let bot_da_etapa = m.time().bot(&etapa.bot);
            let atual = if bot_da_etapa.is_some() { etapa.bot.clone() } else { String::new() };
            let (motor_b, id_b) = (self.motor.clone(), id.clone());
            // Com a passada andando, o bot de cada etapa não troca: a etapa em curso é fechada
            // pelo chat do bot dela, e trocá-lo no meio deixava o fluxo preso.
            let escolha_do_bot = if viva {
                div().rotulo().text_color(Cores::texto()).child(bot_da_etapa.map(|b| b.nome.clone()).unwrap_or_default()).into_any_element()
            } else {
                menu_escolha_campo(
                    SharedString::from(format!("bot-da-etapa-{n}")),
                    Anchor::TopLeft,
                    opcoes,
                    &atual,
                    move |valor, _, cx| {
                        motor_b.update(cx, |m, cx| {
                            m.mudar_fluxo(
                                &id_b,
                                |f| {
                                    if let Some(e) = f.etapas.get_mut(n) {
                                        e.bot = valor;
                                    }
                                },
                                cx,
                            )
                        });
                    },
                    window,
                    cx,
                )
            };
            let id_t = id.clone();
            let tirar = (fluxo.etapas.len() > 1 && !viva).then(|| {
                botao_icone(SharedString::from(format!("tirar-etapa-{n}")), Lucide::X, tr!("Tirar a etapa"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(move |this, _, window, cx| {
                    this.motor.update(cx, |m, cx| {
                        m.mudar_fluxo(
                            &id_t,
                            |f| {
                                if n < f.etapas.len() {
                                    f.etapas.remove(n);
                                }
                            },
                            cx,
                        )
                    });
                    this.escolher(Some(Escolha::Fluxo(id_t.clone())), window, cx);
                }))
            });
            // As duas chaves da etapa: esperar você antes (só a primeira de um grupo: as que rodam
            // juntas seguem a dela) e rodar junto com a anterior (a primeira não tem anterior).
            let chave = |nome: String, ligada: bool, texto: SharedString, mudar: fn(&mut Etapa, bool)| {
                let (motor_c, id_c) = (self.motor.clone(), id.clone());
                botao_fantasma(SharedString::from(nome), Some(if ligada { Lucide::CircleCheckBig } else { Lucide::Circle }.into()), texto, TamanhoBotao::Linha, window, cx).on_click(move |_, _, cx| {
                    motor_c.update(cx, |m, cx| {
                        m.mudar_fluxo(
                            &id_c,
                            |f| {
                                if let Some(e) = f.etapas.get_mut(n) {
                                    mudar(e, !ligada);
                                }
                            },
                            cx,
                        )
                    });
                })
            };
            let espera = (!etapa.junto && !viva).then(|| chave(format!("aprovar-da-etapa-{n}"), etapa.aprovar, tr!("Espera você antes"), |e, v| e.aprovar = v));
            let junto = (n > 0 && !viva).then(|| chave(format!("junto-da-etapa-{n}"), etapa.junto, tr!("Junto com a anterior"), |e, v| e.junto = v));
            // O que a etapa devolveu na última passada.
            let devolvidos = corrida.and_then(|c| c.campos.get(&n)).filter(|c| !c.is_empty()).map(|c| div().metadado().text_color(Cores::tenue()).child(campos_escritos(c)));
            let saida = corrida.and_then(|c| c.saidas.get(n)).filter(|s| !s.is_empty()).map(|s| {
                v_flex()
                    .gap(esp::E4)
                    .px(esp::E12)
                    .py(esp::E8)
                    .rounded(raio::controle())
                    .bg(Cores::preto())
                    .child(div().metadado().text_color(Cores::apagado()).child(tr!("Última resposta")))
                    .child(div().text_size(r(12.5)).line_height(r(18.)).text_color(Cores::tenue()).line_clamp(6).child(s.clone()))
            });
            let situacao = corrida.and_then(|c| {
                if esperando && c.etapa == n {
                    Some((tr!("espera você"), Cores::espera()))
                } else if c.estado == EstadoDaCorrida::Rodando && c.pendentes.contains(&n) {
                    Some((tr!("rodando"), Cores::destaque_texto()))
                } else if c.puladas.contains(&n) {
                    Some((tr!("pulada"), Cores::apagado()))
                } else {
                    None
                }
            });
            let rodando = situacao.as_ref().is_some_and(|(_, cor)| *cor == Cores::destaque_texto());
            let rosto_da_etapa = bot_da_etapa.map(|b| rosto(b, 22., olhar_do_bot(b, m)).into_any_element());
            no_do_fluxo(Lucide::Bot, tr!("Etapa {n}", n = n + 1), situacao, rodando.then(Cores::destaque), window)
                .w(r(largura))
                .child(h_flex().gap(esp::E8).children(rosto_da_etapa).child(escolha_do_bot).child(div().flex_1()).children(tirar))
                .children(pedidos.get(n).map(Textarea::new))
                .child(
                    v_flex()
                        .gap(esp::E6)
                        // Com rótulo: o campo preenchido perde a dica de dentro.
                        .children(condicoes.get(n).map(|campo| h_flex().gap(esp::E8).child(div().flex_none().w(r(52.)).metadado().text_color(Cores::tenue()).child(tr!("Só se"))).child(div().flex_1().min_w_0().child(Input::new(campo).small()))))
                        .children(campos_das_etapas.get(n).map(|campo| h_flex().gap(esp::E8).child(div().flex_none().w(r(52.)).metadado().text_color(Cores::tenue()).child(tr!("Campos"))).child(div().flex_1().min_w_0().child(Input::new(campo).small())))),
                )
                .children((espera.is_some() || junto.is_some()).then(|| h_flex().flex_wrap().gap(esp::E4).children(espera).children(junto)))
                .children(saida)
                .children(devolvidos)
                .into_any_element()
        };
        let mut quadro: Vec<AnyElement> = vec![gatilho.into_any_element()];
        for grupo in &grupos {
            let primeira = grupo[0];
            let Some(etapa) = fluxo.etapas.get(primeira) else { continue };
            quadro.push(ligacao());
            // A aprovação antes da etapa vira um nó próprio, como no OpenBot.
            if etapa.aprovar {
                let espera_aqui = esperando && corrida.is_some_and(|c| c.etapa == primeira);
                let (motor_a, alvo) = (self.motor.clone(), id.clone());
                quadro.push(
                    no_do_fluxo(Lucide::Hand, tr!("Aprovação"), espera_aqui.then(|| (tr!("espera você"), Cores::espera())), espera_aqui.then(Cores::espera), window)
                        .child(
                            h_flex()
                                .gap(esp::E8)
                                .child(div().flex_1().min_w_0().text_size(r(13.)).line_height(r(19.)).text_color(Cores::texto()).child(tr!("Espera você aprovar antes da etapa {n}.", n = primeira + 1)))
                                .children(espera_aqui.then(|| {
                                    botao_primario("aprovar-no-no", Some(Lucide::CircleCheckBig.into()), tr!("Aprovar"), TamanhoBotao::Linha, window, cx).on_click(move |_, _, cx| motor_a.update(cx, |m, cx| m.aprovar_etapa(&alvo, cx)))
                                })),
                        )
                        .into_any_element(),
                );
                quadro.push(ligacao());
            }
            let largura = match grupo.len() {
                1 => LARGURA_DO_NO,
                2 => 340.,
                _ => 280.,
            };
            let nos: Vec<AnyElement> = grupo.iter().filter_map(|n| fluxo.etapas.get(*n).map(|e| no_da_etapa(*n, e, largura))).collect();
            if grupo.len() > 1 {
                quadro.push(
                    v_flex()
                        .items_center()
                        .gap(esp::E6)
                        .child(div().metadado().text_color(Cores::tenue()).child(tr!("Rodam juntas")))
                        .child(h_flex().items_start().justify_center().flex_wrap().gap(esp::E16).children(nos))
                        .into_any_element(),
                );
            } else {
                quadro.extend(nos);
            }
        }
        let id_m = id.clone();
        if !viva {
            quadro.push(ligacao());
            quadro.push(
                h_flex()
                    .id("nova-etapa")
                    .w(r(LARGURA_DO_NO))
                    .h(r(44.))
                    .justify_center()
                    .gap(esp::E8)
                    .rounded(raio::cartao())
                    .border_1()
                    .border_dashed()
                    .border_color(Cores::borda_forte())
                    .text_color(Cores::tenue())
                    .cursor_pointer()
                    .hover(|d| d.bg(Cores::hover()).text_color(Cores::texto()))
                    .child(super::componentes::icone(Lucide::Plus, 14., window))
                    .child(div().rotulo().child(tr!("Adicionar etapa")))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.motor.update(cx, |m, cx| {
                            let bot = m.time().bots.first().map(|b| b.id.clone()).unwrap_or_default();
                            m.mudar_fluxo(&id_m, |f| f.etapas.push(Etapa { bot, ..Default::default() }), cx)
                        });
                        this.escolher(Some(Escolha::Fluxo(id_m.clone())), window, cx);
                    }))
                    .into_any_element(),
            );
        }
        if fluxo.etapas.len() > 1 {
            quadro.push(
                div()
                    .w(r(LARGURA_DO_NO))
                    .pt(esp::E8)
                    .text_center()
                    .metadado()
                    .text_color(Cores::apagado())
                    .child(tr!("Cada etapa recebe o que a anterior devolveu. No pedido, {marca} vira o resultado da etapa 1 e {campo}, um campo dela.", marca = "{{1}}", campo = "{{1.total}}"))
                    .into_any_element(),
            );
        }
        // As passadas que já acabaram, a mais nova em cima.
        let passadas: Vec<AnyElement> = fluxo
            .passadas
            .iter()
            .rev()
            .take(PASSADAS_A_VISTA)
            .map(|p| {
                let (estado, cor) = estado_da_passada(p);
                v_flex()
                    .gap(esp::E2)
                    .child(
                        h_flex()
                            .gap(esp::E8)
                            .child(div().flex_none().metadado().text_color(Cores::tenue()).child(format!("{} {}", data_curta(p.comecou_em), hora_local(p.comecou_em))))
                            .child(div().flex_none().metadado().text_color(cor).child(estado))
                            .child(div().flex_none().metadado().text_color(Cores::apagado()).child(super::componentes::duracao_curta(p.terminou_em.saturating_sub(p.comecou_em)))),
                    )
                    .children((!p.resumo.is_empty()).then(|| div().text_size(r(12.5)).line_height(r(18.)).text_color(Cores::tenue()).line_clamp(2).child(p.resumo.clone())))
                    .into_any_element()
            })
            .collect();
        if !passadas.is_empty() {
            quadro.push(div().h(r(16.)).into_any_element());
            quadro.push(no_do_fluxo(Lucide::RotateCcwClock, tr!("Passadas"), None, None, window).gap(esp::E12).children(passadas).into_any_element());
        }
        v_flex()
            .size_full()
            .child(cabecalho)
            // A condição ou os campos mal escritos: o fluxo não roda até consertar.
            .children(fluxo.erro_de_escrita().map(|erro| div().flex_none().px(esp::E24).py(esp::E8).metadado().text_color(Cores::vermelho()).child(erro)))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(pontos_do_quadro())
                    .child(div().id("quadro-do-fluxo").absolute().inset_0().overflow_y_scroll().child(v_flex().w_full().items_center().px(esp::E24).py(esp::E32).children(quadro))),
            )
            .into_any_element()
    }

    /// Sem nada escolhido: o que é isto e por onde começar.
    fn tela_vazia(&self, m: &Motor, window: &Window, cx: &Context<Self>) -> AnyElement {
        let sem_bots = m.time().bots.is_empty();
        v_flex()
            .w_full()
            .max_w(r(560.))
            .gap(esp::E12)
            .child(div().text_size(r(18.)).line_height(r(24.)).font_weight(FontWeight::SEMIBOLD).text_color(Cores::forte()).child(tr!("O seu time de bots")))
            .child(div().text_size(r(13.)).line_height(r(20.)).text_color(Cores::tenue()).child(tr!(
                "Um bot é um agente com nome, instruções e pasta próprios. Eles passam pedidos entre si, respondem num canal e fazem as etapas de um fluxo, com a sua aprovação e na hora que você marcar."
            )))
            .children(sem_bots.then(|| {
                let configurando = self.modo == Modo::Configurar;
                h_flex().child(botao_primario("primeiro-bot", Some(Lucide::Plus.into()), tr!("Criar o primeiro bot"), TamanhoBotao::Controle, window, cx).on_click(cx.listener(move |this, _, window, cx| {
                    if configurando {
                        let id = this.motor.update(cx, |m, cx| m.novo_bot(cx));
                        this.escolher(Some(Escolha::Bot(id)), window, cx);
                    } else {
                        this.escolher(Some(Escolha::NovoBot), window, cx);
                    }
                })))
            }))
            .into_any_element()
    }
}

impl Render for TelaDoTime {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let motor = self.motor.clone();
        let m = motor.read(cx);
        let time = m.time();
        // O canal, no lugar das conversas, é uma conversa: a altura inteira, sem a rolagem de fora
        // (as falas rolam por dentro, com a caixa presa embaixo).
        if self.modo == Modo::Usar
            && let Some(Escolha::Canal(id)) = &self.escolha
            && let Some(canal) = time.canal(id)
        {
            let tela = self.tela_do_canal(canal, m, window, cx);
            return self.moldura(tela, window, cx);
        }
        // O fluxo também: é um quadro, com o cabeçalho e o × dele, e os nós rolam por dentro.
        if self.modo == Modo::Usar
            && let Some(Escolha::Fluxo(id)) = &self.escolha
            && let Some(fluxo) = time.fluxo(id)
        {
            let tela = self.tela_do_fluxo(fluxo, &self.campos, m, window, cx);
            return self.moldura(tela, window, cx);
        }
        let detalhe = match &self.escolha {
            Some(Escolha::NovoBot) => Some(self.tela_do_bot_novo(m, window, cx)),
            Some(Escolha::Bot(id)) => time.bot(id).map(|b| self.tela_do_bot(b, &self.campos, m, window, cx)),
            Some(Escolha::Canal(id)) => time.canal(id).map(|c| self.tela_do_canal(c, m, window, cx)),
            Some(Escolha::Fluxo(id)) => time.fluxo(id).map(|f| self.tela_do_fluxo(f, &self.campos, m, window, cx)),
            None => None,
        }
        .unwrap_or_else(|| self.tela_vazia(m, window, cx));
        if self.modo == Modo::Configurar {
            // Nas Configurações: a lista dos bots e, ao lado, os campos do escolhido. A altura é
            // a do conteúdo (o diálogo rola).
            return h_flex().w_full().items_start().child(self.lista_de_bots(m, window, cx)).child(div().flex_1().min_w_0().child(detalhe)).into_any_element();
        }
        // No lugar das conversas: o fluxo ou o bot novo, com o × de voltar.
        let tela = div()
            .id("detalhe-do-time")
            .relative()
            .size_full()
            .overflow_y_scroll()
            .p(esp::E24)
            .child(detalhe)
            .child(div().absolute().top(esp::E12).right(esp::E12).child(
                botao_icone("fechar-time", Lucide::X, tr!("Voltar às conversas (Esc)"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(|this, _, window, cx| this.fechar(window, cx))),
            ))
            .into_any_element();
        self.moldura(tela, window, cx)
    }
}

impl TelaDoTime {
    /// O Esc volta às conversas, mas só com o foco na tela: com o foco num campo (uma fala pela
    /// metade no canal), o primeiro Esc só sai do campo. Trocar de vista sobe de leve.
    fn moldura(&self, tela: AnyElement, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        // Em cima, os bots que estão numa página, ao vivo (no uso, não nas Configurações).
        let navegando = (self.modo == Modo::Usar).then(|| super::navegador::faixa_dos_bots_navegando(self.motor.read(cx), self.janela.clone(), window)).flatten();
        let tela = match navegando {
            Some(faixa) => v_flex().size_full().child(faixa).child(div().flex_1().min_h_0().child(tela)).into_any_element(),
            None => tela,
        };
        div()
            .size_full()
            .track_focus(&self.foco)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                if ev.keystroke.key == "escape" {
                    cx.stop_propagation();
                    if this.foco.is_focused(window) {
                        this.fechar(window, cx);
                    } else {
                        window.focus(&this.foco, cx);
                    }
                }
            }))
            .child(super::movimento::subir(div().size_full().child(tela), "time-entra", super::movimento::De::Baixo))
            .into_any_element()
    }
}

impl Janela {
    /// O item Bots da lista: a lista passa a mostrar os bots, os canais e os fluxos. Sem bot
    /// nenhum ainda, o lugar das conversas explica o que são e leva a criar o primeiro.
    pub(super) fn abrir_aba_dos_bots(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.quadro, self.time) = (None, None);
        if self.aba != super::AbaLateral::Bots {
            self.trocar_aba(super::AbaLateral::Bots, window, cx);
        }
        if self.motor.as_ref().is_some_and(|m| m.read(cx).time().bots.is_empty()) {
            self.abrir_no_time(None, window, cx);
        }
        self.vista_da_lista.update(cx, |_, cx| cx.notify());
        cx.notify();
    }

    /// A conversa com um bot, no lugar das conversas (a lista fica na aba dos bots).
    pub(super) fn abrir_bot(&mut self, bot: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(motor) = self.motor.clone() else {
            return;
        };
        match motor.update(cx, |m, cx| m.chat_do_bot(bot, cx)) {
            Ok(chat) => {
                (self.quadro, self.time) = (None, None);
                if self.aba != super::AbaLateral::Bots {
                    self.trocar_aba(super::AbaLateral::Bots, window, cx);
                }
                self.selecionar(Some(chat), window, cx);
                self.vista_da_lista.update(cx, |_, cx| cx.notify());
            }
            Err(erro) => window.push_notification(aviso(Tom::Erro, tr!("Não abriu o chat do bot: {erro}", erro = erro)), cx),
        }
    }

    /// Um canal ou um fluxo (ou a explicação, sem nada escolhido) no lugar das conversas.
    pub(super) fn abrir_no_time(&mut self, escolha: Option<Escolha>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(motor) = self.motor.clone() else {
            return;
        };
        self.quadro = None;
        let janela = cx.entity().downgrade();
        self.time = Some(cx.new(|cx| TelaDoTime::new(motor, janela, Modo::Usar, escolha, window, cx)));
        self.vista_da_lista.update(cx, |_, cx| cx.notify());
        cx.notify();
    }

    /// O que a tela do time mostra agora (a lista marca a linha).
    pub(super) fn escolha_no_time(&self, cx: &App) -> Option<Escolha> {
        self.time.as_ref().and_then(|t| t.read(cx).escolha().cloned())
    }

    /// `VITRAL_TELA=bots` (ou `bots:canal`, `bots:fluxo`, `bots:config`): a bancada abre a aba dos
    /// bots já numa tela, para as capturas sem clicar.
    pub(super) fn tela_da_bancada(&mut self, qual: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.abrir_aba_dos_bots(window, cx);
        let Some(motor) = self.motor.clone() else {
            return;
        };
        let (canal, fluxo, bot) = {
            let time = motor.read(cx).time();
            (time.canais.first().map(|c| c.id.clone()), time.fluxos.first().map(|f| f.id.clone()), time.bots.first().map(|b| b.id.clone()))
        };
        match qual {
            "canal" => self.abrir_no_time(canal.map(Escolha::Canal), window, cx),
            "novo" => self.abrir_no_time(Some(Escolha::NovoBot), window, cx),
            "fluxo" => self.abrir_no_time(fluxo.map(Escolha::Fluxo), window, cx),
            // O diálogo só abre depois de a janela montar a raiz dela: no quadro seguinte.
            "config" => cx.on_next_frame(window, |this, window, cx| this.configurar_bots(None, window, cx)),
            "bot" => {
                if let Some(bot) = bot {
                    self.abrir_bot(&bot, window, cx);
                }
            }
            // `bots:navegando:<endereço>`: a página abre na aba do primeiro bot com chat, e o
            // canal fica à vista com a faixa dos bots navegando em cima.
            _ if qual.starts_with("navegando") => {
                let endereco = std::env::var("VITRAL_TELA").ok().and_then(|t| t.split_once("navegando:").map(|(_, e)| e.to_string())).unwrap_or_default();
                let chat = motor.read(cx).time().bots.iter().find_map(|b| b.chat.clone());
                if let Some(chat) = chat.filter(|_| !endereco.is_empty()) {
                    motor.update(cx, |m, cx| m.abrir_na_aba_do_chat(&chat, &endereco, cx));
                }
                self.abrir_no_time(canal.map(Escolha::Canal), window, cx);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod testes {
    use super::{chave_da_ia, ler_chave_da_ia, opcoes_de_ia};
    use crate::modelo::Agente;

    #[test]
    fn a_ia_vai_e_volta_pela_chave_do_menu() {
        assert_eq!(chave_da_ia(Agente::Codex, None), "codex|");
        assert_eq!(ler_chave_da_ia(&chave_da_ia(Agente::Claude, Some("opus"))), Some((Agente::Claude, Some("opus".into()))));
        assert_eq!(ler_chave_da_ia("codex|"), Some((Agente::Codex, None)));
        assert_eq!(ler_chave_da_ia("gpt"), None);
        assert_eq!(ler_chave_da_ia("ninguem|x"), None);
    }

    #[test]
    fn o_menu_da_ia_tem_o_padrao_e_os_modelos_de_cada_agente() {
        let opcoes = opcoes_de_ia(Agente::Claude, Some("claude-velho-1"));
        let chaves: Vec<&str> = opcoes.iter().map(|o| o.valor.as_str()).collect();
        // O Claude sempre está: o padrão, as famílias e o modelo de antes que saiu da lista.
        assert_eq!(&chaves[..6], ["claude|", "claude|fable", "claude|opus", "claude|sonnet", "claude|haiku", "claude|claude-velho-1"]);
        assert!(opcoes.iter().all(|o| o.grupo.is_some() && o.simbolo.is_some() && o.no_chip.is_some()));
        assert_eq!(opcoes[2].no_chip.as_deref(), Some("Claude · Opus"));
    }
}
