//! O que o app do celular mostra, montado aqui: a lista, a conversa, os pedidos e as escolhas, em
//! JSON, com as mesmas regras e as mesmas palavras da janela. O celular só desenha. Assim uma frase
//! nova da conversa vale nos dois na mesma versão, e o app de lá não precisa saber o que é um
//! `Bash` nem um modo de permissão.
//!
//! A conversa vai sempre como no modo foco (`turnos_do_foco`): o trabalho de cada resposta numa
//! linha, que o celular abre pedindo os passos (`passos` e `passo`).

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use serde_json::{Value, json};

use super::{self as m, TurnoRecolhivel, erros};
use crate::{
    a2ui,
    i18n::traduzir,
    modelo::{Agente, Chat, Execucao, Item, agora},
    motor::{Espera, Motor, PedidoPermissao},
    ui::{acentos, checagens, componentes, composer, edicao::LinhaDoDiff, imagens::{self, Album}, interface, lateral, orquestra, pergunta},
};

/// Quantas conversas paradas a lista leva (as que esperam você, as que rodam e as fixadas vão
/// todas): as mais antigas se acham pela busca.
const PARADAS_NA_LISTA: usize = 200;

/// Quantas mensagens suas a conversa mostra ao abrir, e quantas entram a cada "anteriores".
pub const TURNOS_POR_VEZ: usize = 12;

/// O maior texto que vai num bloco só; o resto fica no computador.
const MAIOR_TEXTO: usize = 60_000;

/// Quantas imagens de um trabalho o celular mostra embaixo da linha dele.
const IMAGENS_DO_TRABALHO: usize = 12;

/// As linhas de um diff ou de um comando que vão no pedido.
const LINHAS_DO_PEDIDO: usize = 160;

/// O que uma notificação aberta mostra de um comando: passou disto, ela corta.
const LETRAS_NO_AVISO: usize = 300;
const LINHAS_NO_AVISO: usize = 6;

/// O nome curto da marca de um agente, para o celular escolher o desenho.
fn marca(agente: Agente) -> String {
    agente.nome().to_lowercase()
}

fn cortar(texto: &str, maximo: usize) -> String {
    match texto.char_indices().nth(maximo) {
        Some((fim, _)) => format!("{}…", &texto[..fim]),
        None => texto.to_string(),
    }
}

fn nome_da_pasta(motor: &Motor, chat: &Chat) -> String {
    if motor.sem_pasta(chat) {
        return String::new();
    }
    chat.cwd.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

// ---------- a lista ----------

/// Os nomes das seções, na ordem da lista da janela; a linha diz a sua pelo índice.
pub fn secoes() -> Vec<String> {
    ["Rodando", "Esperando você", "Fixadas", "Hoje", "Esta semana", "Mais antigas"].into_iter().map(|s| traduzir(s).into_owned()).collect()
}

/// As linhas da lista, da conversa usada há menos tempo para a mais antiga: o id e o que mostrar.
/// `aberta`: a conversa que o celular tem na tela, em que a resposta nova não é "nova".
pub fn lista(motor: &Motor, aberta: Option<&str>) -> Vec<(String, Value)> {
    let pendencias: HashMap<String, crate::motor::Pendencia> = motor.pendencias().into_iter().map(|p| (p.chat().to_string(), p)).collect();
    let hoje = lateral::meia_noite_local(agora());
    let mut chats: Vec<&Chat> = motor.chats_da_lista().chain(motor.frentes_que_esperam_voce()).filter(|c| !c.arquivado && c.bot.is_none()).collect();
    chats.sort_by_key(|c| std::cmp::Reverse(c.atualizado_em));
    let mut paradas = 0;
    chats
        .into_iter()
        .filter_map(|c| {
            let linha = linha_da_lista(motor, c, pendencias.get(&c.id), aberta, hoje);
            if linha["secao"].as_u64() >= Some(3) {
                paradas += 1;
                if paradas > PARADAS_NA_LISTA {
                    return None;
                }
            }
            Some((c.id.clone(), linha))
        })
        .collect()
}

/// A lista de uma busca, ou só as arquivadas: as linhas prontas, sem o que muda ao vivo.
pub fn achadas(motor: &Motor, busca: &str, arquivadas: bool) -> Vec<Value> {
    let palavras = acentos::palavras(busca);
    let hoje = lateral::meia_noite_local(agora());
    let mut chats: Vec<&Chat> = motor.chats_da_lista().filter(|c| c.bot.is_none() && (c.arquivado == arquivadas || !palavras.is_empty())).collect();
    chats.sort_by_key(|c| std::cmp::Reverse(c.atualizado_em));
    chats
        .into_iter()
        .filter(|c| {
            let onde = acentos::normalizar(&format!("{}\n{}", c.titulo, nome_da_pasta(motor, c)));
            palavras.iter().all(|p| onde.contains(p.as_str()))
        })
        .take(PARADAS_NA_LISTA)
        .map(|c| linha_da_lista(motor, c, None, None, hoje))
        .collect()
}

fn linha_da_lista(motor: &Motor, c: &Chat, pendencia: Option<&crate::motor::Pendencia>, aberta: Option<&str>, hoje: u64) -> Value {
    let espera = motor.espera_do_chat(c).filter(|e| !(*e == Espera::Nova && aberta == Some(c.id.as_str())));
    let rodando = motor.trabalha_desde(&c.id).is_some();
    let secao = match (espera, rodando) {
        // A resposta nova só sobe se a pessoa quer (Lista › Respostas novas no alto).
        (Some(e), _) if e != Espera::Nova || motor.config.novas_no_alto => 1,
        (_, true) => 0,
        _ if c.fixado => 2,
        _ => 3 + lateral::faixa(c.atualizado_em, hoje),
    };
    let mut linha = json!({
        "id": c.id,
        "titulo": c.titulo,
        "secao": secao,
        "agente": marca(c.agente),
        "quando": c.atualizado_em,
        "pasta": nome_da_pasta(motor, c),
    });
    if c.fixado {
        linha["fixada"] = json!(true);
    }
    if c.arquivado {
        linha["arquivada"] = json!(true);
    }
    match espera {
        Some(Espera::Nova) => {
            linha["tom"] = json!("nova");
            // O que a notificação do celular mostra.
            let resposta = c.itens.iter().rev().find_map(|i| match i {
                Item::Assistente { texto, .. } if !texto.trim().is_empty() => Some(texto),
                _ => None,
            });
            if let Some(texto) = resposta {
                linha["fim"] = json!(crate::motor::previa_da_resposta(texto, crate::motor::MAX_DA_PREVIA));
            }
        }
        Some(qual) => {
            linha["tom"] = json!(match qual {
                Espera::Pedido => "pedido",
                Espera::Parada => "parada",
                _ => "erro",
            });
            if let Some((rotulo, detalhe)) = pendencia.and_then(lateral::Causa::da_pendencia).map(|causa| causa.em_palavras()) {
                linha["estado"] = json!(rotulo);
                linha["faz"] = json!(cortar(&m::sem_marcacao(&detalhe), 160));
            }
            // O que a notificação do celular mostra, e o que ela pode responder sem abrir o app.
            if qual == Espera::Pedido
                && let Some(p) = motor.permissoes.iter().find(|p| p.chat == c.id)
            {
                linha["pedido"] = pedido(motor, c, p, false);
            }
        }
        None if rodando => {
            linha["tom"] = json!("roda");
            let faz = match motor.execucao(&c.id) {
                Execucao::Rodando { .. } => Some(m::atividade_do_turno(motor, c, motor.dirigidas_no_turno(&c.id))),
                // Já respondeu: quem trabalha é o agente que confere a lista dela, ou as frentes.
                _ if motor.conferindo_a_lista(&c.id) => m::turno_na_fileira(motor, c).map(|t| t.atividade),
                _ => orquestra::nas_frentes(motor, &c.id).map(|f| orquestra::rotulo_das_frentes(&f, false)),
            };
            linha["faz"] = json!(cortar(&faz.unwrap_or_default(), 160));
        }
        None => {}
    }
    linha
}

// ---------- a conversa ----------

/// Onde começa a conversa que o celular mostra com `turnos` mensagens suas à vista: sempre numa
/// mensagem, para nenhuma resposta aparecer pela metade.
pub fn inicio(itens: &[Item], turnos: usize) -> usize {
    itens
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, i)| matches!(i, Item::Usuario { .. } | Item::Entrega { .. }))
        .nth(turnos.saturating_sub(1))
        .map_or(0, |(k, _)| k)
}

