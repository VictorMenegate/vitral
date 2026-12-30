//! As frentes no motor: abrir, dar a vez, guardar o resultado e entregar a leva à coordenadora. As
//! regras e os textos são puros e moram em `crate::frentes`.
//!
//! Uma frente é um chat comum com `Chat.frente`: roda pelo mesmo caminho dos outros, com o "Até
//! terminar" ligado e a lista do combinado. Fica fora da lista da esquerda enquanto a coordenadora
//! existir (`chats_da_lista`); quem a mostra é a pílula e os Detalhes da coordenadora.

use super::*;
use crate::ate_terminar::AteTerminar;
use crate::contas::limite::limite_no_erro;
use crate::frentes::{self as regras, Estado, Frente};

/// Quanto a leva, e a vez da pasta, esperam depois de você parar uma frente: dá tempo de você dizer a
/// ela o que mudar.
const ESPERA_DA_PARADA: u64 = 2 * 60;

/// Quanto a leva fica na fila de uma coordenadora parada antes de a rotina a entregar, em segundos.
const LEVA_PRESA: u64 = 60;

/// Quanto esperar depois de cada erro seguido de uma frente sem lista, em segundos.
const ESPERAS: [u64; 3] = [60, 5 * 60, 15 * 60];

/// O que a conversa diz quando você escreve para uma frente que ainda não pode trabalhar.
pub(super) const ESPERA_A_VEZ: &str = "Esta frente espera a vez: ela segue quando outra acabar.";

/// O que a frente que só lê ouve quando pede para mudar algo.
pub(super) const SO_LE: &str = "Esta frente só lê: responda com o texto do que achou, sem mudar nada e sem propor plano.";

/// Uma frente como a tela a mostra.
pub struct FrenteNaTela {
    pub id: String,
    pub titulo: String,
    pub agente: Agente,
    pub estado: Estado,
    /// Os itens fechados e quantos ao todo (zero sem lista).
    pub placar: (usize, usize),
    /// Tem um pedido na tela esperando você.
    pub espera_voce: bool,
    /// Quando começou, para o relógio.
    pub desde: u64,
}

impl Motor {
    // ---------- leitura ----------

