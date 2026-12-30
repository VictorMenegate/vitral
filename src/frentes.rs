//! Frentes: uma conversa divide o trabalho, abre outras para fazer cada parte e recebe os resultados
//! juntos. Quem abre é a coordenadora; quem faz é a frente.
//!
//! O desenho segue o que se mediu em quem já faz isso (pesquisa de 30/12/2026, no LEIA-ME):
//!
//! - quem planeja não programa, e cada frente devolve **um** repasse, que o Vitral entrega; ninguém
//!   disputa um arquivo de estado (Cursor);
//! - o combinado é escrito **antes**, como critérios, e quem confere não é quem fez (Factory): a
//!   frente nasce com o "Até terminar" ligado e a lista do contrato;
//! - poucas ao mesmo tempo, e quem escreve na mesma pasta espera a vez;
//! - uma leva volta inteira, numa mensagem só: a coordenadora acorda uma vez, e não a cada frente.
//!
//! Aqui só há funções puras. Quem abre conversa e entrega é `motor/frentes.rs`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{ate_terminar::AteTerminar, modelo::Agente};

/// O nome da ferramenta da coordenadora.
pub const FERRAMENTA: &str = "abrir_frente";

/// Quem assina a entrega da leva na conversa da coordenadora.
pub const REMETENTE: &str = "Frentes";

/// Quantas frentes abertas uma conversa pode ter.
pub const MAX_ABERTAS: usize = 8;

/// Quantas frentes uma conversa abre desde a sua última mensagem: sem um teto, cada leva que volta
/// poderia abrir outra, para sempre.
pub const MAX_SEM_VOCE: usize = 24;

/// Quanto do repasse de uma frente vai para a coordenadora.
pub const MAX_REPASSE: usize = 6_000;

/// Em que pé está uma frente. Vai gravado como texto; o de uma versão mais nova abre como parada,
/// para nada recomeçar sozinho.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum Estado {
    /// Espera a vez.
    #[default]
    Esperando,
    Rodando,
    Pronta,
    /// Parou sem terminar.
    ComErro,
    /// Você a parou.
    Parada,
}

impl From<String> for Estado {
    fn from(nome: String) -> Self {
        match nome.as_str() {
            "esperando" => Estado::Esperando,
            "rodando" => Estado::Rodando,
            "pronta" => Estado::Pronta,
            "com_erro" => Estado::ComErro,
            _ => Estado::Parada,
        }
    }
}

impl From<Estado> for String {
    fn from(estado: Estado) -> Self {
        match estado {
            Estado::Esperando => "esperando",
            Estado::Rodando => "rodando",
            Estado::Pronta => "pronta",
            Estado::ComErro => "com_erro",
            Estado::Parada => "parada",
        }
        .into()
    }
}

/// O que faz de uma conversa uma frente de outra.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Frente {
    /// O chat que a abriu.
    pub de: String,
    /// Só lê: os pedidos de permissão dela são negados, e ela não espera a vez da pasta.
    pub so_ler: bool,
    pub estado: Estado,
    /// O pedido, enquanto ela espera a vez.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub pedido: String,
    /// O que ela disse por último, guardado até a leva acabar.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub repasse: String,
    /// O resultado já foi para a coordenadora.
    pub entregue: bool,
    /// Erros seguidos da frente sem lista (a com lista conta na lista), e o limite do plano seguido
    /// (`ate_terminar::ainda_cabe`).
    pub erros: u32,
    pub plano: u32,
    pub aberta_em: u64,
    pub comecou_em: u64,
    pub terminou_em: u64,
}

impl Frente {
    pub fn aberta(&self) -> bool {
        matches!(self.estado, Estado::Esperando | Estado::Rodando)
    }

    /// Só lê agora: depois que acaba, quem fala com ela é você, e ela volta ao normal.
    pub fn so_le(&self) -> bool {
        self.so_ler && self.aberta()
    }
}

/// Como a frente fica quando a lista dela está parada: a que só respondeu a outra conversa não passa por
/// pronta. `None` sem lista parada.
pub fn parada_pela_lista(lista: Option<&AteTerminar>) -> Option<Estado> {
    let lista = lista.filter(|l| l.ligada() && !l.segue())?;
    Some(if lista.pausada { Estado::Parada } else { Estado::ComErro })
}

// ---------- a vez ----------

/// Uma frente aberta, como a escolha da vez a vê.
#[derive(Clone, Debug)]
pub struct Vez {
    pub id: String,
    pub rodando: bool,
    pub so_ler: bool,
    pub pasta: PathBuf,
    pub aberta_em: u64,
}

