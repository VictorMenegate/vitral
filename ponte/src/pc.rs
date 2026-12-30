//! O lado do PC: fica no ar numa thread própria, confere quem chega e entrega ao app o que cada
//! celular manda. Só entra quem já pareou ou quem traz o segredo do convite aberto na tela.

use std::{
    collections::{HashMap, HashSet},
    io,
    net::{Ipv4Addr, SocketAddr},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use async_channel::{Receiver, Sender, bounded};
use iroh::{
    Endpoint, RelayMode, SecretKey, Watcher as _,
    endpoint::{Connection, QuicTransportConfig, RecvStream, SendStream, VarInt, presets},
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, watch};

use crate::{ALPN, Chave, Convite, Destino, Id, OiDoCelular, OiDoPc, VERSAO, convite::SEGREDO, fim, quadros};

/// Quanto o celular tem para se apresentar depois de conectar.
const PRAZO_DO_OI: Duration = Duration::from_secs(10);

/// Quantas conexões que ainda não disseram quem são o PC atende de uma vez. Qualquer um que saiba o
/// endereço dele chega até aqui, e cada uma custa memória: as que passam disso são recusadas.
const DESCONHECIDAS: usize = 32;

/// Quanto se recebe antes de saber quem é (a apresentação cabe com folga) e depois, e quantos canais
/// ele abre: antes, só o principal.
const JANELA_DO_DESCONHECIDO: u32 = 64 * 1024;
const JANELA: u32 = 8 * 1024 * 1024;
const CANAIS: u32 = 16;

/// O maior quadro que um celular manda no canal principal (uma mensagem de texto) e o maior arquivo
/// num canal avulso (uma foto).
const TETO_DO_CELULAR: usize = 2 * 1024 * 1024;
pub const TETO_DO_ARQUIVO: usize = 24 * 1024 * 1024;

/// Quanto o app tem para responder a um pedido avulso.
const PRAZO_DO_PEDIDO: Duration = Duration::from_secs(60);

/// Quantos quadros esperam o celular ler antes de o app parar de fazer outros.
const FILA_DO_CELULAR: usize = 8;

pub struct Opcoes {
    pub chave: Chave,
    /// O nome do computador e a versão do app, que o celular mostra.
    pub nome: String,
    pub versao: String,
    pub autorizados: Vec<Id>,
    /// Sem relay e sem procurar pela internet: só os endereços do convite. É o dos testes.
    pub so_local: bool,
}

/// O que acontece na ponte, para o app.
pub enum Evento {
    /// Onde o PC está agora. `no_ar`: o relay respondeu, dá para o achar de fora da rede.
    Endereco { destino: Destino, no_ar: bool },
    /// A ponte não abriu; não vem mais nada.
    Falhou(String),
    /// Um celular entrou com o convite: daqui em diante a chave dele basta.
    Pareou { id: Id, aparelho: String },
    /// Um celular conectou. `envia` é o canal para ele; soltá-lo fecha a conexão.
    Entrou { conexao: u64, id: Id, oi: OiDoCelular, envia: Sender<Vec<u8>> },
    Recebido { conexao: u64, json: Vec<u8> },
    /// Um pedido avulso: o que ele quer, o arquivo que veio junto e por onde responder.
    Pedido { conexao: u64, cabecalho: Vec<u8>, corpo: Vec<u8>, resposta: Sender<Result<Vec<u8>, String>> },
    Saiu { conexao: u64 },
}

struct Porta {
    autorizados: HashSet<Id>,
    /// O segredo do convite na tela e até quando vale.
    convite: Option<([u8; SEGREDO], Instant)>,
    conexoes: HashMap<u64, (Id, Connection)>,
    proxima: u64,
    destino: Destino,
}

impl Porta {
    fn convite_aberto(&self) -> bool {
        self.convite.as_ref().is_some_and(|(_, ate)| Instant::now() < *ate)
    }

    /// Gasta o convite se o segredo é o dele. Errado, o convite continua valendo para quem o lê na
    /// tela: são 128 bits, não dá para achar tentando.
    fn usar_convite(&mut self, segredo: Option<&str>) -> bool {
        let Some(veio) = segredo.and_then(|s| data_encoding::BASE64URL_NOPAD.decode(s.as_bytes()).ok()) else {
            return false;
        };
        let vale = self.convite_aberto()
            && self.convite.as_ref().is_some_and(|(certo, _)| {
                // Sem parar na primeira diferença: o tempo da resposta não conta onde ela está.
                veio.len() == certo.len() && veio.iter().zip(certo).fold(0, |soma, (a, b)| soma | (a ^ b)) == 0
            });
        if vale {
            self.convite = None;
        }
        vale
    }
}

fn abrir(porta: &Mutex<Porta>) -> MutexGuard<'_, Porta> {
    porta.lock().unwrap_or_else(PoisonError::into_inner)
}

