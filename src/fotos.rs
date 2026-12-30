//! As fotos que a IA manda na conversa: as que a resposta aponta em `![legenda](endereço)` e as das
//! interfaces dela (o `Image` do A2UI). O endereço pode ser um arquivo do computador (um caminho ou
//! `file://`), a imagem inteira em `data:` ou um `https://`.
//!
//! O `Image` nasceu só com a internet, e todas as fotos que as IAs mandaram eram arquivos daqui: na
//! conversa ficava um ícone quebrado, e a IA ouvia "mostrei" (dono, 30/12/2026: "a ui que a ia
//! consegue mandar tipo mandar foto dentro do chat nao ta funcionando").
//!
//! Cada foto ganha uma cópia na pasta de imagens do chat (`imagens_recebidas::guardar`, com o nome
//! do conteúdo), e é ela que aparece: o agente costuma gravar a versão nova por cima do mesmo
//! arquivo, e a mensagem de antes mostraria a foto de depois; e o que ele deixa em `/tmp` some. A
//! conversa guarda só de qual endereço veio cada cópia (`Chat::fotos`); a que não veio não é
//! gravada, e a tela diz por quê (`Falha`).
//!
//! A da internet é um pedido a um site, e o texto da IA pode vir de uma página mal-intencionada: ela
//! segue a mesma licença por site do navegador (`motor/fotos.rs`), também nos redirecionamentos
//! (`Sites`), e sem ela espera o seu clique.

use std::{
    io::Cursor,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use url::Url;

use crate::{
    imagens_recebidas::{self, ImagemRecebida, TETO_POR_IMAGEM},
    navegador::{site_do_endereco, so_do_aparelho},
};

/// A maior foto do computador que se abre. A que passa de `TETO_POR_IMAGEM` ganha uma cópia mais leve.
pub const MAIOR_DO_COMPUTADOR: u64 = 64 * 1024 * 1024;
/// Quantos pixels a cópia mais leve guarda: bem mais do que cabe numa tela.
const PIXELS_DA_LEVE: f64 = 40e6;
/// Quanto uma foto ocupa na memória, aberta: a que passa disso é grande demais.
const TETO_ABERTA: u64 = 512 * 1024 * 1024;
/// Quantos redirecionamentos se seguem até a foto.
const SALTOS: usize = 8;
/// Quanto a foto da internet pode demorar, com os saltos.
const PRAZO: Duration = Duration::from_secs(20);

/// A cópia de uma foto que a IA mandou.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Foto {
    /// Quem a mostra: a resposta (`da_resposta`) ou a interface (`da_interface`).
    pub onde: String,
    /// O endereço como a IA o escreveu.
    pub de: String,
    pub arquivo: PathBuf,
}

/// Uma foto cuja cópia ainda está sendo feita, com as medidas quando já se sabem: a caixa dela espera
/// no lugar, do tamanho certo.
#[derive(Clone, Debug, PartialEq)]
pub struct Vindo {
    pub onde: String,
    pub de: String,
    pub medidas: Option<(u32, u32)>,
}

/// O `onde` da resposta que chegou nesta hora.
pub fn da_resposta(em: u64) -> String {
    format!("resposta:{em}")
}

/// O `onde` da interface de id `superficie`.
pub fn da_interface(superficie: &str) -> String {
    format!("interface:{superficie}")
}

/// De onde uma foto vem, pelo endereço dela.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origem {
    Arquivo(PathBuf),
    /// `data:image/png;base64,…`: a imagem inteira está no endereço.
    Embutida,
    Web { url: String, site: String },
}

/// De que sites as fotos de uma conversa podem vir.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sites {
    /// A conversa roda sem perguntar.
    Todos,
    So(Vec<String>),
}

impl Sites {
    /// O próprio site ou um subdomínio dele: as fotos de "loja.com" costumam morar em "fotos.loja.com".
    pub fn tem(&self, site: &str) -> bool {
        match self {
            Sites::Todos => true,
            Sites::So(sites) => sites.iter().any(|s| site == s || site.strip_suffix(s.as_str()).is_some_and(|antes| antes.ends_with('.'))),
        }
    }
}

/// Por que uma foto não aparece.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Falha {
    NaoExiste,
    NaoEImagem,
    Grande,
    /// O endereço levou a um site que a conversa não liberou.
    OutroSite(String),
    Site(u16),
    Demorou,
    SemResposta,
    /// Um endereço que só existe na rede do próprio aparelho, ou de um tipo que o Vitral não abre.
    ForaDoAlcance,
    Disco(String),
}

