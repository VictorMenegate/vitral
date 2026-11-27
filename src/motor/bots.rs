//! O time no motor (`crate::bots`): os bots e o chat de cada um, o pedido de um bot a outro, os
//! canais, os fluxos (as etapas, a aprovação e a hora marcada) e o modelo reserva.
//!
//! Tudo anda pelas peças que os chats já tinham: o bot conversa num chat comum (com as instruções
//! dele no prompt de sistema), o pedido vai pela fila do chat (`entregar_entrada`), com o freio de
//! ciclo entre dois chats, e a resposta é o texto final do turno. O que liga um turno ao canal ou
//! ao fluxo que o pediu é o `de` da entrada ("canal <id> …", "fluxo <id> …", "pedido …"): no fim
//! do turno, `fim_de_turno_do_time` lê as entradas dele e leva a resposta para onde ela é
//! esperada.

use super::*;
use crate::bots::{Bot, Canal, Corrida, EstadoDaCorrida, Etapa, Fala, Fluxo, Time, citados, pedido_da_etapa, pedido_do_canal, uma_linha};

/// O modo de permissão de um bot solto.
const SEM_PERGUNTAR: &str = "bypassPermissions";

/// De quem é a entrada, pelo `de` dela.
#[derive(Debug, PartialEq)]
enum Origem<'a> {
    Canal(&'a str),
    Fluxo(&'a str),
    /// O pedido de outro chat a um bot (`pedir_ao_bot`): a resposta volta para quem pediu.
    Pedido,
}

fn origem_da_entrada(de: &str) -> Option<Origem<'_>> {
    if let Some(resto) = de.strip_prefix("canal ") {
        return resto.split_whitespace().next().map(Origem::Canal);
    }
    if let Some(resto) = de.strip_prefix("fluxo ") {
        return resto.split_whitespace().next().map(Origem::Fluxo);
    }
    de.starts_with("pedido ").then_some(Origem::Pedido)
}

/// O erro é o plano no limite (e não um erro qualquer do turno).
fn erro_de_limite(erro: &str) -> bool {
    let baixo = erro.to_lowercase();
    baixo.contains("limit") || baixo.contains("quota") || baixo.contains("limite")
}

impl Motor {
    pub fn time(&self) -> &Time {
        &self.time
    }

    pub(super) fn salvar_time(&self) {
        if self.somente_leitura.is_some() {
            return;
        }
        if let Err(erro) = self.dados.salvar_time(&self.time) {
            eprintln!("vitral: não salvou o time: {erro:#}");
        }
    }

    /// O time mudou: vai para o disco na próxima passada de `gravar_sujos`.
    fn time_mudou(&mut self, cx: &mut Context<Self>) {
        self.time_sujo = true;
        cx.notify();
    }

    // ---------- bots ----------

    pub fn novo_bot(&mut self, cx: &mut Context<Self>) -> String {
        let usados: Vec<&str> = self.time.bots.iter().map(|b| b.nome.as_str()).collect();
        let nome = self.time.nome_livre("Bot", &usados);
        let bot = Bot { id: crate::modelo::novo_id(), nome, agente: self.config.agente_padrao, ..Default::default() };
        let id = bot.id.clone();
        self.time.bots.push(bot);
        self.time_mudou(cx);
        id
    }

    /// Muda um bot. O que mudou e vale no chat dele (o nome, o agente e o modelo) passa para lá.
    pub fn mudar_bot(&mut self, id: &str, f: impl FnOnce(&mut Bot), cx: &mut Context<Self>) {
        let Some(bot) = self.time.bots.iter_mut().find(|b| b.id == id) else {
            return;
        };
        let antes = (bot.nome.clone(), bot.agente, bot.modelo.clone());
        f(bot);
        let depois = (bot.nome.clone(), bot.agente, bot.modelo.clone());
        let chat = bot.chat.clone();
        if let Some(chat) = chat.filter(|_| antes != depois) {
            if antes.0 != depois.0 {
                self.mudar_chat(&chat, |c| c.titulo = depois.0.clone(), cx);
            }
            if (antes.1, &antes.2) != (depois.1, &depois.2) {
                self.definir_agente(&chat, depois.1, depois.2, cx);
            }
        }
        self.time_mudou(cx);
    }

