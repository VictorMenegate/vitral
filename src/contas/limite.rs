//! O limite do plano no texto do erro de um turno: o que ele para (a conta, ou só um modelo) e
//! quando volta. Uma leitura só para o motor (a troca de conta, a reserva dos bots) e para a tela
//! (o cartão e a faixa): eram três listas de frases, e nenhuma conhecia "You've hit your session
//! limit" nem "You're out of usage credits" (17/12/2026).

/// O que o limite do erro para.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Limite {
    /// O plano inteiro (a sessão de 5 h, a semana, os créditos).
    Conta,
    /// Só este modelo ("Fable"): a conta segue rodando os outros.
    Modelo(String),
}

/// As famílias que têm limite próprio no plano.
const FAMILIAS: [&str; 4] = ["Fable", "Opus", "Sonnet", "Haiku"];

/// O erro é o limite do plano? As frases são as do Claude Code 2.1.346 ("You've hit your session
/// limit · resets 3pm", "… weekly limit", "… Fable limit", "You're out of usage credits") e as das
/// versões de antes ("Claude AI usage limit reached|<segundos>"), mais as do Codex e do Gemini. O
/// limite de requisições ("rate limit"), o da conversa ("context limit reached") e o de subagentes
/// não são o do plano.
pub fn limite_no_erro(erro: &str) -> Option<Limite> {
    let t = erro.replace('\u{2019}', "'").to_lowercase();
    if ["rate limit", "rate_limit", "context limit", "subagent", "fast limit"].iter().any(|x| t.contains(x)) {
        return None;
    }
    let da_familia = FAMILIAS.iter().find(|f| {
        let f = f.to_lowercase();
        t.contains(&format!("hit your {f} limit")) || t.contains(&format!("{f} limit reached"))
    });
    if let Some(familia) = da_familia {
        return Some(Limite::Modelo(familia.to_string()));
    }
    // "hit your … limit", com até três palavras no meio (o nome da janela).
    let da_janela = t.split("hit your ").skip(1).any(|resto| {
        let mut palavras = resto.split(|c: char| !c.is_alphanumeric() && c != '-').take(4);
        palavras.any(|p| p == "limit")
    });
    let do_plano =
        ["usage limit", "usage_limit", "session limit", "weekly limit", "limit reached", "spend limit", "out of extra usage", "out of usage credits", "out of credits", "quota"];
    (da_janela || do_plano.iter().any(|x| t.contains(x))).then_some(Limite::Conta)
}

/// Quando o texto do erro diz que o limite volta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Volta {
    /// O instante (segundos Unix): o número depois do "|", ou a data com a hora.
    Em(u64),
    /// Só a hora do dia ("resets 3pm"): hoje ou amanhã, conforme quando o erro veio.
    AsHoras(u32, u32),
}

impl Volta {
    /// O instante, contando de `agora`: a próxima vez que a hora chega. A que acabou de passar vale
    /// como já chegada: "resets 3pm" ouvido às 15:00:05 não é amanhã às 15:00.
    pub fn segundos(self, agora: u64) -> Option<u64> {
        match self {
            Volta::Em(instante) => Some(instante),
            Volta::AsHoras(h, m) => {
                let hoje = crate::modelo::no_fuso_local(agora as i64).date_naive();
                let no_dia = |dia: chrono::NaiveDate| no_local(dia, h, m);
                no_dia(hoje).filter(|alvo| *alvo + ACABOU_DE_PASSAR > agora).or_else(|| no_dia(hoje.succ_opt()?))
            }
        }
    }
}

/// Dez minutos.
const ACABOU_DE_PASSAR: u64 = 600;

fn no_local(dia: chrono::NaiveDate, h: u32, m: u32) -> Option<u64> {
    let instante = dia.and_hms_opt(h, m, 0)?.and_local_timezone(chrono::Local).earliest()?.timestamp();
    u64::try_from(instante).ok()
}

