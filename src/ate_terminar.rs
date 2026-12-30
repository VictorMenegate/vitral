//! "Até terminar": a conversa segue sozinha até fechar uma lista, e cada item só fecha com prova.
//!
//! O pedido por trás (dono, 29/12/2026): ele ia sair e queria três conversas trabalhando até
//! acabar. Montado por fora, com hooks e um timer, o arranjo falhou de três jeitos que este módulo
//! cobre: a conversa que parou num "posso seguir?", a que ficou doze horas esperando um clique e a
//! que se deu por pronta sem ter conferido.
//!
//! - **A lista** (`AteTerminar`) mora no chat. Cada item tem o texto, o `pronto_quando` (o critério)
//!   e o estado: falta, feito ou com você. Quem escreve é o agente, pela ferramenta
//!   `lista_ate_terminar`; o Vitral confere a prova (`conferir_prova`): o comando citado rodou nesta
//!   conversa e passou, o arquivo citado existe.
//! - **O fim de cada resposta** passa por `decidir`: com item aberto, a conversa continua; com tudo
//!   fechado, outro agente confere (`motor/ate_terminar.rs`); no limite do plano ou num erro, ela
//!   volta depois; sem avançar, para e diz por quê.
//!
//! Aqui só há funções puras. Quem abre turno, avisa e agenda é o motor.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{bots::uma_linha, modelo::Item};

/// O nome da ferramenta do agente.
pub const FERRAMENTA: &str = "lista_ate_terminar";

/// Quantas respostas o Vitral abre sozinho depois da sua última mensagem.
pub const MAX_RESPOSTAS: u32 = 50;
/// Respostas seguidas sem usar ferramenta nem mexer na lista: a conversa está só falando.
const MAX_PARADA: u32 = 3;
/// Respostas seguidas que trabalharam sem fechar nem mudar item nenhum.
const MAX_SEM_FECHAR: u32 = 10;
/// Respostas seguidas pedindo a lista, sem ela aparecer.
const MAX_SEM_LISTA: u32 = 2;
/// Rodadas de conferência pelo outro agente.
pub const MAX_CONFERENCIAS: u32 = 3;
/// Quanto esperar para tentar de novo depois de cada erro seguido, em segundos.
const ESPERAS: [u64; 5] = [60, 5 * 60, 15 * 60, 30 * 60, 60 * 60];
/// O limite do plano cortando a mesma resposta, em pesos: a que trabalhou até ser cortada gastou a
/// janela inteira; a que nem começou não gastou nada, e pesa 1. No teto, ela não cabe no plano.
const CORTADA_TRABALHANDO: u32 = 10;
const MAX_DO_PLANO: u32 = 40;
const MAX_ITENS: usize = 40;
const MAX_TEXTO: usize = 400;

/// Quanto um pedido na tela espera por você com a lista ligada, em segundos.
const ESPERA_DO_PEDIDO: u64 = 5 * 60;
/// O mesmo, depois de um já ter vencido e de você não ter voltado: não há ninguém na frente.
const ESPERA_SEM_VOCE: u64 = 30;

/// Em que pé está um item. Vai gravado como texto: o estado de uma versão mais nova abre como
/// "falta", em vez de derrubar a leitura da conversa.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum Estado {
    #[default]
    Falta,
    Feito,
    /// Só você pode fazer (uma senha, um pagamento, uma decisão): conta como fechado para a
    /// conversa, e aparece à parte para você.
    ComVoce,
}

impl From<String> for Estado {
    fn from(nome: String) -> Self {
        match nome.as_str() {
            "feito" => Estado::Feito,
            "com_voce" => Estado::ComVoce,
            _ => Estado::Falta,
        }
    }
}

impl From<Estado> for String {
    fn from(estado: Estado) -> Self {
        match estado {
            Estado::Falta => "falta",
            Estado::Feito => "feito",
            Estado::ComVoce => "com_voce",
        }
        .into()
    }
}

/// Um item da lista.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ItemDaLista {
    pub texto: String,
    /// Como se sabe que está pronto.
    pub pronto_quando: String,
    pub estado: Estado,
    /// Feito: o que mostra que está pronto. Com você: o que falta de você.
    pub prova: String,
    /// O comando que provou, como rodou (vazio sem comando).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub comando: String,
    /// O que a conferência achou da última vez que o item voltou a faltar.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub motivo: String,
    /// O outro agente conferiu e concordou.
    pub conferido: bool,
    /// Veio do pedido de quem abriu a frente: quem faz só muda o estado, nunca o combinado.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub do_contrato: bool,
    /// Quando fechou (segundos Unix).
    pub em: u64,
}

impl ItemDaLista {
    pub fn novo(texto: &str) -> Self {
        Self { texto: uma_linha(texto, MAX_TEXTO), ..Self::default() }
    }

    pub fn aberto(&self) -> bool {
        self.estado == Estado::Falta
    }
}

/// O "Até terminar" de uma conversa.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AteTerminar {
    pub itens: Vec<ItemDaLista>,
    /// Você parou a resposta: ela só volta a seguir sozinha quando você falar.
    pub pausada: bool,
    /// Por que ela parou de seguir sozinha (vazio: segue).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub parou: String,
    /// A lista fechou (segundos Unix; 0: ainda não).
    pub fechou_em: u64,
    /// A lista mudou nesta resposta.
    pub mexida: bool,
    pub respostas: u32,
    pub parada: u32,
    pub sem_fechar: u32,
    pub sem_lista: u32,
    pub erros: u32,
    /// O limite do plano seguido, em pesos (`ainda_cabe`).
    pub plano: u32,
    pub conferencias: u32,
    /// Pedidos na tela que venceram sem você, desde a última vez que você apareceu.
    pub vencidos: u32,
    pub ligada_em: u64,
}

impl AteTerminar {
    pub fn nova(agora: u64) -> Self {
        Self { ligada_em: agora, ..Self::default() }
    }

    /// A lista do contrato de uma frente: um item por critério.
    pub fn do_contrato(criterios: &[String], agora: u64) -> Self {
        let itens = criterios
            .iter()
            .map(|c| c.trim())
            .filter(|c| !c.is_empty())
            .take(MAX_ITENS)
            .map(|c| ItemDaLista { do_contrato: true, ..ItemDaLista::novo(c) })
            .collect();
        Self { itens, ..Self::nova(agora) }
    }

    /// Ligada: a que fechou fica à vista em Detalhes, mas não manda mais na conversa.
    pub fn ligada(&self) -> bool {
        self.fechou_em == 0
    }

    /// Continua sozinha ao fim da resposta.
    pub fn segue(&self) -> bool {
        !self.pausada && self.parou.is_empty() && self.fechou_em == 0
    }

    /// Já trabalhou: a que você só ligou, sem lista e sem resposta, espera a sua mensagem.
    pub fn comecou(&self) -> bool {
        !self.itens.is_empty() || self.sem_lista > 0
    }

    pub fn total(&self) -> usize {
        self.itens.len()
    }

    pub fn abertos(&self) -> usize {
        self.itens.iter().filter(|i| i.aberto()).count()
    }

    pub fn fechados(&self) -> usize {
        self.total() - self.abertos()
    }

    pub fn com_voce(&self) -> usize {
        self.itens.iter().filter(|i| i.estado == Estado::ComVoce).count()
    }

    /// Quantos itens feitos o outro agente ainda não viu.
    pub fn por_conferir(&self) -> usize {
        self.itens.iter().filter(|i| i.estado == Estado::Feito && !i.conferido).count()
    }

