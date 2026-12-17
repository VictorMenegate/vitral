//! Qual conta do Claude roda o turno. Tudo puro (sem motor nem janela): o motor junta a situação de
//! cada conta (`Motor::situacoes`) e as telas só mostram o que sai daqui.
//!
//! A conta escolhida fica escolhida: quando ela não pode rodar (sem login, ou no limite do plano),
//! o turno é **desviado** para outra e volta sozinho quando ela puder (dono, 17/12/2026: "quando
//! clica pra trocar ele não troca se não tiver conectada e não avisa nada").

use super::{AUTOMATICA, Plano};
use crate::motor::Uso;

/// Uma conta na hora da escolha.
#[derive(Clone, Debug, PartialEq)]
pub struct Situacao {
    pub id: String,
    /// Perdeu o login (ou nunca entrou).
    pub sem_login: bool,
    /// A Anthropic recusou o token na busca do uso: pode ainda renovar, então só vai por último.
    pub duvidosa: bool,
    /// No limite do plano até este instante.
    pub no_limite: Option<u64>,
    /// A janela mais cheia, de 0 a 1: a conta de menor aperto tem mais folga.
    pub aperto: f64,
}

impl Situacao {
    /// Pode rodar um turno agora.
    pub fn pode(&self) -> bool {
        !self.sem_login && self.no_limite.is_none()
    }
}

/// Por que o turno não roda na conta escolhida.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motivo {
    SemLogin,
    /// No limite do plano até este instante.
    NoLimite(u64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Escolhida {
    pub id: String,
    /// O turno vai nesta conta no lugar da escolhida, por este motivo.
    pub desvio: Option<Motivo>,
}

/// A conta do próximo turno. `escolha`: o id da conta, ou `AUTOMATICA` (a de maior folga); uma que
/// não existe mais vale como a automática. `troca_no_limite`: a opção "Trocar sozinho no limite",
/// que vale para a conta escolhida à mão. Sem login não há escolha: vai outra, se houver. `None` só
/// sem conta nenhuma.
pub fn escolher(escolha: &str, contas: &[Situacao], troca_no_limite: bool) -> Option<Escolhida> {
    let fica = |id: &str| Some(Escolhida { id: id.to_string(), desvio: None });
    let Some(pedida) = contas.iter().find(|c| escolha != AUTOMATICA && c.id == escolha) else {
        return melhor(contas.iter()).and_then(|c| fica(&c.id));
    };
    let motivo = match (pedida.sem_login, pedida.no_limite) {
        (true, _) => Motivo::SemLogin,
        (false, Some(ate)) if troca_no_limite => Motivo::NoLimite(ate),
        _ => return fica(&pedida.id),
    };
    // Sem login, até uma conta no limite é melhor que nenhuma (o erro dela diz a hora em que
    // volta); no limite, só vale trocar por uma que rode.
    let outra = melhor(contas.iter().filter(|c| c.id != pedida.id && if motivo == Motivo::SemLogin { !c.sem_login } else { c.pode() }));
    match outra {
        Some(outra) => Some(Escolhida { id: outra.id.clone(), desvio: Some(motivo) }),
        None => fica(&pedida.id),
    }
}

/// A de maior folga: com login, aceita pela Anthropic, fora do limite (com todas nele, a que volta
/// primeiro) e com a janela mais cheia menos cheia.
pub fn melhor<'a>(contas: impl Iterator<Item = &'a Situacao>) -> Option<&'a Situacao> {
    contas.min_by_key(|c| (c.sem_login, c.no_limite.is_some(), c.no_limite.unwrap_or(0), c.duvidosa, (c.aperto * 1000.0) as i64))
}

/// A janela mais cheia da conta, de 0 a 1. Só a de 5 h (como era) mandava o turno para a conta com
/// a semana quase no fim.
pub fn aperto(uso: &Uso) -> f64 {
    [uso.cinco_horas, uso.semana].into_iter().flatten().fold(0.0, f64::max)
}