/// As que podem começar agora, na ordem em que foram abertas: até `teto` ao mesmo tempo, e nunca
/// duas escrevendo na mesma pasta (ou uma dentro da outra).
pub fn podem_comecar(frentes: &[Vez], teto: usize) -> Vec<String> {
    let mut rodando: Vec<&Vez> = frentes.iter().filter(|f| f.rodando).collect();
    let mut esperando: Vec<&Vez> = frentes.iter().filter(|f| !f.rodando).collect();
    esperando.sort_by_key(|f| f.aberta_em);
    let mut comecam = Vec::new();
    for frente in esperando {
        if rodando.len() >= teto.max(1) {
            break;
        }
        if !frente.so_ler && rodando.iter().any(|r| !r.so_ler && mesma_pasta(&r.pasta, &frente.pasta)) {
            continue;
        }
        rodando.push(frente);
        comecam.push(frente.id.clone());
    }
    comecam
}

fn mesma_pasta(a: &Path, b: &Path) -> bool {
    a.starts_with(b) || b.starts_with(a)
}

// ---------- a ferramenta ----------

/// O que a coordenadora pediu.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pedido {
    pub titulo: String,
    pub pedido: String,
    pub pronto_quando: Vec<String>,
    pub agente: Option<Agente>,
    pub modelo: Option<String>,
    pub pasta: Option<String>,
    pub so_ler: bool,
}

/// Lê e confere os argumentos. O erro vai ao agente, que conserta e chama de novo.
pub fn ler_pedido(a: &Value) -> Result<Pedido, String> {
    let campo = |chave: &str| a[chave].as_str().map(str::trim).filter(|t| !t.is_empty()).map(str::to_string);
    let pronto_quando: Vec<String> = match &a["pronto_quando"] {
        Value::Array(itens) => itens.iter().filter_map(|i| i.as_str()).map(str::to_string).collect(),
        // Num texto só, um critério por linha.
        Value::String(texto) => texto.lines().map(|l| l.trim_start_matches(['-', '*', ' ']).to_string()).collect(),
        _ => Vec::new(),
    };
    let pronto_quando: Vec<String> = pronto_quando.into_iter().map(|c| c.trim().to_string()).filter(|c| !c.is_empty()).collect();
    let so_ler = a["so_ler"].as_bool().unwrap_or(a["so_ler"].as_str() == Some("true"));
    let pedido = campo("pedido").ok_or("Escreva o `pedido` da frente, com todo o contexto: ela não vê esta conversa.")?;
    if !so_ler && pronto_quando.is_empty() {
        return Err("Diga em `pronto_quando` como se sabe que a frente acabou: um critério por item, que outro agente possa \
                    conferir. Para uma pesquisa, sem escrever nada, mande so_ler."
            .into());
    }
    let agente = match campo("agente") {
        None => None,
        Some(nome) => Some(
            Agente::TODOS
                .into_iter()
                .find(|x| x.nome().eq_ignore_ascii_case(&nome))
                .ok_or_else(|| format!("Não conheço o agente \"{nome}\". Os que existem: {}.", nomes(&Agente::TODOS)))?,
        ),
    };
    Ok(Pedido { titulo: campo("titulo").unwrap_or_default(), pedido, pronto_quando, agente, modelo: campo("modelo"), pasta: campo("pasta"), so_ler })
}

pub fn nomes(agentes: &[Agente]) -> String {
    agentes.iter().map(|a| a.nome()).collect::<Vec<_>>().join(", ")
}

// ---------- os textos ----------

/// O que entra no prompt de sistema da frente, junto com o do "Até terminar".
pub fn prompt(so_ler: bool) -> String {
    let regra = if so_ler {
        "Você só lê: não mude arquivo nenhum nem rode comando que escreva. Responda com o que achou, com o arquivo e a linha, e diga o \
         que não conseguiu confirmar."
    } else {
        "Cumpra o combinado (a lista de lista_ate_terminar veio dele): você muda o estado dos itens, nunca o texto deles. Não faça \
         commit, push nem publicação sem o pedido dizer."
    };
    format!(
        "\
# Frente
Esta conversa é uma frente: outra conversa do Vitral (a coordenadora) a abriu para uma parte do trabalho. Você não vê a conversa \
dela; o que precisa está no pedido.
- Faça só o que o pedido diz. O que achar fora dele, conte no fim, sem mexer.
- {regra}
- A sua última resposta volta para a coordenadora. Escreva-a em até 40 linhas, com estes quatro títulos: Feito, Prova (os comandos \
e o que deram, os arquivos), Fora do pedido (o que viu e não mexeu) e Falta. Sem o que contar num deles, escreva \"nada\"."
    )
}

