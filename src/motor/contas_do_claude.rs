//! As contas do Claude no motor: a que cada chat usa, o limite do plano (a troca sozinha e a volta
//! à escolhida), o login perdido e a continuação na hora em que o limite renova. A regra da escolha
//! é pura e mora em `contas::escolha`; a leitura do erro, em `contas::limite`.
//!
//! A conta escolhida no chat (ou a padrão) não muda sozinha. Quando ela não pode rodar, cada turno
//! é desviado para outra que possa, com um aviso na conversa, e volta a ela quando o limite renova
//! ou o login é refeito (dono, 17/12/2026). Antes, cada chat gastava um turno falhado para
//! descobrir o limite, e ficava preso na outra conta depois.

use super::*;
use crate::contas::{
    escolha::{self, Escolhida, Motivo, Situacao},
    limite::{Limite, limite_no_erro, volta_no_erro},
};

/// Folga depois da hora em que o limite volta, para o plano já ter renovado de fato.
const FOLGA_DA_RETOMADA: u64 = 30;

/// A mensagem da continuação agendada depois de o Vitral ter sido fechado (o turno que parou não
/// está mais na memória para ser repetido).
const CONTINUE_DO_LIMITE: &str = "O que parou a resposta anterior (o limite do plano, ou um erro) já deve ter passado. Continue de onde parou.";

/// Abaixo disto numa leitura nova, a janela não está mais no limite: a recusa guardada caiu (o
/// plano renovou antes da hora, ou a conta mudou de plano).
const COM_FOLGA: f64 = 0.9;

impl Motor {
    // ---------- a escolha ----------

    /// Escolha de conta que vale para o chat: a dele, senão a padrão.
    pub fn escolha_de_conta(&self, chat: &Chat) -> String {
        chat.conta.clone().unwrap_or_else(|| self.escolha_padrao().to_string())
    }

    /// A conta padrão como escolhida (o vazio da config é a principal).
    pub fn escolha_padrao(&self) -> &str {
        if self.config.conta.is_empty() { contas::PRINCIPAL } else { &self.config.conta }
    }

    /// A conta que roda o próximo turno do chat.
    pub fn conta_para(&self, chat: &Chat) -> Conta {
        self.conta_do_id(&self.escolhida_para(chat).id)
    }

    /// A conta do próximo turno do chat e, se não é a escolhida, por quê.
    pub fn escolhida_para(&self, chat: &Chat) -> Escolhida {
        self.escolher(&self.escolha_de_conta(chat), &self.modelo_no_plano(chat))
    }

    /// A conta que um chat sem escolha própria usaria agora (a que o trilho mostra).
    pub fn conta_padrao(&self) -> Conta {
        self.conta_do_id(&self.escolhida_padrao().id)
    }

    pub fn escolhida_padrao(&self) -> Escolhida {
        self.escolher(self.escolha_padrao(), "")
    }

    fn escolher(&self, escolha: &str, modelo: &str) -> Escolhida {
        escolha::escolher(escolha, &self.situacoes(modelo), self.config.trocar_conta_no_limite)
            .unwrap_or_else(|| Escolhida { id: self.contas[0].id.clone(), desvio: None })
    }

    pub(super) fn conta_do_id(&self, id: &str) -> Conta {
        self.contas.iter().find(|c| c.id == id).unwrap_or(&self.contas[0]).clone()
    }

    pub fn nome_da_conta(&self, id: &str) -> String {
        self.contas.iter().find(|c| c.id == id).map_or_else(|| id.to_string(), |c| c.nome.clone())
    }

    /// Relê o login das contas dadas como sem ele: entrar pelo terminal, ou o arquivo que estava
    /// sendo regravado na hora da leitura, não desviam o turno.
    pub(super) fn reler_logins_que_faltam(&mut self) {
        for conta in self.contas.iter().filter(|c| !self.com_login.contains(&c.id)).cloned().collect::<Vec<_>>() {
            if busca::tem_login(&conta) {
                self.com_login.insert(conta.id);
            }
        }
    }

