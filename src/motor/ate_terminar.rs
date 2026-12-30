//! O "Até terminar" no motor: a ferramenta da lista, o fim de cada resposta, a conferência por
//! outro agente, os pedidos que ninguém respondeu e a volta depois de um erro. As regras são puras e
//! moram em `crate::ate_terminar`.
//!
//! O que liga isto ao resto do motor são poucos ganchos: `fim_da_orquestra` no fim do turno,
//! `queda_da_orquestra` quando o processo cai, `pausar_a_lista` no Parar, `voce_falou` na sua
//! mensagem e `cuidar_das_listas` na rotina de 15 s.

use super::*;
use crate::ate_terminar::{self as regras, AteTerminar, Conferencia, Fim, Passo};
use crate::contas::limite::limite_no_erro;

/// Quanto uma conversa com a lista aberta fica parada antes de a rotina a acordar, em segundos: dá
/// tempo de o fim da resposta fazer o que ele faz.
const PARADA_DEMAIS: u64 = 60;

/// Quando o plano não diz a que horas volta.
const PLANO_SEM_HORA: u64 = 30 * 60;

/// Quanto uma conversa espera a resposta de outra (ou de um bot) antes de seguir sem ela, em segundos.
const ESPERA_DA_RESPOSTA: u64 = 30 * 60;

/// Quanto um pedido na tela de uma frente sem lista espera por você, em segundos.
const ESPERA_NA_FRENTE: u64 = 5 * 60;

/// A partir de quanto antes da hora marcada o computador fica acordado por ela, em segundos.
const ACORDADO_ANTES: u64 = 6 * 60 * 60;

/// O que ouve quem confere e tenta mexer na lista ou abrir frentes.
pub(super) const SO_CONFERE: &str = "Você está só conferindo: responda com o que achou, sem mexer na lista nem abrir frentes.";

/// O que o agente ouve quando o pedido dele venceu.
const NINGUEM_RESPONDEU: &str = "Ninguém respondeu a este pedido a tempo: o usuário não está na tela. Não o repita nem o contorne: \
siga com o que não depende dele e marque o item como com_voce, dizendo o que ele precisa fazer.";

/// O que o "Até terminar" guarda só na memória.
#[derive(Default)]
pub(super) struct NaMemoria {
    /// Quando a rotina viu cada pedido na tela pela primeira vez (o id do pedido).
    pedidos: HashMap<String, u64>,
    /// Os chats cujo turno de agora é a conferência da lista, e não a revisão comum.
    conferindo: HashSet<String>,
    /// A quem cada conversa pediu algo que ainda não voltou (outra conversa, um bot), com a hora do
    /// pedido.
    pediu: HashMap<String, HashMap<String, u64>>,
    /// As conversas com frente aberta (`anotar_coordenadoras`): as listas perguntam isto de cada linha,
    /// e a resposta não pode custar uma volta por todas as conversas.
    pub(super) coordenam: HashSet<String>,
    /// Quando você falou com cada conversa pela última vez, contando os botões que a fazem seguir.
    falou_em: HashMap<String, u64>,
    /// As conversas cuja última mensagem voltou para a caixa: até você mandar, nada abre resposta nelas
    /// por conta própria.
    corrigindo: HashSet<String>,
}

/// As conversas que param com o Vitral fechado.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct QuemPara {
    /// No meio de uma resposta.
    pub trabalhando: usize,
    /// Fora dela, mas ainda por terminar: esperam a hora marcada, a vez ou outra conversa.
    pub esperando: usize,
    /// Destas todas, as que continuam sozinhas quando ele abrir de novo. As outras esperam você.
    pub voltam: usize,
}

impl QuemPara {
    fn contar<'a>(chats: impl Iterator<Item = (&'a Chat, bool)>) -> Self {
        chats.fold(Self::default(), |q, (chat, rodando)| {
            let volta = volta_sozinha(chat, rodando);
            Self {
                trabalhando: q.trabalhando + usize::from(rodando),
                esperando: q.esperando + usize::from(volta && !rodando),
                voltam: q.voltam + usize::from(volta),
            }
        })
    }

    pub fn total(self) -> usize {
        self.trabalhando + self.esperando
    }

    /// Só as que estão no meio de uma resposta: quem espera não perde nada quando o Vitral abre de novo
    /// em seguida.
    pub fn no_meio_da_resposta(self) -> Self {
        Self { esperando: 0, voltam: self.voltam - self.esperando, ..self }
    }
}

