//! Os quadros do canal principal: o tamanho (4 bytes, com o bit mais alto dizendo se vai comprimido)
//! e o conteúdo. Uma conversa é texto e comprime umas cinco vezes, o que no 4G e no relay faz
//! diferença; o quadro pequeno vai como está.

use std::io::{self, Read as _, Write as _};

use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};

/// O maior quadro, já descomprimido. Um tamanho maior que isso é defeito ou má-fé: a conexão cai.
pub const TETO: usize = 16 * 1024 * 1024;

const COMPRIMIDO: u32 = 1 << 31;

/// Daqui para baixo, comprimir não paga.
const PEQUENO: usize = 512;

/// O quadro pronto para ir: o cabeçalho e o conteúdo.
pub fn montar(conteudo: &[u8]) -> io::Result<Vec<u8>> {
    if conteudo.len() > TETO {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "quadro grande demais"));
    }
    let comprimido = (conteudo.len() > PEQUENO)
        .then(|| {
            let mut saida = flate2::write::DeflateEncoder::new(Vec::with_capacity(conteudo.len() / 3), flate2::Compression::fast());
            saida.write_all(conteudo)?;
            saida.finish()
        })
        .transpose()?
        .filter(|c| c.len() < conteudo.len());
    let (corpo, marca) = match &comprimido {
        Some(c) => (c.as_slice(), COMPRIMIDO),
        None => (conteudo, 0),
    };
    let mut quadro = Vec::with_capacity(corpo.len() + 4);
    quadro.extend((corpo.len() as u32 | marca).to_be_bytes());
    quadro.extend(corpo);
    Ok(quadro)
}

pub async fn escrever(saida: &mut (impl AsyncWrite + Unpin), conteudo: &[u8]) -> io::Result<()> {
    saida.write_all(&montar(conteudo)?).await?;
    saida.flush().await
}

/// O próximo quadro; `None` quando o outro lado acabou direito (entre um quadro e outro). `teto` é o
/// maior que se aceita aqui.
pub async fn ler(entrada: &mut (impl AsyncRead + Unpin), teto: usize) -> io::Result<Option<Vec<u8>>> {
    let mut cabecalho = [0; 4];
    match entrada.read(&mut cabecalho[..1]).await? {
        0 => return Ok(None),
        _ => entrada.read_exact(&mut cabecalho[1..]).await?,
    };
    let cabecalho = u32::from_be_bytes(cabecalho);
    let tamanho = (cabecalho & !COMPRIMIDO) as usize;
    if tamanho > teto {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "quadro grande demais"));
    }
    let mut corpo = vec![0; tamanho];
    entrada.read_exact(&mut corpo).await?;
    if cabecalho & COMPRIMIDO == 0 {
        return Ok(Some(corpo));
    }
    // Lê um a mais que o teto: o que passar dele é recusado sem encher a memória.
    let mut aberto = Vec::new();
    flate2::read::DeflateDecoder::new(corpo.as_slice()).take(teto as u64 + 1).read_to_end(&mut aberto)?;
    if aberto.len() > teto {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "quadro grande demais"));
    }
    Ok(Some(aberto))
}

#[cfg(test)]
mod testes {
    use super::*;

    async fn ida_e_volta(conteudo: &[u8]) -> Vec<u8> {
        let quadro = montar(conteudo).unwrap();
        ler(&mut quadro.as_slice(), TETO).await.unwrap().unwrap()
    }

    #[tokio::test(flavor = "current_thread")]
    async fn o_quadro_vai_e_volta_inteiro() {
        assert_eq!(ida_e_volta(b"").await, b"");
        assert_eq!(ida_e_volta(b"{}").await, b"{}");
        let conversa = "a mesma frase, muitas vezes. ".repeat(4000);
        assert_eq!(ida_e_volta(conversa.as_bytes()).await, conversa.as_bytes());
        assert!(montar(conversa.as_bytes()).unwrap().len() < conversa.len() / 5, "texto comprime");
        // O que não comprime vai como está, sem crescer.
        let ruido: Vec<u8> = (0..4096u32).map(|n| (n.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
        assert_eq!(ida_e_volta(&ruido).await, ruido);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn um_atras_do_outro_e_o_fim() {
        let mut fio = montar(b"um").unwrap();
        fio.extend(montar(b"dois").unwrap());
        let mut fio = fio.as_slice();
        assert_eq!(ler(&mut fio, TETO).await.unwrap().unwrap(), b"um");
        assert_eq!(ler(&mut fio, TETO).await.unwrap().unwrap(), b"dois");
        assert!(ler(&mut fio, TETO).await.unwrap().is_none());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn recusa_o_grande_demais_e_o_cortado() {
        // O tamanho anunciado passa do teto: nem começa a ler.
        assert!(ler(&mut u32::to_be_bytes(5000).as_slice(), 4096).await.is_err());
        // Pequeno no fio e enorme aberto (uma bomba de compressão).
        let bomba = montar(&vec![0; 1024 * 1024]).unwrap();
        assert!(bomba.len() < 8192);
        assert!(ler(&mut bomba.as_slice(), 8192).await.is_err());
        // Cortado no meio do conteúdo e no meio do cabeçalho.
        let quadro = montar(b"inteiro").unwrap();
        assert!(ler(&mut &quadro[..6], TETO).await.is_err());
        assert!(ler(&mut &quadro[..2], TETO).await.is_err());
    }
}
