//! Servidor MCP local (HTTP, JSON-RPC) que dá aos chats as ferramentas do Vitral.
//!
//! Cada chat recebe uma URL própria, `/mcp/<chat>/<token>`, então o servidor sabe
//! quem está chamando. As chamadas de ferramenta vão para o motor (thread da interface) e a
//! requisição HTTP espera a resposta; pedidos de permissão podem esperar o usuário.

use std::{sync::Arc, thread};

use anyhow::Result;
use serde_json::{Value, json};
use smol::channel::{Sender, bounded};


/// Quanto o agente espera por uma ferramenta do Vitral: 24 horas. Algumas esperam o usuário (a
/// permissão, a pergunta, o login que o navegador pede), e o Claude Code desistia de qualquer
/// ferramenta MCP por HTTP com 300 s sem resposta ("sent no response or progress for 300s"): a
/// pergunta de um atendimento ao vivo morria se ninguém respondesse em 5 minutos (relato do PC do
/// João, 10/12/2026). Vai no `timeout` do servidor no `--mcp-config` do Claude Code (o prazo
/// ocioso e o total seguem esse número) e no `tool_timeout_sec` do Codex (o padrão dele é 60 s).
pub const PRAZO_DAS_FERRAMENTAS_MS: u64 = 24 * 60 * 60 * 1000;

pub struct Chamada {
    pub chat: String,
    pub ferramenta: String,
    pub argumentos: Value,
    pub resposta: Sender<Resposta>,
}

pub struct Resposta {
    pub texto: String,
    pub erro: bool,
}

impl Resposta {
    pub fn ok(texto: impl Into<String>) -> Self {
        Self {
            texto: texto.into(),
            erro: false,
        }
    }

    pub fn erro(texto: impl Into<String>) -> Self {
        Self {
            texto: texto.into(),
            erro: true,
        }
    }
}

pub struct Servidor {
    pub porta: u16,
    pub token: String,
}

impl Servidor {
    /// A URL do chat: o `tools/list` sai dela.
    pub fn url(&self, chat: &str) -> String {
        format!("http://127.0.0.1:{}/mcp/{chat}/{}", self.porta, self.token)
    }
}

pub fn iniciar(enviar: impl Fn(Chamada) + Send + Sync + 'static) -> Result<Servidor> {
    let servidor = tiny_http::Server::http("127.0.0.1:0").map_err(|e| anyhow::anyhow!("{e}"))?;
    let porta = servidor
        .server_addr()
        .to_ip()
        .map(|a| a.port())
        .unwrap_or_default();
    let token = uuid::Uuid::new_v4().simple().to_string();
    let servidor = Arc::new(servidor);
    let enviar = Arc::new(enviar);
    let token_thread = token.clone();
    thread::spawn(move || {
        for requisicao in servidor.incoming_requests() {
            let enviar = enviar.clone();
            let token = token_thread.clone();
            thread::spawn(move || atender(requisicao, &token, &*enviar));
        }
    });
    Ok(Servidor { porta, token })
}

fn atender(mut requisicao: tiny_http::Request, token: &str, enviar: &dyn Fn(Chamada)) {
    let partes: Vec<String> = requisicao
        .url()
        .trim_matches('/')
        .split('/')
        .map(str::to_string)
        .collect();
    let rota = match partes.as_slice() {
        [mcp, chat, t] if mcp == "mcp" && t == token => Some(chat.clone()),
        _ => None,
    };
    let Some(chat) = rota else {
        let _ = requisicao.respond(tiny_http::Response::empty(404));
        return;
    };
    match requisicao.method() {
        tiny_http::Method::Post => {}
        tiny_http::Method::Delete => {
            let _ = requisicao.respond(tiny_http::Response::empty(200));
            return;
        }
        // Sem fluxo SSE do servidor para o cliente: o protocolo aceita 405 aqui.
        _ => {
            let _ = requisicao.respond(tiny_http::Response::empty(405));
            return;
        }
    }

    let mut corpo = String::new();
    if requisicao.as_reader().read_to_string(&mut corpo).is_err() {
        let _ = requisicao.respond(tiny_http::Response::empty(400));
        return;
    }
    let Ok(mensagem) = serde_json::from_str::<Value>(&corpo) else {
        let _ = requisicao.respond(tiny_http::Response::empty(400));
        return;
    };

    let resposta = match &mensagem {
        Value::Array(lote) => {
            let respostas: Vec<Value> = lote
                .iter()
                .filter_map(|m| responder(m, &chat, enviar))
                .collect();
            (!respostas.is_empty()).then(|| Value::Array(respostas))
        }
        m => responder(m, &chat, enviar),
    };
    let Some(resposta) = resposta else {
        let _ = requisicao.respond(tiny_http::Response::empty(202));
        return;
    };
    let cabecalho = tiny_http::Header::from_bytes("Content-Type", "application/json").unwrap();
    let mut resposta =
        tiny_http::Response::from_string(resposta.to_string()).with_header(cabecalho);
    if mensagem["method"] == "initialize" {
        let sessao = uuid::Uuid::new_v4().to_string();
        resposta.add_header(tiny_http::Header::from_bytes("Mcp-Session-Id", sessao).unwrap());
    }
    let _ = requisicao.respond(resposta);
}

