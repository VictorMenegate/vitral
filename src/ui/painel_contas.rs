//! Diálogo das contas do Claude: a conta padrão da pasta (como no popover de uso do trilho: a
//! Automática e uma linha por conta, com o uso e o check na escolhida) e o login de contas novas
//! (o `claude auth login` mostra um endereço; o código da página volta para cá).

use std::time::Duration;

use gpui_kit::component::{
    Disableable as _, Icon, Sizable as _, StyledExt as _, WindowExt as _,
    input::{Input, InputEvent, InputState},
    menu::{DropdownMenu as _, PopupMenuItem},
    spinner::Spinner,
    tooltip::{ManagedTooltipExt as _, Tooltip},
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{
    componentes::{
        Alerta, AnelDeUso, CartaoDeLista, ChaveAviso as _, Confirmacao, Estado, GRUPO_DO_CARTAO, GrupoDeOpcoes, Marca,
        PilulaDeEstado, Simbolo, TamanhoBotao, Tom, TomConfirmacao, aviso, botao_fantasma, botao_icone, botao_primario,
        confirmar, dica_uso, icone, largura, resumo_uso,
    },
    Janela,
    dialogos::estreito,
    escolha_de_conta::{self, Alvo, DepoisDoLogin},
    quando,
};
use crate::{
    contas::{self, Conta, Login},
    modelo::novo_id,
    motor::Motor,
    tema::{Cores, FONTE_MONO, Lucide, Tipo as _, dentro_da_borda, esp, r},
};

enum EstadoLogin {
    Parado,
    Abrindo,
    EsperandoCodigo { endereco: String, login: Login },
    Concluindo,
}

pub struct PainelContas {
    motor: Entity<Motor>,
    janela: WeakEntity<Janela>,
    estado: EstadoLogin,
    codigo: Entity<InputState>,
    erro: Option<String>,
    /// Aberto pelo "Entrar com outra conta…": a lista fica numa linha até o "Ver".
    lista_recolhida: bool,
    /// O login em andamento é o "Entrar de novo" desta conta, que já existe (item 8.3): o fim não
    /// cria conta nova, e a falha não apaga a pasta dela.
    refazendo: Option<String>,
    /// A conta cujo login está abrindo: o que chega de um login já largado não conta.
    abrindo: Option<String>,
    /// Aberto pelo "Entrar de novo" de um erro sem saber qual conta caiu: toda linha mostra o
    /// "Entrar de novo", para escolher em qual entrar.
    entrar_em_todas: bool,
    /// O login veio de uma escolha (a conta clicada estava sem login) ou de um chat parado: o que
    /// fazer quando ele terminar.
    depois: Option<DepoisDoLogin>,
    /// O diálogo abriu só para esse login: ao terminar, ou no Cancelar, ele fecha.
    so_para_entrar: bool,
    /// "Copiar endereço" acabou de copiar: o botão diz "Copiado" por um instante.
    copiado: bool,
    _copiado: Task<()>,
    _assinaturas: Vec<Subscription>,
}

impl PainelContas {
    pub fn new(motor: Entity<Motor>, janela: WeakEntity<Janela>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let codigo = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Código da página de login")));
        let assinaturas = vec![
            cx.observe(&motor, |_, _, cx| cx.notify()),
            cx.subscribe_in(&codigo, window, |this, _, evento, window, cx| match evento {
                InputEvent::PressEnter { .. } => this.concluir(window, cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            }),
        ];
        Self {
            motor,
            janela,
            estado: EstadoLogin::Parado,
            codigo,
            erro: None,
            lista_recolhida: false,
            refazendo: None,
            abrindo: None,
            entrar_em_todas: false,
            depois: None,
            so_para_entrar: false,
            copiado: false,
            _copiado: Task::ready(()),
            _assinaturas: assinaturas,
        }
    }

    /// Vindo do "Entrar com outra conta…": o login já começa, com a lista recolhida.
    pub(super) fn entrar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.lista_recolhida = true;
        self.adicionar(window, cx);
    }

    /// Começa o login de uma conta nova.
    pub(super) fn adicionar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.largar_login();
        self.refazendo = None;
        self.depois = None;
        self.comecar_login(novo_id(), window, cx);
    }

    /// "Entrar de novo" na conta que perdeu o login (dono, 16/11/2026: rodada de uso, item 8.3):
    /// refaz o login nessa mesma conta (na principal, o login padrão do Claude Code), em vez de
    /// criar uma conta nova com o mesmo e-mail e deixar a velha para limpar à mão.
    pub(super) fn entrar_de_novo(&mut self, conta: String, window: &mut Window, cx: &mut Context<Self>) {
        // Um login por vez: o que esperava (de outra conta) cai.
        self.largar_login();
        self.refazendo = Some(conta.clone());
        self.depois = None;
        self.comecar_login(conta, window, cx);
    }

    /// O login da conta clicada que está sem ele: a escolha (ou a continuação do chat) vale quando
    /// ele terminar. `so_para_entrar`: o diálogo abriu para isto, com a lista recolhida.
    pub(super) fn entrar_para(&mut self, conta: String, depois: DepoisDoLogin, so_para_entrar: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.entrar_de_novo(conta, window, cx);
        self.depois = Some(depois);
        self.so_para_entrar = so_para_entrar;
        self.lista_recolhida = so_para_entrar;
    }

    /// O clique numa linha: passa a ser a conta padrão. Sem login, entra nela antes, aqui mesmo.
    fn escolher(&mut self, conta: &str, window: &mut Window, cx: &mut Context<Self>) {
        if conta != contas::AUTOMATICA && self.motor.read(cx).conta_sem_login(conta) {
            self.entrar_para(conta.to_string(), DepoisDoLogin::Usar(Alvo::Padrao), false, window, cx);
            return;
        }
        escolha_de_conta::escolher(&self.janela, &self.motor, Alvo::Padrao, conta, window, cx);
    }

    /// Vindo do "Entrar de novo" de um erro sem saber qual conta caiu: o botão em todas as linhas.
    pub(super) fn escolher_onde_entrar(&mut self, cx: &mut Context<Self>) {
        self.entrar_em_todas = true;
        cx.notify();
    }

    /// O "Tentar de novo" do erro: o mesmo login que falhou.
    fn de_novo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match (self.refazendo.clone(), self.depois.clone()) {
            (Some(conta), Some(depois)) => self.entrar_para(conta, depois, self.so_para_entrar, window, cx),
            (Some(conta), None) => self.entrar_de_novo(conta, window, cx),
            (None, _) => self.adicionar(window, cx),
        }
    }

    fn comecar_login(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.estado = EstadoLogin::Abrindo;
        self.abrindo = Some(id.clone());
        self.erro = None;
        cx.notify();
        let tarefa = cx.background_spawn(async move { Login::iniciar(&id) });
        cx.spawn_in(window, async move |this, cx| {
            let resultado = tarefa.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match resultado {
                    Ok((login, endereco)) => {
                        // Cancelado (ou trocado por outro login) enquanto este abria.
                        if !matches!(this.estado, EstadoLogin::Abrindo) || this.abrindo.as_deref() != Some(login.id.as_str()) {
                            return;
                        }
                        this.estado = EstadoLogin::EsperandoCodigo { endereco, login };
                        let foco = this.codigo.read(cx).focus_handle(cx);
                        window.focus(&foco, cx);
                        this.vigiar_login(window, cx);
                    }
                    Err(erro) => {
                        this.estado = EstadoLogin::Parado;
                        this.erro = Some(format!("{erro:#}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn concluir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let codigo = self.codigo.read(cx).value().trim().to_string();
        if codigo.is_empty() {
            return;
        }
        let EstadoLogin::EsperandoCodigo { login, .. } = std::mem::replace(&mut self.estado, EstadoLogin::Concluindo)
        else {
            return;
        };
        cx.notify();
        let id = login.id.clone();
        let tarefa = cx.background_spawn(async move { login.concluir(&codigo) });
        cx.spawn_in(window, async move |this, cx| {
            let resultado = tarefa.await;
            let _ = this.update_in(cx, |this, window, cx| this.terminar(id, resultado, window, cx));
        })
        .detach();
    }

    /// O fim do login, pelo código colado ou sozinho: a conta entra na lista, ou o erro aparece.
    fn terminar(&mut self, id: String, resultado: anyhow::Result<(String, String)>, window: &mut Window, cx: &mut Context<Self>) {
        let quantas = self.motor.read(cx).contas.len();
        self.estado = EstadoLogin::Parado;
        self.codigo.update(cx, |c, cx| c.set_value("", window, cx));
        // O "Entrar de novo" de uma conta que já existe: ela continua a mesma (o nome se mantém).
        if self.refazendo.as_deref() == Some(id.as_str()) {
            let conta = self.motor.read(cx).contas.iter().find(|c| c.id == id).cloned();
            match (resultado, conta) {
                (Ok((email, plano)), Some(conta)) => {
                    // Voltou com outro e-mail: a conta não troca de dona; avisa e fica sem login.
                    if !conta.email.is_empty() && !email.is_empty() && !email.eq_ignore_ascii_case(&conta.email) {
                        self.erro = Some(
                            tr!(
                                "O login voltou com {email}, e esta conta é {conta}. Nada foi trocado: entre de novo com {conta}.",
                                email = email,
                                conta = conta.email
                            )
                            .to_string(),
                        );
                    } else {
                        self.refazendo = None;
                        self.lista_recolhida = false;
                        self.motor.update(cx, |m, cx| m.login_refeito(&id, plano, cx));
                        if std::mem::take(&mut self.so_para_entrar) {
                            window.close_dialog(cx);
                        }
                        // Fora deste `update`: continuar um chat redesenha a janela inteira.
                        let (motor, depois) = (self.motor.clone(), self.depois.take());
                        window.defer(cx, move |window, cx| escolha_de_conta::depois_do_login(&motor, &id, depois, window, cx));
                        cx.notify();
                        return;
                    }
                }
                // A pasta de uma conta que já existe nunca é apagada aqui.
                (Err(erro), _) => self.erro = Some(format!("{erro:#}")),
                (Ok(_), None) => self.refazendo = None,
            }
            cx.notify();
            return;
        }
        match resultado {
            Ok((email, plano)) => {
                let nome = email
                    .split('@')
                    .next()
                    .filter(|n| !n.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| tr!("Conta {nome}", nome = quantas + 1).to_string());
                let conta = Conta { id, nome, email: email.clone(), plano };
                self.motor.update(cx, |m, cx| m.adicionar_conta(conta, cx));
                self.lista_recolhida = false;
                window.push_notification(aviso(Tom::Pronto, tr!("Conta {email} conectada", email = email)), cx);
            }
            Err(erro) => {
                contas::apagar_pasta(&id);
                self.erro = Some(format!("{erro:#}"));
            }
        }
        cx.notify();
    }

    /// Enquanto o login espera, olha se o Claude Code já terminou sozinho: hoje, ao clicar em
    /// "Autorizar" no navegador, a página volta direto para ele e não mostra código nenhum. Antes
    /// disto o Vitral ficava esperando um código que nunca vinha, e a conta não entrava (dono,
    /// 13/11/2026: "clico em autorizar e não aparece código… no Vitral muda nada").
    fn vigiar_login(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(700)).await;
                let terminado = this.update_in(cx, |this, _, _| match &mut this.estado {
                    EstadoLogin::EsperandoCodigo { login, .. } => Some(login.terminou()),
                    _ => None,
                });
                match terminado {
                    Ok(Some(false)) => continue,
                    Ok(Some(true)) => {}
                    // O login saiu de cena (cancelado, ou concluído pelo código): nada a vigiar.
                    _ => return,
                }
                let login = this.update_in(cx, |this, _, cx| {
                    let EstadoLogin::EsperandoCodigo { login, .. } = std::mem::replace(&mut this.estado, EstadoLogin::Concluindo)
                    else {
                        return None;
                    };
                    cx.notify();
                    Some(login)
                });
                let Ok(Some(login)) = login else {
                    return;
                };
                let id = login.id.clone();
                let resultado = cx.background_spawn(async move { login.resultado() }).await;
                let _ = this.update_in(cx, |this, window, cx| this.terminar(id, resultado, window, cx));
                return;
            }
        })
        .detach();
    }

    /// O Cancelar: nada muda, nem a escolha que esperava este login.
    fn cancelar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.largar_login();
        self.refazendo = None;
        self.depois = None;
        self.erro = None;
        self.lista_recolhida = false;
        if std::mem::take(&mut self.so_para_entrar) {
            window.close_dialog(cx);
        }
        cx.notify();
    }

    /// Encerra o login em andamento, se há um.
    fn largar_login(&mut self) {
        self.abrindo = None;
        if let EstadoLogin::EsperandoCodigo { login, .. } = std::mem::replace(&mut self.estado, EstadoLogin::Parado) {
            let id = login.id.clone();
            drop(login);
            // Só a pasta de uma conta nova: a de uma que já existe fica.
            if self.refazendo.as_deref() != Some(id.as_str()) {
                contas::apagar_pasta(&id);
            }
        }
    }

    fn copiar_endereco(&mut self, endereco: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(endereco));
        self.copiado = true;
        cx.notify();
        self._copiado = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(1500)).await;
            let _ = this.update(cx, |this, cx| {
                this.copiado = false;
                cx.notify();
            });
        });
    }

    /// Uma conta: o anel de uso (5 h por fora, a semana por dentro, como no trilho), o login e o
    /// plano, o uso (ou quando volta do limite), o "…" e o check na padrão. O clique a torna a
    /// padrão da pasta.
    fn linha_conta(&self, ix: usize, conta: &Conta, escolhida: bool, window: &Window, cx: &Context<Self>) -> CartaoDeLista {
        let m = self.motor.read(cx);
        let uso = m.uso_da_conta(&conta.id);
        let principal = conta.id == contas::PRINCIPAL;
        let plano = m
            .plano_da_conta(&conta.id)
            .and_then(|p| p.nome.clone())
            .or_else(|| (!conta.plano.is_empty()).then(|| conta.plano.clone()));
        let login = if principal || conta.email.is_empty() { tr!("login do Claude Code").to_string() } else { conta.email.clone() };
        let subtitulo = match plano {
            Some(p) => tr!("{login} · plano {plano}", login = login, plano = p).to_string(),
            None => login,
        };
        let (cinco_h, semana) = (uso.cinco_horas.map(|f| f as f32), uso.semana.map(|f| f as f32));
        let anel = AnelDeUso::new(("conta-anel", ix), Marca::Claude, cinco_h)
            .semana(semana)
            .diametro(36.)
            .bloqueado(uso.bloqueado);
        let sem_login = m.conta_desconectada(&conta.id);
        let meta = if sem_login {
            // Sem login, o uso não diz nada: a pílula no lugar dele, e o "Entrar de novo" à vista.
            PilulaDeEstado::new(Estado::ParadoAtencao).rotulo(tr!("desconectada")).into_any_element()
        } else if uso.bloqueado {
            let mut pilula = PilulaDeEstado::new(Estado::Erro).rotulo(tr!("no limite"));
            if let Some(fim) = m.limite_vence(&conta.id) {
                pilula = pilula.detalhe(tr!("volta {quando}", quando = quando(fim)));
            }
            pilula.into_any_element()
        } else {
            let renova = |t: Option<i64>| t.map(|t| tr!("renova {quando}", quando = quando(t.max(0) as u64)).to_string());
            let (renova_5h, renova_semana) = (renova(uso.renova_5h), renova(uso.renova_semana));
            let dica: SharedString =
                dica_uso(Marca::Claude.nome(), cinco_h, renova_5h.as_deref(), semana, renova_semana.as_deref()).into();
            div()
                .id(("conta-uso", ix))
                .child(resumo_uso(cinco_h, semana))
                .dica_no_ponteiro(move |window, cx| Tooltip::new(dica.clone()).build(window, cx))
                .into_any_element()
        };
        let menu = self.menu_conta(ix, conta, escolhida, window, cx);
        let escolher = conta.id.clone();
        let entrar = (sem_login || self.entrar_em_todas).then(|| {
            let id = conta.id.clone();
            let refazendo = self.refazendo.as_deref() == Some(conta.id.as_str()) && !matches!(self.estado, EstadoLogin::Parado);
            botao_fantasma(("conta-entrar", ix), Some(Lucide::KeyRound.into()), tr!("Entrar de novo"), TamanhoBotao::Linha, window, cx)
                .disabled(refazendo)
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.entrar_de_novo(id.clone(), window, cx)
                }))
        });
        CartaoDeLista::new(("conta", ix), conta.nome.clone())
            .simbolo(Simbolo::Elemento(anel.into_any_element()))
            .subtitulo(subtitulo)
            .meta(meta)
            .acao_fixa(div().flex().items_center().gap(esp::E6).children(entrar).child(acoes_da_linha(Some(menu), escolhida)))
            .on_click(cx.listener(move |this, _, window, cx| this.escolher(&escolher, window, cx)))
    }

    /// O "…" de uma conta: tornar padrão, entrar de novo, copiar o e-mail e, nas extras,
    /// desconectar.
    fn menu_conta(&self, ix: usize, conta: &Conta, escolhida: bool, window: &Window, cx: &Context<Self>) -> AnyElement {
        let (motor, id, email) = (self.motor.clone(), conta.id.clone(), conta.email.clone());
        let painel = cx.entity().downgrade();
        botao_icone(("conta-menu", ix), Lucide::Ellipsis, tr!("Opções da conta"), TamanhoBotao::Linha, window, cx)
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                let (padrao, sair) = ((painel.clone(), id.clone()), (motor.clone(), id.clone()));
                let (copiar, de_novo, painel) = (email.clone(), id.clone(), painel.clone());
                menu.item(
                    PopupMenuItem::new(tr!("Usar como padrão"))
                        .checked(escolhida)
                        .on_click(move |_, window, cx| {
                            let _ = padrao.0.update(cx, |p, cx| p.escolher(&padrao.1, window, cx));
                        }),
                )
                // Refaz o login a qualquer hora, sem esperar o erro de um turno.
                .item(PopupMenuItem::new(tr!("Entrar de novo")).icon(Lucide::KeyRound).on_click(move |_, window, cx| {
                    let _ = painel.update(cx, |p, cx| p.entrar_de_novo(de_novo.clone(), window, cx));
                }))
                .when(!email.is_empty(), |menu| {
                    menu.item(PopupMenuItem::new(tr!("Copiar o e-mail")).icon(Lucide::Copy).on_click(move |_, window, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copiar.clone()));
                        window.push_notification(aviso(Tom::Pronto, tr!("E-mail copiado")).chave("copiar"), cx);
                    }))
                })
                // Também a principal: sai do login do Claude Code (`claude auth logout`).
                .map(|menu| {
                    menu.separator().item(
                        PopupMenuItem::new(tr!("Desconectar…"))
                            .icon(Lucide::Unplug)
                            .danger(true)
                            .on_click(move |_, window, cx| confirmar_desconectar(sair.0.clone(), sair.1.clone(), window, cx)),
                    )
                })
            })
            .into_any_element()
    }

    /// O que este login destrava, em cima dos passos: quem clicou numa conta sem login vê por que a
    /// troca não foi na hora.
    fn o_que_espera_o_login(&self, cx: &Context<Self>) -> Option<Alerta> {
        let (depois, conta) = (self.depois.as_ref()?, self.refazendo.as_ref()?);
        let nome = self.motor.read(cx).nome_da_conta(conta);
        let texto = match depois {
            DepoisDoLogin::Usar(Alvo::Chat(_)) => tr!("Ao entrar, esta conversa passa a usar a conta."),
            DepoisDoLogin::Usar(Alvo::Padrao) => tr!("Ao entrar, ela passa a ser a conta padrão."),
            DepoisDoLogin::Continuar(_) => tr!("Ao entrar, a conversa continua de onde parou."),
        };
        Some(Alerta::new(Tom::Atencao, texto).titulo(tr!("A {conta} está sem login", conta = nome)))
    }

    /// "Entrar com outra conta": os dois passos (o navegador e o código) num grupo.
    fn passos_do_login(&self, estreito: bool, window: &Window, cx: &Context<Self>) -> AnyElement {
        let (primeiro, segundo) = match &self.estado {
            EstadoLogin::Abrindo => (EstadoPasso::Rodando, EstadoPasso::Esperando),
            EstadoLogin::EsperandoCodigo { .. } => (EstadoPasso::Feito, EstadoPasso::Ativo),
            _ => (EstadoPasso::Feito, EstadoPasso::Rodando),
        };
        let botoes_do_navegador = match &self.estado {
            EstadoLogin::EsperandoCodigo { endereco, .. } => {
                let (abrir, copiar) = (endereco.clone(), endereco.clone());
                let (icone_copiar, rotulo_copiar) =
                    if self.copiado { (Lucide::Check, tr!("Copiado")) } else { (Lucide::Copy, tr!("Copiar endereço")) };
                let abrir_botao = if estreito {
                    botao_icone("login-abrir", Lucide::ExternalLink, tr!("Abrir de novo"), TamanhoBotao::Linha, window, cx)
                } else {
                    botao_fantasma("login-abrir", Some(Lucide::ExternalLink.into()), tr!("Abrir de novo"), TamanhoBotao::Linha, window, cx)
                };
                let copiar_botao = if estreito {
                    botao_icone("login-copiar", icone_copiar, rotulo_copiar, TamanhoBotao::Linha, window, cx)
                } else {
                    botao_fantasma("login-copiar", Some(icone_copiar.into()), rotulo_copiar, TamanhoBotao::Linha, window, cx)
                };
                Some(
                    div()
                        .flex()
                        .gap(r(4.))
                        .child(abrir_botao.on_click(move |_, _, cx| cx.open_url(&abrir)))
                        .child(copiar_botao.on_click(cx.listener(move |this, _, _, cx| this.copiar_endereco(copiar.clone(), cx)))),
                )
            }
            _ => None,
        };
        let concluindo = matches!(self.estado, EstadoLogin::Concluindo);
        let vazio = self.codigo.read(cx).value().trim().is_empty();
        let entrar = botao_primario(
            "login-entrar",
            None,
            if concluindo { tr!("Entrando…") } else { tr!("Entrar") },
            TamanhoBotao::Controle,
            window,
            cx,
        )
        .loading(concluindo)
        .when(vazio && !concluindo, |b| b.disabled(true).opacity(0.45).tooltip(tr!("Cole o código da página")))
        .on_click(cx.listener(|this, _, window, cx| this.concluir(window, cx)));
        let campo = div()
            .flex()
            .items_center()
            .gap(r(8.))
            .child(div().flex_1().min_w_0().child(Input::new(&self.codigo).font_family(FONTE_MONO)))
            .child(entrar);
        // O login de uma conta que já existe diz qual é; o de uma nova pede a janela anônima.
        let conta = self.refazendo.as_ref().and_then(|id| self.motor.read(cx).contas.iter().find(|c| &c.id == id).cloned());
        let titulo = match &conta {
            Some(c) => tr!("Entrar na {conta}", conta = c.nome),
            None => tr!("Entrar com outra conta"),
        };
        let no_navegador = match &conta {
            Some(c) if !c.email.is_empty() => tr!("Entre com {email} no navegador", email = c.email),
            Some(_) => tr!("Entre com a conta no navegador"),
            None => tr!("Entre com a outra conta no navegador"),
        };
        let explicacao = match &conta {
            Some(_) => tr!("A página de login abriu. Se o navegador estiver noutra conta, use uma janela anônima."),
            None => tr!("A página de login abriu. Se o navegador já estiver na conta principal, use uma janela anônima."),
        };
        GrupoDeOpcoes::new(Some(titulo.into()))
            .linha(passo(
                1,
                primeiro,
                if primeiro == EstadoPasso::Rodando {
                    tr!("Abrindo o login no navegador…")
                } else {
                    no_navegador
                },
                explicacao,
                botoes_do_navegador.map(IntoElement::into_any_element),
                window,
            ).into_any_element())
            .linha(passo(
                2,
                segundo,
                tr!("Autorize na página"),
                tr!("Ao clicar em Autorizar, a conta entra aqui sozinha. Se a página mostrar um código, cole aqui."),
                (segundo != EstadoPasso::Esperando).then(|| campo.into_any_element()),
                window,
            ).into_any_element())
            .into_any_element()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EstadoPasso {
    /// Ainda não chegou nele: apagado.
    Esperando,
    Ativo,
    Rodando,
    Feito,
}

/// Um passo numerado: o círculo de 22 (número, spinner ou check), o título, a explicação e o
/// que se faz nele.
fn passo(
    numero: u8,
    estado: EstadoPasso,
    titulo: SharedString,
    texto: SharedString,
    extra: Option<AnyElement>,
    window: &Window,
) -> impl IntoElement + use<> {
    let circulo = div()
        .flex_none()
        .size(r(22.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(crate::tema::raio::de(22.))
        .text_size(r(12.))
        .font_semibold()
        .map(|c| match estado {
            EstadoPasso::Feito => c
                .bg(Cores::tinta(Cores::verde()))
                .text_color(Cores::verde())
                .child(icone(Lucide::Check, 12., window)),
            EstadoPasso::Rodando => c.bg(Cores::selecao()).child(Spinner::new().xsmall().color(Cores::destaque_texto())),
            EstadoPasso::Ativo => c.bg(Cores::selecao()).text_color(Cores::destaque_texto()).child(numero.to_string()),
            EstadoPasso::Esperando => c.bg(Cores::hover()).text_color(Cores::tenue()).child(numero.to_string()),
        });
    div()
        .flex()
        .items_start()
        .gap(r(12.))
        .py(esp::E12)
        .px(r(12.))
        .when(estado == EstadoPasso::Esperando, |s| s.opacity(0.45))
        .child(circulo)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(r(2.))
                .child(div().text_size(r(14.)).line_height(r(20.)).font_weight(FontWeight::MEDIUM).text_color(Cores::texto()).child(titulo))
                .child(div().metadado().text_color(Cores::tenue()).child(texto))
                .children(extra.map(|e| div().pt(r(6.)).child(e))),
        )
}

/// O "…" (no hover, sem cobrir o uso) e o check da escolhida, numa coluna própria. O clique
/// nela não chega à linha.
fn acoes_da_linha(menu: Option<AnyElement>, escolhida: bool) -> impl IntoElement + use<> {
    div()
        .id("acoes-da-conta")
        .flex()
        .items_center()
        .gap(r(4.))
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(
            div()
                .w(r(24.))
                .flex_none()
                .opacity(0.)
                .group_hover(GRUPO_DO_CARTAO, |s| s.opacity(1.))
                .children(menu),
        )
        .child(div().w(r(16.)).flex_none().when(escolhida, |s| {
            s.child(Icon::new(Lucide::Check).size(r(14.)).text_color(Cores::destaque_texto()))
        }))
}

impl Render for PainelContas {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let estreito = estreito(window, largura::M);
        let motor = self.motor.read(cx);
        let contas = motor.contas.clone();
        let ids: Vec<&str> = contas.iter().map(|c| c.id.as_str()).collect();
        let marcada = linha_marcada(&motor.config.conta, &ids);
        let lista = if self.so_para_entrar {
            // Aberto só para o login de uma conta: a lista ficaria entre a pessoa e o código.
            div().into_any_element()
        } else if self.lista_recolhida {
            div()
                .flex()
                .items_center()
                .gap(r(8.))
                .metadado()
                .text_color(Cores::tenue())
                .child(super::componentes::contagem(contas.len(), &tr!("conta conectada"), &tr!("contas conectadas")))
                .child(
                    botao_fantasma("contas-ver", None, tr!("Ver"), TamanhoBotao::Linha, window, cx)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.lista_recolhida = false;
                            cx.notify();
                        })),
                )
                .into_any_element()
        } else {
            let automatica = marcada.as_deref() == Some(contas::AUTOMATICA);
            let linha_automatica = CartaoDeLista::new("conta-automatica", tr!("Automática"))
                .simbolo(Simbolo::Elemento(
                    div()
                        .size(r(36.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(crate::tema::raio::de(36.))
                        .bg(Cores::hover())
                        .text_color(Cores::tenue())
                        .child(icone(Lucide::Shuffle, 18., window))
                        .into_any_element(),
                ))
                .subtitulo(tr!("A de menor uso; troca sozinha se uma chegar ao limite"))
                .acao_fixa(acoes_da_linha(None, automatica))
                .on_click(cx.listener(|this, _, window, cx| this.escolher(contas::AUTOMATICA, window, cx)));
            let mut grupo = GrupoDeOpcoes::new(Some(tr!("Conta padrão").into())).linha(linha_automatica.into_any_element());
            for (ix, conta) in contas.iter().enumerate() {
                let escolhida = marcada.as_deref() == Some(conta.id.as_str());
                grupo = grupo.linha(self.linha_conta(ix, conta, escolhida, window, cx).into_any_element());
            }
            div()
                .flex()
                .flex_col()
                .gap(r(6.))
                .child(grupo)
                .child(
                    div()
                        .px(dentro_da_borda(12.))
                        .metadado()
                        .text_color(Cores::tenue())
                        .child(tr!("A padrão vale para as conversas que não escolheram outra.")),
                )
                .into_any_element()
        };
        let login = match &self.estado {
            EstadoLogin::Parado => div()
                .flex()
                .child(
                    botao_fantasma("contas-entrar", Some(Lucide::Plus.into()), tr!("Entrar com outra conta…"), TamanhoBotao::Barra, window, cx)
                        .on_click(cx.listener(|this, _, window, cx| this.adicionar(window, cx))),
                )
                .into_any_element(),
            _ => div()
                .flex()
                .flex_col()
                .gap(r(8.))
                .children(self.o_que_espera_o_login(cx))
                .child(self.passos_do_login(estreito, window, cx))
                .child(
                    div().flex().justify_end().child(
                        botao_fantasma("login-cancelar", None, tr!("Cancelar"), TamanhoBotao::Controle, window, cx)
                            .on_click(cx.listener(|this, _, window, cx| this.cancelar(window, cx))),
                    ),
                )
                .into_any_element(),
        };
        let erro = self.erro.clone().map(|erro| {
            Alerta::new(Tom::Erro, erro).titulo(tr!("Não entrou. Tente de novo")).acao(
                botao_fantasma("login-de-novo", Some(Lucide::RotateCw.into()), tr!("Tentar de novo"), TamanhoBotao::Barra, window, cx)
                    .on_click(cx.listener(|this, _, window, cx| this.de_novo(window, cx))),
            )
        });
        div().flex().flex_col().gap(r(16.)).when(!self.so_para_entrar, |s| s.child(lista)).children(erro).child(login)
    }
}