/// Os blocos da conversa a partir do item `desde`. Cada um tem uma chave (`k`) que não muda
/// enquanto ele for o mesmo, e é por ela que o celular o mantém no lugar.
pub fn blocos(motor: &Motor, chat: &Chat, desde: usize) -> Vec<Value> {
    // O marco de que o Vitral fechou no meio, com o estado da conversa já dizendo isso, sai como na
    // janela.
    let ate = chat.itens.len() - usize::from(m::marco_repetido(motor, &chat.id, chat.itens.last()));
    let desde = desde.min(ate);
    let itens = &chat.itens[desde..ate];
    let rodando = motor.execucao(&chat.id).rodando();
    let turnos = m::turnos_do_foco(itens, rodando);
    let horas: Vec<u64> = itens.iter().map(Item::em).collect();
    let dias: HashMap<usize, String> = m::separadores_de_data(&horas, agora()).into_iter().collect();
    let mut blocos: Vec<Value> = Vec::new();
    let mut i = 0;
    while i < itens.len() {
        if let Some(dia) = dias.get(&i) {
            blocos.push(json!({ "b": "dia", "k": format!("d{}", desde + i), "texto": dia }));
        }
        let item = &itens[i];
        if crate::motor::e_revisao_da_memoria(item) {
            let fim = itens[i + 1..].iter().position(|i| matches!(i, Item::Usuario { .. } | Item::Entrega { .. })).map_or(itens.len(), |p| i + 1 + p);
            let revendo = fim == itens.len() && motor.revendo_memoria(&chat.id);
            let texto = if revendo { tr!("Revendo a memória…").to_string() } else { m::resumo_da_revisao(&itens[i..fim]).0 };
            blocos.push(nota(desde + i, texto));
            i = fim;
            continue;
        }
        if let Some(turno) = turnos.iter().copied().find(|t| t.contem(i)) {
            let fim = turno.resposta.min(itens.len());
            blocos.push(trabalho(motor, chat, itens, turno, desde));
            for (k, dentro) in itens.iter().enumerate().take(fim).skip(i) {
                if m::plano_na_conversa(dentro).is_some() || interface::chamada_com_interface(chat, dentro) || m::fica_fora_do_recolhido(dentro, turno.ao_vivo) {
                    blocos.extend(bloco(motor, chat, desde + k, dentro));
                }
            }
            i = fim;
            continue;
        }
        // O trabalho que não tem resposta depois dele (a que parou no meio, a que só rodou algo).
        if matches!(item, Item::Ferramenta { .. } | Item::Raciocinio { .. }) && m::plano_na_conversa(item).is_none() && !interface::chamada_com_interface(chat, item) {
            let fim = itens[i..]
                .iter()
                .position(|i| !matches!(i, Item::Ferramenta { .. } | Item::Raciocinio { .. }) || m::plano_na_conversa(i).is_some())
                .map_or(itens.len(), |p| i + p);
            let chamadas: Vec<(usize, &Item)> = (i..fim).map(|k| (k, &itens[k])).collect();
            let resumo = match chamadas.as_slice() {
                [(_, unica @ Item::Ferramenta { resultado: None, .. })] if !rodando => format!("{} · {}", frase(unica, false), tr!("interrompida")),
                [(_, unica)] => frase(unica, false),
                // Na tela estreita, sem os verbos, como num painel estreito da janela.
                varias => com_as_falhas(m::resumo_das_chamadas(varias, true), varias),
            };
            blocos.push(bloco_de_trabalho(desde, i, fim, m::sem_marcacao(&resumo), false, &chamadas));
            i = fim;
            continue;
        }
        // Dois avisos do mesmo problema viram um cartão, como na janela.
        if let (Item::Aviso { texto: antes, .. }, Some(Item::Aviso { texto, erro: true, .. })) = (item, itens.get(i + 1))
            && erros::precede_o_erro(antes)
            && texto.starts_with(erros::PREFIXO_DO_TURNO)
        {
            blocos.push(erro(desde + i, texto, chat.agente, Some(antes)));
            i += 2;
            continue;
        }
        if m::e_nota(item) {
            let fim = itens[i..].iter().enumerate().position(|(k, item)| !m::e_nota(item) || (k > 0 && dias.contains_key(&(i + k)))).map_or(itens.len(), |p| i + p);
            blocos.push(nota(desde + i, notas(&itens[i..fim])));
            i = fim;
            continue;
        }
        if matches!(item, Item::Vez { .. }) && !vez_aparece(itens, i) {
            i += 1;
            continue;
        }
        blocos.extend(bloco(motor, chat, desde + i, item));
        i += 1;
    }
    blocos
}