    /// Outro agente viu e aceitou tudo o que está feito.
    pub fn conferida(&self) -> bool {
        self.por_conferir() == 0 && self.itens.iter().any(|i| i.estado == Estado::Feito)
    }

    /// Você falou com a conversa: as contas recomeçam e ela volta a seguir. A lista que já tinha
    /// fechado continua fechada até ganhar item aberto.
    pub fn voce_voltou(&mut self) {
        self.pausada = false;
        self.parou.clear();
        self.vencidos = 0;
        (self.respostas, self.parada, self.sem_fechar, self.sem_lista) = (0, 0, 0, 0);
        (self.erros, self.plano, self.conferencias) = (0, 0, 0);
    }

    /// Quanto um pedido na tela espera por você, em segundos. `na_frente`: a conversa está à vista,
    /// com a janela ativa.
    pub fn espera_do_pedido(&self, na_frente: bool) -> u64 {
        if self.vencidos > 0 && !na_frente { ESPERA_SEM_VOCE } else { ESPERA_DO_PEDIDO }
    }

    /// "5 de 5 (1 com você)".
    pub fn placar(&self) -> String {
        let placar = format!("{} de {}", self.fechados(), self.total());
        match self.com_voce() {
            0 => placar,
            n => format!("{placar} ({n} com você)"),
        }
    }

    /// A lista como o agente a lê.
    pub fn para_o_agente(&self) -> String {
        if self.itens.is_empty() {
            return "A lista está vazia.".into();
        }
        let mut texto = format!("Até terminar: {}.", self.placar());
        for (n, item) in self.itens.iter().enumerate() {
            texto.push_str(&format!("\n{}. {}", n + 1, linha_do_item(item)));
        }
        texto
    }
}

fn linha_do_item(item: &ItemDaLista) -> String {
    let estado = match item.estado {
        Estado::Falta => "falta",
        Estado::Feito => "feito",
        Estado::ComVoce => "com o usuário",
    };
    let mut linha = format!("[{estado}] {}", item.texto);
    if !item.pronto_quando.is_empty() {
        linha.push_str(&format!(" | pronto quando: {}", item.pronto_quando));
    }
    if !item.motivo.is_empty() && item.aberto() {
        linha.push_str(&format!(" | voltou: {}", item.motivo));
    }
    if !item.prova.is_empty() && !item.aberto() {
        linha.push_str(&format!(" | {}: {}", if item.estado == Estado::ComVoce { "falta dele" } else { "prova" }, item.prova));
    }
    linha
}

// ---------- a ferramenta ----------

/// Uma mudança que o agente pediu na lista.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pedido {
    pub n: Option<usize>,
    pub texto: String,
    pub pronto_quando: String,
    pub estado: String,
    pub prova: String,
    pub comando: String,
    pub arquivo: String,
}

/// Lê o `itens` da ferramenta. Aceita o que os agentes mandam na prática: a lista, um item solto ou
/// a lista escrita como texto, e o número como texto.
pub fn ler_pedidos(argumentos: &Value) -> Result<Vec<Pedido>, String> {
    let escrito;
    let bruto = match &argumentos["itens"] {
        Value::Null => return Ok(Vec::new()),
        Value::String(texto) => {
            escrito = serde_json::from_str::<Value>(texto).map_err(|_| "`itens` tem de ser uma lista de objetos.".to_string())?;
            &escrito
        }
        outro => outro,
    };
    let itens: Vec<&Value> = match bruto {
        Value::Array(itens) => itens.iter().collect(),
        Value::Object(_) => vec![bruto],
        _ => return Err("`itens` tem de ser uma lista de objetos.".into()),
    };
    Ok(itens
        .into_iter()
        .map(|i| {
            let campo = |chave: &str| match &i[chave] {
                Value::String(t) => t.trim().to_string(),
                Value::Null => String::new(),
                outro => outro.to_string(),
            };
            Pedido {
                n: i["n"].as_u64().map(|n| n as usize).or_else(|| campo("n").parse().ok()),
                texto: campo("texto"),
                pronto_quando: campo("pronto_quando"),
                estado: campo("estado").to_lowercase().replace([' ', '-'], "_").replace("você", "voce"),
                prova: campo("prova"),
                comando: campo("comando"),
                arquivo: campo("arquivo"),
            }
        })
        .collect())
}

/// O que a ferramenta fez com a lista.
#[derive(Debug, Default, PartialEq)]
pub struct Feito {
    pub mudou: bool,
    /// O que não passou, com o porquê, para o agente consertar.
    pub recusas: Vec<String>,
    /// O que passou com ressalva.
    pub avisos: Vec<String>,
}

/// Aplica os pedidos do agente. `do_usuario`: só você falou neste turno; só aí o combinado de um
/// item que já existe muda (o texto, o critério, tirar da lista). No meio do trabalho, quem faz não
/// afrouxa o que tem de entregar.
pub fn aplicar(lista: &mut AteTerminar, pedidos: &[Pedido], do_usuario: bool, conversa: &[Item], pasta: &Path, agora: u64) -> Feito {
    let mut feito = Feito::default();
    let mut a_tirar: Vec<usize> = Vec::new();
    for pedido in pedidos {
        let ix = match pedido.n {
            Some(n) if n >= 1 && n <= lista.itens.len() => n - 1,
            Some(n) => {
                feito.recusas.push(format!("Não há item {n}: a lista vai até {}.", lista.itens.len()));
                continue;
            }
            // Sem número: o mesmo texto é o mesmo item (a lista mandada de novo não duplica).
            None => match lista.itens.iter().position(|i| mesmo_texto(&i.texto, &pedido.texto)) {
                Some(ix) if !pedido.texto.is_empty() => ix,
                _ if pedido.texto.is_empty() => {
                    feito.recusas.push("Item sem `texto` e sem `n`: diga o que entregar, ou o número do item a mudar.".into());
                    continue;
                }
                _ if lista.itens.len() >= MAX_ITENS => {
                    feito.recusas.push(format!("A lista já tem {MAX_ITENS} itens: junte os que são a mesma entrega."));
                    continue;
                }
                _ => {
                    lista.itens.push(ItemDaLista { pronto_quando: uma_linha(&pedido.pronto_quando, MAX_TEXTO), ..ItemDaLista::novo(&pedido.texto) });
                    feito.mudou = true;
                    lista.itens.len() - 1
                }
            },
        };
        let n = ix + 1;
        let item = &mut lista.itens[ix];
        let muda_texto = pedido.n.is_some() && !pedido.texto.is_empty() && !mesmo_texto(&item.texto, &pedido.texto);
        let muda_criterio =
            !pedido.pronto_quando.is_empty() && !item.pronto_quando.is_empty() && !mesmo_texto(&item.pronto_quando, &pedido.pronto_quando);
        let tira = matches!(pedido.estado.as_str(), "tirar" | "remover" | "fora");
        if (muda_texto || muda_criterio || tira) && (item.do_contrato || !do_usuario) {
            feito.recusas.push(format!(
                "Item {n}: o combinado só muda quando o usuário pede. Se ele não faz mais sentido, marque com_voce e explique."
            ));
            continue;
        }
        if tira {
            a_tirar.push(ix);
            feito.mudou = true;
            continue;
        }
        if muda_texto {
            item.texto = uma_linha(&pedido.texto, MAX_TEXTO);
            feito.mudou = true;
        }
        if !pedido.pronto_quando.is_empty() && !mesmo_texto(&item.pronto_quando, &pedido.pronto_quando) {
            item.pronto_quando = uma_linha(&pedido.pronto_quando, MAX_TEXTO);
            feito.mudou = true;
        }
        match pedido.estado.as_str() {
            "" => {}
            "falta" | "aberto" | "fazendo" => {
                if !item.aberto() {
                    (item.estado, item.conferido, item.em) = (Estado::Falta, false, 0);
                    feito.mudou = true;
                }
            }
            "feito" | "pronto" | "ok" => match conferir_prova(pedido, conversa, pasta) {
                Ok(aviso) => {
                    // Marcado de novo sem mudar nada não desfaz a conferência nem conta como avanço.
                    let prova = uma_linha(&prova_escrita(pedido), MAX_TEXTO);
                    if item.estado != Estado::Feito || item.prova != prova {
                        *item = ItemDaLista {
                            estado: Estado::Feito,
                            prova,
                            comando: uma_linha(&pedido.comando, MAX_TEXTO),
                            conferido: false,
                            em: agora,
                            ..item.clone()
                        };
                        feito.mudou = true;
                    }
                    feito.avisos.extend(aviso.map(|a| format!("Item {n}: {a}")));
                }
                Err(motivo) => feito.recusas.push(format!("Item {n} continua aberto: {motivo}")),
            },
            "com_voce" | "com_o_usuario" => {
                if pedido.prova.chars().count() < 10 {
                    feito.recusas.push(format!("Item {n}: em `prova`, diga o que ele precisa fazer e onde."));
                } else if item.estado != Estado::ComVoce || item.prova != uma_linha(&pedido.prova, MAX_TEXTO) {
                    *item = ItemDaLista { estado: Estado::ComVoce, prova: uma_linha(&pedido.prova, MAX_TEXTO), em: agora, ..item.clone() };
                    feito.mudou = true;
                }
            }
            outro => feito.recusas.push(format!("Item {n}: o estado \"{outro}\" não existe; use falta, feito ou com_voce.")),
        }
    }
    a_tirar.sort_unstable();
    a_tirar.dedup();
    for ix in a_tirar.into_iter().rev() {
        lista.itens.remove(ix);
    }
    if feito.mudou {
        lista.mexida = true;
        // Item aberto numa lista que tinha fechado: ela volta a valer.
        if lista.abertos() > 0 {
            lista.fechou_em = 0;
        }
    }
    feito
}

