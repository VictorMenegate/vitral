//! O A2UI (Agent-to-User Interface, protocolo 1.0, catálogo básico): a IA monta uma interface com
//! dados, não com código, e o Vitral a desenha com os componentes dele (dono, 11/12/2026: "pode
//! fazer a primeira etapa do A2UI"). Especificação em https://a2ui.org/specification/v1.0-a2ui/ e
//! no repositório a2ui-project/a2ui (Apache 2.0); nenhum código de lá foi copiado.
//!
//! Aqui fica a parte sem tela: conferir as mensagens que a IA manda (`conferir`), juntar o estado
//! de uma superfície (`Estado`: os componentes e o modelo de dados), ler um valor dinâmico (um
//! literal, um caminho `{"@path": …}` ou uma função `{"@call": …}`) e as 14 funções do catálogo
//! básico mais o `@index`. O desenho está em `ui/interface.rs`.
//!
//! Primeira etapa: os componentes de leitura e de formulário. `Video`, `AudioPlayer` e `Modal`, e
//! as chamadas de função entre o Vitral e a IA (`callRendererFunction`), ficam para depois: a
//! mensagem que os usa é recusada com o motivo, para a IA refazer sem eles.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// O catálogo básico do A2UI 1.0.
pub const CATALOGO_BASICO: &str = "https://a2ui.org/specification/v1_0/catalogs/basic/catalog.json";

/// Os componentes que o Vitral desenha, e as propriedades obrigatórias de cada um.
const COMPONENTES: [(&str, &[&str]); 15] = [
    ("Text", &["text"]),
    ("Image", &["url"]),
    ("Icon", &["name"]),
    ("Row", &["children"]),
    ("Column", &["children"]),
    ("List", &["children"]),
    ("Card", &["child"]),
    ("Tabs", &["tabs"]),
    ("Divider", &[]),
    ("Button", &["child", "action"]),
    ("TextField", &["label", "value"]),
    ("CheckBox", &["label", "value"]),
    ("ChoicePicker", &["options", "value"]),
    ("Slider", &["value", "max"]),
    ("DateTimeInput", &["value"]),
];

/// Os do catálogo básico que ainda não entram.
const AINDA_NAO: [&str; 3] = ["Video", "AudioPlayer", "Modal"];

/// Quantos componentes uma superfície pode ter, e quão fundo a árvore vai: o desenho para aí.
pub const MAX_COMPONENTES: usize = 500;
pub const MAX_PROFUNDIDADE: usize = 40;

/// Uma superfície que a IA criou num chat: as mensagens dela em ordem (o estado se refaz a partir
/// delas) e a chamada de `mostrar_interface` que a criou, onde ela aparece na conversa.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Superficie {
    pub id: String,
    /// O id da chamada (`Item::Ferramenta`) que a criou; vazio: no fim da conversa.
    #[serde(default)]
    pub ancora: String,
    pub mensagens: Vec<Value>,
}

/// O que a superfície mostra agora: os componentes por id, o modelo de dados e se ela manda os
/// dados junto de cada ação.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Estado {
    pub componentes: HashMap<String, Value>,
    pub dados: Value,
    pub enviar_dados: bool,
    pub apagada: bool,
}

impl Estado {
    /// O estado depois destas mensagens, em ordem.
    pub fn de(mensagens: &[Value]) -> Estado {
        let mut estado = Estado { dados: json!({}), ..Default::default() };
        for mensagem in mensagens {
            estado.aplicar(mensagem);
        }
        estado
    }

    /// Aplica uma mensagem da IA. O `createSurface` com dados e componentes aplica os dados antes.
    pub fn aplicar(&mut self, mensagem: &Value) {
        if let Some(c) = mensagem.get("createSurface") {
            self.apagada = false;
            self.enviar_dados = c["sendDataModel"].as_bool().unwrap_or(false);
            if let Some(dados) = c.get("dataModel").filter(|d| d.is_object()) {
                self.dados = dados.clone();
            }
            self.juntar_componentes(&c["components"]);
        } else if let Some(c) = mensagem.get("updateComponents") {
            self.juntar_componentes(&c["components"]);
        } else if let Some(c) = mensagem.get("updateDataModel") {
            let caminho = c["path"].as_str().unwrap_or("/");
            gravar(&mut self.dados, caminho, c.get("value").cloned().unwrap_or(Value::Null));
        } else if mensagem.get("deleteSurface").is_some() {
            self.apagada = true;
        }
    }

    fn juntar_componentes(&mut self, componentes: &Value) {
        for componente in componentes.as_array().into_iter().flatten() {
            if let Some(id) = componente["id"].as_str() {
                self.componentes.insert(id.to_string(), componente.clone());
            }
        }
    }
}

// ---------- o que a superfície mostra, sem a tela ----------

/// Anda pelos componentes na ordem em que a tela os desenha, com o lugar de cada um: as abas, uma
/// depois da outra; o modelo de uma lista, uma vez por item.
pub fn andar(estado: &Estado, ver: &mut dyn FnMut(&Value, Escopo)) {
    let mut acima = Vec::new();
    passo(estado, "root", None, None, &mut acima, ver);
}

fn passo(estado: &Estado, id: &str, base: Option<&str>, indice: Option<usize>, acima: &mut Vec<String>, ver: &mut dyn FnMut(&Value, Escopo)) {
    if acima.len() > MAX_PROFUNDIDADE || acima.iter().any(|a| a == id) {
        return;
    }
    let Some(componente) = estado.componentes.get(id) else { return };
    ver(componente, Escopo { dados: &estado.dados, base, indice });
    acima.push(id.to_string());
    if let Some(filho) = componente["child"].as_str() {
        passo(estado, filho, base, indice, acima, ver);
    }
    for aba in componente["tabs"].as_array().into_iter().flatten() {
        if let Some(filho) = aba["child"].as_str() {
            passo(estado, filho, base, indice, acima, ver);
        }
    }
    match &componente["children"] {
        Value::Array(ids) => ids.iter().filter_map(Value::as_str).for_each(|filho| passo(estado, filho, base, indice, acima, ver)),
        Value::Object(modelo) => {
            if let (Some(caminho), Some(filho)) = (modelo.get("path").and_then(Value::as_str), modelo.get("componentId").and_then(Value::as_str)) {
                let lista = absoluto(caminho, base);
                let quantos = ler(&estado.dados, &lista).as_array().map_or(0, Vec::len).min(MAX_COMPONENTES);
                for i in 0..quantos {
                    let item = format!("{}/{i}", lista.trim_end_matches('/'));
                    passo(estado, filho, Some(&item), Some(i), acima, ver);
                }
            }
        }
        _ => {}
    }
    acima.pop();
}

