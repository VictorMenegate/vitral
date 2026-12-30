//! O texto que o Vitral acrescenta ao prompt de sistema de cada chat.

use std::path::Path;

/// Onde o chat trabalha.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Onde {
    /// Direto numa pasta escolhida pelo usuário.
    Direta,
    /// Numa pasta vazia só dele (o chat "Sem pasta").
    SemPasta,
    /// Direto na pasta de uma conversa trazida do Claude Code, que ele continua (não é só dele).
    Continuada,
}

/// O prompt de sistema de um chat. Vai por arquivo a cada turno: a pasta vale já no turno seguinte.
pub fn do_chat(cwd: &Path, onde: Onde, memoria_da_equipe: bool) -> String {
    let pasta = cwd.display();
    let mut texto = match onde {
        Onde::Direta => format!("Você é um chat do Vitral. Sua pasta é {pasta}: mexa direto nela e altere só o que for pedido."),
        Onde::SemPasta => format!("Você é um chat do Vitral. Sua pasta é {pasta}, só sua: os arquivos que você criar ficam lá."),
        Onde::Continuada => format!(
            "Você é um chat do Vitral que continua uma conversa começada no Claude Code. Sua pasta é {pasta}, a \
mesma da conversa original, e não é só sua: altere só o que for pedido."
        ),
    };
    texto.push_str(
        "\n\nQuem fala com você: mensagem sem prefixo é do usuário: converse e faça o que ele pedir. \
Mensagem que começa com [de: …] vem de outro chat do Vitral. Mensagens que começam com [Vitral] são avisos \
do Vitral.",
    );
    texto.push_str(
        "\n\nNão deixe comandos rodando em segundo plano: o seu processo termina no fim de cada vez. Responda em \
português do Brasil, sem emojis.",
    );
    // A memória que ninguém precisou escrever (pesquisa de 30/12/2026): sob demanda, e não um anexo.
    texto.push_str(
        "\n\nO que já foi dito em outras conversas do Vitral se acha com buscar_conversas: use quando o usuário citar algo que você \
não reconhece, e antes de perguntar o que ele já pode ter respondido.",
    );
    texto.push_str("\n\n");
    texto.push_str(IMAGENS);
    if memoria_da_equipe {
        texto.push_str("\n\n");
        texto.push_str(crate::memoria_equipe::DICA_DO_PROMPT);
    }
    texto
}

/// Como a IA mostra uma imagem na conversa. O Vitral já desenhava a do markdown, e nenhuma resposta a
/// usou em meses: ninguém tinha contado às IAs (30/12/2026).
const IMAGENS: &str = "Para o usuário ver uma imagem (uma captura de tela, uma foto, um gráfico que você fez), escreva na resposta, \
numa linha só dela, `![legenda](/caminho/da/imagem.png)`: ela aparece na conversa, e um clique a abre grande. Vale também um \
endereço https. Duas seguidas ficam lado a lado.";

/// O que o chat que tem as ferramentas do navegador recebe no prompt (dono, 02/12/2026: as IAs usam
/// o navegador embutido por padrão no que não precisa de login, e ele acompanha o que elas fazem).
pub const NAVEGADOR: &str = "Páginas da web: para abrir ou ler uma página que não pede login, use o navegador do \
Vitral (navegador_abrir, navegador_ler, navegador_clicar, navegador_digitar), e não WebFetch, curl, wget ou outro \
navegador: o usuário acompanha a página. Para achar páginas, use a sua busca na web e abra o resultado no navegador. \
Chamar uma API ou baixar um arquivo segue pelo terminal. Se a página pedir login, senha, código ou CAPTCHA, use \
navegador_pedir_ajuda.";

/// Até quanto as instruções de quem usa podem ter (o diálogo não salva acima disso): elas vão em
/// todo turno de todo chat.
pub const LIMITE_DAS_INSTRUCOES: usize = 4000;

/// O que vai no prompt de sistema do chat do Claude com a economia de tokens ligada (dono,
/// 27/11/2026: "um agente sempre tentar decidir quando planejar algo dividir em agents de modelos
/// mais econômicos, tipo o opusplan"). O modelo do turno já vai como `opusplan`.
pub const ECONOMIA: &str = "Economia de tokens ligada pelo usuário. Você planeja no Opus e executa no Sonnet. Antes de um \
trabalho grande, planeje e divida: mande a parte braçal para subagentes mais baratos com a ferramenta Agent e o \
parâmetro model, \"haiku\" para buscar, ler, resumir e conferir arquivos, \"sonnet\" para mudanças bem definidas. \
Fique com o seu modelo para decidir, juntar o que voltar e revisar. Não delegue o que cabe em uma ou duas chamadas: o \
subagente começa do zero e sai mais caro que fazer direto. Duas frentes que mexem nos mesmos arquivos ficam com um \
agente só.";