/// O Vitral aberto de novo a faz andar sem você: a lista que segue, a hora marcada, a frente aberta.
fn volta_sozinha(chat: &Chat, rodando: bool) -> bool {
    let pela_lista = chat.ate_terminar.as_ref().is_some_and(|l| l.segue() && (rodando || l.comecou()));
    !chat.arquivado && (pela_lista || chat.continua_em.is_some() || chat.frente.as_ref().is_some_and(crate::frentes::Frente::aberta))
}

impl NaMemoria {
    pub(super) fn esquecer(&mut self, chat: &str) {
        self.conferindo.remove(chat);
        self.pediu.remove(chat);
        self.falou_em.remove(chat);
        self.corrigindo.remove(chat);
    }

    /// `quem` pediu algo a `alvo` e pode esperar a resposta.
    pub(super) fn pediu(&mut self, quem: &str, alvo: &str) {
        self.pediu.entry(quem.to_string()).or_default().insert(alvo.to_string(), agora());
    }

    /// A resposta de `alvo` chegou a `quem`. Devolve se ela era esperada.
    pub(super) fn respondeu(&mut self, alvo: &str, quem: &str) -> bool {
        self.pediu.get_mut(quem).is_some_and(|a| a.remove(alvo).is_some())
    }
}

impl Motor {
    /// A lista ligada deste chat.
    pub fn lista_ligada(&self, chat: &str) -> Option<&AteTerminar> {
        self.chat_gravado(chat)?.ate_terminar.as_ref().filter(|l| l.ligada())
    }

    fn lista_mut(&mut self, chat: &str) -> Option<&mut AteTerminar> {
        self.chat_mut(chat)?.ate_terminar.as_mut()
    }

    /// Ela continua sozinha: nem pausada, nem parada, nem fechada.
    pub(super) fn segue_sozinha(&self, chat: &str) -> bool {
        self.lista_ligada(chat).is_some_and(AteTerminar::segue)
    }

    /// Quem ela espera ainda trabalha no que ela pediu, e não faz tempo demais.
    pub(super) fn espera_resposta(&self, chat: &str) -> bool {
        let (agora, um_bot) = (agora(), self.espera_um_bot(chat));
        self.ate_terminar
            .pediu
            .get(chat)
            .is_some_and(|a| a.iter().any(|(alvo, desde)| agora.saturating_sub(*desde) < ESPERA_DA_RESPOSTA && (um_bot || self.com_turno(alvo))))
    }

    /// Nada roda nem vai rodar sozinho nesta conversa: nem resposta, nem uma à espera de abrir, nem
    /// hora marcada para voltar. A que parou com erro também conta.
    pub(super) fn ninguem_nela(&self, chat: &Chat) -> bool {
        chat.continua_em.is_none() && !self.execucao_real(&chat.id).rodando() && !self.com_turno(&chat.id)
    }

    /// Quem para se o Vitral fechar agora. Aberto só para leitura, nada anda por ele.
    pub fn quem_para(&self) -> QuemPara {
        if self.somente_leitura.is_some() {
            return QuemPara::default();
        }
        QuemPara::contar(self.chats.iter().map(|c| (c, self.execucao_real(&c.id).rodando())))
    }

    /// Outro agente está conferindo a lista deste chat agora.
    pub fn conferindo_a_lista(&self, chat: &str) -> bool {
        self.ate_terminar.conferindo.contains(chat)
    }

    /// Há o que o Esc pare nesta conversa: uma resposta, ou quem confere a lista dela.
    pub fn da_para_parar(&self, chat: &str) -> bool {
        self.execucao(chat).rodando() || self.conferindo_a_lista(chat)
    }

    /// "Até terminar", no "…" da caixa: liga com a lista vazia (o agente a escreve) ou desliga.
    pub fn alternar_ate_terminar(&mut self, chat: &str, cx: &mut Context<Self>) {
        let ligada = self.lista_ligada(chat).is_some();
        if let Some(c) = self.chat_mut(chat) {
            c.ate_terminar = (!ligada).then(|| AteTerminar::nova(agora()));
            // A volta que a lista tinha marcado sai com ela.
            if ligada {
                c.continua_em = None;
            }
        }
        // Quem a conferia não tem mais o que conferir.
        if ligada && self.conferindo_a_lista(chat) {
            self.parar(chat, cx);
        }
        self.salvar();
        cx.notify();
    }

