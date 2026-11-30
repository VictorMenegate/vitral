//! O time: os bots, os canais e os fluxos (`time.json`, na pasta de dados). Dono, 27/11/2026:
//! "quero fazer um tipo o OpenBot" (openbot.run, um time de agentes no computador), "faz tudo sem
//! ser o app de celular", "pede permissão com opção". Daqui sai só o que é dado e conta pura; quem
//! cria chat, entrega mensagem e anda com um fluxo é o motor (`motor/bots.rs`).
//!
//! - **Bot:** um agente com nome, instruções, pasta, agente e modelo próprios, e um modelo reserva
//!   para quando o plano bate o limite. Cada bot tem UM chat dele, criado na primeira conversa. Por
//!   padrão pede permissão como qualquer chat; `solto` o deixa rodar sem perguntar.
//! - **Canal:** uma conversa em que você escreve e os bots do canal respondem (os citados com
//!   `@nome`, ou todos). A resposta de cada um volta para o canal.
//! - **Fluxo:** etapas em sequência, cada uma de um bot, que recebe o resultado da anterior. Uma
//!   etapa pode esperar a sua aprovação antes de começar, e o fluxo pode ter hora marcada.
//!
//! Em 13/11/2026 o dono cortou do Vitral o Mestre, as rotinas e os ajudantes por não usar. Isto
//! aqui volta a parte disso por pedido dele; a diferença é que nada roda sozinho sem ele ter
//! montado (nenhum bot nasce de fábrica, nenhum fluxo tem hora sem ele ligar).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::modelo::Agente;

/// O modelo para onde o bot passa quando o plano do agente dele bate o limite.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Reserva {
    #[serde(default)]
    pub agente: Agente,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modelo: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Bot {
    pub id: String,
    pub nome: String,
    /// O que ele é e como trabalha: vai no prompt de sistema do chat dele.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub instrucoes: String,
    /// A pasta em que ele mexe; sem pasta, uma vazia só dele.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pasta: Option<PathBuf>,
    #[serde(default)]
    pub agente: Agente,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modelo: Option<String>,
    /// Os modelos reserva, na ordem em que o bot passa por eles quando o plano bate o limite.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reservas: Vec<Reserva>,
    /// A reserva única das versões até 30/11/2026: ao abrir, vira a primeira de `reservas`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reserva: Option<Reserva>,
    /// Roda sem pedir permissão (dono: "pede permissão com opção"). Desligado, pede como um chat.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub solto: bool,
    /// O chat dele (criado na primeira conversa).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat: Option<String>,
    /// Desde quando ele está na reserva (o plano do agente dele bateu o limite). `None`: no
    /// agente dele.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub na_reserva_desde: Option<u64>,
    /// Quando o plano do agente dele renova, como o provedor informou ao recusar o turno: é a
    /// hora de voltar da reserva. `None`: o provedor não disse, e vale a janela de 5 h.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volta_em: Option<u64>,
    /// Campos de uma versão mais nova: voltam para o arquivo como vieram.
    #[serde(flatten)]
    pub resto: Map<String, Value>,
}

/// Até quantos modelos reserva um bot tem.
pub const RESERVAS_NO_MAXIMO: usize = 4;

impl Bot {
    /// A reserva única das versões de antes passa para a lista. Diz se mudou.
    pub fn acertar_reservas(&mut self) -> bool {
        let Some(antiga) = self.reserva.take() else {
            return false;
        };
        if !self.reservas.contains(&antiga) {
            self.reservas.insert(0, antiga);
        }
        true
    }

    /// Para qual reserva o bot passa quando o plano de onde ele está (`agente` e `modelo` do
    /// chat) bate o limite: no agente dele, a primeira; já numa reserva, a seguinte da lista. Uma
    /// reserva igual ao que acabou de bater o limite é pulada. `None`: acabaram.
    pub fn proxima_reserva(&self, agente: Agente, modelo: Option<&str>) -> Option<usize> {
        let igual = |r: &Reserva| r.agente == agente && r.modelo.as_deref() == modelo;
        let depois = if self.na_reserva_desde.is_some() { self.reservas.iter().position(igual).map_or(0, |p| p + 1) } else { 0 };
        self.reservas.iter().enumerate().skip(depois).find(|(_, r)| !igual(r)).map(|(n, _)| n)
    }

