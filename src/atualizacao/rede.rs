//! HTTP com o ureq (rustls com as raízes embutidas, sem OpenSSL; lê o `HTTPS_PROXY` do ambiente):
//! o manifesto e a assinatura como texto curto, e o pacote direto para o disco, com o tamanho e o
//! SHA-256 conferidos no caminho. Nenhum identificador do PC vai junto, só a versão no User-Agent.

use std::{
    fs,
    io::{Read as _, Write as _},
    path::Path,
    time::Duration,
};

use sha2::{Digest as _, Sha256};

pub struct Rede {
    agente: ureq::Agent,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Resposta {
    /// 304: o mesmo manifesto da última vez (o ETag bateu).
    NaoMudou,
    /// 404: nada publicado ali.
    NaoExiste,
    Dados { bytes: Vec<u8>, etag: Option<String> },
}

#[derive(Debug)]
pub enum Baixar {
    /// Sem conexão, prazo, servidor fora: tenta de novo mais tarde.
    Rede(String),
    /// Veio com outro tamanho ou outra soma que a do manifesto.
    Diferente,
    Disco(std::io::Error),
}

impl Rede {
    /// Conexão em 15 s, e uma leitura parada por mais de 60 s desiste.
    pub fn nova(agente_de_usuario: &str) -> Rede {
        let config = ureq::Agent::config_builder()
            .user_agent(agente_de_usuario)
            .timeout_resolve(Some(Duration::from_secs(15)))
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_per_read(Some(Duration::from_secs(60)))
            .max_redirects(10)
            .build();
        Rede { agente: config.new_agent() }
    }

    /// Um texto curto (manifesto, assinatura), no máximo `limite` bytes. Com `etag`, o servidor
    /// pode responder que não mudou.
    pub fn texto(&self, url: &str, limite: u64, etag: Option<&str>) -> Result<Resposta, String> {
        let mut pedido = self.agente.get(url);
        if let Some(etag) = etag {
            pedido = pedido.header("If-None-Match", etag);
        }
        let mut resposta = match pedido.call() {
            Ok(resposta) => resposta,
            Err(ureq::Error::StatusCode(404)) => return Ok(Resposta::NaoExiste),
            Err(erro) => return Err(erro.to_string()),
        };
        if resposta.status() == 304 {
            return Ok(Resposta::NaoMudou);
        }
        let etag = resposta.headers().get("etag").and_then(|v| v.to_str().ok()).map(str::to_string);
        let bytes = resposta.body_mut().with_config().limit(limite).read_to_vec().map_err(|e| e.to_string())?;
        Ok(Resposta::Dados { bytes, etag })
    }

    /// Baixa `url` para `destino` (criado do zero), calculando o SHA-256 enquanto grava, e confere
    /// tamanho e soma. Mais bytes que `tamanho` param o download na hora. `progresso` recebe os
    /// bytes já gravados.
    pub fn arquivo(&self, url: &str, destino: &Path, tamanho: u64, sha256: &str, progresso: &mut dyn FnMut(u64)) -> Result<(), Baixar> {
        let _ = fs::remove_file(destino);
        self.retomar(url, destino, tamanho, sha256, progresso)
    }