    /// O modelo do chat como ele aparece nos limites do plano: o escolhido, senão o último que
    /// respondeu ("" não casa com nenhum).
    pub(super) fn modelo_no_plano(&self, chat: &Chat) -> String {
        let escolhido = chat.modelo.clone().unwrap_or_else(|| self.config.modelo_chats.clone());
        if escolhido.is_empty() { chat.modelo_atual.clone().unwrap_or_default() } else { escolhido }
    }

    /// Como cada conta está para um turno neste modelo.
    fn situacoes(&self, modelo: &str) -> Vec<Situacao> {
        self.contas
            .iter()
            .map(|c| Situacao {
                id: c.id.clone(),
                sem_login: self.conta_sem_login(&c.id),
                // A principal sem o login guardado pode estar numa chave da API: só vai por último.
                duvidosa: self.recusadas.contains(&c.id) || !self.com_login.contains(&c.id),
                no_limite: self.limite_para(&c.id, modelo),
                aperto: escolha::aperto(&self.uso_da_conta(&c.id)),
            })
            .collect()
    }

    fn situacao_da_conta(&self, id: &str, modelo: &str) -> Option<Situacao> {
        self.situacoes(modelo).into_iter().find(|s| s.id == id)
    }

    // ---------- o limite ----------

    /// Quando a conta no limite do plano volta a receber turnos (None se ela não está nele): a
    /// recusa de um turno, ou uma janela lida em 100%.
    pub fn limite_vence(&self, conta: &str) -> Option<u64> {
        let agora = agora();
        let recusa = self.limite_ate.get(conta).copied().filter(|fim| *fim > agora);
        // Cheia e aceita: os créditos extras cobrem.
        let lido = (!self.cobertas.contains(conta))
            .then(|| escolha::esgotada_ate(self.uso_por_conta.get(conta)?, self.plano_por_conta.get(conta), agora))
            .flatten();
        recusa.max(lido)
    }

    /// O mesmo para um turno neste modelo: conta também o limite próprio dele ("Semana · Fable").
    pub(super) fn limite_para(&self, conta: &str, modelo: &str) -> Option<u64> {
        let agora = agora();
        let recusa = self
            .limite_de_modelo
            .iter()
            .filter(|((c, familia), fim)| c == conta && **fim > agora && escolha::do_modelo(familia, modelo))
            .map(|(_, fim)| *fim)
            .max();
        let lido = escolha::modelo_esgotado_ate(self.plano_por_conta.get(conta), modelo, agora);
        self.limite_vence(conta).max(recusa).max(lido)
    }

    /// Quando a conta volta para o modelo deste chat (a faixa do limite).
    pub fn limite_do_chat(&self, chat: &Chat, conta: &str) -> Option<u64> {
        self.limite_para(conta, &self.modelo_no_plano(chat))
    }

    pub fn uso_da_conta(&self, conta: &str) -> Uso {
        let uso = self.uso_por_conta.get(conta).copied().unwrap_or_default();
        // A conta no limite não recebe turno, então nenhum evento viria tirar a marca: ela vence
        // sozinha na hora em que o plano renova.
        Uso { bloqueado: self.limite_vence(conta).is_some(), ..uso }
    }

    /// O que o plano disse num turno (`rate_limit_event`): guarda até quando a conta, ou o modelo
    /// nela, fica de fora, ou solta a conta que voltou a aceitar.
    pub(super) fn marcar_limite(&mut self, chat_id: &str, bloqueado: bool, ate: Option<u64>, de_modelo: Option<String>, cheia: bool) {
        let conta = self.conta_do_turno.get(chat_id).cloned().unwrap_or_else(|| contas::PRINCIPAL.to_string());
        if let Some(familia) = de_modelo {
            let chave = (conta.clone(), familia);
            let fim = fim_do_limite(ate, self.limite_de_modelo.get(&chave).copied(), agora());
            self.limite_de_modelo.insert(chave, fim);
        }
        if bloqueado {
            self.cobertas.remove(&conta);
            let fim = fim_do_limite(ate, self.limite_ate.get(&conta).copied(), agora());
            self.limite_ate.insert(conta, fim);
        } else {
            self.limite_ate.remove(&conta);
            if cheia {
                self.cobertas.insert(conta);
            }
        }
    }

