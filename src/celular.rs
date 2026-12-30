//! O Vitral no celular (dono, 29/12/2026: "faz ter como eu baixar no meu celular android o vitral e
//! conseguir continuar os chats dele se o pc tiver ligado"). Este é o lado do computador: põe a
//! ponte no ar (`vitral_ponte`, uma conexão cifrada de ponta a ponta entre os dois aparelhos), mostra
//! o convite do QR code, guarda quais celulares entram e conversa com cada um.
//!
//! O celular não tem lógica. O que ele mostra sai daqui pronto, na língua e com as palavras da
//! janela (`ui::vista_do_celular`), e só o que mudou (`sessao`). O que a pessoa faz nele chega como
//! um `DoCelular` e vira a mesma ação do motor que o clique na janela daria.
//!
//! Desligado de fábrica: a ponte só abre com o interruptor de Configurações › Celular.

mod recados;
mod sessao;

use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    path::PathBuf,
    time::{Duration, Instant},
};

use gpui_kit::{App, Context, Entity, Subscription};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use vitral_ponte::{
    Convite, Destino, OiDoCelular,
    pc::{Evento, Opcoes, Servidor},
};

use crate::{
    modelo::{Reforco, agora},
    motor::{Motor, TextoChegando},
    ui::vista_do_celular as vista,
};
use recados::{DoCelular, Pergunta};
use sessao::{Aberta, Conversa, Sessao};

/// O menor tempo entre dois passos mandados a um celular: a tela dele não precisa de mais, e um
/// turno que escreve avisa o motor dezenas de vezes por segundo.
const COMPASSO: Duration = Duration::from_millis(220);

/// O menor tempo entre dois passos quando é o celular que pede: a resposta ao toque não espera o
/// compasso, e um celular que manda sem parar não faz a janela montar um passo por recado.
const RESPOSTA: Duration = Duration::from_millis(40);

/// Quanto a janela trata do que vem da ponte antes de cuidar do resto, e quanto cuida dele.
const VEZ_DA_JANELA: Duration = Duration::from_millis(8);

/// Quanto um convite na tela vale. Usado uma vez, ele também acaba.
pub const VALIDADE_DO_CONVITE: Duration = Duration::from_secs(10 * 60);

/// Quantos recados de um celular ficam na memória, para um que chegou duas vezes não valer por dois.
const RECADOS_LEMBRADOS: usize = 200;

/// De quanto em quanto tempo se confere se o computador está na tomada (`segurar_acordado`).
const VIGIA: Duration = Duration::from_secs(60);

/// Quanto se espera a despedida chegar aos celulares ao fechar.
const DESPEDIDA: Duration = Duration::from_millis(700);

/// Como está a ponte, para a tela das Configurações.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Estado {
    #[default]
    Desligado,
    Ligando,
    /// No ar: dá para achar este computador também de fora da rede dele.
    NoAr,
    /// A ponte abriu, mas o relay não responde: só os celulares da mesma rede acham este computador.
    SoNaRede,
    Falhou(String),
}

/// Um celular que pode entrar.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Aparelho {
    /// A chave pública dele, em hexadecimal.
    pub id: String,
    pub nome: String,
    pub pareado_em: u64,
    pub visto_em: u64,
}

/// O que fica no disco (`celulares.json`): a chave deste computador mora noutro arquivo.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Guardado {
    aparelhos: Vec<Aparelho>,
}

/// O convite na tela: o que o QR code diz e até quando vale.
struct ConviteNaTela {
    convite: Convite,
    vence: Instant,
}

impl ConviteNaTela {
    fn vale(&self) -> bool {
        Instant::now() < self.vence
    }
}

pub struct Celular {
    motor: Entity<Motor>,
    ponte: Option<Servidor>,
    /// A ponte de agora: o que uma anterior ainda tinha para dizer não vale mais.
    vez: u64,
    pub estado: Estado,
    pub aparelhos: Vec<Aparelho>,
    convite: Option<ConviteNaTela>,
    sessoes: BTreeMap<u64, Sessao>,
    /// Os últimos recados de cada celular e o que se respondeu a eles.
    respondidos: HashMap<String, VecDeque<(String, Value)>>,
    /// Para quando o próximo passo está marcado (`marcar`) e quando foi o último.
    marcado: Option<Instant>,
    passou: Option<Instant>,
    _assinaturas: Vec<Subscription>,
}

