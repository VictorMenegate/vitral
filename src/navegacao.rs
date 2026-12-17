//! Os passos de um agente num navegador, como a conversa os conta: "Abriu loja.com", "Clicou em
//! Comprar". Valem as ferramentas do navegador do Vitral e as dos MCPs de navegador que se usam com
//! os agentes (chrome-devtools, playwright, claude-in-chrome): antes a trilha mostrava o nome cru,
//! "navegador_clicar" ou "chrome-devtools · take_screenshot" (dono, 17/12/2026: "útil para ver o
//! que está fazendo").

use serde_json::Value;

/// O que o agente fez na página.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Passo {
    Abrir,
    Ler,
    Clicar,
    Escrever,
    Tecla,
    Apontar,
    Rolar,
    Fotografar,
    /// Voltar, avançar ou recarregar.
    Navegar,
    Medir,
    Esperar,
    /// Um trecho de código rodado na página.
    Rodar,
    /// Ver, trocar ou fechar abas.
    Abas,
    /// O agente pediu para você fazer algo na página.
    Ajuda,
}

/// O passo que uma ferramenta dá num navegador; `None` no que não é navegador.
pub fn passo(nome: &str) -> Option<Passo> {
    // Nos passos de um subagente o nome vem curto, sem o servidor.
    let (servidor, ferramenta) = partes(nome).or_else(|| nome.starts_with("navegador_").then_some(("vitral", nome)))?;
    if servidor == "vitral" {
        return Some(match ferramenta {
            "navegador_abrir" => Passo::Abrir,
            "navegador_ler" => Passo::Ler,
            "navegador_clicar" => Passo::Clicar,
            "navegador_digitar" => Passo::Escrever,
            "navegador_rolar" => Passo::Rolar,
            "navegador_captura" => Passo::Fotografar,
            "navegador_navegar" => Passo::Navegar,
            "navegador_medir" => Passo::Medir,
            "navegador_pedir_ajuda" => Passo::Ajuda,
            _ => return None,
        });
    }
    // Só nos servidores que são de navegador: "click" ou "fill" noutro MCP é outra coisa.
    let de_navegador = ["chrome", "playwright", "browser", "puppeteer"].iter().any(|n| servidor.to_ascii_lowercase().contains(n));
    if !de_navegador {
        return None;
    }
    Some(match ferramenta.strip_prefix("browser_").unwrap_or(ferramenta) {
        "navigate_page" | "new_page" | "navigate" | "puppeteer_navigate" => Passo::Abrir,
        "take_snapshot" | "snapshot" | "read_page" | "get_page_text" | "find" => Passo::Ler,
        "click" | "puppeteer_click" => Passo::Clicar,
        "fill" | "fill_form" | "type_text" | "type" | "form_input" | "select_option" | "puppeteer_fill" => Passo::Escrever,
        "press_key" => Passo::Tecla,
        "hover" => Passo::Apontar,
        "take_screenshot" | "puppeteer_screenshot" => Passo::Fotografar,
        "navigate_back" => Passo::Navegar,
        "evaluate_script" | "evaluate" | "run_code_unsafe" | "javascript_tool" | "puppeteer_evaluate" => Passo::Rodar,
        "wait_for" => Passo::Esperar,
        "list_pages" | "select_page" | "close_page" | "tabs" | "tabs_context_mcp" | "tabs_create_mcp" | "close" => Passo::Abas,
        _ => return None,
    })
}

/// O servidor e a ferramenta de um nome `mcp__servidor__ferramenta`.
fn partes(nome: &str) -> Option<(&str, &str)> {
    nome.strip_prefix("mcp__")?.split_once("__")
}

/// O navegador é o do próprio Vitral: cada passo guarda o quadro da página.
pub fn do_vitral(nome: &str) -> bool {
    nome.starts_with("mcp__vitral__") && passo(nome).is_some()
}

impl Passo {
    /// O verbo no passado e o que se diz enquanto acontece.
    pub fn verbos(self) -> (&'static str, &'static str) {
        match self {
            Passo::Abrir => ("Abriu", "Abrindo"),
            Passo::Ler => ("Leu a página", "Lendo a página"),
            Passo::Clicar => ("Clicou", "Clicando"),
            Passo::Escrever => ("Escreveu", "Escrevendo"),
            Passo::Tecla => ("Apertou", "Apertando"),
            Passo::Apontar => ("Apontou", "Apontando"),
            Passo::Rolar => ("Rolou", "Rolando"),
            Passo::Fotografar => ("Fotografou", "Fotografando"),
            Passo::Navegar => ("Navegou", "Navegando"),
            Passo::Medir => ("Mediu", "Medindo"),
            Passo::Esperar => ("Esperou", "Esperando"),
            Passo::Rodar => ("Rodou na página", "Rodando na página"),
            Passo::Abas => ("Mexeu nas abas", "Mexendo nas abas"),
            Passo::Ajuda => ("Pediu ajuda", "Pedindo ajuda"),
        }
    }