/// Responde a uma mensagem JSON-RPC. Notificações (sem `id`) não têm resposta.
fn responder(
    mensagem: &Value,
    chat: &str,
    enviar: &dyn Fn(Chamada),
) -> Option<Value> {
    let id = mensagem.get("id")?.clone();
    let metodo = mensagem["method"].as_str().unwrap_or_default();
    let resultado = match metodo {
        "initialize" => json!({
            "protocolVersion": mensagem["params"]["protocolVersion"]
                .as_str()
                .unwrap_or("2025-06-18"),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "vitral", "version": env!("CARGO_PKG_VERSION") },
            "instructions": INSTRUCOES,
        }),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": ferramentas() }),
        "tools/call" => {
            let (envia, recebe) = bounded(1);
            let ferramenta: String = mensagem["params"]["name"].as_str().unwrap_or_default().into();
            let mut argumentos = mensagem["params"]["arguments"].clone();
            // A interface aparece na conversa no lugar da chamada que a criou, e o passo do navegador
            // ganha o quadro da página: o Claude Code diz qual é a chamada no `_meta` do pedido
            // (`claudecode/toolUseId`).
            if (ferramenta == "mostrar_interface" || ferramenta.starts_with("navegador_"))
                && let (Some(id), Some(campos)) = (mensagem["params"]["_meta"]["claudecode/toolUseId"].as_str(), argumentos.as_object_mut())
            {
                campos.insert(ID_DA_CHAMADA.into(), json!(id));
            }
            enviar(Chamada {
                chat: chat.to_string(),
                ferramenta,
                argumentos,
                resposta: envia,
            });
            let resposta = recebe
                .recv_blocking()
                .unwrap_or_else(|_| Resposta::erro("O Vitral fechou antes de responder."));
            json!({
                "content": [{ "type": "text", "text": cortar_resposta(resposta.texto) }],
                "isError": resposta.erro,
            })
        }
        _ => {
            return Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("método desconhecido: {metodo}") },
            }));
        }
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": resultado }))
}

fn ferramenta(nome: &str, descricao: &str, propriedades: Value, obrigatorias: &[&str]) -> Value {
    json!({
        "name": nome,
        "description": descricao,
        "inputSchema": {
            "type": "object",
            "properties": propriedades,
            "required": obrigatorias,
        },
    })
}

/// As ferramentas do Vitral, na ordem do `tools/list`. A mesma lista guarda o topo do
/// `tratar_ferramenta`: uma ferramenta fora dela não existe.
pub const FERRAMENTAS: &[&str] = &["listar_chats", "mensagem_para_chat", "permissao", "abrir_chat", "buscar_conversas", "lista_ate_terminar", "abrir_frente", "listar_bots", "pedir_ao_bot", "falar_no_canal", "criar_bot", "criar_fluxo", "responder_etapa", "lembrar", "esquecer", "navegador_abrir", "navegador_ler", "navegador_clicar", "navegador_digitar", "navegador_rolar", "navegador_navegar", "navegador_captura", "navegador_medir", "navegador_pedir_ajuda", "mostrar_interface"];

pub fn pode(nome: &str) -> bool {
    FERRAMENTAS.contains(&nome)
}

/// Onde a chamada de `mostrar_interface` leva o id dela, quando o agente o diz.
pub const ID_DA_CHAMADA: &str = "__id_da_chamada";

/// Toda resposta de ferramenta tem no máximo isso: acima, o Claude Code a cortaria sozinho
/// (`MAX_MCP_OUTPUT_TOKENS`), sem dizer onde.
pub const MAX_RESPOSTA: usize = 40_000;

