//! As imagens do chat: o que cada arquivo anexado tem (se ainda está no disco, o tamanho e as
//! medidas, lidas do cabeçalho sem decodificar a imagem), as contas da miniatura que a bolha e a
//! caixa desenham, e os caminhos de imagem que o markdown de uma resposta aponta.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gpui_kit::{Hsla, SharedString, hsla};
use image::metadata::Orientation;

use crate::{
    a2ui,
    fotos::{self, Foto, Vindo},
    modelo::{Chat, Item},
};

/// Lado mínimo da caixa da miniatura. Uma imagem de 24 px fica centrada num quadrado em vez de
/// virar um risco entre as vizinhas, e o alvo do clique continua clicável.
pub const LADO_MINIMO_MINIATURA: f32 = 56.;

/// O que a bolha e a caixa precisam saber de um anexo.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Anexo {
    /// Falso quando o arquivo saiu do disco depois de a mensagem ter sido mandada.
    pub existe: bool,
    /// "5 KB", "1,4 MB"; `None` quando o arquivo não está mais lá.
    pub tamanho: Option<SharedString>,
    /// Largura e altura em pixels; `None` no que não é imagem (ou num formato que este leitor não
    /// conhece).
    pub medidas: Option<(u32, u32)>,
    /// O conteúdo é mesmo o de uma imagem, e de um tamanho que se abre: o nome não conta.
    pub abre: bool,
    /// Muda quando o arquivo é gravado de novo: a IA costuma pôr a versão nova por cima da de antes.
    pub versao: u64,
    /// O GIF e o WebP com mais de um quadro.
    pub animada: bool,
}

impl Anexo {
    /// "1200 × 700 · 5 KB", para a dica e para o visor; vazio quando nada se sabe.
    pub fn detalhe(&self) -> String {
        let mut partes = Vec::new();
        if let Some((largura, altura)) = self.medidas {
            partes.push(format!("{largura} × {altura}"));
        }
        if let Some(tamanho) = &self.tamanho {
            partes.push(tamanho.to_string());
        }
        partes.join(" · ")
    }
}

/// Por quanto tempo o que se leu de um arquivo vale sem olhar o disco de novo.
const VALIDADE: Duration = Duration::from_secs(1);

thread_local! {
    /// O que já foi lido de cada anexo e quando ele foi conferido: o arquivo é lido uma vez, não a
    /// cada quadro, e de novo só quando muda.
    static LIDOS: RefCell<HashMap<PathBuf, (Instant, Anexo)>> = RefCell::new(HashMap::new());
}

/// Quanto do começo do arquivo basta para achar as medidas. O PNG, o GIF e o WebP dizem tudo nos
/// primeiros 30 bytes; o JPEG pode levar alguns blocos de metadado (EXIF, miniatura) até o SOF.
const CABECALHO: usize = 128 * 1024;

/// O anexo visto do disco, com o resultado guardado: a bolha pergunta a cada quadro.
pub fn anexo(caminho: &Path) -> Anexo {
    let agora = Instant::now();
    LIDOS.with_borrow_mut(|lidos| {
        if let Some((conferido, lido)) = lidos.get_mut(caminho) {
            if agora.duration_since(*conferido) < VALIDADE {
                return lido.clone();
            }
            if versao(caminho) == lido.versao {
                *conferido = agora;
                return lido.clone();
            }
        }
        let lido = ler(caminho);
        lidos.insert(caminho.to_path_buf(), (agora, lido.clone()));
        lido
    })
}

/// O número da versão de um arquivo, pela data e pelo tamanho; 0 quando ele não está lá.
fn versao(caminho: &Path) -> u64 {
    std::fs::metadata(caminho).map_or(0, |dados| versao_de(caminho, &dados))
}

/// Na cópia que o Vitral guarda, a data só diz quando a IA a mostrou por último, e o nome já é o do
/// conteúdo: contando a data, a mesma foto mostrada de novo era aberta outra vez, com um piscar.
fn versao_de(caminho: &Path, dados: &std::fs::Metadata) -> u64 {
    let data = dados.modified().ok().filter(|_| !crate::imagens_recebidas::e_copia(caminho));
    let data = data.and_then(|quando| quando.duration_since(std::time::UNIX_EPOCH).ok());
    (data.map_or(0, |d| d.as_nanos() as u64) ^ dados.len().rotate_left(40)).max(1)
}

fn ler(caminho: &Path) -> Anexo {
    let Ok(dados) = std::fs::metadata(caminho) else {
        return Anexo::default();
    };
    let svg = caminho.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("svg"));
    let comeco = if crate::claude::imagem_de_ver(caminho) { comeco(caminho) } else { Vec::new() };
    let e_imagem = if svg { fotos::e_svg(&comeco) } else { crate::imagens_recebidas::extensao_do_conteudo(&comeco).is_some() };
    Anexo {
        existe: true,
        tamanho: Some(tamanho_curto(dados.len()).into()),
        medidas: if svg { medidas_svg(&comeco) } else { medidas_de(&comeco) },
        abre: e_imagem && dados.len() <= fotos::MAIOR_DO_COMPUTADOR,
        versao: versao_de(caminho, &dados),
        animada: animada(&comeco),
    }
}

/// As medidas de uma imagem do disco, lidas agora: a que acabou de ser gravada por cima de outra
/// tem o mesmo nome e outro tamanho.
pub fn medidas_do_arquivo(caminho: &Path) -> Option<(u32, u32)> {
    ler(caminho).medidas
}

/// Os primeiros `CABECALHO` bytes do arquivo (ou ele inteiro, se for menor).
fn comeco(caminho: &Path) -> Vec<u8> {
    use std::io::Read as _;
    let Ok(arquivo) = std::fs::File::open(caminho) else {
        return Vec::new();
    };
    let mut bytes = Vec::new();
    let _ = arquivo.take(CABECALHO as u64).read_to_end(&mut bytes);
    bytes
}

/// "2 KB", "1,4 MB".
pub fn tamanho_curto(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{} KB", (bytes as f64 / 1024.).round() as u64),
        _ => {
            let mb = format!("{:.1} MB", bytes as f64 / 1_048_576.);
            if crate::i18n::lingua() == crate::i18n::Lingua::Ingles { mb } else { mb.replace('.', ",") }
        },
    }
}