    fn frentes_de<'a>(&'a self, de: &'a str) -> impl Iterator<Item = (&'a Chat, &'a Frente)> {
        self.chats.iter().filter_map(move |c| c.frente.as_ref().filter(|f| f.de == de).map(|f| (c, f)))
    }

    /// As frentes desta conversa, na ordem em que foram abertas: todas as da leva em curso e, sem
    /// leva em curso, nenhuma.
    pub fn frentes_na_tela(&self, de: &str) -> Vec<FrenteNaTela> {
        let mut frentes: Vec<FrenteNaTela> = self
            .frentes_de(de)
            .filter(|(_, f)| !f.entregue)
            .map(|(c, f)| FrenteNaTela {
                id: c.id.clone(),
                titulo: c.titulo.clone(),
                agente: c.agente,
                estado: f.estado,
                placar: c.ate_terminar.as_ref().map_or((0, 0), |l| (l.fechados(), l.total())),
                espera_voce: self.execucao(&c.id) == Execucao::EsperandoVoce,
                desde: f.comecou_em,
            })
            .collect();
        frentes.sort_by_key(|f| (self.chat_gravado(&f.id).and_then(|c| c.frente.as_ref()).map_or(0, |f| f.aberta_em), f.id.clone()));
        frentes
    }

    /// As que já entregaram, das mais novas para as mais antigas (id e título).
    pub fn frentes_entregues(&self, de: &str) -> Vec<(String, String)> {
        let mut prontas: Vec<(u64, String, String)> = self
            .frentes_de(de)
            .filter(|(c, f)| f.entregue && !c.arquivado)
            .map(|(c, f)| (f.terminou_em, c.id.clone(), c.titulo.clone()))
            .collect();
        prontas.sort_by(|a, b| b.cmp(a));
        prontas.into_iter().map(|(_, id, titulo)| (id, titulo)).collect()
    }

    /// A conversa que coordena esta frente, se ainda existe (id e título).
    pub fn coordenadora(&self, chat: &Chat) -> Option<(String, String)> {
        let de = &chat.frente.as_ref()?.de;
        self.chat_gravado(de).map(|c| (c.id.clone(), c.titulo.clone()))
    }

    /// Ainda há resultado a caminho para esta conversa.
    pub(super) fn tem_frente_aberta(&self, de: &str) -> bool {
        self.frentes_de(de).any(|(_, f)| !f.entregue)
    }

    /// Desde quando há trabalho em curso por esta conversa, também com a resposta dela já dada: as
    /// frentes que ela abriu, ou o agente que confere a lista dela. As listas, as abas e o celular a
    /// mostram rodando; a caixa segue livre para você, e olha só a resposta (`execucao`).
    pub fn trabalha_desde(&self, chat: &str) -> Option<u64> {
        let execucao = if self.conferindo_a_lista(chat) { self.execucao_real(chat) } else { self.execucao(chat) };
        match execucao {
            Execucao::Rodando { desde } => Some(desde),
            Execucao::Parado if self.ate_terminar.coordenam.contains(chat) => {
                self.frentes_de(chat).filter(|(_, f)| !f.entregue).map(|(_, f)| f.aberta_em).min()
            }
            _ => None,
        }
    }

    pub(super) fn anotar_coordenadoras(&mut self) {
        self.ate_terminar.coordenam = self.chats.iter().filter_map(|c| c.frente.as_ref()).filter(|f| f.aberta()).map(|f| f.de.clone()).collect();
    }

    /// A frente ainda espera a vez de começar.
    pub(super) fn espera_a_vez(&self, chat: &str) -> bool {
        self.chat_gravado(chat).and_then(|c| c.frente.as_ref()).is_some_and(|f| f.estado == Estado::Esperando)
    }

    /// A frente trabalha para outra conversa agora: fechar a aba dela não a para.
    pub fn trabalha_para_outra(&self, chat: &str) -> bool {
        self.chat_gravado(chat).and_then(|c| c.frente.as_ref()).is_some_and(Frente::aberta)
    }

    /// É uma frente que só pode ler agora.
    pub(super) fn frente_so_le(&self, chat: &str) -> bool {
        self.chat_gravado(chat).and_then(|c| c.frente.as_ref()).is_some_and(Frente::so_le)
    }

    /// Este chat é uma frente de `coordenadora`.
    pub(super) fn frente_de(&self, chat: &Chat, coordenadora: &str) -> bool {
        chat.frente.as_ref().is_some_and(|f| f.de == coordenadora)
    }

    /// Fica fora da lista e do sino: a frente com a coordenadora viva.
    pub(super) fn e_frente_guardada(&self, chat: &Chat) -> bool {
        chat.frente.as_ref().is_some_and(|f| self.chat_gravado(&f.de).is_some())
    }

    /// As frentes guardadas que têm um pedido na tela. O celular só mostra a lista das conversas: é por
    /// ela que você fica sabendo do pedido e responde.
    pub fn frentes_que_esperam_voce(&self) -> impl Iterator<Item = &Chat> {
        self.chats.iter().filter(|c| self.e_frente_guardada(c) && self.permissoes.iter().any(|p| p.chat == c.id))
    }

    /// O que o "Até terminar" e a frente acrescentam ao prompt de sistema do chat.
    pub(super) fn prompt_da_orquestra(&self, chat: &Chat) -> Option<String> {
        let frente = chat.frente.as_ref().filter(|f| f.aberta()).map(|f| regras::prompt(f.so_ler));
        let lista = chat.ate_terminar.as_ref().filter(|l| l.ligada()).map(|_| crate::ate_terminar::PROMPT.to_string());
        let partes: Vec<String> = [frente, lista].into_iter().flatten().collect();
        (!partes.is_empty()).then(|| partes.join("\n\n"))
    }

    // ---------- a ferramenta ----------

    /// `abrir_frente`. Devolve a chamada que não é daqui.
    pub(super) fn ferramenta_da_frente(&mut self, chat: &Chat, chamada: Chamada, cx: &mut Context<Self>) -> Result<(), Chamada> {
        if chamada.ferramenta != regras::FERRAMENTA {
            return Err(chamada);
        }
        let resposta = match self.abrir_frente(chat, &chamada.argumentos, cx) {
            Ok(texto) => Resposta::ok(texto),
            Err(erro) => Resposta::erro(erro),
        };
        let _ = chamada.resposta.try_send(resposta);
        Ok(())
    }

    fn abrir_frente(&mut self, chat: &Chat, argumentos: &Value, cx: &mut Context<Self>) -> Result<String, String> {
        if chat.frente.is_some() {
            return Err("Uma frente não abre outra: faça a sua parte e conte no repasse o que ainda falta dividir.".into());
        }
        if self.revisoes_do_par.contains_key(&chat.id) {
            return Err(super::ate_terminar::SO_CONFERE.into());
        }
        // Quem manda dividir é o usuário: nesta mensagem, ou antes (a conversa já coordena, ou está
        // em "Até terminar").
        if !self.voce_falou_por_ultimo(&chat.id) && self.frentes_de(&chat.id).next().is_none() && self.lista_ligada(&chat.id).is_none() {
            return Err("Só abro frentes quando o usuário pede. Diga a ele como você dividiria e encerre sua vez.".into());
        }
        let pedido = regras::ler_pedido(argumentos)?;
        if self.frentes_de(&chat.id).filter(|(_, f)| f.aberta()).count() >= regras::MAX_ABERTAS {
            return Err(format!("Já há {} frentes abertas: espere os resultados delas antes de abrir mais.", regras::MAX_ABERTAS));
        }
        let desde = self.chat_gravado(&chat.id).map_or(0, |c| ultima_sua(&c.itens));
        if self.frentes_de(&chat.id).filter(|(_, f)| f.aberta_em >= desde).count() >= regras::MAX_SEM_VOCE {
            return Err(format!(
                "Já foram {} frentes desde a última mensagem do usuário. Feche com o que elas trouxeram e conte a ele o que falta.",
                regras::MAX_SEM_VOCE
            ));
        }
        if !pedido.so_ler && self.permissao_de(chat) == "plan" {
            return Err("Esta conversa está em Planejar: daqui só saem frentes de leitura (so_ler).".into());
        }
        let pasta = match &pedido.pasta {
            None => chat.cwd.clone(),
            Some(pasta) => match (pasta.strip_prefix("~/"), dirs::home_dir()) {
                (Some(resto), Some(casa)) => casa.join(resto),
                _ => chat.cwd.join(pasta),
            },
        };
        let agente = pedido.agente.unwrap_or(chat.agente);
        if !agente.instalado() {
            return Err(format!("O {} não está instalado neste computador. Os que estão: {}.", agente.nome(), regras::nomes(&Agente::instalados())));
        }
        let id = self.novo_chat(Some(&pasta), &format!("frente:{}", chat.id), cx)?;
        let titulo = conversas::titulo_do_chat_aberto(&pedido.titulo, &pedido.pedido);
        let agora = agora();
        let (economia, permissao) = (chat.economia, chat.permissao.clone());
        // Com outro agente, o modelo e o esforço que ele tem nas Configurações.
        let (modelo_dele, esforco_dele) = padrao_das_novas(&self.config, agente);
        if let Some(c) = self.chat_mut(&id) {
            c.titulo = titulo.clone();
            // O título é o da coordenadora: o gerado não passa por cima.
            c.titulo_desfeito = true;
            (c.agente, c.economia, c.permissao) = (agente, economia, permissao);
            (c.modelo, c.esforco) = (pedido.modelo.clone().or(modelo_dele), esforco_dele);
            c.permitidas = chat.permitidas.clone();
            if agente == chat.agente {
                c.modelo = pedido.modelo.or_else(|| chat.modelo.clone());
                (c.esforco, c.conta, c.conta_codex) = (chat.esforco.clone(), chat.conta.clone(), chat.conta_codex.clone());
            }
            c.ate_terminar = (!pedido.so_ler).then(|| AteTerminar::do_contrato(&pedido.pronto_quando, agora));
            c.frente = Some(Frente { de: chat.id.clone(), so_ler: pedido.so_ler, pedido: pedido.pedido, aberta_em: agora, ..Frente::default() });
        }
        self.registrar("chat", &chat.id, &id, &format!("{}: abriu a frente \"{titulo}\"", chat.titulo));
        self.dar_a_vez(cx);
        let situacao = if self.espera_a_vez(&id) { "espera a vez" } else { "já trabalhando" };
        self.salvar();
        cx.notify();
        Ok(format!(
            "Frente \"{titulo}\" aberta (chat {id}), {situacao}, com {}. Abra agora as outras desta leva, se houver, e encerre sua vez: os \
             resultados chegam juntos, numa mensagem, quando a última acabar. Não fique conferindo nem faça a parte dela.",
            agente.nome()
        ))
    }

    // ---------- a vez ----------

    /// As que podem começar agora. Além das que rodam, seguram a vez a que você arquivou com a resposta
    /// ainda andando e a que você acabou de parar: a próxima não começa por cima do que ela deixou no
    /// meio enquanto você escreve o que mudar.
    fn podem_comecar(&self) -> Vec<String> {
        let agora = agora();
        let vez = |c: &Chat| {
            let f = c.frente.as_ref()?;
            let rodando = match f.estado {
                Estado::Esperando if !c.arquivado && c.continua_em.is_none() => false,
                Estado::Rodando if !c.arquivado || self.com_turno(&c.id) => true,
                Estado::Parada if !c.arquivado && acabou_de_parar(f, agora) => true,
                _ => return None,
            };
            Some(regras::Vez { id: c.id.clone(), rodando, so_ler: f.so_ler, pasta: c.cwd.clone(), aberta_em: f.aberta_em })
        };
        let vezes: Vec<regras::Vez> = self.chats.iter().filter_map(vez).collect();
        regras::podem_comecar(&vezes, self.config.frentes_por_vez as usize)
    }

    /// Começa as que podem começar agora.
    pub(super) fn dar_a_vez(&mut self, cx: &mut Context<Self>) {
        for id in self.podem_comecar() {
            // A anterior pode ter caído ao abrir e já ter dado a vez a esta.
            if self.espera_a_vez(&id) {
                self.comecar_frente(&id, cx);
            }
        }
        self.anotar_coordenadoras();
    }

    /// A frente passa a trabalhar. O pedido da coordenadora, se ainda não entrou, sai para ir na frente
    /// do que mais houver.
    fn com_a_vez(&mut self, id: &str) -> Option<Entrada> {
        let (de, pedido) = self.chat_mut(id)?.frente.as_mut().map(|f| {
            (f.estado, f.comecou_em) = (Estado::Rodando, agora());
            (f.de.clone(), std::mem::take(&mut f.pedido))
        })?;
        (!pedido.is_empty()).then(|| self.pedido_da_coordenadora(de, pedido))
    }

    fn pedido_da_coordenadora(&self, de: String, texto: String) -> Entrada {
        let quem = match self.chat_gravado(&de) {
            Some(c) => format!("chat {} \"{}\"", c.id, c.titulo),
            None => "coordenadora".into(),
        };
        Entrada { de: Some(quem), texto, remetente: Some(de), ..Default::default() }
    }

    fn comecar_frente(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(pedido) = self.com_a_vez(id) {
            self.filas.entry(id.to_string()).or_default().insert(0, pedido);
        }
        if self.tem_pronta(id) {
            self.entregar_fila(id, cx);
        } else if !self.com_turno(id) {
            // Você mandou continuar a que tinha parado: ela retoma a lista dela.
            self.seguir_a_lista(id, false, "", cx);
        }
    }

    /// Um turno vai abrir neste chat. A frente só trabalha na vez dela, com o pedido da coordenadora na
    /// frente das `mensagens`: nada do que chega fura a fila da pasta. A que tinha parado sem entregar
    /// volta para a fila, venha de onde vier o que a acorda, e a hora marcada dela cai, como em qualquer
    /// conversa que começa um turno. Quem revisa só lê, e não espera.
    pub(super) fn chegou_a_vez(&mut self, chat_id: &str, mensagens: &mut Vec<Entrada>) -> bool {
        if self.revisoes_do_par.contains_key(chat_id) || self.revisando.contains_key(chat_id) {
            return true;
        }
        let Some(c) = self.chat_mut(chat_id).filter(|c| c.frente.as_ref().is_some_and(|f| !f.entregue && f.estado != Estado::Rodando)) else {
            return true;
        };
        c.continua_em = None;
        if let Some(f) = c.frente.as_mut() {
            f.estado = Estado::Esperando;
        }
        self.anotar_coordenadoras();
        if !self.podem_comecar().iter().any(|id| id == chat_id) {
            return false;
        }
        if let Some(pedido) = self.com_a_vez(chat_id) {
            mensagens.insert(0, pedido);
        }
        true
    }

    // ---------- o fim ----------

    /// No fim de uma resposta que a lista não cuidou: a frente sem lista termina com o que disse, ou
    /// tenta de novo depois de um erro. Devolve se cuidou do fim.
    pub(super) fn fim_da_frente(&mut self, chat_id: &str, erro: bool, texto: &str, cx: &mut Context<Self>) -> bool {
        let Some(c) = self.chat_gravado(chat_id).filter(|c| c.frente.as_ref().is_some_and(|f| f.estado == Estado::Rodando)) else {
            return false;
        };
        if let Some(estado) = regras::parada_pela_lista(c.ate_terminar.as_ref()) {
            return self.frente_terminou(chat_id, estado, cx);
        }
        if !erro {
            // Perguntou algo a outra conversa: o resultado dela vem depois da resposta.
            return self.espera_resposta(chat_id) || self.frente_terminou(chat_id, Estado::Pronta, cx);
        }
        let trabalhou = self.chat_gravado(chat_id).is_some_and(|c| crate::ate_terminar::trabalhou(&c.itens));
        let plano = limite_no_erro(texto).is_some().then(|| self.chat_gravado(chat_id).and_then(|c| self.volta_do_plano(c)).unwrap_or(agora() + ESPERAS[2]));
        let quando = self.chat_mut(chat_id).and_then(|c| c.frente.as_mut()).and_then(|f| match plano {
            Some(quando) => crate::ate_terminar::ainda_cabe(&mut f.plano, trabalhou).then_some(quando),
            None => {
                let espera = ESPERAS.get(f.erros as usize).filter(|_| !falha_de_login(texto))?;
                f.erros += 1;
                Some(agora() + espera)
            }
        });
        match quando {
            Some(quando) => {
                self.mudar_retomada(chat_id, Some(quando), cx);
                true
            }
            None => self.frente_terminou(chat_id, Estado::ComErro, cx),
        }
    }

    /// A frente acabou (bem ou mal): guarda o repasse, dá a vez à próxima e, se era a última da
    /// leva, entrega tudo. Devolve se era uma frente aberta.
    pub(super) fn frente_terminou(&mut self, chat_id: &str, estado: Estado, cx: &mut Context<Self>) -> bool {
        let Some(c) = self.chat_mut(chat_id) else {
            return false;
        };
        let repasse = ultima_fala(&c.itens);
        let Some(f) = c.frente.as_mut().filter(|f| f.aberta()) else {
            return false;
        };
        (f.estado, f.terminou_em, f.repasse) = (estado, agora(), repasse);
        let de = f.de.clone();
        self.dar_a_vez(cx);
        self.entregar_a_leva(&de, false, cx);
        self.salvar();
        cx.notify();
        true
    }

    /// Você escreveu para a frente: a que ainda não entregou volta para a fila da vez, porque outra pode
    /// estar escrevendo na pasta dela, e a leva a espera. A que já entregou agora é uma conversa sua.
    pub(super) fn frente_voltou(&mut self, chat_id: &str) {
        let Some(f) = self.chat_mut(chat_id).and_then(|c| c.frente.as_mut()) else {
            return;
        };
        (f.erros, f.plano) = (0, 0);
        if !f.entregue {
            if !f.aberta() {
                f.estado = Estado::Esperando;
                self.anotar_coordenadoras();
            }
            return;
        }
        // Parada antes de começar: o pedido dela vai na frente do que você escreveu.
        let (de, pedido) = (f.de.clone(), std::mem::take(&mut f.pedido));
        if !pedido.is_empty() {
            let entrada = self.pedido_da_coordenadora(de, pedido);
            self.filas.entry(chat_id.to_string()).or_default().insert(0, entrada);
        }
    }

    /// A coordenadora escreveu para uma frente dela (`mensagem_para_chat`). A que espera a vez recebe
    /// o texto junto com o pedido; a que já parou volta para a espera da vez, porque outra pode estar
    /// escrevendo na pasta dela, e responde numa leva nova. A que você parou só volta depois de você
    /// falar com a coordenadora. Devolve o que dizer a ela, ou `None` quando a mensagem segue o caminho
    /// comum: não é frente dela, ou está trabalhando.
    pub(super) fn pedir_mais_a_frente(&mut self, coordenadora: &str, chat_id: &str, texto: &str, cx: &mut Context<Self>) -> Option<Resposta> {
        let f = self.chat_gravado(chat_id)?.frente.as_ref().filter(|f| f.de == coordenadora && f.estado != Estado::Rodando)?;
        if f.estado == Estado::Parada && !self.voce_falou_desde(coordenadora, f.terminou_em) {
            return Some(Resposta::erro("O usuário parou esta frente: não a retome nem refaça a parte dela sem ele pedir. Siga com o resto."));
        }
        let c = self.chat_mut(chat_id)?;
        let f = c.frente.as_mut()?;
        let esperava = f.estado == Estado::Esperando;
        if !f.pedido.is_empty() {
            f.pedido.push_str("\n\n");
        }
        f.pedido.push_str(texto);
        if !esperava {
            (f.estado, f.entregue, f.erros, f.plano, f.aberta_em) = (Estado::Esperando, false, 0, 0, agora());
            if let Some(lista) = c.ate_terminar.as_mut().filter(|l| l.ligada()) {
                lista.voce_voltou();
            }
        }
        self.dar_a_vez(cx);
        self.salvar();
        cx.notify();
        Some(Resposta::ok(match (esperava, self.espera_a_vez(chat_id)) {
            (true, _) => "A frente ainda espera a vez: o texto entrou no pedido dela.",
            (false, true) => "A frente recebeu e espera a vez; o resultado chega aqui quando ela acabar. Encerre sua vez.",
            (false, false) => "A frente recebeu e voltou a trabalhar; o resultado chega aqui quando ela acabar. Encerre sua vez.",
        }))
    }

    /// Entrega o resultado da leva, quando nenhuma dela trabalha mais. `parou_todas`: você parou todas de
    /// uma vez, e não há o que esperar.
    fn entregar_a_leva(&mut self, de: &str, parou_todas: bool, cx: &mut Context<Self>) {
        let agora = agora();
        let segura = |c: &Chat, f: &Frente| !(parou_todas || c.arquivado) && acabou_de_parar(f, agora);
        let falta = self.frentes_de(de).filter(|(_, f)| !f.entregue).any(|(c, f)| f.aberta() || segura(c, f));
        if falta || self.chat_gravado(de).is_none() {
            return;
        }
        let mut leva: Vec<(&Chat, &Frente)> = self.frentes_de(de).filter(|(_, f)| !f.entregue).collect();
        if leva.is_empty() {
            return;
        }
        leva.sort_by_key(|(_, f)| f.aberta_em);
        let resultados: Vec<regras::Resultado> = leva
            .iter()
            .map(|(c, f)| regras::Resultado { id: &c.id, titulo: &c.titulo, pasta: conversas::com_til(&c.cwd), frente: f, lista: c.ate_terminar.as_ref() })
            .collect();
        let (texto, extra) = regras::entrega_da_leva(&resultados);
        // Parada por você (a leva inteira, ou a própria coordenadora): ela fica sabendo na sua próxima
        // mensagem, e não recomeça a trabalhar logo depois de você mandar parar. Nem pela lista dela. Se
        // você falou com ela depois de parar a última, ela já segue no que você disse, e o resultado entra
        // como os outros.
        let ultima = leva.iter().map(|(_, f)| f.terminou_em).max().unwrap_or(0);
        let paradas = leva.iter().all(|(_, f)| f.estado == Estado::Parada) && !self.voce_falou_desde(de, ultima);
        let nota = parou_todas || paradas || self.voce_a_parou(de);
        let ids: Vec<String> = leva.iter().map(|(c, _)| c.id.clone()).collect();
        for c in self.chats.iter_mut().filter(|c| ids.contains(&c.id)) {
            if let Some(f) = c.frente.as_mut() {
                f.entregue = true;
                f.repasse.clear();
            }
        }
        if nota {
            self.avisar(de, "As frentes pararam ou terminaram; o que elas deixaram entra com a sua próxima mensagem.", false);
            self.pausar_a_lista(de, cx);
        }
        self.entregar_entrada(de, Entrada { de: Some(regras::REMETENTE.into()), texto, extra, nota, ..Entrada::default() }, cx);
    }

    /// O `/clear` da coordenadora: as frentes dela param e vão para as Arquivadas, sem entregar nada a
    /// uma conversa que não sabe mais delas, nem o que já esperava na fila.
    pub(super) fn soltar_as_frentes(&mut self, de: &str, cx: &mut Context<Self>) {
        if let Some(fila) = self.filas.get_mut(de) {
            fila.retain(|e| !e_a_leva(e));
            if fila.is_empty() {
                self.filas.remove(de);
            }
        }
        if self.frentes_de(de).next().is_none() {
            return;
        }
        for f in self.chats.iter_mut().filter_map(|c| c.frente.as_mut()).filter(|f| f.de == de && !f.aberta()) {
            f.entregue = true;
        }
        let abertas: Vec<String> = self.frentes_de(de).filter(|(_, f)| f.aberta()).map(|(c, _)| c.id.clone()).collect();
        for c in self.chats.iter_mut().filter(|c| abertas.contains(&c.id)) {
            if let Some(f) = c.frente.as_mut() {
                (f.estado, f.entregue) = (Estado::Parada, true);
            }
            c.ate_terminar = None;
            c.continua_em = None;
        }
        for id in &abertas {
            self.parar(id, cx);
        }
        for c in self.chats.iter_mut().filter(|c| c.frente.as_ref().is_some_and(|f| f.de == de)) {
            c.arquivado = true;
        }
        self.dar_a_vez(cx);
    }

    /// "Parar todas", na pílula das frentes.
    pub fn parar_frentes(&mut self, de: &str, cx: &mut Context<Self>) {
        let abertas: Vec<String> = self.frentes_de(de).filter(|(_, f)| f.aberta()).map(|(c, _)| c.id.clone()).collect();
        // Primeiro as marcas: parar a primeira não pode dar a vez à que esperava.
        for c in self.chats.iter_mut().filter(|c| abertas.contains(&c.id)) {
            let repasse = ultima_fala(&c.itens);
            if let Some(f) = c.frente.as_mut() {
                (f.estado, f.terminou_em, f.repasse) = (Estado::Parada, agora(), repasse);
            }
            if let Some(lista) = c.ate_terminar.as_mut() {
                lista.pausada = true;
            }
            c.continua_em = None;
        }
        for id in &abertas {
            self.parar(id, cx);
        }
        // Nesta ordem: entregues, elas já não seguram a pasta de quem espera a vez.
        self.entregar_a_leva(de, true, cx);
        self.dar_a_vez(cx);
        self.salvar();
        cx.notify();
    }

    /// A coordenadora saiu do Vitral: as frentes dela vão para as Arquivadas, em vez de aparecerem
    /// todas de uma vez na lista.
    pub(super) fn arquivar_as_frentes_de(&mut self, de: &str) {
        let trabalhando: Vec<String> = self.frentes_de(de).filter(|(c, _)| self.com_turno(&c.id)).map(|(c, _)| c.id.clone()).collect();
        for c in self.chats.iter_mut().filter(|c| c.frente.as_ref().is_some_and(|f| f.de == de)) {
            if let Some(f) = c.frente.as_mut().filter(|f| f.estado == Estado::Esperando) {
                f.estado = Estado::Parada;
            }
            c.arquivado = !trabalhando.contains(&c.id);
        }
    }

    /// Na rotina: a frente que o Vitral fechado cortou continua, quem esperava ganha a vez e a leva
    /// que ficou pronta (uma frente apagada, uma parada por você) é entregue.
    pub(super) fn cuidar_das_frentes(&mut self, cx: &mut Context<Self>) {
        // A que você arquivou não trabalha mais para ninguém.
        let arquivadas: Vec<String> = self
            .chats
            .iter()
            .filter(|c| c.arquivado && c.frente.as_ref().is_some_and(Frente::aberta) && !self.com_turno(&c.id))
            .map(|c| c.id.clone())
            .collect();
        for c in self.chats.iter_mut().filter(|c| arquivadas.contains(&c.id)) {
            let repasse = ultima_fala(&c.itens);
            if let Some(f) = c.frente.as_mut() {
                (f.estado, f.terminou_em, f.repasse) = (Estado::Parada, agora(), repasse);
            }
        }
        let ociosas: Vec<(String, bool)> = self
            .chats
            .iter()
            .filter(|c| c.frente.as_ref().is_some_and(|f| f.estado == Estado::Rodando) && self.ninguem_nela(c) && !self.espera_resposta(&c.id))
            // A que tem lista é da rotina da lista, menos sem a pasta: aí o pedido dela nunca entra.
            .filter(|c| !c.ate_terminar.as_ref().is_some_and(AteTerminar::segue) || !c.cwd.is_dir())
            .map(|c| (c.id.clone(), c.turno_aberto && c.cwd.is_dir() && !continuava_da_queda(&c.itens)))
            .collect();
        for (id, cortada) in ociosas {
            if cortada {
                self.continuar(&id, texto_de_continuar_da_queda(), cx);
            } else if self.tem_pronta(&id) {
                self.entregar_fila(&id, cx);
            }
            // Entrou, ou caiu ao abrir com a nova tentativa já marcada.
            if !self.chat_gravado(&id).is_some_and(|c| self.ninguem_nela(c)) {
                continue;
            }
            let caiu = matches!(self.execucao_real(&id), Execucao::Erro(_)) || self.tem_pronta(&id);
            let pronta = !caiu && self.chat_gravado(&id).is_some_and(|c| !c.turno_aberto && respondeu(c));
            self.frente_terminou(&id, if pronta { Estado::Pronta } else { Estado::ComErro }, cx);
        }
        self.dar_a_vez(cx);
        let coordenadoras: HashSet<String> = self.chats.iter().filter_map(|c| c.frente.as_ref()).filter(|f| !f.entregue).map(|f| f.de.clone()).collect();
        for de in coordenadoras {
            self.entregar_a_leva(&de, false, cx);
        }
        self.soltar_levas_presas(cx);
    }

    /// A leva que ficou na fila de uma coordenadora parada (o Vitral fechou antes de ela entrar) entra
    /// agora: sem lista, a conversa não teria quem a acordasse. A que caiu duas vezes seguidas na mesma
    /// resposta, e a que você parou, esperam você.
    fn soltar_levas_presas(&mut self, cx: &mut Context<Self>) {
        let agora = agora();
        let presas: Vec<(String, bool)> = self
            .filas
            .iter()
            .filter(|(_, fila)| fila.iter().any(|e| !e.nota && e_a_leva(e)))
            .filter_map(|(id, _)| self.chat_gravado(id))
            .filter(|c| !c.arquivado && agora.saturating_sub(c.atualizado_em) >= LEVA_PRESA && self.ninguem_nela(c) && !self.voce_a_parou(&c.id))
            .filter(|c| c.agente.instalado() && c.cwd.is_dir() && !(c.turno_aberto && continuava_da_queda(&c.itens)))
            .map(|c| (c.id.clone(), c.turno_aberto))
            .collect();
        for (id, cortada) in presas {
            if cortada {
                self.continuar(&id, texto_de_continuar_da_queda(), cx);
            } else {
                self.entregar_fila(&id, cx);
            }
        }
    }
}