/// O PC no ar. Soltar desliga.
pub struct Servidor {
    porta: Arc<Mutex<Porta>>,
    parar: watch::Sender<bool>,
    /// Fecha quando a thread acaba de se despedir dos celulares.
    acabou: Receiver<()>,
}

impl Servidor {
    pub fn ligar(opcoes: Opcoes) -> io::Result<(Servidor, Receiver<Evento>)> {
        let id = crate::id_da_chave(&opcoes.chave);
        let porta = Arc::new(Mutex::new(Porta {
            autorizados: opcoes.autorizados.iter().copied().collect(),
            convite: None,
            conexoes: HashMap::new(),
            proxima: 1,
            destino: Destino { id: crate::id_em_texto(&id), relay: None, diretos: Vec::new() },
        }));
        let (eventos, recebe) = bounded(256);
        let (parar, parou) = watch::channel(false);
        let (vivo, acabou) = bounded::<()>(1);
        let da_thread = porta.clone();
        std::thread::Builder::new().name("ponte-do-celular".into()).spawn(move || {
            let _vivo = vivo;
            let rodar = async {
                if let Err(erro) = servir(opcoes, da_thread, eventos.clone(), parou).await {
                    let _ = eventos.send(Evento::Falhou(erro)).await;
                }
            };
            match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                Ok(tokio) => tokio.block_on(rodar),
                Err(erro) => {
                    let _ = eventos.send_blocking(Evento::Falhou(erro.to_string()));
                }
            }
        })?;
        Ok((Servidor { porta, parar, acabou }, recebe))
    }

    /// Um convite novo, que vale por `vale` e uma vez só. O anterior deixa de valer.
    pub fn convidar(&self, vale: Duration) -> Convite {
        let chave = crate::nova_chave();
        let mut segredo = [0; SEGREDO];
        segredo.copy_from_slice(&chave[..SEGREDO]);
        let mut porta = abrir(&self.porta);
        porta.convite = Some((segredo, Instant::now() + vale));
        Convite { destino: porta.destino.clone(), segredo }
    }

    pub fn tirar_convite(&self) {
        abrir(&self.porta).convite = None;
    }

    /// Este celular pode entrar? O que a ponte já tinha contado dele pode chegar ao app depois de ele
    /// ser tirado da lista.
    pub fn autoriza(&self, id: &Id) -> bool {
        abrir(&self.porta).autorizados.contains(id)
    }

    /// Tira um celular: a conexão dele cai agora e a chave dele não abre mais nada.
    pub fn remover(&self, id: &Id) {
        let mut porta = abrir(&self.porta);
        porta.autorizados.remove(id);
        for (_, conexao) in porta.conexoes.values().filter(|(dono, _)| dono == id) {
            conexao.close(VarInt::from_u32(fim::REMOVIDO), b"removido");
        }
    }

    /// Desliga e espera a despedida chegar aos celulares, até `prazo`: sem ela, eles só percebem
    /// quando a conexão fica muda.
    pub fn desligar(self, prazo: Duration) {
        let _ = self.parar.send(true);
        let ate = Instant::now() + prazo;
        while !self.acabou.is_closed() && Instant::now() < ate {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Servidor {
    fn drop(&mut self) {
        let _ = self.parar.send(true);
    }
}

async fn servir(opcoes: Opcoes, porta: Arc<Mutex<Porta>>, eventos: Sender<Evento>, mut parou: watch::Receiver<bool>) -> Result<(), String> {
    let construtor = if opcoes.so_local {
        Endpoint::builder(presets::Minimal).relay_mode(RelayMode::Disabled)
    } else {
        Endpoint::builder(presets::N0)
    };
    let ponta = construtor
        .secret_key(SecretKey::from_bytes(&opcoes.chave))
        .alpns(vec![ALPN.to_vec()])
        .transport_config(
            QuicTransportConfig::builder()
                .receive_window(VarInt::from_u32(JANELA_DO_DESCONHECIDO))
                .max_concurrent_bidi_streams(VarInt::from_u32(1))
                .max_concurrent_uni_streams(VarInt::from_u32(0))
                .datagram_receive_buffer_size(None)
                .build(),
        )
        .bind()
        .await
        .map_err(|e| e.to_string())?;
    let quem_sou = Arc::new((opcoes.nome, opcoes.versao));
    let entrada = Arc::new(Semaphore::new(DESCONHECIDAS));
    let endereco = tokio::spawn(anunciar(ponta.clone(), porta.clone(), eventos.clone(), opcoes.so_local));
    loop {
        tokio::select! {
            _ = parou.wait_for(|p| *p) => break,
            chegou = ponta.accept() => {
                let Some(chegou) = chegou else { break };
                let Ok(vaga) = entrada.clone().try_acquire_owned() else {
                    chegou.refuse();
                    continue;
                };
                let (porta, eventos, quem_sou) = (porta.clone(), eventos.clone(), quem_sou.clone());
                tokio::spawn(async move {
                    if let Ok(Ok(conexao)) = tokio::time::timeout(PRAZO_DO_OI, async { chegou.accept()?.await.map_err(|_| iroh::endpoint::ConnectionError::TimedOut) }).await {
                        atender(conexao, vaga, porta, eventos, quem_sou).await;
                    }
                });
            }
        }
    }
    endereco.abort();
    for (_, conexao) in abrir(&porta).conexoes.values() {
        conexao.close(VarInt::from_u32(fim::DESLIGADO), b"desligado");
    }
    ponta.close().await;
    Ok(())
}

/// Diz ao app onde o PC está, agora e a cada mudança (a rede trocou, o relay caiu ou voltou).
async fn anunciar(ponta: Endpoint, porta: Arc<Mutex<Porta>>, eventos: Sender<Evento>, so_local: bool) {
    let (mut enderecos, mut relays) = (ponta.watch_addr(), ponta.home_relay_status());
    let mut dito = None;
    loop {
        let mut destino = Destino::de(&enderecos.get());
        if so_local {
            // Nos testes, os dois lados estão nesta máquina.
            destino.diretos = ponta.bound_sockets().iter().filter(|s| s.is_ipv4()).map(|s| SocketAddr::from((Ipv4Addr::LOCALHOST, s.port()))).collect();
        }
        let no_ar = so_local || relays.get().iter().any(|r| r.is_connected());
        if dito.as_ref() != Some(&(destino.clone(), no_ar)) {
            abrir(&porta).destino = destino.clone();
            dito = Some((destino.clone(), no_ar));
            if eventos.send(Evento::Endereco { destino, no_ar }).await.is_err() {
                return;
            }
        }
        let mudou = tokio::select! {
            m = enderecos.updated() => m.is_ok(),
            m = relays.updated() => m.is_ok(),
        };
        if !mudou {
            return;
        }
    }
}

/// Uma conexão, do aperto de mão ao fim. `vaga`: a de quem ainda não disse quem é, até dizer.
async fn atender(conexao: Connection, vaga: OwnedSemaphorePermit, porta: Arc<Mutex<Porta>>, eventos: Sender<Evento>, quem_sou: Arc<(String, String)>) {
    let id: Id = *conexao.remote_id().as_bytes();
    let fechar = |codigo: u32| conexao.close(VarInt::from_u32(codigo), b"");
    let (conhecido, convite) = {
        let porta = abrir(&porta);
        (porta.autorizados.contains(&id), porta.convite_aberto())
    };
    // Quem não é conhecido só passa daqui com um convite aberto na tela do PC.
    if !conhecido && !convite {
        return fechar(fim::NAO_AUTORIZADO);
    }
    let apresentacao = tokio::time::timeout(PRAZO_DO_OI, async {
        let (envia, mut recebe) = conexao.accept_bi().await.ok()?;
        let oi: OiDoCelular = serde_json::from_slice(&quadros::ler(&mut recebe, 4096).await.ok()??).ok()?;
        Some((envia, recebe, oi))
    });
    let Ok(Some((mut envia, mut recebe, mut oi))) = apresentacao.await else {
        return fechar(fim::PROTOCOLO);
    };
    let segredo = oi.segredo.take();
    let (numero, antigas, destino, pareou) = {
        let mut porta = abrir(&porta);
        let com_convite = porta.usar_convite(segredo.as_deref());
        // Confere de novo: ele pode ter sido removido enquanto se apresentava.
        if !com_convite && !porta.autorizados.contains(&id) {
            return fechar(if segredo.is_some() { fim::CONVITE_INVALIDO } else { fim::NAO_AUTORIZADO });
        }
        porta.autorizados.insert(id);
        let antigas: Vec<Connection> = porta.conexoes.values().filter(|(dono, _)| *dono == id).map(|(_, c)| c.clone()).collect();
        let numero = porta.proxima;
        porta.proxima += 1;
        porta.conexoes.insert(numero, (id, conexao.clone()));
        (numero, antigas, porta.destino.clone(), com_convite)
    };
    drop(vaga);
    conexao.set_receive_window(VarInt::from_u32(JANELA));
    conexao.set_max_concurrent_bi_streams(VarInt::from_u32(CANAIS));
    // O celular que trocou de rede volta por uma conexão nova: a de antes está morta.
    for antiga in antigas {
        antiga.close(VarInt::from_u32(fim::SUBSTITUIDA), b"");
    }
    let resposta = OiDoPc { v: VERSAO, app: quem_sou.1.clone(), nome: quem_sou.0.clone(), destino: Some(destino) };
    let resposta = serde_json::to_vec(&resposta).unwrap_or_default();
    if quadros::escrever(&mut envia, &resposta).await.is_ok() {
        if pareou {
            let _ = eventos.send(Evento::Pareou { id, aparelho: oi.aparelho.clone() }).await;
        }
        let (para_ele, saida) = bounded(FILA_DO_CELULAR);
        let _ = eventos.send(Evento::Entrou { conexao: numero, id, oi, envia: para_ele }).await;
        conversar(&conexao, numero, (envia, saida), &mut recebe, &eventos).await;
        let _ = eventos.send(Evento::Saiu { conexao: numero }).await;
    }
    abrir(&porta).conexoes.remove(&numero);
    fechar(fim::TCHAU);
}

/// Os três caminhos de uma conexão andando: o que ele manda, o que vai para ele e os pedidos avulsos.
/// Acaba quando qualquer um acaba.
async fn conversar(conexao: &Connection, numero: u64, (mut envia, saida): (SendStream, Receiver<Vec<u8>>), recebe: &mut RecvStream, eventos: &Sender<Evento>) {
    let dele = async {
        while let Ok(Some(json)) = quadros::ler(recebe, TETO_DO_CELULAR).await {
            if eventos.send(Evento::Recebido { conexao: numero, json }).await.is_err() {
                break;
            }
        }
    };
    let para_ele = async {
        while let Ok(quadro) = saida.recv().await {
            if quadros::escrever(&mut envia, &quadro).await.is_err() {
                break;
            }
        }
    };
    let avulsos = async {
        while let Ok((envia, recebe)) = conexao.accept_bi().await {
            tokio::spawn(avulso(numero, envia, recebe, eventos.clone()));
        }
    };
    tokio::select! {
        _ = dele => {}
        _ = para_ele => {}
        _ = avulsos => {}
        _ = conexao.closed() => {}
    }
}

/// Um canal avulso: um quadro com o que ele quer, o arquivo até o fim e a resposta. O primeiro byte
/// dela diz se deu certo (0) ou se o resto é o motivo (1). O pedido vazio é o eco do "você está aí?".
async fn avulso(numero: u64, mut envia: SendStream, mut recebe: RecvStream, eventos: Sender<Evento>) {
    let Ok(Some(cabecalho)) = quadros::ler(&mut recebe, 64 * 1024).await else { return };
    let resposta = if cabecalho.is_empty() {
        Ok(Vec::new())
    } else {
        let Ok(corpo) = recebe.read_to_end(TETO_DO_ARQUIVO).await else { return };
        let (responde, resposta) = bounded(1);
        if eventos.send(Evento::Pedido { conexao: numero, cabecalho, corpo, resposta: responde }).await.is_err() {
            return;
        }
        match tokio::time::timeout(PRAZO_DO_PEDIDO, resposta.recv()).await {
            Ok(Ok(resposta)) => resposta,
            _ => Err("sem resposta".to_string()),
        }
    };
    let (marca, bytes) = match resposta {
        Ok(bytes) => (0, bytes),
        Err(motivo) => (1, motivo.into_bytes()),
    };
    if envia.write_all(&[marca]).await.is_ok() && envia.write_all(&bytes).await.is_ok() {
        let _ = envia.finish();
        // Solto antes de o celular ler tudo, o canal cortaria a resposta.
        let _ = envia.stopped().await;
    }
}