    /// "Continuar", na pílula da lista que parou ou está pausada: vale como uma mensagem sua.
    pub fn continuar_a_lista(&mut self, chat: &str, cx: &mut Context<Self>) {
        self.voce_falou(chat);
        if self.espera_a_vez(chat) {
            self.dar_a_vez(cx);
            if self.espera_a_vez(chat) {
                self.avisar(chat, super::frentes::ESPERA_A_VEZ, false);
            }
        } else if !self.execucao_real(chat).rodando() && !self.com_turno(chat) {
            if self.tem_pronta(chat) {
                self.entregar_fila(chat, cx);
            } else {
                self.seguir_a_lista(chat, false, "", cx);
            }
        }
        self.salvar();
        cx.notify();
    }

    /// Fechar a aba não para esta conversa: ela trabalha para outra, ou segue até fechar a lista.
    pub fn fica_rodando_sem_aba(&self, chat: &str) -> bool {
        self.trabalha_para_outra(chat) || self.segue_sozinha(chat)
    }

    /// `lista_ate_terminar`. Devolve a chamada que não é daqui.
    pub(super) fn ferramenta_da_lista(&mut self, chat: &Chat, chamada: Chamada, cx: &mut Context<Self>) -> Result<(), Chamada> {
        if chamada.ferramenta != regras::FERRAMENTA {
            return Err(chamada);
        }
        let resposta = self.mexer_na_lista(chat, &chamada.argumentos, cx);
        let _ = chamada.resposta.try_send(resposta);
        Ok(())
    }

    fn mexer_na_lista(&mut self, chat: &Chat, argumentos: &Value, cx: &mut Context<Self>) -> Resposta {
        if self.revisoes_do_par.contains_key(&chat.id) {
            return Resposta::erro(SO_CONFERE);
        }
        let pedidos = match regras::ler_pedidos(argumentos) {
            Ok(pedidos) => pedidos,
            Err(erro) => return Resposta::erro(erro),
        };
        let do_usuario = self.voce_falou_por_ultimo(&chat.id);
        let ligada = self.lista_ligada(&chat.id).is_some();
        if !ligada && pedidos.is_empty() {
            return Resposta::ok("\"Até terminar\" está desligado nesta conversa.");
        }
        // Quem liga é o usuário: pelo menu da caixa, ou pedindo na mensagem que abriu este turno.
        if !ligada && !do_usuario {
            return Resposta::erro("\"Até terminar\" está desligado, e só o usuário o liga. Termine a resposta normalmente.");
        }
        let agora = agora();
        let Some(c) = self.chat_mut(&chat.id) else {
            return Resposta::erro("A conversa não existe mais.");
        };
        let mut lista = c.ate_terminar.take().unwrap_or_else(|| AteTerminar::nova(agora));
        // A lista de antes já tinha fechado: item novo começa outra.
        if !ligada && pedidos.iter().any(|p| p.n.is_none()) {
            lista = AteTerminar::nova(agora);
        }
        let feito = regras::aplicar(&mut lista, &pedidos, do_usuario, &c.itens, &c.cwd, agora);
        let texto = regras::resposta_da_ferramenta(&lista, &feito);
        c.ate_terminar = Some(lista);
        cx.notify();
        // Nada passou: volta como erro, para o agente consertar em vez de seguir como se tivesse dado.
        if !feito.mudou && !feito.recusas.is_empty() { Resposta::erro(texto) } else { Resposta::ok(texto) }
    }

    // ---------- o fim de cada resposta ----------

    /// O fim de uma resposta, com a fila vazia, para quem está em "Até terminar", é uma frente ou
    /// espera as dela. Devolve se cuidou do fim: aí não há "Terminou" nem revisão por cima.
    pub(super) fn fim_da_orquestra(&mut self, chat_id: &str, erro: bool, texto: &str, cx: &mut Context<Self>) -> bool {
        // Você falava com uma frente e a coordenadora pediu mais a ela: o pedido entra quando for a vez.
        if self.espera_a_vez(chat_id) {
            return true;
        }
        // O bot a quem ela pediu ainda não respondeu: a resposta dele abre a próxima, e aí se decide.
        if !erro && self.espera_um_bot(chat_id) && (self.segue_sozinha(chat_id) || self.trabalha_para_outra(chat_id)) {
            return true;
        }
        self.seguir_a_lista(chat_id, erro, texto, cx) || self.fim_da_frente(chat_id, erro, texto, cx) || (!erro && self.tem_frente_aberta(chat_id))
    }