    /// Quando o bot que está na reserva volta ao agente dele: na hora que o provedor informou, ou
    /// `janela` segundos depois de ter passado para ela.
    pub fn volta_da_reserva(&self, janela: u64) -> Option<u64> {
        self.na_reserva_desde.map(|desde| self.volta_em.unwrap_or(desde + janela))
    }
}

/// Uma fala num canal. `de` vazio é você; senão, o nome de quem falou.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Fala {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub de: String,
    pub texto: String,
    #[serde(default)]
    pub quando: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Canal {
    pub id: String,
    pub nome: String,
    /// Os bots do canal (ids).
    #[serde(default)]
    pub bots: Vec<String>,
    /// O líder (id de um bot do canal): a sua fala sem "@nome" vai só para ele, que responde ou
    /// passa a um colega citando-o. Sem líder, a fala sem "@nome" vai para todos.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lider: Option<String>,
    #[serde(default)]
    pub falas: Vec<Fala>,
    #[serde(flatten)]
    pub resto: Map<String, Value>,
}

/// Quantas falas um canal guarda: as mais velhas saem.
pub const FALAS_NO_CANAL: usize = 400;
/// Quantas falas de antes vão junto do pedido a um bot, para ele saber do que se fala.
pub const FALAS_DE_CONTEXTO: usize = 8;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Etapa {
    /// O bot que faz (id).
    #[serde(default)]
    pub bot: String,
    #[serde(default)]
    pub pedido: String,
    /// Espera você aprovar antes de começar esta etapa.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub aprovar: bool,
}

/// A hora marcada de um fluxo, no fuso do computador. Sem dias, todo dia.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Horario {
    pub hora: u8,
    pub minuto: u8,
    /// 0 é segunda, 6 é domingo.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dias: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EstadoDaCorrida {
    /// A etapa está com o bot.
    #[default]
    Rodando,
    /// A etapa espera você aprovar para começar.
    EsperandoVoce,
    Feita,
    Falhou(String),
    Parada,
}

/// Uma passada do fluxo: em que etapa está e o que cada etapa já devolveu.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Corrida {
    pub etapa: usize,
    #[serde(default)]
    pub estado: EstadoDaCorrida,
    #[serde(default)]
    pub saidas: Vec<String>,
    #[serde(default)]
    pub comecou_em: u64,
}

impl Corrida {
    /// Ainda anda (com o bot ou esperando você).
    pub fn viva(&self) -> bool {
        matches!(self.estado, EstadoDaCorrida::Rodando | EstadoDaCorrida::EsperandoVoce)
    }

    /// Dá para continuar de onde parou: falhou ou foi parada numa etapa, e o que as etapas de
    /// antes devolveram ainda está guardado.
    pub fn da_para_continuar(&self, etapas: usize) -> bool {
        matches!(self.estado, EstadoDaCorrida::Falhou(_) | EstadoDaCorrida::Parada) && self.etapa < etapas && self.saidas.len() >= self.etapa
    }
}

/// Uma passada que já acabou, para o histórico do fluxo.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Passada {
    pub comecou_em: u64,
    pub terminou_em: u64,
    /// `Feita`, `Falhou` ou `Parada`.
    pub estado: EstadoDaCorrida,
    /// A etapa em que acabou (a última, se foi até o fim).
    pub etapa: usize,
    /// O começo do que a última etapa feita devolveu.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub resumo: String,
}

/// Quantas passadas o histórico de um fluxo guarda.
pub const PASSADAS_GUARDADAS: usize = 20;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Fluxo {
    pub id: String,
    pub nome: String,
    #[serde(default)]
    pub etapas: Vec<Etapa>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub horario: Option<Horario>,
    /// A hora marcada vale (desligado, o fluxo só roda pelo "Rodar agora").
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub com_hora: bool,
    /// O dia (ano e dia do ano, local) da última passada pela hora marcada: uma por dia.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dia_da_ultima: Option<(i32, u32)>,
    /// A passada em curso, ou a última.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corrida: Option<Corrida>,
    /// As passadas que já acabaram, a mais nova por último.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub passadas: Vec<Passada>,
    #[serde(flatten)]
    pub resto: Map<String, Value>,
}