/// A frase que separa o que o Vitral manda do que quem usa escreveu.
const CABECALHO_DAS_INSTRUCOES: &str = "Instruções de quem usa o Vitral, para todos os chats:";

/// O prompt do chat com as instruções de quem usa (Configurações > Agentes) no fim: elas somam ao
/// que o Vitral manda, nunca entram no lugar. Sem instruções (ou só espaço), o prompt não muda.
pub fn com_instrucoes(prompt: String, instrucoes: &str) -> String {
    let instrucoes = instrucoes.trim();
    if instrucoes.is_empty() {
        return prompt;
    }
    format!("{prompt}\n\n{CABECALHO_DAS_INSTRUCOES}\n{instrucoes}")
}

/// O que o chat de um bot recebe a mais no prompt de sistema: quem ele é, as instruções que o
/// dono escreveu para ele, os colegas e como o trabalho chega e sai.
pub fn do_bot(nome: &str, instrucoes: &str, colegas: &str, memoria: &str) -> String {
    let mut texto = format!("Neste chat você é o bot \"{nome}\", do time que o usuário montou no Vitral.");
    let instrucoes = instrucoes.trim();
    if !instrucoes.is_empty() {
        texto.push_str("\n\nAs suas instruções, escritas pelo usuário:\n");
        texto.push_str(instrucoes);
    }
    texto.push_str("\n\nA sua memória de bot (o que você guardou de outras conversas; só você a lê):\n");
    texto.push_str(if memoria.is_empty() { "(vazia)" } else { memoria });
    texto.push_str(
        "\nUse lembrar para guardar o que vale para as próximas vezes (uma preferência do usuário, um fato do trabalho que você \
não tinha, um erro a não repetir) e esquecer para tirar o que deixou de valer. Não guarde o andamento de uma tarefa nem o que \
já está nas suas instruções.",
    );
    if !colegas.is_empty() {
        texto.push_str("\n\nOs outros bots do time:\n");
        texto.push_str(colegas);
        texto.push_str(
            "\nPara passar a um deles o que é do papel dele, use pedir_ao_bot e encerre o turno com uma linha: a resposta dele volta \
como uma mensagem [de: resposta de …], e é a sua resposta DESSE turno que segue para quem pediu a você.",
        );
    }
    texto.push_str(
        "\n\nComo o trabalho chega: [de: pedido de …] é um pedido de outro chat, e a sua resposta final volta sozinha para \
quem pediu; [de: canal …] é uma fala num canal, e a sua resposta final vai para o canal; [de: fluxo …] é uma etapa \
de um fluxo, e a sua resposta final é o resultado da etapa. Nos três casos, não mande a resposta por outra \
ferramenta: termine o turno com ela. [de: aviso de …] é só para você saber ou fazer: a sua resposta não volta para \
ninguém, então não responda nem agradeça por outra ferramenta. Se a etapa de um fluxo pedir campos, entregue-os por \
responder_etapa antes de terminar o turno.",
    );
    texto
}

/// O pedido que o chat de um bot recebe de tempos em tempos para rever a memória dele (ideia do
/// OpenBot: a memória é revista sozinha, sem depender de o bot lembrar de guardar).
pub const REVER_A_MEMORIA_DO_BOT: &str = "Revise a sua memória de bot (a lista no seu prompt). Das últimas conversas deste chat, guarde com \
lembrar só o que vale para as próximas vezes: uma preferência do usuário, um fato do trabalho que você não tinha, um erro a não repetir. \
Tire com esquecer o que deixou de valer ou está repetido. Não guarde o andamento de uma tarefa nem o que já está nas suas instruções. \
Não faça mais nada neste turno. Se não há nada a mudar, responda só \"Nada a guardar.\"";

/// O que os outros chats recebem quando há um time: que ele existe e como pedir a um bot.
pub fn do_time(nomes: &str) -> String {
    format!("O usuário montou um time de bots no Vitral: {nomes}. Se ele pedir, pedir_ao_bot passa um pedido a um deles (listar_bots diz o que cada um faz; a resposta volta como uma mensagem [de: resposta de …]). Se ele pedir para montar um bot ou um fluxo, criar_bot e criar_fluxo fazem isso.")
}

