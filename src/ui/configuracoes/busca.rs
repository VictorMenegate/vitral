//! A busca das Configurações: acha a opção pelo nome, por outras palavras ("fonte" acha a Letra),
//! pelo grupo e pela parte, e mostra a própria linha, para mudar ali mesmo.

use super::partes::{Bloco, Parte};
use crate::ui::{
    acentos::normalizar,
    componentes::{GrupoDeOpcoes, LinhaDeOpcao},
};

/// O que a busca achou.
pub(super) struct Achados {
    /// As partes com o nome procurado, para ir a elas.
    pub partes: Vec<Parte>,
    /// As opções, nos grupos delas, cada um com a parte de onde veio.
    pub grupos: Vec<(Parte, GrupoDeOpcoes)>,
}

/// As palavras de um texto, sem acento e em minúsculas: tudo que não é letra nem número separa.
pub(super) fn palavras(texto: &str) -> Vec<String> {
    normalizar(texto).split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).map(str::to_string).collect()
}

/// Cada palavra da busca começa alguma de `palavras`: "not" acha "Notificações", e não "anotar".
fn todas(busca: &[String], palavras: &[String]) -> bool {
    busca.iter().all(|b| palavras.iter().any(|p| p.starts_with(b.as_str())))
}

/// A parte com o nome procurado.
pub(super) fn pelo_nome(parte: Parte, busca: &[String]) -> bool {
    !busca.is_empty() && todas(busca, &palavras(&parte.na_tela()))
}

/// Quão longe do nome da linha a busca a achou: nele, nas outras palavras dela, no grupo ou na parte.
/// `None`: não é ela.
fn distancia(busca: &[String], linha: &LinhaDeOpcao, grupo: &str, parte: &str) -> Option<u8> {
    let [nome, chaves, _] = linha.textos_da_busca();
    let mut perto = palavras(nome);
    if todas(busca, &perto) {
        return Some(0);
    }
    perto.extend(palavras(chaves));
    if todas(busca, &perto) {
        return Some(1);
    }
    perto.extend(palavras(grupo));
    // Só o nome da parte não basta: "conversas" traria as vinte e tantas linhas dela, e ela mesma já
    // aparece.
    let alguma = busca.iter().any(|b| perto.iter().any(|p| p.starts_with(b.as_str())));
    perto.extend(palavras(parte));
    (alguma && todas(busca, &perto)).then_some(2)
}

/// A busca na explicação da dica, para quando nenhum nome serve.
fn na_explicacao(busca: &[String], linha: &LinhaDeOpcao) -> bool {
    todas(busca, &linha.textos_da_busca().into_iter().flat_map(palavras).collect::<Vec<_>>())
}

/// Procura `busca` (as `palavras` dela) nas partes. Os grupos com a opção de nome mais parecido vêm
/// antes; no empate, a ordem das partes.
pub(super) fn procurar(busca: &[String], partes: impl IntoIterator<Item = (Parte, Vec<Bloco>)>) -> Achados {
    let (mut achadas, mut todos) = (Vec::new(), Vec::new());
    for (parte, blocos) in partes {
        if pelo_nome(parte, busca) {
            achadas.push(parte);
        }
        todos.extend(blocos.into_iter().filter_map(|b| match b {
            Bloco::Grupo(grupo) => Some((parte, grupo)),
            Bloco::Peca(_) => None,
        }));
    }
    let mais_perto = |(parte, grupo): &(Parte, GrupoDeOpcoes)| {
        let (nome, parte) = (grupo.titulo().cloned().unwrap_or_default(), parte.na_tela());
        grupo.opcoes().filter_map(|l| distancia(busca, l, &nome, &parte)).min()
    };
    let mut com_distancia: Vec<(Option<u8>, (Parte, GrupoDeOpcoes))> = todos.into_iter().map(|g| (mais_perto(&g), g)).collect();
    let pelos_nomes = !achadas.is_empty() || com_distancia.iter().any(|(d, _)| d.is_some());
    com_distancia.sort_by_key(|(d, _)| d.unwrap_or(u8::MAX));
    let grupos = com_distancia
        .into_iter()
        .filter_map(|(_, (parte, grupo))| {
            let (nome, da_parte) = (grupo.titulo().cloned().unwrap_or_default(), parte.na_tela());
            let grupo = grupo.so_as(|l| if pelos_nomes { distancia(busca, l, &nome, &da_parte).is_some() } else { na_explicacao(busca, l) })?;
            Some((parte, grupo))
        })
        .collect();
    Achados { partes: achadas, grupos }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn partes() -> Vec<(Parte, Vec<Bloco>)> {
        let linha = |id: &'static str, nome: &'static str| LinhaDeOpcao::new(id, nome);
        vec![
            (
                Parte::Aparencia,
                vec![
                    GrupoDeOpcoes::new(Some("Tamanho".into()))
                        .linha(linha("zoom", "Zoom").chaves("escala fonte"))
                        .linha(linha("letra", "Letra").chaves("fonte texto").info("Muda só as mensagens."))
                        .into(),
                ],
            ),
            (
                Parte::Conversas,
                vec![
                    GrupoDeOpcoes::new(Some("Voz".into())).linha(linha("microfone", "Microfone")).linha(linha("envia", "Enviar ao terminar de falar")).into(),
                    GrupoDeOpcoes::new(Some("Caixa de mensagem".into())).linha(linha("anotar", "Anotar na margem")).linha(linha("altura", "Altura em linhas").chaves("letra tamanho")).into(),
                ],
            ),
            (Parte::Notificacoes, vec![GrupoDeOpcoes::new(Some("No sistema".into())).linha(linha("fim", "Quando termina")).into()]),
        ]
    }

    fn achar(busca: &str) -> (Vec<Parte>, Vec<String>) {
        let achados = procurar(&palavras(busca), partes());
        let linhas = achados.grupos.iter().flat_map(|(_, g)| g.opcoes().map(|l| l.textos_da_busca()[0].to_string())).collect();
        (achados.partes, linhas)
    }

    #[test]
    fn acha_pelo_nome_pelas_outras_palavras_e_pelo_grupo() {
        // Sem acento, e o nome mais parecido antes das outras palavras.
        assert_eq!(achar("letra").1, ["Letra", "Altura em linhas"]);
        assert_eq!(achar("FONTE").1, ["Zoom", "Letra"]);
        assert_eq!(achar("voz").1, ["Microfone", "Enviar ao terminar de falar"]);
        assert_eq!(achar("voz enviar").1, ["Enviar ao terminar de falar"]);
    }

    #[test]
    fn o_nome_da_parte_leva_a_ela_sem_trazer_todas_as_linhas() {
        assert_eq!(achar("conversas"), (vec![Parte::Conversas], Vec::<String>::new()));
        // Junto de outra palavra, ele afina.
        assert_eq!(achar("conversas altura").1, ["Altura em linhas"]);
        // Começo de palavra: "not" não acha "Anotar".
        assert_eq!(achar("not"), (vec![Parte::Notificacoes], Vec::<String>::new()));
    }

    #[test]
    fn a_explicacao_so_vale_quando_nenhum_nome_serve() {
        assert_eq!(achar("mensagens").1, ["Letra"]);
        assert_eq!(achar("mensagem").1, ["Anotar na margem", "Altura em linhas"]);
        assert_eq!(achar("xilofone"), (Vec::new(), Vec::new()));
    }
}