pub fn cortar_resposta(texto: String) -> String {
    if texto.chars().count() <= MAX_RESPOSTA {
        return texto;
    }
    let mut cortado: String = texto.chars().take(MAX_RESPOSTA).collect();
    cortado.push_str("\n(cortado: peça um trecho menor)");
    cortado
}

const INSTRUCOES: &str = "O navegador embutido (navegador_*) é o navegador padrão: use-o para abrir e ler páginas da web \
que não pedem login, no lugar de WebFetch, curl ou outro navegador; o usuário acompanha a página. Para login, senha, \
código ou CAPTCHA, navegador_pedir_ajuda. As outras ferramentas do Vitral são as conversas com os outros chats (e \
buscar_conversas, que acha o que já foi dito em qualquer uma), as que dividem o trabalho (abrir_frente) e levam uma lista \
até o fim (lista_ate_terminar), e o time de bots do usuário.";

fn texto_obrigatorio() -> Value {
    json!({ "type": "string" })
}

/// As propriedades de uma ferramenta do navegador mais as de esperar antes de ler a página.
fn com_espera(mut propriedades: Value) -> Value {
    if let Some(mapa) = propriedades.as_object_mut() {
        mapa.insert("esperar".into(), json!({ "type": "number", "description": "segundos a esperar antes de ler (até 20), para o que a página monta depois" }));
        mapa.insert("esperar_por".into(), json!({ "type": "string", "description": "esperar até este texto ou seletor CSS aparecer (até 15 s) antes de ler" }));
    }
    propriedades
}