/// O resultado de uma frente, para a entrega da leva.
pub struct Resultado<'a> {
    pub id: &'a str,
    pub titulo: &'a str,
    pub pasta: String,
    pub frente: &'a Frente,
    pub lista: Option<&'a AteTerminar>,
}

/// "pronta, 3 de 3", "parou, 1 de 2 (o erro se repetiu 5 vezes)", "você a parou".
pub fn situacao(frente: &Frente, lista: Option<&AteTerminar>) -> String {
    let nome = match frente.estado {
        Estado::Esperando => "espera a vez",
        Estado::Rodando => "trabalhando",
        Estado::Pronta => "pronta",
        Estado::ComErro => "parou",
        Estado::Parada => "parada pelo usuário",
    };
    let Some(lista) = lista.filter(|l| l.total() > 0) else {
        return nome.into();
    };
    let motivo = if frente.estado == Estado::ComErro && !lista.parou.is_empty() { format!(" ({})", lista.parou) } else { String::new() };
    format!("{nome}, {}{motivo}", lista.placar())
}

/// A leva para a coordenadora: o que aparece na conversa (uma linha por frente) e o que vai só ao
/// agente (os repasses).
pub fn entrega_da_leva(resultados: &[Resultado]) -> (String, String) {
    let mut linha = match resultados.len() {
        1 => "1 frente terminou.".to_string(),
        n => format!("{n} frentes terminaram."),
    };
    let mut extra = String::new();
    for r in resultados {
        let situacao = situacao(r.frente, r.lista);
        linha.push_str(&format!("\n\n{}: {situacao}.", r.titulo));
        extra.push_str(&format!("# Frente \"{}\" (chat {})\nEstado: {situacao}. Pasta: {}\n", r.titulo, r.id, r.pasta));
        if let Some(lista) = r.lista.filter(|l| l.total() > 0) {
            extra.push_str(&format!("{}\n", lista.para_o_agente()));
        }
        let repasse = if r.frente.repasse.trim().is_empty() { "(não deixou repasse)" } else { r.frente.repasse.trim() };
        extra.push_str(&format!("\n{repasse}\n\n"));
    }
    extra.push_str(
        "Os repasses são o que cada frente diz: confira você o que importa antes de dar por pronto. Para pedir mais a uma delas, use \
         mensagem_para_chat com o id; a resposta volta do mesmo jeito. Depois junte os resultados e siga.",
    );
    if resultados.iter().any(|r| r.frente.estado == Estado::Parada) {
        extra.push_str(" A que o usuário parou fica parada: não a retome nem refaça a parte dela sem ele pedir.");
    }
    (linha, extra)
}

/// O repasse que cabe: o fim é onde ficam a prova e o que falta, então o corte sai do meio.
pub fn cortar_repasse(texto: &str) -> String {
    let texto = texto.trim();
    let total = texto.chars().count();
    if total <= MAX_REPASSE {
        return texto.to_string();
    }
    let metade = MAX_REPASSE / 2;
    let comeco: String = texto.chars().take(metade).collect();
    let fim: String = texto.chars().skip(total - metade).collect();
    format!("{comeco}\n(… cortado …)\n{fim}")
}

#[cfg(test)]
mod testes {
    use serde_json::json;

    use super::*;

    fn vez(id: &str, rodando: bool, so_ler: bool, pasta: &str, aberta_em: u64) -> Vez {
        Vez { id: id.into(), rodando, so_ler, pasta: pasta.into(), aberta_em }
    }

    #[test]
    fn quem_escreve_na_mesma_pasta_espera_a_vez() {
        let frentes = [vez("a", false, false, "/loja", 1), vez("b", false, false, "/loja/src", 2), vez("c", false, false, "/wt/loja", 3)];
        assert_eq!(podem_comecar(&frentes, 3), ["a", "c"], "a b mexe dentro da pasta da a");
        let frentes = [vez("a", true, false, "/loja", 1), vez("b", false, false, "/loja", 2)];
        assert!(podem_comecar(&frentes, 3).is_empty());
        let so_leem = [vez("a", true, false, "/loja", 1), vez("b", false, true, "/loja", 2), vez("c", false, true, "/loja", 3)];
        assert_eq!(podem_comecar(&so_leem, 3), ["b", "c"], "ler não atrapalha quem escreve");
    }

    #[test]
    fn nao_passam_do_teto_e_entram_na_ordem() {
        let frentes = [vez("c", false, true, "/c", 3), vez("a", false, true, "/a", 1), vez("b", false, true, "/b", 2)];
        assert_eq!(podem_comecar(&frentes, 2), ["a", "b"]);
        assert_eq!(podem_comecar(&frentes, 0), ["a"], "zero vale um: a fila sempre anda");
        assert!(podem_comecar(&[vez("a", true, true, "/a", 1), vez("b", true, true, "/b", 2), vez("c", false, true, "/c", 3)], 2).is_empty());
    }

