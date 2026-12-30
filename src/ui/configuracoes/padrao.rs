//! O que volta ao padrão nas Configurações e o que se leva de um computador para o outro.
//!
//! A conta é pelo JSON da configuração: cada opção é um campo de nome conhecido, então a mesma
//! função compara, volta e copia qualquer uma, sem uma lista de `if` por tipo. O que é da pessoa ou
//! deste computador (as contas, as pastas, o celular, os textos dela) não entra em nenhuma das duas.

use std::sync::LazyLock;

use serde_json::{Map, Value};

use super::partes::Parte;
pub(super) use crate::dados::campos_da_config as em_json;
use crate::{dados::config_com, modelo::Config};

/// Os textos que a pessoa escreveu: vão junto na cópia, mas nenhum "voltar ao padrão" os apaga.
const DA_PESSOA: [&str; 2] = ["instrucoes", "revisao_instrucoes"];

/// O que só muda na linha dele: o modo de permissão de fábrica é o "Sem perguntar", e um Restaurar
/// (ou uma cópia colada, em que o que não vem está no padrão) tiraria os pedidos de quem os quer.
#[cfg(test)]
const SO_NA_LINHA: [&str; 1] = ["permissao"];

/// O que não se restaura nem se copia: as contas e as pastas são deste computador, o celular tem o
/// segredo dele, e o resto é estado (o modo foco, os filtros da aba Arquivos), e não opção.
#[cfg(test)]
const DESTE_COMPUTADOR: [&str; 16] = [
    "versao",
    "conta",
    "conta_codex",
    "microfone",
    "pasta_de_trabalho",
    "importar_da_pasta",
    "memoria_da_equipe",
    "celular",
    "celular_acordado",
    "celular_sem_janela",
    "celular_ao_ligar",
    "perfis",
    "modo_foco",
    "economia_nos_novos",
    "arquivos_mostrar_ignorados",
    "diff_sem_espaco",
];

static DE_FABRICA: LazyLock<Map<String, Value>> = LazyLock::new(|| em_json(&Config::default()));

/// Dos `campos`, algum não está como de fábrica?
pub(super) fn mudou(atual: &Map<String, Value>, campos: &[&str]) -> bool {
    campos.iter().any(|campo| {
        debug_assert!(DE_FABRICA.contains_key(*campo), "campo fora do Config: {campo}");
        atual.get(*campo) != DE_FABRICA.get(*campo)
    })
}

/// A configuração `em` com os `campos` como estão em `de`. O que `de` não traz, ou traz num valor
/// que esta versão não entende, fica como está.
fn com_os_de(em: &Config, de: &Map<String, Value>, campos: impl IntoIterator<Item = &'static str>) -> Config {
    let campos = campos.into_iter().filter_map(|campo| Some((campo.to_string(), de.get(campo)?.clone()))).collect();
    config_com(em, &campos).0
}

/// Os `campos` de volta ao padrão; o resto como está.
pub(super) fn de_fabrica(em: &Config, campos: impl IntoIterator<Item = &'static str>) -> Config {
    com_os_de(em, &DE_FABRICA, campos)
}

/// Desfaz: os `campos` como estavam em `antes`, e o que mudou depois fora deles fica.
pub(super) fn como_antes(em: &Config, antes: &Config, campos: impl IntoIterator<Item = &'static str>) -> Config {
    com_os_de(em, &em_json(antes), campos)
}

/// Os campos de todas as partes.
pub(super) fn todos_os_campos() -> impl Iterator<Item = &'static str> {
    Parte::procuraveis().flat_map(|p| p.campos().iter().copied())
}

/// Os campos que a cópia leva: as opções e os textos da pessoa.
pub(super) fn campos_da_copia() -> impl Iterator<Item = &'static str> {
    todos_os_campos().chain(DA_PESSOA)
}

/// As opções trocadas, em texto, para colar noutro computador.
pub(super) fn para_levar(config: &Config) -> String {
    let atual = em_json(config);
    let opcoes: Map<String, Value> = campos_da_copia()
        .filter(|campo| atual.get(*campo) != DE_FABRICA.get(*campo))
        .filter_map(|campo| Some((campo.to_string(), atual.get(campo)?.clone())))
        .collect();
    let tudo = serde_json::json!({ "vitral": "configuracoes", "versao": env!("CARGO_PKG_VERSION"), "opcoes": opcoes });
    serde_json::to_string_pretty(&tudo).unwrap_or_default()
}

/// A configuração `em` com as opções copiadas de outro Vitral. O que a cópia não traz estava no
/// padrão lá, e fica no padrão aqui, menos os textos da pessoa: sem eles na cópia, os daqui ficam.
/// `None`: o texto não é uma cópia do Vitral.
pub(super) fn trazer(em: &Config, texto: &str) -> Option<Config> {
    let copia: Value = serde_json::from_str(texto.trim()).ok()?;
    if copia["vitral"] != "configuracoes" {
        return None;
    }
    Some(com_os_de(&de_fabrica(em, todos_os_campos()), copia["opcoes"].as_object()?, campos_da_copia()))
}