/// Até quando a conta está esgotada pelos números lidos (uma janela geral em 100% que ainda não
/// renovou, sem créditos extras cobrindo): vale também depois de reabrir o Vitral, quando a recusa
/// de um turno já se perdeu.
pub fn esgotada_ate(uso: &Uso, plano: Option<&Plano>, agora: u64) -> Option<u64> {
    if creditos_cobrem(plano) {
        return None;
    }
    [(uso.cinco_horas, uso.renova_5h), (uso.semana, uso.renova_semana)]
        .into_iter()
        .filter(|(fracao, _)| fracao.is_some_and(|f| f >= 1.0))
        .filter_map(|(_, renova)| renova.and_then(|r| u64::try_from(r).ok()).filter(|r| *r > agora))
        .max()
}

/// O mesmo para o limite de um modelo só ("Semana · Fable" em 100%). `modelo`: o do turno, como
/// vai ao Claude Code ("fable", "claude-fable-5-2").
pub fn modelo_esgotado_ate(plano: Option<&Plano>, modelo: &str, agora: u64) -> Option<u64> {
    if creditos_cobrem(plano) {
        return None;
    }
    plano?
        .por_modelo
        .iter()
        .filter(|(nome, fracao, _)| *fracao >= 1.0 && do_modelo(nome, modelo))
        .filter_map(|(.., renova)| renova.and_then(|r| u64::try_from(r).ok()).filter(|r| *r > agora))
        .max()
}

fn creditos_cobrem(plano: Option<&Plano>) -> bool {
    plano.and_then(|p| p.creditos.as_ref()).is_some_and(|c| c.parada.is_none())
}