/// "Nenhuma", ou o começo do texto entre aspas e o tamanho: o que a linha das Configurações diz.
pub fn resumo_das_instrucoes(instrucoes: &str) -> String {
    let texto = instrucoes.trim();
    let Some(primeira) = texto.lines().find(|l| !l.trim().is_empty()) else {
        return "Nenhuma".to_string();
    };
    let primeira = primeira.trim();
    let comeco: String = primeira.chars().take(60).collect();
    let cortou = comeco.len() < primeira.len() || texto.lines().filter(|l| !l.trim().is_empty()).count() > 1;
    let total = texto.chars().count();
    format!("“{}{}” · {total} {}", comeco.trim_end(), if cortou { "…" } else { "" }, if total == 1 { "caractere" } else { "caracteres" })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn as_instrucoes_de_quem_usa_somam_ao_prompt_do_vitral() {
        let do_vitral = do_chat(Path::new("/p/loja"), Onde::Direta, true);
        let com = com_instrucoes(do_vitral.clone(), "  Rode os testes antes de dizer que terminou.\nCommits em português.  ");
        // O que o Vitral manda continua inteiro, na frente; as instruções vêm depois, aparadas.
        assert!(com.starts_with(&do_vitral), "{com}");
        assert!(com.ends_with(
            "\n\nInstruções de quem usa o Vitral, para todos os chats:\nRode os testes antes de dizer que terminou.\nCommits em português."
        ));
        // Vale para os três jeitos de chat.
        for onde in [Onde::SemPasta, Onde::Continuada] {
            let base = do_chat(Path::new("/x"), onde, false);
            assert!(com_instrucoes(base.clone(), "Seja breve.").starts_with(&base));
        }
    }

    #[test]
    fn sem_instrucoes_o_prompt_nao_muda() {
        let do_vitral = do_chat(Path::new("/p/loja"), Onde::Direta, false);
        assert_eq!(com_instrucoes(do_vitral.clone(), ""), do_vitral);
        assert_eq!(com_instrucoes(do_vitral.clone(), "  \n\t "), do_vitral);
    }

    #[test]
    fn a_linha_das_configuracoes_resume_as_instrucoes() {
        assert_eq!(resumo_das_instrucoes(""), "Nenhuma");
        assert_eq!(resumo_das_instrucoes("  \n "), "Nenhuma");
        assert_eq!(resumo_das_instrucoes("Seja breve."), "“Seja breve.” · 11 caracteres");
        assert_eq!(resumo_das_instrucoes("Seja breve.\nCommits em português."), "“Seja breve.…” · 33 caracteres");
        let longa = "a".repeat(200);
        assert_eq!(resumo_das_instrucoes(&longa), format!("“{}…” · 200 caracteres", "a".repeat(60)));
    }

    #[test]
    fn o_chat_diz_onde_trabalha() {
        let direto = do_chat(Path::new("/p/loja"), Onde::Direta, false);
        assert!(direto.starts_with("Você é um chat do Vitral. Sua pasta é /p/loja: mexa direto nela"), "{direto}");
        for saiu in ["projeto", "ajudante", "cópia", "Juntar", "VITRAL_PORT", "anotar_decisao", "informar_progresso"] {
            assert!(!direto.contains(saiu), "{saiu}");
        }
        // A mesma entrada dá o mesmo texto (o prompt vai por arquivo a cada turno).
        assert_eq!(direto, do_chat(Path::new("/p/loja"), Onde::Direta, false));

        let sem_pasta = do_chat(Path::new("/d/avulsos/abc"), Onde::SemPasta, false);
        assert!(sem_pasta.starts_with("Você é um chat do Vitral. Sua pasta é /d/avulsos/abc, só sua"));
        assert!(sem_pasta.contains("[de: …] vem de outro chat do Vitral"));
    }

    #[test]
    fn conversa_trazida_do_claude_code_na_pasta_dela() {
        let continuada = do_chat(Path::new("/home/v"), Onde::Continuada, false);
        assert!(continuada.starts_with("Você é um chat do Vitral que continua uma conversa começada no Claude Code. Sua pasta é /home/v"));
        assert!(continuada.contains("e não é só sua") && !continuada.contains("só sua: os arquivos"));
    }
}
