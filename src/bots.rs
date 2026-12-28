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

use std::{collections::BTreeMap, ops::Range, path::PathBuf};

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
    /// O papel numa palavra ou duas ("Pesquisa", "Revisão"): aparece ao lado do nome.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub papel: String,
    /// A cor do rosto, escolhida (de 0 a 1, o giro do matiz). Sem ela, a que sai do id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cor: Option<f32>,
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
    /// A memória do bot: o que ele guardou para as próximas conversas (`lembrar`), uma lembrança
    /// por item. Vai no prompt de sistema do chat dele.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub memoria: Vec<String>,
    /// Campos de uma versão mais nova: voltam para o arquivo como vieram.
    #[serde(flatten)]
    pub resto: Map<String, Value>,
}

/// Quanto cabe na memória de um bot, em letras (vai inteira no prompt de sistema dele).
pub const MEMORIA_DO_BOT: usize = 8000;
/// O tamanho máximo de uma lembrança.
pub const LEMBRANCA_NO_MAXIMO: usize = 600;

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
    /// reserva igual ao que acabou de bater o limite é pulada, e a de um agente que não está
    /// instalado também. `None`: acabaram.
    pub fn proxima_reserva(&self, agente: Agente, modelo: Option<&str>) -> Option<usize> {
        self.proxima_reserva_entre(agente, modelo, Agente::instalado)
    }

    /// A `proxima_reserva` com quem conta como instalado à parte (o teste não depende do que a
    /// máquina tem: o CI não tem o Codex).
    fn proxima_reserva_entre(&self, agente: Agente, modelo: Option<&str>, instalado: impl Fn(Agente) -> bool) -> Option<usize> {
        let igual = |r: &Reserva| r.agente == agente && r.modelo.as_deref() == modelo;
        let depois = if self.na_reserva_desde.is_some() { self.reservas.iter().position(igual).map_or(0, |p| p + 1) } else { 0 };
        self.reservas.iter().enumerate().skip(depois).find(|(_, r)| !igual(r) && instalado(r.agente)).map(|(n, _)| n)
    }

    /// Guarda uma lembrança. A repetida não entra de novo; a que não cabe é recusada, com o que
    /// fazer. Devolve o número dela na lista (a partir de 1).
    pub fn lembrar(&mut self, texto: &str) -> Result<usize, String> {
        let texto = uma_linha(texto, LEMBRANCA_NO_MAXIMO);
        if texto.is_empty() {
            return Err("Escreva o que guardar.".into());
        }
        if let Some(n) = self.memoria.iter().position(|m| chave_do_nome(m) == chave_do_nome(&texto)) {
            return Ok(n + 1);
        }
        let ocupado: usize = self.memoria.iter().map(|m| m.chars().count()).sum();
        if ocupado + texto.chars().count() > MEMORIA_DO_BOT {
            return Err("A sua memória está cheia: use esquecer no que deixou de valer (ou junte duas lembranças numa) antes de guardar outra.".into());
        }
        self.memoria.push(texto);
        Ok(self.memoria.len())
    }

    /// Tira uma lembrança, pelo número dela ou por um trecho que só ela tem. Devolve a que saiu.
    pub fn esquecer(&mut self, qual: &str) -> Result<String, String> {
        let qual = qual.trim();
        let n = match qual.trim_end_matches('.').parse::<usize>() {
            Ok(n) => n.checked_sub(1).filter(|n| *n < self.memoria.len()).ok_or_else(|| format!("Não há a lembrança {qual}."))?,
            Err(_) => {
                let chave = chave_do_nome(qual);
                let mut achadas = self.memoria.iter().enumerate().filter(|(_, m)| !chave.is_empty() && chave_do_nome(m).contains(&chave)).map(|(n, _)| n);
                match (achadas.next(), achadas.next()) {
                    (Some(n), None) => n,
                    (Some(_), Some(_)) => return Err("Mais de uma lembrança tem esse trecho: diga o número dela.".into()),
                    _ => return Err("Nenhuma lembrança tem esse trecho.".into()),
                }
            }
        };
        Ok(self.memoria.remove(n))
    }

    /// A memória como vai no prompt: uma linha numerada por lembrança. Vazia sem lembranças.
    pub fn memoria_escrita(&self) -> String {
        self.memoria.iter().enumerate().map(|(n, m)| format!("{}. {m}", n + 1)).collect::<Vec<_>>().join("\n")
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
    /// Roda ao mesmo tempo que a etapa anterior, em vez de esperar por ela: as etapas seguidas
    /// com isto formam um grupo, e a etapa depois do grupo espera todas.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub junto: bool,
    /// Só roda se a condição vale ("aprovado = sim", "2.total > 100", "1 contém urgente"); senão
    /// é pulada. Vazia, roda sempre. Conferida pelo Vitral, sem modelo (`vale`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub se: String,
    /// Os campos que a resposta desta etapa tem de trazer, além do texto: "aprovado: sim/não,
    /// total: número, tipo: troca|defeito" (`ler_campos`). O bot os entrega por `responder_etapa`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub campos: String,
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
    /// As etapas do grupo em curso que ainda estão com os bots (as que rodam juntas).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pendentes: Vec<usize>,
    /// As etapas que a condição pulou.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub puladas: Vec<usize>,
    /// Os campos que cada etapa devolveu (`responder_etapa`), pelo número dela (0 é a primeira).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub campos: BTreeMap<usize, Map<String, Value>>,
    /// O que o gatilho passou ao começar (`vitral --fluxo <nome> <entrada>`): o `{{entrada}}`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub entrada: String,
}