/// A marca de quem passa a responder: colada na sua mensagem ou sem nada do agente depois, some.
fn vez_aparece(itens: &[Item], i: usize) -> bool {
    let depois = itens.get(i + 1..).unwrap_or_default();
    let colada = i.checked_sub(1).and_then(|a| itens.get(a)).is_some_and(|a| matches!(a, Item::Usuario { .. }));
    let fez = depois
        .iter()
        .take_while(|i| !matches!(i, Item::Usuario { .. } | Item::Vez { .. }))
        .any(|i| matches!(i, Item::Assistente { .. } | Item::Ferramenta { .. } | Item::Raciocinio { .. }));
    !colada && fez
}

fn nota(indice: usize, texto: String) -> Value {
    json!({ "b": "nota", "k": format!("n{indice}"), "texto": texto })
}

/// Várias notas seguidas numa linha só, sem repetir a mesma.
fn notas(itens: &[Item]) -> String {
    let mut rotulos: Vec<String> = Vec::new();
    for item in itens {
        if let Item::Aviso { texto, erro, .. } = item {
            let rotulo = m::rotulo_do_aviso(texto, *erro);
            let rotulo = rotulo.strip_suffix('.').unwrap_or(&rotulo).to_string();
            if !rotulos.contains(&rotulo) {
                rotulos.push(rotulo);
            }
        }
    }
    rotulos.join(" · ")
}

fn erro(indice: usize, texto: &str, agente: Agente, antes: Option<&str>) -> Value {
    let lido = erros::ler_erro(texto, agente, antes);
    json!({
        "b": "erro",
        "k": format!("e{indice}"),
        "titulo": lido.titulo,
        "texto": lido.frase,
        "cru": lido.cru.map(|c| cortar(&c, 8000)),
    })
}

/// A linha do trabalho de uma resposta: o que ela fez (ou faz agora) e os arquivos que mudou.
fn trabalho(motor: &Motor, chat: &Chat, itens: &[Item], turno: TurnoRecolhivel, desde: usize) -> Value {
    let fim = turno.resposta.min(itens.len());
    let chamadas: Vec<(usize, &Item)> = (turno.mensagem + 1..fim).map(|k| (k, &itens[k])).collect();
    let resumo = if turno.ao_vivo {
        let aprovacao = motor.pedidos_abertos(&chat.id) > 0;
        m::resumo_ao_vivo(itens, turno, aprovacao)
    } else {
        m::resumo_do_turno(itens, turno)
    };
    bloco_de_trabalho(desde, turno.mensagem + 1, fim, m::sem_marcacao(&resumo), turno.ao_vivo, &chamadas)
}

/// O resumo de chamadas que não têm a linha de uma resposta, com quantas delas falharam no fim.
fn com_as_falhas(resumo: String, chamadas: &[(usize, &Item)]) -> String {
    match checagens::falhas_fora_das_checagens(chamadas.iter().map(|(_, i)| *i)) {
        0 => resumo,
        falhas => format!("{resumo} · {}", componentes::contagem(falhas, &tr!("falhou"), &tr!("falharam"))),
    }
}

/// Onde o resumo diz uma falha ("falhou 2×", "3 falharam"), que a tela põe em vermelho: cada parte
/// tem a sua, como em `partes_com_falhas`.
fn falhas_do_resumo(resumo: &str) -> Vec<std::ops::Range<usize>> {
    const ENTRE: &str = " · ";
    let mut comeco = 0;
    let mut faixas = Vec::new();
    for parte in resumo.split(ENTRE) {
        faixas.extend(checagens::trecho_da_falha(parte).map(|f| comeco + f.start..comeco + f.end));
        comeco += parte.len() + ENTRE.len();
    }
    faixas
}

fn bloco_de_trabalho(desde: usize, de: usize, ate: usize, resumo: String, vivo: bool, chamadas: &[(usize, &Item)]) -> Value {
    let arquivos: Vec<Value> = m::editados(chamadas)
        .into_iter()
        .map(|e| {
            let nome = Path::new(&e.caminho).file_name().map_or_else(|| e.caminho.clone(), |n| n.to_string_lossy().into_owned());
            json!({ "nome": nome, "mais": e.entram, "menos": e.saem, "novo": e.novo })
        })
        .collect();
    let mut fotos: Vec<Value> = chamadas.iter().flat_map(|(k, item)| (0..imagens_da_chamada(item)).map(move |n| json!([desde + k, n]))).collect();
    // As últimas são as que mostram onde o trabalho chegou.
    fotos.drain(..fotos.len().saturating_sub(IMAGENS_DO_TRABALHO));
    json!({
        "b": "trabalho",
        // A chave é o começo: ao vivo ou pronto, é a mesma linha.
        "k": format!("t{}", desde + de),
        "de": desde + de,
        "ate": desde + ate,
        "vermelhos": em_letras(&resumo, &falhas_do_resumo(&resumo)),
        "texto": resumo,
        "vivo": vivo,
        "arquivos": arquivos,
        "imagens": fotos,
    })
}