    /// Uma leitura nova do plano com folga solta a conta (ou o modelo) que estava marcada: o plano
    /// renovou antes da hora, ou mudou.
    pub(super) fn soltar_pela_leitura(&mut self, conta: &str, uso: &Uso, plano: &Plano) {
        let folga = |f: Option<f64>| f.is_some_and(|f| f < COM_FOLGA);
        if folga(uso.cinco_horas) && folga(uso.semana) {
            self.limite_ate.remove(conta);
        }
        self.limite_de_modelo
            .retain(|(c, familia), _| c != conta || plano.por_modelo.iter().any(|(nome, fracao, _)| *fracao >= COM_FOLGA && escolha::do_modelo(familia, nome)));
    }

    // ---------- o login ----------

    /// A conta não pode rodar sem entrar de novo: perdeu o login num turno (`login_perdido`), ou é
    /// uma conta extra sem o login guardado. A principal sem ele ainda pode rodar por uma chave da
    /// API, e no macOS o login mora no Chaveiro: aí só o turno diz.
    pub fn conta_sem_login(&self, id: &str) -> bool {
        let sem_arquivo = !cfg!(target_os = "macos") && id != contas::PRINCIPAL && !self.com_login.contains(id);
        self.sem_login.contains(id) || sem_arquivo
    }

    /// A conta aparece desconectada nas Contas: está sem login, ou a Anthropic recusou o token dela
    /// na busca do uso (dono, 16/11/2026: "tem que ter como ver se a conta desconectou e dar pra
    /// conectar de novo").
    pub fn conta_desconectada(&self, id: &str) -> bool {
        self.conta_sem_login(id) || self.recusadas.contains(id)
    }

    /// Marca (ou desmarca) a conta sem login e grava a lista quando ela muda.
    pub(super) fn marcar_sem_login(&mut self, id: &str, sem: bool) -> bool {
        let mudou = if sem { self.sem_login.insert(id.to_string()) } else { self.sem_login.remove(id) };
        if mudou {
            contas::salvar_sem_login(&self.sem_login);
        }
        mudou
    }

    /// O login da conta foi refeito no diálogo das Contas (item 8.3): ela volta à escolha, com o
    /// plano que o Claude Code disse.
    pub fn login_refeito(&mut self, id: &str, plano: String, cx: &mut Context<Self>) {
        self.marcar_sem_login(id, false);
        self.recusadas.remove(id);
        self.com_login.insert(id.to_string());
        if let Some(conta) = self.contas.iter_mut().find(|c| c.id == id)
            && !plano.is_empty()
        {
            conta.plano = plano;
        }
        if let Err(erro) = contas::salvar(&self.contas) {
            eprintln!("vitral: não salvou as contas: {erro:#}");
        }
        cx.notify();
    }

    pub fn adicionar_conta(&mut self, conta: Conta, cx: &mut Context<Self>) {
        // Entrar de novo numa conta devolve ela à escolha.
        self.marcar_sem_login(&conta.id, false);
        self.recusadas.remove(&conta.id);
        self.com_login.insert(conta.id.clone());
        self.contas.retain(|c| c.id != conta.id);
        self.contas.push(conta);
        let _ = contas::salvar(&self.contas);
        cx.notify();
    }