    /// Como o `arquivo`, mas continua o que já está em `destino` (um download que parou no meio):
    /// pede só o que falta (`Range`). Se o servidor mandar tudo de novo, recomeça do zero. Com o
    /// erro de rede, o que já veio fica para a próxima.
    pub fn retomar(&self, url: &str, destino: &Path, tamanho: u64, sha256: &str, progresso: &mut dyn FnMut(u64)) -> Result<(), Baixar> {
        let mut soma = Sha256::new();
        let mut bloco = vec![0u8; 64 * 1024];
        let mut feito = fs::metadata(destino).map_or(0, |m| m.len());
        if feito > tamanho {
            feito = 0;
        }
        if feito > 0 {
            // A soma é do arquivo inteiro: o que já está no disco entra nela primeiro.
            let mut guardado = fs::File::open(destino).map_err(Baixar::Disco)?;
            loop {
                match guardado.read(&mut bloco).map_err(Baixar::Disco)? {
                    0 => break,
                    lidos => soma.update(&bloco[..lidos]),
                }
            }
        }
        if feito < tamanho {
            let mut pedido = self.agente.get(url);
            if feito > 0 {
                pedido = pedido.header("Range", format!("bytes={feito}-"));
            }
            let resposta = pedido.call().map_err(|e| Baixar::Rede(e.to_string()))?;
            if feito > 0 && resposta.status() != 206 {
                (feito, soma) = (0, Sha256::new());
            }
            let anunciado = resposta.headers().get("content-length").and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
            if anunciado.is_some_and(|n| n != tamanho - feito) {
                return Err(Baixar::Diferente);
            }
            let mut leitor = resposta.into_body().into_reader().take(tamanho - feito + 1);
            let mut saida = if feito > 0 {
                fs::OpenOptions::new().append(true).open(destino).map_err(Baixar::Disco)?
            } else {
                fs::File::create(destino).map_err(Baixar::Disco)?
            };
            progresso(feito);
            loop {
                let lidos = match leitor.read(&mut bloco) {
                    Ok(0) => break,
                    Ok(lidos) => lidos,
                    Err(erro) if erro.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(erro) => return Err(Baixar::Rede(erro.to_string())),
                };
                feito += lidos as u64;
                if feito > tamanho {
                    return Err(Baixar::Diferente);
                }
                soma.update(&bloco[..lidos]);
                saida.write_all(&bloco[..lidos]).map_err(Baixar::Disco)?;
                progresso(feito);
            }
            saida.sync_all().map_err(Baixar::Disco)?;
            // A ligação que fecha antes da hora nem sempre vem como erro de leitura.
            if feito < tamanho {
                return Err(Baixar::Rede("a ligação caiu no meio".into()));
            }
        }
        if hexa(&soma.finalize()) != sha256 {
            return Err(Baixar::Diferente);
        }
        Ok(())
    }
}

/// Confere um arquivo já baixado (de uma abertura anterior que caiu antes de instalar).
pub fn confere(caminho: &Path, tamanho: u64, sha256: &str) -> bool {
    let Ok(mut arquivo) = fs::File::open(caminho) else { return false };
    if arquivo.metadata().map(|m| m.len()).ok() != Some(tamanho) {
        return false;
    }
    let mut soma = Sha256::new();
    let mut bloco = vec![0u8; 64 * 1024];
    loop {
        match arquivo.read(&mut bloco) {
            Ok(0) => break,
            Ok(lidos) => soma.update(&bloco[..lidos]),
            Err(_) => return false,
        }
    }
    hexa(&soma.finalize()) == sha256
}

fn hexa(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn hexa_e_conferencia_de_arquivo() {
        assert_eq!(hexa(&Sha256::digest(b"")), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        let pasta = crate::atualizacao::pacote::testes::pasta_de_teste("confere");
        let caminho = pasta.join("a");
        fs::write(&caminho, b"").unwrap();
        assert!(confere(&caminho, 0, "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"));
        assert!(!confere(&caminho, 1, "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"));
        assert!(!confere(&pasta.join("nao-existe"), 0, ""));
        fs::remove_dir_all(&pasta).unwrap();
    }

    /// Um servidor que corta a resposta: cada ligação manda só o pedaço seguinte do arquivo. Com
    /// `aceita_range` em falso, ele ignora o `Range` e manda tudo do começo.
    fn servidor_que_corta(dados: Vec<u8>, pedaco: usize, aceita_range: bool) -> (String, std::sync::mpsc::Receiver<String>) {
        use std::io::{BufRead as _, BufReader};
        let ouvinte = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/modelo", ouvinte.local_addr().unwrap());
        let (manda, recebe) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for ligacao in ouvinte.incoming() {
                let Ok(mut ligacao) = ligacao else { break };
                let mut range = String::new();
                for linha in BufReader::new(ligacao.try_clone().unwrap()).lines() {
                    let linha = linha.unwrap_or_default();
                    if linha.is_empty() {
                        break;
                    }
                    if let Some(valor) = linha.to_ascii_lowercase().strip_prefix("range: ") {
                        range = valor.to_string();
                    }
                }
                let de: usize = range.strip_prefix("bytes=").and_then(|r| r.trim_end_matches('-').parse().ok()).filter(|_| aceita_range).unwrap_or(0);
                let estado = if de > 0 { "206 Partial Content" } else { "200 OK" };
                let resto = &dados[de..];
                let _ = write!(ligacao, "HTTP/1.1 {estado}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", resto.len());
                let _ = ligacao.write_all(&resto[..resto.len().min(pedaco)]);
                if manda.send(range).is_err() {
                    break;
                }
            }
        });
        (url, recebe)
    }