fn prova_escrita(pedido: &Pedido) -> String {
    match (pedido.prova.is_empty(), pedido.arquivo.is_empty()) {
        (false, _) => pedido.prova.clone(),
        (true, false) => pedido.arquivo.clone(),
        (true, true) => pedido.comando.clone(),
    }
}

fn mesmo_texto(a: &str, b: &str) -> bool {
    let limpo = |t: &str| crate::ui::acentos_normalizados(&uma_linha(t, MAX_TEXTO)).trim_end_matches(['.', '…']).to_string();
    limpo(a) == limpo(b)
}

/// A prova vale? O comando citado tem de ter rodado nesta conversa e passado; o arquivo citado tem
/// de existir. Sem comando nem arquivo, a prova escrita passa, e quem a julga é o outro agente.
/// Devolve a ressalva, quando há.
pub fn conferir_prova(pedido: &Pedido, conversa: &[Item], pasta: &Path) -> Result<Option<String>, String> {
    if !pedido.arquivo.is_empty() {
        let caminho = no_disco(&pedido.arquivo, pasta);
        match std::fs::metadata(&caminho) {
            Err(_) => return Err(format!("o arquivo {} não existe.", caminho.display())),
            Ok(m) if m.is_file() && m.len() == 0 => return Err(format!("o arquivo {} está vazio.", caminho.display())),
            Ok(_) => {}
        }
    }
    if !pedido.comando.is_empty() {
        return conferir_comando(&pedido.comando, conversa);
    }
    if pedido.arquivo.is_empty() && pedido.prova.chars().count() < 10 {
        return Err("falta a prova: um `comando` que você rodou e passou, um `arquivo` que existe ou, sem os dois, em `prova` o que \
                    qualquer um pode conferir."
            .into());
    }
    Ok(None)
}

fn no_disco(caminho: &str, pasta: &Path) -> PathBuf {
    match (caminho.strip_prefix("~/"), dirs::home_dir()) {
        (Some(resto), Some(casa)) => casa.join(resto),
        _ => pasta.join(caminho),
    }
}

/// O comando inteiro que uma chamada rodou (`None`: não é um comando).
pub fn comando_da_chamada(item: &Item) -> Option<&str> {
    let Item::Ferramenta { nome, resumo, detalhe, .. } = item else {
        return None;
    };
    if nome != "Bash" {
        return None;
    }
    detalhe.as_deref().and_then(|d| d.strip_prefix("$ ")).or_else(|| resumo.strip_prefix("Bash · "))
}

/// Onde o comando citado rodou pela última vez: o que rodou é ele, ou o contém (`cd x && ele | tail`).
pub fn onde_rodou(comando: &str, conversa: &[Item]) -> Option<usize> {
    let limpo = |c: &str| c.split_whitespace().collect::<Vec<_>>().join(" ");
    let citado = limpo(comando);
    if citado.is_empty() {
        return None;
    }
    conversa.iter().rposition(|i| {
        comando_da_chamada(i).map(limpo).is_some_and(|rodou| rodou == citado || (citado.chars().count() >= 4 && rodou.contains(&citado)))
    })
}

/// O resultado de um comando que foi para o segundo plano: ele não diz se deu certo.
fn foi_para_o_fundo(resultado: &str) -> bool {
    resultado.trim_start().starts_with("Command running in background")
}

fn conferir_comando(comando: &str, conversa: &[Item]) -> Result<Option<String>, String> {
    let Some(ix) = onde_rodou(comando, conversa) else {
        let ultimos: Vec<String> =
            conversa.iter().rev().filter_map(comando_da_chamada).take(3).map(|c| format!("`{}`", uma_linha(c, 120))).collect();
        let quais = if ultimos.is_empty() { String::new() } else { format!(" Os últimos que rodaram: {}.", ultimos.join(", ")) };
        return Err(format!(
            "não achei esse comando nesta conversa (o que um subagente rodou não conta). Rode-o você e marque de novo.{quais}"
        ));
    };
    let Item::Ferramenta { resultado, erro, .. } = &conversa[ix] else {
        return Err("não achei esse comando nesta conversa.".into());
    };
    match resultado {
        None => return Err("esse comando ainda não terminou.".into()),
        Some(r) if foi_para_o_fundo(r) => return Err("esse comando foi para o segundo plano: espere ele terminar e rode de novo.".into()),
        Some(_) if *erro => return Err("na última vez que esse comando rodou, ele falhou.".into()),
        Some(_) => {}
    }
    let editou_depois = conversa[ix + 1..].iter().any(|i| {
        matches!(i, Item::Ferramenta { nome, erro: false, resultado: Some(_), .. }
            if matches!(nome.as_str(), "Edit" | "Write" | "MultiEdit" | "NotebookEdit"))
    });
    Ok(editou_depois.then(|| "aceito, mas houve edição de arquivo depois desse comando; se ela mexe no que ele prova, rode de novo.".into()))
}