/// As fotos que a superfície mostra: o endereço e a descrição de cada `Image`, sem repetir.
pub fn fotos(estado: &Estado) -> Vec<(String, String)> {
    let mut achadas: Vec<(String, String)> = Vec::new();
    andar(estado, &mut |componente, escopo| {
        if componente["component"] == "Image" {
            let endereco = texto(&valor(&componente["url"], escopo));
            if !endereco.trim().is_empty() && !achadas.iter().any(|(e, _)| *e == endereco) {
                achadas.push((endereco, texto(&valor(&componente["description"], escopo))));
            }
        }
    });
    achadas
}

/// O que dá para ler da superfície onde ela não se desenha (o celular): os textos, um por
/// parágrafo, e se há nela algo para usar (um botão, um campo).
pub fn em_texto(estado: &Estado) -> (String, bool) {
    let mut partes: Vec<String> = Vec::new();
    let mut usa = false;
    let mut rotulos: HashSet<String> = HashSet::new();
    andar(estado, &mut |componente, escopo| match componente["component"].as_str().unwrap_or_default() {
        // O texto de dentro do botão é o rótulo dele, não uma frase da superfície.
        "Button" => {
            usa = true;
            rotulos.extend(componente["child"].as_str().map(str::to_string));
        }
        "TextField" | "CheckBox" | "ChoicePicker" | "Slider" | "DateTimeInput" => usa = true,
        "Text" if !componente["id"].as_str().is_some_and(|id| rotulos.contains(id)) => {
            let escrito = texto(&valor(&componente["text"], escopo));
            if !escrito.trim().is_empty() {
                partes.push(escrito.trim().to_string());
            }
        }
        _ => {}
    });
    (partes.join("\n\n"), usa)
}

// ---------- conferir ----------

/// Confere as mensagens antes de aceitá-las: o envelope, a superfície (criada uma vez, atualizada
/// só depois de criada) e cada componente (do catálogo, com as propriedades obrigatórias). Os
/// erros dizem o que corrigir. `existentes`: as superfícies que o chat já tem (as apagadas não).
pub fn conferir(mensagens: &[Value], existentes: &HashSet<String>) -> Result<(), Vec<String>> {
    let mut erros = Vec::new();
    let mut vivas = existentes.clone();
    if mensagens.is_empty() {
        erros.push("Mande ao menos uma mensagem (createSurface, updateComponents, updateDataModel ou deleteSurface).".into());
    }
    for (n, mensagem) in mensagens.iter().enumerate() {
        let onde = format!("mensagem {}", n + 1);
        if mensagem["version"].as_str() != Some("1.0") {
            erros.push(format!("{onde}: \"version\" tem de ser \"1.0\"."));
        }
        let tipos: Vec<&str> = ["createSurface", "updateComponents", "updateDataModel", "deleteSurface", "callRendererFunction", "agentFunctionResponse"]
            .into_iter()
            .filter(|t| mensagem.get(*t).is_some())
            .collect();
        let tipo = match tipos.as_slice() {
            [tipo] => *tipo,
            [] => {
                erros.push(format!("{onde}: falta o tipo (createSurface, updateComponents, updateDataModel ou deleteSurface)."));
                continue;
            }
            _ => {
                erros.push(format!("{onde}: uma mensagem só pode ter um tipo, e esta tem {}.", tipos.join(", ")));
                continue;
            }
        };
        if matches!(tipo, "callRendererFunction" | "agentFunctionResponse") {
            erros.push(format!("{onde}: o Vitral ainda não tem {tipo}."));
            continue;
        }
        let corpo = &mensagem[tipo];
        let Some(superficie) = corpo["surfaceId"].as_str().filter(|s| !s.trim().is_empty()) else {
            erros.push(format!("{onde}: falta o \"surfaceId\"."));
            continue;
        };
        match tipo {
            "createSurface" => {
                if !vivas.insert(superficie.to_string()) {
                    erros.push(format!("{onde}: a superfície \"{superficie}\" já existe. Para mudá-la, use updateComponents ou updateDataModel; para recriá-la, deleteSurface antes."));
                }
                if let Some(catalogo) = corpo["catalogId"].as_str().filter(|c| *c != CATALOGO_BASICO) {
                    erros.push(format!("{onde}: o Vitral só tem o catálogo básico ({CATALOGO_BASICO}), não \"{catalogo}\"."));
                }
                if corpo.get("dataModel").is_some_and(|d| !d.is_object()) {
                    erros.push(format!("{onde}: \"dataModel\" tem de ser um objeto."));
                }
                if corpo.get("components").is_some() {
                    conferir_componentes(&onde, &corpo["components"], &mut erros);
                }
            }
            "updateComponents" => {
                if !vivas.contains(superficie) {
                    erros.push(format!("{onde}: a superfície \"{superficie}\" não existe: crie com createSurface antes."));
                }
                conferir_componentes(&onde, &corpo["components"], &mut erros);
            }
            "updateDataModel" => {
                if !vivas.contains(superficie) {
                    erros.push(format!("{onde}: a superfície \"{superficie}\" não existe: crie com createSurface antes."));
                }
                if corpo.get("value").is_none() {
                    erros.push(format!("{onde}: falta o \"value\" (para apagar o que está no caminho, mande null)."));
                }
                if corpo["path"].as_str().is_some_and(|p| !p.starts_with('/')) {
                    erros.push(format!("{onde}: o \"path\" começa com \"/\"."));
                }
            }
            _ => {
                if !vivas.remove(superficie) {
                    erros.push(format!("{onde}: a superfície \"{superficie}\" não existe."));
                }
            }
        }
    }
    if erros.is_empty() { Ok(()) } else { Err(erros) }
}