impl Falha {
    /// O motivo para a IA, que é quem conserta o endereço.
    pub fn para_a_ia(&self) -> String {
        match self {
            Falha::NaoExiste => "o arquivo não existe neste computador".into(),
            Falha::NaoEImagem => "não é uma imagem que o Vitral abre (PNG, JPEG, GIF, WebP ou SVG), ou o arquivo está quebrado".into(),
            Falha::Grande => format!("é grande demais: o Vitral abre até {} MB da internet e {} MB do computador", TETO_POR_IMAGEM / 1_048_576, MAIOR_DO_COMPUTADOR / 1_048_576),
            Falha::OutroSite(site) => format!("o endereço leva a {site}, que o usuário não liberou nesta conversa: só aparece se ele clicar em \"Mostrar\""),
            Falha::Site(codigo) => format!("o site respondeu {codigo}"),
            Falha::Demorou => "o site demorou demais".into(),
            Falha::SemResposta => "o site não respondeu".into(),
            Falha::ForaDoAlcance => "o endereço não é um arquivo daqui nem uma página https que o Vitral abre".into(),
            Falha::Disco(erro) => format!("não deu para guardar: {erro}"),
        }
    }

    /// O mesmo para quem lê a conversa, em poucas palavras.
    pub fn na_tela(&self) -> gpui_kit::SharedString {
        match self {
            Falha::NaoExiste => tr!("O arquivo não está mais aqui"),
            Falha::NaoEImagem => tr!("O arquivo não é uma imagem"),
            Falha::Grande => tr!("A imagem é grande demais"),
            Falha::OutroSite(site) => tr!("Imagem de {site}", site = site),
            Falha::Site(codigo) => tr!("O site respondeu {codigo}", codigo = codigo),
            Falha::Demorou => tr!("O site demorou demais"),
            Falha::SemResposta => tr!("O site não respondeu"),
            Falha::ForaDoAlcance => tr!("O endereço não abre aqui"),
            Falha::Disco(_) => tr!("Não deu para guardar a imagem"),
        }
    }
}

/// De onde vem a foto deste endereço. O caminho relativo é da pasta do chat (`base`). `None` para o
/// que não é endereço de foto (um texto qualquer, `ftp://`).
pub fn origem(endereco: &str, base: Option<&Path>) -> Option<Origem> {
    let endereco = endereco.trim();
    if endereco.is_empty() {
        return None;
    }
    if endereco.get(..11).is_some_and(|c| c.eq_ignore_ascii_case("data:image/")) {
        return Some(Origem::Embutida);
    }
    if let Some(site) = site_do_endereco(endereco) {
        return Some(Origem::Web { url: endereco.to_string(), site });
    }
    caminho(endereco, base).map(Origem::Arquivo)
}

/// O caminho do computador que um endereço diz: `file://`, `~/`, inteiro ou da pasta do chat, com
/// `%20` e companhia de volta ao que eram. O `?` e o `#` do fim saem, a não ser que o arquivo se
/// chame assim.
pub fn caminho(endereco: &str, base: Option<&Path>) -> Option<PathBuf> {
    let inteiro = um_caminho(endereco, base)?;
    if inteiro.is_file() {
        return Some(inteiro);
    }
    let curto = endereco.split(['#', '?']).next().unwrap_or(endereco);
    if curto.is_empty() || curto == endereco { (!curto.is_empty()).then_some(inteiro) } else { um_caminho(curto, base) }
}

fn um_caminho(texto: &str, base: Option<&Path>) -> Option<PathBuf> {
    if texto.is_empty() || texto.contains("://") && !texto.starts_with("file://") {
        return None;
    }
    let caminho = if let Some(resto) = texto.strip_prefix("file://") {
        let resto = sem_porcentagem(resto.strip_prefix("localhost").unwrap_or(resto));
        // "file:///C:/x": no Windows, sem a barra da frente (como nos links).
        let b = resto.as_bytes();
        let com_unidade = b.len() > 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' && b[3] == b'/';
        PathBuf::from(if com_unidade { resto[1..].to_string() } else { resto })
    } else if let Some(resto) = texto.strip_prefix("~/") {
        dirs::home_dir()?.join(sem_porcentagem(resto))
    } else {
        let bruto = PathBuf::from(sem_porcentagem(texto));
        if bruto.is_absolute() { bruto } else { base?.join(bruto) }
    };
    (!crate::sistema::na_rede(&caminho, base)).then_some(caminho)
}