/// O que a ferramenta devolve ao agente.
pub fn resposta_da_ferramenta(lista: &AteTerminar, feito: &Feito) -> String {
    let mut texto = String::new();
    for linha in feito.recusas.iter().chain(&feito.avisos) {
        texto.push_str(linha);
        texto.push('\n');
    }
    if !texto.is_empty() {
        texto.push('\n');
    }
    texto.push_str(&lista.para_o_agente());
    texto
}

// ---------- o fim de cada resposta ----------

/// O que o motor sabe do turno que acabou.
#[derive(Clone, Copy, Debug, Default)]
pub struct Fim {
    pub erro: bool,
    /// O erro é de login: tentar de novo não adianta.
    pub sem_login: bool,
    /// O erro é o limite do plano, e volta neste instante.
    pub plano_volta_em: Option<u64>,
    /// A resposta usou alguma ferramenta, fora a da lista.
    pub trabalhou: bool,
    /// Há frentes dela trabalhando: quem a acorda é o resultado delas.
    pub esperando_frentes: bool,
    /// Outra conversa ainda trabalha no que esta pediu a ela.
    pub esperando_resposta: bool,
    /// Há outro agente à mão para conferir.
    pub tem_quem_confira: bool,
}

/// O que fazer com a conversa.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Passo {
    /// Nada a ver com a lista: o fim de sempre.
    Nada,
    /// Ela espera as frentes: sem "Terminou" e sem continuar.
    Esperar,
    PedirLista,
    Continuar,
    Conferir,
    Fechou,
    /// Volta neste instante (segundos Unix).
    VoltarEm(u64),
    /// Tenta de novo daqui a tantos segundos.
    TentarEm(u64),
    Parar(Motivo),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motivo {
    SemLogin,
    Erros,
    /// A resposta não cabe no limite do plano.
    Plano,
    SemLista,
    SemAvancar,
    MuitasRespostas,
    /// A conferência seguiu achando falta depois de `MAX_CONFERENCIAS`.
    Conferencias,
}

impl Motivo {
    pub fn texto(self) -> String {
        match self {
            Motivo::SemLogin => "a conta pede login de novo".into(),
            Motivo::Erros => format!("o erro se repetiu {} vezes", ESPERAS.len()),
            Motivo::Plano => "o limite do plano cortou a mesma resposta vezes demais".into(),
            Motivo::SemLista => "a lista do que falta não foi escrita".into(),
            Motivo::SemAvancar => "as últimas respostas não avançaram".into(),
            Motivo::MuitasRespostas => format!("já foram {MAX_RESPOSTAS} respostas sem você"),
            Motivo::Conferencias => format!("a conferência ainda acha falta depois de {MAX_CONFERENCIAS} rodadas"),
        }
    }
}

/// Decide o que a conversa faz no fim de uma resposta e atualiza as contas.
pub fn decidir(lista: &mut AteTerminar, fim: &Fim) -> Passo {
    let mexida = std::mem::take(&mut lista.mexida);
    if !lista.segue() {
        return Passo::Nada;
    }
    let passo = proximo_passo(lista, fim, mexida);
    if let Passo::Parar(motivo) = passo {
        lista.parou = motivo.texto();
    }
    passo
}

fn proximo_passo(lista: &mut AteTerminar, fim: &Fim, mexida: bool) -> Passo {
    if fim.erro {
        if fim.sem_login {
            return Passo::Parar(Motivo::SemLogin);
        }
        // O limite do plano não é defeito: espera o quanto for. Só não repete para sempre a resposta
        // que não cabe nele.
        if let Some(quando) = fim.plano_volta_em {
            return if ainda_cabe(&mut lista.plano, fim.trabalhou) { Passo::VoltarEm(quando) } else { Passo::Parar(Motivo::Plano) };
        }
        let Some(espera) = ESPERAS.get(lista.erros as usize) else {
            return Passo::Parar(Motivo::Erros);
        };
        lista.erros += 1;
        return Passo::TentarEm(*espera);
    }
    (lista.erros, lista.plano) = (0, 0);
    if fim.esperando_frentes {
        return Passo::Esperar;
    }
    if lista.itens.is_empty() {
        if lista.sem_lista >= MAX_SEM_LISTA {
            return Passo::Parar(Motivo::SemLista);
        }
        lista.sem_lista += 1;
        return Passo::PedirLista;
    }
    if lista.abertos() == 0 {
        return if lista.por_conferir() > 0 && fim.tem_quem_confira { Passo::Conferir } else { Passo::Fechou };
    }
    // Só falou, e quem ela espera ainda trabalha: não é falta de avanço, e continuar não adianta.
    if fim.esperando_resposta && !mexida && !fim.trabalhou {
        return Passo::Esperar;
    }
    if mexida {
        (lista.parada, lista.sem_fechar) = (0, 0);
    } else {
        lista.sem_fechar += 1;
        lista.parada = if fim.trabalhou { 0 } else { lista.parada + 1 };
    }
    if lista.parada >= MAX_PARADA || lista.sem_fechar >= MAX_SEM_FECHAR {
        return Passo::Parar(Motivo::SemAvancar);
    }
    if lista.respostas >= MAX_RESPOSTAS {
        return Passo::Parar(Motivo::MuitasRespostas);
    }
    lista.respostas += 1;
    Passo::Continuar
}

/// Conta mais um corte pelo limite do plano e diz se ainda vale esperar por ele.
pub fn ainda_cabe(plano: &mut u32, trabalhou: bool) -> bool {
    *plano += if trabalhou { CORTADA_TRABALHANDO } else { 1 };
    *plano < MAX_DO_PLANO
}

/// O aviso que abre outra tentativa da mesma mensagem, depois de um erro.
pub const DE_NOVO: &str = "Tentando de novo.";

/// A resposta usou ferramenta desde a mensagem que a abriu, ou desde que foi tentada de novo.
pub fn trabalhou(conversa: &[Item]) -> bool {
    conversa
        .iter()
        .rev()
        .take_while(|i| match i {
            Item::Usuario { .. } | Item::Entrega { .. } => false,
            Item::Aviso { texto, .. } => texto != DE_NOVO,
            _ => true,
        })
        .any(|i| matches!(i, Item::Ferramenta { nome, erro: false, resultado: Some(_), .. } if !nome.ends_with(FERRAMENTA)))
}

// ---------- os textos ----------

/// O que entra no prompt de sistema da conversa com a lista ligada. Não leva a lista: ela muda a
/// cada passo, e trocar o prompt de sistema perderia o que o agente guarda com desconto.
pub const PROMPT: &str = "\
# Até terminar
O usuário ligou \"Até terminar\" nesta conversa: ele saiu e quer tudo pronto quando voltar. Enquanto a lista (ferramenta \
lista_ate_terminar) tiver item aberto, o Vitral manda você continuar ao fim de cada resposta.
- Lista vazia: comece por ela. Um item por entrega do pedido, cada um com `pronto_quando`, um jeito de conferir que não dependa da \
sua opinião.
- Marque feito só com prova: o comando que você rodou e passou, ou o arquivo que existe. O Vitral confere na hora, e outro agente \
confere no fim.
- Não pergunte nada: não há ninguém na tela. Decida pelo que é mais fácil de desfazer e conte no fim o que decidiu.
- O que só ele pode fazer (senha, pagamento, publicar, apagar dado dele, uma escolha cara de desfazer) vira com_voce, com o que \
ele precisa fazer e onde. Pedido de permissão recusado é isso: não contorne.
- Espere cada comando terminar: o que ficar em segundo plano morre no fim da resposta.
- O mesmo caminho falhou duas vezes: troque de caminho. Sem saída, com_voce, dizendo o que tentou.
- Com tudo fechado, responda em poucas linhas o que ficou pronto e o que ficou com ele.";