impl Fluxo {
    /// A passada acabou (terminou, falhou ou foi parada): entra no histórico. A que continuou de
    /// onde tinha parado troca a linha dela, em vez de ganhar outra.
    pub fn guardar_passada(&mut self, agora: u64) {
        let Some(corrida) = self.corrida.as_ref().filter(|c| !c.viva()) else {
            return;
        };
        let passada = Passada { comecou_em: corrida.comecou_em, terminou_em: agora, estado: corrida.estado.clone(), etapa: corrida.etapa, resumo: corrida.saidas.last().map(|s| uma_linha(s, 160)).unwrap_or_default() };
        match self.passadas.last_mut().filter(|p| p.comecou_em == passada.comecou_em) {
            Some(ultima) if (&ultima.estado, ultima.etapa, &ultima.resumo) == (&passada.estado, passada.etapa, &passada.resumo) => {}
            Some(ultima) => *ultima = passada,
            None => self.passadas.push(passada),
        }
        let sobra = self.passadas.len().saturating_sub(PASSADAS_GUARDADAS);
        self.passadas.drain(..sobra);
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Time {
    #[serde(default)]
    pub bots: Vec<Bot>,
    #[serde(default)]
    pub canais: Vec<Canal>,
    #[serde(default)]
    pub fluxos: Vec<Fluxo>,
    #[serde(flatten)]
    pub resto: Map<String, Value>,
}

/// O nome como se compara: sem acento, sem espaço nem pontuação, em minúscula ("Revisão de PR" e
/// "@revisao-de-pr" são o mesmo).
pub fn chave_do_nome(nome: &str) -> String {
    nome.chars()
        .flat_map(char::to_lowercase)
        .filter_map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => Some('a'),
            'é' | 'è' | 'ê' | 'ë' => Some('e'),
            'í' | 'ì' | 'î' | 'ï' => Some('i'),
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => Some('o'),
            'ú' | 'ù' | 'û' | 'ü' => Some('u'),
            'ç' => Some('c'),
            c if c.is_alphanumeric() => Some(c),
            _ => None,
        })
        .collect()
}

impl Time {
    pub fn bot(&self, id: &str) -> Option<&Bot> {
        self.bots.iter().find(|b| b.id == id)
    }

    /// O bot que o texto cita: o id, ou o nome (com ou sem "@", sem ligar para acento e caixa).
    pub fn achar_bot(&self, texto: &str) -> Option<&Bot> {
        let limpo = texto.trim().trim_start_matches('@');
        let limpo = limpo.strip_prefix("bot ").unwrap_or(limpo).trim().trim_matches('"');
        let chave = chave_do_nome(limpo);
        self.bots.iter().find(|b| b.id == limpo).or_else(|| self.bots.iter().find(|b| !chave.is_empty() && chave_do_nome(&b.nome) == chave))
    }

    pub fn canal(&self, id: &str) -> Option<&Canal> {
        self.canais.iter().find(|c| c.id == id)
    }

    /// O canal que o texto cita: o id ou o nome (com ou sem "#").
    pub fn achar_canal(&self, texto: &str) -> Option<&Canal> {
        let limpo = texto.trim().trim_start_matches('#');
        let limpo = limpo.strip_prefix("canal ").unwrap_or(limpo).trim().trim_matches('"');
        let chave = chave_do_nome(limpo);
        self.canais.iter().find(|c| c.id == limpo).or_else(|| self.canais.iter().find(|c| !chave.is_empty() && chave_do_nome(&c.nome) == chave))
    }

    pub fn fluxo(&self, id: &str) -> Option<&Fluxo> {
        self.fluxos.iter().find(|f| f.id == id)
    }

    /// Um nome que ainda não existe entre os bots: "Bot", "Bot 2", "Bot 3"…
    pub fn nome_livre(&self, base: &str, usados: &[&str]) -> String {
        let ocupado = |nome: &str| usados.iter().any(|u| chave_do_nome(u) == chave_do_nome(nome));
        if !ocupado(base) {
            return base.to_string();
        }
        (2..).map(|n| format!("{base} {n}")).find(|nome| !ocupado(nome)).unwrap_or_else(|| base.to_string())
    }
}