fn conferir_componentes(onde: &str, componentes: &Value, erros: &mut Vec<String>) {
    let Some(lista) = componentes.as_array() else {
        erros.push(format!("{onde}: \"components\" tem de ser uma lista."));
        return;
    };
    if lista.len() > MAX_COMPONENTES {
        erros.push(format!("{onde}: são {} componentes; o máximo é {MAX_COMPONENTES}.", lista.len()));
    }
    for componente in lista {
        let id = componente["id"].as_str().unwrap_or_default();
        if id.is_empty() {
            erros.push(format!("{onde}: todo componente tem um \"id\"."));
            continue;
        }
        let tipo = componente["component"].as_str().unwrap_or_default();
        if AINDA_NAO.contains(&tipo) {
            erros.push(format!("{onde}: \"{id}\" é {tipo}, que o Vitral ainda não desenha. Use os outros componentes."));
            continue;
        }
        let Some((_, obrigatorias)) = COMPONENTES.iter().find(|(nome, _)| *nome == tipo) else {
            let nomes: Vec<&str> = COMPONENTES.iter().map(|(n, _)| *n).collect();
            erros.push(format!("{onde}: \"{id}\" tem o componente \"{tipo}\", que não é do catálogo. Os que há: {}.", nomes.join(", ")));
            continue;
        };
        for prop in *obrigatorias {
            if componente.get(*prop).is_none() {
                erros.push(format!("{onde}: \"{id}\" ({tipo}) precisa de \"{prop}\"."));
            }
        }
    }
}

// ---------- caminhos e valores ----------

/// Onde um valor é lido: o modelo de dados e, dentro de um modelo de lista, o caminho absoluto do
/// item e o índice dele (o `@index`).
#[derive(Clone, Copy)]
pub struct Escopo<'a> {
    pub dados: &'a Value,
    pub base: Option<&'a str>,
    pub indice: Option<usize>,
}

/// O caminho absoluto de `caminho`: o que começa com "/" é da raiz; o resto, do item da lista.
pub fn absoluto(caminho: &str, base: Option<&str>) -> String {
    if caminho.starts_with('/') {
        return caminho.to_string();
    }
    let base = base.unwrap_or("").trim_end_matches('/');
    if caminho.is_empty() { if base.is_empty() { "/".into() } else { base.to_string() } } else { format!("{base}/{caminho}") }
}

/// As partes de um ponteiro JSON (RFC 6901), sem a raiz.
fn partes(caminho: &str) -> Vec<String> {
    caminho.split('/').skip(1).filter(|p| !p.is_empty()).map(|p| p.replace("~1", "/").replace("~0", "~")).collect()
}

/// O valor num caminho absoluto (`Null` se não há).
pub fn ler<'a>(dados: &'a Value, caminho: &str) -> &'a Value {
    let mut atual = dados;
    for parte in partes(caminho) {
        atual = match atual {
            Value::Object(mapa) => mapa.get(&parte).unwrap_or(&Value::Null),
            Value::Array(lista) => parte.parse::<usize>().ok().and_then(|i| lista.get(i)).unwrap_or(&Value::Null),
            _ => &Value::Null,
        };
    }
    atual
}

/// Grava `valor` num caminho absoluto, criando o que falta; `null` apaga a chave.
pub fn gravar(dados: &mut Value, caminho: &str, valor: Value) {
    let partes = partes(caminho);
    let Some((ultima, antes)) = partes.split_last() else {
        *dados = if valor.is_null() { json!({}) } else { valor };
        return;
    };
    let mut atual = dados;
    for parte in antes {
        if !atual.is_object() && !atual.is_array() {
            *atual = json!({});
        }
        atual = match atual {
            Value::Array(lista) => match parte.parse::<usize>().ok().filter(|i| *i < lista.len()) {
                Some(i) => &mut lista[i],
                None => return,
            },
            Value::Object(mapa) => mapa.entry(parte.clone()).or_insert_with(|| json!({})),
            _ => return,
        };
    }
    match atual {
        Value::Array(lista) => {
            if let Some(i) = ultima.parse::<usize>().ok() {
                if valor.is_null() {
                    if i < lista.len() {
                        lista.remove(i);
                    }
                } else if i < lista.len() {
                    lista[i] = valor;
                } else if i == lista.len() {
                    lista.push(valor);
                }
            }
        }
        Value::Object(mapa) => {
            if valor.is_null() {
                mapa.remove(ultima);
            } else {
                mapa.insert(ultima.clone(), valor);
            }
        }
        outro => {
            let mut mapa = Map::new();
            if !valor.is_null() {
                mapa.insert(ultima.clone(), valor);
            }
            *outro = Value::Object(mapa);
        }
    }
}

/// O valor de uma propriedade dinâmica: o literal, o do caminho (`{"@path": …}`) ou o que a
/// função devolve (`{"@call": …, "args": {…}}`). Um objeto comum tem os valores lidos por dentro.
pub fn valor(dinamico: &Value, escopo: Escopo) -> Value {
    match dinamico {
        Value::Object(mapa) if mapa.contains_key("@path") => {
            let caminho = absoluto(mapa["@path"].as_str().unwrap_or_default(), escopo.base);
            ler(escopo.dados, &caminho).clone()
        }
        Value::Object(mapa) if mapa.contains_key("@call") => chamar(mapa["@call"].as_str().unwrap_or_default(), &mapa.get("args").cloned().unwrap_or(json!({})), escopo),
        Value::Object(mapa) => Value::Object(mapa.iter().map(|(k, v)| (k.clone(), valor(v, escopo))).collect()),
        Value::Array(lista) => Value::Array(lista.iter().map(|v| valor(v, escopo)).collect()),
        outro => outro.clone(),
    }
}

/// O valor como texto: número e booleano como se escrevem, nulo vazio, objeto e lista em JSON.
pub fn texto(valor: &Value) -> String {
    match valor {
        Value::Null => String::new(),
        Value::String(t) => t.clone(),
        Value::Number(n) => match n.as_f64() {
            Some(f) if f.fract() == 0. && f.abs() < 1e15 => format!("{}", f as i64),
            _ => n.to_string(),
        },
        outro => outro.to_string(),
    }
}

