//! A tela do time (o item **Bots** da lista), no lugar das conversas como as Ideias: à esquerda
//! os bots, os canais e os fluxos; à direita, o escolhido. O que ela mostra e grava é o
//! `crate::bots`, pelo motor (`motor/bots.rs`).
//!
//! - **Bot:** o nome, as instruções, o agente e o modelo, a pasta, o modelo reserva e se pede
//!   permissão. **Conversar** abre o chat dele.
//! - **Canal:** o nome, quem participa, o campo de escrever (o Enter manda; `@nome` fala com um
//!   bot só) e as falas, a mais nova em cima.
//! - **Fluxo:** o nome, a hora marcada, as etapas (o bot, o pedido e se espera a sua aprovação) e
//!   a passada em curso, com **Rodar agora**, **Aprovar** e **Parar**.
//!
//! Os campos de texto gravam a cada tecla, como na edição de uma ideia.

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
        ControleSegmentado, Segmento, TamanhoBotao, Tom, aviso, botao_fantasma, botao_icone, botao_perigo, botao_primario, icone,
        rosto::{Olhar, rosto_do_bot},
    },
    configuracoes::{Opcao, menu_escolha},
    dialogos::{com_til, nome_da_pasta},
};
use crate::{
    bots::{Bot, Canal, EstadoDaCorrida, Etapa, Fluxo, Horario, Reserva},
    modelo::{Agente, Execucao, hora_local},
    motor::Motor,
    tema::{Cores, Lucide, Tipo as _, esp, r, raio},
};

/// A largura da coluna da esquerda, a 100%.
const LARGURA_DA_LISTA: f32 = 240.;
/// Quantas falas de um canal a tela desenha (as mais novas).
const FALAS_A_VISTA: usize = 120;

#[derive(Clone, Debug, PartialEq)]
enum Escolha {
    Bot(String),
    Canal(String),
    Fluxo(String),
}

/// Os campos de texto do escolhido: nascem ao escolher e escrevem no motor a cada tecla.
enum Campos {
    Nada,
    Bot { nome: Entity<InputState>, instrucoes: Entity<TextareaState>, modelo: Entity<InputState>, reserva: Entity<InputState> },
    Canal { nome: Entity<InputState>, fala: Entity<InputState> },
    Fluxo { nome: Entity<InputState>, hora: Entity<InputState>, pedidos: Vec<Entity<TextareaState>> },
}

pub(super) struct TelaDoTime {
    motor: Entity<Motor>,
    janela: WeakEntity<Janela>,
    escolha: Option<Escolha>,
    campos: Campos,
    /// O foco da tela em si (fora de qualquer campo): com ele o Esc volta às conversas; com o foco
    /// num campo, o Esc só sai do campo.
    foco: FocusHandle,
    _assinaturas: Vec<Subscription>,
}

/// O texto de um campo como modelo: vazio é o padrão do agente.
fn modelo_do_campo(texto: &str) -> Option<String> {
    let texto = texto.trim();
    (!texto.is_empty()).then(|| texto.to_string())
}

/// Como está a passada de um fluxo, numa linha.
fn estado_do_fluxo(fluxo: &Fluxo, m: &Motor) -> SharedString {
    let Some(corrida) = &fluxo.corrida else {
        return tr!("Nunca rodou");
    };
    let (n, total) = (corrida.etapa + 1, fluxo.etapas.len());
    match &corrida.estado {
        EstadoDaCorrida::Rodando => {
            let bot = fluxo.etapas.get(corrida.etapa).and_then(|e| m.time().bot(&e.bot)).map(|b| b.nome.clone()).unwrap_or_default();
            tr!("Etapa {n} de {total} com {bot}", n = n, total = total, bot = bot)
        }
        EstadoDaCorrida::EsperandoVoce => tr!("Etapa {n} espera você aprovar", n = n),
        EstadoDaCorrida::Feita => tr!("Terminou"),
        EstadoDaCorrida::Falhou(erro) => tr!("Falhou na etapa {n}: {erro}", n = n, erro = erro),
        EstadoDaCorrida::Parada => tr!("Parado na etapa {n}", n = n),
    }
}