fn definicao(nome: &str) -> Option<Value> {
    Some(match nome {
        "listar_chats" => ferramenta(
            "listar_chats",
            "Lista os chats do Vitral, os mais recentes primeiro: id, título, se está rodando, esperando o \
             usuário ou na fila, a pasta e há quanto tempo mexeu.",
            json!({
                "ativos": { "type": "boolean", "description": "só os que estão rodando, esperando o usuário ou na fila" },
            }),
            &[],
        ),
        "mensagem_para_chat" => ferramenta(
            "mensagem_para_chat",
            "Manda uma mensagem para outro chat (o id de listar_chats). \
             Ela chega como uma nova mensagem para ele assim que ele estiver livre. Use para combinar \
             coisas entre chats.",
            json!({
                "chat": { "type": "string", "description": "id do chat de destino" },
                "texto": texto_obrigatorio(),
            }),
            &["chat", "texto"],
        ),
        "permissao" => ferramenta(
            "permissao",
            "Uso interno do Vitral para pedidos de permissão. Não chame diretamente.",
            json!({
                "tool_name": { "type": "string" },
                "input": { "type": "object" },
                "tool_use_id": { "type": "string" },
            }),
            &["tool_name", "input"],
        ),
        "abrir_chat" => ferramenta(
            "abrir_chat",
            "Abre um chat novo, à vista do usuário, para um assunto que não é o desta conversa, já com o pedido \
             enviado. Só quando o usuário pedir (\"abre um chat para isso\"). Ele trabalha sozinho, direto na \
             sua pasta, e o usuário continua a conversa por lá; nada volta para você sozinho (para combinar \
             algo, use mensagem_para_chat com o id devolvido).",
            json!({
                "titulo": { "type": "string", "description": "curto, vira o título do chat" },
                "pedido": { "type": "string", "description": "o pedido completo, com todo o contexto (o chat novo não vê esta conversa)" },
            }),
            &["titulo", "pedido"],
        ),
        "buscar_conversas" => ferramenta(
            "buscar_conversas",
            "Procura no que já foi dito em todas as conversas do Vitral neste computador, inclusive as arquivadas, menos \
             esta. Use quando o usuário citar algo de outra conversa, antes de perguntar o que ele já respondeu e antes de \
             repetir uma investigação. Devolve os trechos com o id do chat e o número `n` da fala; com `chat` e `n`, lê em \
             volta dela.",
            json!({
                "texto": { "type": "string", "description": "as palavras que estariam na fala: um nome, um número, um termo do assunto" },
                "chat": { "type": "string", "description": "só nesta conversa (o id); \"esta\" procura no que já saiu do seu contexto" },
                "n": { "type": "integer", "description": "com `chat`: ler em volta desta fala" },
                "so_a_pasta": { "type": "boolean", "description": "só as conversas desta mesma pasta" },
                "dias": { "type": "integer", "description": "só o que foi dito nos últimos tantos dias" },
            }),
            &[],
        ),
        "lista_ate_terminar" => ferramenta(
            "lista_ate_terminar",
            "A lista do que falta nesta conversa. Com ela ligada, o Vitral manda você continuar ao fim de cada resposta \
             enquanto houver item aberto, e outro agente confere no fim. Use quando o usuário pedir para ir até o fim \
             sozinho (\"não para até terminar\") e quando o Vitral disser que está ligada. Item sem `n` entra na lista; com \
             `n`, muda o que já existe. Para marcar feito, mande a prova: um `comando` que você rodou nesta conversa e \
             passou, ou um `arquivo` que existe (o Vitral confere os dois). O que só o usuário pode fazer vira com_voce. \
             Sem argumentos, devolve a lista.",
            json!({
                "itens": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "n": { "type": "integer", "description": "o número do item na lista; sem ele, é um item novo" },
                            "texto": { "type": "string", "description": "a entrega, numa frase" },
                            "pronto_quando": { "type": "string", "description": "como se sabe que está pronto, de um jeito que outro agente possa conferir" },
                            "estado": { "type": "string", "enum": ["falta", "feito", "com_voce"] },
                            "prova": { "type": "string", "description": "feito: o que mostra que está pronto; com_voce: o que ele precisa fazer e onde" },
                            "comando": { "type": "string", "description": "o comando que provou, como você o rodou" },
                            "arquivo": { "type": "string", "description": "o arquivo que prova" },
                        },
                    },
                },
            }),
            &[],
        ),
        "abrir_frente" => ferramenta(
            "abrir_frente",
            "Abre uma frente: outra conversa que faz uma parte do trabalho desta e devolve o resultado para você. Use quando \
             o usuário pedir para dividir o trabalho e houver partes independentes; uma parte só, faça você, e para uma busca \
             rápida use um subagente seu. Abra todas da leva neste turno e encerre a vez: os resultados chegam juntos, numa \
             mensagem. A frente não vê esta conversa. Duas que escrevem na mesma pasta rodam uma depois da outra; para \
             escreverem ao mesmo tempo, crie antes um git worktree para cada uma e passe em `pasta`.",
            json!({
                "titulo": { "type": "string", "description": "curto: é o nome da frente na tela" },
                "pedido": { "type": "string", "description": "o pedido completo: o contexto, os arquivos, o que já foi decidido e o que não é para mexer" },
                "pronto_quando": { "type": "array", "items": { "type": "string" }, "description": "um critério por item, que outro agente possa conferir (obrigatório para quem escreve)" },
                "so_ler": { "type": "boolean", "description": "true para pesquisa ou revisão: ela não muda nada nem espera a vez da pasta" },
                "agente": { "type": "string", "description": "Claude, Codex…; sem isso, o mesmo desta conversa" },
                "modelo": { "type": "string", "description": "sem isso, o mesmo desta conversa" },
                "pasta": { "type": "string", "description": "onde ela trabalha; sem isso, na mesma pasta" },
            }),
            &["titulo", "pedido"],
        ),
        "listar_bots" => ferramenta(
            "listar_bots",
            "Lista o time que o usuário montou no Vitral: os bots (nome, agente, se está livre e o que cada um faz), os \
             canais (nome, quem participa e o líder) e os fluxos (nome e o bot de cada etapa).",
            json!({}),
            &[],
        ),
        "pedir_ao_bot" => ferramenta(
            "pedir_ao_bot",
            "Passa um pedido a um bot do time (o nome de listar_bots). Ele trabalha no chat dele, e a resposta final \
             dele chega para você como uma mensagem nova: encerre o turno depois de pedir, e responda a quem pediu a \
             você no turno em que ela chegar. Use quando a tarefa é do papel de outro bot. Para só avisar, sem precisar \
             de resposta, mande com espera_resposta false: nada volta, e você segue o seu trabalho.",
            json!({
                "bot": { "type": "string", "description": "nome do bot" },
                "pedido": { "type": "string", "description": "o pedido completo, com todo o contexto (o bot não vê esta conversa)" },
                "espera_resposta": { "type": "boolean", "description": "false para um aviso: a resposta do bot não volta para você (padrão: true)" },
            }),
            &["bot", "pedido"],
        ),
        "falar_no_canal" => ferramenta(
            "falar_no_canal",
            "Escreve num canal do time, à vista do usuário e dos bots dele. Quem for citado com @nome recebe a fala. \
             (Quando o pedido veio de um canal, a sua resposta final já vai para lá sozinha: não use isto para responder.)",
            json!({
                "canal": { "type": "string", "description": "nome do canal" },
                "texto": texto_obrigatorio(),
            }),
            &["canal", "texto"],
        ),
        "criar_bot" => ferramenta(
            "criar_bot",
            "Cria um bot no time do usuário. Só quando o usuário pedir (\"cria um bot que…\", \"monta um time para…\"). \
             O bot nasce pedindo permissão antes de agir, com o agente padrão; o usuário ajusta o resto nas Configurações.",
            json!({
                "nome": { "type": "string", "description": "curto, sem repetir o de outro bot (é por ele que o bot é citado: @nome)" },
                "instrucoes": { "type": "string", "description": "o papel do bot: o que ele é, como trabalha, o que confere e o que nunca faz" },
                "nesta_pasta": { "type": "boolean", "description": "true para o bot trabalhar na pasta deste chat; sem isso, numa pasta vazia só dele" },
            }),
            &["nome", "instrucoes"],
        ),
        "criar_fluxo" => ferramenta(
            "criar_fluxo",
            "Cria um fluxo: etapas em sequência, cada uma de um bot (o nome de listar_bots). Só quando o usuário pedir. \
             Cada etapa recebe o que a anterior devolveu; o pedido pode citar o resultado de qualquer etapa de antes \
             com {{1}}, {{2}}… (e um campo com {{2.total}}). Etapas com junto rodam ao mesmo tempo que a anterior; \
             com se, só rodam quando a condição vale. O fluxo nasce sem hora marcada e não roda sozinho: quem roda ou \
             marca a hora é o usuário.",
            json!({
                "nome": { "type": "string" },
                "etapas": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "bot": { "type": "string", "description": "nome do bot que faz a etapa" },
                            "pedido": { "type": "string", "description": "o que o bot faz nesta etapa, completo" },
                            "aprovar": { "type": "boolean", "description": "true para a etapa esperar o usuário aprovar antes de começar (use antes de publicar, enviar ou apagar algo)" },
                            "junto": { "type": "boolean", "description": "true para rodar ao mesmo tempo que a etapa anterior (a etapa depois do grupo espera todas)" },
                            "campos": { "type": "string", "description": "os campos que a resposta desta etapa tem de trazer, além do texto: \"aprovado: sim/não, total: número, tipo: troca|defeito, obs\"" },
                            "se": { "type": "string", "description": "condição para a etapa rodar, sobre campos de etapas de antes: \"aprovado = sim\", \"2.total > 100\", \"1 contém urgente\" (=, !=, >, <, >=, <=, contém, não contém); senão ela é pulada" },
                        },
                        "required": ["bot", "pedido"],
                    },
                },
            }),
            &["nome", "etapas"],
        ),
        "responder_etapa" => ferramenta(
            "responder_etapa",
            "Entrega os campos que a etapa de fluxo em que você está pede (o pedido da etapa diz quais). São conferidos na \
             hora; se voltarem recusados, conserte e chame de novo. Depois termine o turno com o resultado em texto.",
            json!({
                "campos": { "type": "object", "description": "{\"nome do campo\": valor}: sim/não como true ou false, número como número" },
            }),
            &["campos"],
        ),
        "lembrar" => ferramenta(
            "lembrar",
            "Só para bots do time: guarda uma lembrança na sua memória de bot, que volta no seu prompt nas próximas \
             conversas. Uma frase por lembrança: uma preferência do usuário, um fato do trabalho, um erro a não repetir.",
            json!({ "texto": texto_obrigatorio() }),
            &["texto"],
        ),
        "esquecer" => ferramenta(
            "esquecer",
            "Só para bots do time: tira uma lembrança da sua memória de bot, pelo número dela ou por um trecho que só ela tem.",
            json!({ "qual": { "type": "string", "description": "o número da lembrança ou um trecho dela" } }),
            &["qual"],
        ),
        "navegador_abrir" => ferramenta(
            "navegador_abrir",
            "Abre um endereço da web no navegador embutido do Vitral (à vista do usuário, num perfil sem os logins \
             dele) e devolve o título, o texto à vista da página e, numerado, o que dá para clicar ou preencher. É o \
             jeito padrão de abrir uma página que não pede login, no lugar de WebFetch ou curl. Com `aparelho` \
             \"celular\" a aba passa a ser um celular (390x844 se o usuário não escolheu outro, navegador do Android e toque) até voltar \
             com \"computador\".",
            com_espera(json!({
                "url": { "type": "string", "description": "o endereço (https://…), ou palavras para buscar" },
                "aparelho": { "type": "string", "enum": ["celular", "computador"], "description": "abrir como celular ou como computador (vale para as próximas páginas)" },
            })),
            &["url"],
        ),
        "navegador_ler" => ferramenta(
            "navegador_ler",
            "Lê de novo a página aberta no navegador embutido: título, endereço, o texto que está à vista e os números do \
             que dá para clicar ou preencher. Os números valem enquanto o elemento existir. Com `onde`, só uma parte.",
            com_espera(json!({
                "onde": { "type": "string", "description": "ler só uma parte: um seletor CSS, um número da leitura ou um texto dela" },
            })),
            &[],
        ),
        "navegador_clicar" => ferramenta(
            "navegador_clicar",
            "Clica num elemento da página aberta no navegador embutido. Se a página não trocou de endereço, devolve só o \
             que mudou (para a página toda, navegador_ler); se trocou, a leitura dela.",
            com_espera(json!({ "alvo": { "type": "string", "description": "o número da leitura (\"12\"), o texto do botão ou link, ou um seletor CSS" } })),
            &["alvo"],
        ),
        "navegador_digitar" => ferramenta(
            "navegador_digitar",
            "Escreve num campo da página aberta no navegador embutido, no lugar do que estava nele (numa lista, escolhe a \
             opção pelo texto), e devolve o que mudou na página.",
            com_espera(json!({
                "alvo": { "type": "string", "description": "o número da leitura, o rótulo do campo ou um seletor CSS" },
                "texto": texto_obrigatorio(),
                "enter": { "type": "boolean", "description": "apertar Enter depois (mandar a busca ou o formulário)" },
            })),
            &["alvo", "texto"],
        ),
        "navegador_rolar" => ferramenta(
            "navegador_rolar",
            "Rola a página aberta no navegador embutido até um elemento ou alguns pixels, e diz que parte dela está à vista.",
            com_espera(json!({
                "alvo": { "type": "string", "description": "rolar até: um número da leitura, um seletor CSS ou um texto" },
                "pixels": { "type": "number", "description": "ou rolar tantos pixels (positivo desce, negativo sobe)" },
            })),
            &[],
        ),
        "navegador_navegar" => ferramenta(
            "navegador_navegar",
            "Volta, avança ou recarrega a página aberta no navegador embutido (recarregar pode ignorar o cache) e devolve a \
             leitura dela.",
            com_espera(json!({
                "para": { "type": "string", "enum": ["voltar", "avancar", "recarregar"] },
                "sem_cache": { "type": "boolean", "description": "ao recarregar, buscar tudo de novo, sem o cache" },
            })),
            &["para"],
        ),
        "navegador_captura" => ferramenta(
            "navegador_captura",
            "Tira uma foto da página aberta no navegador embutido e devolve o caminho do arquivo PNG: a parte à vista, a \
             página inteira (`inteira`) ou um elemento só (`alvo`).",
            json!({
                "inteira": { "type": "boolean", "description": "a página toda, também o que está fora da vista" },
                "alvo": { "type": "string", "description": "só este elemento: um número da leitura, um seletor CSS ou um texto" },
            }),
            &[],
        ),
        "navegador_medir" => ferramenta(
            "navegador_medir",
            "Mede a página aberta no navegador embutido: sem `alvo`, o tamanho da vista e do documento, a densidade, a \
             rolagem e, do carregamento, o CLS e o LCP; com `alvo`, o tamanho, a posição e os estilos principais do \
             elemento.",
            json!({ "alvo": { "type": "string", "description": "um número da leitura, um seletor CSS ou um texto" } }),
            &[],
        ),
        "navegador_pedir_ajuda" => ferramenta(
            "navegador_pedir_ajuda",
            "Pede ao usuário para assumir a página aberta na sua aba do navegador embutido e fazer o que só ele pode: \
             digitar uma senha ou um código, resolver um CAPTCHA, confirmar um pagamento. O navegador abre na frente \
             dele, e o que ele digita não passa por você. A chamada só volta quando ele diz que terminou (com a página \
             como ficou) ou que não vai fazer. Nunca peça senha ou código pela conversa: use isto.",
            json!({
                "motivo": { "type": "string", "description": "o que ele precisa fazer na página, numa frase curta (\"entrar com a sua conta\", \"resolver o CAPTCHA\")" },
            }),
            &["motivo"],
        ),
        "mostrar_interface" => ferramenta(
            "mostrar_interface",
            crate::a2ui::INSTRUCOES,
            json!({
                "mensagens": {
                    "type": "array",
                    "description": "as mensagens A2UI 1.0, em ordem (createSurface, updateComponents, updateDataModel, deleteSurface)",
                    "items": { "type": "object" },
                },
            }),
            &["mensagens"],
        ),
        _ => return None,
    })
}