/// Os bots de `do_canal` que o texto cita com "@nome", na ordem em que aparecem e sem repetir. O
/// nome vale colado ("@revisor") ou com as palavras juntas por hífen ("@revisor-de-pr").
pub fn citados<'a>(texto: &str, do_canal: &[&'a Bot]) -> Vec<&'a Bot> {
    let mut achados: Vec<&Bot> = Vec::new();
    for pedaco in texto.split('@').skip(1) {
        let palavra: String = pedaco.chars().take_while(|c| c.is_alphanumeric() || matches!(c, '-' | '_')).collect();
        let chave = chave_do_nome(&palavra);
        if chave.is_empty() {
            continue;
        }
        if let Some(bot) = do_canal.iter().find(|b| chave_do_nome(&b.nome) == chave)
            && !achados.iter().any(|a| a.id == bot.id)
        {
            achados.push(bot);
        }
    }
    achados
}

/// O que vai ao bot quando alguém fala no canal: as últimas falas, para ele saber do que se
/// trata, e a fala nova.
pub fn pedido_do_canal(canal: &Canal, quem: &str, texto: &str) -> String {
    let antes: Vec<String> = canal
        .falas
        .iter()
        .rev()
        .take(FALAS_DE_CONTEXTO)
        .rev()
        .map(|f| format!("{}: {}", if f.de.is_empty() { "usuário" } else { &f.de }, uma_linha(&f.texto, 400)))
        .collect();
    let mut pedido = String::new();
    if !antes.is_empty() {
        pedido.push_str("As últimas falas do canal:\n");
        pedido.push_str(&antes.join("\n"));
        pedido.push_str("\n\n");
    }
    pedido.push_str(&format!("Fala nova de {quem}:\n{texto}\n\n"));
    pedido.push_str("A sua resposta final deste turno vai para o canal, à vista de todos: responda curto e direto.");
    pedido
}

/// O que o líder do canal recebe a mais quando a fala veio sem "@nome": só ele a recebeu, e é
/// citando um colega na resposta que ele passa o trabalho adiante.
pub fn nota_do_lider(colegas: &[&str]) -> String {
    let mut nota = String::from("\n\nVocê é o líder deste canal: a fala veio sem @nome, então só você a recebeu. Responda você mesmo");
    if colegas.is_empty() {
        nota.push('.');
    } else {
        nota.push_str(&format!(
            " ou, se o assunto é do papel de um colega, passe a ele citando-o com @nome na sua resposta (ele recebe a fala e responde no canal). Os colegas do canal: {}. Não cite ninguém só para avisar ou agradecer.",
            colegas.iter().map(|c| format!("@{}", c.split_whitespace().collect::<Vec<_>>().join("-"))).collect::<Vec<_>>().join(", ")
        ));
    }
    nota
}

/// O texto numa linha só, com no máximo `limite` letras.
pub fn uma_linha(texto: &str, limite: usize) -> String {
    let linha = texto.split_whitespace().collect::<Vec<_>>().join(" ");
    if linha.chars().count() <= limite {
        return linha;
    }
    let mut cortada: String = linha.chars().take(limite).collect();
    cortada.push('…');
    cortada
}

/// Troca no pedido de uma etapa cada "{{N}}" pelo que a etapa N devolveu nesta passada. Diz se
/// trocou alguma. O "{{N}}" de uma etapa que ainda não rodou fica como está.
pub fn com_as_saidas(pedido: &str, saidas: &[String]) -> (String, bool) {
    let (mut texto, mut resto, mut trocou) = (String::new(), pedido, false);
    while let Some(abre) = resto.find("{{") {
        let depois = &resto[abre + 2..];
        let saida = depois.find("}}").and_then(|fecha| {
            let n: usize = depois[..fecha].trim().trim_start_matches("etapa").trim().parse().ok()?;
            saidas.get(n.checked_sub(1)?).map(|saida| (saida, fecha))
        });
        match saida {
            Some((saida, fecha)) => {
                texto.push_str(&resto[..abre]);
                texto.push_str(saida.trim());
                resto = &depois[fecha + 2..];
                trocou = true;
            }
            None => {
                texto.push_str(&resto[..abre + 2]);
                resto = depois;
            }
        }
    }
    texto.push_str(resto);
    (texto, trocou)
}