/// Qual linha leva o check para a conta guardada na config ("" é a principal). Uma escolha que
/// não existe mais não marca nenhuma.
fn linha_marcada(config: &str, ids: &[&str]) -> Option<String> {
    let escolha = if config.is_empty() { contas::PRINCIPAL } else { config };
    (escolha == contas::AUTOMATICA || ids.contains(&escolha)).then(|| escolha.to_string())
}

/// "limite atingido, volta às 15:42": a hora em que a conta no limite volta, quando se sabe.
pub(super) fn limite_atingido(volta: Option<u64>) -> String {
    match volta {
        Some(fim) => tr!("limite atingido, volta {quando}", quando = quando(fim)).to_string(),
        None => tr!("limite atingido").to_string(),
    }
}

/// Como a escolha fica guardada na config: a principal é o vazio.
pub(super) fn valor_da_config(escolha: &str) -> String {
    if escolha == contas::PRINCIPAL { String::new() } else { escolha.to_string() }
}

/// Pergunta antes de desconectar uma conta extra (apaga o login dela neste computador); a
/// principal, o login normal do Claude Code, não sai. O Enter só fecha.
pub(super) fn confirmar_desconectar(motor: Entity<Motor>, id: String, window: &mut Window, cx: &mut App) {
    // A principal é o login normal do Claude Code: sair dela é o `claude auth logout`, e depois o
    // "Entrar de novo" (ou "Entrar com outra conta…") faz o login em outra.
    if id == contas::PRINCIPAL {
        confirmar(
            Confirmacao {
                tom: TomConfirmacao::Perigo,
                icone: Lucide::Unplug.into(),
                titulo: tr!("Sair da conta principal?").into(),
                texto: tr!("O Claude Code sai do login dela neste computador. Depois, entre de novo com a conta que quiser.").into(),
                detalhes: vec![(Lucide::MessagesSquare.into(), tr!("As conversas ficam; a próxima resposta pede o login").into(), false)],
                ok: tr!("Sair").into(),
                cancelar: tr!("Cancelar").into(),
                ok_perigo: true,
            },
            move |window, cx| {
                motor.update(cx, |m, cx| m.sair_da_conta_principal(cx));
                window.push_notification(aviso(Tom::Info, tr!("Saindo da conta principal…")).chave("sair-da-principal"), cx);
            },
            None,
            window,
            cx,
        );
        return;
    }
    let nome = motor.read(cx).contas.iter().find(|c| c.id == id).map(|c| c.nome.clone()).unwrap_or_default();
    confirmar(
        Confirmacao {
            tom: TomConfirmacao::Perigo,
            icone: Lucide::Unplug.into(),
            titulo: tr!("Desconectar “{nome}”?", nome = nome).into(),
            texto: tr!("O Vitral apaga o login dela neste computador.").into(),
            detalhes: vec![(Lucide::MessagesSquare.into(), tr!("As conversas dela passam para a conta padrão").into(), false)],
            ok: tr!("Desconectar").into(),
            cancelar: tr!("Cancelar").into(),
            ok_perigo: true,
        },
        move |_, cx| motor.update(cx, |m, cx| m.remover_conta(&id, cx)),
        None,
        window,
        cx,
    );
}

#[cfg(test)]
mod testes {
    use super::{limite_atingido, linha_marcada, valor_da_config};
    use crate::{contas, modelo::agora};

    #[test]
    fn escolha_guardada_na_config() {
        assert_eq!(valor_da_config(contas::PRINCIPAL), "");
        assert_eq!(valor_da_config(contas::AUTOMATICA), "auto");
        assert_eq!(valor_da_config("abc123"), "abc123");
    }

    #[test]
    fn limite_com_a_hora_em_que_volta() {
        assert_eq!(limite_atingido(None), "limite atingido");
        assert!(limite_atingido(Some(agora())).starts_with("limite atingido, volta às "));
    }

    #[test]
    fn check_na_conta_padrao_como_no_popover() {
        let ids = [contas::PRINCIPAL, "abc"];
        assert_eq!(linha_marcada("", &ids).as_deref(), Some(contas::PRINCIPAL));
        assert_eq!(linha_marcada("abc", &ids).as_deref(), Some("abc"));
        assert_eq!(linha_marcada(contas::AUTOMATICA, &ids).as_deref(), Some(contas::AUTOMATICA));
        assert_eq!(linha_marcada("sumiu", &ids), None);
    }
}