/// Largura e altura pelo cabeçalho do arquivo, sem decodificar a imagem: PNG, JPEG, GIF e WebP,
/// os quatro formatos que o anexo aceita (`claude::tipo_imagem`). `None` quando o começo não bate
/// com nenhum deles — a miniatura então volta ao quadrado de antes.
pub fn medidas_de(bytes: &[u8]) -> Option<(u32, u32)> {
    let be32 = |i: usize| Some(u32::from_be_bytes(bytes.get(i..i + 4)?.try_into().ok()?));
    let le16 = |i: usize| Some(u16::from_le_bytes(bytes.get(i..i + 2)?.try_into().ok()?) as u32);
    // PNG: o IHDR é sempre o primeiro bloco (8 da assinatura + 4 do tamanho + 4 do nome).
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some((be32(16)?, be32(20)?));
    }
    // GIF: a tela lógica vem logo depois da versão, em little-endian.
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some((le16(6)?, le16(8)?));
    }
    if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP".as_slice()) {
        return medidas_webp(bytes);
    }
    medidas_jpeg(bytes).map(|(medidas, _)| medidas)
}

/// A imagem que se mexe: o GIF, e o WebP que diz ter quadros (no VP8X, o segundo bit das marcas).
fn animada(bytes: &[u8]) -> bool {
    let webp = bytes.starts_with(b"RIFF") && bytes.get(8..16) == Some(b"WEBPVP8X".as_slice());
    bytes.starts_with(b"GIF8") || (webp && bytes.get(20).is_some_and(|marcas| marcas & 0b10 != 0))
}

/// As medidas de um SVG, pela tag `<svg>`: o `width` e o `height` em px ou, sem eles (ou em %), o
/// `viewBox`. Com elas, o visor mostra o desenho no tamanho dele, em vez de esticá-lo até a área:
/// o GPUI desenha o SVG no tamanho de origem, e esticado ele borra.
pub fn medidas_svg(bytes: &[u8]) -> Option<(u32, u32)> {
    let texto = String::from_utf8_lossy(&bytes[..bytes.len().min(8192)]);
    let inicio = texto.find("<svg")?;
    let tag = &texto[inicio..inicio + texto[inicio..].find('>')?];
    let atributo = |nome: &str| -> Option<&str> {
        // Com o espaço antes: "stroke-width" não é "width".
        let chave = format!(" {nome}=");
        let resto = &tag[tag.find(&chave)? + chave.len()..];
        let aspa = resto.chars().next().filter(|c| *c == '"' || *c == '\'')?;
        resto[1..].split(aspa).next()
    };
    let numero = |valor: &str| valor.trim().trim_end_matches("px").parse::<f32>().ok().filter(|n| *n >= 1.);
    match (atributo("width").and_then(numero), atributo("height").and_then(numero)) {
        (Some(largura), Some(altura)) => Some((largura.round() as u32, altura.round() as u32)),
        _ => {
            let caixa: Vec<f32> = atributo("viewBox")?
                .split(|c: char| c.is_whitespace() || c == ',')
                .filter(|parte| !parte.is_empty())
                .filter_map(|parte| parte.parse().ok())
                .collect();
            (caixa.len() == 4 && caixa[2] >= 1. && caixa[3] >= 1.).then(|| (caixa[2].round() as u32, caixa[3].round() as u32))
        }
    }
}

/// O fundo atrás de uma imagem no visor e no painel do arquivo: o preto do app, sobre o qual a
/// transparência de um print não some. No SVG, um cinza médio: o desenho costuma ser um traço
/// escuro sem fundo (um ícone, um logo), que no preto não aparecia; no cinza, o claro também se vê.
pub fn fundo_da_imagem(caminho: &Path) -> Hsla {
    match caminho.extension().and_then(|e| e.to_str()) {
        Some(e) if e.eq_ignore_ascii_case("svg") => hsla(0., 0., 0.46, 1.),
        _ => crate::tema::Cores::preto(),
    }
}

/// WebP tem três formas: a estendida (VP8X, com a tela em 24 bits), a com perdas (VP8, 14 bits
/// depois do código de início do quadro-chave) e a sem perdas (VP8L, 14 bits empacotados).
fn medidas_webp(bytes: &[u8]) -> Option<(u32, u32)> {
    let le24 = |i: usize| -> Option<u32> {
        let b = bytes.get(i..i + 3)?;
        Some(u32::from(b[0]) | u32::from(b[1]) << 8 | u32::from(b[2]) << 16)
    };
    match bytes.get(12..16)? {
        b"VP8X" => Some((le24(24)? + 1, le24(27)? + 1)),
        b"VP8 " => {
            // Quadro-chave: 3 bytes de marca, o código 9D 01 2A e então as medidas, 14 bits cada.
            (bytes.get(23..26)? == [0x9D, 0x01, 0x2A]).then_some(())?;
            let le16 = |i: usize| Some(u16::from_le_bytes(bytes.get(i..i + 2)?.try_into().ok()?) as u32);
            Some((le16(26)? & 0x3FFF, le16(28)? & 0x3FFF))
        }
        b"VP8L" => {
            (*bytes.get(20)? == 0x2F).then_some(())?;
            let n = u32::from_le_bytes(bytes.get(21..25)?.try_into().ok()?);
            Some(((n & 0x3FFF) + 1, (n >> 14 & 0x3FFF) + 1))
        }
        _ => None,
    }
}

/// A foto está deitada no arquivo, com a posição certa anotada ao lado (o EXIF de um JPEG): é como a
/// maioria dos celulares grava a que foi tirada com ele em pé.
pub fn deitada(bytes: &[u8]) -> bool {
    medidas_jpeg(bytes).is_some_and(|(_, posicao)| posicao != Orientation::NoTransforms)
}