/// O que vai ao bot numa etapa de fluxo: o pedido dela e, da segunda em diante, o que a etapa
/// anterior devolveu. O pedido que cita etapas com "{{N}}" recebe o resultado delas no lugar, e
/// aí o da anterior não vai repetido embaixo.
pub fn pedido_da_etapa(fluxo: &Fluxo, etapa: usize, saidas: &[String]) -> String {
    let pedido = fluxo.etapas.get(etapa).map(|e| e.pedido.trim()).unwrap_or_default();
    let (pedido, citou) = com_as_saidas(pedido, saidas);
    let mut texto = format!("Etapa {} de {} do fluxo \"{}\".\n\n{pedido}", etapa + 1, fluxo.etapas.len(), fluxo.nome);
    if let Some(saida) = saidas.last().map(|s| s.trim()).filter(|s| !citou && !s.is_empty()) {
        texto.push_str("\n\nO que a etapa anterior devolveu:\n");
        texto.push_str(saida);
    }
    texto.push_str("\n\nA sua resposta final deste turno é o resultado da etapa: ela segue para a etapa seguinte.");
    texto
}

/// A origem do time de uma entrada da fila, pelo `de` dela: o canal, o fluxo ou o pedido que ela
/// atende. `None` para o que não espera resposta em outro lugar (você, outro chat, o Vitral, a
/// resposta de um colega). Um turno só junta entradas da mesma origem.
pub fn chave_da_origem(de: Option<&str>) -> Option<&str> {
    de.filter(|de| de.starts_with("canal ") || de.starts_with("fluxo ") || de.starts_with("pedido "))
}

impl Horario {
    /// Os minutos do dia da hora marcada.
    pub fn minutos(&self) -> u32 {
        u32::from(self.hora) * 60 + u32::from(self.minuto)
    }

    /// Daqui a quantos dias o fluxo roda pela hora: 0 é hoje (ainda não rodou hoje e hoje é dia
    /// dele), 1 é amanhã.
    pub fn dias_ate_rodar(&self, dia_da_semana: u8, rodou_hoje: bool) -> u32 {
        (0..8u32).find(|d| (*d > 0 || !rodou_hoje) && (self.dias.is_empty() || self.dias.contains(&((u32::from(dia_da_semana) + d) % 7).try_into().unwrap_or(0)))).unwrap_or(0)
    }

    /// A hora escrita por inteiro, "8:30" ou "08:30" (ou "17h00"): o campo da tela grava a cada
    /// tecla, e "1" a caminho de "14:30" não é 01:00.
    pub fn ler_inteira(texto: &str) -> Option<(u8, u8)> {
        let (_, minuto) = texto.trim().split_once([':', 'h', 'H'])?;
        (minuto.trim().len() == 2).then(|| Self::ler(texto)).flatten()
    }

    /// A hora chegou: hoje é um dia do horário, já passou da hora marcada, e o fluxo ainda não
    /// rodou hoje por ela. `dia_da_semana` é 0 na segunda; `minutos` são os do dia (hora × 60 +
    /// minuto), no fuso local.
    pub fn chegou(&self, dia_da_semana: u8, minutos: u32, rodou_hoje: bool) -> bool {
        !rodou_hoje && (self.dias.is_empty() || self.dias.contains(&dia_da_semana)) && minutos >= self.minutos()
    }

    /// "08:30" (ou `None` se o texto não é uma hora).
    pub fn ler(texto: &str) -> Option<(u8, u8)> {
        let (hora, minuto) = texto.trim().split_once([':', 'h', 'H']).unwrap_or((texto.trim(), "0"));
        let (hora, minuto): (u8, u8) = (hora.trim().parse().ok()?, if minuto.trim().is_empty() { 0 } else { minuto.trim().parse().ok()? });
        (hora < 24 && minuto < 60).then_some((hora, minuto))
    }