/// O valor como booleano, pelas regras do protocolo: o resultado de validação vale o `valid`, o
/// texto "true" (em qualquer caixa) é verdadeiro, número diferente de zero é verdadeiro.
pub fn verdadeiro(valor: &Value) -> bool {
    match valor {
        Value::Bool(b) => *b,
        Value::Object(mapa) => mapa.get("valid").and_then(Value::as_bool).unwrap_or(false),
        Value::String(t) => t.eq_ignore_ascii_case("true"),
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.),
        _ => false,
    }
}

/// O valor como número (o texto que é número também vale).
pub fn numero(valor: &Value) -> Option<f64> {
    match valor {
        Value::Number(n) => n.as_f64(),
        Value::String(t) => t.trim().replace(',', ".").parse().ok(),
        Value::Bool(b) => Some(if *b { 1. } else { 0. }),
        _ => None,
    }
}

/// O resultado de uma regra de checagem (`@checks`): `None` quando passou, a mensagem quando não.
pub fn checar(regra: &Value, escopo: Escopo) -> Option<String> {
    let resultado = valor(&regra["condition"], escopo);
    let passou = verdadeiro(&resultado);
    if passou {
        return None;
    }
    let mensagem = resultado["message"].as_str().or(regra["message"].as_str()).unwrap_or("Valor inválido.");
    Some(mensagem.to_string())
}

/// As mensagens das regras de checagem que não passaram.
pub fn falhas(componente: &Value, escopo: Escopo) -> Vec<String> {
    componente["@checks"].as_array().into_iter().flatten().filter_map(|regra| checar(regra, escopo)).collect()
}

// ---------- as funções do catálogo básico ----------

fn resultado(valido: bool) -> Value {
    json!({ "valid": valido })
}

/// Uma função do catálogo básico (ou o `@index`). A que não existe devolve nulo; as de abrir
/// endereço (`openUrl`) só rodam numa ação (`acao_local`), e aqui não fazem nada.
pub fn chamar(nome: &str, args: &Value, escopo: Escopo) -> Value {
    let arg = |chave: &str| valor(&args[chave], escopo);
    match nome {
        "required" => {
            let v = arg("value");
            resultado(match &v {
                Value::Null => false,
                Value::String(t) => !t.trim().is_empty(),
                Value::Array(l) => !l.is_empty(),
                Value::Object(m) => !m.is_empty(),
                _ => true,
            })
        }
        "regex" => {
            let (v, padrao) = (texto(&arg("value")), texto(&arg("pattern")));
            if padrao.chars().count() > 256 || v.chars().count() > 4096 {
                return resultado(false);
            }
            // O `regex` do Rust anda em tempo linear: o padrão malfeito não trava o Vitral. O que
            // ele não tem (olhar adiante, retrovisor) é padrão recusado.
            resultado(regex::Regex::new(&padrao).is_ok_and(|r| r.is_match(&v)))
        }
        "length" => {
            let n = texto(&arg("value")).chars().count() as f64;
            let (min, max) = (numero(&arg("min")), numero(&arg("max")));
            resultado(min.is_none_or(|m| n >= m) && max.is_none_or(|m| n <= m))
        }
        "numeric" => {
            let Some(n) = numero(&arg("value")) else { return resultado(false) };
            let (min, max) = (numero(&arg("min")), numero(&arg("max")));
            resultado(min.is_none_or(|m| n >= m) && max.is_none_or(|m| n <= m))
        }
        "email" => {
            let v = texto(&arg("value"));
            let valido = v.split_once('@').is_some_and(|(nome, dominio)| {
                !nome.is_empty() && !v.contains(char::is_whitespace) && dominio.contains('.') && !dominio.starts_with('.') && !dominio.ends_with('.') && !dominio.contains('@')
            });
            resultado(valido)
        }
        "formatString" => Value::String(interpolar(&texto(&args["value"]), escopo)),
        "formatNumber" => {
            let Some(n) = numero(&arg("value")) else { return Value::String(String::new()) };
            let casas = numero(&arg("decimals")).map(|c| c.clamp(0., 10.) as usize);
            let agrupar = arg("grouping").as_bool().unwrap_or(true);
            Value::String(formatar_numero(n, casas.unwrap_or(if n.fract() == 0. { 0 } else { 2 }), agrupar))
        }
        "formatCurrency" => {
            let Some(n) = numero(&arg("value")) else { return Value::String(String::new()) };
            let casas = numero(&arg("decimals")).map_or(2, |c| c.clamp(0., 10.) as usize);
            let agrupar = arg("grouping").as_bool().unwrap_or(true);
            Value::String(formatar_moeda(n, &texto(&arg("currency")), casas, agrupar))
        }
        "formatDate" => Value::String(formatar_data(&arg("value"), &texto(&arg("format")))),
        "pluralize" => {
            let n = numero(&arg("value")).unwrap_or(0.);
            let categoria = if n == 0. && args.get("zero").is_some() {
                "zero"
            } else if (n == 1. || (n == 0. && crate::i18n::lingua() == crate::i18n::Lingua::Portugues)) && args.get("one").is_some() {
                "one"
            } else {
                "other"
            };
            let escolhido = arg(categoria);
            Value::String(interpolar(&texto(&escolhido), escopo))
        }
        "and" => Value::Bool(args["values"].as_array().is_some_and(|l| l.iter().all(|v| verdadeiro(&valor(v, escopo))))),
        "or" => Value::Bool(args["values"].as_array().is_some_and(|l| l.iter().any(|v| verdadeiro(&valor(v, escopo))))),
        "not" => Value::Bool(!verdadeiro(&arg("value"))),
        "@index" => match escopo.indice {
            Some(i) => json!(i as f64 + numero(&arg("offset")).unwrap_or(0.)),
            None => Value::Null,
        },
        _ => Value::Null,
    }
}

