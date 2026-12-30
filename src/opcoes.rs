//! As decisões das opções das Configurações que não dependem da tela: cada uma recebe o que
//! precisa e devolve o que fazer, para o teste não abrir janela. O padrão de cada opção é o
//! comportamento de antes dela.

use std::time::Duration;

use crate::{
    escolhas::{EnviarCom, Esc, Relogio, Som},
    modelo::Config,
};

/// Os valores dos contadores e dos prazos das Configurações, na ordem da tela (0 é "nunca", "todo"
/// ou "sempre", conforme a linha).
pub const LINHAS_DA_CAIXA: [u32; 4] = [6, 12, 20, 30];
pub const CONTEXTOS_DO_DIFF: [u32; 4] = [1, 3, 10, 0];
pub const DESCANSOS_DA_ABA: [u32; 4] = [5, 15, 60, 0];
pub const AGENTES_POR_VEZ: [u32; 6] = [1, 2, 3, 4, 6, 8];
pub const FRENTES_POR_VEZ: [u32; 4] = [1, 2, 3, 4];
pub const SEM_SINAL: [u32; 4] = [5, 10, 30, 0];
/// Segundos de resposta a partir dos quais o "Terminou" avisa.
pub const ESPERAS_DO_FIM: [u32; 4] = [0, 30, 120, 300];

/// A hora na escolha do Relógio: "14:32", ou "2:32 PM".
pub fn texto_da_hora(hora: u32, minuto: u32, relogio: Relogio) -> String {
    match relogio {
        Relogio::H24 => format!("{hora:02}:{minuto:02}"),
        Relogio::H12 => {
            let metade = if hora < 12 { "AM" } else { "PM" };
            let doze = if hora.is_multiple_of(12) { 12 } else { hora % 12 };
            format!("{doze}:{minuto:02} {metade}")
        }
    }
}

/// Por que um aviso do sistema sai: cada assunto tem o interruptor dele nas Configurações.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Assunto {
    /// A resposta terminou, depois de tantos segundos (`None`: não se sabe quantos).
    Fim(Option<u64>),
    /// A conversa espera você: uma permissão, um plano, uma pergunta, a ajuda no navegador.
    Pedido,
    Erro,
    /// Um fluxo dos bots; `true` é o que trava trabalho (a etapa espera você, ou falhou).
    Bots(bool),
}

impl Assunto {
    /// Trava trabalho: o aviso fica na tela até o clique, e passa pelo Não perturbe.
    pub fn urgente(self) -> bool {
        matches!(self, Assunto::Pedido | Assunto::Erro | Assunto::Bots(true))
    }
}

/// A hora cheia `hora` cai entre `de` e `ate`? A faixa atravessa a meia-noite (22 às 7); com as
/// duas iguais não há faixa.
pub fn na_faixa(de: u32, ate: u32, hora: u32) -> bool {
    if de <= ate { (de..ate).contains(&hora) } else { hora >= de || hora < ate }
}

/// O Não perturbe vale agora?
fn sem_perturbar(c: &Config, hora: u32) -> bool {
    c.nao_perturbe && na_faixa(c.nao_perturbe_de, c.nao_perturbe_ate, hora)
}

/// O aviso do sistema sai? O assunto ligado, a resposta demorada o bastante e, no Não perturbe, só
/// o que trava trabalho.
pub fn avisa(c: &Config, assunto: Assunto, hora: u32) -> bool {
    let ligado = match assunto {
        Assunto::Fim(durou) => c.avisar_fim && durou.is_none_or(|d| d >= u64::from(c.avisar_fim_apos)),
        Assunto::Pedido => c.avisar_pedidos,
        Assunto::Erro => c.avisar_erros,
        Assunto::Bots(_) => c.avisar_bots,
    };
    ligado && (assunto.urgente() || !sem_perturbar(c, hora))
}

/// O som do aviso, pelo nome no tema de sons do sistema; no Não perturbe ele sai calado.
pub fn som_do_aviso(c: &Config, assunto: Assunto, hora: u32) -> Option<&'static str> {
    let toca = match c.som_dos_avisos {
        Som::Nenhum => false,
        Som::QuandoPrecisa => assunto.urgente(),
        Som::Sempre => true,
    };
    (toca && !sem_perturbar(c, hora)).then_some(if assunto.urgente() { "message-new-instant" } else { "complete" })
}

