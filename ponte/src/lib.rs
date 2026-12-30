//! A ponte entre o Vitral do computador e o do celular.
//!
//! São dois aparelhos que se conhecem pela chave pública: o PC mostra um convite (o QR code), o
//! celular entra com ele uma vez e, daí em diante, a chave dele basta. A conexão é QUIC cifrada de
//! ponta a ponta (iroh): direta quando as redes deixam e, quando não, por um relay público, que
//! repassa bytes cifrados e só enxerga endereços, horários e volume.
//!
//! Dentro da conexão há um canal principal (quadros de JSON nos dois sentidos, `quadros`) e canais
//! avulsos de pergunta e resposta, para o que é grande ou binário (uma imagem) não segurar o resto.
//! O que os quadros dizem é assunto de quem usa: aqui só passam bytes.

pub mod celular;
pub mod convite;
pub mod pc;
pub mod quadros;

use serde::{Deserialize, Serialize};

pub use convite::{Convite, Destino};
/// O que o app Android chama uma vez, antes de tudo, para o iroh ler o DNS do sistema.
#[cfg(target_os = "android")]
pub use iroh::dns::install_android_jni_context;

/// O nome do protocolo na conexão. Uma mudança que os dois lados não entendam juntos troca o número.
pub const ALPN: &[u8] = b"vitral/celular/1";

/// A versão do que vai nos quadros: cada lado diz a sua ao entrar, e o que um não conhece ele ignora.
pub const VERSAO: u32 = 1;

/// Quem é o aparelho: a chave pública dele.
pub type Id = [u8; 32];

/// A chave secreta de um aparelho. Quem a tem é o aparelho.
pub type Chave = [u8; 32];

/// Uma chave nova.
pub fn nova_chave() -> Chave {
    iroh::SecretKey::generate().to_bytes()
}

/// A chave pública (o `Id`) de uma chave secreta.
pub fn id_da_chave(chave: &Chave) -> Id {
    *iroh::SecretKey::from_bytes(chave).public().as_bytes()
}

/// O `Id` por escrito, para guardar em JSON.
pub fn id_em_texto(id: &Id) -> String {
    data_encoding::HEXLOWER.encode(id)
}

pub fn id_do_texto(texto: &str) -> Option<Id> {
    data_encoding::HEXLOWER_PERMISSIVE.decode(texto.trim().as_bytes()).ok()?.try_into().ok()
}

/// Por que um lado fechou a conexão. Vai no código de fechamento do QUIC.
pub mod fim {
    /// O PC não conhece este celular (nunca pareou, ou foi removido).
    pub const NAO_AUTORIZADO: u32 = 1;
    /// O convite não vale: já foi usado, venceu ou não é deste PC.
    pub const CONVITE_INVALIDO: u32 = 2;
    /// O celular foi tirado da lista agora.
    pub const REMOVIDO: u32 = 3;
    /// O Vitral do PC está fechando, ou o Celular foi desligado nele.
    pub const DESLIGADO: u32 = 4;
    /// O outro lado falou algo que este não entendeu.
    pub const PROTOCOLO: u32 = 5;
    /// O mesmo celular abriu uma conexão mais nova.
    pub const SUBSTITUIDA: u32 = 6;
    /// O celular saiu.
    pub const TCHAU: u32 = 7;
}

/// A primeira coisa que o celular diz.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OiDoCelular {
    pub v: u32,
    /// A versão do app.
    pub app: String,
    /// O nome do aparelho, para a lista do PC.
    pub aparelho: String,
    /// O segredo do convite, só na primeira vez.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub segredo: Option<String>,
}

/// O que o PC responde a quem pode entrar.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OiDoPc {
    pub v: u32,
    /// A versão do Vitral do PC.
    pub app: String,
    /// O nome do computador.
    pub nome: String,
    /// Onde o PC está agora, para o celular o achar da próxima vez sem perguntar a ninguém.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destino: Option<Destino>,
}