/// O começo do que o Vitral põe na conversa quando a manda seguir: por ele, a tela mostra uma linha
/// discreta em vez de uma mensagem.
const LINHA: &str = "Até terminar: ";

/// A entrega é o Vitral mandando a conversa seguir pela lista.
pub fn e_da_lista(de: &str, texto: &str) -> bool {
    de == "Vitral" && texto.starts_with(LINHA)
}

/// A linha que aparece na conversa quando o Vitral a manda seguir, e o que vai só ao agente.
pub fn pedido_de_continuar(lista: &AteTerminar) -> (String, String) {
    let abertos = lista.abertos();
    let linha = format!("{LINHA}{} {abertos} de {}", if abertos == 1 { "falta" } else { "faltam" }, lista.total());
    let mut extra = String::from("Itens abertos:");
    for (n, item) in lista.itens.iter().enumerate().filter(|(_, i)| i.aberto()) {
        extra.push_str(&format!("\n{}. {}", n + 1, linha_do_item(item)));
    }
    extra.push_str(
        "\n\nContinue até fechar todos, sem perguntar nada. Feito se marca com lista_ate_terminar e a prova; o que só o usuário pode \
         fazer vira com_voce.",
    );
    if lista.sem_fechar >= MAX_SEM_FECHAR / 2 || lista.parada > 0 {
        extra.push_str(
            " As últimas respostas não fecharam item nenhum: escolha um só, leve-o até a prova ou marque com_voce dizendo o que tentou.",
        );
    }
    (linha, extra)
}

/// O mesmo, quando a lista ainda não existe.
pub fn pedido_da_lista() -> (String, String) {
    (
        format!("{LINHA}falta escrever a lista"),
        "Use lista_ate_terminar: um item por entrega do que o usuário pediu nesta conversa, cada um com `pronto_quando` (um jeito de \
         conferir que não dependa da sua opinião). O que já está pronto entra como feito, com a prova. Depois siga com os abertos."
            .into(),
    )
}

/// Quanto do resultado de um comando vai para quem confere.
const PROVA_DO_COMANDO: usize = 1_500;

/// O pedido a quem confere: o combinado, a prova e o que os comandos devolveram de verdade.
pub fn pedido_de_conferencia(lista: &AteTerminar, conversa: &[Item], quem_fez: &str) -> String {
    let mut pedido = format!(
        "[Vitral] Conferência. O {quem_fez} diz que fechou os itens abaixo; confira um por um, nos arquivos da pasta e no que está \
         acima, sem acreditar no que ele conta. Você só lê: não mude nada nem conserte. Um item passa quando o que está no disco e na \
         saída dos comandos cumpre o `pronto quando` dele (sem ele, o próprio texto do item). Falta também quando a prova não prova: \
         um teste que não cobre o pedido, um teste afrouxado para passar, um resultado escrito à mão, uma parte do pedido que sumiu."
    );
    for (n, item) in lista.itens.iter().enumerate().filter(|(_, i)| i.estado == Estado::Feito && !i.conferido) {
        pedido.push_str(&format!("\n\n{}. {}", n + 1, linha_do_item(item)));
        if let Some(saida) = saida_do_comando(&item.comando, conversa) {
            pedido.push_str(&format!("\nO que `{}` devolveu:\n{saida}", uma_linha(&item.comando, 160)));
        }
    }
    pedido.push_str(
        "\n\nResponda só com uma linha por item, nesta forma:\n1: ok\n2: falta, o que falta ou está errado, com o arquivo e a linha",
    );
    pedido
}

/// O fim do que o comando devolveu na última vez (é onde fica o resultado de um teste).
fn saida_do_comando(comando: &str, conversa: &[Item]) -> Option<String> {
    let Item::Ferramenta { resultado: Some(saida), .. } = conversa.get(onde_rodou(comando, conversa)?)? else {
        return None;
    };
    let saida = saida.trim();
    let sobra = saida.chars().count().saturating_sub(PROVA_DO_COMANDO);
    let fim: String = saida.chars().skip(sobra).collect();
    Some(if sobra > 0 { format!("…{fim}") } else { fim })
}

/// O que quem confere disse de cada item: o número e, quando falta, o motivo. Tolera marcador de
/// lista, negrito e "Item 2"; linha sem número é conversa e fica de fora.
pub fn ler_veredito(texto: &str) -> Vec<(usize, Option<String>)> {
    let mut vistos: Vec<(usize, Option<String>)> = Vec::new();
    for linha in texto.lines() {
        let limpa = linha.trim().trim_start_matches(['-', '*', '#', '>', '|', ' ', '`']);
        let limpa = limpa.strip_prefix("Item ").or_else(|| limpa.strip_prefix("item ")).unwrap_or(limpa);
        let digitos = limpa.bytes().take_while(u8::is_ascii_digit).count();
        let Some(n) = limpa.get(..digitos).and_then(|d| d.parse::<usize>().ok()) else {
            continue;
        };
        let separadores = [':', '.', ')', '-', '*', '|', '`', ' ', '–', '—'];
        let resto = limpa[digitos..].trim_start_matches(separadores);
        let dito = crate::ui::acentos_normalizados(resto);
        let passou = ["ok", "sim", "passa", "passou", "pronto", "feito", "confere", "conferido"].iter().any(|p| {
            dito.strip_prefix(p).is_some_and(|depois| !depois.chars().next().is_some_and(char::is_alphanumeric))
        });
        let falta = ["falta", "nao", "falhou", "errado", "incompleto"].iter().any(|p| dito.starts_with(p));
        if vistos.iter().any(|(visto, _)| *visto == n) || !(passou || falta) {
            continue;
        }
        // "falta, o botão…" fica "o botão…"; "não passa no celular" fica inteiro.
        let sem_a_palavra = resto.trim_start_matches(char::is_alphabetic).trim_start_matches([',', ':', '-', '–', '—', '.', '*', ' ']);
        let motivo = if dito.starts_with("nao") || sem_a_palavra.is_empty() { resto } else { sem_a_palavra };
        vistos.push((n, (!passou).then(|| uma_linha(motivo.trim_matches(['*', '`', '|', ' ']), MAX_TEXTO))));
    }
    vistos
}

/// O que uma conferência mudou na lista. Tudo em zero: ela não deu veredito nenhum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Conferencia {
    pub passaram: usize,
    /// Voltaram a faltar.
    pub voltaram: usize,
}

/// Leva o veredito à lista. O item de que ele não falou fica como estava, à espera de quem o confira.
pub fn aplicar_veredito(lista: &mut AteTerminar, texto: &str) -> Conferencia {
    let mut feita = Conferencia::default();
    for (n, motivo) in ler_veredito(texto) {
        let Some(item) = n.checked_sub(1).and_then(|ix| lista.itens.get_mut(ix)).filter(|i| i.estado == Estado::Feito && !i.conferido) else {
            continue;
        };
        match motivo {
            None => {
                item.conferido = true;
                item.motivo.clear();
                feita.passaram += 1;
            }
            Some(motivo) => {
                (item.estado, item.motivo, item.em) = (Estado::Falta, motivo, 0);
                feita.voltaram += 1;
            }
        }
    }
    feita
}

#[cfg(test)]
mod testes {
    use super::*;