/// O bloco de um item sozinho; nenhum quando ele não aparece.
fn bloco(motor: &Motor, chat: &Chat, indice: usize, item: &Item) -> Option<Value> {
    Some(match item {
        Item::Usuario { texto, anexos, ultrathink, ultracode, em, .. } => {
            let rodando = motor.execucao(&chat.id).rodando();
            let quem = m::quem_responde(&chat.itens, indice, chat.agente, rodando);
            json!({
                "b": "voce",
                "k": format!("i{indice}"),
                "i": indice,
                "texto": cortar(texto, MAIOR_TEXTO),
                "em": em,
                "quem": quem.map(|a| a.nome()),
                "agente": quem.map(marca),
                "reforco": if *ultracode { Some("Ultracode") } else if *ultrathink { Some("Ultrathink") } else { None },
                "anexos": anexos.iter().map(|a| anexo(a)).collect::<Vec<_>>(),
            })
        }
        Item::Entrega { de, texto, .. } if crate::ate_terminar::e_da_lista(de, texto) => nota(indice, texto.clone()),
        Item::Entrega { de, texto, em } => {
            json!({ "b": "de", "k": format!("i{indice}"), "de": m::nome_de_quem_mandou(de), "texto": cortar(texto, MAIOR_TEXTO), "em": em })
        }
        Item::Assistente { texto, .. } if texto.trim().is_empty() => return None,
        Item::Assistente { texto, em } => {
            let fotos = marcas_das_fotos(indice, fotos_da_ia(chat, item));
            json!({
                "b": "resposta",
                "k": format!("i{indice}"),
                "texto": cortar(texto, MAIOR_TEXTO),
                "em": em,
                "fim": fecha_a_resposta(&chat.itens, indice, motor.execucao(&chat.id).rodando()),
                "imagens": fotos,
            })
        }
        Item::Ferramenta { .. } => {
            if interface::chamada_com_interface(chat, item) {
                return da_interface(chat, indice, item);
            }
            let plano = m::plano_na_conversa(item)?;
            // Enquanto espera a resposta, quem aparece é o pedido.
            if m::plano_esperando(motor, &chat.id, item) {
                return None;
            }
            json!({
                "b": "plano",
                "k": format!("i{indice}"),
                "titulo": traduzir(plano.titulo),
                "texto": cortar(plano.texto, MAIOR_TEXTO),
                "aprovado": plano.aprovado,
                "mudancas": plano.mudancas,
            })
        }
        Item::Raciocinio { .. } => return None,
        Item::Aviso { texto, erro: e_erro, .. } if m::e_alerta(texto, *e_erro) => erro(indice, texto, chat.agente, None),
        Item::Aviso { .. } => nota(indice, notas(std::slice::from_ref(item))),
        Item::Cartao { id, .. } => nota(indice, tr!("Cartão #{id}", id = id).to_string()),
        Item::Vez { agente, .. } => nota(indice, agente.nome().to_string()),
        Item::FimDoAgente { descricao, erro, durou, .. } => json!({
            "b": "agente",
            "k": format!("i{indice}"),
            "texto": descricao,
            "erro": erro,
            "durou": (*durou > 0).then(|| m::duracao_do_turno(*durou)),
        }),
        Item::Revisao { de, texto, .. } => {
            json!({ "b": "revisao", "k": format!("i{indice}"), "de": de.nome(), "agente": marca(*de), "texto": cortar(texto, MAIOR_TEXTO) })
        }
        Item::Desconhecido(_) => nota(indice, tr!("(mensagem de uma versão mais nova)").to_string()),
    })
}

/// O texto do item `indice` é o último da resposta: depois dele, até a sua próxima mensagem, o agente
/// não fez mais nada, e nem está fazendo. Só esse leva a hora e o copiar.
fn fecha_a_resposta(itens: &[Item], indice: usize, rodando: bool) -> bool {
    for item in itens.get(indice + 1..).unwrap_or_default() {
        match item {
            Item::Usuario { .. } | Item::Entrega { .. } | Item::Vez { .. } => return true,
            Item::Assistente { .. } | Item::Ferramenta { .. } | Item::Raciocinio { .. } => return false,
            _ => {}
        }
    }
    !rodando
}

/// A interface da IA no celular: os textos e as fotos dela, no jeito de uma resposta. Os botões e os
/// campos são do computador, e a frase diz isso quando ela os tem.
fn da_interface(chat: &Chat, indice: usize, item: &Item) -> Option<Value> {
    let Item::Ferramenta { id, em, .. } = item else { return None };
    let mut partes: Vec<String> = Vec::new();
    let mut usa = false;
    for superficie in chat.interfaces.iter().filter(|s| s.ancora == *id) {
        let estado = a2ui::Estado::de(&superficie.mensagens);
        if estado.apagada {
            continue;
        }
        let (texto, usavel) = a2ui::em_texto(&estado);
        usa |= usavel;
        partes.extend(Some(texto).filter(|t| !t.is_empty()));
    }
    let fotos = marcas_das_fotos(indice, fotos_da_ia(chat, item));
    if partes.is_empty() && fotos.is_empty() {
        return Some(nota(indice, tr!("Uma interface na conversa. Abra no computador para usar.").to_string()));
    }
    if usa {
        partes.push(format!("*{}*", tr!("Abra no computador para usar.")));
    }
    Some(json!({
        "b": "resposta",
        "k": format!("i{indice}"),
        "texto": cortar(&partes.join("\n\n"), MAIOR_TEXTO),
        "em": em,
        "fim": false,
        "imagens": fotos,
    }))
}

fn anexo(caminho: &Path) -> Value {
    let nome = caminho.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    json!({ "nome": nome, "imagem": crate::claude::tipo_imagem(caminho).is_some() })
}