/// O número no jeito da língua da interface: em português "1.234,5", em inglês "1,234.5".
pub fn formatar_numero(n: f64, casas: usize, agrupar: bool) -> String {
    let (milhar, decimal) = match crate::i18n::lingua() {
        crate::i18n::Lingua::Ingles => (',', '.'),
        _ => ('.', ','),
    };
    let texto = format!("{:.*}", casas, n.abs());
    let (inteira, fracao) = texto.split_once('.').map_or((texto.as_str(), ""), |(i, f)| (i, f));
    let mut agrupada = String::new();
    for (i, c) in inteira.chars().enumerate() {
        if agrupar && i > 0 && (inteira.len() - i) % 3 == 0 {
            agrupada.push(milhar);
        }
        agrupada.push(c);
    }
    let sinal = if n < 0. && texto.chars().any(|c| c.is_ascii_digit() && c != '0') { "-" } else { "" };
    if fracao.is_empty() { format!("{sinal}{agrupada}") } else { format!("{sinal}{agrupada}{decimal}{fracao}") }
}

/// O valor em dinheiro: o símbolo da moeda e o número no jeito da língua.
pub fn formatar_moeda(n: f64, moeda: &str, casas: usize, agrupar: bool) -> String {
    let codigo = moeda.trim().to_uppercase();
    let simbolo = match codigo.as_str() {
        "BRL" => "R$",
        "USD" => if crate::i18n::lingua() == crate::i18n::Lingua::Ingles { "$" } else { "US$" },
        "EUR" => "€",
        "GBP" => "£",
        "JPY" => "¥",
        "" => "",
        outro => outro,
    };
    let numero = formatar_numero(n, casas, agrupar);
    match (simbolo, numero.strip_prefix('-')) {
        ("", _) => numero,
        (s, Some(positivo)) => format!("-{s} {positivo}"),
        (s, None) => format!("{s} {numero}"),
    }
}