    fn comando(cmd: &str, resultado: Option<&str>, erro: bool) -> Item {
        Item::Ferramenta {
            id: "t".into(),
            nome: "Bash".into(),
            resumo: "Bash · Roda os testes".into(),
            resultado: resultado.map(str::to_string),
            erro,
            em: 1,
            detalhe: Some(format!("$ {cmd}")),
            arquivo: None,
            sub: None,
            mudanca: None,
            imagens: Vec::new(),
            durou: 0,
        }
    }

    fn edicao() -> Item {
        let Item::Ferramenta { id, resultado, erro, em, sub, mudanca, imagens, durou, .. } = comando("x", Some("ok"), false) else {
            unreachable!()
        };
        Item::Ferramenta { nome: "Edit".into(), resumo: "Edit · a.rs".into(), detalhe: None, arquivo: Some("a.rs".into()), id, resultado, erro, em, sub, mudanca, imagens, durou }
    }

    fn usuario(texto: &str) -> Item {
        Item::Usuario { texto: texto.into(), anexos: Vec::new(), ultrathink: false, ultracode: false, em: 0, marca: None }
    }

    fn com_itens(n: usize) -> AteTerminar {
        AteTerminar { itens: (1..=n).map(|i| ItemDaLista::novo(&format!("item {i}"))).collect(), ..AteTerminar::nova(1) }
    }

    fn feito(n: usize, prova: &str) -> Pedido {
        Pedido { n: Some(n), estado: "feito".into(), prova: prova.into(), ..Pedido::default() }
    }