    /// O processo caiu (ou nem abriu), sem passar pelo fim da resposta. O turno do time tem quem
    /// espere por ele: segue o caminho de sempre.
    pub(super) fn queda_da_orquestra(&mut self, chat_id: &str, erro: &str, cx: &mut Context<Self>) -> bool {
        !self.turno_do_time(chat_id) && self.fim_da_orquestra(chat_id, true, erro, cx)
    }

    /// A conversa com a lista ligada continua, confere, espera ou para. Devolve se cuidou do fim.
    pub(super) fn seguir_a_lista(&mut self, chat_id: &str, erro: bool, texto: &str, cx: &mut Context<Self>) -> bool {
        if self.somente_leitura.is_some() || !self.segue_sozinha(chat_id) || self.espera_a_vez(chat_id) {
            return false;
        }
        let fim = self.fim_para_a_lista(chat_id, erro, texto);
        let Some(lista) = self.lista_mut(chat_id) else {
            return false;
        };
        let passo = regras::decidir(lista, &fim);
        match passo {
            Passo::Nada => return false,
            Passo::Esperar => {}
            Passo::PedirLista => self.mandar_seguir(chat_id, regras::pedido_da_lista(), cx),
            Passo::Continuar => {
                let pedido = self.lista_ligada(chat_id).map(regras::pedido_de_continuar).unwrap_or_default();
                self.mandar_seguir(chat_id, pedido, cx);
            }
            Passo::Conferir => {
                if !self.comecar_conferencia(chat_id, cx) {
                    self.fechar_a_lista(chat_id, cx);
                }
            }
            Passo::Fechou => self.fechar_a_lista(chat_id, cx),
            Passo::VoltarEm(quando) => self.mudar_retomada(chat_id, Some(quando), cx),
            Passo::TentarEm(espera) => self.mudar_retomada(chat_id, Some(agora() + espera), cx),
            Passo::Parar(motivo) => self.parar_de_seguir(chat_id, &motivo.texto(), cx),
        }
        self.salvar();
        cx.notify();
        true
    }

    fn fim_para_a_lista(&self, chat_id: &str, erro: bool, texto: &str) -> Fim {
        let Some(chat) = self.chat_gravado(chat_id) else {
            return Fim::default();
        };
        let no_limite = erro && limite_no_erro(texto).is_some();
        Fim {
            erro,
            sem_login: erro && falha_de_login(texto),
            plano_volta_em: no_limite.then(|| self.volta_do_plano(chat).unwrap_or(agora() + PLANO_SEM_HORA)),
            trabalhou: regras::trabalhou(&chat.itens),
            esperando_frentes: self.tem_frente_aberta(chat_id),
            esperando_resposta: self.espera_resposta(chat_id),
            tem_quem_confira: self.config.conferir_a_lista && self.tem_quem_confira(chat),
        }
    }

    /// O Vitral manda a conversa seguir: uma linha na tela, e o resto só para o agente.
    fn mandar_seguir(&mut self, chat_id: &str, (linha, extra): (String, String), cx: &mut Context<Self>) {
        self.entregar_entrada(chat_id, Entrada { de: Some("Vitral".into()), texto: linha, extra, ..Entrada::default() }, cx);
    }

    /// Tudo fechado: a linha na conversa, o aviso fora dela e, em seguida, a revisão da memória.
    fn fechar_a_lista(&mut self, chat_id: &str, cx: &mut Context<Self>) {
        let Some(lista) = self.lista_mut(chat_id) else {
            return;
        };
        lista.fechou_em = agora();
        let durou = lista.fechou_em.saturating_sub(lista.ligada_em);
        let placar = lista.placar();
        let como = match lista.por_conferir() {
            _ if lista.conferida() => ", conferida por outro agente".to_string(),
            // Ele viu só uma parte: a linha não passa a lista por conferida.
            faltaram if lista.itens.iter().any(|i| i.conferido) => format!(", {faltaram} sem conferir"),
            _ => String::new(),
        };
        let linha = format!("Lista fechada: {placar}{como}.");
        self.avisar(chat_id, &linha, false);
        self.gravar_o_chat(chat_id);
        if self.frente_terminou(chat_id, crate::frentes::Estado::Pronta, cx) {
            return;
        }
        self.avisar_fora(chat_id, &format!("Terminou: {placar}"), Assunto::Fim(Some(durou)));
        self.pedir_revisao_da_memoria(chat_id, cx);
    }

