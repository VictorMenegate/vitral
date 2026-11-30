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
    Sizable as _, Size, WindowExt as _, h_flex,
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{
    Janela,
    componentes::{
        ControleSegmentado, Segmento, TamanhoBotao, Tom, aviso, botao_fantasma, botao_icone, botao_perigo, botao_primario,
        Marca, Simbolo,
        rosto::{Olhar, rosto_do_bot},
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
    Bot { nome: Entity<InputState>, instrucoes: Entity<TextareaState>, memoria: Entity<TextareaState> },
    Canal { nome: Entity<InputState>, fala: Entity<InputState> },
    Fluxo { nome: Entity<InputState>, hora: Entity<InputState>, intervalo: Entity<InputState>, pedidos: Vec<Entity<TextareaState>>, condicoes: Vec<Entity<InputState>>, campos: Vec<Entity<InputState>> },
}

pub(super) struct TelaDoTime {
    motor: Entity<Motor>,
    janela: WeakEntity<Janela>,
    modo: Modo,
    escolha: Option<Escolha>,
    campos: Campos,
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
fn olhar_do_bot(bot: &Bot, m: &Motor) -> Olhar {
    match bot.chat.as_deref().map(|c| m.execucao(c)) {
        Some(Execucao::Rodando { .. }) => Olhar::Trabalhando,
        Some(Execucao::EsperandoVoce) => Olhar::EsperandoVoce,
        Some(Execucao::Erro(_)) => Olhar::ComErro,
        _ => Olhar::Parado,
    }
}

impl TelaDoTime {
    pub(super) fn new(motor: Entity<Motor>, janela: WeakEntity<Janela>, modo: Modo, escolha: Option<Escolha>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // O motor mudou (um bot respondeu, uma etapa andou): a tela redesenha.
        let ao_mudar = cx.observe(&motor, |_, _, cx| cx.notify());
        // Nas Configurações, sem bot pedido, o primeiro já vem escolhido.
        let escolha = escolha.or_else(|| (modo == Modo::Configurar).then(|| motor.read(cx).time().bots.first().map(|b| Escolha::Bot(b.id.clone()))).flatten());
        let mut tela = TelaDoTime { motor, janela, modo, escolha: None, campos: Campos::Nada, foco: cx.focus_handle(), _assinaturas: vec![ao_mudar] };
        let no_canal = matches!(escolha, Some(Escolha::Canal(_)));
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
                    let (a, b) = (id.clone(), id.clone());
                    self.ligar(&nome, window, cx, move |m, t, cx| m.mudar_bot(&a, |x| x.nome = t, cx));
                    self.ligar_texto(&instrucoes, window, cx, move |m, t, cx| m.mudar_bot(&b, |x| x.instrucoes = t, cx));
                    Campos::Bot { nome, instrucoes, memoria }
                }
            },
            Some(Escolha::Canal(id)) => match self.motor.read(cx).time().canal(id).cloned() {
                None => Campos::Nada,
                Some(canal) => {
                    let nome = linha(canal.nome.clone(), tr!("Nome"), window, cx);
                    let fala = linha(String::new(), tr!("Escreva para o canal (Enter manda; @nome fala com um bot só)"), window, cx);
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
                    .child(rosto_do_bot(&b.id, 20., olhar_do_bot(b, m)))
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
        let Campos::Bot { nome, instrucoes, memoria } = campos else {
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
        v_flex()
            .w_full()
            .max_w(r(760.))
            .gap(esp::E16)
            .child(
                h_flex()
                    .flex_wrap()
                    .gap(esp::E8)
                    .child(rosto_do_bot(&bot.id, 40., olhar_do_bot(bot, m)))
                    .child(div().flex_1().min_w(r(180.)).child(Input::new(nome)))
                    .child(
                        botao_primario("conversar-com-o-bot", Some(Lucide::MessageSquare.into()), tr!("Conversar"), TamanhoBotao::Controle, window, cx)
                            .on_click(cx.listener(move |this, _, window, cx| this.conversar(&id_c, window, cx))),
                    )
                    .child(botao_perigo("apagar-bot", Some(Lucide::Trash.into()), tr!("Apagar"), TamanhoBotao::Controle, window, cx).on_click(cx.listener(move |this, _, window, cx| {
                        this.motor.update(cx, |m, cx| m.apagar_bot(&id_x, cx));
                        this.escolher(None, window, cx);
                    }))),
            )
            .child(v_flex().gap(esp::E4).child(Self::rotulo(tr!("Instruções"))).child(Textarea::new(instrucoes)))
            .child(
                v_flex()
                    .gap(esp::E4)
                    .child(Self::rotulo(tr!("Memória")))
                    .child(Textarea::new(memoria))
                    .child(Self::dica(tr!("O que o bot guardou para as próximas conversas. Ele revê sozinho a cada 10 turnos."))),
            )
            .child(
                v_flex()
                    .gap(esp::E12)
                    .child(Self::linha_rotulada(tr!("IA"), ia.into_any_element(), None))
                    .child(Self::linha_rotulada(
                        tr!("Reservas"),
                        v_flex()
                            .gap(esp::E6)
                            .children(linhas_de_reserva)
                            .children(nova_reserva.map(|b| h_flex().child(b)))
                            .into_any_element(),
                        Some(tr!("Quando o plano bate o limite, o bot passa para a próxima da lista e repete o turno.")),
                    ))
                    .children(bot.volta_da_reserva(crate::motor::VOLTA_DA_RESERVA).zip(bot.na_reserva_desde).map(|(volta, desde)| {
                        let (motor, alvo) = (self.motor.clone(), bot.id.clone());
                        // No mesmo dia basta a hora; o limite da semana volta noutro dia.
                        let quando = if data_curta(volta) == data_curta(crate::modelo::agora()) { hora_local(volta) } else { format!("{} {}", data_curta(volta), hora_local(volta)) };
                        Self::linha_rotulada(
                            SharedString::default(),
                            h_flex()
                                .flex_wrap()
                                .gap(esp::E8)
                                .child(div().metadado().text_color(Cores::espera()).child(tr!("Na reserva desde {hora}. Volta sozinho às {volta}.", hora = hora_local(desde), volta = quando)))
                                .child(
                                    botao_fantasma("voltar-da-reserva", None, tr!("Voltar agora"), TamanhoBotao::Linha, window, cx)
                                        .on_click(move |_, _, cx| motor.update(cx, |m, cx| m.voltar_da_reserva(&alvo, cx))),
                                )
                                .into_any_element(),
                            None,
                        )
                    }))
                    .child(Self::linha_rotulada(
                        tr!("Pasta"),
                        pasta,
                        bot.chat.is_some().then(|| tr!("A IA nova vale no próximo turno do bot. Mudar a pasta abre um chat novo para ele.")),
                    ))
                    .child(Self::linha_rotulada(
                        tr!("Permissão"),
                        h_flex().child(permissao).into_any_element(),
                        Some(if bot.solto { tr!("Este bot age sem pedir a você: comandos e edições saem direto.") } else { tr!("Este bot pede a você antes de rodar comandos, usar o navegador ou acordar um bot solto.") }),
                    )),
            )
            .into_any_element()
    }

    fn tela_do_canal(&self, canal: &Canal, campos: &Campos, m: &Motor, window: &Window, cx: &Context<Self>) -> AnyElement {
        let Campos::Canal { nome, fala } = campos else {
            return div().into_any_element();
        };
        let id = canal.id.clone();
        // Quem participa: um botão por bot, que entra ou sai no clique.
        let participantes: Vec<AnyElement> = m
            .time()
            .bots
            .iter()
            .map(|b| {
                let dentro = canal.bots.contains(&b.id);
                let (motor, canal_id, bot_id) = (self.motor.clone(), id.clone(), b.id.clone());
                let chave: SharedString = format!("bot-no-canal-{}", b.id).into();
                let simbolo = if dentro { Lucide::CircleCheckBig } else { Lucide::Circle };
                botao_fantasma(chave, Some(simbolo.into()), b.nome.clone(), TamanhoBotao::Linha, window, cx)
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
        let falas: Vec<AnyElement> = canal
            .falas
            .iter()
            .rev()
            .take(FALAS_A_VISTA)
            .map(|f| {
                let de_voce = f.de.is_empty();
                v_flex()
                    .gap(esp::E2)
                    .px(esp::E12)
                    .py(esp::E8)
                    .rounded(raio::controle())
                    .bg(if de_voce { Cores::balao() } else { Cores::cartao_elevado() })
                    .child(
                        h_flex()
                            .gap(esp::E8)
                            // A fala de um bot leva o rosto dele (o bot apagado fica só com o nome).
                            .children(m.time().achar_bot(&f.de).filter(|_| !de_voce).map(|b| rosto_do_bot(&b.id, 18., Olhar::Parado)))
                            .child(div().rotulo().text_color(if de_voce { Cores::texto() } else { Cores::destaque_texto() }).child(if de_voce { tr!("Você").to_string() } else { f.de.clone() }))
                            .child(div().metadado().text_color(Cores::apagado()).child(hora_local(f.quando))),
                    )
                    .child(div().text_size(r(13.)).line_height(r(19.)).text_color(Cores::texto()).child(f.texto.clone()))
                    .into_any_element()
            })
            .collect();
        let vazio = canal.falas.is_empty().then(|| Self::dica(tr!("Nada ainda. Escreva acima: os bots do canal respondem aqui.")));
        // Quem recebe a fala sem "@nome": todos, ou só o líder (que responde ou passa adiante).
        let lider = m.lider_do_canal(canal);
        let mut opcoes = vec![Opcao::new("", tr!("Todos respondem"))];
        opcoes.extend(canal.bots.iter().filter_map(|b| m.time().bot(b)).map(|b| Opcao::new(b.id.clone(), b.nome.clone())));
        let atual = lider.map(|b| b.id.clone()).unwrap_or_default();
        let (motor_l, id_l) = (self.motor.clone(), id.clone());
        let escolha_do_lider = menu_escolha(
            "lider-do-canal",
            Anchor::TopLeft,
            opcoes,
            &atual,
            &atual,
            move |valor, _, cx| motor_l.update(cx, |m, cx| m.mudar_canal(&id_l, |c| c.lider = Some(valor).filter(|v| !v.is_empty()), cx)),
            window,
            cx,
        );
        let dica_do_lider = match lider {
            Some(bot) => tr!("A fala sem @nome vai só para {nome}, que responde ou passa a um colega.", nome = bot.nome.clone()),
            None => tr!("A fala sem @nome vai para todos os bots do canal."),
        };
        let id_x = id.clone();
        v_flex()
            .w_full()
            .max_w(r(760.))
            .gap(esp::E16)
            .child(
                h_flex().gap(esp::E8).child(div().flex_1().min_w_0().child(Input::new(nome))).child(
                    botao_perigo("apagar-canal", Some(Lucide::Trash.into()), tr!("Apagar"), TamanhoBotao::Controle, window, cx).on_click(cx.listener(move |this, _, window, cx| {
                        this.motor.update(cx, |m, cx| m.apagar_canal(&id_x, cx));
                        this.escolher(None, window, cx);
                    })),
                ),
            )
            .child(
                v_flex()
                    .gap(esp::E4)
                    .child(Self::rotulo(tr!("Quem participa")))
                    .child(h_flex().flex_wrap().gap(esp::E4).children(participantes))
                    .children(m.time().bots.is_empty().then(|| Self::dica(tr!("Crie um bot primeiro.")))),
            )
            .children((canal.bots.len() > 1).then(|| {
                v_flex().gap(esp::E4).child(h_flex().flex_wrap().gap(esp::E8).child(Self::rotulo(tr!("Líder"))).child(escolha_do_lider)).child(Self::dica(dica_do_lider))
            }))
            .child(Input::new(fala))
            .children(vazio)
            .child(v_flex().gap(esp::E8).children(falas))
            .into_any_element()
    }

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
        // A hora marcada: sem hora, todo dia ou só nos dias úteis.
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

        let etapas: Vec<AnyElement> = fluxo
            .etapas
            .iter()
            .enumerate()
            .map(|(n, etapa)| {
                let mut opcoes: Vec<Opcao> = m.time().bots.iter().map(|b| Opcao::new(b.id.clone(), b.nome.clone())).collect();
                if m.time().bot(&etapa.bot).is_none() {
                    opcoes.insert(0, Opcao::new("", tr!("Escolha o bot")));
                }
                let atual = if m.time().bot(&etapa.bot).is_some() { etapa.bot.clone() } else { String::new() };
                let (motor_b, id_b) = (self.motor.clone(), id.clone());
                let chave: SharedString = format!("bot-da-etapa-{n}").into();
                // Com a passada andando, o bot de cada etapa não troca: a etapa em curso é fechada
                // pelo chat do bot dela, e trocá-lo no meio deixava o fluxo preso.
                let bot = if viva {
                    div().flex_none().rotulo().text_color(Cores::tenue()).child(m.time().bot(&etapa.bot).map(|b| b.nome.clone()).unwrap_or_default()).into_any_element()
                } else {
                    menu_escolha(
                    chave,
                    Anchor::TopLeft,
                    opcoes,
                    &atual,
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
                // "Junto": roda ao mesmo tempo que a anterior (a primeira não tem anterior).
                let junto = (n > 0 && !viva).then(|| {
                    let (motor_j, id_j, marcado) = (self.motor.clone(), id.clone(), etapa.junto);
                    botao_fantasma(SharedString::from(format!("junto-da-etapa-{n}")), Some(if marcado { Lucide::CircleCheckBig } else { Lucide::Circle }.into()), tr!("Junto com a anterior"), TamanhoBotao::Linha, window, cx).on_click(move |_, _, cx| {
                        motor_j.update(cx, |m, cx| {
                            m.mudar_fluxo(
                                &id_j,
                                |f| {
                                    if let Some(e) = f.etapas.get_mut(n) {
                                        e.junto = !marcado;
                                    }
                                },
                                cx,
                            )
                        });
                    })
                });
                let (motor_a, id_a) = (self.motor.clone(), id.clone());
                let chave_a: SharedString = format!("aprovar-da-etapa-{n}").into();
                let aprovar = ControleSegmentado::new(chave_a, [Segmento::new(tr!("Segue direto")), Segmento::new(tr!("Espera você"))], usize::from(etapa.aprovar), move |qual, _, cx| {
                    motor_a.update(cx, |m, cx| {
                        m.mudar_fluxo(
                            &id_a,
                            |f| {
                                if let Some(e) = f.etapas.get_mut(n) {
                                    e.aprovar = qual == 1;
                                }
                            },
                            cx,
                        )
                    });
                })
                .with_size(Size::Small);
                let id_t = id.clone();
                let chave_t: SharedString = format!("tirar-etapa-{n}").into();
                let tirar = (fluxo.etapas.len() > 1 && !viva).then(|| {
                    botao_icone(chave_t, Lucide::X, tr!("Tirar a etapa"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(move |this, _, window, cx| {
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
                // O que a etapa devolveu na última passada.
                let devolvidos = corrida.and_then(|c| c.campos.get(&n)).filter(|c| !c.is_empty()).map(|c| div().metadado().text_color(Cores::tenue()).child(campos_escritos(c)));
                let saida = corrida.and_then(|c| c.saidas.get(n)).filter(|s| !s.is_empty()).map(|s| {
                    div()
                        .px(esp::E12)
                        .py(esp::E8)
                        .rounded(raio::controle())
                        .bg(Cores::flutuante())
                        .text_size(r(12.5))
                        .line_height(r(18.))
                        .text_color(Cores::tenue())
                        .line_clamp(8)
                        .child(s.clone())
                });
                let agora = corrida.and_then(|c| {
                    if esperando && c.etapa == n {
                        Some((tr!("espera você"), Cores::destaque_texto()))
                    } else if c.estado == EstadoDaCorrida::Rodando && c.pendentes.contains(&n) {
                        Some((tr!("rodando"), Cores::destaque_texto()))
                    } else {
                        c.puladas.contains(&n).then(|| (tr!("pulada"), Cores::tenue()))
                    }
                });
                let agora = agora.map(|(texto, cor)| div().metadado().text_color(cor).child(texto));
                v_flex()
                    .gap(esp::E8)
                    .p(esp::E12)
                    .rounded(raio::cartao())
                    .bg(Cores::cartao_elevado())
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap(esp::E8)
                            .child(Self::rotulo(tr!("Etapa {n}", n = n + 1)))
                            .child(bot)
                            // A que roda junto não tem aprovação própria: vale a da primeira do grupo.
                            .children((!etapa.junto).then_some(aprovar))
                            .children(junto)
                            .children(agora)
                            .child(div().flex_1())
                            .children(tirar),
                    )
                    .children(pedidos.get(n).map(Textarea::new))
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap(esp::E8)
                            // Com rótulo: o campo preenchido perde a dica de dentro.
                            .children(condicoes.get(n).map(|campo| h_flex().flex_1().min_w(r(240.)).gap(esp::E8).child(div().flex_none().metadado().text_color(Cores::tenue()).child(tr!("Só se"))).child(div().flex_1().child(Input::new(campo).small()))))
                            .children(campos_das_etapas.get(n).map(|campo| h_flex().flex_1().min_w(r(240.)).gap(esp::E8).child(div().flex_none().metadado().text_color(Cores::tenue()).child(tr!("Campos"))).child(div().flex_1().child(Input::new(campo).small())))),
                    )
                    .children(saida)
                    .children(devolvidos)
                    .into_any_element()
            })
            .collect();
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
        let historico = (!passadas.is_empty()).then(|| v_flex().gap(esp::E8).child(Self::rotulo(tr!("Passadas"))).children(passadas));
        let dica_das_etapas = (fluxo.etapas.len() > 1).then(|| Self::dica(tr!("Cada etapa recebe o que a anterior devolveu. No pedido, {marca} vira o resultado da etapa 1 e {campo}, um campo dela.", marca = "{{1}}", campo = "{{1.total}}")));
        let (id_m, id_x) = (id.clone(), id.clone());
        v_flex()
            .w_full()
            .max_w(r(760.))
            .gap(esp::E16)
            .child(
                h_flex()
                    .flex_wrap()
                    .gap(esp::E8)
                    .child(div().flex_1().min_w(r(160.)).child(Input::new(nome)))
                    .children(acoes)
                    .child(botao_perigo("apagar-fluxo", Some(Lucide::Trash.into()), tr!("Apagar"), TamanhoBotao::Controle, window, cx).on_click(cx.listener(move |this, _, window, cx| {
                        this.motor.update(cx, |m, cx| m.apagar_fluxo(&id_x, cx));
                        this.escolher(None, window, cx);
                    }))),
            )
            .child(div().metadado().text_color(if esperando { Cores::espera() } else { Cores::tenue() }).child(estado_do_fluxo(fluxo, m)))
            // A condição ou os campos mal escritos: o fluxo não roda até consertar.
            .children(fluxo.erro_de_escrita().map(|erro| div().metadado().text_color(Cores::vermelho()).child(erro)))
            .child(
                v_flex()
                    .gap(esp::E4)
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap(esp::E8)
                            .child(Self::rotulo(tr!("Hora marcada")))
                            .child(escolha_da_hora)
                            .children(fluxo.com_hora.then(|| div().w(r(88.)).child(Input::new(if fluxo.a_cada.is_some() { intervalo } else { hora }).small()))),
                    )
                    .child(Self::dica(match fluxo.horario.as_ref().filter(|_| fluxo.com_hora && fluxo.a_cada.is_none()) {
                        _ if fluxo.com_hora && fluxo.a_cada.is_some() => tr!("Roda a cada {tempo}. Com o Vitral fechado, roda uma vez ao abrir.", tempo = intervalo_escrito(fluxo.a_cada.unwrap_or_default())),
                        Some(horario) => {
                            use chrono::{Datelike as _};
                            let local = crate::modelo::no_fuso_local(crate::modelo::agora() as i64);
                            let hoje = (local.year(), local.ordinal());
                            match horario.dias_ate_rodar(local.weekday().num_days_from_monday() as u8, fluxo.dia_da_ultima == Some(hoje)) {
                                0 => tr!("Roda hoje às {hora}. Com o Vitral fechado na hora, roda ao abrir.", hora = horario.escrito()),
                                1 => tr!("Roda amanhã às {hora}.", hora = horario.escrito()),
                                dias => tr!("Roda em {dias} dias, às {hora}.", dias = dias, hora = horario.escrito()),
                            }
                        }
                        None => tr!("Roda pelo botão ou pelo comando {comando}", comando = format!("vitral --fluxo \"{}\"", fluxo.nome)),
                    })),
            )
            .children(etapas)
            .children((!viva).then(|| {
                h_flex().child(botao_fantasma("nova-etapa", Some(Lucide::Plus.into()), tr!("Etapa"), TamanhoBotao::Controle, window, cx).on_click(cx.listener(move |this, _, window, cx| {
                    this.motor.update(cx, |m, cx| {
                        let bot = m.time().bots.first().map(|b| b.id.clone()).unwrap_or_default();
                        m.mudar_fluxo(&id_m, |f| f.etapas.push(Etapa { bot, ..Default::default() }), cx)
                    });
                    this.escolher(Some(Escolha::Fluxo(id_m.clone())), window, cx);
                })))
            }))
            .children(dica_das_etapas)
            .children(historico)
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
                    let id = this.motor.update(cx, |m, cx| m.novo_bot(cx));
                    if configurando {
                        this.escolher(Some(Escolha::Bot(id)), window, cx);
                    } else {
                        // Os campos do bot moram nas Configurações.
                        let _ = this.janela.update(cx, |j, cx| j.configurar_bots(Some(id), window, cx));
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
        let detalhe = match &self.escolha {
            Some(Escolha::Bot(id)) => time.bot(id).map(|b| self.tela_do_bot(b, &self.campos, m, window, cx)),
            Some(Escolha::Canal(id)) => time.canal(id).map(|c| self.tela_do_canal(c, &self.campos, m, window, cx)),
            Some(Escolha::Fluxo(id)) => time.fluxo(id).map(|f| self.tela_do_fluxo(f, &self.campos, m, window, cx)),
            None => None,
        }
        .unwrap_or_else(|| self.tela_vazia(m, window, cx));
        if self.modo == Modo::Configurar {
            // Nas Configurações: a lista dos bots e, ao lado, os campos do escolhido. A altura é
            // a do conteúdo (o diálogo rola).
            return h_flex().w_full().items_start().child(self.lista_de_bots(m, window, cx)).child(div().flex_1().min_w_0().child(detalhe)).into_any_element();
        }
        // No lugar das conversas: o canal ou o fluxo, com o × de voltar. O Esc volta também, mas
        // só com o foco na tela: com o foco num campo (uma fala pela metade no canal), o primeiro
        // Esc só sai do campo. Trocar de vista sobe de leve, como as Ideias.
        let tela = div()
            .id("detalhe-do-time")
            .relative()
            .size_full()
            .overflow_y_scroll()
            .p(esp::E24)
            .child(detalhe)
            .child(div().absolute().top(esp::E12).right(esp::E12).child(
                botao_icone("fechar-time", Lucide::X, tr!("Voltar às conversas (Esc)"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(|this, _, window, cx| this.fechar(window, cx))),
            ));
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
        (self.quadro, self.time, self.navegador) = (None, None, None);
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
                (self.quadro, self.time, self.navegador) = (None, None, None);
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
        (self.quadro, self.navegador) = (None, None);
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
            "fluxo" => self.abrir_no_time(fluxo.map(Escolha::Fluxo), window, cx),
            // O diálogo só abre depois de a janela montar a raiz dela: no quadro seguinte.
            "config" => cx.on_next_frame(window, |this, window, cx| this.configurar_bots(None, window, cx)),
            "bot" => {
                if let Some(bot) = bot {
                    self.abrir_bot(&bot, window, cx);
                }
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