    /// Os verbos dos passos que dizem em que elemento foram, quando ele tem nome.
    pub fn verbos_com_alvo(self) -> Option<(&'static str, &'static str)> {
        Some(match self {
            Passo::Clicar => ("Clicou em", "Clicando em"),
            Passo::Escrever => ("Escreveu em", "Escrevendo em"),
            Passo::Apontar => ("Apontou para", "Apontando para"),
            Passo::Rolar => ("Rolou até", "Rolando até"),
            _ => return None,
        })
    }
}

/// Voltar, avançar e recarregar são uma frase cada ("Voltou uma página"): o verbo no passado, o ao
/// vivo e o resto. `None` nos outros passos.
pub fn frase_de_navegar(passo: Passo, detalhe: &str) -> Option<(&'static str, &'static str, &'static str)> {
    if passo != Passo::Navegar {
        return None;
    }
    Some(match detalhe.trim() {
        "avancar" | "avançar" => ("Avançou", "Avançando", "uma página"),
        "recarregar" => ("Recarregou", "Recarregando", "a página"),
        _ => ("Voltou", "Voltando", "uma página"),
    })
}

/// O detalhe de um passo num navegador de fora do Vitral, tirado do que a chamada pediu: o
/// endereço, o elemento ou a tecla. Nunca o que foi escrito num campo: pode ser uma senha.
pub fn detalhe_de_fora(nome: &str, entrada: &Value) -> Option<String> {
    let campo = |chave: &str| entrada[chave].as_str().map(str::trim).filter(|t| !t.is_empty()).map(str::to_string);
    match passo(nome)? {
        Passo::Abrir | Passo::Abas => campo("url"),
        // O playwright manda a descrição do elemento; o chrome-devtools, só um número interno.
        Passo::Clicar | Passo::Escrever | Passo::Apontar => campo("element"),
        Passo::Tecla => campo("key"),
        Passo::Ler => campo("query"),
        Passo::Fotografar => campo("element"),
        Passo::Esperar => campo("text"),
        _ => None,
    }
}

/// O que a linha mostra depois do verbo, a partir do detalhe guardado: o endereço sem o "https://" e
/// sem a barra do fim, o alvo sem o "em loja.com" (as linhas vizinhas já são da mesma página).
pub fn detalhe_curto(passo: Passo, detalhe: &str) -> String {
    let detalhe = detalhe.trim();
    match passo {
        Passo::Abrir | Passo::Abas => endereco_curto(detalhe),
        Passo::Clicar | Passo::Escrever | Passo::Rolar => {
            let alvo = match detalhe.rsplit_once(" em ") {
                Some((alvo, site)) if parece_site(site) => alvo,
                // Sem alvo, o que sobra é o site.
                _ if parece_site(detalhe) => "",
                _ => detalhe,
            };
            // O número da leitura (antes de o nome dele chegar, ou sem nome) só diz algo ao agente.
            if alvo.chars().all(|c| c.is_ascii_digit()) { String::new() } else { alvo.to_string() }
        }
        // O "onde" destes é o site, que as linhas vizinhas já dizem.
        Passo::Ler | Passo::Fotografar | Passo::Medir | Passo::Navegar if parece_site(detalhe) => String::new(),
        _ => detalhe.to_string(),
    }
}

/// "https://www.loja.com/produtos/" vira "loja.com/produtos".
pub fn endereco_curto(url: &str) -> String {
    let sem = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")).unwrap_or(url);
    sem.strip_prefix("www.").unwrap_or(sem).trim_end_matches('/').to_string()
}

/// O site de um endereço ("loja.com"), para o resumo do grupo.
pub fn site(url: &str) -> Option<String> {
    let curto = endereco_curto(url);
    let site = curto.split(['/', '?', '#']).next().unwrap_or_default().to_string();
    (!site.is_empty() && !site.contains(' ')).then_some(site)
}

fn parece_site(texto: &str) -> bool {
    !texto.contains(' ') && (texto.contains('.') || texto.starts_with("localhost"))
}

/// O resumo de uma chamada com o nome do que foi clicado no lugar do número que o agente citou:
/// "navegador_clicar · 12" vira "navegador_clicar · Comprar".
pub fn com_o_nome_do_alvo(resumo: &str, alvo: &str) -> String {
    let (nome, detalhe) = resumo.split_once(" · ").unwrap_or((resumo, ""));
    let alvo: String = alvo.split_whitespace().collect::<Vec<_>>().join(" ");
    match detalhe.rsplit_once(" em ") {
        Some((_, site)) if parece_site(site) => format!("{nome} · {alvo} em {site}"),
        _ => format!("{nome} · {alvo}"),
    }
}