/// O limite de `nome` ("Fable", "fable", "Opus 5") é o do modelo do turno.
pub fn do_modelo(nome: &str, modelo: &str) -> bool {
    let familia = nome.split_whitespace().next().unwrap_or_default().to_lowercase();
    !familia.is_empty() && modelo.to_lowercase().contains(&familia)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::contas::{Creditos, Parada};

    const AGORA: u64 = 1_797_530_000;

    fn conta(id: &str) -> Situacao {
        Situacao { id: id.into(), sem_login: false, duvidosa: false, no_limite: None, aperto: 0.2 }
    }

    fn ficou(id: &str) -> Option<Escolhida> {
        Some(Escolhida { id: id.into(), desvio: None })
    }

    fn desviou(id: &str, motivo: Motivo) -> Option<Escolhida> {
        Some(Escolhida { id: id.into(), desvio: Some(motivo) })
    }

    #[test]
    fn a_escolhida_que_pode_rodar_fica() {
        let contas = [Situacao { aperto: 0.9, ..conta("a") }, conta("b")];
        assert_eq!(escolher("a", &contas, true), ficou("a"));
    }

    /// No limite, o turno vai para a outra e volta sozinho quando a escolhida renova: a escolha
    /// não muda. Com a opção desligada, fica nela.
    #[test]
    fn no_limite_desvia_enquanto_ele_dura() {
        let presa = Situacao { no_limite: Some(AGORA + 60), ..conta("a") };
        let contas = [presa.clone(), conta("b")];
        assert_eq!(escolher("a", &contas, true), desviou("b", Motivo::NoLimite(AGORA + 60)));
        assert_eq!(escolher("a", &contas, false), ficou("a"));
        assert_eq!(escolher("a", &[conta("a"), conta("b")], true), ficou("a"));
        // Sem outra que rode, não adianta trocar: nem por uma sem login, nem por outra no limite.
        let sem = Situacao { sem_login: true, ..conta("b") };
        let cheia = Situacao { no_limite: Some(AGORA + 10), ..conta("c") };
        assert_eq!(escolher("a", &[presa, sem, cheia], true), ficou("a"));
    }

    /// Sem login não é questão de opção: vai outra com login. Sem nenhuma, fica a escolhida, e o
    /// erro diz onde entrar.
    #[test]
    fn sem_login_vai_outra_que_tenha() {
        let sem = Situacao { sem_login: true, ..conta("a") };
        assert_eq!(escolher("a", &[sem.clone(), conta("b")], false), desviou("b", Motivo::SemLogin));
        let cheia = Situacao { no_limite: Some(AGORA + 10), ..conta("b") };
        assert_eq!(escolher("a", &[sem.clone(), cheia], false), desviou("b", Motivo::SemLogin));
        let outra_sem = Situacao { sem_login: true, ..conta("b") };
        assert_eq!(escolher("a", &[sem, outra_sem], false), ficou("a"));
    }

    #[test]
    fn a_automatica_prefere_quem_roda_e_tem_mais_folga() {
        let contas = [
            Situacao { sem_login: true, aperto: 0.0, ..conta("sem") },
            Situacao { duvidosa: true, aperto: 0.0, ..conta("duvidosa") },
            Situacao { no_limite: Some(AGORA + 5), aperto: 0.0, ..conta("cheia") },
            Situacao { aperto: 0.7, ..conta("apertada") },
            Situacao { aperto: 0.3, ..conta("folgada") },
        ];
        assert_eq!(escolher(AUTOMATICA, &contas, false), ficou("folgada"));
        // Uma conta que saiu do cadastro vale como a automática.
        assert_eq!(escolher("sumiu", &contas, false), ficou("folgada"));
        // Com todas no limite, a que volta primeiro.
        let cheias = [Situacao { no_limite: Some(AGORA + 500), ..conta("a") }, Situacao { no_limite: Some(AGORA + 50), ..conta("b") }];
        assert_eq!(escolher(AUTOMATICA, &cheias, true), ficou("b"));
        assert_eq!(escolher(AUTOMATICA, &[], true), None);
    }

    #[test]
    fn o_aperto_e_o_da_janela_mais_cheia() {
        assert_eq!(aperto(&Uso { cinco_horas: Some(0.1), semana: Some(0.95), ..Uso::default() }), 0.95);
        assert_eq!(aperto(&Uso::default()), 0.0);
    }

    #[test]
    fn a_janela_cheia_esgota_ate_renovar() {
        let volta = AGORA as i64 + 900;
        let cheia = Uso { cinco_horas: Some(0.2), semana: Some(1.0), renova_semana: Some(volta), ..Uso::default() };
        assert_eq!(esgotada_ate(&cheia, None, AGORA), Some(AGORA + 900));
        assert_eq!(esgotada_ate(&cheia, None, AGORA + 900), None, "já renovou");
        assert_eq!(esgotada_ate(&Uso { semana: Some(0.99), ..cheia }, None, AGORA), None);
        assert_eq!(esgotada_ate(&Uso { renova_semana: None, ..cheia }, None, AGORA), None, "sem a hora, não prende a conta");
        // Créditos extras cobrindo: a conta segue rodando.
        let creditos = |parada| Plano { creditos: Some(Creditos { usados: 0, limite: None, moeda: "USD".into(), casas: 2, parada }), ..Plano::default() };
        assert_eq!(esgotada_ate(&cheia, Some(&creditos(None)), AGORA), None);
        assert_eq!(esgotada_ate(&cheia, Some(&creditos(Some(Parada::SemCreditos))), AGORA), Some(AGORA + 900));
    }

    #[test]
    fn o_limite_de_um_modelo_so_vale_para_ele() {
        let plano = Plano { por_modelo: vec![("Fable".into(), 1.0, Some(AGORA as i64 + 60)), ("Opus".into(), 0.4, Some(AGORA as i64 + 60))], ..Plano::default() };
        assert_eq!(modelo_esgotado_ate(Some(&plano), "claude-fable-5-2", AGORA), Some(AGORA + 60));
        assert_eq!(modelo_esgotado_ate(Some(&plano), "fable", AGORA), Some(AGORA + 60));
        assert_eq!(modelo_esgotado_ate(Some(&plano), "opus", AGORA), None);
        assert_eq!(modelo_esgotado_ate(Some(&plano), "", AGORA), None);
    }
}