/// Quantas imagens uma chamada tem para mostrar, sem olhar o disco (a vista é refeita a cada
/// passo): a que ela leu ou gravou, ou as que o resultado trouxe (`imagens::da_chamada`).
fn imagens_da_chamada(item: &Item) -> usize {
    match item {
        Item::Ferramenta { arquivo: Some(arquivo), erro: false, .. } if crate::claude::tipo_imagem(Path::new(arquivo)).is_some() => 1,
        Item::Ferramenta { imagens, .. } => imagens.len(),
        _ => 0,
    }
}

/// As fotos que a IA mostra num item, numa resposta ou numa interface. O SVG fica de fora: o Android
/// não o abre.
fn fotos_da_ia(chat: &Chat, item: &Item) -> Vec<PathBuf> {
    let mut fotos = match item {
        // Só o texto que aponta uma imagem olha o disco.
        Item::Assistente { texto, em } if texto.contains("![") => imagens::imagens_do_texto(texto, Album::da_resposta(chat, *em)),
        Item::Ferramenta { .. } => imagens::da_interface(chat, item).into_iter().map(|(caminho, _)| caminho).collect(),
        _ => Vec::new(),
    };
    fotos.retain(|caminho| crate::claude::tipo_imagem(caminho).is_some());
    fotos
}

/// O número por que o celular pede uma foto da IA. Sai do arquivo, e não da posição: elas chegam uma
/// a uma e fora de ordem, e a que chegava no meio empurrava as outras. O celular, que guarda cada
/// uma pelo número, mostrava uma no lugar da outra.
fn marca_da_foto(caminho: &Path) -> usize {
    // FNV-1a, em 31 bits: o app lê o número num inteiro com sinal.
    let marca = caminho.to_string_lossy().bytes().fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
    (marca & 0x7fff_ffff) as usize
}

fn marcas_das_fotos(indice: usize, fotos: Vec<PathBuf>) -> Vec<Value> {
    fotos.iter().map(|caminho| json!([indice, marca_da_foto(caminho)])).collect()
}

/// O caminho da imagem `n` do item `indice`: a que você anexou e a que uma ferramenta trouxe, pela
/// posição; a que a IA mostra, pela marca. O celular pede por estes números, e nunca por um caminho.
pub fn imagem(chat: &Chat, indice: usize, n: usize) -> Option<PathBuf> {
    match chat.itens.get(indice)? {
        Item::Usuario { anexos, .. } => anexos.get(n).filter(|a| crate::claude::tipo_imagem(a).is_some()).cloned(),
        item if matches!(item, Item::Assistente { .. }) || interface::chamada_com_interface(chat, item) => {
            fotos_da_ia(chat, item).into_iter().find(|caminho| marca_da_foto(caminho) == n)
        }
        item => imagens::da_chamada(item, &chat.cwd).into_iter().nth(n),
    }
}

// ---------- os passos de uma resposta ----------

fn frase(item: &Item, ao_vivo: bool) -> String {
    match item {
        Item::Ferramenta { nome, resumo, .. } => m::sem_marcacao(&m::frase_na_trilha(nome, resumo, ao_vivo)),
        Item::Raciocinio { milis, .. } if *milis >= 1000 => tr!("Pensou por {duracao}", duracao = m::duracao_do_turno(milis / 1000)).to_string(),
        Item::Raciocinio { .. } => tr!("Pensou").to_string(),
        _ => String::new(),
    }
}

/// Os passos de um trabalho aberto no celular: as chamadas numa frase cada e as falas do meio.
pub fn passos(motor: &Motor, chat: &Chat, de: usize, ate: usize) -> Vec<Value> {
    let rodando = motor.execucao(&chat.id).rodando();
    chat.itens
        .iter()
        .enumerate()
        .take(ate)
        .skip(de)
        .filter_map(|(i, item)| match item {
            Item::Ferramenta { resultado, erro, durou, detalhe, .. } => Some(json!({
                "i": i,
                "texto": cortar(&frase(item, rodando && resultado.is_none()), 400),
                "erro": erro,
                "roda": rodando && resultado.is_none(),
                "durou": (*durou >= 5).then(|| m::duracao_do_turno(*durou)),
                "abre": detalhe.is_some() || resultado.as_ref().is_some_and(|r| !r.trim().is_empty()) || imagens_da_chamada(item) > 0,
            })),
            Item::Raciocinio { texto, .. } => Some(json!({ "i": i, "texto": frase(item, false), "pensa": true, "abre": !texto.trim().is_empty() })),
            Item::Assistente { texto, .. } if !texto.trim().is_empty() => Some(json!({ "i": i, "fala": cortar(texto, 4000) })),
            Item::Aviso { texto, erro, .. } => Some(json!({ "i": i, "texto": cortar(&m::rotulo_do_aviso(texto, *erro), 400), "erro": erro })),
            _ => None,
        })
        .collect()
}

/// O que há dentro de um passo: o que ele pediu e o que voltou.
pub fn passo(chat: &Chat, indice: usize) -> Option<Value> {
    let item = chat.itens.get(indice)?;
    Some(match item {
        Item::Ferramenta { nome, detalhe, resultado, erro, .. } => json!({
            "detalhe": detalhe.as_deref().map(|d| cortar(d, 12_000)),
            // As linhas com "+ " e "- " são de um diff.
            "diff": matches!(m::nome_curto(nome), "Edit" | "MultiEdit" | "Write" | "NotebookEdit"),
            "resultado": resultado.as_deref().map(|r| cortar(r, 12_000)),
            "erro": erro,
            "imagens": (0..imagens_da_chamada(item)).map(|n| json!([indice, n])).collect::<Vec<_>>(),
        }),
        Item::Raciocinio { texto, .. } => json!({ "detalhe": cortar(texto, 12_000) }),
        _ => return None,
    })
}

// ---------- os pedidos ----------