/// Você a parou há pouco, e pode estar escrevendo o que ela deve mudar.
fn acabou_de_parar(f: &Frente, agora: u64) -> bool {
    f.estado == Estado::Parada && !f.entregue && agora.saturating_sub(f.terminou_em) < ESPERA_DA_PARADA
}

/// Ela respondeu ao pedido de agora: a resposta a um pedido anterior não conta.
fn respondeu(chat: &Chat) -> bool {
    let desde = chat.frente.as_ref().map_or(0, |f| f.comecou_em);
    chat.itens.iter().rev().take_while(|i| i.em() >= desde).any(|i| matches!(i, Item::Assistente { .. }))
}

/// É o resultado das frentes, que o Vitral entrega à coordenadora.
pub(super) fn e_a_leva(entrada: &Entrada) -> bool {
    entrada.de.as_deref() == Some(regras::REMETENTE)
}

/// Quando você falou pela última vez na conversa (0: nunca).
pub(super) fn ultima_sua(itens: &[Item]) -> u64 {
    itens.iter().rev().find(|i| matches!(i, Item::Usuario { .. })).map_or(0, Item::em)
}

/// Você parou a conversa e ainda não voltou a ela, pelo que ela mesma guarda: a marca do Parar vive só na
/// memória, e some ao trocar a conversa do painel. Com a lista ligada, quem diz é a lista: o "Continuar"
/// dela a solta sem nada entrar na conversa.
pub(super) fn parada_por_voce(chat: &Chat) -> bool {
    match chat.ate_terminar.as_ref().filter(|l| l.ligada()) {
        Some(lista) => lista.pausada,
        None => interrompida(&chat.itens),
    }
}