    /// Ela para de seguir sozinha, com o porquê na conversa. A sua próxima mensagem a retoma.
    pub(super) fn parar_de_seguir(&mut self, chat_id: &str, motivo: &str, cx: &mut Context<Self>) {
        let Some(c) = self.chat_mut(chat_id) else {
            return;
        };
        c.continua_em = None;
        let Some(lista) = c.ate_terminar.as_mut() else {
            return;
        };
        lista.parou = motivo.to_string();
        let placar = if lista.itens.is_empty() { String::new() } else { format!(" {} fechados.", lista.placar()) };
        self.avisar(chat_id, &format!("Até terminar parou: {motivo}.{placar}"), false);
        self.gravar_o_chat(chat_id);
        if self.frente_terminou(chat_id, crate::frentes::Estado::ComErro, cx) {
            return;
        }
        self.avisar_fora(chat_id, &format!("Parou antes de terminar: {motivo}"), Assunto::Erro);
    }

    fn gravar_o_chat(&self, chat_id: &str) {
        if let Some(c) = self.chat_gravado(chat_id) {
            let _ = self.dados.salvar_chat(c);
        }
    }

    /// A notificação do sistema, só com a janela sem foco. O único lugar por onde este módulo e o
    /// das frentes avisam.
    pub(super) fn avisar_fora(&mut self, chat_id: &str, texto: &str, assunto: Assunto) {
        if self.janela_ativa {
            return;
        }
        if let Some(chat) = self.chat_mut(chat_id).map(Chat::copia_sem_itens) {
            self.notificar(&chat, texto, assunto);
        }
    }

    // ---------- você ----------

    /// Você parou a resposta: a lista espera você falar de novo, e a volta que ela tinha marcado cai.
    pub(super) fn pausar_a_lista(&mut self, chat_id: &str, cx: &mut Context<Self>) {
        if let Some(c) = self.chat_mut(chat_id)
            && let Some(lista) = c.ate_terminar.as_mut().filter(|l| l.ligada())
        {
            lista.pausada = true;
            c.continua_em = None;
        }
        self.frente_terminou(chat_id, crate::frentes::Estado::Parada, cx);
    }

    /// Você escreveu para a conversa (ou mandou que ela seguisse): as contas da lista recomeçam, ela
    /// volta a seguir, e a oferta de continuar depois do Parar some.
    pub(super) fn voce_falou(&mut self, chat_id: &str) {
        self.parados_por_voce.remove(chat_id);
        self.ate_terminar.corrigindo.remove(chat_id);
        self.ate_terminar.falou_em.insert(chat_id.to_string(), agora());
        // Também a que já fechou: o seu "o item 3 não ficou bom" a reabre, e as contas dela começam de novo.
        if let Some(lista) = self.lista_mut(chat_id) {
            lista.voce_voltou();
        }
        self.frente_voltou(chat_id);
    }

    /// Você falou com esta conversa, ou mandou que ela seguisse, desde `quando`.
    pub(super) fn voce_falou_desde(&self, chat: &str, quando: u64) -> bool {
        let escreveu = self.chat_gravado(chat).map_or(0, |c| super::frentes::ultima_sua(&c.itens));
        self.ate_terminar.falou_em.get(chat).map_or(escreveu, |em| escreveu.max(*em)) >= quando
    }

    /// A sua última mensagem voltou para a caixa, para você corrigir: nem a lista nem o resultado das
    /// frentes abrem resposta enquanto você a reescreve.
    pub(super) fn voce_corrige(&mut self, chat_id: &str, cx: &mut Context<Self>) {
        self.ate_terminar.corrigindo.insert(chat_id.to_string());
        self.pausar_a_lista(chat_id, cx);
    }

    /// Você parou esta conversa, ou corrige uma mensagem dela, e ainda não voltou.
    pub(super) fn voce_a_parou(&self, chat: &str) -> bool {
        self.ate_terminar.corrigindo.contains(chat) || self.chat_gravado(chat).is_some_and(super::frentes::parada_por_voce)
    }

    /// Um botão seu fez andar uma conversa que tinha parado de seguir ("Tentar de novo", "Entregar
    /// agora", continuar noutra conta): vale como falar com ela. Com a lista seguindo, as contas dela
    /// ficam como estão.
    pub(super) fn voce_retomou(&mut self, chat_id: &str) {
        let lista_parada = self.lista_ligada(chat_id).is_some_and(|l| !l.segue());
        let frente_parada = self.chat_gravado(chat_id).and_then(|c| c.frente.as_ref()).is_some_and(|f| !f.aberta());
        if lista_parada || frente_parada {
            self.voce_falou(chat_id);
        }
    }