/// Um pedido que espera você. `inteiro`: com o corpo (o comando, o diff, o plano, as perguntas); na
/// lista vai só o que a notificação diz.
pub fn pedido(motor: &Motor, chat: &Chat, p: &PedidoPermissao, inteiro: bool) -> Value {
    if p.ferramenta == "ExitPlanMode" {
        let plano = p.entrada["plan"].as_str().unwrap_or_default();
        let (titulo, corpo) = m::titulo_e_corpo_do_plano(plano);
        let titulo = titulo.unwrap_or_else(|| tr!("Plano para aprovar").to_string());
        let mut saida = json!({ "id": p.id, "tipo": "plano", "titulo": titulo });
        if inteiro {
            saida["texto"] = json!(cortar(corpo, MAIOR_TEXTO));
            saida["depois"] = json!(traduzir(composer::nome_do_modo(&motor.modo_ao_aprovar_plano(chat))));
        }
        return saida;
    }
    if p.ferramenta == "AskUserQuestion" {
        let perguntas = pergunta::perguntas_de(&p.entrada);
        if let Some(primeira) = perguntas.first() {
            let mut saida = json!({ "id": p.id, "tipo": "pergunta", "titulo": tr!("Pergunta"), "motivo": cortar(&primeira.texto, 300) });
            if inteiro {
                saida["perguntas"] = perguntas
                    .iter()
                    .map(|q| {
                        let opcoes: Vec<Value> = q.opcoes.iter().map(|o| json!({ "rotulo": o.rotulo, "descricao": o.descricao })).collect();
                        json!({ "texto": q.texto, "cabecalho": q.cabecalho, "varias": q.varias, "opcoes": opcoes })
                    })
                    .collect();
            }
            return saida;
        }
    }
    let manual = motor.permissao_de(chat) == "manual";
    let (titulo, motivo) = m::titulo_do_pedido(&p.ferramenta, &p.entrada, &chat.cwd);
    let (negar, permitir) = componentes::rotulos_do_pedido(&p.ferramenta);
    let perigoso = m::pedido_perigoso(&p.ferramenta, &p.entrada);
    let mut saida = json!({
        "id": p.id,
        "tipo": "permissao",
        "titulo": titulo,
        "motivo": motivo.map(|t| cortar(&m::sem_marcacao(&t), 300)),
        "perigoso": perigoso,
        "negar": negar,
        "permitir": permitir,
    });
    let comando = m::comando_do_recolhido(&p.ferramenta, &p.entrada);
    if let Some(comando) = &comando {
        saida["comando"] = json!(cortar(comando, if inteiro { 8000 } else { LETRAS_NO_AVISO }));
    }
    let caminho = p.entrada["file_path"].as_str().or(p.entrada["notebook_path"].as_str());
    let fora = caminho.is_some_and(|c| m::caminho_no_chat(c, &chat.cwd).1);
    if !inteiro {
        let confiavel = !perigoso && !fora && p.motivo_do_hook.is_none();
        saida["no_aviso"] = json!(confiavel && cabe_no_aviso(&p.ferramenta, comando.as_deref()));
    } else {
        saida["linhas"] = json!(linhas_do_corpo(&p.ferramenta, &p.entrada));
        if p.ferramenta == "Bash" {
            let comando = cortar(p.entrada["command"].as_str().unwrap_or_default().trim(), 8000);
            saida["vermelhos"] = json!(em_letras(&comando, &m::trechos_perigosos(&comando)));
        }
        let regra = if perigoso { None } else { m::regra_do_cartao(&p.ferramenta, &p.entrada, &chat.cwd, manual, p.motivo_do_hook.is_some()) };
        if let Some((objeto, _)) = regra {
            saida["sempre"] = json!(objeto);
        }
        if let Some(motivo) = &p.motivo_do_hook {
            saida["hook"] = json!(m::linha_do_hook(motivo));
        }
        saida["fora"] = json!(fora);
    }
    saida
}

/// A notificação do celular mostra o bastante do pedido para se permitir por ela: o comando inteiro,
/// ou o nome do que se vai abrir ou editar. Num comando cortado, o fim é justamente o que não se lê,
/// e a ferramenta de um MCP recebe o que só o cartão mostra.
fn cabe_no_aviso(ferramenta: &str, comando: Option<&str>) -> bool {
    match ferramenta {
        "Bash" | "WebSearch" => comando.is_some_and(|c| c.chars().count() <= LETRAS_NO_AVISO && c.lines().count() <= LINHAS_NO_AVISO),
        "WebFetch" | "Edit" | "MultiEdit" | "Write" | "NotebookEdit" => true,
        _ => false,
    }
}

/// Faixas em bytes como o Kotlin conta (unidades de UTF-16), em pares `[início, fim]`.
fn em_letras(texto: &str, faixas: &[std::ops::Range<usize>]) -> Vec<[usize; 2]> {
    let conta = |byte: usize| texto.get(..byte).map_or(0, |t| t.encode_utf16().count());
    faixas.iter().map(|f| [conta(f.start), conta(f.end)]).collect()
}

