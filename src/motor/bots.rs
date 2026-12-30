//! O time no motor (`crate::bots`): os bots e o chat de cada um, o pedido de um bot a outro, os
//! canais, os fluxos (as etapas, a aprovação e a hora marcada) e o modelo reserva.
//!
//! Tudo anda pelas peças que os chats já tinham: o bot conversa num chat comum (com as instruções
//! dele no prompt de sistema), o pedido vai pela fila do chat (`entregar_entrada`), com o freio de
//! ciclo entre dois chats, e a resposta é o texto final do turno. O que liga um turno ao canal, ao
//! fluxo ou ao chat que o pediu é o `de` da entrada ("canal <id> …", "fluxo <id> …", "pedido …"):
//! no fim do turno, `fim_de_turno_do_time` lê as entradas dele e leva a resposta para onde ela é
//! esperada. Um turno só tem pedidos de UMA origem (`crate::bots::chave_da_origem`, usada ao
//! separar a fila em `agendadas.rs`): senão o canal recebia o resultado da etapa e a etapa, a
//! fala do canal.
//!
//! Três coisas que a primeira versão errava (revisão de 30/11/2026):
//! - **Pedir a um colega.** O bot que chama `pedir_ao_bot` encerra o turno com um "pedi ao
//!   fulano", e era isso que seguia para quem pediu a ele. Agora o que ele deve fica guardado
//!   (`EsperaDoColega`) até a resposta do colega voltar, e o que segue é o texto do turno em que
//!   ela chega.
//! - **O turno que não termina.** O Parar, o processo que cai e o Vitral fechado no meio não passam
//!   pelo fim do turno: o fluxo ficava "rodando" para sempre. Agora `turno_do_time_morreu` avisa o
//!   canal, o fluxo e quem pediu, e ao abrir o app a passada que ficou no meio vira parada.
//! - **A reserva.** Disparava com qualquer erro com "limit" no texto (até o limite passageiro de
//!   requisições) e nunca voltava. Agora só o limite do plano conta, o bot guarda desde quando
//!   está na reserva, e volta ao agente dele depois de `VOLTA_DA_RESERVA`.

use super::*;
use crate::bots::{Bot, Canal, Corrida, EstadoDaCorrida, Etapa, Fala, Fluxo, Horario, INTERVALO_MINIMO, Time, chave_do_nome, citados, ler_campos, nota_do_lider, pedido_da_etapa, pedido_do_canal, uma_linha, validar_campos, vale};

/// O modo de permissão de um bot solto.
const SEM_PERGUNTAR: &str = "bypassPermissions";
/// Quanto um bot fica na reserva antes de tentar o agente dele de novo quando o provedor não diz
/// a hora em que o plano renova: a janela de 5 h.
pub const VOLTA_DA_RESERVA: u64 = 5 * 3600;
/// A folga depois da hora informada: o relógio daqui e o do provedor não batem no segundo.
const FOLGA_DA_VOLTA: u64 = 60;
/// Até quantos bots e quantos fluxos um chat cria por conta própria (`criar_bot`, `criar_fluxo`):
/// acima disso, só você, pela tela.
const BOTS_PELA_CONVERSA: usize = 12;
const FLUXOS_PELA_CONVERSA: usize = 20;
const ETAPAS_PELA_CONVERSA: usize = 8;
/// De quantos em quantos turnos o chat de um bot é chamado a rever a memória dele.
const REVER_A_MEMORIA_A_CADA: u32 = 10;

/// De quem é a entrada, pelo `de` dela.
#[derive(Debug, PartialEq)]
enum Origem<'a> {
    Canal(&'a str),
    /// O fluxo e a etapa dele (0 é a primeira; `None` nas entradas de antes de as etapas
    /// rodarem juntas).
    Fluxo(&'a str, Option<usize>),
    /// O pedido de outro chat a um bot (`pedir_ao_bot`): a resposta volta para quem pediu.
    Pedido,
}

fn origem_da_entrada(de: &str) -> Option<Origem<'_>> {
    if let Some(resto) = de.strip_prefix("canal ") {
        return resto.split_whitespace().next().map(Origem::Canal);
    }
    if let Some(resto) = de.strip_prefix("fluxo ") {
        let mut palavras = resto.split_whitespace();
        let id = palavras.next()?;
        let etapa = (palavras.next() == Some("etapa")).then(|| palavras.next()?.parse::<usize>().ok()?.checked_sub(1)).flatten();
        return Some(Origem::Fluxo(id, etapa));
    }
    de.starts_with("pedido ").then_some(Origem::Pedido)
}

/// O erro é o plano no limite, e não um erro qualquer do turno (`contas::limite`). O limite de
/// requisições ("rate limit") é sobrecarga passageira e não conta.
fn erro_de_limite(erro: &str) -> bool {
    crate::contas::limite::limite_no_erro(erro).is_some()
}

/// O que um chat deve a quem lhe pediu: de onde veio o pedido e, no pedido de outro chat, para
/// quem a resposta volta.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Devida {
    de: String,
    remetente: Option<String>,
}

/// As respostas que um chat deve e que estão guardadas enquanto ele espera um colega responder.
#[derive(Debug, Default, PartialEq)]
pub(super) struct EsperaDoColega {
    devidas: Vec<Devida>,
    /// Quantos pedidos a colegas ainda não voltaram.
    faltam: usize,
}

/// O que as entradas de um turno pedem: as respostas devidas (uma por origem) e quantas
/// respostas de colegas chegaram nele.
fn devidas_das_entradas(entradas: &[Entrada]) -> (Vec<Devida>, usize) {
    let mut devidas: Vec<Devida> = Vec::new();
    let mut respostas = 0;
    for entrada in entradas {
        let Some(de) = entrada.de.as_deref() else { continue };
        if de.starts_with("resposta de ") {
            respostas += 1;
        } else if origem_da_entrada(de).is_some() && !devidas.iter().any(|d| d.de == de) {
            devidas.push(Devida { de: de.to_string(), remetente: entrada.remetente.clone() });
        }
    }
    (devidas, respostas)
}