    fn pasta() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    }

    const CALADO: Fim = Fim {
        erro: false, sem_login: false, plano_volta_em: None, trabalhou: false, esperando_frentes: false, esperando_resposta: false, tem_quem_confira: false,
    };
    const TRABALHOU: Fim = Fim { trabalhou: true, ..CALADO };

    #[test]
    fn a_ferramenta_le_o_que_os_agentes_mandam() {
        let lista = ler_pedidos(&serde_json::json!({ "itens": [{ "n": "2", "estado": "Com Você", "prova": "x" }, { "texto": " a " }] })).unwrap();
        assert_eq!((lista[0].n, lista[0].estado.as_str()), (Some(2), "com_voce"));
        assert_eq!((lista[1].n, lista[1].texto.as_str()), (None, "a"));
        let escrita = ler_pedidos(&serde_json::json!({ "itens": "[{\"texto\":\"b\"}]" })).unwrap();
        assert_eq!(escrita[0].texto, "b");
        assert_eq!(ler_pedidos(&serde_json::json!({ "itens": { "texto": "c" } })).unwrap().len(), 1);
        assert_eq!(ler_pedidos(&serde_json::json!({})), Ok(Vec::new()), "sem itens é só ler a lista");
        assert!(ler_pedidos(&serde_json::json!({ "itens": 3 })).is_err());
    }

    /// O coração do modo: feito só com comando que rodou aqui e passou, ou arquivo que existe.
    #[test]
    fn feito_so_com_prova_que_o_vitral_confere() {
        let conversa = [usuario("faz"), comando("cd app && cargo test --locked 2>&1 | tail -5", Some("ok. 12 passed"), false), comando("npm run build", Some("erro"), true)];
        let mut lista = com_itens(3);
        let prova = |n, cmd: &str| Pedido { comando: cmd.into(), ..feito(n, "") };
        let f = aplicar(&mut lista, &[prova(1, "cargo test --locked")], false, &conversa, &pasta(), 9);
        assert!(f.mudou && f.recusas.is_empty() && f.avisos.is_empty(), "{f:?}");
        assert_eq!((lista.itens[0].estado, lista.itens[0].em), (Estado::Feito, 9));
        let f = aplicar(&mut lista, &[prova(2, "npm run build")], false, &conversa, &pasta(), 9);
        assert!(!f.mudou && f.recusas[0].contains("falhou"), "{f:?}");
        let f = aplicar(&mut lista, &[prova(2, "pytest")], false, &conversa, &pasta(), 9);
        assert!(f.recusas[0].contains("não achei") && f.recusas[0].contains("npm run build"), "{f:?}");
        let f = aplicar(&mut lista, &[feito(2, "")], false, &conversa, &pasta(), 9);
        assert!(f.recusas[0].contains("falta a prova"), "{f:?}");
        let arquivo = |a: &str| Pedido { arquivo: a.into(), ..feito(3, "") };
        assert!(!aplicar(&mut lista, &[arquivo("nao/existe.md")], false, &conversa, &pasta(), 9).mudou);
        assert!(aplicar(&mut lista, &[arquivo("Cargo.toml")], false, &conversa, &pasta(), 9).mudou);
        assert_eq!(lista.itens[2].prova, "Cargo.toml");
        assert_eq!(lista.placar(), "2 de 3");
    }

    #[test]
    fn o_comando_que_nao_terminou_ou_foi_para_o_fundo_nao_prova() {
        let so = |i: Item| conferir_comando("cargo test", &[i]);
        assert!(so(comando("cargo test", None, false)).unwrap_err().contains("ainda não terminou"));
        assert!(so(comando("cargo test", Some("Command running in background with ID: b1"), false)).unwrap_err().contains("segundo plano"));
        // A última vez é a que vale, para os dois lados.
        let caiu = [comando("cargo test", Some("ok"), false), comando("cargo test", Some("FAILED"), true)];
        assert!(conferir_comando("cargo test", &caiu).is_err());
        let subiu = [comando("cargo test", Some("FAILED"), true), comando("cargo test", Some("ok"), false)];
        assert_eq!(conferir_comando("cargo  test", &subiu), Ok(None));
        // Edição depois da prova: passa, com a ressalva.
        let editou = [comando("cargo test", Some("ok"), false), edicao()];
        assert!(conferir_comando("cargo test", &editou).unwrap().unwrap().contains("edição"));
    }

    #[test]
    fn o_combinado_nao_afrouxa_no_meio_do_trabalho() {
        let mut lista = com_itens(2);
        lista.itens[0].pronto_quando = "o teste passa".into();
        let afrouxa = Pedido { n: Some(1), pronto_quando: "parece certo".into(), ..Pedido::default() };
        let f = aplicar(&mut lista, std::slice::from_ref(&afrouxa), false, &[], &pasta(), 1);
        assert!(!f.mudou && f.recusas[0].contains("combinado"), "{f:?}");
        assert!(aplicar(&mut lista, &[afrouxa], true, &[], &pasta(), 1).mudou, "quando você pede, muda");
        let tira = Pedido { n: Some(2), estado: "tirar".into(), ..Pedido::default() };
        assert!(!aplicar(&mut lista, std::slice::from_ref(&tira), false, &[], &pasta(), 1).mudou);
        assert!(aplicar(&mut lista, std::slice::from_ref(&tira), true, &[], &pasta(), 1).mudou);
        assert_eq!(lista.total(), 1);
        // O contrato de uma frente não muda nem no turno que você abre.
        let mut frente = AteTerminar::do_contrato(&["a página responde".into(), "  ".into()], 1);
        assert_eq!(frente.total(), 1);
        assert!(!aplicar(&mut frente, &[Pedido { n: Some(1), ..tira }], true, &[], &pasta(), 1).mudou);
        // O critério que faltava pode entrar.
        assert!(aplicar(&mut frente, &[Pedido { n: Some(1), pronto_quando: "curl devolve 200".into(), ..Pedido::default() }], false, &[], &pasta(), 1).mudou);
    }

    #[test]
    fn a_lista_mandada_de_novo_nao_duplica() {
        let mut lista = AteTerminar::nova(1);
        let novo = |t: &str| Pedido { texto: t.into(), ..Pedido::default() };
        aplicar(&mut lista, &[novo("Página de venda"), novo("Testes")], true, &[], &pasta(), 1);
        let f = aplicar(&mut lista, &[novo("pagina de venda."), novo("Testes")], false, &[], &pasta(), 1);
        assert_eq!((lista.total(), f.mudou), (2, false));
        assert!(!aplicar(&mut lista, &[Pedido { n: Some(9), estado: "feito".into(), ..Pedido::default() }], false, &[], &pasta(), 1).recusas.is_empty());
    }

    #[test]
    fn com_voce_fecha_o_item_e_diz_o_que_falta() {
        let mut lista = com_itens(2);
        let seu = |prova: &str| Pedido { n: Some(2), estado: "com_voce".into(), prova: prova.into(), ..Pedido::default() };
        assert!(!aplicar(&mut lista, &[seu("")], false, &[], &pasta(), 1).mudou);
        assert!(aplicar(&mut lista, &[seu("Entrar na conta do Asaas e aprovar")], false, &[], &pasta(), 1).mudou);
        assert_eq!(lista.placar(), "1 de 2 (1 com você)");
        assert!(lista.para_o_agente().contains("[com o usuário] item 2 | falta dele: Entrar"));
    }

    #[test]
    fn segue_enquanto_ha_item_aberto_e_fecha_quando_acaba() {
        let mut lista = com_itens(2);
        assert_eq!(decidir(&mut lista, &TRABALHOU), Passo::Continuar);
        assert_eq!(pedido_de_continuar(&lista).0, "Até terminar: faltam 2 de 2");
        aplicar(&mut lista, &[feito(1, "a página abre em /venda")], false, &[], &pasta(), 1);
        assert_eq!(decidir(&mut lista, &CALADO), Passo::Continuar, "mexer na lista é avançar");
        assert_eq!(pedido_de_continuar(&lista).0, "Até terminar: falta 1 de 2");
        assert!(e_da_lista("Vitral", &pedido_de_continuar(&lista).0) && e_da_lista("Vitral", &pedido_da_lista().0));
        assert!(!e_da_lista("chat a1 \"Loja\"", "Até terminar: faltam 2 de 2"));
        aplicar(&mut lista, &[feito(2, "o arquivo está no lugar")], false, &[], &pasta(), 1);
        assert_eq!(decidir(&mut lista, &Fim { tem_quem_confira: true, ..TRABALHOU }), Passo::Conferir);
        assert_eq!(decidir(&mut lista, &TRABALHOU), Passo::Fechou, "sem outro agente, fecha sem conferir");
    }

    #[test]
    fn para_quando_so_fala_ou_nao_fecha_nada() {
        let mut lista = com_itens(1);
        assert_eq!(decidir(&mut lista, &CALADO), Passo::Continuar);
        assert_eq!(decidir(&mut lista, &CALADO), Passo::Continuar);
        assert_eq!(decidir(&mut lista, &CALADO), Passo::Parar(Motivo::SemAvancar));
        assert_eq!(decidir(&mut lista, &CALADO), Passo::Nada, "parada, não segue mais sozinha");
        lista.voce_voltou();
        let passos: Vec<Passo> = (0..MAX_SEM_FECHAR).map(|_| decidir(&mut lista, &TRABALHOU)).collect();
        assert_eq!(passos.last(), Some(&Passo::Parar(Motivo::SemAvancar)));
        assert!(passos[..passos.len() - 1].iter().all(|p| *p == Passo::Continuar));
    }

    #[test]
    fn a_lista_que_nao_aparece_e_pedida_duas_vezes() {
        let mut lista = AteTerminar::nova(1);
        assert_eq!(decidir(&mut lista, &TRABALHOU), Passo::PedirLista);
        assert_eq!(decidir(&mut lista, &TRABALHOU), Passo::PedirLista);
        assert_eq!(decidir(&mut lista, &TRABALHOU), Passo::Parar(Motivo::SemLista));
    }

    #[test]
    fn o_erro_espera_cada_vez_mais_e_o_plano_espera_a_hora() {
        let erro = Fim { erro: true, ..CALADO };
        let mut lista = com_itens(1);
        for espera in ESPERAS {
            assert_eq!(decidir(&mut lista, &erro), Passo::TentarEm(espera));
        }
        assert_eq!(decidir(&mut lista, &erro), Passo::Parar(Motivo::Erros));
        let mut lista = com_itens(1);
        for _ in 0..20 {
            assert_eq!(decidir(&mut lista, &Fim { plano_volta_em: Some(99), ..erro }), Passo::VoltarEm(99), "o plano não conta como erro");
        }
        assert_eq!(decidir(&mut lista, &Fim { sem_login: true, ..erro }), Passo::Parar(Motivo::SemLogin));
        // A resposta que gasta a janela inteira e não acaba não se repete para sempre.
        let mut lista = com_itens(1);
        let cortada = Fim { plano_volta_em: Some(99), trabalhou: true, ..erro };
        for _ in 0..3 {
            assert_eq!(decidir(&mut lista, &cortada), Passo::VoltarEm(99));
        }
        assert_eq!(decidir(&mut lista, &cortada), Passo::Parar(Motivo::Plano));
        lista.voce_voltou();
        assert_eq!(decidir(&mut lista, &cortada), Passo::VoltarEm(99), "você voltou: a conta recomeça");
        assert_eq!(decidir(&mut lista, &TRABALHOU), Passo::Continuar);
        assert_eq!(lista.plano, 0, "uma resposta inteira zera a conta");
        // Uma resposta boa no meio zera a conta dos erros.
        let mut lista = com_itens(1);
        decidir(&mut lista, &erro);
        decidir(&mut lista, &TRABALHOU);
        assert_eq!(decidir(&mut lista, &erro), Passo::TentarEm(ESPERAS[0]));
    }

    #[test]
    fn pausada_fechada_ou_esperando_frentes_nao_continua() {
        let mut lista = com_itens(1);
        lista.pausada = true;
        assert_eq!(decidir(&mut lista, &TRABALHOU), Passo::Nada);
        lista.voce_voltou();
        for _ in 0..30 {
            assert_eq!(decidir(&mut lista, &Fim { esperando_frentes: true, ..CALADO }), Passo::Esperar);
        }
        assert_eq!(decidir(&mut lista, &TRABALHOU), Passo::Continuar, "esperar as frentes não gasta as contas");
        lista.fechou_em = 5;
        assert_eq!(decidir(&mut lista, &TRABALHOU), Passo::Nada);
        // Um item novo reabre a lista que tinha fechado.
        aplicar(&mut lista, &[Pedido { texto: "mais um".into(), ..Pedido::default() }], true, &[], &pasta(), 6);
        assert!(lista.segue());
    }

    /// Quem perguntou a outra conversa e só tem isso a esperar não é quem não avança.
    #[test]
    fn esperar_a_resposta_de_outra_conversa_nao_e_falta_de_avanco() {
        let mut lista = com_itens(1);
        for _ in 0..20 {
            assert_eq!(decidir(&mut lista, &Fim { esperando_resposta: true, ..CALADO }), Passo::Esperar);
        }
        assert_eq!(decidir(&mut lista, &Fim { esperando_resposta: true, ..TRABALHOU }), Passo::Continuar, "com o que fazer, ela segue");
        assert_eq!(decidir(&mut lista, &CALADO), Passo::Continuar, "a outra acabou: a conta começa agora");
    }

    #[test]
    fn o_pedido_na_tela_espera_menos_depois_de_um_vencer() {
        let mut lista = com_itens(1);
        assert_eq!(lista.espera_do_pedido(false), ESPERA_DO_PEDIDO);
        lista.vencidos = 1;
        assert_eq!(lista.espera_do_pedido(false), ESPERA_SEM_VOCE);
        assert_eq!(lista.espera_do_pedido(true), ESPERA_DO_PEDIDO, "com a conversa à vista, você pode estar lendo");
        lista.voce_voltou();
        assert_eq!(lista.espera_do_pedido(false), ESPERA_DO_PEDIDO);
    }

    #[test]
    fn a_resposta_que_so_mexeu_na_lista_nao_conta_como_trabalho() {
        let Item::Ferramenta { id, resultado, erro, em, sub, mudanca, imagens, durou, .. } = comando("x", Some("ok"), false) else {
            unreachable!()
        };
        let da_lista = Item::Ferramenta {
            nome: "mcp__vitral__lista_ate_terminar".into(), resumo: "lista".into(), detalhe: None, arquivo: None, id, resultado, erro, em, sub, mudanca, imagens, durou,
        };
        assert!(!trabalhou(&[comando("ls", Some("a"), false), usuario("vai"), da_lista.clone()]));
        assert!(trabalhou(&[usuario("vai"), comando("ls", Some("a"), false), da_lista]));
        assert!(!trabalhou(&[usuario("vai"), comando("ls", Some("a"), true)]));
        // Cortada e tentada de novo: vale o que fez a última tentativa.
        let aviso = |texto: &str, erro| Item::Aviso { texto: texto.into(), erro, em: 0 };
        let (caiu, de_novo) = (aviso("O turno terminou com erro: limite", true), aviso(DE_NOVO, false));
        let cortada = [usuario("vai"), comando("ls", Some("a"), false), caiu.clone()];
        assert!(trabalhou(&cortada));
        assert!(!trabalhou(&[cortada.as_slice(), &[de_novo.clone(), caiu.clone()]].concat()), "a segunda nem começou");
        assert!(trabalhou(&[cortada.as_slice(), &[de_novo, comando("ls", Some("a"), false), caiu]].concat()));
    }

    #[test]
    fn a_conferencia_leva_a_saida_de_verdade_e_volta_o_que_falta() {
        let conversa = [comando("cargo test", Some(&format!("{}FIM: 12 passed", "x".repeat(4_000))), false)];
        let mut lista = com_itens(3);
        aplicar(&mut lista, &[Pedido { comando: "cargo test".into(), ..feito(1, "passou") }, feito(2, "a página está no ar")], false, &conversa, &pasta(), 1);
        let pedido = pedido_de_conferencia(&lista, &conversa, "Claude");
        assert!(pedido.contains("O Claude diz que fechou"), "{pedido}");
        assert!(pedido.contains("FIM: 12 passed") && pedido.contains("1. [feito] item 1") && !pedido.contains("item 3"));
        assert!(pedido.len() < 4_000, "a saída vai cortada pelo começo");
        let feita = aplicar_veredito(&mut lista, "Conferi.\n**1**: ok\n- 2: falta, o botão não leva a lugar nenhum (venda.html:40)");
        assert_eq!(feita, Conferencia { passaram: 1, voltaram: 1 });
        assert!(lista.itens[0].conferido);
        assert_eq!((lista.itens[1].estado, lista.itens[1].motivo.as_str()), (Estado::Falta, "o botão não leva a lugar nenhum (venda.html:40)"));
        assert!(pedido_de_continuar(&lista).1.contains("voltou: o botão"));
        // Só o que não foi conferido volta para a rodada seguinte.
        aplicar(&mut lista, &[feito(2, "o botão agora abre a compra")], false, &conversa, &pasta(), 2);
        assert!(!pedido_de_conferencia(&lista, &conversa, "Claude").contains("1. [feito]"));
    }

    #[test]
    fn o_veredito_tolera_o_jeito_de_escrever() {
        assert_eq!(ler_veredito("1: ok\n2) Falta: sem teste\nItem 3 - OK, tudo certo\n4. não passa, quebra no celular"), [
            (1, None),
            (2, Some("sem teste".into())),
            (3, None),
            (4, Some("não passa, quebra no celular".into())),
        ]);
        assert!(ler_veredito("Está tudo certo.\n2026 foi um bom ano").is_empty(), "linha sem veredito é conversa");
        assert!(ler_veredito("1: okapi").is_empty());
        let mut lista = com_itens(1);
        aplicar(&mut lista, &[feito(1, "prova escrita aqui")], false, &[], &pasta(), 1);
        assert_eq!(aplicar_veredito(&mut lista, "não consegui abrir a pasta"), Conferencia::default());
        assert_eq!(lista.itens[0].estado, Estado::Feito);
    }

    /// Quem confere leu um item e esqueceu os outros: a lista não passa por conferida.
    #[test]
    fn o_item_sem_veredito_continua_por_conferir() {
        let mut lista = com_itens(3);
        aplicar(&mut lista, &[feito(1, "prova escrita aqui"), feito(2, "prova escrita aqui"), feito(3, "prova escrita aqui")], false, &[], &pasta(), 1);
        assert_eq!((lista.por_conferir(), lista.conferida()), (3, false));
        assert_eq!(aplicar_veredito(&mut lista, "2: ok"), Conferencia { passaram: 1, voltaram: 0 });
        assert_eq!((lista.por_conferir(), lista.conferida()), (2, false));
        let pedido = pedido_de_conferencia(&lista, &[], "Claude");
        assert!(pedido.contains("1. [feito]") && !pedido.contains("2. [feito]") && pedido.contains("3. [feito]"), "{pedido}");
        aplicar_veredito(&mut lista, "1: ok\n3: ok");
        assert!(lista.conferida());
        assert!(!com_itens(1).conferida(), "sem nada feito, não há o que conferir");
    }

    /// "O item 1 não ficou bom", depois de a lista fechar: ela reabre com as rodadas e as respostas do zero.
    #[test]
    fn a_que_voce_reabre_recomeca_as_contas() {
        let mut lista = com_itens(1);
        aplicar(&mut lista, &[feito(1, "prova escrita aqui")], false, &[], &pasta(), 1);
        (lista.fechou_em, lista.conferencias, lista.respostas) = (9, MAX_CONFERENCIAS - 1, MAX_RESPOSTAS);
        lista.voce_voltou();
        assert!(!lista.ligada(), "falar com a conversa não reabre nada");
        aplicar(&mut lista, &[Pedido { n: Some(1), estado: "falta".into(), ..Pedido::default() }], true, &[], &pasta(), 10);
        assert!(lista.segue());
        assert_eq!((lista.conferencias, lista.respostas), (0, 0));
    }

    /// O estado de uma versão mais nova não derruba a leitura da conversa.
    #[test]
    fn a_lista_grava_e_abre_com_folga() {
        let mut lista = com_itens(2);
        aplicar(&mut lista, &[feito(1, "prova escrita aqui")], false, &[], &pasta(), 7);
        let volta: AteTerminar = serde_json::from_str(&serde_json::to_string(&lista).unwrap()).unwrap();
        assert_eq!(volta, lista);
        let futura: AteTerminar = serde_json::from_str(r#"{"itens":[{"texto":"a","estado":"adiado","novo":1}],"outro":true}"#).unwrap();
        assert_eq!(futura.itens[0].estado, Estado::Falta);
    }
}