impl Celular {
    pub fn new(motor: Entity<Motor>, cx: &mut Context<Self>) -> Self {
        let aparelhos = ler_aparelhos(&motor.read(cx).dados.config);
        let assinaturas = vec![
            cx.observe(&motor, |este, _, cx| {
                este.acertar(cx);
                este.sessoes.values_mut().for_each(|s| s.lista_velha = true);
                este.mudou(cx);
            }),
            cx.subscribe(&motor, |este, _, _: &TextoChegando, cx| este.mudou(cx)),
        ];
        let mut este = Celular {
            motor,
            ponte: None,
            vez: 0,
            estado: Estado::Desligado,
            aparelhos,
            convite: None,
            sessoes: BTreeMap::new(),
            respondidos: HashMap::new(),
            marcado: None,
            passou: None,
            _assinaturas: assinaturas,
        };
        este.acertar(cx);
        este
    }

    /// Um celular está conectado agora?
    pub fn conectado(&self, aparelho: &Aparelho) -> bool {
        self.sessoes.values().any(|s| vitral_ponte::id_em_texto(&s.id) == aparelho.id)
    }

    /// Põe a ponte como as Configurações dizem: no ar ou fora.
    fn acertar(&mut self, cx: &mut Context<Self>) {
        let motor = self.motor.read(cx);
        let ligado = motor.config.celular && motor.somente_leitura().is_none();
        match (ligado, self.ponte.is_some()) {
            // A que falhou não tenta de novo a cada mudança do motor: espera desligar e ligar.
            (true, false) if !matches!(self.estado, Estado::Falhou(_)) => self.ligar(cx),
            (false, true) => self.desligar(cx),
            (false, false) if self.estado != Estado::Desligado => {
                self.estado = Estado::Desligado;
                cx.notify();
            }
            _ => {}
        }
    }