    /// Sai do login da conta principal (`claude auth logout`, em segundo plano): com uma conta só,
    /// é o jeito de trocar por outra (dono, 27/11/2026). O e-mail e o plano dela somem da tela, e
    /// ela fica sem login até entrar de novo.
    pub fn sair_da_conta_principal(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |motor, cx| {
            let saiu = cx
                .background_spawn(async move {
                    let mut comando = crate::processos::comando_leve(claude::binario_claude(), "logout");
                    comando
                        .args(["auth", "logout"])
                        .env_remove("CLAUDE_CONFIG_DIR")
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null());
                    let Ok((mut filho, _escopo)) = crate::processos::abrir(comando) else {
                        return false;
                    };
                    filho.wait().is_ok_and(|s| s.success())
                })
                .await;
            let _ = motor.update(cx, |m, cx| {
                if saiu {
                    if let Some(c) = m.contas.iter_mut().find(|c| c.id == contas::PRINCIPAL) {
                        c.email.clear();
                        c.plano.clear();
                    }
                    m.com_login.remove(contas::PRINCIPAL);
                    m.marcar_sem_login(contas::PRINCIPAL, true);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn remover_conta(&mut self, id: &str, cx: &mut Context<Self>) {
        if id == contas::PRINCIPAL {
            return;
        }
        self.contas.retain(|c| c.id != id);
        let _ = contas::salvar(&self.contas);
        contas::apagar_pasta(id);
        self.marcar_sem_login(id, false);
        for chat in &mut self.chats {
            if chat.conta.as_deref() == Some(id) {
                chat.conta = None;
            }
        }
        if self.config.conta == id {
            self.config.conta.clear();
            self.gravar_config();
        }
        self.salvar();
        cx.notify();
    }

    // ---------- o turno ----------

    /// A conta que rodou o último turno do chat (a que bateu no limite ou perdeu o login).
    pub fn conta_do_ultimo_turno(&self, chat: &str) -> Option<&Conta> {
        let id = self.conta_do_turno.get(chat)?;
        self.contas.iter().find(|c| &c.id == id)
    }

    /// O chat começa um turno na conta `nova`: diz na conversa quando ela não é a esperada (a
    /// escolhida está sem login ou no limite) e quando a escolhida volta. Uma vez por troca.
    pub(super) fn anunciar_conta(&mut self, chat: &Chat, nova: &Escolhida) {
        let anterior = self.conta_do_turno.get(&chat.id).cloned();
        let escolha = self.escolha_de_conta(chat);
        let desviado_de = self.desviados.remove(&chat.id);
        if nova.desvio.is_some() {
            self.desviados.insert(chat.id.clone(), escolha.clone());
        }
        if anterior.as_ref() == Some(&nova.id) {
            return;
        }
        let (para, modelo) = (self.nome_da_conta(&nova.id), self.modelo_no_plano(chat));
        // Na Automática não há escolhida: o motivo é o da conta do turno anterior.
        let (de, motivo) = match (nova.desvio, &anterior) {
            (Some(motivo), _) => (escolha, Some(motivo)),
            (None, Some(anterior)) if escolha == contas::AUTOMATICA => {
                let motivo = self.situacao_da_conta(anterior, &modelo).and_then(|s| match (s.sem_login, s.no_limite) {
                    (true, _) => Some(Motivo::SemLogin),
                    (_, Some(ate)) => Some(Motivo::NoLimite(ate)),
                    _ => None,
                });
                (anterior.clone(), motivo)
            }
            _ => (escolha, None),
        };
        let nome = self.nome_da_conta(&de);
        let texto = match motivo {
            Some(Motivo::SemLogin) => format!("A conta {nome} está sem login; continuando na conta {para}."),
            Some(Motivo::NoLimite(_)) => format!("A conta {nome} chegou ao limite do plano; continuando na conta {para}."),
            // A escolhida voltou a poder: o turno volta a ela.
            None if desviado_de.as_deref() == Some(nova.id.as_str()) => format!("De volta à conta {para}."),
            None => return,
        };
        self.avisar(&chat.id, &texto, false);
    }

    /// O turno que falhou roda de novo já, na conta que pode (o aviso da troca sai no começo dele).
    fn repetir_na_conta_que_pode(&mut self, chat: &str, cx: &mut Context<Self>) {
        self.execucao.insert(chat.to_string(), Execucao::Parado);
        if let Some(mensagens) = self.entrada_para_repetir(chat) {
            self.comecar_turno_com(chat, mensagens, false, cx);
        }
    }

    /// O Claude Code disse que o login da conta do turno se perdeu ("OAuth token revoked", "OAuth
    /// session expired and could not be refreshed"). Tentar de novo na mesma conta falha igual, e
    /// era o que o chat fazia (dono, 16/11/2026). A conta sai da escolha e, havendo outra que
    /// possa, o mesmo turno roda de novo nela; sem outra, o aviso diz onde entrar de novo e o erro
    /// segue o caminho normal. Devolve `true` se repetiu o turno.
    pub(super) fn login_perdido(&mut self, chat: &str, erro: &str, cx: &mut Context<Self>) -> bool {
        if !falha_de_login(erro) {
            return false;
        }
        let Some(c) = self.chat_mut(chat).map(Chat::copia_sem_itens) else {
            return false;
        };
        let Some(atual) = self.conta_do_turno.get(chat).cloned().filter(|_| c.agente == Agente::Claude) else {
            return false;
        };
        self.marcar_sem_login(&atual, true);
        if self.pode_noutra_conta(&c, &atual) {
            self.repetir_na_conta_que_pode(chat, cx);
            return true;
        }
        let nome = self.nome_da_conta(&atual);
        self.avisar(
            chat,
            &format!("A conta {nome} perdeu o login no Claude Code. Entre nela de novo em Configurações > Agentes > Claude Code e use Tentar de novo."),
            true,
        );
        false
    }

    /// O próximo turno do chat iria noutra conta que não `atual`, e ela pode rodar agora. O turno do
    /// revisor não se repete: a mensagem guardada é a do trabalho, e não o pedido dele.
    fn pode_noutra_conta(&self, chat: &Chat, atual: &str) -> bool {
        if self.revisoes_do_par.contains_key(&chat.id) {
            return false;
        }
        let nova = self.escolhida_para(chat);
        nova.id != atual && self.situacao_da_conta(&nova.id, &self.modelo_no_plano(chat)).is_some_and(|s| s.pode())
    }

    /// Depois de um erro de limite, marca a conta (ou só o modelo nela) e repete o turno em outra
    /// que possa: na Automática, sempre; numa conta escolhida à mão, com a opção
    /// `trocar_conta_no_limite` (ligada de fábrica). Sem outra, o aviso diz o que falta (entrar na
    /// que está sem login, ou esperar a primeira que volta).
    pub(super) fn trocar_de_conta(&mut self, chat: &str, erro: &str, cx: &mut Context<Self>) -> bool {
        let Some(c) = self.chat_mut(chat).map(Chat::copia_sem_itens).filter(|c| c.agente == Agente::Claude) else {
            return false;
        };
        let Some(atual) = self.conta_do_turno.get(chat).cloned() else {
            return false;
        };
        let agora = agora();
        let recusada = self.limite_ate.get(&atual).copied().filter(|fim| *fim > agora);
        let Some(limite) = limite_no_erro(erro).or(recusada.map(|_| Limite::Conta)) else {
            return false;
        };
        let dito = volta_no_erro(erro, agora).and_then(|v| v.segundos(agora));
        match &limite {
            Limite::Conta => {
                self.cobertas.remove(&atual);
                let fim = fim_do_limite(recusada.max(dito), None, agora);
                self.limite_ate.insert(atual.clone(), fim);
            }
            Limite::Modelo(nome) => {
                let chave = (atual.clone(), nome.to_lowercase());
                let fim = fim_do_limite(self.limite_de_modelo.get(&chave).copied().max(dito), None, agora);
                self.limite_de_modelo.insert(chave, fim);
            }
        }
        if self.contas.len() < 2 {
            return false;
        }
        if self.pode_noutra_conta(&c, &atual) {
            self.repetir_na_conta_que_pode(chat, cx);
            return true;
        }
        if let Some(aviso) = self.sem_outra_conta(&c, &atual, &limite) {
            self.avisar(chat, &aviso, false);
        }
        false
    }

    /// Por que não há outra conta para o turno que bateu no limite: uma está só sem login, ou
    /// todas estão no limite. `None` quando há uma livre (a troca sozinha está desligada, e a faixa
    /// tem o "Continuar na …").
    fn sem_outra_conta(&self, chat: &Chat, atual: &str, limite: &Limite) -> Option<String> {
        let situacoes = self.situacoes(&self.modelo_no_plano(chat));
        let outras: Vec<&Situacao> = situacoes.iter().filter(|s| s.id != atual).collect();
        if outras.iter().any(|s| s.pode()) {
            return None;
        }
        if let Some(sem) = outras.iter().find(|s| s.sem_login) {
            return Some(format!(
                "A conta {} chegou ao limite do plano, e a {} está sem login. Entre nela para continuar.",
                self.nome_da_conta(atual),
                self.nome_da_conta(&sem.id)
            ));
        }
        let volta = crate::modelo::quando_local(situacoes.iter().filter_map(|s| s.no_limite).min()?);
        Some(match limite {
            Limite::Conta => format!("Todas as contas chegaram ao limite do plano; a primeira volta {volta}."),
            Limite::Modelo(nome) => format!("Todas as contas chegaram ao limite do {nome}; a primeira volta {volta}."),
        })
    }

    /// Com o chat parado e a troca sozinha desligada: a outra conta com folga, para o "Continuar na
    /// …" da faixa.
    pub fn outra_conta_com_folga(&self, chat: &Chat) -> Option<Conta> {
        let atual = self.conta_do_turno.get(&chat.id).filter(|_| chat.agente == Agente::Claude)?;
        let situacoes = self.situacoes(&self.modelo_no_plano(chat));
        escolha::melhor(situacoes.iter().filter(|s| &s.id != atual && s.pode())).map(|s| self.conta_do_id(&s.id))
    }

    /// A conta do próximo turno pode rodar agora, e não é a que parou: o Tentar de novo já vai
    /// nela.
    pub fn continua_noutra_conta(&self, chat: &Chat) -> Option<Conta> {
        let atual = self.conta_do_turno.get(&chat.id).filter(|_| chat.agente == Agente::Claude)?;
        self.pode_noutra_conta(chat, atual).then(|| self.conta_para(chat))
    }

    /// No limite sem outra conta livre: a que voltaria a rodar se a pessoa entrasse nela.
    pub fn conta_para_entrar(&self, chat: &Chat) -> Option<Conta> {
        let atual = self.conta_do_turno.get(&chat.id).filter(|_| chat.agente == Agente::Claude)?;
        let modelo = self.modelo_no_plano(chat);
        let sem = |id: &str| id != atual && self.conta_sem_login(id) && self.limite_para(id, &modelo).is_none();
        self.contas.iter().find(|c| sem(&c.id)).cloned()
    }

    /// "Continuar na <outra>" da faixa, com a troca sozinha desligada: a conta do chat passa a ser
    /// `conta` (o seletor de modelo mostra, e é por lá que se volta) e o mesmo turno roda de novo
    /// nela, sem o Ultracode, como a troca automática (rodada de uso, item 3.2).
    pub fn continuar_em_outra_conta(&mut self, chat_id: &str, conta: &str, cx: &mut Context<Self>) {
        if self.com_turno(chat_id) || !self.pode_tentar_de_novo(chat_id) {
            return;
        }
        let antiga = self.conta_do_turno.get(chat_id).map(|id| self.nome_da_conta(id)).unwrap_or_default();
        if let Some(c) = self.chat_mut(chat_id) {
            c.conta = Some(conta.to_string());
        }
        self.avisar(chat_id, &format!("A conta {antiga} chegou ao limite do plano; continuando na conta {}.", self.nome_da_conta(conta)), false);
        self.voce_retomou(chat_id);
        self.repetir_na_conta_que_pode(chat_id, cx);
        self.salvar();
        cx.notify();
    }

    /// Os chats do Claude parados pelo limite ou pelo login cuja conta agora pode rodar: depois de
    /// entrar numa conta, um clique continua todos (eram um por chat).
    pub fn parados_pela_conta(&self) -> Vec<String> {
        self.chats
            .iter()
            .filter(|c| c.agente == Agente::Claude && !c.arquivado && self.pode_tentar_de_novo(&c.id))
            .filter(|c| matches!(self.execucao(&c.id), Execucao::Erro(erro) if falha_de_login(&erro) || limite_no_erro(&erro).is_some()))
            .filter(|c| self.situacao_da_conta(&self.escolhida_para(c).id, &self.modelo_no_plano(c)).is_some_and(|s| s.pode()))
            .map(|c| c.id.clone())
            .collect()
    }

    pub fn continuar_parados(&mut self, chats: &[String], cx: &mut Context<Self>) {
        let ainda = self.parados_pela_conta();
        for chat in chats.iter().filter(|c| ainda.contains(c)) {
            self.voce_retomou(chat);
            self.repetir_na_conta_que_pode(chat, cx);
        }
    }

    // ---------- continuar quando o limite volta ----------

    /// Quando o chat parado no limite vai continuar sozinho (None se não foi pedido).
    pub fn retomada_agendada(&self, chat: &str) -> Option<u64> {
        self.chat_gravado(chat)?.continua_em
    }

    /// "Às 14:20" da faixa: na hora em que o limite volta, o último turno é repetido. A hora vai
    /// gravada no chat e a rotina de 15 s a confere: fechar o Vitral ou suspender o computador no
    /// meio não a perde.
    pub fn agendar_retomada(&mut self, chat: &str, quando: u64, cx: &mut Context<Self>) {
        self.voce_retomou(chat);
        self.mudar_retomada(chat, Some(quando), cx);
    }

    pub fn cancelar_retomada(&mut self, chat: &str, cx: &mut Context<Self>) {
        self.mudar_retomada(chat, None, cx);
        // Com a lista ligada, a rotina a acordaria mesmo sem hora marcada.
        self.pausar_a_lista(chat, cx);
    }

    pub(super) fn mudar_retomada(&mut self, chat: &str, quando: Option<u64>, cx: &mut Context<Self>) {
        let Some(c) = self.chat_mut(chat).filter(|c| c.continua_em != quando) else {
            return;
        };
        c.continua_em = quando;
        self.salvar();
        cx.notify();
    }

    /// Os chats cuja hora de continuar chegou. A conta que ainda está no limite (o plano disse uma
    /// hora nova) adia em vez de gastar um turno para ouvir a mesma recusa.
    pub(super) fn retomar_na_hora(&mut self, cx: &mut Context<Self>) {
        if self.somente_leitura.is_some() || self.falha_gravacao.is_some() {
            return;
        }
        let agora = agora();
        let da_hora: Vec<String> =
            self.chats.iter().filter(|c| c.continua_em.is_some_and(|em| em + FOLGA_DA_RETOMADA <= agora)).map(|c| c.id.clone()).collect();
        for id in da_hora {
            let Some(chat) = self.chat_mut(&id).map(Chat::copia_sem_itens) else {
                continue;
            };
            let adiada = (chat.agente == Agente::Claude)
                .then(|| self.limite_para(&self.escolhida_para(&chat).id, &self.modelo_no_plano(&chat)))
                .flatten();
            self.mudar_retomada(&id, adiada, cx);
            if adiada.is_some() || chat.arquivado || self.com_turno(&id) {
                continue;
            }
            if self.pode_tentar_de_novo(&id) {
                // Sozinho, sem o Ultracode: um fluxo inteiro outra vez é só com o seu clique.
                if let Some(mensagens) = self.entrada_para_repetir(&id) {
                    self.avisar(&id, crate::ate_terminar::DE_NOVO, false);
                    self.comecar_turno_com(&id, mensagens, false, cx);
                }
            } else {
                // O Vitral foi fechado no meio: o turno não está mais na memória, e a conversa
                // está na sessão do agente.
                self.continuar(&id, CONTINUE_DO_LIMITE.into(), cx);
            }
        }
    }

    // ---------- /conta ----------

    /// `/conta` na caixa (como o `/account` do Zerosub): sem nome, diz as contas e qual este chat
    /// usa; com um nome (ou o começo dele), "automática" ou "padrão", troca a conta deste chat.
    pub(super) fn comando_conta(&mut self, chat_id: &str, argumento: &str, cx: &mut Context<Self>) {
        let Some(chat) = self.chat_mut(chat_id).map(Chat::copia_sem_itens) else {
            return;
        };
        if chat.agente == Agente::Codex {
            self.comando_conta_codex(chat_id, argumento, cx);
            return;
        }
        if chat.agente != Agente::Claude {
            self.avisar(chat_id, "Este agente ainda tem uma conta só.", false);
            cx.notify();
            return;
        }
        let alvo = crate::ui::acentos_normalizados(argumento);
        // Com uma só, não há o que trocar nem o que listar.
        if alvo.is_empty() && self.contas.len() < 2 {
            self.avisar(chat_id, "Só há uma conta do Claude neste computador. Adicione outra em Configurações > Agentes > Claude Code.", false);
            cx.notify();
            return;
        }
        if alvo.is_empty() {
            let escolha = self.escolha_de_conta(&chat);
            let usada = self.conta_para(&chat);
            let linhas: Vec<String> = self
                .contas
                .iter()
                .map(|c| {
                    let marca = if c.id == usada.id { " (em uso)" } else { "" };
                    let estado = if self.conta_sem_login(&c.id) {
                        "sem login".to_string()
                    } else if let Some(volta) = self.limite_vence(&c.id) {
                        format!("no limite, volta {}", crate::modelo::quando_local(volta))
                    } else {
                        match self.uso_da_conta(&c.id).cinco_horas {
                            Some(f) => format!("5 h em {}%", (f * 100.).round() as u32),
                            None => "livre".to_string(),
                        }
                    };
                    format!("{}{marca}: {estado}", c.nome)
                })
                .collect();
            let modo = if escolha == contas::AUTOMATICA { " A escolha desta conversa é a Automática." } else { "" };
            self.avisar(chat_id, &format!("Contas do Claude: {}.{modo} Troque com /conta <nome>, /conta automática ou /conta padrão.", linhas.join("; ")), false);
            cx.notify();
            return;
        }
        let (nova, nome): (Option<String>, String) = if ["automatica", "auto"].contains(&alvo.as_str()) {
            (Some(contas::AUTOMATICA.to_string()), "Automática (a com mais folga)".to_string())
        } else if ["padrao", "default"].contains(&alvo.as_str()) {
            (None, "padrão".to_string())
        } else {
            match self
                .contas
                .iter()
                .find(|c| crate::ui::acentos_normalizados(&c.nome) == alvo)
                .or_else(|| self.contas.iter().find(|c| crate::ui::acentos_normalizados(&c.nome).starts_with(&alvo)))
            {
                Some(c) => (Some(c.id.clone()), c.nome.clone()),
                None => {
                    let nomes: Vec<&str> = self.contas.iter().map(|c| c.nome.as_str()).collect();
                    self.avisar(chat_id, &format!("Não há conta \u{201c}{argumento}\u{201d}. As contas: {}.", nomes.join(", ")), true);
                    cx.notify();
                    return;
                }
            }
        };
        // Sem login, a troca não valeria: o turno iria noutra conta.
        if nova.as_ref().is_some_and(|id| self.conta_sem_login(id)) {
            self.avisar(chat_id, &format!("A conta {nome} está sem login, e esta conversa continua na de antes. Entre nela em Configurações > Agentes > Claude Code."), false);
            cx.notify();
            return;
        }
        let volta = nova.as_ref().and_then(|id| self.limite_vence(id));
        if let Some(c) = self.chat_mut(chat_id) {
            c.conta = nova;
        }
        let aviso = match volta {
            Some(volta) => format!("Esta conversa passa a usar a conta {nome}, que está no limite do plano e volta {}.", crate::modelo::quando_local(volta)),
            None => format!("Esta conversa passa a usar a conta {nome} na próxima resposta."),
        };
        self.avisar(chat_id, &aviso, false);
        self.salvar();
        cx.notify();
    }
}