/// Um Esc só para a resposta, ou ele pede o segundo? No automático, pede quando parar custa
/// trabalho (`custa`: há agentes no meio do turno).
pub fn para_no_primeiro_esc(escolha: Esc, custa: bool) -> bool {
    match escolha {
        Esc::Um => true,
        Esc::Automatico => !custa,
        Esc::Dois => false,
    }
}

/// Quem trata um Enter apertado na caixa.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnterDaCaixa {
    /// O campo, como sempre: o Enter envia (ou escolhe no menu "/"), o Shift+Enter quebra a linha.
    DoCampo,
    QuebraALinha,
    Envia,
}

/// Com "Enviar com: Ctrl+Enter", o Enter quebra a linha e o Ctrl+Enter envia. O Enter continua do
/// campo onde quebrar a linha não serve para nada: com o menu "/" à vista (escolhe) e com a caixa
/// vazia (continua o que parou).
pub fn enter_da_caixa(enviar_com: EnviarCom, secondary: bool, shift: bool, vazia: bool, menu: bool) -> EnterDaCaixa {
    if enviar_com == EnviarCom::Enter || shift {
        EnterDaCaixa::DoCampo
    } else if secondary {
        EnterDaCaixa::Envia
    } else if vazia || menu {
        EnterDaCaixa::DoCampo
    } else {
        EnterDaCaixa::QuebraALinha
    }
}

/// Há quanto tempo o Ctrl está apertado até o selo com o número aparecer (um toque rápido, de
/// quem vai usar outro atalho, não pisca a tela).
pub const ESPERA_DO_SELO: Duration = Duration::from_millis(150);

/// Os números das abas e da lista aparecem agora? Sempre, ou (com "Só segurando Ctrl") depois de
/// `ESPERA_DO_SELO` com o Ctrl apertado; `ctrl_ha` é `None` com o Ctrl solto.
pub fn numeros_a_vista(so_com_ctrl: bool, ctrl_ha: Option<Duration>) -> bool {
    if !so_com_ctrl {
        return true;
    }
    ctrl_ha.is_some_and(|d| d >= ESPERA_DO_SELO)
}

/// O valor com que a aba Arquivos abre: o que ficou guardado na última vez, se a opção de lembrar
/// está ligada; senão, desligado, como sempre foi.
pub fn valor_ao_abrir(lembrar: bool, guardado: bool) -> bool {
    lembrar && guardado
}

/// A parte Agentes consulta a rede por versão nova? Sozinha, ao abrir, ou só quando o botão pede.
pub fn consulta_a_rede(sozinho: bool, pelo_botao: bool) -> bool {
    sozinho || pelo_botao
}

/// Quais anéis de uso ficam no canto: o que há para mostrar (conta conectada, uso lido) e o que a
/// pessoa escolheu, serviço por serviço (Claude, Codex, Gemini).
pub fn aneis_escolhidos(a_mostrar: [bool; 3], escolhidos: [bool; 3]) -> [bool; 3] {
    [0, 1, 2].map(|i| a_mostrar[i] && escolhidos[i])
}

/// A letra que a caixa de mensagem usa, em %: a da conversa quando a opção está ligada; senão, a
/// da interface (100).
pub fn letra_da_caixa(na_caixa: bool, letra_da_conversa: u32) -> u32 {
    if na_caixa { letra_da_conversa } else { 100 }
}

/// O Enter manda depois (fila) em vez de entrar no turno? `secondary` é o Ctrl+Enter. A opção
/// "Enter vai para a fila" troca os dois, mas só onde há escolha: com um turno recebendo
/// mensagem. Respondendo a um pedido de permissão ou a uma pergunta, o Enter continua sendo a
/// resposta.
pub fn manda_depois(enter_na_fila: bool, secondary: bool, turno_recebe: bool) -> bool {
    if enter_na_fila && turno_recebe { !secondary } else { secondary }
}

#[cfg(test)]
mod testes {
    use super::*;

    const MS: fn(u64) -> Duration = Duration::from_millis;