/// JPEG: anda de marcador em marcador até um SOF (o bloco que diz o tamanho do quadro), pulando
/// os blocos de metadado pelo comprimento que cada um declara. No do EXIF está a posição em que a
/// foto se vê, e as medidas já saem nela.
fn medidas_jpeg(bytes: &[u8]) -> Option<((u32, u32), Orientation)> {
    if !bytes.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut posicao = Orientation::NoTransforms;
    let mut i = 2;
    while i + 9 < bytes.len() {
        if bytes[i] != 0xFF {
            // Fora de sincronia (arquivo truncado ou estranho): não dá para confiar no resto.
            return None;
        }
        let marcador = bytes[i + 1];
        // Byte de enchimento entre marcadores.
        if marcador == 0xFF {
            i += 1;
            continue;
        }
        // Marcadores sem corpo: início e fim da imagem, reinício e TEM.
        if matches!(marcador, 0xD8 | 0xD9 | 0x01 | 0xD0..=0xD7) {
            i += 2;
            continue;
        }
        let comprimento = u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]) as usize;
        // SOF0 a SOF15, menos o DHT (C4), o JPG (C8) e o DAC (CC), que caem na mesma faixa.
        if (0xC0..=0xCF).contains(&marcador) && !matches!(marcador, 0xC4 | 0xC8 | 0xCC) {
            let altura = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]) as u32;
            let largura = u16::from_be_bytes([bytes[i + 7], bytes[i + 8]]) as u32;
            use Orientation::{Rotate90, Rotate90FlipH, Rotate270, Rotate270FlipH};
            let de_lado = matches!(posicao, Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH);
            return Some((if de_lado { (altura, largura) } else { (largura, altura) }, posicao));
        }
        if comprimento < 2 {
            return None;
        }
        if marcador == 0xE1
            && let Some(exif) = bytes.get(i + 4..i + 2 + comprimento).and_then(|bloco| bloco.strip_prefix(b"Exif\0\0"))
        {
            posicao = Orientation::from_exif_chunk(exif).unwrap_or(posicao);
        }
        i += 2 + comprimento;
    }
    None
}

/// A imagem dentro da miniatura: entra na proporção dela, sem nunca esticar, até `altura` de alto
/// e `largura_max` de largo. Quem desenha põe isso numa caixa de pelo menos
/// `LADO_MINIMO_MINIATURA`, com a imagem centrada.
pub fn medida_da_miniatura(medidas: Option<(u32, u32)>, altura: f32, largura_max: f32) -> (f32, f32) {
    let Some((largura, alta)) = medidas.filter(|(l, a)| *l > 0 && *a > 0) else {
        return (LADO_MINIMO_MINIATURA, LADO_MINIMO_MINIATURA.min(altura));
    };
    let (largura, alta) = (largura as f32, alta as f32);
    // Nunca aumentar: uma imagem de 24 px continua com 24, nítida.
    let escala = (altura / alta).min(largura_max / largura).min(1.);
    ((largura * escala).round().max(1.), (alta * escala).round().max(1.))
}

/// As imagens de uma chamada, para as miniaturas embaixo da linha dela, para a pilha do grupo
/// recolhido e para o visor: a que ela leu ou gravou (um Read ou Write de um .png) e as que o
/// resultado trouxe e o Vitral guardou (`imagens_recebidas`: o print do navegador por MCP, a
/// imagem gerada). O Read de uma imagem tem as duas, e são a mesma: vale a do disco, inteira,
/// enquanto ela está lá; quando sai (um print em /tmp), fica a guardada, que é a que o modelo viu.
pub fn da_chamada(item: &Item, cwd: &Path) -> Vec<PathBuf> {
    let Item::Ferramenta { arquivo, erro, imagens, .. } = item else {
        return Vec::new();
    };
    let do_disco = arquivo
        .as_deref()
        .filter(|_| !*erro)
        // Só o que está no disco agora (`resolver`).
        .and_then(|arquivo| super::links_arquivo::resolver(cwd, arquivo))
        .map(PathBuf::from)
        .filter(|caminho| crate::claude::tipo_imagem(caminho).is_some());
    match do_disco {
        Some(caminho) => vec![caminho],
        // Das guardadas, as que continuam lá: o teto do chat tira as mais antigas.
        None => imagens.iter().filter(|caminho| super::links_arquivo::resolver(cwd, &caminho.to_string_lossy()).is_some()).cloned().collect(),
    }
}

/// O nome do arquivo, ou o caminho inteiro quando ele não tem nome (raiz, "..").
pub fn nome_do_arquivo(caminho: &Path) -> String {
    caminho
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| caminho.display().to_string())
}

/// De onde saem as imagens de quem as mostra: as cópias que o Vitral guardou delas (`fotos.rs`), que
/// valem antes do arquivo de agora, e a pasta do chat, para os caminhos relativos.
#[derive(Clone, Default)]
pub struct Album<'a> {
    base: Option<&'a Path>,
    fotos: &'a [Foto],
    vindo: &'a [Vindo],
    onde: String,
}

impl<'a> From<Option<&'a Path>> for Album<'a> {
    fn from(base: Option<&'a Path>) -> Self {
        Album { base, ..Default::default() }
    }
}

impl<'a> Album<'a> {
    /// O da resposta que chegou na hora `em`.
    pub fn da_resposta(chat: &'a Chat, em: u64) -> Self {
        Album { base: Some(&chat.cwd), fotos: &chat.fotos, vindo: &chat.fotos_vindo, onde: fotos::da_resposta(em) }
    }

    /// O de uma interface da IA.
    pub fn da_interface(chat: &'a Chat, superficie: &str) -> Self {
        Album { base: Some(&chat.cwd), fotos: &chat.fotos, vindo: &chat.fotos_vindo, onde: fotos::da_interface(superficie) }
    }

    /// O arquivo da imagem deste endereço, se ela já está aqui: a cópia guardada, ou o arquivo que
    /// o endereço aponta (as conversas de antes das cópias, e a cópia que a limpeza tirou). A que está
    /// sendo copiada espera a cópia: pelo arquivo de agora, ela aparecia, sumia e voltava.
    pub fn achar(&self, de: &str) -> Option<PathBuf> {
        let guardada = self.fotos.iter().rev().find(|f| f.de == de && f.onde == self.onde).map(|f| &f.arquivo);
        if let Some(arquivo) = guardada.filter(|a| a.is_file()) {
            return Some(arquivo.clone());
        }
        fotos::caminho(de, self.base).filter(|caminho| self.vindo(de).is_none() && anexo(caminho).abre)
    }

    /// A foto deste endereço, se a cópia dela está sendo feita.
    fn vindo(&self, de: &str) -> Option<&Vindo> {
        self.vindo.iter().find(|f| f.de == de && f.onde == self.onde)
    }
}

/// Uma imagem do texto: o arquivo dela, ou o endereço da que não está aqui (a da internet que
/// ainda não veio, a que sumiu), com as medidas da que está a caminho e já as tem.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Achada {
    Pronta(PathBuf),
    Falta(String, Option<(u32, u32)>),
}

impl Achada {
    fn de(de: &str, album: &Album) -> Self {
        let medidas = || album.vindo(de).and_then(|vindo| vindo.medidas);
        album.achar(de).map_or_else(|| Achada::Falta(de.to_string(), medidas()), Achada::Pronta)
    }

    pub fn pronta(&self) -> Option<&PathBuf> {
        match self {
            Achada::Pronta(caminho) => Some(caminho),
            Achada::Falta(..) => None,
        }
    }
}