    #[test]
    fn a_frente_que_escreve_precisa_de_criterio() {
        let erro = ler_pedido(&json!({ "titulo": "A", "pedido": "faz" })).unwrap_err();
        assert!(erro.contains("pronto_quando"), "{erro}");
        assert!(ler_pedido(&json!({ "titulo": "A", "pedido": "olha", "so_ler": true })).is_ok());
        assert!(ler_pedido(&json!({ "titulo": "A", "pronto_quando": ["x"] })).unwrap_err().contains("pedido"));
        let p = ler_pedido(&json!({ "pedido": "faz", "pronto_quando": "- o teste passa\n\n- a página abre", "agente": "codex", "modelo": " " })).unwrap();
        assert_eq!(p.pronto_quando, ["o teste passa", "a página abre"]);
        assert_eq!((p.agente, p.modelo), (Some(Agente::Codex), None));
        assert!(ler_pedido(&json!({ "pedido": "faz", "pronto_quando": ["x"], "agente": "hal" })).unwrap_err().contains("Claude, Codex"));
    }

    #[test]
    fn a_leva_volta_numa_mensagem_so() {
        let pronta = Frente { estado: Estado::Pronta, repasse: "Feito: a página".into(), ..Frente::default() };
        let parou = Frente { estado: Estado::ComErro, ..Frente::default() };
        let mut lista = AteTerminar::do_contrato(&["o teste passa".into(), "a página abre".into()], 1);
        lista.parou = "as últimas respostas não avançaram".into();
        let (linha, extra) = entrega_da_leva(&[
            Resultado { id: "a1", titulo: "Página", pasta: "~/loja".into(), frente: &pronta, lista: None },
            Resultado { id: "b2", titulo: "Cobrança", pasta: "~/loja".into(), frente: &parou, lista: Some(&lista) },
        ]);
        assert_eq!(linha, "2 frentes terminaram.\n\nPágina: pronta.\n\nCobrança: parou, 0 de 2 (as últimas respostas não avançaram).");
        assert!(extra.contains("# Frente \"Página\" (chat a1)") && extra.contains("Feito: a página"), "{extra}");
        assert!(extra.contains("(não deixou repasse)") && extra.contains("2. [falta] a página abre"), "{extra}");
        assert!(!linha.contains("Feito"), "o repasse não enche a conversa");
        assert!(!extra.contains("fica parada"));
        let parada = Frente { estado: Estado::Parada, ..Frente::default() };
        let (_, extra) = entrega_da_leva(&[Resultado { id: "c3", titulo: "Rodapé", pasta: "~/loja".into(), frente: &parada, lista: None }]);
        assert!(extra.contains("não a retome"), "quem você parou não volta pela coordenadora: {extra}");
    }

    /// Uma resposta que chegou de outra conversa acorda a frente que você tinha parado: no fim dela, a lista
    /// segue pausada, e o resultado não diz que ela ficou pronta.
    #[test]
    fn a_frente_de_lista_parada_nao_passa_por_pronta() {
        let lista = AteTerminar::do_contrato(&["a página abre".into()], 1);
        assert_eq!(parada_pela_lista(None), None);
        assert_eq!(parada_pela_lista(Some(&lista)), None);
        assert_eq!(parada_pela_lista(Some(&AteTerminar { pausada: true, ..lista.clone() })), Some(Estado::Parada));
        assert_eq!(parada_pela_lista(Some(&AteTerminar { parou: "o erro se repetiu".into(), ..lista.clone() })), Some(Estado::ComErro));
        assert_eq!(parada_pela_lista(Some(&AteTerminar { fechou_em: 5, ..lista })), None, "a que fechou está pronta");
    }

    #[test]
    fn o_repasse_grande_perde_o_meio() {
        assert_eq!(cortar_repasse("  curto \n"), "curto");
        let cortado = cortar_repasse(&format!("Feito{}Falta: nada", "á".repeat(MAX_REPASSE)));
        assert!(cortado.starts_with("Feito") && cortado.ends_with("Falta: nada") && cortado.contains("cortado"));
        assert!(cortado.chars().count() < MAX_REPASSE + 40);
    }

    #[test]
    fn a_frente_de_uma_versao_mais_nova_nao_recomeca() {
        let f: Frente = serde_json::from_str(r#"{"de":"a","estado":"congelada","novo":1}"#).unwrap();
        assert!(!f.aberta());
        let ida = serde_json::to_string(&Frente { so_ler: true, estado: Estado::Rodando, ..Frente::default() }).unwrap();
        assert!(serde_json::from_str::<Frente>(&ida).unwrap().so_le());
    }
}
