//! Escolher a conta do Claude, de qualquer lugar (o seletor da caixa, o popover do uso, as Contas e
//! as Configurações): um caminho só, que sempre responde. Na conta sem login, abre o login dela com
//! a escolha guardada, e a troca acontece quando ele termina; nas outras, o aviso diz o que passou
//! a valer (dono, 17/12/2026: "quando clica pra trocar ele não troca se não tiver conectada e não
//! avisa nada").

use gpui_kit::component::WindowExt as _;
use gpui_kit::*;

use super::{
    Janela,
    componentes::{ChaveAviso as _, Tom, aviso, aviso_com_acao},
    painel_contas::valor_da_config,
    quando,
};
use crate::{contas, motor::Motor};

/// O que a escolha muda.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Alvo {
    /// A conta deste chat.
    Chat(String),
    /// A conta padrão dos chats que não escolheram outra.
    Padrao,
}

/// O que fazer quando o login que abriu por uma escolha (ou por um erro) terminar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum DepoisDoLogin {
    /// A escolha que esperava o login; o chat parado pelo limite ou pelo login continua.
    Usar(Alvo),
    /// Só continuar o chat parado: a escolha dele não muda.
    Continuar(String),
}

/// Aplica a escolha e diz o que passou a valer. A conta sem login abre o login no lugar.
pub(super) fn escolher(janela: &WeakEntity<Janela>, motor: &Entity<Motor>, alvo: Alvo, conta: &str, window: &mut Window, cx: &mut App) {
    if conta != contas::AUTOMATICA && motor.read(cx).conta_sem_login(conta) {
        let _ = janela.update(cx, |this, cx| this.entrar_para(conta.to_string(), DepoisDoLogin::Usar(alvo), window, cx));
        return;
    }
    aplicar(motor, &alvo, conta, cx);
    avisar_escolha(janela, motor, alvo, conta, window, cx);
}

fn aplicar(motor: &Entity<Motor>, alvo: &Alvo, conta: &str, cx: &mut App) {
    motor.update(cx, |m, cx| match alvo {
        Alvo::Chat(chat) => m.mudar_chat(chat, |c| c.conta = Some(conta.to_string()), cx),
        Alvo::Padrao => {
            let valor = valor_da_config(conta);
            if m.config.conta != valor {
                m.mudar_config(|c| c.conta = valor, cx);
            }
        }
    });
}

fn avisar_escolha(janela: &WeakEntity<Janela>, motor: &Entity<Motor>, alvo: Alvo, conta: &str, window: &mut Window, cx: &mut App) {
    let m = motor.read(cx);
    let nome = if conta == contas::AUTOMATICA { tr!("Automática").to_string() } else { m.nome_da_conta(conta) };
    // A conta que o próximo turno usa de fato (a escolhida pode estar no limite).
    let usada = match &alvo {
        Alvo::Chat(chat) => m.chat(chat).map(|c| m.escolhida_para(c)),
        Alvo::Padrao => Some(m.escolhida_padrao()),
    };
    let outra = usada.filter(|u| u.desvio.is_some()).map(|u| m.nome_da_conta(&u.id));
    let volta = (conta != contas::AUTOMATICA).then(|| m.limite_vence(conta)).flatten();
    // A padrão nova não alcança o chat à vista quando ele tem conta própria.
    let janela_lida = janela.upgrade();
    let a_vista = janela_lida.and_then(|j| j.read(cx).selecionado.clone());
    let fora = (alvo == Alvo::Padrao)
        .then(|| m.chat(&a_vista?).filter(|c| c.agente == crate::modelo::Agente::Claude && c.conta.as_deref().is_some_and(|x| x != conta)))
        .flatten()
        .map(|c| (c.id.clone(), c.conta.as_deref().map_or(String::new(), |x| if x == contas::AUTOMATICA { tr!("Automática").to_string() } else { m.nome_da_conta(x) })));
    let rodando = matches!(&alvo, Alvo::Chat(chat) if m.execucao(chat).rodando());
    let (tom, texto) = match (volta, outra, &alvo) {
        (Some(volta), Some(outra), _) => {
            (Tom::Atencao, tr!("A {conta} está no limite e volta {quando}. Até lá vai a {outra}.", conta = nome, quando = quando(volta), outra = outra))
        }
        (Some(volta), None, _) => (Tom::Atencao, tr!("A {conta} está no limite e volta {quando}.", conta = nome, quando = quando(volta))),
        (None, _, Alvo::Chat(_)) if rodando => (Tom::Pronto, tr!("Próxima resposta na {conta}", conta = nome)),
        (None, _, Alvo::Chat(_)) => (Tom::Pronto, tr!("Esta conversa usa a {conta}", conta = nome)),
        (None, _, Alvo::Padrao) => (Tom::Pronto, tr!("Conta padrão: {conta}", conta = nome)),
    };
    let notificacao = match fora {
        Some((chat, dele)) => {
            let motor = motor.clone();
            aviso_com_acao(tom, tr!("{aviso} · esta conversa segue na {conta}", aviso = texto.trim_end_matches('.'), conta = dele), "Usar aqui também", move |_, cx| {
                motor.update(cx, |m, cx| m.mudar_chat(&chat, |c| c.conta = None, cx));
            })
        }
        None => aviso(tom, texto),
    };
    window.push_notification(notificacao.chave("conta-escolhida"), cx);
}

/// O login terminou bem: a escolha que esperava passa a valer, o chat parado continua, e os outros
/// parados pelo mesmo motivo ficam a um clique.
pub(super) fn depois_do_login(motor: &Entity<Motor>, conta: &str, depois: Option<DepoisDoLogin>, window: &mut Window, cx: &mut App) {
    if let Some(DepoisDoLogin::Usar(alvo)) = &depois {
        aplicar(motor, alvo, conta, cx);
    }
    let nome = motor.read(cx).nome_da_conta(conta);
    let (texto, deste) = match &depois {
        Some(DepoisDoLogin::Usar(Alvo::Chat(chat))) => (tr!("Esta conversa usa a {conta}", conta = nome), Some(chat.clone())),
        Some(DepoisDoLogin::Usar(Alvo::Padrao)) => (tr!("Conta padrão: {conta}", conta = nome), None),
        Some(DepoisDoLogin::Continuar(chat)) => (tr!("Login da {conta} refeito", conta = nome), Some(chat.clone())),
        None => (tr!("Login da {conta} refeito", conta = nome), None),
    };
    if let Some(chat) = deste {
        motor.update(cx, |m, cx| m.continuar_parados(&[chat], cx));
    }
    let outros = motor.read(cx).parados_pela_conta();
    let notificacao = if outros.is_empty() {
        aviso(Tom::Pronto, texto)
    } else {
        let parados = if outros.len() == 1 { tr!("1 conversa interrompida espera por ela") } else { tr!("{n} conversas interrompidas esperam por ela", n = outros.len()) };
        let motor = motor.clone();
        aviso_com_acao(Tom::Pronto, tr!("{aviso} · {parados}", aviso = texto, parados = parados), "Continuar", move |_, cx| {
            motor.update(cx, |m, cx| m.continuar_parados(&outros, cx));
        })
    };
    window.push_notification(notificacao.chave("conta-escolhida"), cx);
}

impl Janela {
    /// "Entrar na …" e "Entrar de novo" da faixa e do cartão: o login da conta, e o chat continua
    /// quando ele termina.
    pub(super) fn entrar_e_continuar(&mut self, conta: String, chat: String, window: &mut Window, cx: &mut Context<Self>) {
        self.entrar_para(conta, DepoisDoLogin::Continuar(chat), window, cx);
    }
}