/// As fotos das interfaces que a chamada `item` mostrou, na ordem da tela, cada uma com a descrição
/// dela.
pub fn da_interface(chat: &Chat, item: &Item) -> Vec<(PathBuf, String)> {
    let Item::Ferramenta { id, nome, .. } = item else { return Vec::new() };
    if nome != crate::motor::interfaces::NOME_DA_CHAMADA {
        return Vec::new();
    }
    let mut lista: Vec<(PathBuf, String)> = Vec::new();
    for superficie in chat.interfaces.iter().filter(|s| s.ancora == *id) {
        let estado = a2ui::Estado::de(&superficie.mensagens);
        if estado.apagada {
            continue;
        }
        let album = Album::da_interface(chat, &superficie.id);
        for (de, descricao) in a2ui::fotos(&estado) {
            if let Some(caminho) = album.achar(&de)
                && !lista.iter().any(|(c, _)| *c == caminho)
            {
                lista.push((caminho, descricao));
            }
        }
    }
    lista
}

/// O nome de uma foto que não está aqui, para o cartão dela: o que a IA escreveu, o do arquivo, ou o
/// site da que não diz o nome.
pub fn nome_da_foto(de: &str, alt: &str) -> String {
    let alt = alt.trim();
    if !alt.is_empty() {
        return alt.to_string();
    }
    match fotos::origem(de, Some(Path::new("/"))) {
        Some(fotos::Origem::Arquivo(caminho)) => nome_do_arquivo(&caminho),
        Some(fotos::Origem::Web { url, site }) => {
            let sem_busca = url.split(['?', '#']).next().unwrap_or_default();
            let ultimo = sem_busca.split("://").nth(1).and_then(|resto| resto.split_once('/')).and_then(|(_, resto)| resto.rsplit('/').next()).unwrap_or_default();
            if ultimo.contains('.') { ultimo.to_string() } else { site }
        }
        _ => crate::tr!("Imagem").to_string(),
    }
}

/// Os caminhos de imagem que um texto aponta em `![alt](caminho)` e que estão aqui, na ordem
/// e sem repetir. É por eles que a resposta do assistente ganha miniatura: o kit desenha a imagem
/// do markdown na altura de uma linha de texto, tamanho de ícone, e um print não se vê ali.
/// Caminho citado solto ou entre crases fica de fora de propósito: nem toda menção a um .png é um
/// convite para abrir a imagem.
pub fn imagens_do_texto<'a>(texto: &str, album: impl Into<Album<'a>>) -> Vec<PathBuf> {
    let album = album.into();
    let mut achados: Vec<PathBuf> = Vec::new();
    for de in fotos::do_texto(texto) {
        if let Some(caminho) = album.achar(&de)
            && !achados.contains(&caminho)
        {
            achados.push(caminho);
        }
    }
    achados
}

/// As imagens de uma linha que só tem imagens (`![a](a.png) ![b](b.png)`), cada uma com o texto
/// alternativo dela. `None` com qualquer outra coisa na linha, ou com um endereço que não é de
/// imagem: aí a linha segue sendo texto.
pub fn linha_de_imagens(linha: &str, album: &Album) -> Option<Vec<(Achada, String)>> {
    let mut achadas = Vec::new();
    let mut resto = linha.trim();
    while !resto.is_empty() {
        let ((alt, alvo), depois) = fotos::alvo_da_imagem(resto.strip_prefix("![")?)?;
        let achada = Achada::de(alvo, album);
        // O que não está aqui só vira figura se é mesmo de uma imagem: a da internet, ou um arquivo
        // com nome de imagem.
        if achada.pronta().is_none() {
            match fotos::origem(alvo, album.base.or(Some(Path::new("/"))))? {
                fotos::Origem::Arquivo(caminho) if !crate::claude::imagem_de_ver(&caminho) => return None,
                _ => {}
            }
        }
        achadas.push((achada, alt.to_string()));
        resto = depois.trim_start();
    }
    (!achadas.is_empty()).then_some(achadas)
}

/// O texto que ainda chega, sem as imagens dele: o kit as desenhava do tamanho que fossem, e um
/// print inteiro empurrava a conversa por um instante. Elas entram no lugar quando a resposta
/// pousa. O `![` que ainda não fechou no fim também sai.
pub fn sem_imagens_ao_vivo(texto: &str) -> String {
    if !texto.contains("![") {
        return texto.to_string();
    }
    let mut saida = String::with_capacity(texto.len());
    let mut resto = texto;
    while let Some(abre) = resto.find("![") {
        let (antes, depois) = resto.split_at(abre);
        saida.push_str(antes);
        // Em código (um número ímpar de crases antes, na linha ou no bloco), fica como está.
        if saida.matches('`').count() % 2 == 1 {
            saida.push_str("![");
            resto = &depois[2..];
            continue;
        }
        match fotos::alvo_da_imagem(&depois[2..]) {
            Some((_, sobra)) => resto = sobra,
            // Ainda chegando: some até fechar (só na última linha; antes dela, é texto mesmo).
            None if !depois.contains('\n') => return saida,
            None => {
                saida.push_str("![");
                resto = &depois[2..];
            }
        }
    }
    saida.push_str(resto);
    saida
}

/// O texto alternativo que vale como legenda: o que só repete o nome do arquivo ou diz "imagem"
/// não conta nada.
pub fn legenda(alt: &str, caminho: &Path) -> Option<String> {
    const VAZIAS: [&str; 10] = ["image", "imagem", "img", "screenshot", "print", "captura", "foto", "photo", "alt", "alt text"];
    let igual = |outro: Option<&std::ffi::OsStr>| outro.is_some_and(|o| o.to_string_lossy().eq_ignore_ascii_case(alt));
    let vale = !alt.is_empty() && !VAZIAS.contains(&alt.to_lowercase().as_str()) && !igual(caminho.file_name()) && !igual(caminho.file_stem());
    vale.then(|| alt.to_string())
}

/// As legendas de figuras lado a lado: quando uma tem a dela, as outras também dizem o que são (o
/// texto alternativo, mesmo que repita o nome, ou o nome do arquivo). Sem isso, numa fileira de
/// "Início" e "Celular", só a primeira ganhava legenda, porque a segunda repete o nome do arquivo.
pub fn legendas_da_fileira(lista: &[(PathBuf, String)]) -> Vec<Option<String>> {
    let proprias: Vec<Option<String>> = lista.iter().map(|(caminho, alt)| legenda(alt, caminho)).collect();
    if lista.len() < 2 || proprias.iter().all(Option::is_none) {
        return proprias;
    }
    proprias
        .into_iter()
        .zip(lista)
        .map(|(propria, (caminho, alt))| propria.or_else(|| Some(if alt.trim().is_empty() { nome_do_arquivo(caminho) } else { alt.trim().to_string() })))
        .collect()
}