    /// Apaga o bot. O chat dele fica na lista, como um chat comum; os canais e as etapas que o
    /// citavam ficam sem ele.
    pub fn apagar_bot(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(posicao) = self.time.bots.iter().position(|b| b.id == id) else {
            return;
        };
        let bot = self.time.bots.remove(posicao);
        if let Some(chat) = bot.chat {
            self.mudar_chat(&chat, |c| c.bot = None, cx);
        }
        for canal in &mut self.time.canais {
            canal.bots.retain(|b| b != id);
        }
        self.time_mudou(cx);
        self.salvar_time();
    }

    /// O chat do bot: o que ele já tem (se ainda existe e não foi arquivado) ou um novo, na pasta,
    /// com o agente e o modelo dele.
    pub fn chat_do_bot(&mut self, id: &str, cx: &mut Context<Self>) -> Result<String, String> {
        let bot = self.time.bot(id).cloned().ok_or("Esse bot não existe mais.")?;
        if let Some(chat) = bot.chat.as_deref().filter(|c| self.chat_gravado(c).is_some_and(|c| !c.arquivado && c.bot.as_deref() == Some(id))) {
            return Ok(chat.to_string());
        }
        let chat = self.novo_chat(bot.pasta.as_deref(), &format!("bot:{id}"), cx)?;
        if let Some(c) = self.chat_mut(&chat) {
            c.titulo = bot.nome.clone();
            c.agente = bot.agente;
            c.modelo = bot.modelo.clone();
            c.bot = Some(id.to_string());
        }
        if let Some(b) = self.time.bots.iter_mut().find(|b| b.id == id) {
            b.chat = Some(chat.clone());
        }
        self.salvar();
        self.salvar_time();
        cx.notify();
        Ok(chat)
    }

    /// O bot de um chat (o chat aponta para ele, e ele ainda existe).
    pub fn bot_do_chat(&self, chat: &Chat) -> Option<&Bot> {
        chat.bot.as_deref().and_then(|id| self.time.bot(id))
    }

    /// O modo de permissão que o bot do chat impõe: o solto roda sem perguntar.
    pub(super) fn permissao_do_bot(&self, chat: &Chat) -> Option<String> {
        self.bot_do_chat(chat).filter(|b| b.solto).map(|_| SEM_PERGUNTAR.to_string())
    }