impl Corrida {
    /// Guarda o que a etapa `n` devolveu (as que rodam juntas terminam fora de ordem).
    pub fn guardar_saida(&mut self, n: usize, saida: String) {
        if self.saidas.len() <= n {
            self.saidas.resize(n + 1, String::new());
        }
        self.saidas[n] = saida;
    }

    /// Volta ao começo do grupo em curso, para repeti-lo: o que ele e as etapas depois dele
    /// deixaram sai, e o das etapas de antes fica.
    pub fn voltar_ao_grupo(&mut self) {
        let de = self.etapa;
        self.saidas.truncate(de);
        self.pendentes.clear();
        self.puladas.retain(|n| *n < de);
        self.campos.retain(|n, _| *n < de);
    }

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
    /// Com a hora marcada ligada, roda de tanto em tanto tempo (em minutos) em vez de numa hora
    /// do dia.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub a_cada: Option<u32>,
    /// Quando começou a última passada pelo intervalo (ou quando ele foi ligado).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ultima_em: Option<u64>,
    /// A passada em curso, ou a última.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corrida: Option<Corrida>,
    /// As passadas que já acabaram, a mais nova por último.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub passadas: Vec<Passada>,
    #[serde(flatten)]
    pub resto: Map<String, Value>,
}

/// O menor intervalo de um fluxo, em minutos.
pub const INTERVALO_MINIMO: u32 = 5;

impl Fluxo {
    /// As etapas que rodam juntas a partir de `inicio`: ela e as seguintes marcadas com `junto`.
    pub fn grupo(&self, inicio: usize) -> Range<usize> {
        let fim = (inicio + 1..self.etapas.len()).find(|n| !self.etapas[*n].junto).unwrap_or(self.etapas.len());
        inicio.min(fim)..fim
    }

    /// O grupo antes do que começa em `inicio`.
    pub fn grupo_anterior(&self, inicio: usize) -> Range<usize> {
        let comeco = (0..inicio).rev().find(|n| !self.etapas[*n].junto).unwrap_or(0);
        comeco..inicio
    }

    /// Quando o fluxo roda sozinho, em poucas letras: "a cada 30 min" ou a hora com os dias dela
    /// (`Horario::quando`). `None` no que só roda a pedido.
    pub fn quando_roda(&self) -> Option<String> {
        if !self.com_hora {
            return None;
        }
        match self.a_cada {
            Some(minutos) => Some(crate::tr!("a cada {tempo}", tempo = intervalo_escrito(minutos)).to_string()),
            None => self.horario.as_ref().map(Horario::quando),
        }
    }

    /// O intervalo chegou: passou o tempo desde a última passada por ele.
    pub fn intervalo_chegou(&self, agora: u64) -> bool {
        self.com_hora && self.a_cada.is_some_and(|minutos| agora.saturating_sub(self.ultima_em.unwrap_or(0)) >= u64::from(minutos.max(INTERVALO_MINIMO)) * 60)
    }