/// "relogio=12h · lista_ordem=nome": as opções trocadas numa linha, para o diagnóstico. Um valor
/// grande (as cores, os atalhos) vai só como trocado.
pub(super) fn resumo(config: &Config) -> String {
    let atual = em_json(config);
    let trocadas: Vec<String> = todos_os_campos()
        .filter(|campo| atual.get(*campo) != DE_FABRICA.get(*campo))
        .filter_map(|campo| {
            let valor = atual.get(campo)?;
            Some(match valor {
                Value::String(texto) if texto.chars().count() <= 40 => format!("{campo}={texto}"),
                Value::Bool(_) | Value::Number(_) => format!("{campo}={valor}"),
                _ => format!("{campo} (trocado)"),
            })
        })
        .collect();
    if trocadas.is_empty() { "nenhuma".into() } else { trocadas.join(" · ") }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::escolhas::{Agrupar, Relogio};

    #[test]
    fn todo_campo_da_configuracao_mora_numa_parte_ou_esta_fora_de_proposito() {
        let das_partes: Vec<&str> = todos_os_campos().collect();
        let mut unicos = das_partes.clone();
        unicos.sort_unstable();
        unicos.dedup();
        assert_eq!(unicos.len(), das_partes.len(), "campo em duas partes");
        for campo in DE_FABRICA.keys() {
            let lugares = [&das_partes[..], &DA_PESSOA, &SO_NA_LINHA, &DESTE_COMPUTADOR].map(|lista| lista.contains(&campo.as_str()));
            assert_eq!(lugares.iter().filter(|l| **l).count(), 1, "{campo}: em nenhuma parte (`Parte::campos`), ou em mais de um lugar");
        }
        for campo in das_partes.iter().chain(&DA_PESSOA).chain(&SO_NA_LINHA).chain(&DESTE_COMPUTADOR) {
            assert!(DE_FABRICA.contains_key(*campo), "campo que o Config não tem: {campo}");
        }
    }

    #[test]
    fn voltar_ao_padrao_mexe_so_no_que_se_pediu() {
        let c = Config { relogio: Relogio::H12, hora_sempre: true, instrucoes: "responda curto".into(), ..Config::default() };
        assert!(mudou(&em_json(&c), &["relogio"]) && !mudou(&em_json(&c), &["lingua", "ao_abrir"]));
        let nova = de_fabrica(&c, ["relogio"]);
        assert_eq!((nova.relogio, nova.hora_sempre), (Relogio::H24, true));
        // Voltar tudo não apaga o que a pessoa escreveu.
        let tudo = de_fabrica(&c, todos_os_campos());
        assert!(!tudo.hora_sempre);
        assert_eq!(tudo.instrucoes, "responda curto");
        // Desfazer: o campo volta, e o que mudou depois fora dele fica.
        let depois = Config { diffs_abertos: true, ..nova };
        let desfeita = como_antes(&depois, &c, ["relogio"]);
        assert_eq!((desfeita.relogio, desfeita.diffs_abertos), (Relogio::H12, true));
    }

    #[test]
    fn a_copia_leva_as_opcoes_e_nada_deste_computador() {
        let daqui = Config {
            lista_agrupar: Agrupar::Pasta,
            linhas_da_caixa: 20,
            conta: "conta-secreta".into(),
            celular: true,
            pasta_de_trabalho: Some("/home/alguem/projeto".into()),
            ..Config::default()
        };
        let texto = para_levar(&daqui);
        for fora in ["conta-secreta", "/home/alguem", "celular"] {
            assert!(!texto.contains(fora), "{fora} na cópia: {texto}");
        }
        let la = Config { hora_sempre: true, conta: "outra".into(), instrucoes: "as minhas".into(), ..Config::default() };
        let nova = trazer(&la, &texto).unwrap();
        assert_eq!((nova.lista_agrupar, nova.linhas_da_caixa), (Agrupar::Pasta, 20));
        // O que lá estava no padrão fica no padrão; a conta e os textos daqui ficam.
        assert!(!nova.hora_sempre && !nova.celular);
        assert_eq!((nova.conta.as_str(), nova.instrucoes.as_str()), ("outra", "as minhas"));
    }

    #[test]
    fn restaurar_e_importar_nao_tiram_os_pedidos_de_permissao() {
        let c = Config { permissao: "manual".into(), hora_sempre: true, ..Config::default() };
        assert_eq!(de_fabrica(&c, todos_os_campos()).permissao, "manual");
        // A cópia de quem usa o "Sem perguntar" não diz nada do modo, e a daqui fica.
        let de_la = para_levar(&Config { diffs_abertos: true, ..Config::default() });
        let nova = trazer(&c, &de_la).unwrap();
        assert!(nova.diffs_abertos && !nova.hora_sempre);
        assert_eq!(nova.permissao, "manual");
        // Nem uma cópia escrita à mão o troca.
        let a_mao = r#"{"vitral":"configuracoes","opcoes":{"permissao":"bypassPermissions"}}"#;
        assert_eq!(trazer(&c, a_mao).unwrap().permissao, "manual");
        assert!(!para_levar(&c).contains("permissao"));
    }

    #[test]
    fn a_copia_estranha_nao_estraga_a_configuracao() {
        let c = Config::default();
        assert!(trazer(&c, "").is_none() && trazer(&c, "{}").is_none() && trazer(&c, r#"{"vitral":"tema"}"#).is_none());
        // Um valor de outro tipo é pulado, um código desconhecido vira o padrão, e o resto entra.
        let copia = r#"{"vitral":"configuracoes","opcoes":{"linhas_da_caixa":"muitas","relogio":"decimal","hora_sempre":true,"conta":"x","opcao_do_futuro":1}}"#;
        let nova = trazer(&c, copia).unwrap();
        assert_eq!((nova.linhas_da_caixa, nova.relogio, nova.hora_sempre), (12, Relogio::H24, true));
        assert!(nova.conta.is_empty());
    }

    #[test]
    fn o_resumo_do_diagnostico_diz_so_o_que_mudou() {
        assert_eq!(resumo(&Config::default()), "nenhuma");
        let mut c = Config { relogio: Relogio::H12, diffs_abertos: true, ..Config::default() };
        c.atalhos.insert("NovaConversa".into(), "ctrl-alt-n".into());
        assert_eq!(resumo(&c), "relogio=12h · atalhos (trocado) · diffs_abertos=true");
    }
}
