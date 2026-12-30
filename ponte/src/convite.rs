//! Onde o PC está (`Destino`) e o convite que o QR code leva (`Convite`).

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};

use iroh::{EndpointAddr, PublicKey, RelayUrl, TransportAddr};
use serde::{Deserialize, Serialize};

use crate::Id;

/// Onde achar um PC: a chave pública, o relay em que ele está e os endereços na rede dele. Os dois
/// últimos são só um atalho: sem eles (ou com eles velhos), o celular o procura pela chave.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Destino {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relay: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diretos: Vec<SocketAddr>,
}

impl Destino {
    pub fn de(endereco: &EndpointAddr) -> Destino {
        Destino {
            id: crate::id_em_texto(endereco.id.as_bytes()),
            relay: endereco.relay_urls().next().map(ToString::to_string),
            diretos: endereco.ip_addrs().copied().collect(),
        }
    }

    pub fn chave(&self) -> Option<Id> {
        crate::id_do_texto(&self.id)
    }

    pub(crate) fn endereco(&self) -> Option<EndpointAddr> {
        let id = PublicKey::from_bytes(&self.chave()?).ok()?;
        let relay = self.relay.as_deref().and_then(|r| r.parse::<RelayUrl>().ok()).map(TransportAddr::Relay);
        let diretos = self.diretos.iter().copied().map(TransportAddr::Ip);
        Some(EndpointAddr::from_parts(id, relay.into_iter().chain(diretos)))
    }
}

/// Quantos bytes tem o segredo de um convite.
pub const SEGREDO: usize = 16;

/// Quantos endereços da rede local cabem no QR code sem o deixar miúdo demais para a câmera.
const MAX_DIRETOS: usize = 3;

/// Como o texto do convite começa: a câmera e o "Colar código" reconhecem o que é nosso.
const COMECO: &str = "vitral:";

/// O formato do que vem depois do começo.
const FORMATO: u8 = 1;

/// O que o QR code leva: onde o PC está e o segredo que vale uma vez só.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Convite {
    pub destino: Destino,
    pub segredo: [u8; SEGREDO],
}

impl Convite {
    /// O texto do QR code, curto de propósito: quanto menos letras, maiores os quadrados.
    pub fn texto(&self) -> Option<String> {
        let mut bytes = vec![FORMATO];
        bytes.extend(self.destino.chave()?);
        bytes.extend(self.segredo);
        let diretos: Vec<SocketAddrV4> = self
            .destino
            .diretos
            .iter()
            .filter_map(|d| match d {
                SocketAddr::V4(v4) if !v4.ip().is_loopback() || cfg!(test) => Some(*v4),
                _ => None,
            })
            .take(MAX_DIRETOS)
            .collect();
        bytes.push(diretos.len() as u8);
        for direto in diretos {
            bytes.extend(direto.ip().octets());
            bytes.extend(direto.port().to_be_bytes());
        }
        bytes.extend(self.destino.relay.as_deref().unwrap_or_default().as_bytes());
        Some(format!("{COMECO}{}", data_encoding::BASE64URL_NOPAD.encode(&bytes)))
    }

    /// Lê o texto da câmera ou o que foi colado (com o que veio em volta: espaço, aspas, uma frase).
    pub fn ler(texto: &str) -> Option<Convite> {
        let inicio = texto.find(COMECO)? + COMECO.len();
        let codigo: String = texto[inicio..].chars().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).collect();
        let bytes = data_encoding::BASE64URL_NOPAD.decode(codigo.as_bytes()).ok()?;
        let mut resto = bytes.as_slice();
        let mut tirar = |n: usize| -> Option<&[u8]> {
            let (frente, sobra) = resto.split_at_checked(n)?;
            resto = sobra;
            Some(frente)
        };
        if tirar(1)? != [FORMATO] {
            return None;
        }
        let id: Id = tirar(32)?.try_into().ok()?;
        PublicKey::from_bytes(&id).ok()?;
        let segredo = tirar(SEGREDO)?.try_into().ok()?;
        let quantos = usize::from(tirar(1)?[0]);
        let mut diretos = Vec::new();
        for _ in 0..quantos {
            let ip: [u8; 4] = tirar(4)?.try_into().ok()?;
            let porta: [u8; 2] = tirar(2)?.try_into().ok()?;
            diretos.push(SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::from(ip), u16::from_be_bytes(porta))));
        }
        let relay = std::str::from_utf8(resto).ok()?;
        let relay = (!relay.is_empty()).then(|| relay.to_string());
        if relay.as_deref().is_some_and(|r| r.parse::<RelayUrl>().is_err()) {
            return None;
        }
        Some(Convite { destino: Destino { id: crate::id_em_texto(&id), relay, diretos }, segredo })
    }

    pub fn segredo_em_texto(&self) -> String {
        data_encoding::BASE64URL_NOPAD.encode(&self.segredo)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn exemplo() -> Convite {
        Convite {
            destino: Destino {
                id: crate::id_em_texto(&crate::id_da_chave(&crate::nova_chave())),
                relay: Some("https://sae1-1.relay.n0.iroh.link./".into()),
                diretos: vec!["192.168.0.12:51234".parse().unwrap(), "[2804:14d::1]:51235".parse().unwrap()],
            },
            segredo: [7; SEGREDO],
        }
    }

    #[test]
    fn o_convite_vai_e_volta_pelo_texto() {
        let convite = exemplo();
        let texto = convite.texto().unwrap();
        assert!(texto.starts_with("vitral:"));
        assert!(texto.len() < 180, "cabe num QR code fácil de ler: {}", texto.len());
        let lido = Convite::ler(&texto).unwrap();
        assert_eq!(lido.destino.id, convite.destino.id);
        assert_eq!(lido.destino.relay, convite.destino.relay);
        assert_eq!(lido.segredo, convite.segredo);
        // Só os endereços IPv4: os outros o celular descobre depois de conectado.
        assert_eq!(lido.destino.diretos, vec!["192.168.0.12:51234".parse().unwrap()]);
    }

    #[test]
    fn le_o_convite_no_meio_do_que_foi_colado() {
        let texto = exemplo().texto().unwrap();
        assert_eq!(Convite::ler(&format!("  \"{texto}\"\n")), Convite::ler(&texto));
        assert_eq!(Convite::ler(&format!("abra com {texto} no celular")), Convite::ler(&texto));
    }

    #[test]
    fn recusa_o_que_nao_e_convite() {
        assert_eq!(Convite::ler(""), None);
        assert_eq!(Convite::ler("https://exemplo.com"), None);
        assert_eq!(Convite::ler("vitral:"), None);
        assert_eq!(Convite::ler("vitral:AAAA"), None);
        let texto = exemplo().texto().unwrap();
        assert_eq!(Convite::ler(&texto[..60]), None, "cortado no meio");
        // Um formato que esta versão não conhece.
        let mut bytes = data_encoding::BASE64URL_NOPAD.decode(&texto.as_bytes()[7..]).unwrap();
        bytes[0] = 9;
        assert_eq!(Convite::ler(&format!("vitral:{}", data_encoding::BASE64URL_NOPAD.encode(&bytes))), None);
    }

    #[test]
    fn sem_relay_e_sem_rede_o_convite_ainda_diz_quem_e() {
        let mut convite = exemplo();
        convite.destino.relay = None;
        convite.destino.diretos.clear();
        let lido = Convite::ler(&convite.texto().unwrap()).unwrap();
        assert_eq!(lido.destino, convite.destino);
        assert!(lido.destino.endereco().unwrap().is_empty());
    }
}