/// O turno acabou: o que entregar agora. Com um pedido a um colega ainda sem resposta, nada: o
/// que o turno devia fica guardado. Sem nenhum faltando (ou com o turno falho), sai tudo, o
/// guardado e o deste turno.
fn fechar_turno(espera: &mut EsperaDoColega, do_turno: Vec<Devida>, respostas: usize, erro: bool) -> Vec<Devida> {
    espera.faltam = if erro { 0 } else { espera.faltam.saturating_sub(respostas) };
    for devida in do_turno {
        if !espera.devidas.contains(&devida) {
            espera.devidas.push(devida);
        }
    }
    if espera.faltam > 0 { Vec::new() } else { std::mem::take(&mut espera.devidas) }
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
        self.novo_bot_com_id(crate::modelo::novo_id(), cx)
    }

    /// Um bot novo com este id (a tela de criação já mostra o rosto que sai dele).
    pub fn novo_bot_com_id(&mut self, id: String, cx: &mut Context<Self>) -> String {
        let usados: Vec<&str> = self.time.bots.iter().map(|b| b.nome.as_str()).collect();
        let nome = self.time.nome_livre("Bot", &usados);
        let bot = Bot { id, nome, agente: crate::modelo::Agente::para_novo(self.config.agente_padrao), ..Default::default() };
        let id = bot.id.clone();
        self.time.bots.push(bot);
        self.time_mudou(cx);
        id
    }

    /// Muda um bot. Os campos da tela chamam isto a cada tecla, então aqui só o próprio bot muda
    /// (e o título do chat dele, que é barato): o agente, o modelo e a pasta passam para o chat
    /// quando o próximo turno dele começa (`acertar_bot_antes_do_turno`), e não com o modelo
    /// escrito pela metade. Mexer no agente ou no modelo à mão tira o bot da reserva.
    pub fn mudar_bot(&mut self, id: &str, f: impl FnOnce(&mut Bot), cx: &mut Context<Self>) {
        let Some(bot) = self.time.bots.iter_mut().find(|b| b.id == id) else {
            return;
        };
        let antes = (bot.nome.clone(), bot.agente, bot.modelo.clone());
        f(bot);
        if (antes.1, &antes.2) != (bot.agente, &bot.modelo) {
            (bot.na_reserva_desde, bot.volta_em) = (None, None);
        }
        bot.reservas.truncate(crate::bots::RESERVAS_NO_MAXIMO);
        let (nome, chat) = (bot.nome.clone(), bot.chat.clone());
        if antes.0 != nome
            && let Some(c) = chat.and_then(|c| self.chat_mut(&c))
        {
            c.titulo = nome;
            self.estado_sujo = true;
        }
        self.time_mudou(cx);
    }

    /// Apaga o bot. O chat dele fica na lista, como um chat comum; os canais ficam sem ele, e o
    /// fluxo que estava numa etapa dele para.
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
            canal.lider.take_if(|l| l.as_str() == id);
        }
        for fluxo in &mut self.time.fluxos {
            let na_etapa = fluxo.corrida.as_ref().filter(|c| c.viva()).is_some_and(|c| fluxo.grupo(c.etapa).any(|n| fluxo.etapas[n].bot == id));
            if na_etapa && let Some(c) = fluxo.corrida.as_mut() {
                c.estado = EstadoDaCorrida::Falhou("o bot da etapa foi apagado".into());
                c.pendentes.clear();
                fluxo.guardar_passada(agora());
            }
        }
        self.time_mudou(cx);
        self.salvar_time();
    }

    /// O chat do bot: o que ele já tem (se ainda existe, não foi arquivado e está na pasta do
    /// bot) ou um novo, na pasta, com o agente e o modelo dele.
    pub fn chat_do_bot(&mut self, id: &str, cx: &mut Context<Self>) -> Result<String, String> {
        let bot = self.time.bot(id).cloned().ok_or("Esse bot não existe mais.")?;
        // A pasta do bot mudou: o chat antigo fica como um chat comum e ele ganha um na nova.
        let na_pasta = |c: &Chat| bot.pasta.as_ref().is_none_or(|p| dunce::canonicalize(p).unwrap_or_else(|_| p.clone()) == c.cwd);
        if let Some(chat) = bot.chat.as_deref().filter(|c| self.chat_gravado(c).is_some_and(|c| !c.arquivado && c.bot.as_deref() == Some(id) && na_pasta(c))) {
            return Ok(chat.to_string());
        }
        if let Some(antigo) = bot.chat.as_deref().and_then(|c| self.chat_mut(c)) {
            antigo.bot = None;
        }
        let chat = self.novo_chat(bot.pasta.as_deref(), &format!("bot:{id}"), cx)?;
        if let Some(c) = self.chat_mut(&chat) {
            c.titulo = bot.nome.clone();
            c.agente = bot.agente;
            c.modelo = bot.modelo.clone();
            // O esforço padrão é das suas conversas: o do bot é o do modelo dele.
            c.esforco = None;
            c.bot = Some(id.to_string());
        }
        if let Some(b) = self.time.bots.iter_mut().find(|b| b.id == id) {
            b.chat = Some(chat.clone());
            (b.na_reserva_desde, b.volta_em) = (None, None);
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

    /// O modo de permissão que o bot do chat impõe. O solto roda sem perguntar. O que pede
    /// permissão pede MESMO com o Vitral inteiro em "Sem perguntar" (que é como ele vem de
    /// fábrica): aí o bot fica em "Aceitar edições", que deixa passar as edições na pasta dele e
    /// pergunta o resto (comandos, o navegador, acordar um bot solto). Com outro modo no Vitral,
    /// o bot segue o do Vitral. O aceite de 30/11/2026 mostrou que, sem isto, numa instalação
    /// nova o bot que "pede permissão" não pedia nada.
    pub(super) fn permissao_do_bot(&self, chat: &Chat) -> Option<String> {
        let bot = self.bot_do_chat(chat)?;
        if bot.solto {
            return Some(SEM_PERGUNTAR.to_string());
        }
        (self.config.permissao == SEM_PERGUNTAR).then(|| "acceptEdits".to_string())
    }

    /// Antes de um turno do chat de um bot: o agente e o modelo do chat passam a ser os do bot
    /// (o que a tela mudou desde o último turno), e o bot que está na reserva volta ao agente
    /// dele quando chega a hora em que o plano renova (a que o provedor informou; sem ela, a
    /// janela de 5 h). Na reserva, o chat fica como está.
    pub(super) fn acertar_bot_antes_do_turno(&mut self, chat_id: &str, cx: &mut Context<Self>) {
        // No turno do revisor, o agente do chat é ele de propósito.
        if self.revisoes_do_par.contains_key(chat_id) {
            return;
        }
        let Some((bot, agente, modelo)) = self.chat_gravado(chat_id).and_then(|c| self.bot_do_chat(c).map(|b| (b.clone(), c.agente, c.modelo.clone()))) else {
            return;
        };
        if let Some(volta) = bot.volta_da_reserva(VOLTA_DA_RESERVA) {
            if agora() < volta {
                return;
            }
            if let Some(b) = self.time.bots.iter_mut().find(|b| b.id == bot.id) {
                (b.na_reserva_desde, b.volta_em) = (None, None);
            }
            self.time_sujo = true;
            self.avisar(chat_id, &format!("O bot {} voltou da reserva para {}.", bot.nome, bot.agente.nome()), false);
        }
        if agente == bot.agente {
            if modelo != bot.modelo
                && let Some(c) = self.chat_mut(chat_id)
            {
                (c.modelo, c.modelo_atual) = (bot.modelo.clone(), None);
                self.estado_sujo = true;
            }
        } else if !self.processos.contains_key(chat_id) {
            // Com o processo do agente de antes ainda vivo, a troca fica para o turno seguinte.
            self.definir_agente(chat_id, bot.agente, bot.modelo.clone(), cx);
        }
    }

    /// O botão "Voltar ao principal" da tela: o bot sai da reserva já no próximo turno.
    pub fn voltar_da_reserva(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(bot) = self.time.bots.iter_mut().find(|b| b.id == id) {
            (bot.na_reserva_desde, bot.volta_em) = (None, None);
            self.time_mudou(cx);
        }
    }

    /// O que o time acrescenta ao prompt de sistema do chat: para o chat de um bot, quem ele é,
    /// as instruções dele e os colegas; para os outros, só os nomes (as instruções dos bots mudam
    /// a cada tecla na tela, e levá-las a todo chat trocaria o prompt de todos eles).
    pub(super) fn prompt_do_time(&self, chat: &Chat) -> Option<String> {
        if self.time.bots.is_empty() {
            return None;
        }
        Some(match self.bot_do_chat(chat) {
            Some(bot) => {
                let colegas: Vec<String> = self
                    .time
                    .bots
                    .iter()
                    .filter(|b| b.id != bot.id)
                    .map(|b| match uma_linha(&b.instrucoes, 140) {
                        resumo if resumo.is_empty() => format!("- {}", b.nome),
                        resumo => format!("- {}: {resumo}", b.nome),
                    })
                    .collect();
                crate::prompts::do_bot(&bot.nome, &bot.instrucoes, &colegas.join("\n"), &bot.memoria_escrita())
            }
            None => crate::prompts::do_time(&self.time.bots.iter().map(|b| b.nome.as_str()).collect::<Vec<_>>().join(", ")),
        })
    }

    // ---------- as ferramentas do time ----------

    /// `listar_bots`, `pedir_ao_bot` e `falar_no_canal`. Devolve a chamada que não é daqui. O
    /// pedido que acordaria um bot solto (que roda sem perguntar) a mando de um chat que
    /// pergunta passa antes pela sua licença (`motor/licenca.rs`): senão qualquer chat fazia um
    /// bot solto agir por ele.
    pub(super) fn ferramenta_do_time(&mut self, chat: &Chat, chamada: Chamada, cx: &mut Context<Self>) -> Result<(), Chamada> {
        let a = chamada.argumentos.clone();
        let texto = |chave: &str| a[chave].as_str().unwrap_or_default().trim().to_string();
        let pergunta = self.permissao_de(chat) != SEM_PERGUNTAR;
        // `espera_resposta: false` é um aviso: o bot recebe, e nada volta para quem mandou.
        let espera = a["espera_resposta"].as_bool().unwrap_or(true);
        let resposta = match chamada.ferramenta.as_str() {
            "listar_bots" => Resposta::ok(self.texto_listar_bots()),
            "pedir_ao_bot" => {
                let solto = self.time.achar_bot(&texto("bot")).filter(|b| b.solto && chat.bot.as_deref() != Some(b.id.as_str())).map(|b| b.nome.clone());
                let regra = chat.permite("mcp__vitral__pedir_ao_bot", &a);
                if let (true, false, Some(nome)) = (pergunta, regra, solto) {
                    let entrada = json!({ "bot": nome, "pedido": texto("pedido") });
                    let acao = licenca::AcaoGuardada::PedirAoBot { chat: chat.id.clone(), bot: texto("bot"), pedido: texto("pedido"), espera, resposta: chamada.resposta };
                    self.pedir_licenca(chat, "mcp__vitral__pedir_ao_bot", entrada, acao, cx);
                    return Ok(());
                }
                self.pedir_ao_bot(chat, &texto("bot"), texto("pedido"), espera, cx)
            }
            "criar_bot" => self.criar_bot_pela_conversa(chat, &texto("nome"), texto("instrucoes"), a["nesta_pasta"].as_bool().unwrap_or(false), cx),
            "responder_etapa" => self.responder_etapa(chat, &a["campos"], cx),
            "lembrar" | "esquecer" => self.memoria_do_bot(chat, &chamada.ferramenta, &texto(if chamada.ferramenta == "lembrar" { "texto" } else { "qual" }), cx),
            "criar_fluxo" => self.criar_fluxo_pela_conversa(&texto("nome"), a["etapas"].as_array().map(Vec::as_slice).unwrap_or_default(), cx),
            "falar_no_canal" => {
                // Só os citados recebem a fala de um chat: é entre eles que pode haver um solto.
                let solto = self.time.achar_canal(&texto("canal")).is_some_and(|canal| {
                    let do_canal: Vec<&Bot> = canal.bots.iter().filter_map(|b| self.time.bot(b)).collect();
                    citados(&texto("texto"), &do_canal).iter().any(|b| b.solto && chat.bot.as_deref() != Some(b.id.as_str()))
                });
                let regra = chat.permite("mcp__vitral__falar_no_canal", &a);
                if pergunta && !regra && solto {
                    let entrada = json!({ "canal": texto("canal"), "texto": texto("texto") });
                    let acao = licenca::AcaoGuardada::FalarNoCanal { chat: chat.id.clone(), canal: texto("canal"), texto: texto("texto"), resposta: chamada.resposta };
                    self.pedir_licenca(chat, "mcp__vitral__falar_no_canal", entrada, acao, cx);
                    return Ok(());
                }
                self.falar_no_canal_de_um_chat(chat, &texto("canal"), texto("texto"), cx)
            }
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
                match self.lider_do_canal(c) {
                    Some(lider) => format!("- canal \"{}\" | {} | líder: {}", c.nome, nomes.join(", "), lider.nome),
                    None => format!("- canal \"{}\" | {}", c.nome, nomes.join(", ")),
                }
            }));
        }
        if !self.time.fluxos.is_empty() {
            linhas.push(String::new());
            linhas.extend(self.time.fluxos.iter().map(|f| {
                let etapas: Vec<&str> = f.etapas.iter().map(|e| self.time.bot(&e.bot).map_or("(sem bot)", |b| b.nome.as_str())).collect();
                let hora = f.quando_roda().map(|quando| format!(" | {quando}")).unwrap_or_default();
                format!("- fluxo \"{}\" | etapas: {}{hora}", f.nome, etapas.join(" → "))
            }));
        }
        linhas.join("\n")
    }

    /// Como um chat aparece para os outros: o nome do bot dele, ou o título.
    fn nome_de_quem_fala(&self, chat: &Chat) -> String {
        self.bot_do_chat(chat).map_or_else(|| chat.titulo.clone(), |b| b.nome.clone())
    }

    /// `pedir_ao_bot`: o pedido entra na fila do chat do bot, e a resposta final dele volta para
    /// quem pediu (`fim_de_turno_do_time`). Quem pediu fica devendo a resposta dele até lá.
    ///
    /// Com `espera` desligado é um aviso (ideia do OpenBot, `expectsReply: false`): o bot recebe e
    /// trabalha, mas a resposta dele não volta, e quem mandou não fica esperando. É o que corta o
    /// vaivém de "obrigado" entre dois bots.
    pub(super) fn pedir_ao_bot(&mut self, chat: &Chat, bot: &str, pedido: String, espera: bool, cx: &mut Context<Self>) -> Resposta {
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
            Err(erro) => return Resposta::erro(format!("Não abriu a conversa do bot, tente de novo: {erro}")),
        };
        let de = format!("{} de \"{}\" (chat {})", if espera { "pedido" } else { "aviso" }, self.nome_de_quem_fala(chat), chat.id);
        let nota = self.contar_ciclo(&chat.id, &destino);
        self.entregar_entrada(&destino, Entrada { de: Some(de), texto: pedido, remetente: Some(chat.id.clone()), nota, ..Default::default() }, cx);
        if nota {
            return Resposta::ok("Muitas mensagens seguidas entre vocês dois: esta NÃO foi entregue agora (entra quando o usuário falar com um dos dois). Não espere a resposta: termine o turno com o que você tem.");
        }
        self.trazer_chat(&destino);
        if !espera {
            return Resposta::ok(format!("Aviso entregue ao bot \"{}\" (ou na fila dele). Nada volta para você: siga com o seu trabalho.", alvo.nome));
        }
        // O que este chat deve a quem pediu a ele espera a resposta do colega.
        self.esperas_do_time.entry(chat.id.clone()).or_default().faltam += 1;
        self.ate_terminar.pediu(&chat.id, &destino);
        Resposta::ok(format!(
            "Pedido entregue ao bot \"{}\" (ou na fila dele, se estiver ocupado). A resposta dele chega para você como uma mensagem nova, [de: resposta de …]. \
             Se depende dela, encerre este turno agora com uma linha: a sua resposta a quem pediu a você só segue depois, no turno em que a do colega chegar.",
            alvo.nome
        ))
    }

    /// `criar_bot`: um chat monta um bot a seu pedido (no OpenBot, um agente cria os outros). O
    /// bot nasce como o da tela, pedindo permissão e sem reserva; o que solta um bot é só você.
    fn criar_bot_pela_conversa(&mut self, chat: &Chat, nome: &str, instrucoes: String, nesta_pasta: bool, cx: &mut Context<Self>) -> Resposta {
        if nome.is_empty() || instrucoes.is_empty() {
            return Resposta::erro("Diga o nome e as instruções do bot.");
        }
        if self.time.achar_bot(nome).is_some() {
            return Resposta::erro(format!("Já existe o bot \"{nome}\". Escolha outro nome."));
        }
        if self.time.bots.len() >= BOTS_PELA_CONVERSA {
            return Resposta::erro("O time já tem bots demais para criar outro por aqui: o usuário cria pela tela dos bots.");
        }
        let id = self.novo_bot(cx);
        let pasta = nesta_pasta.then(|| chat.cwd.clone());
        let nome = uma_linha(nome, 40);
        self.mudar_bot(&id, |b| (b.nome, b.instrucoes, b.pasta) = (nome.clone(), instrucoes, pasta), cx);
        self.salvar_time();
        Resposta::ok(format!("Bot \"{nome}\" criado. Ele pede permissão ao usuário antes de agir, e aparece na aba dos bots (o agente, o modelo e a permissão dele o usuário muda nas Configurações)."))
    }

    /// `criar_fluxo`: um chat monta um fluxo a seu pedido. Ele nasce sem hora marcada e não roda
    /// sozinho: quem liga a hora ou clica em "Rodar agora" é você.
    fn criar_fluxo_pela_conversa(&mut self, nome: &str, etapas: &[Value], cx: &mut Context<Self>) -> Resposta {
        if nome.is_empty() || etapas.is_empty() {
            return Resposta::erro("Diga o nome do fluxo e pelo menos uma etapa.");
        }
        if etapas.len() > ETAPAS_PELA_CONVERSA {
            return Resposta::erro(format!("Um fluxo criado por aqui tem até {ETAPAS_PELA_CONVERSA} etapas."));
        }
        if self.time.fluxos.len() >= FLUXOS_PELA_CONVERSA {
            return Resposta::erro("Já há fluxos demais para criar outro por aqui: o usuário cria pela tela dos bots.");
        }
        if self.time.fluxos.iter().any(|f| crate::bots::chave_do_nome(&f.nome) == crate::bots::chave_do_nome(nome)) {
            return Resposta::erro(format!("Já existe o fluxo \"{nome}\". Escolha outro nome."));
        }
        let mut prontas = Vec::new();
        for (n, etapa) in etapas.iter().enumerate() {
            let (bot, pedido) = (etapa["bot"].as_str().unwrap_or_default(), etapa["pedido"].as_str().unwrap_or_default().trim());
            let Some(bot) = self.time.achar_bot(bot) else {
                return Resposta::erro(format!("A etapa {} cita o bot \"{bot}\", que não existe. Use listar_bots (ou crie o bot antes, com criar_bot).", n + 1));
            };
            if pedido.is_empty() {
                return Resposta::erro(format!("A etapa {} está sem pedido.", n + 1));
            }
            let texto = |chave: &str| etapa[chave].as_str().unwrap_or_default().trim().to_string();
            prontas.push(Etapa { bot: bot.id.clone(), pedido: pedido.to_string(), aprovar: etapa["aprovar"].as_bool().unwrap_or(false), junto: n > 0 && etapa["junto"].as_bool().unwrap_or(false), se: texto("se"), campos: texto("campos") });
        }
        if let Some(erro) = (Fluxo { etapas: prontas.clone(), ..Default::default() }).erro_de_escrita() {
            return Resposta::erro(format!("{erro}. Conserte e chame criar_fluxo de novo."));
        }
        let id = self.novo_fluxo(cx);
        let nome = uma_linha(nome, 60);
        self.mudar_fluxo(&id, |f| (f.nome, f.etapas) = (nome.clone(), prontas), cx);
        self.salvar_time();
        Resposta::ok(format!("Fluxo \"{nome}\" criado, sem hora marcada. Ele não roda sozinho: o usuário abre o fluxo na aba dos bots e clica em Rodar agora, ou marca a hora."))
    }

    pub(super) fn falar_no_canal_de_um_chat(&mut self, chat: &Chat, canal: &str, texto: String, cx: &mut Context<Self>) -> Resposta {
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

    /// O líder do canal: o bot marcado, se ainda está no canal.
    pub fn lider_do_canal(&self, canal: &Canal) -> Option<&Bot> {
        canal.lider.as_deref().filter(|l| canal.bots.iter().any(|b| b == l)).and_then(|l| self.time.bot(l))
    }

    /// Você fala no canal: a fala entra, e vai para os bots citados com @nome; sem citar ninguém,
    /// para o líder (se o canal tem um) ou para todos os do canal. Como quando você escreve num chat, o freio de ciclo entre os bots dele recomeça.
    pub fn falar_no_canal(&mut self, canal: &str, texto: &str, cx: &mut Context<Self>) {
        if texto.trim().is_empty() {
            return;
        }
        let chats: Vec<String> = self.time.canal(canal).map(|c| c.bots.iter().filter_map(|b| self.time.bot(b)).filter_map(|b| b.chat.clone()).collect()).unwrap_or_default();
        for chat in chats {
            self.ciclos.zerar(&chat);
        }
        self.por_no_canal(canal, "", texto.trim(), None, cx);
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
        let quem = if autor.is_empty() { "usuário" } else { autor };
        let mut pedido = pedido_do_canal(&canal, quem, texto);
        if alvos.is_empty() && chat_do_autor.is_none() {
            // Sem "@nome": com líder, só ele recebe (ideia do OpenBot: um responde ou passa adiante,
            // em vez de cada bot do canal gastar um turno com a mesma fala). Sem líder, todos.
            match self.lider_do_canal(&canal) {
                Some(lider) => {
                    let colegas: Vec<&str> = do_canal.iter().filter(|b| b.id != lider.id).map(|b| b.nome.as_str()).collect();
                    pedido.push_str(&nota_do_lider(&colegas));
                    alvos = vec![lider.id.clone()];
                }
                None => alvos = do_canal.iter().map(|b| b.id.clone()).collect(),
            }
        }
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

    /// Marca (ou tira) a hora do fluxo. Marcada para um momento que hoje já passou, a primeira
    /// passada fica para o próximo dia: senão ligar a hora às 14h com 08:00 no campo rodava o fluxo
    /// em 15 s, com você ainda montando.
    pub fn marcar_hora_do_fluxo(&mut self, id: &str, com_hora: bool, horario: Horario, cx: &mut Context<Self>) {
        use chrono::{Datelike as _, Timelike as _};
        let local = crate::modelo::no_fuso_local(agora() as i64);
        let (minutos, hoje) = (local.hour() * 60 + local.minute(), (local.year(), local.ordinal()));
        let ontem = local.date_naive().pred_opt().map(|d| (d.year(), d.ordinal()));
        self.mudar_fluxo(
            id,
            |f| {
                // A hora "perdida" é só a de um dia em que ela já estava marcada: ligar agora um
                // fluxo que rodou semana passada não conta os dias de antes como perdidos.
                if com_hora && let Some(ontem) = ontem {
                    f.dia_da_ultima = Some(f.dia_da_ultima.filter(|d| *d >= ontem).unwrap_or(ontem));
                }
                if com_hora && horario.minutos() <= minutos {
                    f.dia_da_ultima = Some(hoje);
                }
                (f.com_hora, f.horario, f.a_cada) = (com_hora, Some(horario), None);
            },
            cx,
        );
    }

    /// Liga o intervalo: o fluxo passa a rodar de tanto em tanto tempo, e a primeira passada é
    /// daqui a um intervalo (não agora, com você ainda montando).
    pub fn marcar_intervalo_do_fluxo(&mut self, id: &str, minutos: u32, cx: &mut Context<Self>) {
        let ligado_em = agora();
        self.mudar_fluxo(id, |f| (f.com_hora, f.a_cada, f.ultima_em) = (true, Some(minutos.max(INTERVALO_MINIMO)), Some(ligado_em)), cx);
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
        self.rodar_fluxo_com(id, String::new(), cx)
    }

    /// Começa uma passada com o que o gatilho passou (o `{{entrada}}` dos pedidos).
    pub fn rodar_fluxo_com(&mut self, id: &str, entrada: String, cx: &mut Context<Self>) -> Result<(), String> {
        let fluxo = self.time.fluxo(id).cloned().ok_or("Esse fluxo não existe mais.")?;
        if fluxo.corrida.as_ref().is_some_and(Corrida::viva) {
            return Err("Este fluxo já está rodando.".into());
        }
        self.conferir_fluxo(&fluxo)?;
        self.mudar_corrida(id, |f| f.corrida = Some(Corrida { estado: EstadoDaCorrida::Rodando, comecou_em: agora(), entrada, ..Default::default() }));
        self.mandar_grupo(id, false, cx);
        Ok(())
    }

    /// O gatilho de fora: `vitral --fluxo <nome> [entrada]`, de um script, do cron ou de outro
    /// programa (o lugar do webhook do OpenBot, sem abrir porta nenhuma: vai pelo mesmo canal
    /// entre o comando e o app aberto, com a senha dele). O que não roda vira um aviso na janela.
    pub fn rodar_fluxo_pelo_nome(&mut self, nome: &str, entrada: Option<String>, cx: &mut Context<Self>) {
        let chave = chave_do_nome(nome);
        let id = self.time.fluxos.iter().find(|f| f.id == nome).or_else(|| self.time.fluxos.iter().find(|f| !chave.is_empty() && chave_do_nome(&f.nome) == chave)).map(|f| f.id.clone());
        let resultado = match id {
            Some(id) => self.rodar_fluxo_com(&id, entrada.unwrap_or_default(), cx),
            None => Err("não existe um fluxo com esse nome.".to_string()),
        };
        if let Err(erro) = resultado {
            let texto = format!("O fluxo \"{nome}\" não rodou pelo comando: {erro}");
            self.registrar("fluxo", "vitral", "", &texto);
            self.avisos_ao_abrir.push(texto);
        }
        cx.notify();
    }

    /// O fluxo pode andar: toda etapa tem bot e pedido, e os campos e as condições estão bem
    /// escritos. Uma passada (ou a continuação de uma) é coisa sua: o freio de ciclo entre os
    /// bots dela recomeça.
    fn conferir_fluxo(&mut self, fluxo: &Fluxo) -> Result<(), String> {
        if fluxo.etapas.is_empty() {
            return Err("O fluxo não tem etapas.".into());
        }
        if let Some(n) = fluxo.etapas.iter().position(|e| self.time.bot(&e.bot).is_none()) {
            return Err(format!("A etapa {} está sem bot.", n + 1));
        }
        if let Some(n) = fluxo.etapas.iter().position(|e| e.pedido.trim().is_empty()) {
            return Err(format!("A etapa {} está sem pedido.", n + 1));
        }
        if let Some(erro) = fluxo.erro_de_escrita() {
            return Err(erro);
        }
        let chats: Vec<String> = fluxo.etapas.iter().filter_map(|e| self.time.bot(&e.bot)).filter_map(|b| b.chat.clone()).collect();
        for chat in chats {
            self.ciclos.zerar(&chat);
        }
        Ok(())
    }

    /// Continua a passada que falhou ou foi parada, da etapa em que estava (ideia do OpenBot:
    /// repetir só o passo que falhou, com o pedido como está agora, então o conserto vale). O que
    /// as etapas de antes devolveram segue guardado; as que rodam juntas repetem juntas, e a
    /// etapa que pede aprovação pede de novo.
    pub fn continuar_fluxo(&mut self, id: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let fluxo = self.time.fluxo(id).cloned().ok_or("Esse fluxo não existe mais.")?;
        if !fluxo.corrida.as_ref().is_some_and(|c| c.da_para_continuar(fluxo.etapas.len())) {
            return Err("Não há passada para continuar.".into());
        }
        self.conferir_fluxo(&fluxo)?;
        self.mudar_corrida(id, |f| {
            if let Some(c) = f.corrida.as_mut() {
                c.voltar_ao_grupo();
                c.estado = EstadoDaCorrida::Rodando;
            }
        });
        self.mandar_grupo(id, false, cx);
        Ok(())
    }

    fn mudar_corrida(&mut self, id: &str, f: impl FnOnce(&mut Fluxo)) {
        if let Some(fluxo) = self.time.fluxos.iter_mut().find(|x| x.id == id) {
            f(fluxo);
        }
    }

    /// A passada acabou (terminou ou falhou): o estado, o histórico e o aviso.
    fn fechar_corrida(&mut self, id: &str, estado: EstadoDaCorrida, cx: &mut Context<Self>) {
        let Some(fluxo) = self.time.fluxo(id).cloned() else {
            return;
        };
        let aviso = match &estado {
            EstadoDaCorrida::Feita => Some((format!("O fluxo \"{}\" terminou.", fluxo.nome), false)),
            EstadoDaCorrida::Falhou(_) => Some((format!("O fluxo \"{}\" parou: a etapa {} falhou.", fluxo.nome, fluxo.corrida.as_ref().map_or(0, |c| c.etapa) + 1), true)),
            _ => None,
        };
        self.mudar_corrida(id, |f| {
            if let Some(c) = f.corrida.as_mut() {
                c.estado = estado;
                c.pendentes.clear();
            }
            f.guardar_passada(agora());
        });
        if let Some((texto, urgente)) = aviso {
            self.avisar_do_fluxo(&fluxo, &texto, urgente);
        }
        self.time_mudou(cx);
        self.salvar_time();
    }

    /// Entrega o grupo em curso (a etapa, ou as que rodam juntas) aos bots dele. Antes confere a
    /// condição de cada etapa, sem modelo: a que não vale é pulada, e o grupo todo pulado passa
    /// ao seguinte. Para na aprovação se a primeira do grupo a pede e ela ainda não veio.
    fn mandar_grupo(&mut self, id: &str, mut aprovado: bool, cx: &mut Context<Self>) {
        loop {
            let Some(fluxo) = self.time.fluxo(id).cloned() else {
                return;
            };
            let Some(corrida) = fluxo.corrida.clone() else {
                return;
            };
            let grupo = fluxo.grupo(corrida.etapa);
            if grupo.is_empty() {
                // Acabaram as etapas: as últimas foram puladas. A última fica como a etapa em que
                // a passada acabou.
                self.mudar_corrida(id, |f| {
                    if let Some(c) = f.corrida.as_mut() {
                        c.etapa = fluxo.etapas.len().saturating_sub(1);
                    }
                });
                self.fechar_corrida(id, EstadoDaCorrida::Feita, cx);
                return;
            }
            let mut rodam: Vec<usize> = Vec::new();
            for n in grupo.clone() {
                match vale(&fluxo.etapas[n].se, &corrida) {
                    Ok(true) => rodam.push(n),
                    Ok(false) => {}
                    Err(erro) => {
                        self.fechar_corrida(id, EstadoDaCorrida::Falhou(format!("etapa {}: {erro}", n + 1)), cx);
                        return;
                    }
                }
            }
            let puladas: Vec<usize> = grupo.clone().filter(|n| !rodam.contains(n)).collect();
            let pular = |c: &mut Corrida| {
                for n in &puladas {
                    c.guardar_saida(*n, String::new());
                    if !c.puladas.contains(n) {
                        c.puladas.push(*n);
                    }
                }
            };
            if rodam.is_empty() {
                self.mudar_corrida(id, |f| {
                    if let Some(c) = f.corrida.as_mut() {
                        pular(c);
                        c.etapa = grupo.end;
                    }
                });
                aprovado = false;
                continue;
            }
            if fluxo.etapas[grupo.start].aprovar && !aprovado {
                self.mudar_corrida(id, |f| {
                    if let Some(c) = f.corrida.as_mut() {
                        c.estado = EstadoDaCorrida::EsperandoVoce;
                    }
                });
                self.avisar_do_fluxo(&fluxo, &format!("O fluxo \"{}\" espera você aprovar a etapa {}.", fluxo.nome, grupo.start + 1), true);
                self.time_mudou(cx);
                self.salvar_time();
                return;
            }
            let mut falha = None;
            for &n in &rodam {
                match self.chat_do_bot(&fluxo.etapas[n].bot, cx) {
                    Ok(chat) => {
                        let de = format!("fluxo {} etapa {} \"{}\"", fluxo.id, n + 1, fluxo.nome);
                        self.entregar_entrada(&chat, Entrada { de: Some(de), texto: pedido_da_etapa(&fluxo, n, &corrida), ..Default::default() }, cx);
                    }
                    Err(erro) => {
                        falha = Some(erro);
                        break;
                    }
                }
            }
            if let Some(erro) = falha {
                self.fechar_corrida(id, EstadoDaCorrida::Falhou(erro), cx);
                return;
            }
            self.mudar_corrida(id, |f| {
                if let Some(c) = f.corrida.as_mut() {
                    pular(c);
                    (c.estado, c.pendentes) = (EstadoDaCorrida::Rodando, rodam);
                }
            });
            self.time_mudou(cx);
            self.salvar_time();
            return;
        }
    }

    /// O aviso do sistema de um fluxo, com a janela em segundo plano (pelo chat do bot da etapa).
    fn avisar_do_fluxo(&mut self, fluxo: &Fluxo, texto: &str, urgente: bool) {
        if self.janela_ativa {
            return;
        }
        let chat = fluxo.corrida.as_ref().and_then(|c| fluxo.etapas.get(c.etapa.min(fluxo.etapas.len().saturating_sub(1)))).and_then(|e| self.time.bot(&e.bot)).and_then(|b| b.chat.clone());
        if let Some(chat) = chat.and_then(|c| self.chat_mut(&c).map(Chat::copia_sem_itens)) {
            self.notificar(&chat, texto, Assunto::Bots(urgente));
        }
    }

    /// Você aprovou a etapa que esperava: ela (e as que rodam junto) vai para os bots.
    pub fn aprovar_etapa(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.time.fluxo(id).and_then(|f| f.corrida.as_ref()).is_some_and(|c| c.estado == EstadoDaCorrida::EsperandoVoce) {
            self.mandar_grupo(id, true, cx);
        }
    }

    /// Para a passada, e o fluxo não segue. O bot que está no turno DA ETAPA é interrompido; a
    /// etapa que ainda esperava na fila dele (atrás de outro trabalho) só sai da fila: o que o
    /// bot está fazendo para outro não é cortado.
    pub fn parar_fluxo(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(fluxo) = self.time.fluxo(id).cloned() else {
            return;
        };
        let Some(corrida) = fluxo.corrida.as_ref().filter(|c| c.viva()) else {
            return;
        };
        let mut chats: Vec<String> = Vec::new();
        if corrida.estado == EstadoDaCorrida::Rodando {
            for chat in corrida.pendentes.iter().filter_map(|n| fluxo.etapas.get(*n)).filter_map(|e| self.time.bot(&e.bot)).filter_map(|b| b.chat.clone()) {
                if !chats.contains(&chat) {
                    chats.push(chat);
                }
            }
        }
        self.mudar_corrida(id, |f| {
            if let Some(c) = f.corrida.as_mut() {
                c.estado = EstadoDaCorrida::Parada;
                c.pendentes.clear();
            }
            f.guardar_passada(agora());
        });
        let prefixo = format!("fluxo {id} ");
        let da_etapa = |e: &Entrada| e.de.as_deref().is_some_and(|de| de.starts_with(&prefixo));
        for chat in chats {
            let no_turno = matches!(self.execucao(&chat), Execucao::Rodando { .. } | Execucao::EsperandoVoce) && self.ultima_entrada.get(&chat).is_some_and(|(_, m)| m.iter().any(da_etapa));
            if no_turno {
                self.parar(&chat, cx);
            }
            if let Some(fila) = self.filas.get_mut(&chat) {
                fila.retain(|e| !da_etapa(e));
                if fila.is_empty() {
                    self.filas.remove(&chat);
                }
                self.salvar();
            }
        }
        self.time_mudou(cx);
        self.salvar_time();
    }

    /// O turno de uma etapa acabou: o resultado fica guardado e, quando o grupo dela termina, o
    /// seguinte começa (ou o fluxo termina). A etapa que tinha campos a devolver e não os
    /// devolveu falha, como a que deu erro.
    fn etapa_terminou(&mut self, id: &str, etapa: Option<usize>, chat: &str, erro: bool, texto: &str, cx: &mut Context<Self>) {
        let Some(fluxo) = self.time.fluxo(id).cloned() else {
            return;
        };
        let Some(corrida) = fluxo.corrida.as_ref().filter(|c| c.estado == EstadoDaCorrida::Rodando) else {
            return;
        };
        // Só o chat do bot de uma etapa que está com os bots fecha a etapa.
        let n = etapa.unwrap_or(corrida.etapa);
        let da_etapa = corrida.pendentes.contains(&n) && fluxo.etapas.get(n).and_then(|e| self.time.bot(&e.bot)).and_then(|b| b.chat.as_deref()) == Some(chat);
        if !da_etapa {
            return;
        }
        let saida = texto.trim().to_string();
        let sem_campos = !erro && ler_campos(&fluxo.etapas[n].campos).is_ok_and(|c| !c.is_empty()) && !corrida.campos.contains_key(&n);
        if erro || sem_campos {
            let motivo = if erro { uma_linha(&saida, 200) } else { format!("a etapa {} terminou sem devolver os campos (responder_etapa)", n + 1) };
            self.fechar_corrida(id, EstadoDaCorrida::Falhou(motivo), cx);
            return;
        }
        let grupo = fluxo.grupo(corrida.etapa);
        let acabou_o_grupo = corrida.pendentes.iter().all(|p| *p == n);
        self.mudar_corrida(id, |f| {
            if let Some(c) = f.corrida.as_mut() {
                c.guardar_saida(n, saida);
                c.pendentes.retain(|p| *p != n);
                if acabou_o_grupo {
                    c.etapa = grupo.end;
                }
            }
        });
        if acabou_o_grupo && grupo.end >= fluxo.etapas.len() {
            // A última fica como a etapa em que a passada acabou.
            self.mudar_corrida(id, |f| {
                if let Some(c) = f.corrida.as_mut() {
                    c.etapa = fluxo.etapas.len() - 1;
                }
            });
            self.fechar_corrida(id, EstadoDaCorrida::Feita, cx);
        } else if acabou_o_grupo {
            self.mandar_grupo(id, false, cx);
        } else {
            self.time_mudou(cx);
            self.salvar_time();
        }
    }

    /// `responder_etapa`: o bot entrega os campos da etapa de fluxo em que está (o turno dele veio
    /// de uma entrada `fluxo <id> etapa <n>`). São conferidos na hora contra o que a etapa pede, e
    /// o erro volta para ele consertar no mesmo turno.
    fn responder_etapa(&mut self, chat: &Chat, campos: &Value, cx: &mut Context<Self>) -> Resposta {
        let da_etapa = self.ultima_entrada.get(&chat.id).and_then(|(_, entradas)| {
            entradas.iter().filter_map(|e| e.de.as_deref()).find_map(|de| match origem_da_entrada(de) {
                Some(Origem::Fluxo(id, Some(n))) => Some((id.to_string(), n)),
                _ => None,
            })
        });
        let Some((id, n)) = da_etapa.filter(|_| matches!(self.execucao(&chat.id), Execucao::Rodando { .. } | Execucao::EsperandoVoce)) else {
            return Resposta::erro("Você não está numa etapa de fluxo agora: responder_etapa só vale no turno de uma etapa que pede campos.");
        };
        let pedidos = self.time.fluxo(&id).and_then(|f| f.etapas.get(n)).and_then(|e| ler_campos(&e.campos).ok()).unwrap_or_default();
        if pedidos.is_empty() {
            return Resposta::erro("Esta etapa não pede campos: termine o turno com o resultado em texto.");
        }
        let Some(dados) = campos.as_object() else {
            return Resposta::erro("Mande os campos em `campos`, como um objeto: {\"nome\": valor}.");
        };
        match validar_campos(&pedidos, dados) {
            Ok(certos) => {
                self.mudar_corrida(&id, |f| {
                    if let Some(c) = f.corrida.as_mut() {
                        c.campos.insert(n, certos);
                    }
                });
                self.time_mudou(cx);
                Resposta::ok("Campos guardados. Agora termine o turno com o resultado da etapa em texto.")
            }
            Err(erro) => Resposta::erro(format!("Campos recusados: {erro}. Conserte e chame responder_etapa de novo.")),
        }
    }

    /// Os fluxos cuja hora marcada ou cujo intervalo chegou começam. Chamada pela rotina de 15 s.
    /// A hora: uma passada por dia; com o app fechado na hora, ao abrir no mesmo dia. A hora de
    /// um dia anterior que passou em branco (o app ficou fechado) vira UMA passada ao abrir, por
    /// mais dias que tenham passado (ideia do OpenBot), e a de hoje continua valendo.
    pub(super) fn fluxos_da_hora(&mut self, cx: &mut Context<Self>) {
        use chrono::{Datelike as _, Timelike as _};
        if self.somente_leitura.is_some() {
            return;
        }
        enum Marca {
            Dia((i32, u32)),
            Intervalo,
        }
        let segundos = agora();
        let local = crate::modelo::no_fuso_local(segundos as i64);
        let (dia_da_semana, minutos, data) = (local.weekday().num_days_from_monday() as u8, local.hour() * 60 + local.minute(), local.date_naive());
        let hoje = (data.year(), data.ordinal());
        let ontem = data.pred_opt().map(|d| (d.year(), d.ordinal()));
        let da_hora: Vec<(String, Marca)> = self
            .time
            .fluxos
            .iter()
            .filter(|f| f.com_hora && !f.corrida.as_ref().is_some_and(Corrida::viva))
            .filter_map(|f| {
                if f.a_cada.is_some() {
                    return f.intervalo_chegou(segundos).then(|| (f.id.clone(), Marca::Intervalo));
                }
                let horario = f.horario.as_ref()?;
                let rodou_hoje = f.dia_da_ultima == Some(hoje);
                if horario.chegou(dia_da_semana, minutos, rodou_hoje) {
                    return Some((f.id.clone(), Marca::Dia(hoje)));
                }
                let ultima = f.dia_da_ultima.filter(|_| !rodou_hoje).and_then(|(ano, dia)| chrono::NaiveDate::from_yo_opt(ano, dia))?;
                let dias_desde = u32::try_from((data - ultima).num_days()).ok()?;
                (horario.perdeu(dias_desde, dia_da_semana)).then(|| ontem.map(|ontem| (f.id.clone(), Marca::Dia(ontem)))).flatten()
            })
            .collect();
        for (id, marca) in da_hora {
            self.mudar_corrida(&id, |f| match marca {
                Marca::Dia(dia) => f.dia_da_ultima = Some(dia),
                Marca::Intervalo => f.ultima_em = Some(segundos),
            });
            if let Err(erro) = self.rodar_fluxo(&id, cx) {
                self.mudar_corrida(&id, |f| {
                    f.corrida = Some(Corrida { estado: EstadoDaCorrida::Falhou(erro), comecou_em: agora(), ..Default::default() });
                    f.guardar_passada(agora());
                });
                self.time_mudou(cx);
            }
        }
    }

    // ---------- o fim do turno ----------

    /// O turno de um chat acabou: a resposta dele vai para o canal, para o fluxo ou para o chat
    /// que pediu, conforme as entradas que abriram o turno. Com um pedido a um colega ainda sem
    /// resposta, ela fica guardada. Diz se o turno era do time (aí ele não ganha a revisão do
    /// outro agente nem a da memória por cima, que rodariam antes da etapa seguinte do mesmo bot).
    pub(super) fn fim_de_turno_do_time(&mut self, chat_id: &str, erro: bool, texto: &str, cx: &mut Context<Self>) -> bool {
        let do_time = self.entregar_o_turno_do_time(chat_id, erro, texto, cx);
        self.rever_a_memoria_do_bot(chat_id, erro, cx);
        do_time
    }

    /// `lembrar` e `esquecer`: a memória do bot do chat (só o chat de um bot tem uma).
    fn memoria_do_bot(&mut self, chat: &Chat, ferramenta: &str, texto: &str, cx: &mut Context<Self>) -> Resposta {
        let Some(bot) = chat.bot.as_deref().and_then(|id| self.time.bots.iter_mut().find(|b| b.id == id)) else {
            return Resposta::erro("Só o chat de um bot do time tem memória de bot.");
        };
        let feito = if ferramenta == "lembrar" { bot.lembrar(texto).map(|n| format!("Guardado na sua memória (lembrança {n}).")) } else { bot.esquecer(texto).map(|saiu| format!("Saiu da sua memória: {saiu}")) };
        match feito {
            Ok(texto) => {
                self.time_mudou(cx);
                self.salvar_time();
                Resposta::ok(texto)
            }
            Err(erro) => Resposta::erro(erro),
        }
    }

    /// De tantos em tantos turnos, o chat de um bot recebe o pedido de rever a memória dele. Só
    /// com o bot livre: sem nada na fila e sem dever resposta a ninguém.
    fn rever_a_memoria_do_bot(&mut self, chat_id: &str, erro: bool, cx: &mut Context<Self>) {
        let Some(bot) = self.chat_gravado(chat_id).and_then(|c| c.bot.clone()).filter(|b| self.time.bot(b).is_some()) else {
            return;
        };
        let da_revisao = self.ultima_entrada.get(chat_id).is_some_and(|(_, entradas)| entradas.iter().any(|e| e.texto == crate::prompts::REVER_A_MEMORIA_DO_BOT));
        if erro || da_revisao || self.somente_leitura.is_some() {
            return;
        }
        // Com a lista de "Até terminar" aberta, a próxima resposta já é da lista: a revisão fica para
        // depois de ela fechar.
        let ocupado = self.na_fila(chat_id) > 0 || self.esperas_do_time.contains_key(chat_id) || self.segue_sozinha(chat_id);
        let turnos = self.turnos_do_bot.entry(bot.clone()).or_default();
        *turnos += 1;
        if *turnos < REVER_A_MEMORIA_A_CADA || ocupado {
            return;
        }
        self.turnos_do_bot.remove(&bot);
        self.entregar_entrada(chat_id, Entrada { de: Some("Vitral".into()), texto: crate::prompts::REVER_A_MEMORIA_DO_BOT.into(), ..Default::default() }, cx);
    }

    fn entregar_o_turno_do_time(&mut self, chat_id: &str, erro: bool, texto: &str, cx: &mut Context<Self>) -> bool {
        let Some((_, entradas)) = self.ultima_entrada.get(chat_id).cloned() else {
            return false;
        };
        let (do_turno, respostas) = devidas_das_entradas(&entradas);
        let esperava = self.esperas_do_time.contains_key(chat_id);
        if do_turno.is_empty() && respostas == 0 && !esperava {
            return false;
        }
        let mut espera = self.esperas_do_time.remove(chat_id).unwrap_or_default();
        let agora_saem = fechar_turno(&mut espera, do_turno, respostas, erro);
        if espera != EsperaDoColega::default() {
            self.esperas_do_time.insert(chat_id.to_string(), espera);
        }
        self.entregar_devidas(chat_id, agora_saem, erro, texto, cx);
        true
    }

    /// O turno que roda (ou que acabou de acabar) deve resposta a um canal, a um fluxo ou a quem pediu.
    pub(super) fn turno_do_time(&self, chat_id: &str) -> bool {
        self.esperas_do_time.get(chat_id).is_some_and(|e| !e.devidas.is_empty())
            || self.ultima_entrada.get(chat_id).is_some_and(|(_, entradas)| !devidas_das_entradas(entradas).0.is_empty())
    }

    /// Este chat pediu algo a um bot, e a resposta ainda não chegou.
    pub(super) fn espera_um_bot(&self, chat_id: &str) -> bool {
        self.esperas_do_time.contains_key(chat_id)
    }

    /// O turno de um chat acabou sem passar pelo fim: você o parou, o processo caiu. Quem esperava
    /// a resposta dele (o canal, a etapa, o chat que pediu) fica sabendo, em vez de esperar para
    /// sempre.
    pub(super) fn turno_do_time_morreu(&mut self, chat_id: &str, cx: &mut Context<Self>) {
        let entradas = self.ultima_entrada.get(chat_id).map(|(_, m)| m.clone()).unwrap_or_default();
        let (do_turno, _) = devidas_das_entradas(&entradas);
        let mut espera = self.esperas_do_time.remove(chat_id).unwrap_or_default();
        let devidas = fechar_turno(&mut espera, do_turno, 0, true);
        self.entregar_devidas(chat_id, devidas, true, "o turno foi interrompido antes de terminar", cx);
    }

    /// Leva o texto final (ou a falha) a cada origem que o esperava.
    fn entregar_devidas(&mut self, chat_id: &str, devidas: Vec<Devida>, erro: bool, texto: &str, cx: &mut Context<Self>) {
        if devidas.is_empty() {
            return;
        }
        let Some(chat) = self.chat_mut(chat_id).map(Chat::copia_sem_itens) else {
            return;
        };
        let quem = self.nome_de_quem_fala(&chat);
        for devida in devidas {
            match origem_da_entrada(&devida.de) {
                Some(Origem::Canal(canal)) => {
                    let fala = if erro { format!("Não consegui responder: {}", uma_linha(texto, 200)) } else { texto.trim().to_string() };
                    if !fala.is_empty() {
                        self.por_no_canal(&canal.to_string(), &quem, &fala, Some(chat_id), cx);
                    }
                }
                Some(Origem::Fluxo(fluxo, etapa)) => self.etapa_terminou(&fluxo.to_string(), etapa, chat_id, erro, texto, cx),
                Some(Origem::Pedido) => {
                    if let Some(volta) = devida.remetente.as_deref().filter(|r| self.chat_gravado(r).is_some_and(|c| !c.arquivado)) {
                        let corpo = if erro { format!("Não consegui fazer o que você pediu: {}", uma_linha(texto, 300)) } else { texto.trim().to_string() };
                        // A resposta a um pedido sempre chega (não vira nota): quem pediu a espera.
                        let _ = self.contar_ciclo(chat_id, volta);
                        self.ate_terminar.respondeu(chat_id, volta);
                        let resposta = Entrada { de: Some(format!("resposta de \"{quem}\" (chat {chat_id})")), texto: corpo, remetente: Some(chat_id.to_string()), ..Default::default() };
                        self.entregar_entrada(volta, resposta, cx);
                    }
                }
                None => {}
            }
        }
    }

    /// Ao abrir o app: a passada que ficou "rodando" quando ele fechou não tem mais turno nenhum
    /// por trás (nem as respostas guardadas, que só existem na memória). Vira parada, para o
    /// "Rodar agora" e a hora marcada voltarem a valer.
    pub(super) fn acertar_time_ao_abrir(time: &mut Time) -> bool {
        let mut mudou = false;
        for bot in &mut time.bots {
            mudou |= bot.acertar_reservas();
        }
        for fluxo in &mut time.fluxos {
            if let Some(corrida) = fluxo.corrida.as_mut().filter(|c| c.estado == EstadoDaCorrida::Rodando) {
                corrida.estado = EstadoDaCorrida::Falhou("o Vitral fechou com a etapa no meio".into());
                corrida.pendentes.clear();
                fluxo.guardar_passada(agora());
                mudou = true;
            }
        }
        mudou
    }

    // ---------- o modelo reserva ----------

    /// Quando o plano em que o chat roda renova, como o provedor informou: no Claude, o fim do
    /// limite da conta do turno (vem com a recusa); no Codex, a renovação da janela que encheu. Os
    /// outros agentes não dizem.
    pub(super) fn volta_do_plano(&self, chat: &Chat) -> Option<u64> {
        let renova = match chat.agente {
            Agente::Claude => {
                let conta = self.conta_do_turno.get(&chat.id).cloned().unwrap_or_else(|| self.conta_para(chat).id.clone());
                self.limite_para(&conta, &self.modelo_no_plano(chat))
            }
            Agente::Codex => {
                let uso = self.codex.as_ref()?.uso;
                let da_semana = uso.semana.is_some_and(|s| s >= 0.99);
                (if da_semana { uso.renova_semana } else { uso.renova_5h }).and_then(|r| u64::try_from(r).ok())
            }
            _ => None,
        }?;
        (renova > agora()).then_some(renova + FOLGA_DA_VOLTA)
    }

    /// O plano em que o bot roda bateu o limite: o chat passa para a próxima reserva da lista
    /// dele e o mesmo turno roda de novo (ideia do OpenBot: várias reservas em ordem, e a volta
    /// na hora em que o plano renova). Diz se passou.
    pub(super) fn passar_para_a_reserva(&mut self, chat_id: &str, erro: &str, cx: &mut Context<Self>) -> bool {
        let Some(chat) = self.chat_mut(chat_id).map(Chat::copia_sem_itens) else {
            return false;
        };
        // O limite que o revisor bateu não é o do bot.
        if !erro_de_limite(erro) || self.revisoes_do_par.contains_key(chat_id) {
            return false;
        }
        let Some((id, nome, reserva, ja_estava)) = self.bot_do_chat(&chat).and_then(|b| {
            let n = b.proxima_reserva(chat.agente, chat.modelo.as_deref())?;
            Some((b.id.clone(), b.nome.clone(), b.reservas[n].clone(), b.na_reserva_desde.is_some()))
        }) else {
            return false;
        };
        // A hora de voltar é a do plano do agente DELE: de uma reserva para a outra, ela fica.
        let volta = (!ja_estava).then(|| self.volta_do_plano(&chat));
        self.execucao.insert(chat_id.to_string(), Execucao::Parado);
        if !self.definir_agente(chat_id, reserva.agente, reserva.modelo.clone(), cx) {
            return false;
        }
        if let Some(bot) = self.time.bots.iter_mut().find(|b| b.id == id) {
            if let Some(volta) = volta {
                (bot.na_reserva_desde, bot.volta_em) = (Some(agora()), volta);
            }
        }
        self.time_sujo = true;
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
    use super::{Devida, EsperaDoColega, Origem, devidas_das_entradas, erro_de_limite, fechar_turno, origem_da_entrada};
    use crate::bots::{Corrida, EstadoDaCorrida, Fluxo, Time};
    use crate::modelo::Entrada;

    fn entrada(de: &str, remetente: Option<&str>) -> Entrada {
        Entrada { de: Some(de.into()), texto: "x".into(), remetente: remetente.map(str::to_string), ..Default::default() }
    }

    #[test]
    fn a_origem_sai_do_de_da_entrada() {
        assert_eq!(origem_da_entrada("canal a1b2 \"Geral\""), Some(Origem::Canal("a1b2")));
        assert_eq!(origem_da_entrada("fluxo f9 \"Relatório da manhã\""), Some(Origem::Fluxo("f9", None)));
        assert_eq!(origem_da_entrada("fluxo f9 etapa 3 \"Relatório da manhã\""), Some(Origem::Fluxo("f9", Some(2))));
        assert_eq!(origem_da_entrada("fluxo f9 etapa 0 \"x\""), Some(Origem::Fluxo("f9", None)));
        assert_eq!(origem_da_entrada("pedido de \"Revisor\" (chat x1)"), Some(Origem::Pedido));
        // A resposta a um pedido não é outro pedido (senão os dois responderiam sem parar), e a
        // mensagem comum entre chats não é do time.
        assert_eq!(origem_da_entrada("resposta de \"Revisor\" (chat x1)"), None);
        assert_eq!(origem_da_entrada("chat x1 \"Título\""), None);
        assert_eq!(origem_da_entrada("Vitral"), None);
    }

    #[test]
    fn so_o_limite_do_plano_leva_a_reserva() {
        assert!(erro_de_limite("Claude AI usage limit reached|1732730400"));
        assert!(erro_de_limite("You've hit your limit · resets 3pm"));
        assert!(erro_de_limite("Quota exceeded for this model"));
        // O limite de requisições por minuto passa sozinho, e o de contexto não é do plano.
        assert!(!erro_de_limite("429 rate_limit_error: This request would exceed your rate limit"));
        assert!(!erro_de_limite("prompt is too long: maximum context length limit"));
        assert!(!erro_de_limite("No conversation found with session ID"));
    }

    #[test]
    fn quem_pede_a_um_colega_so_responde_quando_a_resposta_dele_chega() {
        let canal = Devida { de: "canal c1 \"Geral\"".into(), remetente: None };
        // Turno 1: a fala do canal chegou, e o bot pediu ao colega (falta 1). Nada sai.
        let mut espera = EsperaDoColega { faltam: 1, ..Default::default() };
        let (do_turno, respostas) = devidas_das_entradas(&[entrada("canal c1 \"Geral\"", None), entrada("canal c1 \"Geral\"", None)]);
        assert_eq!((do_turno.clone(), respostas), (vec![canal.clone()], 0));
        assert!(fechar_turno(&mut espera, do_turno, respostas, false).is_empty());
        assert_eq!(espera, EsperaDoColega { devidas: vec![canal.clone()], faltam: 1 });
        // Turno 2: a resposta do colega chegou. Agora a resposta ao canal sai.
        let (do_turno, respostas) = devidas_das_entradas(&[entrada("resposta de \"Testador\" (chat t1)", Some("t1"))]);
        assert_eq!((do_turno.len(), respostas), (0, 1));
        assert_eq!(fechar_turno(&mut espera, do_turno, respostas, false), vec![canal.clone()]);
        assert_eq!(espera, EsperaDoColega::default());
        // Sem pedir a ninguém, o turno responde na hora.
        let pedido = Devida { de: "pedido de \"Revisor\" (chat r1)".into(), remetente: Some("r1".into()) };
        let (do_turno, respostas) = devidas_das_entradas(&[entrada("pedido de \"Revisor\" (chat r1)", Some("r1"))]);
        assert_eq!(fechar_turno(&mut EsperaDoColega::default(), do_turno, respostas, false), vec![pedido.clone()]);
        // O turno que falha (ou é parado) solta tudo o que devia, mesmo esperando um colega.
        let mut presa = EsperaDoColega { devidas: vec![canal.clone()], faltam: 2 };
        assert_eq!(fechar_turno(&mut presa, vec![pedido.clone()], 0, true), vec![canal, pedido]);
        assert_eq!(presa, EsperaDoColega::default());
        // A mensagem comum (sua, de outro chat, do Vitral) não deve nada a ninguém.
        let (do_turno, respostas) = devidas_das_entradas(&[entrada("chat x \"T\"", Some("x")), entrada("Vitral", None), Entrada::default()]);
        assert_eq!((do_turno.len(), respostas), (0, 0));
    }

    #[test]
    fn a_passada_que_ficou_no_meio_nao_continua_rodando_ao_abrir() {
        let corrida = |estado| Some(Corrida { etapa: 1, estado, ..Default::default() });
        let mut time = Time {
            fluxos: vec![
                Fluxo { id: "a".into(), corrida: corrida(EstadoDaCorrida::Rodando), ..Default::default() },
                Fluxo { id: "b".into(), corrida: corrida(EstadoDaCorrida::EsperandoVoce), ..Default::default() },
                Fluxo { id: "c".into(), corrida: corrida(EstadoDaCorrida::Feita), ..Default::default() },
                Fluxo { id: "d".into(), ..Default::default() },
            ],
            ..Default::default()
        };
        assert!(crate::motor::Motor::acertar_time_ao_abrir(&mut time));
        let estados: Vec<Option<EstadoDaCorrida>> = time.fluxos.iter().map(|f| f.corrida.as_ref().map(|c| c.estado.clone())).collect();
        assert!(matches!(estados[0], Some(EstadoDaCorrida::Falhou(_))));
        // A que esperava a sua aprovação continua esperando: não dependia de turno nenhum.
        assert_eq!(estados[1], Some(EstadoDaCorrida::EsperandoVoce));
        assert_eq!(estados[2], Some(EstadoDaCorrida::Feita));
        assert_eq!(estados[3], None);
        assert!(!time.fluxos[0].corrida.as_ref().unwrap().viva());
        assert!(!crate::motor::Motor::acertar_time_ao_abrir(&mut time));
    }
}