    /// O que impede o fluxo de rodar por erro de escrita: os campos ou a condição de uma etapa.
    pub fn erro_de_escrita(&self) -> Option<String> {
        self.etapas.iter().enumerate().find_map(|(n, e)| {
            let erro = ler_campos(&e.campos).err().or_else(|| if e.se.trim().is_empty() { None } else { ler_condicao(&e.se).err() })?;
            Some(crate::tr!("Etapa {n}: {erro}", n = n + 1, erro = erro).to_string())
        })
    }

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

/// "30", "30 min", "2 h" ou "2h30" em minutos (ou `None` se o texto não é um intervalo).
pub fn ler_intervalo(texto: &str) -> Option<u32> {
    let limpo: String = texto.trim().to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    let minutos = match limpo.split_once('h') {
        Some((horas, resto)) => {
            let resto = resto.trim_start_matches("oras").trim_start_matches("ora").trim_end_matches("minutos").trim_end_matches("min").trim_end_matches('m');
            horas.parse::<u32>().ok()?.checked_mul(60)?.checked_add(if resto.is_empty() { 0 } else { resto.parse().ok()? })?
        }
        None => limpo.trim_end_matches("minutos").trim_end_matches("min").trim_end_matches('m').parse().ok()?,
    };
    (minutos >= INTERVALO_MINIMO && minutos <= 7 * 24 * 60).then_some(minutos)
}

/// "30 min", "2 h" ou "2 h 30 min".
pub fn intervalo_escrito(minutos: u32) -> String {
    match (minutos / 60, minutos % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// O tipo de um campo da resposta de uma etapa.
#[derive(Clone, Debug, PartialEq)]
pub enum Tipo {
    Texto,
    Numero,
    SimNao,
    /// Um entre estes.
    Opcao(Vec<String>),
}

impl Tipo {
    fn escrito(&self) -> String {
        match self {
            Tipo::Texto => "texto".into(),
            Tipo::Numero => "número".into(),
            Tipo::SimNao => "sim ou não".into(),
            Tipo::Opcao(opcoes) => format!("um entre: {}", opcoes.join(", ")),
        }
    }
}

/// Os campos escritos numa linha: "aprovado: sim/não, total: número, tipo: troca|defeito, obs".
/// Sem tipo, é texto. O nome é uma palavra só (letras, números e `_`).
pub fn ler_campos(texto: &str) -> Result<Vec<(String, Tipo)>, String> {
    let mut campos: Vec<(String, Tipo)> = Vec::new();
    for parte in texto.split([',', ';', '\n']).map(str::trim).filter(|p| !p.is_empty()) {
        let (nome, tipo) = parte.split_once(':').unwrap_or((parte, "texto"));
        let nome = nome.trim().to_lowercase();
        if nome.is_empty() || !nome.chars().all(|c| c.is_alphanumeric() || c == '_') || nome.chars().all(|c| c.is_ascii_digit()) {
            return Err(crate::tr!("o nome de campo \"{nome}\" tem de ser uma palavra só", nome = nome).to_string());
        }
        if campos.iter().any(|(n, _)| *n == nome) {
            return Err(crate::tr!("o campo \"{nome}\" está repetido", nome = nome).to_string());
        }
        let tipo = tipo.trim();
        // Os nomes dos tipos nas três línguas da interface: quem vê a tela em inglês escreve
        // "number" e "yes/no".
        let tipo = match chave_do_nome(tipo).as_str() {
            "" | "texto" | "text" => Tipo::Texto,
            "numero" | "number" => Tipo::Numero,
            "simnao" | "simounao" | "yesno" | "yesorno" | "sino" => Tipo::SimNao,
            _ if tipo.contains('|') => Tipo::Opcao(tipo.split('|').map(|o| o.trim().to_lowercase()).filter(|o| !o.is_empty()).collect()),
            _ => return Err(crate::tr!("o tipo de \"{nome}\" é texto, número, sim/não ou as opções separadas por |", nome = nome).to_string()),
        };
        campos.push((nome, tipo));
    }
    Ok(campos)
}

/// O que o pedido da etapa diz ao bot sobre os campos que ele tem de devolver.
pub fn campos_no_pedido(campos: &[(String, Tipo)]) -> String {
    let lista: Vec<String> = campos.iter().map(|(nome, tipo)| format!("{nome} ({})", tipo.escrito())).collect();
    format!("Antes de terminar, chame a ferramenta responder_etapa com estes campos: {}. Sem eles a etapa falha.", lista.join("; "))
}

fn sim_ou_nao(texto: &str) -> Option<bool> {
    match chave_do_nome(texto).as_str() {
        "sim" | "true" | "s" | "yes" | "y" | "si" => Some(true),
        "nao" | "false" | "n" | "no" => Some(false),
        _ => None,
    }
}

fn numero_de(valor: &Value) -> Option<f64> {
    match valor {
        Value::Number(n) => n.as_f64(),
        Value::String(t) => t.trim().replace(',', ".").parse().ok(),
        _ => None,
    }
}

/// Confere o que o bot mandou contra os campos da etapa e devolve cada um no tipo certo (o
/// sim/não como verdadeiro ou falso, o número como número). O erro diz o que consertar.
pub fn validar_campos(campos: &[(String, Tipo)], dados: &Map<String, Value>) -> Result<Map<String, Value>, String> {
    let mut certos = Map::new();
    for (nome, tipo) in campos {
        let valor = dados.iter().find(|(chave, _)| chave.trim().to_lowercase() == *nome).map(|(_, v)| v).ok_or_else(|| format!("falta o campo \"{nome}\" ({})", tipo.escrito()))?;
        let errado = || format!("o campo \"{nome}\" tem de ser {}", tipo.escrito());
        let certo = match tipo {
            Tipo::Texto => match valor {
                Value::String(t) => Value::String(t.trim().to_string()),
                Value::Number(_) | Value::Bool(_) => Value::String(valor.to_string()),
                _ => return Err(errado()),
            },
            Tipo::Numero => serde_json::Number::from_f64(numero_de(valor).ok_or_else(errado)?).map(Value::Number).ok_or_else(errado)?,
            Tipo::SimNao => Value::Bool(match valor {
                Value::Bool(b) => *b,
                Value::String(t) => sim_ou_nao(t).ok_or_else(errado)?,
                _ => return Err(errado()),
            }),
            Tipo::Opcao(opcoes) => {
                let texto = valor.as_str().map(|t| t.trim().to_lowercase()).ok_or_else(errado)?;
                Value::String(opcoes.iter().find(|o| chave_do_nome(o) == chave_do_nome(&texto)).ok_or_else(errado)?.clone())
            }
        };
        certos.insert(nome.clone(), certo);
    }
    Ok(certos)
}

/// O campo como texto, para o `{{campo}}` do pedido e para a condição.
fn campo_escrito(valor: &Value) -> String {
    match valor {
        Value::Bool(true) => "sim".into(),
        Value::Bool(false) => "não".into(),
        Value::String(t) => t.clone(),
        Value::Number(n) => n.as_f64().filter(|f| f.fract() == 0. && f.abs() < 1e15).map_or_else(|| n.to_string(), |f| format!("{}", f as i64)),
        outro => outro.to_string(),
    }
}

/// Os campos que uma etapa devolveu, numa linha: "aprovado: sim · total: 7".
/// Na língua da interface: é o que a tela mostra embaixo da etapa.
pub fn campos_escritos(campos: &Map<String, Value>) -> String {
    let escrito = |valor: &Value| match valor {
        Value::Bool(true) => crate::tr!("sim").to_string(),
        Value::Bool(false) => crate::tr!("não").to_string(),
        outro => campo_escrito(outro),
    };
    campos.iter().map(|(nome, valor)| format!("{nome}: {}", uma_linha(&escrito(valor), 60))).collect::<Vec<_>>().join(" · ")
}

/// O que uma referência do pedido ou da condição vale nesta passada: "2" é o texto da etapa 2,
/// "2.total" o campo `total` dela, "total" o campo da etapa mais recente que o devolveu, e
/// "entrada" o que o gatilho passou. `None` para o que não existe (ainda).
pub fn valor_da_referencia(referencia: &str, corrida: &Corrida) -> Option<String> {
    let referencia = referencia.trim().to_lowercase();
    let referencia = referencia.strip_prefix("etapa").map(str::trim).unwrap_or(&referencia);
    if referencia == "entrada" {
        return Some(corrida.entrada.trim().to_string());
    }
    let etapa = |texto: &str| texto.trim().parse::<usize>().ok().and_then(|n| n.checked_sub(1));
    match referencia.split_once('.') {
        Some((n, campo)) => corrida.campos.get(&etapa(n)?)?.get(campo.trim()).map(campo_escrito),
        None => match etapa(referencia) {
            Some(n) => corrida.saidas.get(n).map(|s| s.trim().to_string()),
            None => corrida.campos.values().rev().find_map(|campos| campos.get(referencia)).map(campo_escrito),
        },
    }
}

/// Os operadores de uma condição, na ordem em que são procurados (o "!=" antes do "=").
const OPERADORES: &[&str] = &[" não contém ", " nao contem ", " not contains ", " no contiene ", " contém ", " contem ", " contains ", " contiene ", "!=", ">=", "<=", "=", ">", "<"];

/// Uma condição escrita ("aprovado = sim") em referência, operador e valor.
pub fn ler_condicao(se: &str) -> Result<(String, &'static str, String), String> {
    let se = se.trim();
    let baixo = se.to_lowercase();
    let (onde, operador) = OPERADORES.iter().filter_map(|o| baixo.find(o).map(|onde| (onde, *o))).min_by_key(|(onde, o)| (*onde, std::cmp::Reverse(o.len()))).ok_or_else(|| crate::tr!("a condição é \"campo = valor\" (ou !=, >, <, >=, <=, contém, não contém)").to_string())?;
    // O `baixo` pode ter mais bytes que o original (maiúscula acentuada): o corte é feito nele.
    let (referencia, valor) = (baixo[..onde].trim().to_string(), baixo[onde + operador.len()..].trim().trim_matches('"').to_string());
    if referencia.is_empty() || valor.is_empty() {
        return Err(crate::tr!("a condição é \"campo = valor\"").to_string());
    }
    Ok((referencia, operador.trim(), valor))
}

/// A condição de uma etapa vale nesta passada? Conferida aqui, sem modelo (ideia do OpenBot: a
/// condição sobre campos já validados não gasta turno e não varia). Vazia, vale.
pub fn vale(se: &str, corrida: &Corrida) -> Result<bool, String> {
    if se.trim().is_empty() {
        return Ok(true);
    }
    let (referencia, operador, valor) = ler_condicao(se)?;
    let achado = valor_da_referencia(&referencia, corrida).ok_or_else(|| format!("a condição cita \"{referencia}\", que nenhuma etapa anterior devolveu"))?;
    let (a, b) = (achado.trim().to_lowercase(), valor);
    let numeros = numero_de(&Value::String(a.clone())).zip(numero_de(&Value::String(b.clone())));
    let iguais = match (numeros, sim_ou_nao(&a).zip(sim_ou_nao(&b))) {
        (Some((x, y)), _) => x == y,
        (None, Some((x, y))) => x == y,
        _ => chave_do_nome(&a) == chave_do_nome(&b),
    };
    Ok(match operador {
        "=" => iguais,
        "!=" => !iguais,
        "contém" | "contem" | "contains" | "contiene" => chave_do_nome(&a).contains(&chave_do_nome(&b)),
        "não contém" | "nao contem" | "not contains" | "no contiene" => !chave_do_nome(&a).contains(&chave_do_nome(&b)),
        comparar => {
            let (x, y) = numeros.ok_or_else(|| format!("a condição compara \"{referencia}\" com um número, e ela vale \"{}\"", uma_linha(&achado, 40)))?;
            match comparar {
                ">" => x > y,
                "<" => x < y,
                ">=" => x >= y,
                _ => x <= y,
            }
        }
    })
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

/// Troca no pedido de uma etapa cada "{{…}}" pelo que ele cita nesta passada: "{{2}}" é o que a
/// etapa 2 devolveu, "{{2.total}}" e "{{total}}" um campo, "{{entrada}}" o que o gatilho passou
/// (`valor_da_referencia`). Diz se citou o resultado de alguma etapa. O que não existe (ainda)
/// fica como está.
pub fn com_as_saidas(pedido: &str, corrida: &Corrida) -> (String, bool) {
    let (mut texto, mut resto, mut citou) = (String::new(), pedido, false);
    while let Some(abre) = resto.find("{{") {
        let depois = &resto[abre + 2..];
        let valor = depois.find("}}").and_then(|fecha| valor_da_referencia(&depois[..fecha], corrida).map(|valor| (valor, fecha)));
        match valor {
            Some((valor, fecha)) => {
                texto.push_str(&resto[..abre]);
                texto.push_str(&valor);
                citou |= chave_do_nome(&depois[..fecha]) != "entrada";
                resto = &depois[fecha + 2..];
            }
            None => {
                texto.push_str(&resto[..abre + 2]);
                resto = depois;
            }
        }
    }
    texto.push_str(resto);
    (texto, citou)
}

/// O que vai ao bot numa etapa de fluxo: o pedido dela e o que o grupo anterior devolveu (uma
/// etapa, ou as que rodaram juntas). O pedido que cita etapas com "{{…}}" recebe o resultado
/// delas no lugar, e aí o do grupo anterior não vai repetido embaixo. Com campos na etapa, o
/// pedido diz quais o bot tem de devolver.
pub fn pedido_da_etapa(fluxo: &Fluxo, etapa: usize, corrida: &Corrida) -> String {
    let dela = fluxo.etapas.get(etapa);
    let (pedido, citou) = com_as_saidas(dela.map(|e| e.pedido.trim()).unwrap_or_default(), corrida);
    let mut texto = format!("Etapa {} de {} do fluxo \"{}\".\n\n{pedido}", etapa + 1, fluxo.etapas.len(), fluxo.nome);
    let inicio = (0..=etapa.min(fluxo.etapas.len().saturating_sub(1))).rev().find(|n| !fluxo.etapas[*n].junto).unwrap_or(0);
    let antes: Vec<(usize, &str)> = fluxo.grupo_anterior(inicio).filter(|n| !corrida.puladas.contains(n)).filter_map(|n| corrida.saidas.get(n).map(|s| (n, s.trim()))).filter(|(_, s)| !s.is_empty()).collect();
    match antes.as_slice() {
        _ if citou => {}
        [] => {}
        [(_, saida)] => {
            texto.push_str("\n\nO que a etapa anterior devolveu:\n");
            texto.push_str(saida);
        }
        varias => {
            texto.push_str("\n\nO que as etapas anteriores devolveram:");
            for (n, saida) in varias {
                texto.push_str(&format!("\n\nEtapa {}:\n{saida}", n + 1));
            }
        }
    }
    texto.push_str("\n\nA sua resposta final deste turno é o resultado da etapa: ela segue para a etapa seguinte.");
    if let Some(campos) = dela.and_then(|e| ler_campos(&e.campos).ok()).filter(|c| !c.is_empty()) {
        texto.push(' ');
        texto.push_str(&campos_no_pedido(&campos));
    }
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
        (0..8u32).find(|d| (*d > 0 || !rodou_hoje) && self.tem_dia(((u32::from(dia_da_semana) + d) % 7) as u8)).unwrap_or(0)
    }

    /// O dia da semana (0 é segunda) está no horário.
    pub fn tem_dia(&self, dia: u8) -> bool {
        self.dias.is_empty() || self.dias.contains(&dia)
    }

    /// Liga ou desliga um dia da semana. Os sete ligados são a lista vazia (todo dia), e o último
    /// ligado não desliga: um horário sem dia nenhum não rodaria nunca.
    pub fn trocar_dia(&mut self, dia: u8) {
        let mut dias: Vec<u8> = (0..7).filter(|d| self.tem_dia(*d) != (*d == dia)).collect();
        if dias.is_empty() {
            return;
        }
        if dias.len() == 7 {
            dias.clear();
        }
        self.dias = dias;
    }

    /// Quando roda, em poucas letras: "às 08:00" (todo dia), "seg. a sex. às 08:00" (três dias ou
    /// mais seguidos) ou "seg., qua. às 08:00".
    pub fn quando(&self) -> String {
        let hora = crate::tr!("às {hora}", hora = self.escrito());
        let nome = |dia: &u8| crate::i18n::traduzir(crate::modelo::DIAS_CURTOS[usize::from(*dia) % 7]).into_owned();
        let mut dias = self.dias.clone();
        dias.sort_unstable();
        dias.dedup();
        match dias.as_slice() {
            [] | [_, _, _, _, _, _, _] => hora.to_string(),
            [de, .., ate] if dias.len() > 2 && usize::from(ate - de) + 1 == dias.len() => format!("{} {hora}", crate::tr!("{de} a {ate}", de = nome(de), ate = nome(ate))),
            soltos => format!("{} {hora}", soltos.iter().map(nome).collect::<Vec<_>>().join(", ")),
        }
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
        !rodou_hoje && self.tem_dia(dia_da_semana) && minutos >= self.minutos()
    }

    /// Uma hora marcada passou em branco com o Vitral fechado: entre o dia da última passada e
    /// hoje (sem contar os dois) há um dia do horário. `dias_desde` é quantos dias faz da última;
    /// `dia_da_semana`, o de hoje. Olha até uma semana para trás.
    pub fn perdeu(&self, dias_desde: u32, dia_da_semana: u8) -> bool {
        (1..dias_desde.min(8)).any(|atras| self.tem_dia(((u32::from(dia_da_semana) + 14 - atras) % 7) as u8))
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
            etapas: vec![Etapa { bot: "a".into(), pedido: "Levanta os números.".into(), ..Default::default() }, Etapa { bot: "b".into(), pedido: "Escreve o resumo.".into(), aprovar: true, ..Default::default() }],
            ..Default::default()
        };
        let com = |saidas: &[&str]| Corrida { saidas: saidas.iter().map(|s| s.to_string()).collect(), ..Default::default() };
        let primeira = pedido_da_etapa(&fluxo, 0, &com(&[]));
        assert!(primeira.starts_with("Etapa 1 de 2 do fluxo \"Relatório\".\n\nLevanta os números.") && !primeira.contains("etapa anterior devolveu"));
        let segunda = pedido_da_etapa(&fluxo, 1, &com(&["Vendas: 120."]));
        assert!(segunda.contains("Escreve o resumo.") && segunda.contains("O que a etapa anterior devolveu:\nVendas: 120."));
    }

    #[test]
    fn o_pedido_cita_o_resultado_de_qualquer_etapa_de_antes() {
        let mut saidas = Corrida { saidas: vec!["Vendas: 120.".to_string(), "Estoque: 7.".to_string()], entrada: " pedido 42 ".into(), ..Default::default() };
        saidas.campos.insert(1, serde_json::from_str(r#"{"total": 7.0, "falta": true}"#).unwrap());
        assert_eq!(com_as_saidas("Compare {{1}} com {{ etapa 2 }}.", &saidas), ("Compare Vendas: 120. com Estoque: 7..".to_string(), true));
        // A etapa que ainda não rodou, o que não é número e a chave sem par ficam como estão.
        assert_eq!(com_as_saidas("Use {{3}}, {{nome}} e {{1", &saidas), ("Use {{3}}, {{nome}} e {{1".to_string(), false));
        assert_eq!(com_as_saidas("{{0}}", &saidas).1, false);
        // Os campos (pela etapa ou só pelo nome) e o que o gatilho passou.
        assert_eq!(com_as_saidas("{{2.total}} / {{falta}} / {{ Entrada }}", &saidas).0, "7 / sim / pedido 42");
        assert_eq!(com_as_saidas("{{entrada}}", &saidas).1, false, "a entrada não é o resultado de uma etapa");
        let fluxo = Fluxo { nome: "F".into(), etapas: vec![Etapa::default(), Etapa::default(), Etapa { pedido: "Junte: {{1}}".into(), ..Default::default() }], ..Default::default() };
        let terceira = pedido_da_etapa(&fluxo, 2, &saidas);
        assert!(terceira.contains("Junte: Vendas: 120.") && !terceira.contains("etapa anterior devolveu"), "{terceira}");
    }

    #[test]
    fn a_passada_que_acaba_entra_no_historico_uma_vez() {
        let mut fluxo = Fluxo { etapas: vec![Etapa::default(), Etapa::default()], ..Default::default() };
        fluxo.corrida = Some(Corrida { etapa: 1, estado: EstadoDaCorrida::Rodando, saidas: vec!["um".into()], comecou_em: 100, ..Default::default() });
        fluxo.guardar_passada(150);
        assert!(fluxo.passadas.is_empty(), "a passada que ainda anda não entra");
        fluxo.corrida.as_mut().unwrap().estado = EstadoDaCorrida::Falhou("caiu".into());
        assert!(fluxo.corrida.as_ref().unwrap().da_para_continuar(2));
        fluxo.guardar_passada(160);
        fluxo.guardar_passada(170);
        assert_eq!(fluxo.passadas, [Passada { comecou_em: 100, terminou_em: 160, estado: EstadoDaCorrida::Falhou("caiu".into()), etapa: 1, resumo: "um".into() }]);
        // Continuou e terminou: a mesma linha passa a dizer que terminou.
        fluxo.corrida = Some(Corrida { etapa: 1, estado: EstadoDaCorrida::Feita, saidas: vec!["um".into(), "dois".into()], comecou_em: 100, ..Default::default() });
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
    fn as_etapas_marcadas_rodam_juntas_e_a_seguinte_recebe_todas() {
        let etapa = |pedido: &str, junto| Etapa { pedido: pedido.into(), junto, ..Default::default() };
        let fluxo = Fluxo { nome: "F".into(), etapas: vec![etapa("a", false), etapa("b", false), etapa("c", true), etapa("d", true), etapa("e", false)], ..Default::default() };
        assert_eq!((fluxo.grupo(0), fluxo.grupo(1), fluxo.grupo(4), fluxo.grupo(5)), (0..1, 1..4, 4..5, 5..5));
        assert_eq!((fluxo.grupo_anterior(1), fluxo.grupo_anterior(4), fluxo.grupo_anterior(0)), (0..1, 1..4, 0..0));
        // As do grupo terminam fora de ordem; a pulada não aparece para a seguinte.
        let mut corrida = Corrida { etapa: 4, saidas: vec!["um".into()], puladas: vec![2], ..Default::default() };
        corrida.guardar_saida(3, "quatro".into());
        corrida.guardar_saida(1, "dois".into());
        assert_eq!(corrida.saidas, ["um", "dois", "", "quatro"]);
        let pedido = pedido_da_etapa(&fluxo, 4, &corrida);
        assert!(pedido.contains("O que as etapas anteriores devolveram:\n\nEtapa 2:\ndois\n\nEtapa 4:\nquatro") && !pedido.contains("Etapa 3:"), "{pedido}");
        // Uma do grupo recebe o que veio antes do grupo, não o da vizinha.
        assert!(pedido_da_etapa(&fluxo, 3, &corrida).contains("O que a etapa anterior devolveu:\num"));
        // Repetir o grupo: o que ele deixou sai, o de antes fica.
        corrida.etapa = 1;
        corrida.campos.insert(0, Map::new());
        corrida.campos.insert(3, Map::new());
        corrida.voltar_ao_grupo();
        assert_eq!((corrida.saidas.clone(), corrida.puladas.clone(), corrida.campos.keys().copied().collect::<Vec<_>>()), (vec!["um".to_string()], vec![], vec![0]));
    }

    #[test]
    fn os_campos_da_resposta_sao_lidos_e_conferidos() {
        let campos = ler_campos("Aprovado: sim/não, total: número; tipo: troca|defeito, obs").unwrap();
        assert_eq!(campos, [("aprovado".to_string(), Tipo::SimNao), ("total".into(), Tipo::Numero), ("tipo".into(), Tipo::Opcao(vec!["troca".into(), "defeito".into()])), ("obs".into(), Tipo::Texto)]);
        assert!(ler_campos("").unwrap().is_empty());
        // Os tipos em inglês e em espanhol, como quem vê a tela nessas línguas escreve.
        assert_eq!(ler_campos("ok: yes/no, total: number, nota: text, listo: sí/no").unwrap(), [("ok".to_string(), Tipo::SimNao), ("total".into(), Tipo::Numero), ("nota".into(), Tipo::Texto), ("listo".into(), Tipo::SimNao)]);
        assert!(ler_campos("dois nomes: texto").is_err() && ler_campos("a, a").is_err() && ler_campos("a: data").is_err() && ler_campos("1: texto").is_err());
        let dados = |json: &str| serde_json::from_str::<Map<String, Value>>(json).unwrap();
        let certos = validar_campos(&campos, &dados(r#"{"aprovado": "Sim", "Total": "12,5", "tipo": "Defeito", "obs": " ok ", "a_mais": 1}"#)).unwrap();
        assert_eq!(Value::Object(certos), serde_json::json!({"aprovado": true, "total": 12.5, "tipo": "defeito", "obs": "ok"}));
        let erro = |json: &str| validar_campos(&campos, &dados(json)).unwrap_err();
        assert!(erro(r#"{"aprovado": true, "total": 1, "tipo": "troca"}"#).contains("falta o campo \"obs\""));
        assert!(erro(r#"{"aprovado": "talvez", "total": 1, "tipo": "troca", "obs": ""}"#).contains("sim ou não"));
        assert!(erro(r#"{"aprovado": false, "total": "muitos", "tipo": "troca", "obs": ""}"#).contains("número"));
        assert!(erro(r#"{"aprovado": false, "total": 3, "tipo": "outro", "obs": ""}"#).contains("um entre: troca, defeito"));
        assert!(campos_no_pedido(&campos).contains("responder_etapa") && campos_no_pedido(&campos).contains("total (número)"));
    }

    #[test]
    fn a_condicao_da_etapa_e_conferida_sem_modelo() {
        let mut corrida = Corrida { saidas: vec!["Tem um pedido URGENTE.".into(), "ok".into()], entrada: "loja".into(), ..Default::default() };
        corrida.campos.insert(0, serde_json::from_str(r#"{"aprovado": true, "total": 120.0}"#).unwrap());
        corrida.campos.insert(1, serde_json::from_str(r#"{"total": 80.0, "tipo": "troca"}"#).unwrap());
        let sim = |se: &str| vale(se, &corrida).unwrap();
        assert!(sim("") && sim("aprovado = sim") && !sim("aprovado = não") && sim("Aprovado != NÃO"));
        // Só o nome é o da etapa mais recente; com o número, o daquela etapa.
        assert!(sim("total < 100") && sim("1.total > 100") && sim("1.total >= 120") && !sim("2.total <= 79.5"));
        assert!(sim("aprovado = yes") && sim("1 contains urgente") && sim("1 not contains cancelado") && sim("1 contiene urgente"));
        assert!(sim("tipo = Troca") && sim("1 contém urgente") && sim("1 não contém cancelado") && sim("entrada = loja") && sim("2 = \"ok\""));
        assert!(vale("sumiu = 1", &corrida).unwrap_err().contains("nenhuma etapa anterior"));
        assert!(vale("tipo > 3", &corrida).unwrap_err().contains("número"));
        assert!(vale("aprovado", &corrida).is_err() && vale("= sim", &corrida).is_err());
        let fluxo = Fluxo { etapas: vec![Etapa { campos: "a: data".into(), ..Default::default() }, Etapa { se: "sem operador".into(), ..Default::default() }], ..Default::default() };
        assert!(fluxo.erro_de_escrita().unwrap().starts_with("Etapa 1:"));
    }

    #[test]
    fn o_intervalo_se_escreve_em_minutos_ou_horas() {
        assert_eq!((ler_intervalo("30"), ler_intervalo("30 min"), ler_intervalo("2 h"), ler_intervalo("2h30"), ler_intervalo("1 hora")), (Some(30), Some(30), Some(120), Some(150), Some(60)));
        assert_eq!((ler_intervalo("2"), ler_intervalo("abc"), ler_intervalo(""), ler_intervalo("99999 h")), (None, None, None, None));
        assert_eq!((intervalo_escrito(30), intervalo_escrito(120), intervalo_escrito(150)), ("30 min".to_string(), "2 h".to_string(), "2 h 30 min".to_string()));
        let fluxo = Fluxo { com_hora: true, a_cada: Some(30), ultima_em: Some(1000), ..Default::default() };
        assert!(!fluxo.intervalo_chegou(1000 + 29 * 60) && fluxo.intervalo_chegou(1000 + 30 * 60));
        assert!(!Fluxo { com_hora: false, ..fluxo.clone() }.intervalo_chegou(u64::MAX) && !Fluxo { a_cada: None, ..fluxo }.intervalo_chegou(u64::MAX));
    }

    #[test]
    fn o_bot_guarda_e_esquece_lembrancas() {
        let mut b = bot("b1", "Redator");
        assert_eq!(b.lembrar("  O dono quer\n respostas curtas. "), Ok(1));
        assert_eq!(b.lembrar("o dono quer respostas CURTAS"), Ok(1), "a repetida não entra de novo");
        assert_eq!(b.lembrar("A loja fecha às 18h."), Ok(2));
        assert!(b.lembrar("   ").is_err());
        assert_eq!(b.memoria_escrita(), "1. O dono quer respostas curtas.\n2. A loja fecha às 18h.");
        // Pelo número, ou por um trecho que só uma tem.
        assert!(b.esquecer("9").is_err() && b.esquecer("0").is_err() && b.esquecer("nada disso").is_err());
        b.lembrar("A loja abre às 8h.").unwrap();
        assert!(b.esquecer("a loja").unwrap_err().contains("número"));
        assert_eq!(b.esquecer("fecha às 18"), Ok("A loja fecha às 18h.".to_string()));
        assert_eq!(b.esquecer("1."), Ok("O dono quer respostas curtas.".to_string()));
        assert_eq!(b.memoria, ["A loja abre às 8h."]);
        // O que não cabe é recusado, e a lembrança comprida é cortada.
        let comprida = "x".repeat(LEMBRANCA_NO_MAXIMO * 2);
        b.lembrar(&comprida).unwrap();
        assert_eq!(b.memoria[1].chars().count(), LEMBRANCA_NO_MAXIMO + 1);
        b.memoria = vec!["y".repeat(MEMORIA_DO_BOT - 3)];
        assert!(b.lembrar("mais uma").unwrap_err().contains("cheia"));
        assert_eq!(Bot::default().memoria_escrita(), "");
    }

    #[test]
    fn as_reservas_vao_em_ordem_e_a_volta_e_a_hora_do_provedor() {
        let reserva = |agente, modelo: Option<&str>| Reserva { agente, modelo: modelo.map(str::to_string) };
        let mut b = Bot { agente: Agente::Claude, reservas: vec![reserva(Agente::Codex, None), reserva(Agente::Claude, Some("haiku")), reserva(Agente::Codex, None)], ..Default::default() };
        // No agente dele, a primeira; numa reserva, a seguinte; a repetida do que bateu é pulada.
        assert_eq!(b.proxima_reserva_entre(Agente::Claude, None, |_| true), Some(0));
        b.na_reserva_desde = Some(1000);
        assert_eq!(b.proxima_reserva_entre(Agente::Codex, None, |_| true), Some(1));
        assert_eq!(b.proxima_reserva_entre(Agente::Claude, Some("haiku"), |_| true), Some(2));
        b.reservas.truncate(2);
        assert_eq!(b.proxima_reserva_entre(Agente::Claude, Some("haiku"), |_| true), None);
        // A reserva igual ao agente do bot não serve para o limite dele.
        let so_ela = Bot { agente: Agente::Claude, reservas: vec![reserva(Agente::Claude, None)], ..Default::default() };
        assert_eq!(so_ela.proxima_reserva_entre(Agente::Claude, None, |_| true), None);
        // A de um agente que não está instalado é pulada.
        let sem_codex = Bot { agente: Agente::Claude, reservas: vec![reserva(Agente::Codex, None), reserva(Agente::Claude, Some("haiku"))], ..Default::default() };
        assert_eq!(sem_codex.proxima_reserva_entre(Agente::Claude, None, |a| a != Agente::Codex), Some(1));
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
        // Cada dia liga e desliga: os sete viram "todo dia" (a lista vazia), e o último fica.
        let mut horario = Horario { hora: 8, minuto: 0, dias: vec![] };
        horario.trocar_dia(6);
        assert_eq!(horario.dias, [0, 1, 2, 3, 4, 5]);
        horario.trocar_dia(6);
        assert!(horario.dias.is_empty());
        horario.dias = vec![2];
        horario.trocar_dia(2);
        assert_eq!(horario.dias, [2]);
        horario.trocar_dia(0);
        assert_eq!(horario.dias, [0, 2]);
        // Em poucas letras: os seguidos numa faixa só, os soltos um a um.
        assert_eq!(horario.quando(), "seg., qua. às 08:00");
        assert_eq!((diario.quando().as_str(), uteis.quando().as_str()), ("às 08:30", "seg. a sex. às 08:00"));
        horario.dias = vec![5, 6];
        assert_eq!(horario.quando(), "sáb., dom. às 08:00");
        // O intervalo vale no lugar da hora que ficou guardada; desligado, o fluxo não diz nada.
        let mut fluxo = Fluxo { com_hora: true, horario: Some(uteis.clone()), a_cada: Some(30), ..Fluxo::default() };
        assert_eq!(fluxo.quando_roda().as_deref(), Some("a cada 30 min"));
        fluxo.a_cada = None;
        assert_eq!(fluxo.quando_roda().as_deref(), Some("seg. a sex. às 08:00"));
        fluxo.com_hora = false;
        assert_eq!(fluxo.quando_roda(), None);
        // A hora que passou com o Vitral fechado: um dia do horário entre a última e hoje.
        assert!(!diario.perdeu(0, 2) && !diario.perdeu(1, 2) && diario.perdeu(2, 2) && diario.perdeu(30, 2));
        // Última na sexta, hoje segunda (0): o sábado e o domingo não são dias úteis.
        assert!(!uteis.perdeu(3, 0));
        // Última na quinta, hoje segunda: a sexta passou em branco.
        assert!(uteis.perdeu(4, 0));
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