/// O texto sem as imagens do meio das frases: cada `![alt](arquivo)` que aponta para uma imagem do
/// disco vira o texto alternativo, e a imagem vai como figura para o fim da resposta. O kit a
/// desenhava na altura de uma letra, e o que ficava era um buraco no meio da frase ("e o ícone
/// ␣␣␣ foi para o canto"). As linhas só de imagens ficam (viram figura no ponto), e o que está
/// em código (cercado ou entre crases) também.
pub fn sem_imagens_no_meio<'a>(texto: &str, album: impl Into<Album<'a>>) -> String {
    let album = album.into();
    if !texto.contains("![") {
        return texto.to_string();
    }
    let mut saida = String::with_capacity(texto.len());
    let mut cerca: Option<&str> = None;
    for (n, linha) in texto.split('\n').enumerate() {
        if n > 0 {
            saida.push('\n');
        }
        let aparada = linha.trim_start();
        let marca = ["```", "~~~"].into_iter().find(|m| aparada.starts_with(m));
        match (cerca, marca) {
            (None, Some(m)) => cerca = Some(m),
            (Some(aberta), Some(m)) if aberta == m => cerca = None,
            _ => {}
        }
        let so_imagens = linha.starts_with("![") && linha_de_imagens(linha, &album).is_some();
        if cerca.is_some() || marca.is_some() || so_imagens || !linha.contains("![") {
            saida.push_str(linha);
            continue;
        }
        saida.push_str(&linha_sem_imagens(linha, &album));
    }
    saida
}