    #[test]
    fn a_hora_sai_no_relogio_escolhido() {
        assert_eq!(texto_da_hora(14, 5, Relogio::H24), "14:05");
        assert_eq!(texto_da_hora(14, 5, Relogio::H12), "2:05 PM");
        assert_eq!(texto_da_hora(0, 0, Relogio::H12), "12:00 AM");
        assert_eq!(texto_da_hora(12, 30, Relogio::H12), "12:30 PM");
        assert_eq!(texto_da_hora(9, 7, Relogio::H12), "9:07 AM");
    }

    #[test]
    fn a_faixa_do_nao_perturbe_atravessa_a_meia_noite() {
        assert!(na_faixa(22, 7, 23) && na_faixa(22, 7, 0) && na_faixa(22, 7, 6));
        assert!(!na_faixa(22, 7, 7) && !na_faixa(22, 7, 21));
        assert!(na_faixa(12, 14, 12) && !na_faixa(12, 14, 14));
        assert!(!na_faixa(8, 8, 8), "de e até iguais: sem faixa");
    }

    #[test]
    fn de_fabrica_tudo_avisa_e_nada_toca() {
        let c = Config::default();
        for assunto in [Assunto::Fim(None), Assunto::Fim(Some(1)), Assunto::Pedido, Assunto::Erro, Assunto::Bots(false), Assunto::Bots(true)] {
            assert!(avisa(&c, assunto, 23), "{assunto:?}");
            assert_eq!(som_do_aviso(&c, assunto, 23), None, "{assunto:?}");
        }
    }

    #[test]
    fn cada_assunto_tem_o_interruptor_dele() {
        let c = Config { avisar_fim: false, avisar_bots: false, ..Config::default() };
        assert!(!avisa(&c, Assunto::Fim(Some(900)), 10) && !avisa(&c, Assunto::Bots(true), 10));
        assert!(avisa(&c, Assunto::Pedido, 10) && avisa(&c, Assunto::Erro, 10));
        let c = Config { avisar_pedidos: false, avisar_erros: false, ..Config::default() };
        assert!(!avisa(&c, Assunto::Pedido, 10) && !avisa(&c, Assunto::Erro, 10) && avisa(&c, Assunto::Fim(None), 10));
    }

    #[test]
    fn o_terminou_so_avisa_da_resposta_demorada() {
        let c = Config { avisar_fim_apos: 120, ..Config::default() };
        assert!(!avisa(&c, Assunto::Fim(Some(119)), 10) && avisa(&c, Assunto::Fim(Some(120)), 10));
        // Sem saber quanto levou, avisa: perder o "Terminou" é pior que um a mais.
        assert!(avisa(&c, Assunto::Fim(None), 10));
    }

    #[test]
    fn no_nao_perturbe_so_passa_o_que_trava_trabalho_e_sem_som() {
        let c = Config { nao_perturbe: true, som_dos_avisos: Som::Sempre, ..Config::default() };
        assert!(!avisa(&c, Assunto::Fim(None), 23) && !avisa(&c, Assunto::Bots(false), 2));
        assert!(avisa(&c, Assunto::Pedido, 23) && avisa(&c, Assunto::Erro, 23) && avisa(&c, Assunto::Bots(true), 23));
        assert_eq!(som_do_aviso(&c, Assunto::Pedido, 23), None);
        assert!(avisa(&c, Assunto::Fim(None), 9));
        assert_eq!(som_do_aviso(&c, Assunto::Fim(None), 9), Some("complete"));
        let c = Config { som_dos_avisos: Som::QuandoPrecisa, ..Config::default() };
        assert_eq!((som_do_aviso(&c, Assunto::Fim(None), 9), som_do_aviso(&c, Assunto::Pedido, 9)), (None, Some("message-new-instant")));
    }

    #[test]
    fn o_esc_para_no_primeiro_ou_pede_o_segundo() {
        assert!(para_no_primeiro_esc(Esc::Um, true) && para_no_primeiro_esc(Esc::Um, false));
        assert!(para_no_primeiro_esc(Esc::Automatico, false) && !para_no_primeiro_esc(Esc::Automatico, true));
        assert!(!para_no_primeiro_esc(Esc::Dois, false));
    }