    /// Você respondeu a um pedido desta conversa: está na frente da tela.
    pub(super) fn voce_respondeu(&mut self, chat_id: &str) {
        if let Some(lista) = self.lista_mut(chat_id) {
            lista.vencidos = 0;
        }
    }

    // ---------- a conferência ----------

    /// Abre o turno de quem confere: a mesma troca da revisão do par (só lendo, e o que ele faz sai
    /// da conversa no fim), com o combinado e a saída de verdade dos comandos no pedido.
    fn comecar_conferencia(&mut self, chat_id: &str, cx: &mut Context<Self>) -> bool {
        let Some(chat) = self.chat_gravado(chat_id) else {
            return false;
        };
        let Some(lista) = &chat.ate_terminar else {
            return false;
        };
        let pedido = regras::pedido_de_conferencia(lista, &chat.itens, chat.agente.nome());
        let quem = self.revisor_para(chat).nome();
        self.ate_terminar.conferindo.insert(chat_id.to_string());
        let abriu = self.comecar_revisao_com(chat_id, |_| pedido, cx);
        if !abriu {
            self.ate_terminar.conferindo.remove(chat_id);
            self.avisar(chat_id, &format!("A conferência do {quem} não abriu."), false);
        }
        abriu
    }

    /// A conferência foi desfeita sem veredito (a sua mensagem chegou, ou ela nem abriu): o próximo
    /// fim a pede de novo.
    pub(super) fn esquecer_conferencia(&mut self, chat_id: &str) {
        self.ate_terminar.conferindo.remove(chat_id);
    }

    /// O turno que acabou era a conferência da lista: leva o veredito aos itens e segue. O que faltou
    /// volta para quem fez, o que ficou sem veredito é conferido de novo e, com tudo certo, a lista
    /// fecha. Devolve se era ela.
    pub(super) fn fechar_conferencia(&mut self, chat_id: &str, erro: bool, fim: &str, cx: &mut Context<Self>) -> bool {
        if !self.ate_terminar.conferindo.remove(chat_id) {
            return false;
        }
        let Some((quem, veredito)) = self.tirar_o_revisor(chat_id, fim) else {
            return false;
        };
        // Desligada enquanto ele conferia: não há mais lista a que levar o veredito.
        if self.lista_ligada(chat_id).is_none() {
            self.entregar_fila(chat_id, cx);
            self.salvar();
            cx.notify();
            return true;
        }
        let nome = quem.nome();
        let mut feita = Conferencia::default();
        let (mut sem_veredito, mut ultima) = (0, false);
        if let Some(lista) = self.lista_mut(chat_id) {
            lista.conferencias += 1;
            if !erro {
                feita = regras::aplicar_veredito(lista, &veredito);
            }
            (sem_veredito, ultima) = (lista.por_conferir(), lista.conferencias >= regras::MAX_CONFERENCIAS);
        }
        match feita.voltaram {
            0 if feita == Conferencia::default() => {
                let motivo = if erro { crate::bots::uma_linha(fim, 160) } else { "sem um veredito por item".into() };
                self.avisar(chat_id, &format!("A conferência do {nome} não terminou: {motivo}"), false);
            }
            0 => {}
            1 => self.avisar(chat_id, &format!("{nome} conferiu: 1 item ainda falta."), false),
            n => self.avisar(chat_id, &format!("{nome} conferiu: {n} itens ainda faltam."), false),
        }
        self.gravar_o_chat(chat_id);
        let tem_quem_confira = self.chat_gravado(chat_id).is_some_and(|c| self.tem_quem_confira(c));
        if self.tem_pronta(chat_id) {
            // O que chegou durante a conferência entra antes de a lista fechar: a resposta a ele ainda é
            // dela, e quem o mandou espera o resultado.
            self.entregar_fila(chat_id, cx);
        } else if feita.voltaram > 0 && ultima {
            self.parar_de_seguir(chat_id, &regras::Motivo::Conferencias.texto(), cx);
        } else if feita.voltaram > 0 {
            let pedido = self.lista_ligada(chat_id).map(regras::pedido_de_continuar).unwrap_or_default();
            self.mandar_seguir(chat_id, pedido, cx);
        } else if sem_veredito == 0 || ultima || !tem_quem_confira || !self.comecar_conferencia(chat_id, cx) {
            // Sem veredito até a última rodada, ela também fecha, para não ficar presa a quem confere: a
            // conversa já disse o que ficou sem conferir.
            self.fechar_a_lista(chat_id, cx);
        }
        self.salvar();
        cx.notify();
        true
    }

