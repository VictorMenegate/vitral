//! O que o celular diz ao computador: os recados do canal principal (`DoCelular`), as ações da
//! pessoa (`Acao`) e os pedidos avulsos (`Pergunta`), com o que cada arquivo precisa na ida e na
//! volta. Nada daqui vem com um caminho do computador que valha: o celular aponta conversas, itens e
//! números, e o anexo pelo nome que recebeu ao subir.

use std::{
    io,
    path::{Component, Path, PathBuf},
};

use serde::Deserialize;

use crate::modelo::novo_id;

/// A pasta, dentro da dos anexos, dos arquivos que não são imagem: cada um na sua, com o nome dele.
const DO_CELULAR: &str = "do-celular";

/// O maior arquivo de imagem que vai ao celular como está no disco.
const MAIOR_CRUA: u64 = 8 * 1024 * 1024;

/// O maior arquivo de imagem que se abre aqui para reduzir.
const MAIOR_A_REDUZIR: u64 = 64 * 1024 * 1024;

#[derive(Debug, PartialEq, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum DoCelular {
    /// O app foi para a frente ou saiu dela (o serviço das notificações segue conectado).
    Tela { acesa: bool },
    Abrir { chat: String },
    Fechar,
    /// As mensagens anteriores da conversa aberta.
    Antes,
    Lido { chat: String },
    /// Algo que a pessoa fez. `n` é dela no celular: o mesmo número de novo é a mesma ação.
    Acao {
        n: String,
        #[serde(default)]
        chat: String,
        #[serde(flatten)]
        acao: Acao,
    },
    /// De uma versão mais nova do app.
    #[serde(other)]
    Desconhecido,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(tag = "a", rename_all = "snake_case")]
pub enum Acao {
    Nova {
        #[serde(default)]
        pasta: Option<PathBuf>,
        #[serde(default)]
        modelo: Option<String>,
        texto: String,
        #[serde(default)]
        anexos: Vec<String>,
    },
    Mandar {
        texto: String,
        #[serde(default)]
        anexos: Vec<String>,
        #[serde(default)]
        depois: bool,
    },
    Parar,
    Permitir {
        pedido: String,
        #[serde(default)]
        sempre: bool,
        /// O modo em que o plano aprovado segue.
        #[serde(default)]
        modo: Option<String>,
    },
    Negar {
        pedido: String,
        #[serde(default)]
        texto: Option<String>,
    },
    Pergunta {
        pedido: String,
        respostas: Vec<(String, String)>,
    },
    Retomar,
    Tentar,
    Continuar,
    Renomear {
        titulo: String,
    },
    Fixar,
    Arquivar,
    NaoLida,
    Modo {
        valor: String,
    },
    Modelo {
        valor: String,
    },
    Esforco {
        valor: String,
    },
    /// A mensagem da fila vai pelo lugar e pelo texto: se a fila andou, não é mais aquela.
    TirarDaFila {
        i: usize,
        texto: String,
    },
    DaFilaAgora {
        i: usize,
        texto: String,
    },
}

/// Um pedido num canal próprio, com uma resposta só.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(tag = "q", rename_all = "snake_case")]
pub enum Pergunta {
    /// A imagem `n` do item `i`, com o lado maior de até `lado`.
    Imagem { chat: String, i: usize, n: usize, lado: u32 },
    /// Um arquivo que vai na próxima mensagem; o conteúdo vem no corpo do pedido.
    Subir { nome: String },
    Passos { chat: String, de: usize, ate: usize },
    Passo { chat: String, i: usize },
    /// Os modelos, os modos e os esforços da conversa.
    Opcoes { chat: String },
    /// As pastas e os modelos de uma conversa nova.
    Nova,
    Busca {
        #[serde(default)]
        texto: String,
        #[serde(default)]
        arquivadas: bool,
    },
}