/// Para onde o rosto do bot olha: para o trabalho quando trabalha, para você quando espera.
fn olhar_do_bot(bot: &Bot, m: &Motor) -> Olhar {
    match bot.chat.as_deref().map(|c| m.execucao(c)) {
        Some(Execucao::Rodando { .. }) => Olhar::Trabalhando,
        Some(Execucao::EsperandoVoce) => Olhar::EsperandoVoce,
        _ => Olhar::Parado,
    }
}

/// Como está um bot, numa palavra.
fn estado_do_bot(bot: &Bot, m: &Motor) -> SharedString {
    match bot.chat.as_deref().map(|c| m.execucao(c)) {
        Some(Execucao::Rodando { .. }) => tr!("trabalhando"),
        Some(Execucao::EsperandoVoce) => tr!("esperando você"),
        Some(Execucao::Erro(_)) => tr!("com erro"),
        _ => bot.agente.nome().into(),
    }
}

impl TelaDoTime {
    fn new(motor: Entity<Motor>, janela: WeakEntity<Janela>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // O motor mudou (um bot respondeu, uma etapa andou): a tela redesenha.
        let ao_mudar = cx.observe(&motor, |_, _, cx| cx.notify());
        let primeiro = {
            let time = motor.read(cx).time();
            time.bots.first().map(|b| Escolha::Bot(b.id.clone()))
        };
        let mut tela = TelaDoTime { motor, janela, escolha: None, campos: Campos::Nada, foco: cx.focus_handle(), _assinaturas: vec![ao_mudar] };
        tela.escolher(primeiro, window, cx);
        window.focus(&tela.foco, cx);
        tela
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
                    let modelo = linha(bot.modelo.clone().unwrap_or_default(), tr!("O padrão do agente"), window, cx);
                    let reserva = linha(bot.reserva.as_ref().and_then(|r| r.modelo.clone()).unwrap_or_default(), tr!("O padrão do agente"), window, cx);
                    let (a, b, c, d) = (id.clone(), id.clone(), id.clone(), id.clone());
                    self.ligar(&nome, window, cx, move |m, t, cx| m.mudar_bot(&a, |x| x.nome = t, cx));
                    self.ligar_texto(&instrucoes, window, cx, move |m, t, cx| m.mudar_bot(&b, |x| x.instrucoes = t, cx));
                    self.ligar(&modelo, window, cx, move |m, t, cx| m.mudar_bot(&c, |x| x.modelo = modelo_do_campo(&t), cx));
                    self.ligar(&reserva, window, cx, move |m, t, cx| {
                        m.mudar_bot(
                            &d,
                            |x| {
                                if let Some(r) = x.reserva.as_mut() {
                                    r.modelo = modelo_do_campo(&t);
                                }
                            },
                            cx,
                        )
                    });
                    Campos::Bot { nome, instrucoes, modelo, reserva }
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
                    Campos::Fluxo { nome, hora, pedidos }
                }
            },
        };
        self.escolha = escolha;
        cx.notify();
    }

    /// Escolhe o primeiro canal ("canal") ou o primeiro fluxo ("fluxo"): o `VITRAL_TELA` da
    /// bancada.
    pub(super) fn mostrar_o_primeiro(&mut self, qual: &str, window: &mut Window, cx: &mut Context<Self>) {
        let escolha = {
            let time = self.motor.read(cx).time();
            match qual {
                "canal" => time.canais.first().map(|c| Escolha::Canal(c.id.clone())),
                "fluxo" => time.fluxos.first().map(|f| Escolha::Fluxo(f.id.clone())),
                _ => None,
            }
        };
        if escolha.is_some() {
            self.escolher(escolha, window, cx);
        }
    }

    fn fechar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let _ = self.janela.update(cx, |j, cx| j.fechar_quadro(window, cx));
    }

    /// Abre o chat do bot no lugar da tela.
    fn conversar(&mut self, bot: &str, window: &mut Window, cx: &mut Context<Self>) {
        match self.motor.update(cx, |m, cx| m.chat_do_bot(bot, cx)) {
            Ok(chat) => {
                let _ = self.janela.update(cx, |j, cx| {
                    j.fechar_quadro(window, cx);
                    j.selecionar(Some(chat), window, cx);
                });
            }
            Err(erro) => window.push_notification(aviso(Tom::Erro, tr!("Não abriu o chat do bot: {erro}", erro = erro)), cx),
        }
    }

    // ---------- a coluna da esquerda ----------

    fn lista(&self, m: &Motor, window: &Window, cx: &Context<Self>) -> AnyElement {
        let time = m.time();
        let secao = |titulo: SharedString, id: &'static str, dica: SharedString, criar: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            h_flex()
                .flex_none()
                .h(r(28.))
                .pl(esp::E8)
                .gap(esp::E4)
                .child(div().flex_1().metadado().text_color(Cores::tenue()).child(titulo))
                .child(botao_icone(id, Lucide::Plus, dica, TamanhoBotao::Linha, window, cx).on_click(cx.listener(move |this, _, window, cx| criar(this, window, cx))))
        };
        let simbolo = |simbolo: Lucide| div().flex_none().text_color(Cores::tenue()).child(icone(simbolo, 14., window)).into_any_element();
        let linha = |escolha: Escolha, marca: AnyElement, nome: String, detalhe: SharedString, alerta: bool| {
            let escolhido = self.escolha.as_ref() == Some(&escolha);
            let id: SharedString = format!("linha-do-time-{escolha:?}").into();
            h_flex()
                .id(id)
                .flex_none()
                .h(r(32.))
                .px(esp::E8)
                .gap(esp::E8)
                .rounded(raio::controle())
                .cursor_pointer()
                .when(escolhido, |s| s.bg(Cores::selecao()))
                .when(!escolhido, |s| s.hover(|s| s.bg(Cores::hover())))
                .child(marca)
                .child(div().flex_1().min_w_0().truncate().text_size(r(13.)).text_color(Cores::texto()).child(if nome.trim().is_empty() { tr!("Sem nome").to_string() } else { nome }))
                .child(div().flex_none().max_w(r(96.)).truncate().metadado().text_color(if alerta { Cores::espera() } else { Cores::apagado() }).child(detalhe))
                .on_click(cx.listener(move |this, _, window, cx| this.escolher(Some(escolha.clone()), window, cx)))
        };
        // Cada bot com o rosto dele (a malha do logo na cor dele, com os olhos).
        let bots: Vec<AnyElement> = time
            .bots
            .iter()
            .map(|b| linha(Escolha::Bot(b.id.clone()), rosto_do_bot(&b.id, 18., olhar_do_bot(b, m)).into_any_element(), b.nome.clone(), estado_do_bot(b, m), false).into_any_element())
            .collect();
        let canais: Vec<AnyElement> = time
            .canais
            .iter()
            .map(|c| linha(Escolha::Canal(c.id.clone()), simbolo(Lucide::MessagesSquare), c.nome.clone(), c.falas.len().to_string().into(), false).into_any_element())
            .collect();
        let fluxos: Vec<AnyElement> = time
            .fluxos
            .iter()
            .map(|f| {
                let esperando = f.corrida.as_ref().is_some_and(|c| c.estado == EstadoDaCorrida::EsperandoVoce);
                let detalhe: SharedString = match f.corrida.as_ref().map(|c| &c.estado) {
                    Some(EstadoDaCorrida::Rodando) => tr!("rodando"),
                    Some(EstadoDaCorrida::EsperandoVoce) => tr!("espera você"),
                    Some(EstadoDaCorrida::Falhou(_)) => tr!("falhou"),
                    _ if f.com_hora => f.horario.as_ref().map(Horario::escrito).unwrap_or_default().into(),
                    _ => SharedString::default(),
                };
                linha(Escolha::Fluxo(f.id.clone()), simbolo(Lucide::Workflow), f.nome.clone(), detalhe, esperando).into_any_element()
            })
            .collect();
        v_flex()
            .id("lista-do-time")
            .flex_none()
            .w(r(LARGURA_DA_LISTA))
            .h_full()
            .overflow_y_scroll()
            .p(esp::E12)
            .gap(esp::E2)
            .child(
                h_flex()
                    .flex_none()
                    .h(r(32.))
                    .pl(esp::E8)
                    .gap(esp::E8)
                    .child(div().flex_none().text_color(Cores::tenue()).child(icone(Lucide::Bot, 18., window)))
                    .child(div().flex_1().text_size(r(18.)).line_height(r(24.)).font_weight(FontWeight::SEMIBOLD).text_color(Cores::forte()).child(tr!("Bots")))
                    // O navegador embutido não tem item na lista (dono, 30/11/2026: "não é pra
                    // virar aba, é pra ser usado só quando precisa"): abre daqui, ou pelo item que
                    // aparece enquanto um chat o usa.
                    .child(botao_icone("abrir-navegador", Lucide::Compass, tr!("Abrir o navegador"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(|this, _, window, cx| {
                        let _ = this.janela.update(cx, |j, cx| j.abrir_navegador(window, cx));
                    })))
                    .child(botao_icone("fechar-time", Lucide::X, tr!("Voltar às conversas (Esc)"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(|this, _, window, cx| this.fechar(window, cx)))),
            )
            .child(secao(tr!("Bots"), "novo-bot", tr!("Novo bot"), |this, window, cx| {
                let id = this.motor.update(cx, |m, cx| m.novo_bot(cx));
                this.escolher(Some(Escolha::Bot(id)), window, cx);
            }))
            .children(bots)
            .child(secao(tr!("Canais"), "novo-canal", tr!("Novo canal"), |this, window, cx| {
                let id = this.motor.update(cx, |m, cx| m.novo_canal(cx));
                this.escolher(Some(Escolha::Canal(id)), window, cx);
            }))
            .children(canais)
            .child(secao(tr!("Fluxos"), "novo-fluxo", tr!("Novo fluxo"), |this, window, cx| {
                let id = this.motor.update(cx, |m, cx| m.novo_fluxo(cx));
                this.escolher(Some(Escolha::Fluxo(id)), window, cx);
            }))
            .children(fluxos)
            .into_any_element()
    }

    // ---------- o escolhido ----------

    fn rotulo(texto: SharedString) -> Div {
        div().flex_none().rotulo().text_color(Cores::texto()).child(texto)
    }

    fn dica(texto: SharedString) -> Div {
        div().metadado().text_color(Cores::tenue()).child(texto)
    }

    /// A escolha do agente: os que o Vitral conhece (e, na reserva, "Sem reserva").
    fn escolha_de_agente(&self, id: &'static str, atual: Option<Agente>, sem: Option<SharedString>, escolher: impl Fn(Option<Agente>, &mut Window, &mut App) + 'static, window: &Window, cx: &Context<Self>) -> AnyElement {
        let mut opcoes: Vec<Opcao> = sem.into_iter().map(|nome| Opcao::new("", nome)).collect();
        opcoes.extend(Agente::TODOS.iter().enumerate().map(|(n, a)| Opcao::new((n + 1).to_string(), a.nome())));
        let valor = atual.and_then(|a| Agente::TODOS.iter().position(|x| *x == a)).map(|n| (n + 1).to_string()).unwrap_or_default();
        menu_escolha(
            id,
            Anchor::TopLeft,
            opcoes,
            &valor,
            &valor,
            move |valor, window, cx| {
                let agente = valor.parse::<usize>().ok().and_then(|n| Agente::TODOS.get(n.wrapping_sub(1)).copied());
                escolher(agente, window, cx);
            },
            window,
            cx,
        )
    }

    fn tela_do_bot(&self, bot: &Bot, campos: &Campos, m: &Motor, window: &Window, cx: &Context<Self>) -> AnyElement {
        let Campos::Bot { nome, instrucoes, modelo, reserva } = campos else {
            return div().into_any_element();
        };
        let id = bot.id.clone();
        let (motor_a, id_a) = (self.motor.clone(), id.clone());
        let agente = self.escolha_de_agente(
            "agente-do-bot",
            Some(bot.agente),
            None,
            move |agente, _, cx| {
                if let Some(agente) = agente {
                    motor_a.update(cx, |m, cx| m.mudar_bot(&id_a, |b| b.agente = agente, cx));
                }
            },
            window,
            cx,
        );
        let (motor_r, id_r, vista) = (self.motor.clone(), id.clone(), cx.entity().downgrade());
        let agente_reserva = self.escolha_de_agente(
            "reserva-do-bot",
            bot.reserva.as_ref().map(|r| r.agente),
            Some(tr!("Sem reserva")),
            move |agente, window, cx| {
                motor_r.update(cx, |m, cx| {
                    m.mudar_bot(
                        &id_r,
                        |b| {
                            b.reserva = agente.map(|agente| Reserva { agente, modelo: b.reserva.as_ref().and_then(|r| r.modelo.clone()) });
                        },
                        cx,
                    )
                });
                // O campo do modelo da reserva nasce (ou some) com ela: os campos são refeitos, para
                // ele não mostrar o texto de uma reserva de antes.
                let _ = vista.update(cx, |tela, cx| tela.escolher(tela.escolha.clone(), window, cx));
            },
            window,
            cx,
        );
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
                    .gap(esp::E8)
                    .child(rosto_do_bot(&bot.id, 40., olhar_do_bot(bot, m)))
                    .child(div().flex_1().min_w_0().child(Input::new(nome)))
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
                h_flex()
                    .flex_wrap()
                    .gap(esp::E12)
                    .child(h_flex().gap(esp::E8).child(Self::rotulo(tr!("Agente"))).child(agente))
                    .child(h_flex().gap(esp::E8).child(Self::rotulo(tr!("Modelo"))).child(div().w(r(200.)).child(Input::new(modelo).small())))
                    .child(h_flex().gap(esp::E8).child(Self::rotulo(tr!("Pasta"))).child(pasta)),
            )
            .children(bot.chat.is_some().then(|| Self::dica(tr!("O agente e o modelo novos valem no próximo turno do bot. Mudar a pasta abre um chat novo para ele."))))
            .child(
                v_flex()
                    .gap(esp::E4)
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap(esp::E8)
                            .child(Self::rotulo(tr!("Reserva")))
                            .child(agente_reserva)
                            .children(bot.reserva.is_some().then(|| div().w(r(200.)).child(Input::new(reserva).small()))),
                    )
                    .child(Self::dica(tr!("Quando o plano do agente bate o limite, o bot passa para a reserva e repete o turno.")))
                    .children(bot.na_reserva_desde.map(|desde| {
                        let (motor, alvo) = (self.motor.clone(), bot.id.clone());
                        h_flex()
                            .gap(esp::E8)
                            .child(div().metadado().text_color(Cores::espera()).child(tr!("Na reserva desde {hora}. Volta sozinho em 5 h.", hora = hora_local(desde))))
                            .child(
                                botao_fantasma("voltar-da-reserva", None, tr!("Voltar agora"), TamanhoBotao::Linha, window, cx)
                                    .on_click(move |_, _, cx| motor.update(cx, |m, cx| m.voltar_da_reserva(&alvo, cx))),
                            )
                    })),
            )
            .child(
                v_flex()
                    .gap(esp::E4)
                    .child(h_flex().gap(esp::E8).child(Self::rotulo(tr!("Permissão"))).child(permissao))
                    .child(Self::dica(if bot.solto { tr!("Este bot age sem pedir a você: comandos e edições saem direto.") } else { tr!("Este bot pede a você antes de rodar comandos, usar o navegador ou acordar um bot solto.") })),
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
            .child(Input::new(fala))
            .children(vazio)
            .child(v_flex().gap(esp::E8).children(falas))
            .into_any_element()
    }

    fn tela_do_fluxo(&self, fluxo: &Fluxo, campos: &Campos, m: &Motor, window: &Window, cx: &Context<Self>) -> AnyElement {
        let Campos::Fluxo { nome, hora, pedidos } = campos else {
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
        let quando = match (fluxo.com_hora, uteis) {
            (false, _) => 0,
            (true, false) => 1,
            (true, true) => 2,
        };
        let (motor_h, id_h) = (self.motor.clone(), id.clone());
        let escolha_da_hora = ControleSegmentado::new("hora-do-fluxo", [Segmento::new(tr!("Sem hora")), Segmento::new(tr!("Todo dia")), Segmento::new(tr!("Dias úteis"))], quando, move |n, _, cx| {
            motor_h.update(cx, |m, cx| {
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
                let saida = corrida.and_then(|c| c.saidas.get(n)).map(|s| {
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
                let agora = corrida.filter(|c| c.viva() && c.etapa == n).map(|_| div().metadado().text_color(Cores::destaque_texto()).child(if esperando { tr!("espera você") } else { tr!("rodando") }));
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
                            .child(aprovar)
                            .children(agora)
                            .child(div().flex_1())
                            .children(tirar),
                    )
                    .children(pedidos.get(n).map(Textarea::new))
                    .children(saida)
                    .into_any_element()
            })
            .collect();
        let (id_m, id_x) = (id.clone(), id.clone());
        v_flex()
            .w_full()
            .max_w(r(760.))
            .gap(esp::E16)
            .child(
                h_flex()
                    .gap(esp::E8)
                    .child(div().flex_1().min_w_0().child(Input::new(nome)))
                    .children(acoes)
                    .child(botao_perigo("apagar-fluxo", Some(Lucide::Trash.into()), tr!("Apagar"), TamanhoBotao::Controle, window, cx).on_click(cx.listener(move |this, _, window, cx| {
                        this.motor.update(cx, |m, cx| m.apagar_fluxo(&id_x, cx));
                        this.escolher(None, window, cx);
                    }))),
            )
            .child(div().metadado().text_color(if esperando { Cores::espera() } else { Cores::tenue() }).child(estado_do_fluxo(fluxo, m)))
            .child(
                v_flex()
                    .gap(esp::E4)
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap(esp::E8)
                            .child(Self::rotulo(tr!("Hora marcada")))
                            .child(escolha_da_hora)
                            .children(fluxo.com_hora.then(|| div().w(r(88.)).child(Input::new(hora).small()))),
                    )
                    .child(Self::dica(match fluxo.horario.as_ref().filter(|_| fluxo.com_hora) {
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
                        None => tr!("Uma vez por dia, na hora do computador. Com o Vitral fechado na hora, roda ao abrir no mesmo dia."),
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
                h_flex().child(botao_primario("primeiro-bot", Some(Lucide::Plus.into()), tr!("Criar o primeiro bot"), TamanhoBotao::Controle, window, cx).on_click(cx.listener(|this, _, window, cx| {
                    let id = this.motor.update(cx, |m, cx| m.novo_bot(cx));
                    this.escolher(Some(Escolha::Bot(id)), window, cx);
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
        let tela = h_flex()
            .size_full()
            .items_start()
            .child(self.lista(m, window, cx))
            .child(div().id("detalhe-do-time").flex_1().min_w_0().h_full().overflow_y_scroll().p(esp::E24).child(detalhe));
        // O Esc volta às conversas, mas só com o foco na tela: com o foco num campo (uma fala pela
        // metade no canal, as instruções de um bot), o primeiro Esc só sai do campo. Trocar de
        // vista sobe de leve, como as Ideias.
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
    }
}

impl Janela {
    /// O item Bots da lista: abre o time no lugar das conversas, ou volta a elas se já está aberto.
    pub(super) fn abrir_time(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.time.is_some() {
            self.fechar_quadro(window, cx);
            return;
        }
        let Some(motor) = self.motor.clone() else {
            return;
        };
        (self.quadro, self.navegador) = (None, None);
        let janela = cx.entity().downgrade();
        self.time = Some(cx.new(|cx| TelaDoTime::new(motor, janela, window, cx)));
        // O item da lista acende (a lista é uma vista em cache).
        self.vista_da_lista.update(cx, |_, cx| cx.notify());
        cx.notify();
    }
}

#[cfg(test)]
mod testes {
    use super::modelo_do_campo;

    #[test]
    fn o_campo_vazio_e_o_modelo_padrao() {
        assert_eq!(modelo_do_campo("  "), None);
        assert_eq!(modelo_do_campo(" opus "), Some("opus".to_string()));
    }
}