/// `%20` e companhia de volta ao caractere: o markdown escapa o espaço de um caminho.
fn sem_porcentagem(texto: &str) -> String {
    let mut bytes = Vec::with_capacity(texto.len());
    let mut resto = texto.as_bytes();
    while let Some((primeiro, depois)) = resto.split_first() {
        let par = (*primeiro == b'%').then(|| depois.get(..2)).flatten();
        match par.and_then(|p| u8::from_str_radix(std::str::from_utf8(p).ok()?, 16).ok()) {
            Some(byte) => {
                bytes.push(byte);
                resto = &depois[2..];
            }
            None => {
                bytes.push(*primeiro);
                resto = depois;
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Traz a foto e guarda a cópia dela em `pasta`; a da internet, só dos `sites`. Lê o disco ou a rede:
/// só fora da thread da interface.
pub fn trazer(endereco: &str, origem: &Origem, sites: &Sites, pasta: &Path) -> Result<PathBuf, Falha> {
    match origem {
        Origem::Arquivo(caminho) => do_arquivo(caminho, pasta),
        Origem::Embutida => da_embutida(endereco, pasta),
        Origem::Web { url, .. } => {
            let bytes = baixar(url, sites)?;
            guardar(|| Ok(bytes), pasta)
        }
    }
}

fn do_arquivo(caminho: &Path, pasta: &Path) -> Result<PathBuf, Falha> {
    let dados = std::fs::metadata(caminho).map_err(|_| Falha::NaoExiste)?;
    if !dados.is_file() || dados.len() == 0 {
        return Err(Falha::NaoEImagem);
    }
    if dados.len() > MAIOR_DO_COMPUTADOR {
        return Err(Falha::Grande);
    }
    // O GIF pesado não tem cópia mais leve sem perder os quadros: aparece de onde está.
    if dados.len() > TETO_POR_IMAGEM as u64 && imagens_recebidas::extensao_do_arquivo(caminho) == Some("gif") {
        return Ok(caminho.to_path_buf());
    }
    guardar(|| std::fs::read(caminho).map_err(|e| Falha::Disco(e.to_string())), pasta)
}

/// A imagem escrita inteira no endereço: em base64 (`data:image/png;base64,…`) ou, como se costuma
/// escrever um SVG, com o texto dele depois da vírgula.
pub fn da_embutida(endereco: &str, pasta: &Path) -> Result<PathBuf, Falha> {
    let (tipo, dados) = endereco.trim().split_once(',').ok_or(Falha::NaoEImagem)?;
    if dados.len() > TETO_POR_IMAGEM * 2 {
        return Err(Falha::Grande);
    }
    let texto = sem_porcentagem(dados);
    let em_base64 = tipo.to_ascii_lowercase().ends_with(";base64");
    let bytes = if em_base64 { imagens_recebidas::decodificar(&texto).ok_or(Falha::NaoEImagem)? } else { texto.into_bytes() };
    guardar(|| Ok(bytes), pasta)
}

/// Baixa uma imagem da internet: até 10 MB, em 20 s. O redirecionamento é outro pedido, com o que a IA
/// pôs no endereço, e passa pela mesma licença do primeiro: um site liberado que levasse a qualquer
/// outro a deixaria sem valer nada.
fn baixar(url: &str, sites: &Sites) -> Result<Vec<u8>, Falha> {
    let agente = ureq::Agent::config_builder()
        // Alguns sites recusam quem não se diz navegador.
        .user_agent("Mozilla/5.0 (compatible; Vitral)")
        .max_redirects(0)
        .build()
        .new_agent();
    let falha = |erro: ureq::Error| match erro {
        ureq::Error::StatusCode(codigo) => Falha::Site(codigo),
        ureq::Error::Timeout(_) => Falha::Demorou,
        ureq::Error::BodyExceedsLimit(_) => Falha::Grande,
        _ => Falha::SemResposta,
    };
    let ate = Instant::now() + PRAZO;
    let mut url = Url::parse(url.trim()).map_err(|_| Falha::ForaDoAlcance)?;
    for _ in 0..=SALTOS {
        let site = site_do_endereco(url.as_str()).filter(|site| !so_do_aparelho(site)).ok_or(Falha::ForaDoAlcance)?;
        if !sites.tem(&site) {
            return Err(Falha::OutroSite(site));
        }
        url.set_fragment(None);
        let mut resposta = agente
            .get(url.as_str())
            .config()
            .timeout_global(Some(ate.saturating_duration_since(Instant::now())))
            .build()
            // Sem o AVIF na lista: vários sites o mandariam, e o Vitral não o abre.
            .header("Accept", "image/png,image/jpeg,image/webp,image/gif,image/svg+xml,*/*;q=0.5")
            .call()
            .map_err(falha)?;
        if !resposta.status().is_redirection() {
            return resposta.body_mut().with_config().limit(TETO_POR_IMAGEM as u64).read_to_vec().map_err(falha);
        }
        let para = resposta.headers().get("location").and_then(|para| para.to_str().ok()).ok_or(Falha::SemResposta)?;
        url = url.join(para).map_err(|_| Falha::ForaDoAlcance)?;
    }
    Err(Falha::SemResposta)
}

/// Uma foto aberta por vez: as quarenta de uma resposta, todas juntas, tomavam a memória do
/// computador.
static ABRINDO: Mutex<()> = Mutex::new(());

/// Guarda a imagem que `ler` traz (o arquivo grande só é lido na vez dele).
fn guardar(ler: impl FnOnce() -> Result<Vec<u8>, Falha>, pasta: &Path) -> Result<PathBuf, Falha> {
    let vez = ABRINDO.lock().unwrap_or_else(PoisonError::into_inner);
    let imagem = conferida(ler()?)?;
    drop(vez);
    let caminho = imagens_recebidas::guardar(pasta, &imagem).map_err(|e| Falha::Disco(e.to_string()))?;
    imagens_recebidas::podar(pasta, imagens_recebidas::TETO_POR_CHAT, std::slice::from_ref(&caminho));
    Ok(caminho)
}

/// A imagem como ela fica guardada, depois de aberta de verdade: um arquivo cortado no meio tem o
/// começo certo e não desenha nada, e a IA precisa saber. O que a conversa não mostra direto (BMP,
/// TIFF) vira PNG, e a pesada, uma cópia mais leve.
fn conferida(bytes: Vec<u8>) -> Result<ImagemRecebida, Falha> {
    let leve = bytes.len() <= TETO_POR_IMAGEM;
    if e_svg(&bytes) {
        return if leve { Ok(ImagemRecebida { extensao: "svg", bytes }) } else { Err(Falha::Grande) };
    }
    // O arquivo malfeito pode derrubar quem o abre: ele cai aqui dentro, e não a conversa.
    let mut aberta = match catch_unwind(AssertUnwindSafe(|| imagens_recebidas::abrir(&bytes, TETO_ABERTA))) {
        Ok(Ok(aberta)) => aberta,
        Ok(Err(image::ImageError::Limits(_))) => return Err(Falha::Grande),
        _ => return Err(Falha::NaoEImagem),
    };
    match imagens_recebidas::extensao_do_conteudo(&bytes) {
        Some(extensao) if leve => return Ok(ImagemRecebida { extensao, bytes }),
        None if leve => {
            let mut png = Vec::new();
            aberta.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).map_err(|_| Falha::NaoEImagem)?;
            return Ok(ImagemRecebida { extensao: "png", bytes: png });
        }
        _ => drop(bytes),
    }
    let escala = (PIXELS_DA_LEVE / (f64::from(aberta.width()) * f64::from(aberta.height()))).sqrt();
    if escala < 1. {
        let lado = |lado: u32| ((f64::from(lado) * escala) as u32).max(1);
        aberta = aberta.thumbnail_exact(lado(aberta.width()), lado(aberta.height()));
    }
    imagens_recebidas::codificar(&aberta).ok_or(Falha::NaoEImagem)
}

/// O SVG é texto: começa pela marca dele, depois do cabeçalho do XML e dos comentários.
pub fn e_svg(bytes: &[u8]) -> bool {
    let comeco = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]);
    let comeco = comeco.trim_start_matches('\u{feff}').trim_start();
    comeco.starts_with('<') && comeco.contains("<svg")
}

/// Os endereços das imagens de um texto em markdown (`![legenda](endereço)`), na ordem e sem
/// repetir, fora do que está em código.
pub fn do_texto(texto: &str) -> Vec<String> {
    let mut achados: Vec<String> = Vec::new();
    if !texto.contains("![") {
        return achados;
    }
    let mut cerca: Option<&str> = None;
    for linha in texto.lines() {
        let aparada = linha.trim_start();
        let marca = ["```", "~~~"].into_iter().find(|m| aparada.starts_with(m));
        match (cerca, marca) {
            (None, Some(m)) => cerca = Some(m),
            (Some(aberta), Some(m)) if aberta == m => cerca = None,
            _ => {}
        }
        if cerca.is_some() || marca.is_some() {
            continue;
        }
        let mut antes = 0;
        let mut resto = linha;
        while let Some(abre) = resto.find("![") {
            antes += resto[..abre].matches('`').count();
            resto = &resto[abre + 2..];
            let Some((alvo, depois)) = alvo_da_imagem(resto) else { continue };
            // Entre crases (um número ímpar delas antes), é código.
            if antes % 2 == 0 && !achados.iter().any(|a| a == alvo.1) {
                achados.push(alvo.1.to_string());
            }
            resto = depois;
        }
    }
    achados
}

/// O texto alternativo e o endereço de uma imagem do markdown, a partir do que vem depois do `![`,
/// e o que sobra da linha. O título (entre aspas, depois do endereço) sai; o espaço de um caminho
/// fica, com ou sem o `<` e o `>` que o markdown pede.
pub fn alvo_da_imagem(depois: &str) -> Option<((&str, &str), &str)> {
    let (alt, resto) = depois.split_once("](")?;
    let aparado = resto.trim_start();
    if let Some(entre) = aparado.strip_prefix('<') {
        let (alvo, resto) = entre.split_once('>')?;
        let (_, resto) = resto.split_once(')')?;
        return Some(((alt.trim(), alvo.trim()), resto));
    }
    // Um par de parênteses dentro do endereço ("foto_(1).jpg") é dele.
    let mut fundo = 0usize;
    let fim = resto.char_indices().find_map(|(i, c)| match c {
        '(' => {
            fundo += 1;
            None
        }
        ')' if fundo == 0 => Some(i),
        ')' => {
            fundo -= 1;
            None
        }
        _ => None,
    })?;
    Some(((alt.trim(), sem_titulo(resto[..fim].trim())), &resto[fim + 1..]))
}

fn sem_titulo(alvo: &str) -> &str {
    let titulo = alvo.char_indices().zip(alvo.chars().skip(1)).find(|((_, c), depois)| c.is_whitespace() && matches!(depois, '"' | '\''));
    titulo.map_or(alvo, |((i, _), _)| alvo[..i].trim_end())
}

/// Troca as imagens escritas inteiras nas mensagens de uma interface (`data:`) pelo arquivo em que
/// elas ficaram: a conversa não guarda base64.
pub fn sem_embutidas(valor: &mut serde_json::Value, guardar: &mut dyn FnMut(&str) -> Option<PathBuf>) {
    match valor {
        serde_json::Value::String(texto) if origem(texto, None) == Some(Origem::Embutida) => {
            if let Some(caminho) = guardar(texto) {
                *texto = caminho.to_string_lossy().into_owned();
            }
        }
        serde_json::Value::Array(lista) => lista.iter_mut().for_each(|v| sem_embutidas(v, guardar)),
        serde_json::Value::Object(campos) => campos.values_mut().for_each(|v| sem_embutidas(v, guardar)),
        _ => {}
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pasta() -> PathBuf {
        let pasta = std::env::temp_dir().join(format!("vitral-fotos-{}", crate::modelo::novo_id()));
        std::fs::create_dir_all(&pasta).unwrap();
        pasta
    }

    #[test]
    fn o_endereco_diz_de_onde_a_foto_vem() {
        let base = pasta();
        std::fs::write(base.join("print 1.png"), b"x").unwrap();
        std::fs::write(base.join("a#b.png"), b"x").unwrap();
        let arquivo = |p: &str| Some(Origem::Arquivo(base.join(p)));
        let raiz = base.to_string_lossy().replace('\\', "/");
        let com_barra = if raiz.starts_with('/') { raiz.clone() } else { format!("/{raiz}") };
        assert_eq!(origem(&format!("file://{com_barra}/print%201.png"), None), arquivo("print 1.png"));
        assert_eq!(origem("print%201.png", Some(&base)), arquivo("print 1.png"));
        assert_eq!(origem(&format!("{raiz}/print 1.png"), None), arquivo("print 1.png"));
        // O "#" e o "?" do fim saem, a não ser que o arquivo se chame assim.
        assert_eq!(origem("a#b.png", Some(&base)), arquivo("a#b.png"));
        assert_eq!(origem("print%201.png?v=2", Some(&base)), arquivo("print 1.png"));
        // O que não existe também diz de onde viria (a falha é que conta isso).
        assert_eq!(origem("sumiu.png", Some(&base)), arquivo("sumiu.png"));
        assert_eq!(origem("sumiu.png", None), None);
        assert_eq!(origem("https://Loja.com/a.jpg?x=1", None), Some(Origem::Web { url: "https://Loja.com/a.jpg?x=1".into(), site: "loja.com".into() }));
        assert_eq!(origem("data:image/png;base64,AAAA", None), Some(Origem::Embutida));
        assert_eq!(origem("ftp://x/a.png", Some(&base)), None);
        assert_eq!(origem("  ", Some(&base)), None);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_foto_do_computador_vira_uma_copia_que_nao_muda() {
        let (base, copias) = (pasta(), pasta());
        let caminho = base.join("tela.png");
        let gravar = |cor: u8| image::RgbaImage::from_pixel(8, 4, image::Rgba([cor, 0, 0, 255])).save(&caminho).unwrap();
        let trazer = |c: &Path| trazer("", &Origem::Arquivo(c.to_path_buf()), &Sites::So(Vec::new()), &copias);
        gravar(10);
        let primeira = trazer(&caminho).unwrap();
        assert!(primeira.starts_with(&copias));
        // Gravada por cima, a foto nova é outra cópia, e a de antes continua como era.
        gravar(200);
        let segunda = trazer(&caminho).unwrap();
        assert_ne!(primeira, segunda);
        assert_eq!(image::open(&primeira).unwrap().to_rgba8().get_pixel(0, 0)[0], 10);
        // A mesma de novo não ocupa mais nada.
        assert_eq!(trazer(&caminho).unwrap(), segunda);
        assert_eq!(std::fs::read_dir(&copias).unwrap().count(), 2);
        // O BMP vira PNG; o que não é imagem, o cortado no meio e o que sumiu dizem o motivo.
        let bmp = base.join("a.bmp");
        image::RgbImage::from_pixel(3, 3, image::Rgb([1, 2, 3])).save(&bmp).unwrap();
        assert_eq!(trazer(&bmp).unwrap().extension().unwrap(), "png");
        let inteira = std::fs::read(&caminho).unwrap();
        std::fs::write(&caminho, &inteira[..inteira.len() / 2]).unwrap();
        assert_eq!(trazer(&caminho), Err(Falha::NaoEImagem));
        std::fs::write(&caminho, b"nada disso").unwrap();
        assert_eq!(trazer(&caminho), Err(Falha::NaoEImagem));
        assert_eq!(trazer(&base.join("sumiu.png")), Err(Falha::NaoExiste));
        assert_eq!(trazer(&base), Err(Falha::NaoEImagem));
        std::fs::write(base.join("logo.svg"), "<?xml version=\"1.0\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\"/>").unwrap();
        assert_eq!(trazer(&base.join("logo.svg")).unwrap().extension().unwrap(), "svg");
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(&copias);
    }

    #[test]
    fn a_foto_embutida_sai_da_mensagem_e_vira_arquivo() {
        let copias = pasta();
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(2, 2, image::Rgba([1, 2, 3, 255])).write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let endereco = format!("data:image/png;base64,{}", crate::claude::base64(&png));
        let mut mensagem = serde_json::json!({ "components": [{ "id": "f", "component": "Image", "url": endereco }, { "id": "t", "text": "data:nada" }] });
        sem_embutidas(&mut mensagem, &mut |e| da_embutida(e, &copias).ok());
        let guardada = PathBuf::from(mensagem["components"][0]["url"].as_str().unwrap());
        assert_eq!(std::fs::read(&guardada).unwrap(), png);
        assert_eq!(mensagem["components"][1]["text"], "data:nada");
        assert_eq!(da_embutida("data:image/png;base64,AAAA", &copias), Err(Falha::NaoEImagem));
        assert_eq!(da_embutida("data:image/png", &copias), Err(Falha::NaoEImagem));
        // O SVG se escreve em texto, com ou sem os `%`, ou em base64.
        let svg = "<svg xmlns='http://www.w3.org/2000/svg'/>";
        for escrito in [format!("data:image/svg+xml;utf8,{svg}"), format!("data:image/svg+xml,{}", svg.replace('<', "%3C")), format!("data:image/svg+xml;base64,{}", crate::claude::base64(svg.as_bytes()))] {
            assert_eq!(std::fs::read(da_embutida(&escrito, &copias).unwrap()).unwrap(), svg.as_bytes(), "{escrito}");
        }
        let _ = std::fs::remove_dir_all(&copias);
    }

    #[test]
    fn a_foto_pesada_ganha_uma_copia_mais_leve() {
        let (base, copias) = (pasta(), pasta());
        let sites = Sites::So(Vec::new());
        // Um arquivo de mais de 10 MB: o que vem depois do fim da imagem não a muda.
        let pesada = |nome: &str, imagem: image::DynamicImage, formato| {
            let mut bytes = Vec::new();
            imagem.write_to(&mut Cursor::new(&mut bytes), formato).unwrap();
            bytes.resize(TETO_POR_IMAGEM + 1000, 0);
            std::fs::write(base.join(nome), bytes).unwrap();
            trazer("", &Origem::Arquivo(base.join(nome)), &sites, &copias).unwrap()
        };
        let cheia = pesada("cheia.png", image::RgbImage::from_pixel(40, 20, image::Rgb([9, 9, 9])).into(), image::ImageFormat::Png);
        assert_eq!((cheia.extension().unwrap().to_str(), image::image_dimensions(&cheia).unwrap()), (Some("jpg"), (40, 20)));
        let vazada = pesada("vazada.png", image::RgbaImage::from_pixel(8, 8, image::Rgba([9, 9, 9, 90])).into(), image::ImageFormat::Png);
        assert_eq!(vazada.extension().unwrap(), "png");
        assert!(std::fs::metadata(&cheia).unwrap().len() < 100_000 && vazada.starts_with(&copias));
        // O GIF perderia os quadros: aparece de onde está. Acima de 64 MB, nada.
        let gif = pesada("anima.gif", image::RgbaImage::from_pixel(8, 8, image::Rgba([9, 9, 9, 255])).into(), image::ImageFormat::Gif);
        assert_eq!(gif, base.join("anima.gif"));
        std::fs::File::create(base.join("enorme.png")).unwrap().set_len(MAIOR_DO_COMPUTADOR + 1).unwrap();
        assert_eq!(trazer("", &Origem::Arquivo(base.join("enorme.png")), &sites, &copias), Err(Falha::Grande));
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(&copias);
    }

    /// Um site de mentira: `/foto` é a imagem, `/leva?para` redireciona para `para` e `/roda`, para ela
    /// mesma. Guarda o que lhe pediram.
    fn site_de_mentira(png: Vec<u8>) -> (String, std::sync::Arc<Mutex<Vec<String>>>) {
        let servidor = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let porta = servidor.server_addr().to_ip().unwrap().port();
        let pedidos = std::sync::Arc::new(Mutex::new(Vec::new()));
        let anotados = pedidos.clone();
        std::thread::spawn(move || {
            for pedido in servidor.incoming_requests() {
                anotados.lock().unwrap().push(format!("{} {}", pedido.headers().iter().find(|h| h.field.equiv("Host")).map(|h| h.value.to_string()).unwrap_or_default(), pedido.url()));
                let para = pedido.url().strip_prefix("/leva?").or((pedido.url() == "/roda").then_some("/roda"));
                let resposta = match para {
                    Some(para) => tiny_http::Response::from_data(Vec::new()).with_status_code(302).with_header(tiny_http::Header::from_bytes("Location", para.as_bytes()).unwrap()),
                    None => tiny_http::Response::from_data(png.clone()),
                };
                let _ = pedido.respond(resposta);
            }
        });
        (porta.to_string(), pedidos)
    }

    #[test]
    fn o_redirecionamento_tambem_pede_a_licenca_do_site() {
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(2, 2, image::Rgba([1, 2, 3, 255])).write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let (porta, pedidos) = site_de_mentira(png.clone());
        // O mesmo servidor por dois nomes: para a licença, são dois sites.
        let (um, outro) = (format!("127.0.0.1:{porta}"), format!("localhost:{porta}"));
        let so = |sites: &[&String]| Sites::So(sites.iter().map(|s| s.to_string()).collect());
        assert_eq!(baixar(&format!("http://{um}/foto"), &so(&[&um])).unwrap(), png);
        pedidos.lock().unwrap().clear();
        // Levada ao que não foi liberado, ela para antes de pedir qualquer coisa a ele.
        let leva = format!("http://{um}/leva?http://{outro}/foto?segredo=1");
        assert_eq!(baixar(&leva, &so(&[&um])), Err(Falha::OutroSite(outro.clone())));
        assert_eq!(*pedidos.lock().unwrap(), [format!("{um} /leva?http://{outro}/foto?segredo=1")]);
        // Com os dois, ou sem perguntar, ela vem; no mesmo site, o caminho curto também vale.
        assert_eq!(baixar(&leva, &so(&[&um, &outro])).unwrap(), png);
        assert_eq!(baixar(&leva, &Sites::Todos).unwrap(), png);
        assert_eq!(baixar(&format!("http://{um}/leva?/foto"), &so(&[&um])).unwrap(), png);
        // Nem com tudo liberado ela vai à rede do próprio aparelho, nem anda em círculos.
        assert_eq!(baixar(&format!("http://{um}/leva?http://2852039166/x.png"), &Sites::Todos), Err(Falha::ForaDoAlcance));
        assert_eq!(baixar(&format!("http://{um}/leva?file:///etc/passwd"), &Sites::Todos), Err(Falha::ForaDoAlcance));
        assert_eq!(baixar(&format!("http://{um}/roda"), &Sites::Todos), Err(Falha::SemResposta));
        assert_eq!(baixar(&format!("http://{outro}/foto"), &so(&[&um])), Err(Falha::OutroSite(outro)));
    }

    /// O GPUI daqui (`vendor/gpui-pre`) lê a animação com um teto: um GIF de poucos MB tomava gigabytes,
    /// e o cortado no meio prendia quem o abria para sempre.
    #[test]
    fn a_animacao_cabe_na_memoria_e_a_cortada_termina() {
        use image::codecs::gif::{GifDecoder, GifEncoder};
        let mut gif = Vec::new();
        let mut codificador = GifEncoder::new(&mut gif);
        for i in 0..6u8 {
            let quadro = image::RgbaImage::from_fn(64, 32, |x, y| image::Rgba([(x as u8).wrapping_mul(i + 3), y as u8 * 7, i * 40, 255]));
            codificador.encode_frame(image::Frame::from_parts(quadro, 0, 0, image::Delay::from_numer_denom_ms(100, 1))).unwrap();
        }
        drop(codificador);
        let abrir = |bytes: &[u8], teto: usize| gpui_kit::quadros_da_animacao(GifDecoder::new(Cursor::new(bytes.to_vec())).unwrap(), teto);
        let um_quadro = 64 * 32 * 4;
        let inteira = abrir(&gif, 6 * um_quadro).unwrap();
        assert_eq!((inteira.len(), inteira[0].buffer().dimensions()), (6, (64, 32)));
        // Sem caber, todos os quadros ficam menores, no mesmo tempo, e nenhum se perde.
        let menor = abrir(&gif, 3 * um_quadro).unwrap();
        assert_eq!((menor.len(), menor[0].buffer().dimensions(), menor[5].buffer().dimensions()), (6, (32, 16), (32, 16)));
        assert_eq!(menor[5].delay().numer_denom_ms(), (100, 1));
        // A cortada vale até o corte, e a que não cabe nem num quadro não abre.
        let cortada = abrir(&gif[..gif.len() * 2 / 3], 6 * um_quadro).unwrap();
        assert!((1..6).contains(&cortada.len()), "{}", cortada.len());
        assert!(abrir(&gif, um_quadro - 1).is_err());
    }

    /// O GPUI daqui troca o quadro na hora dele, e não a cada volta do monitor.
    #[test]
    fn a_animacao_segue_no_tempo_dela() {
        let ms = Duration::from_millis;
        let quadro = |demora| image::Frame::from_parts(image::RgbaImage::new(1, 1), 0, 0, image::Delay::from_numer_denom_ms(demora, 1));
        // O GIF que não diz quanto dura cada quadro anda a dez por segundo, como no navegador.
        let imagem = gpui_kit::RenderImage::new(vec![quadro(0), quadro(10), quadro(40)]);
        assert_eq!([0, 1, 2].map(|i| gpui_kit::demora_do_quadro(&imagem, i)), [ms(100), ms(100), ms(40)]);
        let agora = |quadro, mostrado| gpui_kit::quadro_de_agora(&imagem, quadro, ms(mostrado));
        assert_eq!(agora(0, 99), (0, ms(99)));
        // O atraso se desconta do quadro que entra, e o que já passou da vez é pulado.
        assert_eq!(agora(0, 130), (1, ms(30)));
        assert_eq!(agora(1, 150), (0, ms(10)));
        // Mais de uma volta sem se desenhar (a janela coberta): segue de onde estava.
        assert_eq!(agora(1, 60_000), (1, ms(0)));
    }

    /// O SVG que a IA (ou um site) mandou não traz outros arquivos do computador para a tela.
    #[test]
    fn o_svg_nao_le_o_disco() {
        let base = pasta();
        let foto = base.join("foto.png");
        image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 255])).save(&foto).unwrap();
        let aparece = |href: &str| {
            let svg = format!("<svg xmlns='http://www.w3.org/2000/svg' width='4' height='4'><image width='4' height='4' href='{href}'/></svg>");
            let feito = gpui_kit::SvgRenderer::new(std::sync::Arc::new(())).render_single_frame(svg.as_bytes(), 1.).unwrap();
            feito.as_bytes(0).unwrap().iter().any(|byte| *byte != 0)
        };
        assert!(!aparece(&foto.to_string_lossy()));
        // A que vem escrita nele aparece.
        assert!(aparece(&format!("data:image/png;base64,{}", crate::claude::base64(&std::fs::read(&foto).unwrap()))));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn o_site_liberado_vale_para_os_subdominios_dele() {
        let sites = Sites::So(vec!["loja.com".into(), "localhost:3000".into()]);
        for site in ["loja.com", "fotos.loja.com", "a.b.loja.com", "localhost:3000"] {
            assert!(sites.tem(site), "{site}");
        }
        for site in ["outraloja.com", "loja.com.br", "com", "localhost", "localhost:4000", ""] {
            assert!(!sites.tem(site), "{site}");
        }
        assert!(Sites::Todos.tem("qualquer.com"));
    }

    #[test]
    fn os_enderecos_do_texto_saem_na_ordem_e_fora_do_codigo() {
        let texto = "Antes ![a](a.png) e ![b](<pasta com espaço/b.png>) \"x\"\n![a de novo](a.png \"título\")\n`![c](c.png)`\n```\n![d](d.png)\n```\n![e](foto_(1).jpg)\n![f](print 2.png 'título')\n![quebrada](g.png";
        assert_eq!(do_texto(texto), ["a.png", "pasta com espaço/b.png", "foto_(1).jpg", "print 2.png"]);
        assert!(do_texto("sem imagem nenhuma").is_empty());
    }
}