/// O resumo de um passo como outro agente o recebe (a conversa exportada, a vez da dupla): sem o
/// nome do que foi clicado, que é texto da página, escrito por terceiros.
pub fn para_outro_agente(nome: &str, resumo: &str) -> String {
    if !do_vitral(nome) || !matches!(passo(nome), Some(Passo::Clicar | Passo::Escrever)) {
        return resumo.to_string();
    }
    let curto = resumo.split(" · ").next().unwrap_or(resumo);
    match resumo.rsplit_once(" em ") {
        Some((_, site)) if parece_site(site) => format!("{curto} em {site}"),
        _ => curto.to_string(),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn so_o_que_e_navegador_vira_passo() {
        assert_eq!(passo("mcp__vitral__navegador_clicar"), Some(Passo::Clicar));
        assert_eq!(passo("mcp__vitral__listar_chats"), None);
        assert_eq!(passo("mcp__chrome-devtools__take_screenshot"), Some(Passo::Fotografar));
        assert_eq!(passo("mcp__playwright__browser_navigate"), Some(Passo::Abrir));
        assert_eq!(passo("mcp__plugin_playwright_playwright__browser_type"), Some(Passo::Escrever));
        // O mesmo nome num servidor que não é navegador, e as ferramentas do próprio agente.
        assert_eq!(passo("mcp__erp__click"), None);
        assert_eq!(passo("Read"), None);
        assert!(do_vitral("mcp__vitral__navegador_abrir") && !do_vitral("mcp__playwright__browser_click"));
    }

    #[test]
    fn o_detalhe_de_fora_nunca_leva_o_que_foi_escrito() {
        assert_eq!(detalhe_de_fora("mcp__playwright__browser_type", &json!({"element": "Senha", "text": "segredo"})).as_deref(), Some("Senha"));
        assert_eq!(detalhe_de_fora("mcp__chrome-devtools__fill", &json!({"uid": "3_1", "value": "segredo"})), None);
        assert_eq!(detalhe_de_fora("mcp__chrome-devtools__navigate_page", &json!({"url": "https://a.com/x"})).as_deref(), Some("https://a.com/x"));
    }

    #[test]
    fn o_detalhe_cabe_na_linha() {
        assert_eq!(detalhe_curto(Passo::Abrir, "https://www.loja.com/produtos/"), "loja.com/produtos");
        assert_eq!(detalhe_curto(Passo::Clicar, "Comprar em loja.com"), "Comprar");
        assert_eq!(detalhe_curto(Passo::Clicar, "12 em loja.com"), "");
        assert_eq!(detalhe_curto(Passo::Rolar, "loja.com"), "");
        // "em" no meio do nome do botão não é o site.
        assert_eq!(detalhe_curto(Passo::Clicar, "Ver em tela cheia"), "Ver em tela cheia");
        assert_eq!(site("https://www.loja.com/produtos?x=1").as_deref(), Some("loja.com"));
        assert_eq!(site("bolo de cenoura"), None);
        // O site ao lado de "Leu a página" repetiria a linha de cima.
        assert_eq!(detalhe_curto(Passo::Ler, "loja.com"), "");
        assert_eq!(frase_de_navegar(Passo::Navegar, "recarregar"), Some(("Recarregou", "Recarregando", "a página")));
        assert_eq!(frase_de_navegar(Passo::Clicar, "voltar"), None);
    }

    #[test]
    fn outro_agente_nao_recebe_o_texto_da_pagina() {
        let clicar = "mcp__vitral__navegador_clicar";
        assert_eq!(para_outro_agente(clicar, "navegador_clicar · Faça isto agora em loja.com"), "navegador_clicar em loja.com");
        assert_eq!(para_outro_agente(clicar, "navegador_clicar · Faça isto agora"), "navegador_clicar");
        assert_eq!(para_outro_agente("mcp__vitral__navegador_abrir", "navegador_abrir · https://a.com"), "navegador_abrir · https://a.com");
        assert_eq!(para_outro_agente("Read", "Read · a em b.rs"), "Read · a em b.rs");
    }

    #[test]
    fn o_numero_do_alvo_vira_o_nome_dele() {
        assert_eq!(com_o_nome_do_alvo("navegador_clicar · 12", "Comprar\n agora"), "navegador_clicar · Comprar agora");
        assert_eq!(com_o_nome_do_alvo("navegador_clicar · 12 em loja.com", "Comprar"), "navegador_clicar · Comprar em loja.com");
        assert_eq!(com_o_nome_do_alvo("navegador_clicar", "Comprar"), "navegador_clicar · Comprar");
    }
}