    fn ligar(&mut self, cx: &mut Context<Self>) {
        self.vez += 1;
        let vez = self.vez;
        let config = self.motor.read(cx).dados.config.clone();
        let ligada = ler_ou_criar_chave(&config).and_then(|chave| {
            Servidor::ligar(Opcoes {
                chave,
                nome: nome_do_computador(),
                versao: crate::atualizacao::VERSAO.to_string(),
                autorizados: self.aparelhos.iter().filter_map(|a| vitral_ponte::id_do_texto(&a.id)).collect(),
                so_local: so_local(),
            })
        });
        let (ponte, eventos) = match ligada {
            Ok(ligada) => ligada,
            Err(erro) => {
                self.estado = Estado::Falhou(erro.to_string());
                return cx.notify();
            }
        };
        self.ponte = Some(ponte);
        self.estado = Estado::Ligando;
        cx.spawn(async move |este, cx| {
            let mut desde = Instant::now();
            while let Ok(evento) = eventos.recv().await {
                if desde.elapsed() > VEZ_DA_JANELA {
                    cx.background_executor().timer(VEZ_DA_JANELA).await;
                    desde = Instant::now();
                }
                let segue = este.update(cx, |este, cx| {
                    let vale = este.vez == vez;
                    if vale {
                        este.tratar(evento, cx);
                    }
                    vale
                });
                if !matches!(segue, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
        cx.spawn(async move |este, cx| {
            while este.update(cx, |este, cx| (este.vez == vez && este.ponte.is_some()).then(|| este.segurar_acordado(cx))).is_ok_and(|v| v.is_some()) {
                cx.background_executor().timer(VIGIA).await;
            }
        })
        .detach();
        cx.notify();
    }

    fn desligar(&mut self, cx: &mut Context<Self>) {
        self.vez += 1;
        self.sessoes.clear();
        self.convite = None;
        self.estado = Estado::Desligado;
        if let Some(ponte) = self.ponte.take() {
            // A despedida leva um instante: fora da thread da janela.
            cx.background_executor().spawn(async move { ponte.desligar(Duration::from_secs(3)) }).detach();
        }
        self.segurar_acordado(cx);
        self.abertas_mudaram(cx);
        cx.notify();
    }

    /// O app está fechando: os celulares ficam sabendo agora, e não quando a conexão cair de muda.
    pub fn encerrar(&mut self) {
        self.vez += 1;
        self.sessoes.clear();
        if let Some(ponte) = self.ponte.take() {
            ponte.desligar(DESPEDIDA);
        }
    }

    /// Com a ponte no ar e o computador na tomada, ele não suspende sozinho: suspenso, o celular não
    /// o acha. Na bateria ele suspende como sempre.
    fn segurar_acordado(&mut self, cx: &mut Context<Self>) {
        let ligada = self.ponte.is_some();
        self.motor.update(cx, |m, _| {
            let segurar = ligada && m.config.celular_acordado && !self::na_bateria();
            m.segurar_acordado(segurar);
        });
    }

    // ---------- o convite ----------

    /// Há um convite valendo na tela?
    pub fn convite_aberto(&self) -> bool {
        self.convite.as_ref().is_some_and(ConviteNaTela::vale)
    }

    /// O texto do QR code do convite aberto. Nenhum enquanto o computador não sabe onde está: um
    /// celular que o lesse não o acharia.
    pub fn convite(&self) -> Option<String> {
        let no_ar = matches!(self.estado, Estado::NoAr | Estado::SoNaRede);
        self.convite.as_ref().filter(|c| no_ar && c.vale()).and_then(|c| c.convite.texto())
    }

    /// Abre um convite novo (o anterior deixa de valer).
    pub fn convidar(&mut self, cx: &mut Context<Self>) {
        let Some(ponte) = &self.ponte else { return };
        let vence = Instant::now() + VALIDADE_DO_CONVITE;
        self.convite = Some(ConviteNaTela { convite: ponte.convidar(VALIDADE_DO_CONVITE), vence });
        // Vencido, ele sai da tela.
        cx.spawn(async move |este, cx| {
            cx.background_executor().timer(VALIDADE_DO_CONVITE).await;
            let _ = este.update(cx, |_, cx| cx.notify());
        })
        .detach();
        cx.notify();
    }

    /// A tela do convite fechou, ou alguém entrou com ele. O segredo deixa de valer junto.
    pub fn tirar_convite(&mut self, cx: &mut Context<Self>) {
        if let Some(ponte) = &self.ponte {
            ponte.tirar_convite();
        }
        if self.convite.take().is_some() {
            cx.notify();
        }
    }

    /// Tira um celular da lista: ele cai agora e só volta com outro convite.
    pub fn remover(&mut self, aparelho: &str, cx: &mut Context<Self>) {
        self.aparelhos.retain(|a| a.id != aparelho);
        self.gravar(cx);
        if let (Some(ponte), Some(id)) = (&self.ponte, vitral_ponte::id_do_texto(aparelho)) {
            ponte.remover(&id);
        }
        // O que ele mandou e ainda não foi lido não vale mais: sem sessão, ninguém o atende.
        self.sessoes.retain(|_, s| vitral_ponte::id_em_texto(&s.id) != aparelho);
        self.respondidos.remove(aparelho);
        self.abertas_mudaram(cx);
        cx.notify();
    }

    fn gravar(&self, cx: &App) {
        let guardado = Guardado { aparelhos: self.aparelhos.clone() };
        let arquivo = arquivo_dos_aparelhos(&self.motor.read(cx).dados.config);
        if let Ok(bytes) = serde_json::to_vec_pretty(&guardado) {
            let _ = crate::memoria_equipe::gravar_so_do_dono(&arquivo, &bytes);
        }
    }

    // ---------- o que vem da ponte ----------

    fn tratar(&mut self, evento: Evento, cx: &mut Context<Self>) {
        match evento {
            // Tirado da lista enquanto entrava: a ponte já tinha contado, e não vale mais.
            Evento::Pareou { ref id, .. } | Evento::Entrou { ref id, .. } if !self.ponte.as_ref().is_some_and(|p| p.autoriza(id)) => {}
            Evento::Endereco { destino, no_ar } => {
                self.estado = if no_ar { Estado::NoAr } else { Estado::SoNaRede };
                self.atualizar_convite(destino);
                cx.notify();
            }
            Evento::Falhou(erro) => {
                self.ponte = None;
                self.sessoes.clear();
                self.estado = Estado::Falhou(erro);
                self.segurar_acordado(cx);
                cx.notify();
            }
            Evento::Pareou { id, aparelho } => {
                let id = vitral_ponte::id_em_texto(&id);
                self.aparelhos.retain(|a| a.id != id);
                self.aparelhos.push(Aparelho { id, nome: aparelho, pareado_em: agora(), visto_em: agora() });
                self.gravar(cx);
                self.tirar_convite(cx);
                cx.notify();
            }
            Evento::Entrou { conexao, id, oi, envia } => {
                self.entrou(id, &oi, cx);
                let mut sessao = Sessao::nova(id, envia);
                sessao.mandar(&json!({ "t": "ola", "agora": agora(), "secoes": vista::secoes(), "cores": vista::cores(), "lingua": crate::i18n::lingua().codigo() }));
                self.sessoes.insert(conexao, sessao);
                self.passar(cx);
                cx.notify();
            }
            Evento::Recebido { conexao, json } => {
                match serde_json::from_slice::<DoCelular>(&json) {
                    Ok(recado) => {
                        self.recado(conexao, recado, cx);
                        self.marcar(self.passou.map_or(Duration::ZERO, |p| RESPOSTA.saturating_sub(p.elapsed())), cx);
                    }
                    // Uma ação que só um Vitral mais novo sabe fazer: o celular não fica esperando.
                    Err(_) => {
                        if let (Some(n), Some(sessao)) = (recados::numero_da_acao(&json), self.sessoes.get_mut(&conexao)) {
                            sessao.mandar(&json!({ "t": "feito", "n": n, "erro": tr!("Atualize o Vitral do computador para fazer isso.") }));
                        }
                    }
                }
            }
            Evento::Pedido { conexao, cabecalho, corpo, resposta } => {
                let responder = match serde_json::from_slice::<Pergunta>(&cabecalho) {
                    Ok(pergunta) if self.sessoes.contains_key(&conexao) => self.responder(pergunta, corpo, cx),
                    _ => gpui_kit::Task::ready(Err("pedido desconhecido".to_string())),
                };
                cx.background_executor()
                    .spawn(async move {
                        let _ = resposta.send(responder.await).await;
                    })
                    .detach();
            }
            Evento::Saiu { conexao } => {
                if let Some(sessao) = self.sessoes.remove(&conexao) {
                    let id = vitral_ponte::id_em_texto(&sessao.id);
                    if let Some(aparelho) = self.aparelhos.iter_mut().find(|a| a.id == id) {
                        aparelho.visto_em = agora();
                        self.gravar(cx);
                    }
                    self.abertas_mudaram(cx);
                    cx.notify();
                }
            }
        }
    }

    /// O convite na tela acompanha o endereço: o relay costuma responder depois de o QR code abrir.
    fn atualizar_convite(&mut self, destino: Destino) {
        if let Some(c) = &mut self.convite {
            c.convite.destino = destino;
        }
    }

    fn entrou(&mut self, id: vitral_ponte::Id, oi: &OiDoCelular, cx: &mut Context<Self>) {
        let id = vitral_ponte::id_em_texto(&id);
        if let Some(aparelho) = self.aparelhos.iter_mut().find(|a| a.id == id) {
            aparelho.visto_em = agora();
            if !oi.aparelho.is_empty() {
                aparelho.nome.clone_from(&oi.aparelho);
            }
        }
        self.gravar(cx);
    }

    // ---------- o que vai para os celulares ----------

    /// Algo mudou no motor.
    fn mudou(&mut self, cx: &mut Context<Self>) {
        self.marcar(COMPASSO, cx);
    }

    /// Marca um passo para daqui a `espera`, se há celular conectado e nenhum marcado antes disso.
    fn marcar(&mut self, espera: Duration, cx: &mut Context<Self>) {
        let quando = Instant::now() + espera;
        if self.sessoes.is_empty() || self.marcado.is_some_and(|m| m <= quando) {
            return;
        }
        self.marcado = Some(quando);
        cx.spawn(async move |este, cx| {
            cx.background_executor().timer(espera).await;
            let _ = este.update(cx, |este, cx| {
                // Um marcado depois, para antes deste, já levou tudo.
                if este.marcado == Some(quando) {
                    este.marcado = None;
                    este.passar(cx);
                }
            });
        })
        .detach();
    }

    /// Manda a cada celular o que mudou desde o último passo dele. O que ainda não leu o anterior
    /// espera o próximo.
    fn passar(&mut self, cx: &mut Context<Self>) {
        self.passou = Some(Instant::now());
        let motor = self.motor.read(cx);
        let mut atrasado = false;
        // A lista é a mesma para todos, menos na conversa que cada um tem aberta.
        let mut listas: HashMap<Option<String>, Vec<(String, Value)>> = HashMap::new();
        for sessao in self.sessoes.values_mut() {
            if !sessao.escoar() {
                atrasado = true;
                continue;
            }
            let aberta = sessao.aberta.as_ref().filter(|_| sessao.acesa).map(|a| a.chat.clone());
            if sessao.lista_velha {
                let lista = listas.entry(aberta.clone()).or_insert_with(|| vista::lista(motor, aberta.as_deref())).clone();
                sessao.atualizar_lista(lista);
            }
            if !sessao.acesa {
                continue;
            }
            let Some(aberta) = sessao.aberta.as_mut() else { continue };
            let Some(chat) = motor.chat_gravado(&aberta.chat) else {
                // Apagada no computador com ela aberta no celular.
                let quadro = json!({ "t": "sumiu", "chat": aberta.chat });
                sessao.aberta = None;
                sessao.mandar(&quadro);
                continue;
            };
            let desde = match aberta.desde {
                Some(desde) if desde <= chat.itens.len() => desde,
                _ => vista::inicio(&chat.itens, aberta.turnos),
            };
            aberta.desde = Some(desde);
            let conversa = Conversa {
                cabeca: vista::cabeca(motor, chat),
                blocos: vista::blocos(motor, chat, desde),
                antes: desde > 0,
                vivo: motor.parcial(&chat.id).unwrap_or_default().to_string(),
            };
            sessao.atualizar_conversa(conversa);
        }
        if atrasado {
            self.mudou(cx);
        }
    }

    /// O motor avisa a cada pedaço de texto só das conversas à vista: as abertas nos celulares contam.
    fn abertas_mudaram(&mut self, cx: &mut Context<Self>) {
        let abertas: HashSet<String> = self.sessoes.values().filter(|s| s.acesa).filter_map(|s| s.aberta.as_ref().map(|a| a.chat.clone())).collect();
        self.motor.update(cx, |m, _| m.no_celular = abertas);
    }

    // ---------- o que o celular manda ----------

    fn recado(&mut self, conexao: u64, recado: DoCelular, cx: &mut Context<Self>) {
        let Some(sessao) = self.sessoes.get_mut(&conexao) else { return };
        match recado {
            DoCelular::Tela { acesa } => {
                sessao.acesa = acesa;
                sessao.lista_velha = true;
                self.abertas_mudaram(cx);
            }
            DoCelular::Abrir { chat } => {
                sessao.aberta = Some(Aberta::nova(chat.clone(), vista::TURNOS_POR_VEZ));
                sessao.lista_velha = true;
                self.motor.update(cx, |m, _| m.visitar(&chat));
                self.abertas_mudaram(cx);
            }
            DoCelular::Fechar => {
                sessao.aberta = None;
                sessao.lista_velha = true;
                self.abertas_mudaram(cx);
            }
            DoCelular::Antes => {
                if let Some(aberta) = &mut sessao.aberta {
                    aberta.turnos += vista::TURNOS_POR_VEZ;
                    aberta.desde = None;
                }
            }
            DoCelular::Lido { chat } => self.motor.update(cx, |m, cx| {
                m.marcar_lido(&chat);
                cx.notify();
            }),
            DoCelular::Acao { n, chat, acao } => {
                let id = vitral_ponte::id_em_texto(&sessao.id);
                // O recado que o celular repetiu (a conexão caiu antes da resposta) não vale de novo.
                let antes = self.respondidos.get(&id).and_then(|r| r.iter().find(|(m, _)| *m == n)).map(|(_, r)| r.clone());
                let resposta = antes.unwrap_or_else(|| {
                    let mut resposta = json!({ "t": "feito", "n": n });
                    match self.fazer(chat, acao, cx) {
                        Ok(Some(chat)) => resposta["chat"] = json!(chat),
                        Ok(None) => {}
                        Err(erro) => resposta["erro"] = json!(erro),
                    }
                    // O que não deu não fica: o "Tentar de novo" manda o mesmo recado, e agora pode dar.
                    if resposta.get("erro").is_none() {
                        let lembrados = self.respondidos.entry(id).or_default();
                        lembrados.push_back((n, resposta.clone()));
                        if lembrados.len() > RECADOS_LEMBRADOS {
                            lembrados.pop_front();
                        }
                    }
                    resposta
                });
                if let Some(sessao) = self.sessoes.get_mut(&conexao) {
                    sessao.mandar(&resposta);
                }
            }
            DoCelular::Desconhecido => {}
        }
    }

    /// Uma ação da pessoa no celular, com a mesma função do motor que o clique na janela chama.
    /// Volta com a conversa em que ela aconteceu, quando é nova.
    fn fazer(&mut self, chat: String, acao: recados::Acao, cx: &mut Context<Self>) -> Result<Option<String>, String> {
        use recados::Acao;
        self.motor.clone().update(cx, |m, cx| {
            if m.somente_leitura().is_some() {
                return Err(tr!("O Vitral está aberto só para leitura no computador.").to_string());
            }
            if let Acao::Nova { pasta, modelo, texto, anexos } = acao {
                let pasta = match pasta {
                    // Só uma pasta que já tem conversa: o celular escolhe da lista, não digita.
                    Some(pasta) => Some(m.pastas_dos_chats().into_iter().find(|p| *p == pasta).ok_or_else(|| tr!("Essa pasta não está mais na lista.").to_string())?),
                    None => None,
                };
                let id = m.novo_chat(pasta.as_deref(), "", cx)?;
                if let Some(modelo) = modelo {
                    crate::ui::escolher_modelo(m, &id, &modelo, cx);
                }
                m.enviar_do_usuario(&id, texto, anexos_do_celular(m, &anexos), Reforco::default(), cx);
                return Ok(Some(id));
            }
            if m.chat_gravado(&chat).is_none() {
                return Err(tr!("Essa conversa não existe mais.").to_string());
            }
            let do_chat = |m: &Motor, pedido: &str| m.permissoes.iter().any(|p| p.id == pedido && p.chat == chat);
            match acao {
                Acao::Nova { .. } => {}
                Acao::Mandar { texto, anexos, depois } => {
                    let anexos = anexos_do_celular(m, &anexos);
                    m.enviar_do_usuario(&chat, texto, anexos, Reforco { depois, ..Reforco::default() }, cx);
                }
                Acao::Parar => m.parar(&chat, cx),
                Acao::Permitir { pedido, sempre, modo } if do_chat(m, &pedido) => {
                    if let Some(modo) = modo.filter(|modo| crate::ui::modo_existe(modo)) {
                        m.mudar_chat(&chat, |c| c.permissao = Some(modo), cx);
                    }
                    if sempre { m.permitir_sempre(&pedido, cx) } else { m.responder_permissao(&pedido, true, None, cx) }
                }
                Acao::Negar { pedido, texto } if do_chat(m, &pedido) => m.responder_permissao(&pedido, false, texto, cx),
                Acao::Pergunta { pedido, respostas } if do_chat(m, &pedido) => m.responder_pergunta(&pedido, &respostas, cx),
                Acao::Permitir { .. } | Acao::Negar { .. } | Acao::Pergunta { .. } => {
                    return Err(tr!("Esse pedido já foi respondido.").to_string());
                }
                Acao::Retomar => m.retomar(&chat, cx),
                Acao::Tentar => m.tentar_de_novo(&chat, cx),
                Acao::Continuar => m.continuar_depois_do_esc(&chat, cx),
                Acao::Renomear { titulo } if !titulo.trim().is_empty() => m.renomear(&chat, titulo.trim().to_string(), cx),
                Acao::Renomear { .. } => {}
                Acao::Fixar => m.alternar_fixado(&chat, cx),
                Acao::Arquivar => m.alternar_arquivado(&chat, cx),
                Acao::NaoLida => m.marcar_nao_lido(&chat, cx),
                Acao::Modo { valor } if crate::ui::modo_existe(&valor) => m.mudar_chat(&chat, |c| c.permissao = Some(valor), cx),
                Acao::Esforco { valor } if crate::ui::esforco_existe(&valor) => {
                    m.mudar_chat(&chat, |c| c.esforco = Some(valor).filter(|v| !v.is_empty()), cx);
                }
                Acao::Modo { .. } | Acao::Esforco { .. } => {}
                Acao::Modelo { valor } => crate::ui::escolher_modelo(m, &chat, &valor, cx),
                Acao::TirarDaFila { i, texto } => {
                    if na_fila(m, &chat, i, &texto) {
                        m.tirar_da_fila(&chat, i, cx);
                    }
                }
                Acao::DaFilaAgora { i, texto } => {
                    if na_fila(m, &chat, i, &texto) {
                        m.mandar_da_fila_agora(&chat, i, cx).map_err(|e| crate::i18n::traduzir(e).into_owned())?;
                    }
                }
            }
            Ok(None)
        })
    }

    // ---------- os pedidos avulsos ----------

    fn responder(&mut self, pergunta: Pergunta, corpo: Vec<u8>, cx: &mut Context<Self>) -> gpui_kit::Task<Result<Vec<u8>, String>> {
        let motor = self.motor.read(cx);
        let sumiu = || tr!("Essa conversa não existe mais.").to_string();
        let agora = |valor: Value| gpui_kit::Task::ready(Ok(valor.to_string().into_bytes()));
        let do_chat = |chat: &str| motor.chat_gravado(chat);
        match pergunta {
            Pergunta::Imagem { chat, i, n, lado } => {
                let Some(caminho) = do_chat(&chat).and_then(|c| vista::imagem(c, i, n)) else {
                    return gpui_kit::Task::ready(Err(tr!("Essa imagem não está mais no computador.").to_string()));
                };
                cx.background_executor().spawn(async move { recados::imagem_para_o_celular(&caminho, lado.clamp(64, 4096)) })
            }
            Pergunta::Subir { nome } => {
                let pasta = motor.dados.pasta_anexos();
                cx.background_executor().spawn(async move {
                    let nome = recados::guardar_anexo(&pasta, &nome, &corpo).map_err(|e| e.to_string())?;
                    Ok(json!({ "anexo": nome }).to_string().into_bytes())
                })
            }
            Pergunta::Passos { chat, de, ate } => match do_chat(&chat) {
                Some(c) => agora(json!(vista::passos(motor, c, de, ate))),
                None => gpui_kit::Task::ready(Err(sumiu())),
            },
            Pergunta::Passo { chat, i } => match do_chat(&chat).and_then(|c| vista::passo(c, i)) {
                Some(passo) => agora(passo),
                None => gpui_kit::Task::ready(Err(sumiu())),
            },
            Pergunta::Opcoes { chat } => match do_chat(&chat) {
                Some(c) => agora(vista::opcoes(motor, c)),
                None => gpui_kit::Task::ready(Err(sumiu())),
            },
            Pergunta::Nova => agora(vista::para_nova(motor)),
            Pergunta::Busca { texto, arquivadas } => agora(json!(vista::achadas(motor, &texto, arquivadas))),
        }
    }
}

/// A mensagem `i` da fila ainda é a que o celular mostrava? A fila anda enquanto a pessoa olha.
fn na_fila(motor: &Motor, chat: &str, i: usize, texto: &str) -> bool {
    vista::fila(motor, chat).into_iter().any(|e| e["i"] == i && e["texto"] == texto)
}

/// Os anexos que o celular subiu antes da mensagem, pelo nome que `Subir` devolveu: só arquivos da
/// pasta dos anexos, e nunca um caminho que ele diga.
fn anexos_do_celular(motor: &Motor, nomes: &[String]) -> Vec<PathBuf> {
    let pasta = motor.dados.pasta_anexos();
    nomes.iter().filter(|n| recados::nome_de_anexo(n)).map(|n| pasta.join(n)).filter(|p| p.is_file()).collect()
}

/// O binário de desenvolvimento com `VITRAL_PONTE_LOCAL=1` fala só com esta máquina: os testes de
/// ponta a ponta não passam pelo relay público.
fn so_local() -> bool {
    cfg!(debug_assertions) && std::env::var_os("VITRAL_PONTE_LOCAL").is_some()
}

// ---------- no disco ----------

fn arquivo_dos_aparelhos(config: &std::path::Path) -> PathBuf {
    config.join("celulares.json")
}

fn ler_aparelhos(config: &std::path::Path) -> Vec<Aparelho> {
    let guardado = std::fs::read(arquivo_dos_aparelhos(config)).ok().and_then(|b| serde_json::from_slice::<Guardado>(&b).ok()).unwrap_or_default();
    guardado.aparelhos.into_iter().filter(|a| vitral_ponte::id_do_texto(&a.id).is_some()).collect()
}

/// A chave deste computador, criada na primeira vez que o Celular liga. É por ela que os celulares o
/// reconhecem: sem o arquivo, todos precisam parear de novo.
fn ler_ou_criar_chave(config: &std::path::Path) -> std::io::Result<vitral_ponte::Chave> {
    let arquivo = config.join("celular.chave");
    match std::fs::read_to_string(&arquivo) {
        Ok(texto) => {
            if let Some(chave) = vitral_ponte::id_do_texto(&texto) {
                return Ok(chave);
            }
        }
        Err(erro) if erro.kind() != std::io::ErrorKind::NotFound => return Err(erro),
        Err(_) => {}
    }
    let chave = vitral_ponte::nova_chave();
    std::fs::create_dir_all(config)?;
    crate::memoria_equipe::gravar_so_do_dono(&arquivo, vitral_ponte::id_em_texto(&chave).as_bytes())?;
    Ok(chave)
}

/// O nome do computador, como o sistema o chama.
fn nome_do_computador() -> String {
    let do_sistema = if cfg!(windows) {
        std::env::var("COMPUTERNAME").ok()
    } else {
        std::fs::read_to_string("/proc/sys/kernel/hostname").ok().or_else(|| std::env::var("HOSTNAME").ok())
    };
    // "maquina.local", "maquina.lan": o que vem depois do ponto é da rede.
    let nome = do_sistema.unwrap_or_default();
    let nome = nome.trim().split('.').next().unwrap_or_default();
    if nome.is_empty() || nome == "localhost" { tr!("Computador").to_string() } else { nome.to_string() }
}

/// O computador está na bateria agora? O que não tem bateria, ou não diz, conta como na tomada.
#[cfg(target_os = "linux")]
fn na_bateria() -> bool {
    let ler = |pasta: &std::path::Path, nome: &str| std::fs::read_to_string(pasta.join(nome)).unwrap_or_default().trim().to_string();
    let fontes: Vec<PathBuf> = std::fs::read_dir("/sys/class/power_supply").into_iter().flatten().flatten().map(|e| e.path()).collect();
    let tomada = fontes.iter().filter(|p| ler(p, "type") != "Battery").any(|p| ler(p, "online") == "1");
    let descarregando = fontes.iter().any(|p| ler(p, "type") == "Battery" && ler(p, "scope") != "Device" && ler(p, "status") == "Discharging");
    descarregando && !tomada
}

#[cfg(windows)]
fn na_bateria() -> bool {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    // SAFETY: a função só preenche a estrutura que recebe, e o zero é um valor dela.
    unsafe {
        let mut estado: SYSTEM_POWER_STATUS = std::mem::zeroed();
        GetSystemPowerStatus(&mut estado) != 0 && estado.ACLineStatus == 0
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
fn na_bateria() -> bool {
    false
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pasta() -> PathBuf {
        let pasta = std::env::temp_dir().join(format!("vitral-celular-{}", crate::modelo::novo_id()));
        std::fs::create_dir_all(&pasta).unwrap();
        pasta
    }

    /// A chave nasce uma vez e continua a mesma; o arquivo é só do dono.
    #[test]
    fn a_chave_do_computador_nasce_uma_vez_e_e_so_do_dono() {
        let pasta = pasta();
        let chave = ler_ou_criar_chave(&pasta).unwrap();
        assert_eq!(ler_ou_criar_chave(&pasta).unwrap(), chave);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            assert_eq!(std::fs::metadata(pasta.join("celular.chave")).unwrap().permissions().mode() & 0o777, 0o600);
        }
        // Um arquivo estragado não trava o Celular: nasce outra chave.
        std::fs::write(pasta.join("celular.chave"), "lixo").unwrap();
        assert_ne!(ler_ou_criar_chave(&pasta).unwrap(), chave);
        std::fs::remove_dir_all(pasta).unwrap();
    }

    #[test]
    fn os_aparelhos_voltam_do_disco_sem_os_estragados() {
        let pasta = pasta();
        assert!(ler_aparelhos(&pasta).is_empty());
        let id = vitral_ponte::id_em_texto(&vitral_ponte::id_da_chave(&vitral_ponte::nova_chave()));
        let texto = json!({ "aparelhos": [{ "id": id, "nome": "Celular", "de_versao_nova": 1 }, { "id": "curto", "nome": "Estragado" }] });
        std::fs::write(arquivo_dos_aparelhos(&pasta), texto.to_string()).unwrap();
        let lidos = ler_aparelhos(&pasta);
        assert_eq!((lidos.len(), lidos[0].nome.as_str(), lidos[0].visto_em), (1, "Celular", 0));
        std::fs::remove_dir_all(pasta).unwrap();
    }

    #[test]
    fn o_computador_tem_nome() {
        assert!(!nome_do_computador().is_empty());
        assert!(!nome_do_computador().contains(['.', '\n']));
    }
}