    #[test]
    fn o_download_que_caiu_continua_de_onde_parou() {
        let dados: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let soma = hexa(&Sha256::digest(&dados));
        let pasta = crate::atualizacao::pacote::testes::pasta_de_teste("retomar");
        let destino = pasta.join("modelo");
        let rede = Rede::nova("Vitral/teste");
        let (url, pedidos) = servidor_que_corta(dados.clone(), 120_000, true);
        assert!(matches!(rede.retomar(&url, &destino, 200_000, &soma, &mut |_| {}), Err(Baixar::Rede(_))));
        let parcial = fs::metadata(&destino).unwrap().len();
        assert!(parcial > 0 && parcial <= 120_000, "{parcial}");
        let mut andamento = Vec::new();
        rede.retomar(&url, &destino, 200_000, &soma, &mut |n| andamento.push(n)).unwrap();
        // Continua do ponto, e não do zero: o primeiro número já é o que estava no disco.
        assert_eq!((andamento[0], *andamento.last().unwrap()), (parcial, 200_000));
        assert_eq!(fs::read(&destino).unwrap(), dados);
        assert_eq!(pedidos.try_iter().collect::<Vec<_>>(), ["".to_string(), format!("bytes={parcial}-")]);
        // Já inteiro no disco: confere sem pedir nada.
        rede.retomar(&url, &destino, 200_000, &soma, &mut |_| {}).unwrap();
        assert!(pedidos.try_recv().is_err());
        // Com a soma errada, é outro arquivo.
        assert!(matches!(rede.retomar(&url, &destino, 200_000, "00", &mut |_| {}), Err(Baixar::Diferente)));
        fs::remove_dir_all(&pasta).unwrap();
    }

    #[test]
    fn servidor_sem_range_recomeca_do_zero() {
        let dados: Vec<u8> = (0..50_000u32).map(|i| (i % 13) as u8).collect();
        let soma = hexa(&Sha256::digest(&dados));
        let pasta = crate::atualizacao::pacote::testes::pasta_de_teste("sem-range");
        let destino = pasta.join("modelo");
        fs::write(&destino, vec![9u8; 20_000]).unwrap();
        let (url, _pedidos) = servidor_que_corta(dados.clone(), usize::MAX, false);
        Rede::nova("Vitral/teste").retomar(&url, &destino, 50_000, &soma, &mut |_| {}).unwrap();
        assert_eq!(fs::read(&destino).unwrap(), dados);
        fs::remove_dir_all(&pasta).unwrap();
    }

    /// HTTPS de verdade (rustls com as raízes embutidas e o ring): `cargo test -- --ignored
    /// https_de_verdade`, com `VITRAL_TESTE_URL=<endereço>` para outro (o manifesto do GitHub, por
    /// exemplo). Fica fora da suíte: depende da rede.
    #[test]
    #[ignore]
    fn https_de_verdade() {
        let url = std::env::var("VITRAL_TESTE_URL").unwrap_or_else(|_| "https://index.crates.io/config.json".into());
        let rede = Rede::nova("Vitral/teste");
        match rede.texto(&url, 64 * 1024, None).unwrap() {
            Resposta::Dados { bytes, .. } => assert!(!bytes.is_empty()),
            outra => panic!("{url}: {outra:?}"),
        }
    }
}
