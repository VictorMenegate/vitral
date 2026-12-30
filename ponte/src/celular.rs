//! O lado do celular: abre a ponta dele uma vez e conecta ao PC quantas vezes precisar.

use std::time::Duration;

use iroh::{
    Endpoint, RelayMode, SecretKey,
    endpoint::{Connection, ConnectionError, RecvStream, SendStream, VarInt, presets},
};
use tokio::sync::Mutex;

use crate::{ALPN, Chave, Destino, OiDoCelular, OiDoPc, fim, pc::TETO_DO_ARQUIVO, quadros};

/// Por que não conectou.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Falha {
    /// Ninguém respondeu no prazo: o PC está desligado, suspenso, sem internet ou com o Vitral fechado.
    NaoAchei,
    /// O PC respondeu e não deixou entrar, com o código (`fim`).
    Recusou(u32),
    /// O endereço guardado não é um endereço.
    SemEndereco,
}

pub struct Ponta {
    ponta: Endpoint,
}

impl Ponta {
    /// `so_local`: sem relay e sem procurar pela internet (os testes).
    pub async fn abrir(chave: &Chave, so_local: bool) -> Result<Ponta, String> {
        let construtor = if so_local {
            Endpoint::builder(presets::Minimal).relay_mode(RelayMode::Disabled)
        } else {
            Endpoint::builder(presets::N0)
        };
        let ponta = construtor.secret_key(SecretKey::from_bytes(chave)).bind().await.map_err(|e| e.to_string())?;
        Ok(Ponta { ponta })
    }

    /// Conecta e se apresenta. Volta com a conversa aberta e o que o PC disse de si.
    pub async fn conectar(&self, destino: &Destino, oi: &OiDoCelular, prazo: Duration) -> Result<(Conexao, OiDoPc), Falha> {
        let endereco = destino.endereco().ok_or(Falha::SemEndereco)?;
        let tentativa = async {
            let conexao = self.ponta.connect(endereco, ALPN).await.map_err(|_| Falha::NaoAchei)?;
            let entrar = async {
                let (mut envia, mut recebe) = conexao.open_bi().await.ok()?;
                quadros::escrever(&mut envia, &serde_json::to_vec(oi).ok()?).await.ok()?;
                let resposta = quadros::ler(&mut recebe, 64 * 1024).await.ok()??;
                Some((envia, recebe, serde_json::from_slice::<OiDoPc>(&resposta).ok()?))
            };
            match entrar.await {
                Some((envia, recebe, mut oi)) => {
                    // O endereço que ele diz tem de ser o dele: é por ali que o celular volta.
                    let quem = crate::id_em_texto(conexao.remote_id().as_bytes());
                    oi.destino = oi.destino.filter(|d| d.id == quem);
                    Ok((Conexao { conexao, envia: Mutex::new(envia), recebe: Mutex::new(recebe) }, oi))
                }
                None => Err(codigo_do_fim(&conexao).map_or(Falha::NaoAchei, Falha::Recusou)),
            }
        };
        tokio::time::timeout(prazo, tentativa).await.unwrap_or(Err(Falha::NaoAchei))
    }

    /// O Android diz ao app que a rede trocou (o Wi-Fi caiu, voltou o 4G); o código nativo não vê.
    pub async fn rede_mudou(&self) {
        self.ponta.network_change().await;
    }

    pub async fn fechar(&self) {
        self.ponta.close().await;
    }
}

/// O código com que o PC fechou, se foi ele que fechou.
fn codigo_do_fim(conexao: &Connection) -> Option<u32> {
    match conexao.close_reason()? {
        ConnectionError::ApplicationClosed(fim) => u32::try_from(u64::from(fim.error_code)).ok(),
        _ => None,
    }
}

pub struct Conexao {
    conexao: Connection,
    envia: Mutex<SendStream>,
    recebe: Mutex<RecvStream>,
}

impl Conexao {
    pub async fn mandar(&self, json: &[u8]) -> bool {
        quadros::escrever(&mut *self.envia.lock().await, json).await.is_ok()
    }

    /// O próximo quadro do PC; `None` quando a conexão acabou (`motivo` diz por quê).
    pub async fn receber(&self) -> Option<Vec<u8>> {
        quadros::ler(&mut *self.recebe.lock().await, quadros::TETO).await.ok().flatten()
    }

    /// Um pedido avulso, com um arquivo ou sem: a resposta, ou o motivo de não ter.
    pub async fn pedir(&self, cabecalho: &[u8], corpo: &[u8]) -> Result<Vec<u8>, String> {
        let (mut envia, mut recebe) = self.conexao.open_bi().await.map_err(|e| e.to_string())?;
        quadros::escrever(&mut envia, cabecalho).await.map_err(|e| e.to_string())?;
        envia.write_all(corpo).await.map_err(|e| e.to_string())?;
        envia.finish().map_err(|e| e.to_string())?;
        let mut resposta = recebe.read_to_end(TETO_DO_ARQUIVO + 1).await.map_err(|e| e.to_string())?;
        match resposta.first() {
            Some(0) => {
                resposta.remove(0);
                Ok(resposta)
            }
            Some(_) => Err(String::from_utf8_lossy(&resposta[1..]).into_owned()),
            None => Err("resposta vazia".into()),
        }
    }

    /// A conexão ainda responde? Uma que morreu calada (o celular dormiu, trocou de rede) parece
    /// viva até o prazo do QUIC, muito depois de a pessoa já estar olhando para a tela.
    pub async fn viva(&self, prazo: Duration) -> bool {
        tokio::time::timeout(prazo, self.pedir(b"", b"")).await.is_ok_and(|r| r.is_ok())
    }

    /// Por onde os dados passam agora: direto (e não pelo relay) e quanto demora a ida e volta.
    pub fn caminho(&self) -> Option<(bool, Duration)> {
        let caminhos = self.conexao.paths();
        let escolhido = caminhos.iter().find(|c| c.is_selected())?;
        Some((escolhido.is_ip(), escolhido.rtt()))
    }

    /// O código com que o PC fechou (`fim`); `None` se ainda está aberta ou se caiu sozinha.
    pub fn motivo(&self) -> Option<u32> {
        codigo_do_fim(&self.conexao)
    }

    pub fn fechar(&self) {
        self.conexao.close(VarInt::from_u32(fim::TCHAU), b"");
    }
}