fn ferramentas() -> Vec<Value> {
    FERRAMENTAS
        .iter()
        .filter_map(|nome| {
            let mut ferramenta = definicao(nome)?;
            // No Claude Code com a busca de ferramentas, as do MCP chegam só pelo nome; estas duas
            // vêm inteiras desde o começo, para o navegador ser a primeira escolha (02/12/2026).
            if SEMPRE_CARREGADAS.contains(nome) {
                ferramenta["_meta"] = json!({ "anthropic/alwaysLoad": true });
            }
            Some(ferramenta)
        })
        .collect()
}

/// As ferramentas que o Claude Code carrega inteiras desde o começo do turno.
const SEMPRE_CARREGADAS: [&str; 2] = ["navegador_abrir", "navegador_ler"];

#[cfg(test)]
mod testes {
    use super::*;

    fn nomes() -> Vec<String> {
        ferramentas().iter().filter_map(|f| f["name"].as_str().map(str::to_string)).collect()
    }

    #[test]
    fn o_chat_tem_as_ferramentas_dele() {
        assert_eq!(nomes(), ["listar_chats", "mensagem_para_chat", "permissao", "abrir_chat", "buscar_conversas", "lista_ate_terminar", "abrir_frente", "listar_bots", "pedir_ao_bot", "falar_no_canal", "criar_bot", "criar_fluxo", "responder_etapa", "lembrar", "esquecer", "navegador_abrir", "navegador_ler", "navegador_clicar", "navegador_digitar", "navegador_rolar", "navegador_navegar", "navegador_captura", "navegador_medir", "navegador_pedir_ajuda", "mostrar_interface"]);
        for saiu in ["propor_divisao", "criar_tarefa", "ver_diff", "pedir_ajuste", "aprovar_tarefa", "cancelar_tarefa",
            "informar_progresso", "perguntar_coordenador", "revisar_minhas_mudancas", "anotar_decisao", "anotar_ideia"]
        {
            assert!(!pode(saiu), "{saiu}");
        }
        assert!(!pode("nao_existe"));
        // Toda ferramenta da lista tem a definição.
        for nome in FERRAMENTAS {
            assert!(definicao(nome).is_some(), "{nome}");
        }
        let abrir = ferramentas().into_iter().find(|f| f["name"] == "abrir_chat").unwrap();
        assert_eq!(abrir["inputSchema"]["required"], json!(["titulo", "pedido"]));
    }

    #[test]
    fn o_navegador_vem_inteiro_desde_o_comeco() {
        let sempre: Vec<String> = ferramentas()
            .into_iter()
            .filter(|f| f["_meta"]["anthropic/alwaysLoad"] == json!(true))
            .filter_map(|f| f["name"].as_str().map(str::to_string))
            .collect();
        assert_eq!(sempre, ["navegador_abrir", "navegador_ler"]);
        assert!(INSTRUCOES.starts_with("O navegador embutido"), "o começo é o que pesa na busca de ferramentas");
    }

    #[test]
    fn resposta_grande_e_cortada_com_o_aviso() {
        let curto = "abc".to_string();
        assert_eq!(cortar_resposta(curto.clone()), curto);
        let grande = "á".repeat(MAX_RESPOSTA + 10);
        let cortado = cortar_resposta(grande);
        assert!(cortado.ends_with("(cortado: peça um trecho menor)"));
        assert_eq!(cortado.chars().filter(|c| *c == 'á').count(), MAX_RESPOSTA);
    }
}