/// O corpo de um pedido que não é comando: as linhas do diff ou os parâmetros, cada uma com o sinal
/// ("+", "-", " ", ou "~" para o que ficou de fora).
fn linhas_do_corpo(ferramenta: &str, entrada: &Value) -> Vec<[String; 2]> {
    let campo = |chave: &str| entrada[chave].as_str().unwrap_or_default();
    let entram = |texto: &str| texto.lines().map(|l| LinhaDoDiff::Entra(l.to_string(), Vec::new())).collect::<Vec<_>>();
    let linhas: Vec<LinhaDoDiff> = match ferramenta {
        "Bash" | "WebSearch" | "WebFetch" => Vec::new(),
        "Edit" => m::linhas_do_pedido_de_edicao(entrada),
        "MultiEdit" => entrada["edits"].as_array().into_iter().flatten().flat_map(m::linhas_do_pedido_de_edicao).collect(),
        "Write" => entram(campo("content")),
        "NotebookEdit" => entram(campo("new_source")),
        _ if entrada.as_object().is_some_and(|o| !o.is_empty()) => {
            serde_json::to_string_pretty(entrada).unwrap_or_default().lines().map(|l| LinhaDoDiff::Igual(l.to_string())).collect()
        }
        _ => Vec::new(),
    };
    let sobra = linhas.len().saturating_sub(LINHAS_DO_PEDIDO);
    let mut saida: Vec<[String; 2]> = linhas
        .into_iter()
        .take(LINHAS_DO_PEDIDO)
        .map(|linha| {
            let (sinal, texto) = match linha {
                LinhaDoDiff::Igual(t) => (" ", t),
                LinhaDoDiff::Entra(t, _) => ("+", t),
                LinhaDoDiff::Sai(t, _) => ("-", t),
                LinhaDoDiff::Pulo(0) => ("~", String::new()),
                LinhaDoDiff::Pulo(n) => ("~", componentes::contagem(n, &tr!("linha igual"), &tr!("linhas iguais"))),
                LinhaDoDiff::Nota(t) => ("~", t),
            };
            [sinal.to_string(), cortar(&texto, 400)]
        })
        .collect();
    if sobra > 0 {
        saida.push(["~".into(), tr!("… mais {contagem}", contagem = componentes::contagem(sobra, &tr!("linha"), &tr!("linhas"))).to_string()]);
    }
    saida
}

// ---------- o alto e a caixa da conversa ----------

/// O que muda em volta das mensagens: o título, quem responde, o que a resposta faz agora, os
/// pedidos, a fila e o que dá para fazer.
pub fn cabeca(motor: &Motor, chat: &Chat) -> Value {
    let modo = motor.permissao_de(chat);
    let nomes = composer::nomes_do_modelo(motor, chat);
    let pedidos: Vec<Value> = motor.permissoes.iter().filter(|p| p.chat == chat.id).map(|p| pedido(motor, chat, p, true)).collect();
    json!({
        "titulo": chat.titulo,
        "agente": marca(chat.agente),
        "nome": chat.agente.nome(),
        "modelo": nomes.no_chip,
        "esforco": composer::usa_esforco(chat.modelo_atual.as_deref()).then(|| traduzir(composer::ESFORCOS[composer::indice_esforco(chat.esforco.as_deref().unwrap_or(""))].1)),
        "modo": traduzir(composer::nome_do_modo(&modo)),
        "pasta": nome_da_pasta(motor, chat),
        "fixada": chat.fixado,
        "arquivada": chat.arquivado,
        "estado": estado(motor, chat),
        "pedidos": pedidos,
        "fila": fila(motor, &chat.id),
        // A mensagem escrita agora entra na resposta que roda, em vez de esperar o fim dela.
        "entra": motor.turno_recebe_mensagem(&chat.id),
    })
}

/// As mensagens que esperam a vez, cada uma com o lugar dela.
pub fn fila(motor: &Motor, chat: &str) -> Vec<Value> {
    motor
        .fila_do_chat(chat)
        .into_iter()
        .map(|(i, e)| {
            let de = e.de.as_deref().map(m::nome_de_quem_mandou);
            json!({ "i": i, "texto": cortar(&m::sem_marcacao(&e.texto), 200), "anexos": e.anexos.len(), "de": de })
        })
        .collect()
}

fn estado(motor: &Motor, chat: &Chat) -> Value {
    let id = &chat.id;
    match motor.execucao(id) {
        Execucao::EsperandoVoce => return json!({ "tipo": "espera" }),
        Execucao::Rodando { desde } => {
            return json!({ "tipo": "roda", "desde": desde, "faz": m::atividade_do_turno(motor, chat, motor.dirigidas_no_turno(id)) });
        }
        _ => {}
    }
    if let Some(motivo) = motor.parada(id) {
        return json!({ "tipo": "parada", "texto": tr!("Interrompida · {motivo}", motivo = componentes::motivo_curto(&motivo)) });
    }
    if let Some(quando) = motor.retomada_agendada(id) {
        return json!({ "tipo": "agendada", "quando": quando });
    }
    if motor.pode_tentar_de_novo(id) {
        return json!({ "tipo": "falhou" });
    }
    if motor.parou_por_voce(id) {
        return json!({ "tipo": "parou" });
    }
    Value::Null
}

/// O que dá para escolher na conversa: os agentes com os modelos deles, os modos e os esforços.
pub fn opcoes(motor: &Motor, chat: &Chat) -> Value {
    let modo = motor.permissao_de(chat);
    let esforco = chat.esforco.as_deref().unwrap_or("");
    let modos: Vec<Value> = composer::MODOS
        .iter()
        .map(|(valor, nome, descricao)| json!({ "valor": valor, "nome": traduzir(nome), "descricao": traduzir(descricao), "marcado": *valor == modo }))
        .collect();
    let esforcos: Vec<Value> = composer::ESFORCOS
        .iter()
        .map(|(valor, nome)| json!({ "valor": valor, "nome": traduzir(nome), "marcado": *valor == esforco }))
        .collect();
    json!({
        "agentes": composer::agentes_e_modelos(motor, chat),
        "modos": modos,
        "esforcos": if composer::usa_esforco(chat.modelo_atual.as_deref()) { esforcos } else { Vec::new() },
    })
}

/// O que uma conversa que ainda não existe pode escolher (as pastas, os agentes com os modelos) e o
/// agente e o modelo que as Configurações dão a ela sem ninguém escolher.
pub fn para_nova(motor: &Motor) -> Value {
    let mut chat = Chat::novo(String::new(), "", PathBuf::new());
    chat.agente = Agente::para_novo(motor.config.agente_padrao);
    (chat.modelo, chat.esforco) = crate::motor::padrao_das_novas(&motor.config, chat.agente);
    json!({
        "pastas": pastas(motor),
        "agentes": composer::agentes_e_modelos(motor, &chat),
        "agente": marca(chat.agente),
        "modelo": composer::nomes_do_modelo(motor, &chat).no_chip,
    })
}