fn linha_sem_imagens(linha: &str, album: &Album) -> String {
    let mut saida = String::with_capacity(linha.len());
    let mut resto = linha;
    while let Some(abre) = resto.find("![") {
        let (antes, depois) = resto.split_at(abre);
        // Dentro de crases (um número ímpar delas antes, na linha), é código: fica como está.
        let crases = saida.matches('`').count() + antes.matches('`').count();
        let lida = (crases % 2 == 0).then(|| fotos::alvo_da_imagem(&depois[2..])).flatten();
        let mostra = |alvo: &str| album.vindo(alvo).is_some() || album.achar(alvo).is_some();
        // A da internet que ainda não veio vira um link, que se lê e se abre.
        if let Some(((alt, alvo), sobra)) = lida
            && !mostra(alvo)
            && let Some(fotos::Origem::Web { url, site }) = fotos::origem(alvo, None)
        {
            saida.push_str(antes);
            saida.push_str(&format!("[{}](<{url}>)", if alt.is_empty() { site.as_str() } else { alt }));
            resto = sobra;
            continue;
        }
        let achada = lida.and_then(|((alt, alvo), sobra)| mostra(alvo).then_some((alt, sobra)));
        let Some((alt, depois)) = achada else {
            saida.push_str(antes);
            saida.push_str("![");
            resto = &depois[2..];
            continue;
        };
        if alt.is_empty() {
            // Sem texto no lugar: o espaço que sobra de um dos lados sai, e a pontuação logo
            // depois fica colada na palavra de antes ("o ícone." e não "o ícone .").
            let antes_sem = antes.trim_end_matches(' ');
            let colar = depois.starts_with([' ', '.', ',', ';', ':', '!', '?', ')']) || depois.is_empty();
            saida.push_str(if colar { antes_sem } else { antes });
        } else {
            saida.push_str(antes);
            saida.push_str(alt);
        }
        resto = depois;
    }
    saida.push_str(resto);
    saida
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn tamanho_em_bytes_kb_e_mb() {
        assert_eq!(tamanho_curto(512), "512 B");
        assert_eq!(tamanho_curto(2048), "2 KB");
        assert_eq!(tamanho_curto(1_468_006), "1,4 MB");
    }

    #[test]
    fn mede_png_gif_e_webp_pelo_cabecalho() {
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend([0, 0, 0, 13]);
        png.extend(b"IHDR");
        png.extend(1200u32.to_be_bytes());
        png.extend(700u32.to_be_bytes());
        assert_eq!(medidas_de(&png), Some((1200, 700)));

        let mut gif = b"GIF89a".to_vec();
        gif.extend(24u16.to_le_bytes());
        gif.extend(36u16.to_le_bytes());
        assert_eq!(medidas_de(&gif), Some((24, 36)));
        assert!(animada(&gif) && !animada(&png));

        // VP8X: a tela vem em 24 bits, menos um.
        let mut webp = b"RIFF\0\0\0\0WEBPVP8X".to_vec();
        webp.extend([0; 8]);
        webp.extend(&799u32.to_le_bytes()[..3]);
        webp.extend(&599u32.to_le_bytes()[..3]);
        assert_eq!(medidas_de(&webp), Some((800, 600)));
        // O WebP só se mexe com a marca da animação.
        assert!(!animada(&webp));
        webp[20] = 0b10;
        assert!(animada(&webp));
    }

    #[test]
    fn mede_jpeg_pulando_os_metadados() {
        let mut jpeg = vec![0xFF, 0xD8];
        // APP0 de 16 bytes, que precisa ser pulado inteiro.
        jpeg.extend([0xFF, 0xE0, 0x00, 0x10]);
        jpeg.extend([0u8; 14]);
        // SOF0: comprimento, precisão, altura, largura.
        jpeg.extend([0xFF, 0xC0, 0x00, 0x11, 0x08]);
        jpeg.extend(600u16.to_be_bytes());
        jpeg.extend(900u16.to_be_bytes());
        jpeg.extend([0u8; 8]);
        assert_eq!(medidas_de(&jpeg), Some((900, 600)));
        assert!(!deitada(&jpeg));
        // A foto do celular em pé: deitada no arquivo, com a posição anotada (EXIF 6).
        let exif = [b"Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0".as_slice()].concat();
        let mut em_pe = vec![0xFF, 0xD8, 0xFF, 0xE1];
        em_pe.extend((exif.len() as u16 + 2).to_be_bytes());
        em_pe.extend(&exif);
        em_pe.extend(&jpeg[2..]);
        assert_eq!(medidas_de(&em_pe), Some((600, 900)));
        assert!(deitada(&em_pe) && !deitada(b"nada disso"));
        // E aberta, ela sai de pé.
        let mut foto = Vec::new();
        image::RgbImage::from_pixel(8, 4, image::Rgb([9, 9, 9])).write_to(&mut std::io::Cursor::new(&mut foto), image::ImageFormat::Jpeg).unwrap();
        let foto = [&em_pe[..4 + 2 + exif.len()], &foto[2..]].concat();
        let aberta = crate::imagens_recebidas::abrir(&foto, 1 << 20).unwrap();
        assert_eq!(((aberta.width(), aberta.height()), medidas_de(&foto)), ((4, 8), Some((4, 8))));
        // Um DHT na faixa dos SOF não pode ser confundido com um.
        assert_eq!(medidas_de(&[0xFF, 0xD8, 0xFF, 0xC4, 0x00, 0x04, 0, 0, 0, 0, 0]), None);
        assert_eq!(medidas_de(b"nada disso"), None);
    }

    #[test]
    fn medidas_do_svg_pela_tag() {
        use super::medidas_svg;
        let svg = |tag: &str| format!("<?xml version=\"1.0\"?>\n{tag}<circle r=\"4\" stroke-width=\"9\"/></svg>");
        // O width e o height, com ou sem "px"; o stroke-width de dentro não conta.
        assert_eq!(medidas_svg(svg(r#"<svg xmlns="http://www.w3.org/2000/svg" width="240" height="120px" viewBox="0 0 24 12">"#).as_bytes()), Some((240, 120)));
        assert_eq!(medidas_svg(svg("<svg width='16' height='16'>").as_bytes()), Some((16, 16)));
        // Sem eles, ou em %, vale o viewBox.
        assert_eq!(medidas_svg(svg(r#"<svg viewBox="0 0 24 24" fill="none" stroke-width="2">"#).as_bytes()), Some((24, 24)));
        assert_eq!(medidas_svg(svg(r#"<svg width="100%" height="100%" viewBox="0,0,300,150.4">"#).as_bytes()), Some((300, 150)));
        assert_eq!(medidas_svg(svg("<svg>").as_bytes()), None);
        assert_eq!(medidas_svg(b"nada disso"), None);
    }

    #[test]
    fn miniatura_cabe_na_caixa_sem_esticar() {
        // Captura larga: a altura manda, a largura sai da proporção.
        assert_eq!(medida_da_miniatura(Some((1200, 700)), 120., 260.), (206., 120.));
        // Panorama: a largura máxima manda.
        assert_eq!(medida_da_miniatura(Some((3000, 400)), 120., 260.), (260., 35.));
        // Miúda: fica no tamanho dela.
        assert_eq!(medida_da_miniatura(Some((24, 24)), 120., 260.), (24., 24.));
        // Sem medidas, o quadrado de antes.
        assert_eq!(medida_da_miniatura(None, 120., 260.), (56., 56.));
    }

    #[test]
    fn caminho_do_markdown_so_com_imagem_que_existe() {
        let pasta = std::env::temp_dir().join(format!("vitral-img-{}", crate::modelo::novo_id()));
        std::fs::create_dir_all(pasta.join("prints")).unwrap();
        let imagem = pasta.join("prints").join("um dois.png");
        std::fs::write(&imagem, b"\x89PNG\r\n\x1a\n").unwrap();
        std::fs::write(pasta.join("segredo.txt"), b"nada").unwrap();

        let absoluto = imagem.display().to_string();
        let achar = |de: &str, base: Option<&PathBuf>| Album::from(base.map(PathBuf::as_path)).achar(de);
        assert_eq!(achar(&absoluto, None), Some(imagem.clone()));
        assert_eq!(achar(&format!("file://{absoluto}"), None), Some(imagem.clone()));
        assert_eq!(achar("prints/um%20dois.png", Some(&pasta)), Some(imagem.clone()));
        // Relativo sem pasta do chat, arquivo que não existe, que não é imagem e URL remota.
        assert_eq!(achar("prints/um dois.png", None), None);
        assert_eq!(achar("prints/outra.png", Some(&pasta)), None);
        assert_eq!(achar("segredo.txt", Some(&pasta)), None);
        assert_eq!(achar("https://exemplo.com/a.png", Some(&pasta)), None);
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn acha_as_imagens_do_markdown_da_resposta() {
        let pasta = std::env::temp_dir().join(format!("vitral-img-{}", crate::modelo::novo_id()));
        std::fs::create_dir_all(&pasta).unwrap();
        for nome in ["um.png", "dois.png"] {
            std::fs::write(pasta.join(nome), b"\x89PNG\r\n\x1a\n").unwrap();
        }
        let texto = "Pronto: ![print](um.png \"o print\") e de novo ![](um.png).\n\
                     Outro ![dois](<dois.png>), um que não existe ![](tres.png) e `quatro.png` solto.";
        assert_eq!(
            imagens_do_texto(texto, Some(pasta.as_path())),
            vec![pasta.join("um.png"), pasta.join("dois.png")]
        );
        assert!(imagens_do_texto("sem imagem nenhuma", Some(pasta.as_path())).is_empty());
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn a_linha_so_de_imagens_vira_figura_com_a_legenda() {
        let pasta = std::env::temp_dir().join(format!("vitral-linha-{}", crate::modelo::novo_id()));
        std::fs::create_dir_all(&pasta).unwrap();
        std::fs::write(pasta.join("a.png"), b"\x89PNG\r\n\x1a\n").unwrap();
        let album = Album::from(Some(pasta.as_path()));
        let a = pasta.join("a.png");
        assert_eq!(linha_de_imagens("![A tela nova](a.png)", &album), Some(vec![(Achada::Pronta(a.clone()), "A tela nova".to_string())]));
        assert_eq!(linha_de_imagens("![](a.png)  ![b](a.png)", &album).map(|l| l.len()), Some(2));
        // A que sumiu e a da internet que ainda não veio também: a tela diz o que falta a elas.
        for de in ["sumiu.png", "https://loja.com/a.jpg?x=1"] {
            assert_eq!(linha_de_imagens(&format!("![x]({de})"), &album), Some(vec![(Achada::Falta(de.to_string(), None), "x".to_string())]));
        }
        // Com texto junto, com o que não é imagem e sem imagem, segue sendo texto.
        for linha in ["Veja ![x](a.png)", "![x](a.png) ali", "![x](notas.md)", "![x](ftp://a/b.png)", "![x](a.png", "texto", ""] {
            assert_eq!(linha_de_imagens(linha, &album), None, "{linha}");
        }
        assert_eq!(legenda("A tela nova", &a).as_deref(), Some("A tela nova"));
        assert!(legenda("a.png", &a).is_none() && legenda("A", &a).is_none() && legenda("Screenshot", &a).is_none() && legenda("", &a).is_none());
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn a_imagem_no_meio_da_frase_sai_sem_deixar_buraco() {
        let pasta = std::env::temp_dir().join(format!("vitral-meio-{}", crate::modelo::novo_id()));
        std::fs::create_dir_all(&pasta).unwrap();
        std::fs::write(pasta.join("a.png"), b"\x89PNG\r\n\x1a\n").unwrap();
        let base = Some(pasta.as_path());
        let casos = [
            ("e o ícone ![](a.png) foi para o canto.", "e o ícone foi para o canto."),
            ("veja ![](a.png).", "veja."),
            ("veja ![](a.png)", "veja"),
            ("veja ![a tela nova](a.png) aqui", "veja a tela nova aqui"),
            // A linha só de imagens vira figura no ponto, e a que sumiu do disco fica como veio.
            ("![x](a.png)", "![x](a.png)"),
            ("veja ![](sumiu.png) aqui", "veja ![](sumiu.png) aqui"),
            // A da internet que ainda não veio vira um link.
            ("veja ![a mesa](https://loja.com/m.jpg) aqui", "veja [a mesa](<https://loja.com/m.jpg>) aqui"),
            ("veja ![](https://loja.com/m.jpg).", "veja [loja.com](<https://loja.com/m.jpg>)."),
            // O que está em código fica.
            ("use `![](a.png)` no markdown", "use `![](a.png)` no markdown"),
            ("```md\nveja ![](a.png) aqui\n```", "```md\nveja ![](a.png) aqui\n```"),
            ("sem imagem nenhuma", "sem imagem nenhuma"),
        ];
        for (texto, esperado) in casos {
            assert_eq!(sem_imagens_no_meio(texto, base), esperado, "{texto}");
        }
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn a_copia_guardada_vale_antes_do_arquivo_de_agora() {
        let pasta = std::env::temp_dir().join(format!("vitral-album-{}", crate::modelo::novo_id()));
        std::fs::create_dir_all(pasta.join("copias")).unwrap();
        for nome in ["tela.png", "copias/antes.png", "copias/web.jpg", "copias/i.png"] {
            std::fs::write(pasta.join(nome), b"\x89PNG\r\n\x1a\n").unwrap();
        }
        let mut chat = Chat::novo("c".into(), "x", pasta.clone());
        let foto = |onde: String, de: &str, arquivo: &str| Foto { onde, de: de.into(), arquivo: pasta.join(arquivo) };
        chat.fotos = vec![
            foto(fotos::da_resposta(5), "tela.png", "copias/antes.png"),
            foto(fotos::da_resposta(5), "https://loja.com/a.jpg", "copias/web.jpg"),
            foto(fotos::da_interface("s"), "tela.png", "copias/i.png"),
        ];
        // A resposta das 5 mostra a cópia dela, mesmo com o arquivo regravado; a de depois, o de agora.
        assert_eq!(imagens_do_texto("![](tela.png)", Album::da_resposta(&chat, 5)), [pasta.join("copias/antes.png")]);
        assert_eq!(imagens_do_texto("![](tela.png)", Album::da_resposta(&chat, 9)), [pasta.join("tela.png")]);
        assert_eq!(imagens_do_texto("![](https://loja.com/a.jpg)", Album::da_resposta(&chat, 5)), [pasta.join("copias/web.jpg")]);
        assert!(imagens_do_texto("![](https://loja.com/a.jpg)", Album::da_resposta(&chat, 9)).is_empty());
        // A que está sendo copiada espera a cópia, na caixa do tamanho dela, e sai do meio da frase.
        chat.fotos_vindo = vec![Vindo { onde: fotos::da_resposta(9), de: "tela.png".into(), medidas: Some((40, 20)) }];
        let vindo = Album::da_resposta(&chat, 9);
        assert_eq!(vindo.achar("tela.png"), None);
        assert_eq!(linha_de_imagens("![x](tela.png)", &vindo), Some(vec![(Achada::Falta("tela.png".into(), Some((40, 20))), "x".to_string())]));
        assert_eq!(sem_imagens_no_meio("veja ![a tela](tela.png) aqui", vindo), "veja a tela aqui");
        assert_eq!(imagens_do_texto("![](tela.png)", Album::da_resposta(&chat, 5)), [pasta.join("copias/antes.png")]);
        chat.fotos_vindo.clear();
        // A cópia que a limpeza tirou: volta ao arquivo.
        std::fs::remove_file(pasta.join("copias/antes.png")).unwrap();
        assert_eq!(imagens_do_texto("![](tela.png)", Album::da_resposta(&chat, 5)), [pasta.join("tela.png")]);

        // As da interface, na chamada que a mostrou, com a descrição.
        let superficie = serde_json::json!({ "version": "1.0", "createSurface": { "surfaceId": "s", "components": [{ "id": "root", "component": "Image", "url": "tela.png", "description": "A tela" }] } });
        chat.interfaces = vec![a2ui::Superficie { id: "s".into(), ancora: "t1".into(), mensagens: vec![superficie] }];
        let mostrou = chamada(crate::motor::interfaces::NOME_DA_CHAMADA, None, false, &[]);
        assert_eq!(da_interface(&chat, &mostrou), [(pasta.join("copias/i.png"), "A tela".to_string())]);
        assert!(da_interface(&chat, &chamada("Read", Some("tela.png"), false, &[])).is_empty());
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn a_foto_que_falta_tem_nome() {
        assert_eq!(nome_da_foto("/tmp/obr/cel%20antes.jpg", ""), "cel antes.jpg");
        assert_eq!(nome_da_foto("/tmp/a.jpg", " A tela "), "A tela");
        assert_eq!(nome_da_foto("https://loja.com/fotos/mesa.jpg?v=2", ""), "mesa.jpg");
        assert_eq!(nome_da_foto("https://www.loja.com/", ""), "loja.com");
        assert_eq!(nome_da_foto("https://loja.com/imagem/123", ""), "loja.com");
    }

    #[test]
    fn o_texto_que_chega_nao_mostra_imagem_pela_metade() {
        let casos = [
            ("Olha:\n\n![a tela](/x/a.png)\n\nMudou.", "Olha:\n\n\n\nMudou."),
            ("Olha ![a te", "Olha "),
            ("Olha ![a tela](/x/a.p", "Olha "),
            ("use `![](a.png)` aqui", "use `![](a.png)` aqui"),
            ("um ![ solto\ne o resto", "um ![ solto\ne o resto"),
            ("sem imagem", "sem imagem"),
        ];
        for (texto, esperado) in casos {
            assert_eq!(sem_imagens_ao_vivo(texto), esperado, "{texto}");
        }
    }

    #[test]
    fn na_fileira_todas_ganham_legenda_quando_uma_tem() {
        let (a, b) = (PathBuf::from("/x/inicio.png"), PathBuf::from("/x/celular.png"));
        let lista = vec![(a.clone(), "Início".to_string()), (b.clone(), "Celular".to_string())];
        assert_eq!(legendas_da_fileira(&lista), [Some("Início".to_string()), Some("Celular".to_string())]);
        let sem_alt = vec![(a.clone(), "Início".to_string()), (b.clone(), String::new())];
        assert_eq!(legendas_da_fileira(&sem_alt)[1].as_deref(), Some("celular.png"));
        // Nenhuma com legenda: continuam sem, e a sozinha segue a regra dela.
        let nenhuma = vec![(a.clone(), String::new()), (b.clone(), "celular".to_string())];
        assert_eq!(legendas_da_fileira(&nenhuma), [None, None]);
        assert_eq!(legendas_da_fileira(&[(b, "Celular".to_string())]), [None]);
    }

    fn chamada(nome: &str, arquivo: Option<&str>, erro: bool, imagens: &[&Path]) -> Item {
        Item::Ferramenta {
            id: "t1".into(),
            nome: nome.into(),
            resumo: nome.into(),
            resultado: Some(String::new()),
            erro,
            em: 0,
            detalhe: None,
            arquivo: arquivo.map(str::to_string),
            sub: None,
            mudanca: None,
            imagens: imagens.iter().map(|c| c.to_path_buf()).collect(),
            durou: 0,
        }
    }

    #[test]
    fn as_imagens_da_chamada_sao_a_do_disco_ou_as_guardadas() {
        let pasta = std::env::temp_dir().join(format!("vitral-img-{}", crate::modelo::novo_id()));
        std::fs::create_dir_all(pasta.join("guardadas")).unwrap();
        let (um, dois) = (pasta.join("guardadas").join("um.png"), pasta.join("guardadas").join("dois.png"));
        for caminho in [&um, &dois, &pasta.join("print.png")] {
            std::fs::write(caminho, b"\x89PNG\r\n\x1a\n").unwrap();
        }

        // O print de um MCP: não há arquivo da chamada, só o que o resultado trouxe, na ordem.
        let do_mcp = chamada("mcp__chrome-devtools__take_screenshot", None, false, &[&um, &dois]);
        assert_eq!(da_chamada(&do_mcp, &pasta), vec![um.clone(), dois.clone()]);

        // O Read de uma imagem que está no disco: a do disco, uma vez só.
        let leu = chamada("Read", Some("print.png"), false, &[&um]);
        assert_eq!(da_chamada(&leu, &pasta), vec![pasta.join("print.png")]);
        // O arquivo saiu do disco: fica a que o Vitral guardou.
        let leu_e_sumiu = chamada("Read", Some("sumiu.png"), false, &[&um]);
        assert_eq!(da_chamada(&leu_e_sumiu, &pasta), vec![um.clone()]);
        // Sem nada guardado (as conversas de antes), a imagem que saiu do disco não aparece,
        // como sempre foi (`links_arquivo::resolver` só devolve o que está lá).
        let antiga = chamada("Read", Some("sumiu.png"), false, &[]);
        assert!(da_chamada(&antiga, &pasta).is_empty());

        // O que não tem imagem: outro tipo de arquivo, a leitura que falhou, outro item.
        assert!(da_chamada(&chamada("Read", Some("notas.md"), false, &[]), &pasta).is_empty());
        assert!(da_chamada(&chamada("Read", Some("print.png"), true, &[]), &pasta).is_empty());
        assert!(da_chamada(&Item::Assistente { texto: "![](print.png)".into(), em: 0 }, &pasta).is_empty());
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn anexo_que_sumiu_nao_tem_tamanho() {
        let pasta = std::env::temp_dir().join(format!("vitral-img-{}", crate::modelo::novo_id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let imagem = pasta.join("a.png");
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend([0, 0, 0, 13]);
        png.extend(b"IHDR");
        png.extend(40u32.to_be_bytes());
        png.extend(20u32.to_be_bytes());
        std::fs::write(&imagem, &png).unwrap();
        let lido = ler(&imagem);
        assert!(lido.existe);
        assert_eq!(lido.medidas, Some((40, 20)));
        assert_eq!(lido.detalhe(), "40 × 20 · 24 B");
        assert!(lido.abre);
        assert_eq!(ler(&pasta.join("nao-existe.png")), Anexo::default());
        // O nome diz que é imagem, e o conteúdo não.
        std::fs::write(pasta.join("falsa.png"), b"senha=123").unwrap();
        assert!(!ler(&pasta.join("falsa.png")).abre);
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn a_imagem_gravada_por_cima_e_lida_de_novo() {
        let pasta = std::env::temp_dir().join(format!("vitral-img-{}", crate::modelo::novo_id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let imagem = pasta.join("grafico.png");
        let gravar = |largura: u32| image::RgbImage::from_pixel(largura, 20, image::Rgb([9, 9, 9])).save(&imagem).unwrap();
        gravar(40);
        let antes = anexo(&imagem);
        assert_eq!(antes.medidas, Some((40, 20)));
        gravar(60);
        // Dentro do segundo vale o que se leu; depois dele, o arquivo de agora.
        assert_eq!(anexo(&imagem), antes);
        LIDOS.with_borrow_mut(|lidos| lidos.get_mut(&imagem).unwrap().0 -= VALIDADE);
        let depois = anexo(&imagem);
        assert_eq!(depois.medidas, Some((60, 20)));
        assert_ne!(depois.versao, antes.versao);
        // A cópia que o Vitral guarda tem o nome do conteúdo: mostrada de novo, ela é a mesma.
        let bytes = std::fs::read(&imagem).unwrap();
        let copia = crate::imagens_recebidas::guardar(&pasta, &crate::imagens_recebidas::ImagemRecebida { extensao: "png", bytes }).unwrap();
        let guardada = versao(&copia);
        std::fs::File::options().write(true).open(&copia).unwrap().set_modified(std::time::UNIX_EPOCH + VALIDADE).unwrap();
        assert_eq!((versao(&copia), guardada > 0), (guardada, true));
        let _ = std::fs::remove_dir_all(&pasta);
    }
}