    // ---------- a rotina ----------

    /// A cada 15 s: responde aos pedidos que venceram, acorda a conversa que ficou parada com item
    /// aberto e entrega às coordenadoras o que as frentes deixaram pronto.
    pub(super) fn cuidar_das_listas(&mut self, cx: &mut Context<Self>) {
        if self.somente_leitura.is_some() || self.falha_gravacao.is_some() {
            return;
        }
        self.vencer_pedidos(cx);
        self.acordar_paradas(cx);
        self.cuidar_das_frentes(cx);
        self.acertar_trava();
    }

    /// O pedido na tela de uma conversa com a lista ligada, ou de uma frente, não espera para sempre:
    /// sem resposta, ele é recusado com o motivo e a conversa segue. O plano fica: aprovar um plano é só
    /// com você.
    fn vencer_pedidos(&mut self, cx: &mut Context<Self>) {
        let agora = agora();
        let vivos: HashSet<String> = self.permissoes.iter().map(|p| p.id.clone()).collect();
        self.ate_terminar.pedidos.retain(|id, _| vivos.contains(id));
        let mut vencidos = Vec::new();
        for pedido in &self.permissoes {
            if pedido.ferramenta == "ExitPlanMode" || !(self.segue_sozinha(&pedido.chat) || self.trabalha_para_outra(&pedido.chat)) {
                continue;
            }
            let desde = *self.ate_terminar.pedidos.entry(pedido.id.clone()).or_insert(agora);
            // Com a conversa à vista e a janela na frente, você pode estar lendo o pedido.
            let na_frente = self.janela_ativa && self.visiveis.contains(&pedido.chat);
            let espera = self.lista_ligada(&pedido.chat).map_or(ESPERA_NA_FRENTE, |l| l.espera_do_pedido(na_frente));
            if agora.saturating_sub(desde) >= espera {
                vencidos.push((pedido.id.clone(), pedido.chat.clone(), pedido.ferramenta.clone()));
            }
        }
        for (id, chat, ferramenta) in vencidos {
            let antes = self.lista_ligada(&chat).map_or(0, |l| l.vencidos);
            if ferramenta == "AskUserQuestion" {
                self.responder_pergunta(&id, &[], cx);
            } else {
                self.responder_permissao_ao_agente(&id, false, Some(NINGUEM_RESPONDEU.into()), cx);
            }
            // Responder conta como você na tela (`voce_respondeu`); aqui foi o tempo.
            if let Some(lista) = self.lista_mut(&chat) {
                lista.vencidos = antes + 1;
            }
            self.avisar(&chat, "Sem resposta sua a tempo: o pedido foi recusado e a conversa seguiu.", false);
        }
    }

    /// A conversa com item aberto e nada rodando: o Vitral foi fechado no meio, ou algo a parou por
    /// fora do fim da resposta. Quem caiu duas vezes seguidas na mesma resposta fica para você, e a
    /// lista ligada que ainda não trabalhou espera a sua mensagem.
    fn acordar_paradas(&mut self, cx: &mut Context<Self>) {
        let agora = agora();
        let paradas: Vec<(String, bool)> = self
            .chats
            .iter()
            .filter(|c| c.ate_terminar.as_ref().is_some_and(AteTerminar::segue) && !c.arquivado && self.ninguem_nela(c))
            .filter(|c| !c.itens.is_empty() && agora.saturating_sub(c.atualizado_em) >= PARADA_DEMAIS)
            .filter(|c| !self.tem_frente_aberta(&c.id) && !self.espera_a_vez(&c.id) && !self.espera_resposta(&c.id))
            .map(|c| (c.id.clone(), c.turno_aberto))
            .collect();
        for (id, cortada) in paradas {
            if cortada && self.chat_gravado(&id).is_some_and(|c| continuava_da_queda(&c.itens)) {
                self.parar_de_seguir(&id, "o Vitral fechou duas vezes no meio da mesma resposta", cx);
            } else if cortada || self.tem_pronta(&id) {
                // O Vitral fechado deixou uma resposta no meio, ou uma mensagem na fila.
                if cortada {
                    self.continuar(&id, texto_de_continuar_da_queda(), cx);
                } else {
                    self.entregar_fila(&id, cx);
                }
                // Não entrou (a pasta sumiu, o agente não está instalado): a conversa já disse por quê. O
                // processo que caiu ao abrir é outra coisa: a nova tentativa dele já está marcada.
                if self.segue_sozinha(&id) && self.chat_gravado(&id).is_some_and(|c| self.ninguem_nela(c)) {
                    self.parar_de_seguir(&id, "a mensagem da fila não entrou", cx);
                }
            } else if self.lista_ligada(&id).is_some_and(AteTerminar::comecou) {
                // A que parou com erro volta pelo caminho do erro, com as esperas dele.
                let erro = match self.execucao_real(&id) {
                    Execucao::Erro(erro) => Some(erro),
                    _ => None,
                };
                self.seguir_a_lista(&id, erro.is_some(), erro.as_deref().unwrap_or_default(), cx);
            }
        }
    }