/// As pastas que uma conversa nova oferece: as que já têm conversa, da usada há menos tempo.
fn pastas(motor: &Motor) -> Vec<Value> {
    let casa = dirs::home_dir();
    let mut vistas = HashSet::new();
    motor
        .pastas_dos_chats()
        .into_iter()
        .filter(|p| p.is_dir() && vistas.insert(p.clone()))
        .take(40)
        .map(|p| {
            let nome = p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned());
            let onde = match casa.as_deref().and_then(|c| p.strip_prefix(c).ok()) {
                Some(resto) => format!("~/{}", resto.display()),
                None => p.display().to_string(),
            };
            json!({ "caminho": p, "nome": nome, "onde": onde })
        })
        .collect()
}

/// As cores em uso na janela, para o celular ficar igual.
pub fn cores() -> Value {
    use crate::tema::Cores;
    let hex = |cor: gpui_kit::Hsla| {
        let c = gpui_kit::Rgba::from(cor);
        let parte = |v: f32| (v.clamp(0., 1.) * 255.).round() as u32;
        format!("#{:02x}{:02x}{:02x}{:02x}", parte(c.a), parte(c.r), parte(c.g), parte(c.b))
    };
    json!({
        "fundo": hex(Cores::preto()),
        "cartao": hex(Cores::cartao()),
        "elevado": hex(Cores::cartao_elevado()),
        "caixa": hex(Cores::caixa_preta()),
        "selecao": hex(Cores::selecao()),
        "borda": hex(Cores::borda()),
        "texto": hex(Cores::texto()),
        "tenue": hex(Cores::tenue()),
        "apagado": hex(Cores::apagado()),
        "destaque": hex(Cores::destaque()),
        "sobre_destaque": hex(Cores::sobre_destaque()),
        "balao": hex(Cores::texto_do_balao()),
        "verde": hex(Cores::verde()),
        "ambar": hex(Cores::ambar()),
        "espera": hex(Cores::espera()),
        "vermelho": hex(Cores::vermelho()),
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    fn texto(t: &str) -> Item {
        Item::Assistente { texto: t.into(), em: 0 }
    }

    fn sua(t: &str) -> Item {
        Item::Usuario { texto: t.into(), anexos: Vec::new(), ultrathink: false, ultracode: false, em: 0, marca: None }
    }

    /// A hora e o copiar ficam só no fim da resposta, e só quando ela acabou.
    #[test]
    fn so_o_ultimo_texto_fecha_a_resposta() {
        let itens = [sua("oi"), texto("Vou olhar."), texto("Pronto."), sua("e agora?"), texto("Olhando.")];
        let fecham = |rodando| (0..itens.len()).filter(|i| matches!(itens[*i], Item::Assistente { .. }) && fecha_a_resposta(&itens, *i, rodando)).collect::<Vec<_>>();
        assert_eq!(fecham(false), [2, 4]);
        assert_eq!(fecham(true), [2], "a que ainda roda não acabou");
    }

    /// O celular guarda cada foto pelo número dela: a que chega depois não pode trocar as outras.
    #[test]
    fn a_foto_que_chega_no_meio_nao_troca_o_numero_das_outras() {
        let pasta = std::env::temp_dir().join(format!("vitral-celular-{}", crate::modelo::novo_id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let gravar = |nome: &str| std::fs::write(pasta.join(nome), b"\x89PNG\r\n\x1a\n").unwrap();
        ["um.png", "tres.png"].into_iter().for_each(gravar);
        std::fs::write(pasta.join("logo.svg"), "<svg xmlns='http://www.w3.org/2000/svg'/>").unwrap();
        let mut chat = Chat::novo("c".into(), "x", pasta.clone());
        chat.itens = vec![texto("![](um.png)\n![](dois.png)\n![](tres.png)\n![](logo.svg)")];
        let numeros = || marcas_das_fotos(0, fotos_da_ia(&chat, &chat.itens[0])).iter().map(|foto| foto[1].as_u64().unwrap() as usize).collect::<Vec<_>>();
        let antes = numeros();
        assert_eq!(antes.len(), 2, "o Android não abre o SVG");
        assert_eq!(imagem(&chat, 0, antes[1]), Some(pasta.join("tres.png")));
        gravar("dois.png");
        // O que se leu do disco vale por um segundo.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        let depois = numeros();
        assert_eq!((depois.len(), depois[0], depois[2]), (3, antes[0], antes[1]));
        assert_eq!(imagem(&chat, 0, antes[1]), Some(pasta.join("tres.png")));
        assert_eq!(imagem(&chat, 0, 1), None, "a posição não vale mais");
        assert!(depois.iter().all(|n| *n <= i32::MAX as usize));
        let _ = std::fs::remove_dir_all(&pasta);
    }

    /// Permitir pela notificação só com o pedido inteiro à vista nela.
    #[test]
    fn o_aviso_so_permite_o_que_mostra_inteiro() {
        assert!(cabe_no_aviso("Bash", Some("make site")));
        assert!(cabe_no_aviso("Edit", None));
        assert!(!cabe_no_aviso("Bash", Some(&"a".repeat(LETRAS_NO_AVISO + 1))), "o fim não aparece");
        assert!(!cabe_no_aviso("Bash", Some("a\nb\nc\nd\ne\nf\ng")), "sete linhas não cabem");
        assert!(!cabe_no_aviso("Bash", None));
        assert!(!cabe_no_aviso("mcp__correio__mandar", None), "o que ela recebe só o cartão mostra");
    }

    #[test]
    fn as_falhas_do_resumo_vem_em_letras() {
        let resumo = "Trabalhou 6 min · 13 comandos · ação falhou 2×, passou · 3 falharam · editou 1 arquivo";
        let letras: Vec<u16> = resumo.encode_utf16().collect();
        let trechos: Vec<String> = em_letras(resumo, &falhas_do_resumo(resumo)).into_iter().map(|[a, b]| String::from_utf16_lossy(&letras[a..b])).collect();
        assert_eq!(trechos, ["falhou 2×", "falharam"]);
        assert!(falhas_do_resumo("Rodou 2 comandos · leu 1 arquivo").is_empty());
    }
}