/// A data (texto ISO 8601, ou número em milissegundos) no padrão TR35 pedido (`dd/MM/yyyy`,
/// `EEEE, d 'de' MMMM`, `HH:mm`). O que não é data volta como veio.
pub fn formatar_data(valor: &Value, padrao: &str) -> String {
    use chrono::{Datelike, NaiveDate, NaiveDateTime, Timelike};
    let quando: Option<NaiveDateTime> = match valor {
        Value::Number(n) => n.as_f64().and_then(|ms| chrono::DateTime::from_timestamp_millis(ms as i64)).map(|d| d.with_timezone(&chrono::Local).naive_local()),
        Value::String(t) => {
            let t = t.trim();
            chrono::DateTime::parse_from_rfc3339(t)
                .map(|d| d.with_timezone(&chrono::Local).naive_local())
                .ok()
                .or_else(|| NaiveDateTime::parse_from_str(t, "%Y-%m-%dT%H:%M:%S").ok())
                .or_else(|| NaiveDateTime::parse_from_str(t, "%Y-%m-%dT%H:%M").ok())
                .or_else(|| NaiveDate::parse_from_str(t, "%Y-%m-%d").ok().and_then(|d| d.and_hms_opt(0, 0, 0)))
                .or_else(|| chrono::NaiveTime::parse_from_str(t, "%H:%M").ok().map(|h| NaiveDate::default().and_time(h)))
        }
        _ => None,
    };
    let Some(d) = quando else { return texto(valor) };
    let ingles = crate::i18n::lingua() == crate::i18n::Lingua::Ingles;
    let meses = if ingles {
        ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"]
    } else {
        ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"]
    };
    let dias = if ingles { ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"] } else { ["segunda-feira", "terça-feira", "quarta-feira", "quinta-feira", "sexta-feira", "sábado", "domingo"] };
    let mes = meses[d.month0() as usize];
    let dia = dias[d.weekday().num_days_from_monday() as usize];
    let mut saida = String::new();
    let letras: Vec<char> = padrao.chars().collect();
    let mut i = 0;
    while i < letras.len() {
        let c = letras[i];
        if c == '\'' {
            // O que está entre aspas simples vai como está; '' é uma aspa.
            let mut j = i + 1;
            if letras.get(j) == Some(&'\'') {
                saida.push('\'');
                i += 2;
                continue;
            }
            while j < letras.len() && letras[j] != '\'' {
                saida.push(letras[j]);
                j += 1;
            }
            i = j + 1;
            continue;
        }
        if !c.is_ascii_alphabetic() {
            saida.push(c);
            i += 1;
            continue;
        }
        let mut n = 1;
        while letras.get(i + n) == Some(&c) {
            n += 1;
        }
        let parte = match (c, n) {
            ('y', 2) => format!("{:02}", d.year() % 100),
            ('y', _) => d.year().to_string(),
            ('M', 1) => d.month().to_string(),
            ('M', 2) => format!("{:02}", d.month()),
            ('M', 3) => mes.chars().take(3).collect(),
            ('M', _) => mes.to_string(),
            ('d', 1) => d.day().to_string(),
            ('d', _) => format!("{:02}", d.day()),
            ('E', 1..=3) => dia.chars().take(3).collect(),
            ('E', _) => dia.to_string(),
            ('H', 1) => d.hour().to_string(),
            ('H', _) => format!("{:02}", d.hour()),
            ('h', 1) => (if d.hour() % 12 == 0 { 12 } else { d.hour() % 12 }).to_string(),
            ('h', _) => format!("{:02}", if d.hour() % 12 == 0 { 12 } else { d.hour() % 12 }),
            ('m', 1) => d.minute().to_string(),
            ('m', _) => format!("{:02}", d.minute()),
            ('s', 1) => d.second().to_string(),
            ('s', _) => format!("{:02}", d.second()),
            ('a', _) => (if d.hour() < 12 { "AM" } else { "PM" }).to_string(),
            (outra, n) => std::iter::repeat_n(outra, n).collect(),
        };
        saida.push_str(&parte);
        i += n;
    }
    saida
}

/// O `formatString`: troca cada `${…}` pelo valor (um caminho, ou uma função com argumentos
/// `nome:valor`); `\${` é um `${` escrito.
pub fn interpolar(modelo: &str, escopo: Escopo) -> String {
    let letras: Vec<char> = modelo.chars().collect();
    let mut saida = String::new();
    let mut i = 0;
    while i < letras.len() {
        if letras[i] == '\\' && letras.get(i + 1) == Some(&'$') && letras.get(i + 2) == Some(&'{') {
            saida.push_str("${");
            i += 3;
            continue;
        }
        if letras[i] == '$' && letras.get(i + 1) == Some(&'{') {
            if let Some(fim) = fecho(&letras, i + 2) {
                let expressao: String = letras[i + 2..fim].iter().collect();
                saida.push_str(&texto(&expressao_valor(expressao.trim(), escopo)));
                i = fim + 1;
                continue;
            }
        }
        saida.push(letras[i]);
        i += 1;
    }
    saida
}

/// O `}` que fecha o `${` aberto antes de `inicio`, contando os de dentro.
fn fecho(letras: &[char], inicio: usize) -> Option<usize> {
    let mut nivel = 0;
    let mut aspa: Option<char> = None;
    for (k, c) in letras.iter().enumerate().skip(inicio) {
        match (aspa, c) {
            (Some(a), c) if *c == a => aspa = None,
            (Some(_), _) => {}
            (None, '\'' | '"') => aspa = Some(*c),
            (None, '{') => nivel += 1,
            (None, '}') if nivel == 0 => return Some(k),
            (None, '}') => nivel -= 1,
            _ => {}
        }
    }
    None
}

/// O valor de uma expressão de dentro de `${…}`: um literal, um `${…}` de dentro, uma função
/// (`nome(arg:valor, …)`) ou um caminho.
fn expressao_valor(expressao: &str, escopo: Escopo) -> Value {
    let e = expressao.trim();
    if let Some(dentro) = e.strip_prefix("${").and_then(|r| r.strip_suffix('}')) {
        return expressao_valor(dentro, escopo);
    }
    if (e.starts_with('\'') && e.ends_with('\'') || e.starts_with('"') && e.ends_with('"')) && e.len() >= 2 {
        return Value::String(e[1..e.len() - 1].to_string());
    }
    if let Ok(n) = e.parse::<f64>() {
        return json!(n);
    }
    if e == "true" || e == "false" {
        return Value::Bool(e == "true");
    }
    if let (Some(abre), true) = (e.find('('), e.ends_with(')')) {
        let nome = e[..abre].trim();
        let mut args = Map::new();
        for parte in dividir_argumentos(&e[abre + 1..e.len() - 1]) {
            if let Some((chave, v)) = parte.split_once(':') {
                args.insert(chave.trim().to_string(), expressao_valor(v, escopo));
            }
        }
        return chamar(nome, &Value::Object(args), escopo);
    }
    ler(escopo.dados, &absoluto(e, escopo.base)).clone()
}

/// Os argumentos de uma função separados pelas vírgulas de fora de aspas, parênteses e chaves.
fn dividir_argumentos(texto: &str) -> Vec<String> {
    let mut partes = Vec::new();
    let (mut atual, mut nivel, mut aspa) = (String::new(), 0, None::<char>);
    for c in texto.chars() {
        match (aspa, c) {
            (Some(a), c) if c == a => aspa = None,
            (Some(_), _) => {}
            (None, '\'' | '"') => aspa = Some(c),
            (None, '(' | '{') => nivel += 1,
            (None, ')' | '}') => nivel -= 1,
            (None, ',') if nivel == 0 => {
                partes.push(std::mem::take(&mut atual));
                continue;
            }
            _ => {}
        }
        atual.push(c);
    }
    if !atual.trim().is_empty() {
        partes.push(atual);
    }
    partes
}

/// A ação de um botão disparada, como vai para a IA: o nome, a superfície, o componente, a hora,
/// o contexto lido agora e, se a superfície pediu, os dados dela.
pub fn acao_para_a_ia(evento: &Value, superficie: &str, componente: &str, estado: &Estado, escopo: Escopo) -> Value {
    let contexto = valor(&evento["context"], escopo);
    let mut acao = json!({
        "name": evento["name"].as_str().unwrap_or_default(),
        "surfaceId": superficie,
        "sourceComponentId": componente,
        "timestamp": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        "context": if contexto.is_object() { contexto } else { json!({}) },
    });
    if evento.get("userMessage").is_some() {
        acao["userMessage"] = Value::String(texto(&valor(&evento["userMessage"], escopo)));
    }
    let mut mensagem = json!({ "version": "1.0", "action": acao });
    if estado.enviar_dados {
        mensagem["dataModel"] = estado.dados.clone();
    }
    mensagem
}

/// O texto da instrução da ferramenta: como montar uma interface para o Vitral.
pub const INSTRUCOES: &str = "Mostra uma interface na conversa, desenhada pelo Vitral, no protocolo A2UI 1.0 (catálogo básico). \
Use quando uma interface vale mais que texto: um formulário para o usuário preencher, opções para escolher, um cartão com os \
dados de um produto ou pedido, uma lista ou tabela organizada. Não use para o que um texto curto resolve: cada interface gasta \
tokens. Para só mostrar uma imagem, também não: escreva `![legenda](/caminho/da/imagem.png)` numa linha da resposta. `mensagens` é a lista de mensagens A2UI, cada uma com \"version\": \"1.0\" e um destes tipos: createSurface \
{surfaceId, components?, dataModel?, sendDataModel?}, updateComponents {surfaceId, components}, updateDataModel {surfaceId, \
path?, value} (null apaga) e deleteSurface {surfaceId}. Os componentes são uma lista plana; cada um tem id e component, e um \
deles tem o id \"root\". Componentes: Text {text, variant: body|caption}; Image {url (o caminho de uma imagem deste \
computador, como /pasta/foto.png, ou um endereço https), description?, fit?: contain|cover, variant?: \
icon|avatar|smallFeature|mediumFeature|largeFeature|header}; Icon {name: accountCircle, add, check, close, delete, edit, \
event, favorite, home, info, mail, person, phone, search, send, settings, shoppingCart, star, ...}; Row e Column {children, \
justify?: start|center|end|spaceBetween|spaceAround|spaceEvenly|stretch, align?: start|center|end|stretch}; List {children, \
direction?: vertical|horizontal}; Card {child}; Tabs {tabs: [{title, child}]}; Divider {axis?}; Button {child, action, \
variant?: default|primary|borderless, @checks?}; TextField {label, value, placeholder?, variant?: \
shortText|longText|number|obscured, @checks?}; CheckBox {label, value}; ChoicePicker {label?, options: [{label, value}], \
value (lista de textos), variant?: mutuallyExclusive|multipleSelection, displayStyle?: checkbox|chips}; Slider {label?, \
min?, max, value, steps?}; DateTimeInput {label?, value (ISO 8601), enableDate?, enableTime?}. weight (como flex-grow) vale \
para filhos de Row e Column. children é uma lista de ids ou um modelo {path, componentId} que repete o componente para cada \
item da lista no caminho, e dentro dele o caminho sem \"/\" é do item. Valores dinâmicos: um literal, {\"@path\": \
\"/caminho\"} ou {\"@call\": \"função\", \"args\": {...}}. Funções: formatString (\"Olá ${/nome}\"), formatNumber {value, \
decimals?, grouping?}, formatCurrency {value, currency: \"BRL\"}, formatDate {value, format: \"dd/MM/yyyy\"}, pluralize \
{value, one, other}, required, regex {value, pattern}, length {value, min?, max?}, numeric {value, min?, max?}, email, and, \
or, not, @index {offset?}. Campos ligados a um caminho gravam o que o usuário escreve nele. Checagem: \"@checks\": \
[{\"condition\": {\"@call\": \"required\", \"args\": {\"value\": {\"@path\": \"/email\"}}}, \"message\": \"Preencha o \
e-mail\"}]; num botão, a checagem que não passa o desliga. Ação de botão: {\"event\": {\"name\": \"confirmar\", \
\"context\": {\"email\": {\"@path\": \"/email\"}}}}, ou {\"functionCall\": {\"@call\": \"openUrl\", \"args\": {\"url\": \
\"https://...\"}}} para abrir um endereço. Quando o usuário clica num botão com event, a ação chega a você como uma \
mensagem [de: interface …] com o JSON do A2UI; responda a ela no turno seguinte. Ainda não há Video, AudioPlayer nem \
Modal. Para mudar uma interface que já está na conversa, mande updateComponents ou updateDataModel com o mesmo \
surfaceId; o surfaceId é único no chat.";

#[cfg(test)]
mod testes {
    use super::*;

    fn esc(dados: &Value) -> Escopo<'_> {
        Escopo { dados, base: None, indice: None }
    }

    #[test]
    fn caminhos_leem_e_gravam_o_modelo() {
        let mut dados = json!({ "user": { "name": "Ana" }, "itens": [{ "nome": "a" }, { "nome": "b" }] });
        assert_eq!(ler(&dados, "/user/name"), &json!("Ana"));
        assert_eq!(ler(&dados, "/itens/1/nome"), &json!("b"));
        assert_eq!(ler(&dados, "/nada/aqui"), &Value::Null);
        assert_eq!(absoluto("nome", Some("/itens/1")), "/itens/1/nome");
        assert_eq!(absoluto("/raiz", Some("/itens/1")), "/raiz");
        gravar(&mut dados, "/form/email", json!("a@b.com"));
        assert_eq!(ler(&dados, "/form/email"), &json!("a@b.com"));
        gravar(&mut dados, "/user/name", Value::Null);
        assert_eq!(dados["user"], json!({}));
        gravar(&mut dados, "/", json!({ "x": 1 }));
        assert_eq!(dados, json!({ "x": 1 }));
    }

    #[test]
    fn o_estado_junta_as_mensagens_em_ordem() {
        let mensagens = vec![
            json!({ "version": "1.0", "createSurface": { "surfaceId": "s", "sendDataModel": true, "dataModel": { "n": 1 }, "components": [{ "id": "root", "component": "Text", "text": { "@path": "/n" } }] } }),
            json!({ "version": "1.0", "updateDataModel": { "surfaceId": "s", "path": "/n", "value": 2 } }),
            json!({ "version": "1.0", "updateComponents": { "surfaceId": "s", "components": [{ "id": "root", "component": "Text", "text": "oi" }] } }),
        ];
        let estado = Estado::de(&mensagens);
        assert!(estado.enviar_dados && !estado.apagada);
        assert_eq!(estado.dados, json!({ "n": 2 }));
        assert_eq!(estado.componentes["root"]["text"], json!("oi"));
        let apagada = Estado::de(&[mensagens[0].clone(), json!({ "version": "1.0", "deleteSurface": { "surfaceId": "s" } })]);
        assert!(apagada.apagada);
    }

    #[test]
    fn a_superficie_conta_as_fotos_e_os_textos_na_ordem_da_tela() {
        let estado = Estado::de(&[json!({ "version": "1.0", "createSurface": { "surfaceId": "s", "dataModel": { "itens": [{ "foto": "/b.png", "nome": "B" }, { "foto": "/c.png", "nome": "C" }, { "foto": "/b.png", "nome": "" }] }, "components": [
            { "id": "root", "component": "Card", "child": "col" },
            { "id": "col", "component": "Column", "children": ["t", "a", "lista", "ok", "abas"] },
            { "id": "t", "component": "Text", "text": "Escolha" },
            { "id": "a", "component": "Image", "url": "/a.png", "description": "A primeira" },
            { "id": "lista", "component": "List", "children": { "path": "/itens", "componentId": "item" } },
            { "id": "item", "component": "Row", "children": ["foto", "nome"] },
            { "id": "foto", "component": "Image", "url": { "@path": "foto" }, "description": { "@path": "nome" } },
            { "id": "nome", "component": "Text", "text": { "@path": "nome" } },
            { "id": "ok", "component": "Button", "child": "rotulo", "action": { "event": { "name": "ok" } } },
            { "id": "rotulo", "component": "Text", "text": "Usar" },
            { "id": "abas", "component": "Tabs", "tabs": [{ "title": "1", "child": "d" }, { "title": "2", "child": "volta" }] },
            { "id": "d", "component": "Image", "url": "https://loja.com/d.png" },
            { "id": "volta", "component": "Column", "children": ["root"] }
        ] } })]);
        let fotos = fotos(&estado);
        let so = |e: &str, d: &str| (e.to_string(), d.to_string());
        assert_eq!(fotos, [so("/a.png", "A primeira"), so("/b.png", "B"), so("/c.png", "C"), so("https://loja.com/d.png", "")]);
        assert_eq!(em_texto(&estado), ("Escolha\n\nB\n\nC".to_string(), true));
        let so_foto = Estado::de(&[json!({ "createSurface": { "surfaceId": "s", "components": [{ "id": "root", "component": "Image", "url": "/a.png" }] } })]);
        assert_eq!(em_texto(&so_foto), (String::new(), false));
    }

    #[test]
    fn conferir_diz_o_que_corrigir() {
        let boa = json!({ "version": "1.0", "createSurface": { "surfaceId": "s", "catalogId": CATALOGO_BASICO, "components": [{ "id": "root", "component": "Column", "children": [] }] } });
        assert!(conferir(&[boa.clone()], &HashSet::new()).is_ok());
        let ja = conferir(&[boa], &HashSet::from(["s".to_string()])).unwrap_err();
        assert!(ja[0].contains("já existe"), "{ja:?}");
        let ruins = vec![
            json!({ "version": "0.9", "updateComponents": { "surfaceId": "x", "components": [{ "id": "v", "component": "Video", "url": "u" }, { "id": "t", "component": "Text" }, { "id": "z", "component": "Mapa" }] } }),
            json!({ "version": "1.0", "updateDataModel": { "surfaceId": "s" } }),
        ];
        let erros = conferir(&ruins, &HashSet::from(["s".to_string()])).unwrap_err();
        let todos = erros.join("\n");
        for esperado in ["\"version\" tem de ser \"1.0\"", "\"x\" não existe", "Video, que o Vitral ainda não desenha", "\"t\" (Text) precisa de \"text\"", "\"Mapa\", que não é do catálogo", "falta o \"value\""] {
            assert!(todos.contains(esperado), "faltou {esperado}: {todos}");
        }
    }

    #[test]
    fn valores_dinamicos_e_funcoes() {
        let dados = json!({ "nome": "Ana", "preco": 1234.5, "itens": [{ "q": 1 }, { "q": 3 }], "email": "ana@loja.com", "vazio": "" });
        let e = esc(&dados);
        assert_eq!(valor(&json!({ "@path": "/nome" }), e), json!("Ana"));
        assert_eq!(valor(&json!({ "@call": "formatString", "args": { "value": "Olá, ${/nome}! \\${x}" } }), e), json!("Olá, Ana! ${x}"));
        assert!(verdadeiro(&valor(&json!({ "@call": "email", "args": { "value": { "@path": "/email" } } }), e)));
        assert!(!verdadeiro(&valor(&json!({ "@call": "required", "args": { "value": { "@path": "/vazio" } } }), e)));
        assert!(verdadeiro(&valor(&json!({ "@call": "length", "args": { "value": "abcd", "min": 2, "max": 4 } }), e)));
        assert!(!verdadeiro(&valor(&json!({ "@call": "numeric", "args": { "value": 10, "max": 5 } }), e)));
        assert!(verdadeiro(&valor(&json!({ "@call": "regex", "args": { "value": "abc123", "pattern": "^[a-z]+\\d+$" } }), e)));
        assert!(!verdadeiro(&valor(&json!({ "@call": "regex", "args": { "value": "aa", "pattern": "(a)\\1" } }), e)));
        assert!(verdadeiro(&valor(&json!({ "@call": "and", "args": { "values": [true, { "@call": "not", "args": { "value": false } }] } }), e)));
        // No item da lista, o caminho sem "/" é do item, e o @index conta a partir dele.
        let item = Escopo { dados: &dados, base: Some("/itens/1"), indice: Some(1) };
        assert_eq!(valor(&json!({ "@path": "q" }), item), json!(3));
        assert_eq!(valor(&json!({ "@call": "@index", "args": { "offset": 1 } }), item), json!(2.));
        assert_eq!(valor(&json!({ "@call": "@index" }), e), Value::Null);
        // A checagem que não passa diz a mensagem dela.
        let regra = json!({ "condition": { "@call": "required", "args": { "value": { "@path": "/vazio" } } }, "message": "Preencha" });
        assert_eq!(checar(&regra, e).as_deref(), Some("Preencha"));
    }

    #[test]
    fn formatos_no_jeito_do_portugues() {
        assert_eq!(formatar_numero(1234567.891, 2, true), "1.234.567,89");
        assert_eq!(formatar_numero(-5., 0, true), "-5");
        assert_eq!(formatar_numero(1234., 0, false), "1234");
        assert_eq!(formatar_moeda(1234.5, "BRL", 2, true), "R$ 1.234,50");
        assert_eq!(formatar_moeda(-3., "usd", 2, true), "-US$ 3,00");
        assert_eq!(formatar_data(&json!("2026-12-11T14:05:00"), "dd/MM/yyyy HH:mm"), "11/12/2026 14:05");
        assert_eq!(formatar_data(&json!("2026-12-11"), "EEEE, d 'de' MMMM"), "sexta-feira, 11 de dezembro");
        assert_eq!(formatar_data(&json!("amanhã"), "dd/MM"), "amanhã");
        let dados = json!({ "n": 1 });
        assert_eq!(valor(&json!({ "@call": "pluralize", "args": { "value": { "@path": "/n" }, "one": "1 item", "other": "itens" } }), esc(&dados)), json!("1 item"));
        assert_eq!(valor(&json!({ "@call": "formatCurrency", "args": { "value": 10, "currency": "BRL" } }), esc(&dados)), json!("R$ 10,00"));
        // A função dentro do formatString, com argumentos.
        let d = json!({ "dia": "2026-01-02" });
        assert_eq!(interpolar("Em ${formatDate(value:${/dia}, format:'dd/MM')}", esc(&d)), "Em 02/01");
    }

    #[test]
    fn a_acao_leva_o_contexto_e_os_dados_quando_pedido() {
        let estado = Estado { dados: json!({ "email": "a@b.com" }), enviar_dados: true, ..Default::default() };
        let evento = json!({ "name": "enviar", "context": { "email": { "@path": "/email" }, "fixo": 1 }, "userMessage": { "@call": "formatString", "args": { "value": "Enviou ${/email}" } } });
        let acao = acao_para_a_ia(&evento, "form", "botao", &estado, esc(&estado.dados));
        assert_eq!(acao["version"], "1.0");
        assert_eq!(acao["action"]["context"], json!({ "email": "a@b.com", "fixo": 1 }));
        assert_eq!(acao["action"]["userMessage"], "Enviou a@b.com");
        assert_eq!(acao["dataModel"], json!({ "email": "a@b.com" }));
    }
}