/// Quando o limite volta, pelo texto: depois de "try again at " ou "resets " (com "at "
/// opcional), a hora ("3pm", "3:30 pm", "15:00") ou a data com a hora ("Dec 19, 9am"); ou os
/// segundos Unix depois de "|" no fim (o formato antigo do Claude Code). A data vem sem o ano: vale
/// a ocorrência mais perto de `agora` (o erro pode ser de uma conversa antiga).
pub fn volta_no_erro(erro: &str, agora: u64) -> Option<Volta> {
    let baixo = erro.to_ascii_lowercase();
    for gatilho in ["try again at ", "resets "] {
        if let Some(p) = baixo.find(gatilho) {
            let resto = &baixo[p + gatilho.len()..];
            let resto = resto.strip_prefix("at ").unwrap_or(resto);
            return hora_no_comeco(resto).map(|(h, m)| Volta::AsHoras(h, m)).or_else(|| data_no_comeco(resto, agora).map(Volta::Em));
        }
    }
    let (_, fim) = erro.trim_end().rsplit_once('|')?;
    fim.parse().ok().filter(|_| fim.len() >= 9 && fim.bytes().all(|b| b.is_ascii_digit())).map(Volta::Em)
}

const MESES: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

/// "dec 19, 9am", "dec 19 at 9:30pm" ou "december 19, 2026, 9am" no começo de `t` (em minúsculas).
fn data_no_comeco(t: &str, agora: u64) -> Option<u64> {
    use chrono::Datelike as _;
    let mes = MESES.iter().position(|m| t.starts_with(m))? as u32 + 1;
    let resto = t.trim_start_matches(|c: char| c.is_ascii_alphabetic()).trim_start_matches(['.', ' ']);
    let digitos = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let n = digitos(resto);
    let dia: u32 = resto.get(..n).filter(|_| n == 1 || n == 2)?.parse().ok()?;
    let solta = |s: &'_ str| -> usize { s.len() - s.trim_start_matches([',', ' ']).len() };
    let mut resto = &resto[n..];
    resto = &resto[solta(resto)..];
    let mut ano = None;
    if digitos(resto) == 4 {
        ano = resto[..4].parse::<i32>().ok();
        resto = &resto[4..];
        resto = &resto[solta(resto)..];
    }
    let (h, m) = hora_no_comeco(resto.strip_prefix("at ").unwrap_or(resto))?;
    let em = |ano: i32| no_local(chrono::NaiveDate::from_ymd_opt(ano, mes, dia)?, h, m);
    match ano {
        Some(ano) => em(ano),
        None => {
            let este = crate::modelo::no_fuso_local(agora as i64).year();
            [este - 1, este, este + 1].into_iter().filter_map(em).min_by_key(|t| t.abs_diff(agora))
        }
    }
}