/// O número da ação num recado que esta versão não entendeu, para responder que não a conhece.
pub fn numero_da_acao(json: &[u8]) -> Option<String> {
    #[derive(Deserialize)]
    struct SoNumero {
        t: String,
        n: String,
    }
    serde_json::from_slice::<SoNumero>(json).ok().filter(|r| r.t == "acao").map(|r| r.n)
}

// ---------- os arquivos ----------

/// O tipo de uma imagem pelo começo do arquivo: o nome que o celular dá não conta.
fn extensao_da_imagem(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [0xff, 0xd8, 0xff, ..] => Some("jpg"),
        [b'G', b'I', b'F', b'8', ..] => Some("gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("webp"),
        _ => None,
    }
}

/// O nome de um arquivo do celular como ele pode ficar no disco daqui: sem pasta, sem o que o
/// Windows recusa e sem ponto na frente.
fn nome_limpo(nome: &str) -> String {
    let nome: String = nome
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .chars()
        .map(|c| if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') { '_' } else { c })
        .collect();
    let nome = nome.trim_matches(['.', ' ']);
    // Comprido demais: o começo e o fim, que tem a extensão.
    let letras: Vec<char> = nome.chars().collect();
    let nome = if letras.len() > 80 { letras[..60].iter().chain(&letras[letras.len() - 20..]).collect() } else { nome.to_string() };
    if nome.is_empty() { "arquivo".to_string() } else { nome }
}

/// Guarda na pasta dos anexos o que o celular mandou e devolve o nome por que a mensagem o chama. A
/// imagem fica como a colada na caixa (`colado-`), que a limpeza de órfãos já conhece.
pub fn guardar_anexo(pasta: &Path, nome: &str, corpo: &[u8]) -> io::Result<String> {
    if corpo.is_empty() {
        return Err(io::Error::other(crate::tr!("O arquivo chegou vazio.").to_string()));
    }
    let nome = match extensao_da_imagem(corpo) {
        Some(extensao) => format!("colado-{}.{extensao}", novo_id()),
        None => format!("{DO_CELULAR}/{}/{}", novo_id(), nome_limpo(nome)),
    };
    let caminho = pasta.join(&nome);
    if let Some(dela) = caminho.parent() {
        std::fs::create_dir_all(dela)?;
    }
    std::fs::write(&caminho, corpo)?;
    Ok(nome)
}

/// O nome é um dos que `guardar_anexo` devolve? Nenhum outro caminho entra numa mensagem.
pub fn nome_de_anexo(nome: &str) -> bool {
    let partes: Vec<Component> = Path::new(nome).components().collect();
    let normais = partes.iter().all(|p| matches!(p, Component::Normal(_)));
    match partes.as_slice() {
        [Component::Normal(so)] => normais && so.to_str().is_some_and(crate::limpeza_anexos::nome_de_colado),
        [Component::Normal(pasta), _, _] => normais && *pasta == DO_CELULAR && !nome.contains('\\'),
        _ => false,
    }
}

/// A imagem para a tela do celular: reduzida ao lado pedido. A que não se abre aqui vai como está,
/// que o Android pode abrir; o que nem começa como uma imagem não vai.
pub fn imagem_para_o_celular(caminho: &Path, lado: u32) -> Result<Vec<u8>, String> {
    let sumiu = |_| crate::tr!("Essa imagem não está mais no computador.").to_string();
    let grande = || crate::tr!("A imagem é grande demais para o celular.").to_string();
    let tamanho = std::fs::metadata(caminho).map_err(sumiu)?.len();
    if tamanho > MAIOR_A_REDUZIR {
        return Err(grande());
    }
    let bytes = std::fs::read(caminho).map_err(sumiu)?;
    if extensao_da_imagem(&bytes).is_none() {
        return Err(crate::tr!("O arquivo não é uma imagem").to_string());
    }
    match reduzir(&bytes, lado) {
        // A foto deitada (EXIF) vai sempre pela daqui, que já está de pé: o Android não a viraria.
        Some((menor, virada)) if virada || menor.len() < bytes.len() => Ok(menor),
        _ if tamanho <= MAIOR_CRUA => Ok(bytes),
        Some((menor, _)) => Ok(menor),
        None => Err(grande()),
    }
}

/// A imagem com o lado maior de até `lado`, num arquivo leve, e se ela estava deitada no original.
fn reduzir(bytes: &[u8], lado: u32) -> Option<(Vec<u8>, bool)> {
    let mut imagem = crate::imagens_recebidas::abrir(bytes, 256 * 1024 * 1024).ok()?;
    let virada = crate::ui::imagens::deitada(bytes);
    if imagem.width().max(imagem.height()) > lado {
        // A miniatura por média de áreas: rápida, e boa para quem só diminui.
        imagem = imagem.thumbnail(lado, lado);
    }
    Some((crate::imagens_recebidas::codificar(&imagem)?.bytes, virada))
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn ler(recado: serde_json::Value) -> Result<DoCelular, String> {
        serde_json::from_slice(recado.to_string().as_bytes()).map_err(|e| e.to_string())
    }

    /// O que o app do celular escreve (`Recados.kt`) é o que aqui se lê.
    #[test]
    fn le_os_recados_do_celular() {
        assert_eq!(ler(json!({ "t": "tela", "acesa": false })), Ok(DoCelular::Tela { acesa: false }));
        assert_eq!(ler(json!({ "t": "fechar" })), Ok(DoCelular::Fechar));
        assert_eq!(
            ler(json!({ "t": "acao", "n": "7", "chat": "c1", "a": "mandar", "texto": "Oi", "anexos": ["colado-ab.png"] })),
            Ok(DoCelular::Acao { n: "7".into(), chat: "c1".into(), acao: Acao::Mandar { texto: "Oi".into(), anexos: vec!["colado-ab.png".into()], depois: false } })
        );
        assert_eq!(ler(json!({ "t": "acao", "n": "8", "chat": "c1", "a": "parar" })), Ok(DoCelular::Acao { n: "8".into(), chat: "c1".into(), acao: Acao::Parar }));
        assert_eq!(
            ler(json!({ "t": "acao", "n": "9", "chat": "c1", "a": "pergunta", "pedido": "p", "respostas": [["Qual cor?", "Azul"]] })),
            Ok(DoCelular::Acao { n: "9".into(), chat: "c1".into(), acao: Acao::Pergunta { pedido: "p".into(), respostas: vec![("Qual cor?".into(), "Azul".into())] } })
        );
        assert_eq!(
            ler(json!({ "t": "acao", "n": "10", "a": "nova", "texto": "Oi" })),
            Ok(DoCelular::Acao { n: "10".into(), chat: String::new(), acao: Acao::Nova { pasta: None, modelo: None, texto: "Oi".into(), anexos: Vec::new() } })
        );
    }

    /// O app mais novo que o computador: o recado que não se conhece passa em branco, e a ação que
    /// não se conhece ainda tem o número para receber um "não sei fazer isso".
    #[test]
    fn o_que_vem_de_uma_versao_mais_nova_nao_se_perde_calado() {
        assert_eq!(ler(json!({ "t": "danca", "passo": 3 })), Ok(DoCelular::Desconhecido));
        let nova = json!({ "t": "acao", "n": "11", "chat": "c1", "a": "traduzir" });
        assert!(ler(nova.clone()).is_err());
        assert_eq!(numero_da_acao(nova.to_string().as_bytes()).as_deref(), Some("11"));
        assert_eq!(numero_da_acao(b"{\"t\":\"tela\",\"n\":\"1\"}"), None);
        assert_eq!(numero_da_acao(b"lixo"), None);
    }

    #[test]
    fn so_o_nome_que_a_subida_deu_vira_anexo() {
        assert!(nome_de_anexo("colado-a1b2c3.png"));
        assert!(nome_de_anexo("do-celular/a1b2c3/Orçamento final.pdf"));
        for ruim in ["", "/etc/passwd", "../estado.json", "do-celular/../../x", "do-celular/a/../b", "outra/a/b.pdf", "do-celular/a", "nota.txt", "do-celular/a/b\\c"] {
            assert!(!nome_de_anexo(ruim), "{ruim}");
        }
    }

    #[test]
    fn o_arquivo_do_celular_fica_com_o_nome_dele_e_a_imagem_como_colada() {
        let pasta = std::env::temp_dir().join(format!("vitral-anexos-{}", novo_id()));
        let pdf = guardar_anexo(&pasta, "../../pasta/Nota: maio?.pdf", b"%PDF-1.7").unwrap();
        assert!(pdf.starts_with("do-celular/") && pdf.ends_with("/Nota_ maio_.pdf"), "{pdf}");
        assert!(nome_de_anexo(&pdf) && pasta.join(&pdf).is_file());
        // O nome diz .txt, o conteúdo é um PNG: vale o conteúdo.
        let png = guardar_anexo(&pasta, "foto.txt", &[0x89, b'P', b'N', b'G', 0, 0]).unwrap();
        assert!(png.starts_with("colado-") && png.ends_with(".png") && nome_de_anexo(&png), "{png}");
        assert!(guardar_anexo(&pasta, "vazio.txt", b"").is_err());
        std::fs::remove_dir_all(pasta).unwrap();
    }

    #[test]
    fn o_nome_limpo_cabe_em_qualquer_disco() {
        assert_eq!(nome_limpo("C:\\Users\\x\\foto.jpg"), "foto.jpg");
        assert_eq!(nome_limpo("..."), "arquivo");
        assert_eq!(nome_limpo(""), "arquivo");
        let longo = nome_limpo(&format!("{}.pdf", "á".repeat(300)));
        assert_eq!((longo.chars().count(), longo.ends_with(".pdf")), (80, true));
    }

    fn png(largura: u32, altura: u32, alfa: u8) -> Vec<u8> {
        let imagem = image::RgbaImage::from_fn(largura, altura, |x, y| image::Rgba([(x * 7 % 251) as u8, (y * 13 % 241) as u8, ((x ^ y) % 256) as u8, alfa]));
        let mut saida = io::Cursor::new(Vec::new());
        imagem.write_to(&mut saida, image::ImageFormat::Png).unwrap();
        saida.into_inner()
    }

    #[test]
    fn a_imagem_grande_vai_menor_e_a_transparente_continua_transparente() {
        let (menor, _) = reduzir(&png(1600, 800, 255), 400).unwrap();
        assert_eq!(extensao_da_imagem(&menor), Some("jpg"));
        let lida = image::load_from_memory(&menor).unwrap();
        assert_eq!((lida.width(), lida.height()), (400, 200));
        assert_eq!(extensao_da_imagem(&reduzir(&png(300, 300, 90), 100).unwrap().0), Some("png"));
        assert!(reduzir(b"isto nao e imagem", 100).is_none());
    }

    #[test]
    fn a_imagem_que_nao_se_abre_aqui_vai_como_esta() {
        let pasta = std::env::temp_dir().join(format!("vitral-imagem-{}", novo_id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let arquivo = pasta.join("a.webp");
        std::fs::write(&arquivo, b"RIFF0000WEBPqualquer").unwrap();
        assert_eq!(imagem_para_o_celular(&arquivo, 400).unwrap(), b"RIFF0000WEBPqualquer");
        assert!(imagem_para_o_celular(&pasta.join("sumiu.png"), 400).is_err());
        // O nome diz que é imagem, e o conteúdo não: não sai daqui.
        let segredo = pasta.join("segredo.png");
        std::fs::write(&segredo, b"senha=123").unwrap();
        assert!(imagem_para_o_celular(&segredo, 400).is_err());
        std::fs::remove_dir_all(pasta).unwrap();
    }
}