    /// O que o time acrescenta ao prompt de sistema do chat: para o chat de um bot, quem ele é,
    /// as instruções dele e os colegas; para os outros, só que o time existe.
    pub(super) fn prompt_do_time(&self, chat: &Chat) -> Option<String> {
        if self.time.bots.is_empty() {
            return None;
        }
        let colegas = |menos: Option<&str>| -> String {
            self.time
                .bots
                .iter()
                .filter(|b| Some(b.id.as_str()) != menos)
                .map(|b| match uma_linha(&b.instrucoes, 140) {
                    resumo if resumo.is_empty() => format!("- {}", b.nome),
                    resumo => format!("- {}: {resumo}", b.nome),
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        Some(match self.bot_do_chat(chat) {
            Some(bot) => crate::prompts::do_bot(&bot.nome, &bot.instrucoes, &colegas(Some(&bot.id))),
            None => crate::prompts::do_time(&colegas(None)),
        })
    }

    // ---------- as ferramentas do time ----------

    /// `listar_bots`, `pedir_ao_bot` e `falar_no_canal`. Devolve a chamada que não é daqui.
    pub(super) fn ferramenta_do_time(&mut self, chat: &Chat, chamada: Chamada, cx: &mut Context<Self>) -> Result<(), Chamada> {
        let a = chamada.argumentos.clone();
        let texto = |chave: &str| a[chave].as_str().unwrap_or_default().trim().to_string();
        let resposta = match chamada.ferramenta.as_str() {
            "listar_bots" => Resposta::ok(self.texto_listar_bots()),
            "pedir_ao_bot" => self.pedir_ao_bot(chat, &texto("bot"), texto("pedido"), cx),
            "falar_no_canal" => self.falar_no_canal_de_um_chat(chat, &texto("canal"), texto("texto"), cx),
            _ => return Err(chamada),
        };
        let _ = chamada.resposta.try_send(resposta);
        Ok(())
    }

    fn texto_listar_bots(&self) -> String {
        if self.time.bots.is_empty() {
            return "O usuário ainda não montou nenhum bot.".into();
        }
        let mut linhas: Vec<String> = self
            .time
            .bots
            .iter()
            .map(|b| {
                let estado = match b.chat.as_deref().map(|c| self.execucao(c)) {
                    Some(Execucao::Rodando { .. }) => "trabalhando",
                    Some(Execucao::EsperandoVoce) => "esperando o usuário",
                    _ => "livre",
                };
                format!("- bot \"{}\" | {} | {estado} | {}", b.nome, b.agente.nome(), uma_linha(&b.instrucoes, 200))
            })
            .collect();
        if !self.time.canais.is_empty() {
            linhas.push(String::new());
            linhas.extend(self.time.canais.iter().map(|c| {
                let nomes: Vec<&str> = c.bots.iter().filter_map(|b| self.time.bot(b)).map(|b| b.nome.as_str()).collect();
                format!("- canal \"{}\" | {}", c.nome, nomes.join(", "))
            }));
        }
        linhas.join("\n")
    }

    /// Como um chat aparece para os outros: o nome do bot dele, ou o título.
    fn nome_de_quem_fala(&self, chat: &Chat) -> String {
        self.bot_do_chat(chat).map_or_else(|| chat.titulo.clone(), |b| b.nome.clone())
    }

    /// `pedir_ao_bot`: o pedido entra na fila do chat do bot, e a resposta final dele volta para
    /// quem pediu (`fim_de_turno_do_time`).
    fn pedir_ao_bot(&mut self, chat: &Chat, bot: &str, pedido: String, cx: &mut Context<Self>) -> Resposta {
        let Some(alvo) = self.time.achar_bot(bot).cloned() else {
            return Resposta::erro(format!("Não existe o bot \"{bot}\". Use listar_bots."));
        };
        if chat.bot.as_deref() == Some(alvo.id.as_str()) {
            return Resposta::erro("Esse é você mesmo.");
        }
        if pedido.is_empty() {
            return Resposta::erro("Escreva o pedido.");
        }
        let destino = match self.chat_do_bot(&alvo.id, cx) {
            Ok(destino) => destino,
            Err(erro) => return Resposta::erro(format!("Não abriu o chat do bot: {erro}")),
        };
        let de = format!("pedido de \"{}\" (chat {})", self.nome_de_quem_fala(chat), chat.id);
        let nota = self.contar_ciclo(&chat.id, &destino);
        self.entregar_entrada(&destino, Entrada { de: Some(de), texto: pedido, remetente: Some(chat.id.clone()), nota, ..Default::default() }, cx);
        if nota {
            return Resposta::ok("Muitas mensagens seguidas entre vocês dois: esta ficou guardada e entra quando o usuário falar com um dos dois. Encerre sua vez.");
        }
        self.trazer_chat(&destino);
        Resposta::ok(format!(
            "Pedido entregue ao bot \"{}\" (ou na fila dele, se estiver ocupado). A resposta dele chega para você como uma mensagem nova: se depende dela, encerre sua vez.",
            alvo.nome
        ))
    }

    fn falar_no_canal_de_um_chat(&mut self, chat: &Chat, canal: &str, texto: String, cx: &mut Context<Self>) -> Resposta {
        let Some(canal) = self.time.achar_canal(canal).map(|c| c.id.clone()) else {
            return Resposta::erro(format!("Não existe o canal \"{canal}\". Use listar_bots."));
        };
        if texto.is_empty() {
            return Resposta::erro("Escreva o texto.");
        }
        let quem = self.nome_de_quem_fala(chat);
        self.por_no_canal(&canal, &quem, &texto, Some(&chat.id), cx);
        Resposta::ok("Está no canal. Quem você citou com @nome recebe a fala.")
    }

    // ---------- canais ----------

    pub fn novo_canal(&mut self, cx: &mut Context<Self>) -> String {
        let usados: Vec<&str> = self.time.canais.iter().map(|c| c.nome.as_str()).collect();
        let canal = Canal { id: crate::modelo::novo_id(), nome: self.time.nome_livre("Canal", &usados), bots: self.time.bots.iter().map(|b| b.id.clone()).collect(), ..Default::default() };
        let id = canal.id.clone();
        self.time.canais.push(canal);
        self.time_mudou(cx);
        id
    }

    pub fn mudar_canal(&mut self, id: &str, f: impl FnOnce(&mut Canal), cx: &mut Context<Self>) {
        if let Some(canal) = self.time.canais.iter_mut().find(|c| c.id == id) {
            f(canal);
            self.time_mudou(cx);
        }
    }

    pub fn apagar_canal(&mut self, id: &str, cx: &mut Context<Self>) {
        self.time.canais.retain(|c| c.id != id);
        self.time_mudou(cx);
        self.salvar_time();
    }

    /// Você fala no canal: a fala entra, e vai para os bots citados com @nome, ou para todos os
    /// do canal.
    pub fn falar_no_canal(&mut self, canal: &str, texto: &str, cx: &mut Context<Self>) {
        if !texto.trim().is_empty() {
            self.por_no_canal(canal, "", texto.trim(), None, cx);
        }
    }

    /// Põe uma fala no canal e a leva a quem deve responder. De você (`autor` vazio), aos citados
    /// ou a todos; de um bot, só aos citados (senão um responderia ao outro sem parar), com o
    /// freio de ciclo entre os dois chats.
    fn por_no_canal(&mut self, canal_id: &str, autor: &str, texto: &str, chat_do_autor: Option<&str>, cx: &mut Context<Self>) {
        let Some(canal) = self.time.canal(canal_id).cloned() else {
            return;
        };
        let do_canal: Vec<&Bot> = canal.bots.iter().filter_map(|b| self.time.bot(b)).collect();
        let mut alvos: Vec<String> = citados(texto, &do_canal).iter().map(|b| b.id.clone()).collect();
        if alvos.is_empty() && chat_do_autor.is_none() {
            alvos = do_canal.iter().map(|b| b.id.clone()).collect();
        }
        let quem = if autor.is_empty() { "usuário" } else { autor };
        let pedido = pedido_do_canal(&canal, quem, texto);
        if let Some(c) = self.time.canais.iter_mut().find(|c| c.id == canal_id) {
            c.falas.push(Fala { de: autor.to_string(), texto: texto.to_string(), quando: agora() });
            let sobra = c.falas.len().saturating_sub(crate::bots::FALAS_NO_CANAL);
            c.falas.drain(..sobra);
        }
        let de = format!("canal {} \"{}\"", canal.id, canal.nome);
        for bot in alvos {
            let Ok(destino) = self.chat_do_bot(&bot, cx) else {
                continue;
            };
            if chat_do_autor == Some(destino.as_str()) {
                continue;
            }
            let nota = chat_do_autor.is_some_and(|origem| self.contar_ciclo(origem, &destino));
            let entrada = Entrada { de: Some(de.clone()), texto: pedido.clone(), remetente: chat_do_autor.map(str::to_string), nota, ..Default::default() };
            self.entregar_entrada(&destino, entrada, cx);
        }
        self.time_mudou(cx);
        self.salvar_time();
    }

    // ---------- fluxos ----------

    pub fn novo_fluxo(&mut self, cx: &mut Context<Self>) -> String {
        let usados: Vec<&str> = self.time.fluxos.iter().map(|f| f.nome.as_str()).collect();
        let primeiro = self.time.bots.first().map(|b| b.id.clone()).unwrap_or_default();
        let fluxo = Fluxo { id: crate::modelo::novo_id(), nome: self.time.nome_livre("Fluxo", &usados), etapas: vec![Etapa { bot: primeiro, ..Default::default() }], ..Default::default() };
        let id = fluxo.id.clone();
        self.time.fluxos.push(fluxo);
        self.time_mudou(cx);
        id
    }

    pub fn mudar_fluxo(&mut self, id: &str, f: impl FnOnce(&mut Fluxo), cx: &mut Context<Self>) {
        if let Some(fluxo) = self.time.fluxos.iter_mut().find(|x| x.id == id) {
            f(fluxo);
            self.time_mudou(cx);
        }
    }

    pub fn apagar_fluxo(&mut self, id: &str, cx: &mut Context<Self>) {
        self.time.fluxos.retain(|f| f.id != id);
        self.time_mudou(cx);
        self.salvar_time();
    }

    /// Quantos fluxos esperam a sua aprovação.
    pub fn fluxos_esperando(&self) -> usize {
        self.time.fluxos.iter().filter(|f| f.corrida.as_ref().is_some_and(|c| c.estado == EstadoDaCorrida::EsperandoVoce)).count()
    }

    /// Começa uma passada do fluxo, da primeira etapa.
    pub fn rodar_fluxo(&mut self, id: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let fluxo = self.time.fluxo(id).cloned().ok_or("Esse fluxo não existe mais.")?;
        if fluxo.corrida.as_ref().is_some_and(Corrida::viva) {
            return Err("Este fluxo já está rodando.".into());
        }
        if fluxo.etapas.is_empty() {
            return Err("O fluxo não tem etapas.".into());
        }
        if let Some(n) = fluxo.etapas.iter().position(|e| self.time.bot(&e.bot).is_none()) {
            return Err(format!("A etapa {} está sem bot.", n + 1));
        }
        if let Some(n) = fluxo.etapas.iter().position(|e| e.pedido.trim().is_empty()) {
            return Err(format!("A etapa {} está sem pedido.", n + 1));
        }
        self.mudar_corrida(id, |f| f.corrida = Some(Corrida { etapa: 0, estado: EstadoDaCorrida::Rodando, saidas: Vec::new(), comecou_em: agora() }));
        self.mandar_etapa(id, false, cx);
        Ok(())
    }

    fn mudar_corrida(&mut self, id: &str, f: impl FnOnce(&mut Fluxo)) {
        if let Some(fluxo) = self.time.fluxos.iter_mut().find(|x| x.id == id) {
            f(fluxo);
        }
    }

    /// Entrega a etapa em curso ao bot dela, ou para na aprovação se a etapa a pede e ela ainda
    /// não veio.
    fn mandar_etapa(&mut self, id: &str, aprovada: bool, cx: &mut Context<Self>) {
        let Some(fluxo) = self.time.fluxo(id).cloned() else {
            return;
        };
        let Some((n, etapa)) = fluxo.corrida.as_ref().and_then(|c| fluxo.etapas.get(c.etapa).map(|e| (c.etapa, e.clone()))) else {
            return;
        };
        let estado = if etapa.aprovar && !aprovada {
            EstadoDaCorrida::EsperandoVoce
        } else {
            match self.chat_do_bot(&etapa.bot, cx) {
                Ok(chat) => {
                    let anterior = fluxo.corrida.as_ref().and_then(|c| c.saidas.last().cloned());
                    let de = format!("fluxo {} \"{}\"", fluxo.id, fluxo.nome);
                    self.entregar_entrada(&chat, Entrada { de: Some(de), texto: pedido_da_etapa(&fluxo, n, anterior.as_deref()), ..Default::default() }, cx);
                    EstadoDaCorrida::Rodando
                }
                Err(erro) => EstadoDaCorrida::Falhou(erro),
            }
        };
        let esperando = estado == EstadoDaCorrida::EsperandoVoce;
        self.mudar_corrida(id, |f| {
            if let Some(c) = f.corrida.as_mut() {
                c.estado = estado;
            }
        });
        if esperando {
            self.avisar_do_fluxo(&fluxo, &format!("O fluxo \"{}\" espera você aprovar a etapa {}.", fluxo.nome, n + 1), true);
        }
        self.time_mudou(cx);
        self.salvar_time();
    }

    /// O aviso do sistema de um fluxo, com a janela em segundo plano (pelo chat do bot da etapa).
    fn avisar_do_fluxo(&mut self, fluxo: &Fluxo, texto: &str, urgente: bool) {
        if self.janela_ativa {
            return;
        }
        let chat = fluxo.corrida.as_ref().and_then(|c| fluxo.etapas.get(c.etapa.min(fluxo.etapas.len().saturating_sub(1)))).and_then(|e| self.time.bot(&e.bot)).and_then(|b| b.chat.clone());
        if let Some(chat) = chat.and_then(|c| self.chat_mut(&c).map(Chat::copia_sem_itens)) {
            self.notificar(&chat, texto, urgente);
        }
    }

    /// Você aprovou a etapa que esperava: ela vai para o bot.
    pub fn aprovar_etapa(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.time.fluxo(id).and_then(|f| f.corrida.as_ref()).is_some_and(|c| c.estado == EstadoDaCorrida::EsperandoVoce) {
            self.mandar_etapa(id, true, cx);
        }
    }

    /// Para a passada: a etapa que está com um bot é interrompida, e o fluxo não segue.
    pub fn parar_fluxo(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(fluxo) = self.time.fluxo(id).cloned() else {
            return;
        };
        let Some(corrida) = fluxo.corrida.as_ref().filter(|c| c.viva()) else {
            return;
        };
        let rodando = corrida.estado == EstadoDaCorrida::Rodando;
        let chat = fluxo.etapas.get(corrida.etapa).and_then(|e| self.time.bot(&e.bot)).and_then(|b| b.chat.clone());
        self.mudar_corrida(id, |f| {
            if let Some(c) = f.corrida.as_mut() {
                c.estado = EstadoDaCorrida::Parada;
            }
        });
        if let Some(chat) = chat.filter(|_| rodando) {
            self.parar(&chat, cx);
        }
        self.time_mudou(cx);
        self.salvar_time();
    }

    /// O turno da etapa acabou: o resultado fica guardado e a etapa seguinte começa (ou o fluxo
    /// termina, ou falha).
    fn etapa_terminou(&mut self, id: &str, chat: &str, erro: bool, texto: &str, cx: &mut Context<Self>) {
        let Some(fluxo) = self.time.fluxo(id).cloned() else {
            return;
        };
        let Some(corrida) = fluxo.corrida.as_ref().filter(|c| c.estado == EstadoDaCorrida::Rodando) else {
            return;
        };
        // Só o chat do bot da etapa em curso fecha a etapa.
        let da_etapa = fluxo.etapas.get(corrida.etapa).and_then(|e| self.time.bot(&e.bot)).and_then(|b| b.chat.as_deref()) == Some(chat);
        if !da_etapa {
            return;
        }
        let ultima = corrida.etapa + 1 >= fluxo.etapas.len();
        let saida = texto.trim().to_string();
        self.mudar_corrida(id, |f| {
            if let Some(c) = f.corrida.as_mut() {
                if erro {
                    c.estado = EstadoDaCorrida::Falhou(uma_linha(&saida, 200));
                } else {
                    c.saidas.push(saida);
                    if ultima {
                        c.estado = EstadoDaCorrida::Feita;
                    } else {
                        c.etapa += 1;
                    }
                }
            }
        });
        if erro {
            self.avisar_do_fluxo(&fluxo, &format!("O fluxo \"{}\" parou: a etapa {} falhou.", fluxo.nome, corrida.etapa + 1), true);
        } else if ultima {
            self.avisar_do_fluxo(&fluxo, &format!("O fluxo \"{}\" terminou.", fluxo.nome), false);
        } else {
            self.mandar_etapa(id, false, cx);
        }
        self.time_mudou(cx);
        self.salvar_time();
    }

    /// Os fluxos cuja hora marcada chegou começam (um por dia cada; com o app fechado na hora, ao
    /// abrir no mesmo dia). Chamada pela rotina de 15 s.
    pub(super) fn fluxos_da_hora(&mut self, cx: &mut Context<Self>) {
        use chrono::{Datelike as _, Timelike as _};
        if self.somente_leitura.is_some() {
            return;
        }
        let local = crate::modelo::no_fuso_local(agora() as i64);
        let (dia_da_semana, minutos, hoje) = (local.weekday().num_days_from_monday() as u8, local.hour() * 60 + local.minute(), (local.year(), local.ordinal()));
        let da_hora: Vec<String> = self
            .time
            .fluxos
            .iter()
            .filter(|f| f.com_hora && !f.corrida.as_ref().is_some_and(Corrida::viva))
            .filter(|f| f.horario.as_ref().is_some_and(|h| h.chegou(dia_da_semana, minutos, f.dia_da_ultima == Some(hoje))))
            .map(|f| f.id.clone())
            .collect();
        for id in da_hora {
            self.mudar_corrida(&id, |f| f.dia_da_ultima = Some(hoje));
            if let Err(erro) = self.rodar_fluxo(&id, cx) {
                self.mudar_corrida(&id, |f| f.corrida = Some(Corrida { estado: EstadoDaCorrida::Falhou(erro), comecou_em: agora(), ..Default::default() }));
                self.time_mudou(cx);
            }
        }
    }

    // ---------- o fim do turno ----------

    /// O turno de um chat acabou: a resposta dele vai para o canal, para o fluxo ou para o chat
    /// que pediu, conforme as entradas que abriram o turno.
    pub(super) fn fim_de_turno_do_time(&mut self, chat_id: &str, erro: bool, texto: &str, cx: &mut Context<Self>) {
        let Some((_, entradas)) = self.ultima_entrada.get(chat_id).cloned() else {
            return;
        };
        let Some(chat) = self.chat_mut(chat_id).map(Chat::copia_sem_itens) else {
            return;
        };
        let quem = self.nome_de_quem_fala(&chat);
        let mut feitos: Vec<String> = Vec::new();
        for entrada in entradas {
            let Some(de) = entrada.de.clone() else {
                continue;
            };
            // Duas entradas do mesmo canal no mesmo turno são uma resposta só.
            if feitos.contains(&de) {
                continue;
            }
            match origem_da_entrada(&de) {
                Some(Origem::Canal(canal)) => {
                    let fala = if erro { format!("Não consegui responder: {}", uma_linha(texto, 200)) } else { texto.trim().to_string() };
                    if !fala.is_empty() {
                        self.por_no_canal(&canal.to_string(), &quem, &fala, Some(chat_id), cx);
                    }
                }
                Some(Origem::Fluxo(fluxo)) => self.etapa_terminou(&fluxo.to_string(), chat_id, erro, texto, cx),
                Some(Origem::Pedido) => {
                    if let Some(volta) = entrada.remetente.as_deref().filter(|r| self.chat_gravado(r).is_some_and(|c| !c.arquivado)) {
                        let corpo = if erro { format!("Não consegui fazer o que você pediu: {}", uma_linha(texto, 300)) } else { texto.trim().to_string() };
                        let nota = self.contar_ciclo(chat_id, volta);
                        let resposta = Entrada { de: Some(format!("resposta de \"{quem}\" (chat {chat_id})")), texto: corpo, remetente: Some(chat_id.to_string()), nota, ..Default::default() };
                        self.entregar_entrada(volta, resposta, cx);
                    }
                }
                None => continue,
            }
            feitos.push(de);
        }
    }

    // ---------- o modelo reserva ----------

    /// O plano do agente do bot bateu o limite, e o bot tem um modelo reserva: o chat passa para
    /// ele e o mesmo turno roda de novo. Diz se passou.
    pub(super) fn passar_para_a_reserva(&mut self, chat_id: &str, erro: &str, cx: &mut Context<Self>) -> bool {
        let Some(chat) = self.chat_mut(chat_id).map(Chat::copia_sem_itens) else {
            return false;
        };
        let Some((nome, reserva)) = self.bot_do_chat(&chat).and_then(|b| b.reserva.clone().map(|r| (b.nome.clone(), r))) else {
            return false;
        };
        if !erro_de_limite(erro) || (chat.agente == reserva.agente && chat.modelo == reserva.modelo) {
            return false;
        }
        self.execucao.insert(chat_id.to_string(), Execucao::Parado);
        if !self.definir_agente(chat_id, reserva.agente, reserva.modelo.clone(), cx) {
            return false;
        }
        let para = match &reserva.modelo {
            Some(modelo) => format!("{} ({modelo})", reserva.agente.nome()),
            None => reserva.agente.nome().to_string(),
        };
        self.avisar(chat_id, &format!("O plano de {} chegou ao limite; o bot {nome} continua em {para}.", chat.agente.nome()), false);
        if let Some(mensagens) = self.entrada_para_repetir(chat_id) {
            self.comecar_turno_com(chat_id, mensagens, false, cx);
        }
        self.salvar();
        true
    }
}

#[cfg(test)]
mod testes {
    use super::{Origem, erro_de_limite, origem_da_entrada};

    #[test]
    fn a_origem_sai_do_de_da_entrada() {
        assert_eq!(origem_da_entrada("canal a1b2 \"Geral\""), Some(Origem::Canal("a1b2")));
        assert_eq!(origem_da_entrada("fluxo f9 \"Relatório da manhã\""), Some(Origem::Fluxo("f9")));
        assert_eq!(origem_da_entrada("pedido de \"Revisor\" (chat x1)"), Some(Origem::Pedido));
        // A resposta a um pedido não é outro pedido (senão os dois responderiam sem parar), e a
        // mensagem comum entre chats não é do time.
        assert_eq!(origem_da_entrada("resposta de \"Revisor\" (chat x1)"), None);
        assert_eq!(origem_da_entrada("chat x1 \"Título\""), None);
        assert_eq!(origem_da_entrada("Vitral"), None);
    }

    #[test]
    fn o_limite_do_plano_se_reconhece_pelo_erro() {
        assert!(erro_de_limite("Claude AI usage limit reached|1732730400"));
        assert!(erro_de_limite("You've hit your usage limit."));
        assert!(erro_de_limite("Quota exceeded for this model"));
        assert!(!erro_de_limite("No conversation found with session ID"));
    }
}