/// "3pm", "3:30 pm", "12:05 AM" ou "15:00" no começo de `t` (em minúsculas), em 24 h. Sem am/pm,
/// só com os minutos ("15:00"): um número solto não é hora.
fn hora_no_comeco(t: &str) -> Option<(u32, u32)> {
    let digitos = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let n = digitos(t);
    if n == 0 || n > 2 {
        return None;
    }
    let hora: u32 = t[..n].parse().ok()?;
    let mut resto = &t[n..];
    let mut minutos = None;
    if let Some(depois) = resto.strip_prefix(':') {
        if digitos(depois) != 2 {
            return None;
        }
        minutos = Some(depois[..2].parse::<u32>().ok()?);
        resto = &depois[2..];
    }
    let resto = resto.strip_prefix(' ').unwrap_or(resto);
    let meridiano = ["am", "pm"].into_iter().find(|m| resto.starts_with(m) && !resto[2..].starts_with(|c: char| c.is_ascii_alphabetic()));
    let hora = match meridiano {
        Some(m) if (1..=12).contains(&hora) => hora % 12 + if m == "pm" { 12 } else { 0 },
        Some(_) => return None,
        None if minutos.is_some() && hora < 24 => hora,
        None => return None,
    };
    let minutos = minutos.unwrap_or(0);
    (minutos < 60).then_some((hora, minutos))
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Os textos tirados do Claude Code 2.1.346 e das conversas do dono.
    #[test]
    fn as_frases_do_limite() {
        for conta in [
            "You've hit your limit · resets 3pm",
            "You've hit your session limit · resets 2pm (America/Sao_Paulo)",
            "You've hit your weekly limit · resets Dec 19, 9am (America/Sao_Paulo)",
            "You\u{2019}ve hit your usage limit. Upgrade to Pro",
            "You've hit your monthly spend limit",
            "Claude AI usage limit reached|1789000000",
            "You're out of usage credits. Run /usage-credits to keep using",
            "You're out of extra usage",
            "5-hour limit reached ∙ resets 3pm",
        ] {
            assert_eq!(limite_no_erro(conta), Some(Limite::Conta), "{conta}");
        }
        assert_eq!(
            limite_no_erro("Error during compaction: You've hit your Fable limit · resets Nov 28, 9am. Switch to another model, or manage usage credits at https://claude.ai/settings/usage"),
            Some(Limite::Modelo("Fable".into()))
        );
        assert_eq!(limite_no_erro("Opus limit reached"), Some(Limite::Modelo("Opus".into())));
        for outro in [
            "rate limit exceeded",
            "Rate limit reached for requests",
            "Context limit reached",
            "Concurrent subagent limit reached. You can run 3",
            "Failed to authenticate: OAuth token revoked",
            "API Error: 529 overloaded",
            "You hit your head on the speed limit sign",
            "",
        ] {
            assert_eq!(limite_no_erro(outro), None, "{outro}");
        }
    }

    #[test]
    fn a_hora_do_texto_em_24_horas() {
        let h = |t: &str| volta_no_erro(t, 1_797_530_000);
        assert_eq!(h("try again at 12:30 PM"), Some(Volta::AsHoras(12, 30)));
        assert_eq!(h("try again at 12:05 AM"), Some(Volta::AsHoras(0, 5)));
        assert_eq!(h("You've hit your limit · resets 3pm"), Some(Volta::AsHoras(15, 0)));
        assert_eq!(h("resets 3:30pm (America/Sao_Paulo)"), Some(Volta::AsHoras(15, 30)));
        assert_eq!(h("resets at 15:00"), Some(Volta::AsHoras(15, 0)));
        assert_eq!(h("Claude AI usage limit reached|1789000000"), Some(Volta::Em(1_789_000_000)));
        assert_eq!(h("resets 3"), None);
        assert_eq!(h("limit reached|123"), None);
        assert_eq!(h("falhou"), None);
    }

    /// O limite da semana volta noutro dia: "resets Dec 19, 9am" dava nada, e o cartão dizia só
    /// "Volta quando o limite renovar".
    #[test]
    fn a_data_do_texto() {
        // 17/12/2026, meio-dia local.
        let agora = no_local(chrono::NaiveDate::from_ymd_opt(2026, 12, 17).unwrap(), 12, 0).unwrap();
        let em = |a, m, d, h, min| Some(Volta::Em(no_local(chrono::NaiveDate::from_ymd_opt(a, m, d).unwrap(), h, min).unwrap()));
        assert_eq!(volta_no_erro("You've hit your weekly limit · resets Dec 19, 9am (America/Sao_Paulo)", agora), em(2026, 12, 19, 9, 0));
        assert_eq!(volta_no_erro("resets December 19 at 9:30pm", agora), em(2026, 12, 19, 21, 30));
        // Vira o ano; e o erro de uma conversa antiga continua no passado.
        assert_eq!(volta_no_erro("resets Jan 2, 9am", agora), em(2027, 1, 2, 9, 0));
        assert_eq!(volta_no_erro("resets Nov 28, 9am", agora), em(2026, 11, 28, 9, 0));
        assert_eq!(volta_no_erro("resets Dec 19, 2026, 9am", agora), em(2026, 12, 19, 9, 0));
        assert_eq!(volta_no_erro("resets Dec 40, 9am", agora), None);
        assert_eq!(volta_no_erro("resets soon", agora), None);
    }

    #[test]
    fn a_volta_e_o_proximo_horario() {
        let agora = 1_797_530_000;
        let volta = Volta::AsHoras(15, 0).segundos(agora).unwrap();
        assert!(volta > agora && volta <= agora + 25 * 3600, "{volta}");
        assert_eq!(crate::modelo::hora_local(volta), "15:00");
        assert_eq!(Volta::AsHoras(15, 0).segundos(volta + 5), Some(volta), "acabou de passar");
        assert_eq!(Volta::AsHoras(15, 0).segundos(volta + 3600).map(crate::modelo::hora_local).as_deref(), Some("15:00"));
        assert!(Volta::AsHoras(15, 0).segundos(volta + 3600).unwrap() > volta + 3600);
        assert_eq!(Volta::Em(5).segundos(agora), Some(5));
    }
}