    /// Alguma lista volta sozinha daqui a pouco (o limite do plano, um erro): o computador não suspende
    /// nesse meio-tempo. Longe da hora ele pode: ao acordar, a volta que passou acontece.
    pub(super) fn lista_com_hora_marcada(&self) -> bool {
        let ate = agora() + ACORDADO_ANTES;
        self.chats.iter().any(|c| c.continua_em.is_some_and(|em| em <= ate) && c.ate_terminar.as_ref().is_some_and(AteTerminar::segue))
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::frentes::{Estado, Frente};

    fn conversa(id: &str) -> Chat {
        Chat::novo(id.into(), "Conversa", PathBuf::from("/tmp"))
    }

    /// Fechar com a lista só esperando a hora de voltar encerrava o Vitral calado, e ela ficava parada.
    #[test]
    fn quem_so_espera_tambem_para_com_o_vitral_fechado() {
        let com_item = AteTerminar::do_contrato(&["o teste passa".into()], 1);
        let mut no_limite = conversa("a");
        (no_limite.ate_terminar, no_limite.continua_em) = (Some(com_item.clone()), Some(9));
        let mut entre_respostas = conversa("b");
        entre_respostas.ate_terminar = Some(com_item.clone());
        let mut com_hora = conversa("c");
        com_hora.continua_em = Some(9);
        let mut na_vez = conversa("d");
        na_vez.frente = Some(Frente { estado: Estado::Esperando, ..Frente::default() });
        let esperam = [&no_limite, &entre_respostas, &com_hora, &na_vez];
        assert_eq!(QuemPara::contar(esperam.into_iter().map(|c| (c, false))), QuemPara { trabalhando: 0, esperando: 4, voltam: 4 });

        // A que você só ligou, a pausada, a que parou, a que fechou e a arquivada não andam sem você.
        let com = |lista: AteTerminar| Chat { ate_terminar: Some(lista), ..conversa("e") };
        let mut arquivada = com(com_item.clone());
        arquivada.arquivado = true;
        let quietas = [
            conversa("f"),
            com(AteTerminar::nova(1)),
            com(AteTerminar { pausada: true, ..com_item.clone() }),
            com(AteTerminar { parou: "a conta pede login de novo".into(), ..com_item.clone() }),
            com(AteTerminar { fechou_em: 5, ..com_item }),
            arquivada,
        ];
        assert_eq!(QuemPara::contar(quietas.iter().map(|c| (c, false))), QuemPara::default());
    }

    #[test]
    fn no_meio_da_resposta_so_a_que_segue_sozinha_volta_sem_voce() {
        let (comum, mut com_lista) = (conversa("a"), conversa("b"));
        // Ainda na primeira resposta, sem a lista escrita: cortada, ela continua ao abrir.
        com_lista.ate_terminar = Some(AteTerminar::nova(1));
        let mut esperando = conversa("c");
        esperando.continua_em = Some(9);
        let quem = QuemPara::contar([(&comum, true), (&com_lista, true), (&esperando, false)].into_iter());
        assert_eq!(quem, QuemPara { trabalhando: 2, esperando: 1, voltam: 2 });
        assert_eq!(quem.total(), 3);
        assert_eq!(quem.no_meio_da_resposta(), QuemPara { trabalhando: 2, esperando: 0, voltam: 1 }, "reiniciar abre de novo em seguida");
    }
}