    pub fn escrito(&self) -> String {
        format!("{:02}:{:02}", self.hora, self.minuto)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn bot(id: &str, nome: &str) -> Bot {
        Bot { id: id.into(), nome: nome.into(), ..Default::default() }
    }

    #[test]
    fn o_bot_se_acha_pelo_id_ou_pelo_nome_sem_ligar_para_acento() {
        let time = Time { bots: vec![bot("a1", "Revisão de PR"), bot("b2", "Testador")], ..Default::default() };
        assert_eq!(time.achar_bot("a1").map(|b| b.id.as_str()), Some("a1"));
        assert_eq!(time.achar_bot("@revisao-de-pr").map(|b| b.id.as_str()), Some("a1"));
        assert_eq!(time.achar_bot("bot \"Testador\"").map(|b| b.id.as_str()), Some("b2"));
        assert_eq!(time.achar_bot("TESTADOR").map(|b| b.id.as_str()), Some("b2"));
        assert!(time.achar_bot("ninguém").is_none());
        assert!(time.achar_bot("").is_none());
        assert_eq!(time.nome_livre("Bot", &["Bot", "bot 2"]), "Bot 3");
        assert_eq!(time.nome_livre("Bot", &[]), "Bot");
    }

    #[test]
    fn os_citados_saem_na_ordem_e_sem_repetir() {
        let (a, b, c) = (bot("a", "Revisor"), bot("b", "Testador de tela"), bot("c", "Fora"));
        let do_canal = [&a, &b];
        let nomes = |texto: &str| citados(texto, &do_canal).iter().map(|b| b.id.clone()).collect::<Vec<_>>();
        assert_eq!(nomes("@testador-de-tela olha isso, e você também @Revisor. De novo @revisor."), ["b", "a"]);
        // Quem não é do canal não entra, nem o e-mail de alguém.
        assert!(citados("@fora e fulano@exemplo.com", &do_canal).is_empty());
        let _ = c;
        assert!(nomes("sem citar ninguém").is_empty());
    }

    #[test]
    fn o_pedido_do_canal_leva_as_ultimas_falas() {
        let mut canal = Canal { id: "c".into(), nome: "Geral".into(), ..Default::default() };
        assert!(pedido_do_canal(&canal, "usuário", "Oi").starts_with("Fala nova de usuário:\nOi"));
        canal.falas = (0..12).map(|n| Fala { de: if n % 2 == 0 { String::new() } else { "Revisor".into() }, texto: format!("fala {n}"), quando: n }).collect();
        let pedido = pedido_do_canal(&canal, "usuário", "E agora?");
        assert!(!pedido.contains("fala 3\n") && pedido.contains("usuário: fala 4\n") && pedido.contains("Revisor: fala 11\n"), "{pedido}");
        assert!(pedido.contains("Fala nova de usuário:\nE agora?"));
        assert_eq!(uma_linha("a\n  b   c", 10), "a b c");
        assert_eq!(uma_linha("abcdef", 3), "abc…");
    }

    #[test]
    fn a_etapa_recebe_o_que_a_anterior_devolveu() {
        let fluxo = Fluxo {
            nome: "Relatório".into(),
            etapas: vec![Etapa { bot: "a".into(), pedido: "Levanta os números.".into(), aprovar: false }, Etapa { bot: "b".into(), pedido: "Escreve o resumo.".into(), aprovar: true }],
            ..Default::default()
        };
        let primeira = pedido_da_etapa(&fluxo, 0, &[]);
        assert!(primeira.starts_with("Etapa 1 de 2 do fluxo \"Relatório\".\n\nLevanta os números.") && !primeira.contains("etapa anterior devolveu"));
        let segunda = pedido_da_etapa(&fluxo, 1, &["Vendas: 120.".to_string()]);
        assert!(segunda.contains("Escreve o resumo.") && segunda.contains("O que a etapa anterior devolveu:\nVendas: 120."));
    }

    #[test]
    fn o_pedido_cita_o_resultado_de_qualquer_etapa_de_antes() {
        let saidas = ["Vendas: 120.".to_string(), "Estoque: 7.".to_string()];
        assert_eq!(com_as_saidas("Compare {{1}} com {{ etapa 2 }}.", &saidas), ("Compare Vendas: 120. com Estoque: 7..".to_string(), true));
        // A etapa que ainda não rodou, o que não é número e a chave sem par ficam como estão.
        assert_eq!(com_as_saidas("Use {{3}}, {{nome}} e {{1", &saidas), ("Use {{3}}, {{nome}} e {{1".to_string(), false));
        assert_eq!(com_as_saidas("{{0}}", &saidas).1, false);
        let fluxo = Fluxo { nome: "F".into(), etapas: vec![Etapa::default(), Etapa::default(), Etapa { pedido: "Junte: {{1}}".into(), ..Default::default() }], ..Default::default() };
        let terceira = pedido_da_etapa(&fluxo, 2, &saidas);
        assert!(terceira.contains("Junte: Vendas: 120.") && !terceira.contains("etapa anterior devolveu"), "{terceira}");
    }

    #[test]
    fn a_passada_que_acaba_entra_no_historico_uma_vez() {
        let mut fluxo = Fluxo { etapas: vec![Etapa::default(), Etapa::default()], ..Default::default() };
        fluxo.corrida = Some(Corrida { etapa: 1, estado: EstadoDaCorrida::Rodando, saidas: vec!["um".into()], comecou_em: 100 });
        fluxo.guardar_passada(150);
        assert!(fluxo.passadas.is_empty(), "a passada que ainda anda não entra");
        fluxo.corrida.as_mut().unwrap().estado = EstadoDaCorrida::Falhou("caiu".into());
        assert!(fluxo.corrida.as_ref().unwrap().da_para_continuar(2));
        fluxo.guardar_passada(160);
        fluxo.guardar_passada(170);
        assert_eq!(fluxo.passadas, [Passada { comecou_em: 100, terminou_em: 160, estado: EstadoDaCorrida::Falhou("caiu".into()), etapa: 1, resumo: "um".into() }]);
        // Continuou e terminou: a mesma linha passa a dizer que terminou.
        fluxo.corrida = Some(Corrida { etapa: 1, estado: EstadoDaCorrida::Feita, saidas: vec!["um".into(), "dois".into()], comecou_em: 100 });
        assert!(!fluxo.corrida.as_ref().unwrap().da_para_continuar(2));
        fluxo.guardar_passada(200);
        assert_eq!(fluxo.passadas.len(), 1);
        assert_eq!((&fluxo.passadas[0].estado, fluxo.passadas[0].terminou_em, fluxo.passadas[0].resumo.as_str()), (&EstadoDaCorrida::Feita, 200, "dois"));
        for n in 0..30 {
            fluxo.corrida = Some(Corrida { estado: EstadoDaCorrida::Parada, comecou_em: 300 + n, ..Default::default() });
            fluxo.guardar_passada(400 + n);
        }
        assert_eq!(fluxo.passadas.len(), PASSADAS_GUARDADAS);
        assert_eq!(fluxo.passadas.last().unwrap().comecou_em, 329);
    }

    #[test]
    fn as_reservas_vao_em_ordem_e_a_volta_e_a_hora_do_provedor() {
        let reserva = |agente, modelo: Option<&str>| Reserva { agente, modelo: modelo.map(str::to_string) };
        let mut b = Bot { agente: Agente::Claude, reservas: vec![reserva(Agente::Codex, None), reserva(Agente::Claude, Some("haiku")), reserva(Agente::Codex, None)], ..Default::default() };
        // No agente dele, a primeira; numa reserva, a seguinte; a repetida do que bateu é pulada.
        assert_eq!(b.proxima_reserva(Agente::Claude, None), Some(0));
        b.na_reserva_desde = Some(1000);
        assert_eq!(b.proxima_reserva(Agente::Codex, None), Some(1));
        assert_eq!(b.proxima_reserva(Agente::Claude, Some("haiku")), Some(2));
        b.reservas.truncate(2);
        assert_eq!(b.proxima_reserva(Agente::Claude, Some("haiku")), None);
        // A reserva igual ao agente do bot não serve para o limite dele.
        let so_ela = Bot { agente: Agente::Claude, reservas: vec![reserva(Agente::Claude, None)], ..Default::default() };
        assert_eq!(so_ela.proxima_reserva(Agente::Claude, None), None);
        // A volta: a hora que o provedor deu; sem ela, a janela.
        assert_eq!(b.volta_da_reserva(5 * 3600), Some(1000 + 5 * 3600));
        b.volta_em = Some(4321);
        assert_eq!(b.volta_da_reserva(5 * 3600), Some(4321));
        assert_eq!(Bot::default().volta_da_reserva(5 * 3600), None);
        // O arquivo de antes, com uma reserva só.
        let mut antigo: Bot = serde_json::from_str(r#"{"id":"b","nome":"B","reserva":{"agente":"codex","modelo":"gpt-5"}}"#).unwrap();
        assert!(antigo.acertar_reservas() && !antigo.acertar_reservas());
        assert_eq!((antigo.reserva.clone(), antigo.reservas.clone()), (None, vec![reserva(Agente::Codex, Some("gpt-5"))]));
        assert!(!serde_json::to_string(&antigo).unwrap().contains("\"reserva\":"));
    }

    #[test]
    fn o_lider_sabe_que_so_ele_recebeu_e_quem_sao_os_colegas() {
        let nota = nota_do_lider(&["Redator", "Revisor de PR"]);
        assert!(nota.contains("líder deste canal") && nota.contains("@Redator, @Revisor-de-PR"), "{nota}");
        assert!(!nota_do_lider(&[]).contains("colega"));
        // O nome com hífen que o líder escreve acha o bot.
        let (a, b) = (bot("b1", "Redator"), bot("b2", "Revisor de PR"));
        assert_eq!(citados("passo para @Revisor-de-PR", &[&a, &b]).iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["b2"]);
    }

    #[test]
    fn a_hora_marcada_vale_uma_vez_por_dia_nos_dias_dela() {
        let diario = Horario { hora: 8, minuto: 30, dias: vec![] };
        assert!(!diario.chegou(2, 8 * 60 + 29, false));
        assert!(diario.chegou(2, 8 * 60 + 30, false));
        assert!(diario.chegou(6, 23 * 60, false));
        assert!(!diario.chegou(2, 9 * 60, true));
        let uteis = Horario { hora: 8, minuto: 0, dias: vec![0, 1, 2, 3, 4] };
        assert!(uteis.chegou(4, 600, false) && !uteis.chegou(5, 600, false));
        assert_eq!(Horario::ler("8:30"), Some((8, 30)));
        assert_eq!(Horario::ler(" 17h "), Some((17, 0)));
        assert_eq!(Horario::ler("9"), Some((9, 0)));
        assert_eq!(Horario::ler("24:00"), None);
        assert_eq!(Horario::ler("oito"), None);
        assert_eq!(diario.escrito(), "08:30");
        // O campo da tela só vale com a hora inteira.
        assert_eq!(Horario::ler_inteira("14:30"), Some((14, 30)));
        assert_eq!(Horario::ler_inteira("8h05"), Some((8, 5)));
        for incompleta in ["1", "14", "14:", "14:3", "oito"] {
            assert_eq!(Horario::ler_inteira(incompleta), None, "{incompleta}");
        }
        // Quando roda: hoje se ainda não rodou; amanhã se já; nos dias úteis, pulando o fim de semana.
        assert_eq!(diario.dias_ate_rodar(2, false), 0);
        assert_eq!(diario.dias_ate_rodar(2, true), 1);
        assert_eq!(uteis.dias_ate_rodar(4, true), 3);
        assert_eq!(uteis.dias_ate_rodar(5, false), 2);
        assert_eq!(uteis.dias_ate_rodar(6, false), 1);
        // A origem do time de uma entrada.
        assert_eq!(chave_da_origem(Some("canal c1 \"Geral\"")), Some("canal c1 \"Geral\""));
        assert_eq!(chave_da_origem(Some("resposta de \"X\" (chat y)")), None);
        assert_eq!(chave_da_origem(Some("Vitral")), None);
        assert_eq!(chave_da_origem(None), None);
    }

    #[test]
    fn o_arquivo_guarda_o_que_nao_conhece() {
        let lido: Time = serde_json::from_str(r#"{"bots":[{"id":"a","nome":"Revisor","do_futuro":1}],"novo":true}"#).unwrap();
        assert_eq!(lido.bots[0].nome, "Revisor");
        let volta = serde_json::to_string(&lido).unwrap();
        assert!(volta.contains("\"do_futuro\":1") && volta.contains("\"novo\":true"), "{volta}");
        assert!(Corrida { estado: EstadoDaCorrida::EsperandoVoce, ..Default::default() }.viva());
        assert!(!Corrida { estado: EstadoDaCorrida::Feita, ..Default::default() }.viva());
    }
}