/// Você parou a última resposta, e nada entrou na conversa depois: revisar o que ela já tinha feito não
/// a retoma.
fn interrompida(itens: &[Item]) -> bool {
    let mut depois = itens.iter().rev().take_while(|i| matches!(i, Item::Aviso { .. } | Item::Revisao { .. }));
    depois.any(|i| matches!(i, Item::Aviso { texto, .. } if texto == INTERROMPIDO))
}

/// O que a frente disse por último, cortado no que cabe.
fn ultima_fala(itens: &[Item]) -> String {
    itens
        .iter()
        .rev()
        .find_map(|i| match i {
            Item::Assistente { texto, .. } if !texto.trim().is_empty() => Some(regras::cortar_repasse(texto)),
            _ => None,
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod testes {
    use super::*;

    fn sua(em: u64) -> Item {
        Item::Usuario { texto: "divide".into(), anexos: Vec::new(), ultrathink: false, ultracode: false, em, marca: None }
    }

    fn aviso(texto: &str) -> Item {
        Item::Aviso { texto: texto.into(), erro: false, em: 9 }
    }

    /// O teto das frentes conta da sua última mensagem, e não do começo da conversa.
    #[test]
    fn acha_a_sua_ultima_mensagem() {
        let leva = Item::Entrega { de: "Frentes".into(), texto: "2 frentes terminaram.".into(), em: 8 };
        assert_eq!(ultima_sua(&[sua(3), sua(5), leva.clone()]), 5);
        assert_eq!(ultima_sua(&[leva]), 0);
    }

    #[test]
    fn a_conversa_que_voce_parou_continua_parada_ate_algo_entrar() {
        let fala = Item::Assistente { texto: "fiz metade".into(), em: 4 };
        let parada = [sua(3), fala.clone(), aviso(INTERROMPIDO), aviso("As frentes pararam ou terminaram.")];
        assert!(interrompida(&parada));
        assert!(!interrompida(&[parada.as_slice(), &[sua(10)]].concat()), "você voltou");
        assert!(!interrompida(&[sua(3), fala, aviso("Tentando de novo.")]));
        let revisao = Item::Revisao { de: Agente::Codex, texto: "faltou o teste".into(), em: 11, mandada: false };
        assert!(interrompida(&[parada.as_slice(), &[revisao]].concat()), "você só pediu a revisão");
    }

    /// "Continuar", na pílula de quem espera as frentes, não põe nada na conversa: o "Interrompido." segue
    /// por último, e o resultado delas entra assim mesmo.
    #[test]
    fn com_a_lista_ligada_quem_diz_que_parou_e_ela() {
        let mut c = Chat::novo("c".into(), "Coordenadora", PathBuf::from("/tmp"));
        c.itens = vec![sua(3), aviso(INTERROMPIDO)];
        assert!(parada_por_voce(&c));
        let mut lista = AteTerminar { pausada: true, ..AteTerminar::nova(1) };
        c.ate_terminar = Some(lista.clone());
        assert!(parada_por_voce(&c));
        lista.voce_voltou();
        c.ate_terminar = Some(lista.clone());
        assert!(!parada_por_voce(&c));
        c.ate_terminar = Some(AteTerminar { fechou_em: 9, ..lista });
        assert!(parada_por_voce(&c), "a que fechou não manda mais na conversa");
    }

    #[test]
    fn a_que_voce_acabou_de_parar_segura_a_pasta_so_um_pouco() {
        let parada = Frente { estado: Estado::Parada, terminou_em: 1_000, ..Frente::default() };
        assert!(acabou_de_parar(&parada, 1_000 + ESPERA_DA_PARADA - 1));
        assert!(!acabou_de_parar(&parada, 1_000 + ESPERA_DA_PARADA));
        assert!(!acabou_de_parar(&Frente { entregue: true, ..parada.clone() }, 1_001), "a leva já foi");
        assert!(!acabou_de_parar(&Frente { estado: Estado::Pronta, ..parada }, 1_001));
    }

    #[test]
    fn a_resposta_a_um_pedido_anterior_nao_conta() {
        let mut c = Chat::novo("f".into(), "Página", PathBuf::from("/tmp"));
        c.frente = Some(Frente { estado: Estado::Rodando, comecou_em: 10, ..Frente::default() });
        c.itens = vec![Item::Assistente { texto: "a de antes".into(), em: 5 }, aviso("Interrompido.")];
        assert!(!respondeu(&c));
        c.itens.push(Item::Assistente { texto: "a de agora".into(), em: 12 });
        assert!(respondeu(&c));
    }
}