    #[test]
    fn com_ctrl_enter_o_enter_quebra_a_linha() {
        use EnterDaCaixa::*;
        let ctrl = |secondary, shift, vazia, menu| enter_da_caixa(EnviarCom::CtrlEnter, secondary, shift, vazia, menu);
        assert_eq!(ctrl(false, false, false, false), QuebraALinha);
        assert_eq!(ctrl(true, false, false, false), Envia);
        // O Shift+Enter já quebra a linha no campo, e com o menu "/" ou a caixa vazia o Enter não
        // tem o que quebrar.
        assert_eq!(ctrl(false, true, false, false), DoCampo);
        assert_eq!((ctrl(false, false, false, true), ctrl(false, false, true, false)), (DoCampo, DoCampo));
        assert_eq!(ctrl(true, false, true, true), Envia);
        // Como sempre foi, o campo cuida de tudo.
        for (secondary, shift, vazia, menu) in [(false, false, false, false), (true, false, false, false), (false, true, true, false)] {
            assert_eq!(enter_da_caixa(EnviarCom::Enter, secondary, shift, vazia, menu), DoCampo);
        }
    }

    #[test]
    fn o_padrao_de_cada_contador_esta_na_lista_dele() {
        let c = Config::default();
        assert!(LINHAS_DA_CAIXA.contains(&c.linhas_da_caixa));
        assert!(CONTEXTOS_DO_DIFF.contains(&c.contexto_do_diff));
        assert!(DESCANSOS_DA_ABA.contains(&c.navegador_descansa_min));
        assert!(AGENTES_POR_VEZ.contains(&c.agentes_do_ultracode));
        assert!(FRENTES_POR_VEZ.contains(&c.frentes_por_vez));
        assert!(SEM_SINAL.contains(&c.aviso_sem_sinal_min));
        assert!(ESPERAS_DO_FIM.contains(&c.avisar_fim_apos));
    }

    #[test]
    fn os_numeros_sempre_aparecem_por_padrao() {
        assert!(numeros_a_vista(false, None));
        assert!(numeros_a_vista(false, Some(MS(0))));
    }

    #[test]
    fn os_numeros_so_com_ctrl_esperam_150_ms_e_somem_ao_soltar() {
        assert!(!numeros_a_vista(true, None), "sem Ctrl");
        assert!(!numeros_a_vista(true, Some(MS(149))), "toque rápido");
        assert!(numeros_a_vista(true, Some(MS(150))));
        assert!(numeros_a_vista(true, Some(MS(2000))));
    }

    #[test]
    fn a_aba_arquivos_so_lembra_com_a_opcao_ligada() {
        assert!(!valor_ao_abrir(false, true), "sem lembrar, abre desligada como sempre");
        assert!(valor_ao_abrir(true, true));
        assert!(!valor_ao_abrir(true, false));
    }

    #[test]
    fn a_versao_nova_so_pelo_botao() {
        assert!(consulta_a_rede(true, false));
        assert!(!consulta_a_rede(false, false), "só pelo botão: abrir a parte não consulta");
        assert!(consulta_a_rede(false, true), "o botão sempre consulta");
    }

    #[test]
    fn os_aneis_escolhidos_cortam_so_o_que_havia_para_mostrar() {
        assert_eq!(aneis_escolhidos([true, true, true], [true, true, true]), [true, true, true]);
        assert_eq!(aneis_escolhidos([true, true, false], [true, false, true]), [true, false, false]);
        assert_eq!(aneis_escolhidos([false, true, true], [true, true, false]), [false, true, false]);
    }

    #[test]
    fn a_letra_da_caixa_segue_a_da_conversa_so_se_ligada() {
        assert_eq!(letra_da_caixa(false, 130), 100);
        assert_eq!(letra_da_caixa(true, 130), 130);
        assert_eq!(letra_da_caixa(true, 100), 100);
    }

    #[test]
    fn o_enter_na_fila_troca_o_ctrl_enter_so_com_turno_que_recebe() {
        // Como era: o Enter entra no turno, o Ctrl+Enter manda depois.
        assert!(!manda_depois(false, false, true));
        assert!(manda_depois(false, true, true));
        // Enter para a fila: o Ctrl+Enter é que entra no turno.
        assert!(manda_depois(true, false, true));
        assert!(!manda_depois(true, true, true));
        // Sem turno que receba (parado, pedido aberto, esperando agentes): nada muda.
        assert!(!manda_depois(true, false, false));
        assert!(manda_depois(true, true, false));
    }
}
