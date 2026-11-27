//! O navegador embutido (dono, 27/11/2026: "usa o navegador embutido", na conversa do time de
//! bots): uma página que você vê dentro do Vitral e que os chats e os bots abrem, leem, clicam e
//! preenchem pelas ferramentas `navegador_*`.
//!
//! O Vitral não tem um motor de páginas dentro dele, e o GPUI não embute uma webview no Wayland.
//! Então o navegador é um Chromium que já está no computador (Chrome, Chromium, Edge, Brave ou
//! Helium), aberto sem janela e com um perfil só do Vitral (sem os seus logins), comandado pelo
//! protocolo de depuração dele (CDP) num WebSocket local. O que aparece na tela do Vitral é a
//! foto da página, tirada a cada instante, e o clique, a roda e o teclado de lá vão para a
//! página. Uma página só, de todos os chats.
//!
//! Tudo roda numa thread própria (`Navegador::novo`): a janela e o motor só mandam pedidos e leem
//! o estado. O navegador sobe no primeiro pedido e morre com o Vitral (`processos::Escopo`).

use std::{
    io::{self, Read, Write},
    net::TcpStream,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use serde_json::{Value, json};

/// O tamanho da página, em pontos dela: fixo, para o que os agentes veem não depender do
/// tamanho da janela do Vitral.
pub const LARGURA: u32 = 1280;
pub const ALTURA: u32 = 800;
/// De quanto em quanto tempo a foto da página é tirada, com alguém olhando.
const ENTRE_FOTOS: Duration = Duration::from_millis(500);
/// Quanto uma página pode demorar para carregar antes de a ferramenta responder assim mesmo.
const ESPERA_DA_PAGINA: Duration = Duration::from_secs(15);
/// Quanto do texto da página vai para o agente.
const TEXTO_DA_PAGINA: usize = 12_000;

// ---------- o WebSocket ----------

/// Um quadro de WebSocket do cliente (sempre com máscara, como a norma pede).
fn montar_quadro(codigo: u8, dados: &[u8], mascara: [u8; 4]) -> Vec<u8> {
    let mut quadro = vec![0x80 | codigo];
    match dados.len() {
        n if n < 126 => quadro.push(0x80 | n as u8),
        n if n <= 0xffff => {
            quadro.push(0x80 | 126);
            quadro.extend_from_slice(&(n as u16).to_be_bytes());
        }
        n => {
            quadro.push(0x80 | 127);
            quadro.extend_from_slice(&(n as u64).to_be_bytes());
        }
    }
    quadro.extend_from_slice(&mascara);
    quadro.extend(dados.iter().enumerate().map(|(i, b)| b ^ mascara[i % 4]));
    quadro
}

/// Lê um quadro: se é o último da mensagem, o código e os dados (já sem a máscara, se houver).
fn ler_quadro(leitor: &mut impl Read) -> io::Result<(bool, u8, Vec<u8>)> {
    let mut cabeca = [0u8; 2];
    leitor.read_exact(&mut cabeca)?;
    let (fim, codigo, com_mascara) = (cabeca[0] & 0x80 != 0, cabeca[0] & 0x0f, cabeca[1] & 0x80 != 0);
    let tamanho = match cabeca[1] & 0x7f {
        126 => {
            let mut n = [0u8; 2];
            leitor.read_exact(&mut n)?;
            u64::from(u16::from_be_bytes(n))
        }
        127 => {
            let mut n = [0u8; 8];
            leitor.read_exact(&mut n)?;
            u64::from_be_bytes(n)
        }
        n => u64::from(n),
    };
    // Uma foto de página passa de 1 MB em base64; acima de 64 MB é lixo.
    if tamanho > 64 << 20 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "quadro grande demais"));
    }
    let mut mascara = [0u8; 4];
    if com_mascara {
        leitor.read_exact(&mut mascara)?;
    }
    let mut dados = vec![0u8; tamanho as usize];
    leitor.read_exact(&mut dados)?;
    if com_mascara {
        dados.iter_mut().enumerate().for_each(|(i, b)| *b ^= mascara[i % 4]);
    }
    Ok((fim, codigo, dados))
}

struct Ws {
    fluxo: TcpStream,
    /// A máscara muda a cada quadro (não precisa ser segredo, só não ser fixa).
    conta: u32,
}

impl Ws {
    fn ligar(endereco: &str) -> Result<Ws, String> {
        let resto = endereco.strip_prefix("ws://").ok_or("o endereço do navegador não é ws://")?;
        let (onde, caminho) = resto.split_once('/').unwrap_or((resto, ""));
        let mut fluxo = TcpStream::connect(onde).map_err(|e| format!("não ligou no navegador: {e}"))?;
        let _ = fluxo.set_nodelay(true);
        let _ = fluxo.set_read_timeout(Some(Duration::from_secs(30)));
        let _ = fluxo.set_write_timeout(Some(Duration::from_secs(10)));
        // Sem o cabeçalho Origin: com ele o Chromium recusa quem não está na lista dele.
        let pedido = format!(
            "GET /{caminho} HTTP/1.1\r\nHost: {onde}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
        );
        fluxo.write_all(pedido.as_bytes()).map_err(|e| e.to_string())?;
        let mut resposta = Vec::new();
        let mut byte = [0u8; 1];
        while !resposta.ends_with(b"\r\n\r\n") && resposta.len() < 8192 {
            fluxo.read_exact(&mut byte).map_err(|e| e.to_string())?;
            resposta.push(byte[0]);
        }
        if !resposta.starts_with(b"HTTP/1.1 101") {
            return Err("o navegador não aceitou a ligação".into());
        }
        Ok(Ws { fluxo, conta: 0x9e37_79b9 })
    }

    fn quadro(&mut self, codigo: u8, dados: &[u8]) -> io::Result<()> {
        self.conta = self.conta.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.fluxo.write_all(&montar_quadro(codigo, dados, self.conta.to_be_bytes()))
    }

    fn mandar(&mut self, texto: &str) -> io::Result<()> {
        self.quadro(0x1, texto.as_bytes())
    }

    /// A próxima mensagem de texto inteira (juntando os pedaços e respondendo ao ping).
    fn receber(&mut self) -> io::Result<String> {
        let mut mensagem: Vec<u8> = Vec::new();
        loop {
            let (fim, codigo, dados) = ler_quadro(&mut self.fluxo)?;
            match codigo {
                0x9 => self.quadro(0xA, &dados)?,
                0xA => {}
                0x8 => return Err(io::Error::new(io::ErrorKind::ConnectionAborted, "o navegador fechou a ligação")),
                _ => {
                    mensagem.extend_from_slice(&dados);
                    if fim {
                        return String::from_utf8(mensagem).map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "mensagem que não é texto"));
                    }
                }
            }
        }
    }
}

// ---------- o protocolo do navegador ----------

struct Cdp {
    ws: Ws,
    proximo: u64,
}

impl Cdp {
    fn chamar(&mut self, metodo: &str, parametros: Value) -> Result<Value, String> {
        self.proximo += 1;
        let id = self.proximo;
        self.ws.mandar(&json!({ "id": id, "method": metodo, "params": parametros }).to_string()).map_err(|e| e.to_string())?;
        loop {
            let texto = self.ws.receber().map_err(|e| e.to_string())?;
            let Ok(mensagem) = serde_json::from_str::<Value>(&texto) else {
                continue;
            };
            // O que não é a resposta desta chamada é evento da página: passa.
            if mensagem["id"].as_u64() != Some(id) {
                continue;
            }
            return match mensagem.get("error") {
                Some(erro) => Err(erro["message"].as_str().unwrap_or("o navegador recusou").to_string()),
                None => Ok(mensagem["result"].clone()),
            };
        }
    }

    /// Roda um trecho de JavaScript na página e devolve o valor.
    fn avaliar(&mut self, codigo: &str) -> Result<Value, String> {
        let resultado = self.chamar("Runtime.evaluate", json!({ "expression": codigo, "returnByValue": true, "awaitPromise": true }))?;
        if let Some(excecao) = resultado.get("exceptionDetails") {
            return Err(excecao["exception"]["description"].as_str().or(excecao["text"].as_str()).unwrap_or("erro na página").to_string());
        }
        Ok(resultado["result"]["value"].clone())
    }

    /// Espera a página dizer que carregou (ou o prazo).
    fn esperar_carregar(&mut self, prazo: Duration) {
        let limite = Instant::now() + prazo;
        // A navegação leva um instante para trocar o documento.
        std::thread::sleep(Duration::from_millis(250));
        while Instant::now() < limite {
            if self.avaliar("document.readyState").ok().as_ref().and_then(Value::as_str) == Some("complete") {
                return;
            }
            std::thread::sleep(Duration::from_millis(150));
        }
    }

    fn clicar(&mut self, x: f64, y: f64) -> Result<(), String> {
        self.chamar("Input.dispatchMouseEvent", json!({ "type": "mouseMoved", "x": x, "y": y }))?;
        for tipo in ["mousePressed", "mouseReleased"] {
            self.chamar("Input.dispatchMouseEvent", json!({ "type": tipo, "x": x, "y": y, "button": "left", "clickCount": 1 }))?;
        }
        Ok(())
    }

    fn tecla(&mut self, nome: &str, codigo: i64) -> Result<(), String> {
        let texto = if nome == "Enter" { "\r" } else { "" };
        self.chamar("Input.dispatchKeyEvent", json!({ "type": "keyDown", "key": nome, "code": nome, "windowsVirtualKeyCode": codigo, "text": texto }))?;
        self.chamar("Input.dispatchKeyEvent", json!({ "type": "keyUp", "key": nome, "code": nome, "windowsVirtualKeyCode": codigo }))?;
        Ok(())
    }

    /// A foto do que está à vista, em PNG.
    fn fotografar(&mut self) -> Result<Vec<u8>, String> {
        let foto = self.chamar("Page.captureScreenshot", json!({ "format": "png" }))?;
        crate::imagens_recebidas::decodificar(foto["data"].as_str().unwrap_or_default()).filter(|b| !b.is_empty()).ok_or_else(|| "a foto da página veio vazia".to_string())
    }

    /// O título, o endereço, o texto e o que dá para clicar ou preencher (numerado).
    fn ler(&mut self) -> Result<String, String> {
        let lido = self.avaliar(LER_A_PAGINA)?;
        let dados: Value = serde_json::from_str(lido.as_str().unwrap_or("{}")).unwrap_or_default();
        Ok(leitura_em_texto(&dados))
    }

    /// O centro do elemento que `alvo` cita (o número da leitura, um seletor CSS ou o texto dele).
    fn achar(&mut self, alvo: &str) -> Result<(f64, f64), String> {
        let codigo = format!("({ACHAR_NA_PAGINA})({})", serde_json::to_string(alvo).unwrap_or_else(|_| "\"\"".into()));
        let achado = self.avaliar(&codigo)?;
        let ponto: Value = achado.as_str().and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default();
        match (ponto["x"].as_f64(), ponto["y"].as_f64()) {
            (Some(x), Some(y)) => Ok((x, y)),
            _ => Err(format!("Não achei \"{alvo}\" na página. Use navegador_ler para ver os números do que dá para clicar.")),
        }
    }
}

/// Numera o que dá para clicar ou preencher (o número fica no elemento, em `data-vitral`) e devolve
/// o título, o endereço e o texto da página.
const LER_A_PAGINA: &str = r#"(() => {
  const visivel = e => { const r = e.getBoundingClientRect(); const s = getComputedStyle(e); return r.width > 2 && r.height > 2 && s.visibility !== 'hidden' && s.display !== 'none'; };
  document.querySelectorAll('[data-vitral]').forEach(e => e.removeAttribute('data-vitral'));
  const itens = []; let n = 0;
  for (const e of document.querySelectorAll('a[href], button, input, textarea, select, [role=button], [role=link], [onclick]')) {
    if (n >= 150 || !visivel(e) || e.type === 'hidden') continue;
    n += 1; e.setAttribute('data-vitral', n);
    const tipo = e.tagName.toLowerCase() + (e.type && e.tagName !== 'A' ? ':' + e.type : '');
    const nome = (e.innerText || e.value || e.placeholder || e.getAttribute('aria-label') || e.title || e.name || '').trim().replace(/\s+/g, ' ').slice(0, 80);
    itens.push('[' + n + '] ' + tipo + ' ' + nome);
  }
  return JSON.stringify({ titulo: document.title, url: location.href, texto: (document.body ? document.body.innerText : '').slice(0, 40000), itens });
})()"#;

/// Acha o elemento pelo número da leitura, por um seletor CSS ou pelo texto, traz para a vista e
/// devolve o centro dele.
const ACHAR_NA_PAGINA: &str = r#"(alvo) => {
  let e = null;
  if (/^\d+$/.test(alvo.trim())) e = document.querySelector('[data-vitral="' + alvo.trim() + '"]');
  if (!e) { try { e = document.querySelector(alvo); } catch (_) {} }
  if (!e) {
    const t = alvo.trim().toLowerCase();
    const nome = x => (x.innerText || x.value || x.placeholder || x.getAttribute('aria-label') || '').trim().toLowerCase();
    const todos = [...document.querySelectorAll('a, button, input, textarea, select, [role=button], [role=link], label, summary')];
    e = todos.find(x => nome(x) === t) || todos.find(x => nome(x).includes(t));
  }
  if (!e) return null;
  e.scrollIntoView({ block: 'center', inline: 'center' });
  const r = e.getBoundingClientRect();
  return JSON.stringify({ x: r.left + r.width / 2, y: r.top + r.height / 2 });
}"#;

/// A leitura da página como o agente a recebe.
pub fn leitura_em_texto(dados: &Value) -> String {
    let texto: String = dados["texto"].as_str().unwrap_or_default().trim().chars().take(TEXTO_DA_PAGINA).collect();
    let mut leitura = format!("Título: {}\nEndereço: {}\n\n{texto}", dados["titulo"].as_str().unwrap_or_default(), dados["url"].as_str().unwrap_or_default());
    if dados["texto"].as_str().is_some_and(|t| t.trim().chars().count() > TEXTO_DA_PAGINA) {
        leitura.push_str("\n(o texto continua: role a página ou abra o endereço de uma parte dela)");
    }
    let itens: Vec<&str> = dados["itens"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    if !itens.is_empty() {
        leitura.push_str("\n\nO que dá para clicar ou preencher (use o número em navegador_clicar e navegador_digitar):\n");
        leitura.push_str(&itens.join("\n"));
    }
    leitura
}

/// O endereço que a pessoa (ou o agente) escreveu, completo: com `https://` quando falta, ou uma
/// busca quando não é endereço. Só páginas da web: `None` para `file:`, `chrome:` e parecidos.
pub fn endereco_completo(texto: &str) -> Option<String> {
    let texto = texto.trim();
    if texto.is_empty() {
        return None;
    }
    if texto == "about:blank" || texto.starts_with("http://") || texto.starts_with("https://") {
        return Some(texto.to_string());
    }
    if texto.contains("://") || texto.split_once(':').is_some_and(|(esquema, resto)| !esquema.contains('.') && !resto.starts_with(char::is_numeric) && !esquema.eq_ignore_ascii_case("localhost")) {
        return None;
    }
    let parece_endereco = !texto.contains(char::is_whitespace) && (texto.contains('.') || texto.starts_with("localhost"));
    if parece_endereco {
        let local = texto.starts_with("localhost") || texto.starts_with("127.") || texto.starts_with("192.168.");
        return Some(format!("{}://{texto}", if local { "http" } else { "https" }));
    }
    let busca: String = texto.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    Some(format!("https://duckduckgo.com/?q={busca}"))
}

// ---------- achar e abrir o navegador ----------

/// Os nomes pelos quais um Chromium costuma estar no PATH.
const PROGRAMAS: [&str; 8] = ["chromium", "chromium-browser", "google-chrome", "google-chrome-stable", "brave-browser", "microsoft-edge", "microsoft-edge-stable", "helium"];

/// O Chromium que há no computador: o de `VITRAL_NAVEGADOR`, um do PATH, ou o do lugar de costume
/// no Windows e no macOS.
pub fn achar_programa() -> Option<PathBuf> {
    if let Some(escolhido) = std::env::var_os("VITRAL_NAVEGADOR").map(PathBuf::from).filter(|p| p.is_file()) {
        return Some(escolhido);
    }
    let do_path = std::env::var_os("PATH").and_then(|path| {
        let pastas: Vec<PathBuf> = std::env::split_paths(&path).collect();
        PROGRAMAS.iter().find_map(|nome| pastas.iter().map(|p| p.join(format!("{nome}{}", std::env::consts::EXE_SUFFIX))).find(|p| p.is_file()))
    });
    do_path.or_else(|| {
        let mut lugares: Vec<PathBuf> = Vec::new();
        for raiz in ["ProgramFiles", "ProgramFiles(x86)", "LocalAppData"].iter().filter_map(std::env::var_os) {
            let raiz = PathBuf::from(raiz);
            lugares.push(raiz.join("Google/Chrome/Application/chrome.exe"));
            lugares.push(raiz.join("Microsoft/Edge/Application/msedge.exe"));
            lugares.push(raiz.join("BraveSoftware/Brave-Browser/Application/brave.exe"));
        }
        lugares.push("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome".into());
        lugares.push("/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge".into());
        lugares.into_iter().find(|p| p.is_file())
    })
}

/// Um GET simples no servidor de depuração do navegador (local, sem TLS): o corpo da resposta.
fn pegar(porta: u16, caminho: &str) -> Result<String, String> {
    let mut fluxo = TcpStream::connect(("127.0.0.1", porta)).map_err(|e| e.to_string())?;
    let _ = fluxo.set_read_timeout(Some(Duration::from_secs(5)));
    write!(fluxo, "GET {caminho} HTTP/1.1\r\nHost: 127.0.0.1:{porta}\r\nConnection: close\r\n\r\n").map_err(|e| e.to_string())?;
    let mut resposta = String::new();
    let _ = fluxo.read_to_string(&mut resposta);
    resposta.split_once("\r\n\r\n").map(|(_, corpo)| corpo.to_string()).ok_or_else(|| "resposta sem corpo".to_string())
}

/// O navegador aberto: o processo, o escopo que o derruba e a ligação com a página.
struct Sessao {
    filho: std::process::Child,
    escopo: crate::processos::Escopo,
    cdp: Cdp,
}

impl Sessao {
    /// O processo do navegador já saiu (caiu, ou alguém o fechou).
    fn morreu(&mut self) -> bool {
        !matches!(self.filho.try_wait(), Ok(None))
    }
}

impl Drop for Sessao {
    fn drop(&mut self) {
        self.escopo.matar();
    }
}

fn abrir_sessao(perfil: &Path) -> Result<Sessao, String> {
    let programa = achar_programa().ok_or("Não achei um navegador para usar: instale o Chrome, o Chromium, o Edge ou o Brave.")?;
    std::fs::create_dir_all(perfil).map_err(|e| format!("{}: {e}", perfil.display()))?;
    let marca = perfil.join("DevToolsActivePort");
    let _ = std::fs::remove_file(&marca);
    let mut comando = crate::processos::comando(&programa, "navegador");
    comando
        .arg("--headless=new")
        .arg("--remote-debugging-port=0")
        .arg(format!("--user-data-dir={}", perfil.display()))
        .arg(format!("--window-size={LARGURA},{ALTURA}"))
        .args(["--no-first-run", "--no-default-browser-check", "--hide-scrollbars", "--disable-gpu", "about:blank"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let (mut filho, escopo) = crate::processos::abrir(comando).map_err(|e| format!("O navegador não abriu ({}): {e}", programa.display()))?;
    // A partir daqui o escopo derruba o navegador se algo falhar.
    let aberto = (|| {
        // O navegador escreve a porta no perfil quando o servidor de depuração sobe.
        let limite = Instant::now() + Duration::from_secs(20);
        let porta = loop {
            let lida = std::fs::read_to_string(&marca).ok().and_then(|t| t.lines().next().and_then(|l| l.trim().parse::<u16>().ok()));
            if let Some(porta) = lida {
                break porta;
            }
            if Instant::now() > limite || !matches!(filho.try_wait(), Ok(None)) {
                return Err("O navegador abriu mas não respondeu.".to_string());
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        let alvos: Value = serde_json::from_str(&pegar(porta, "/json/list")?).map_err(|e| e.to_string())?;
        let pagina = alvos.as_array().and_then(|a| a.iter().find(|alvo| alvo["type"] == "page")).and_then(|alvo| alvo["webSocketDebuggerUrl"].as_str()).ok_or("O navegador abriu sem nenhuma página.")?;
        let mut cdp = Cdp { ws: Ws::ligar(pagina)?, proximo: 0 };
        cdp.chamar("Page.enable", json!({}))?;
        cdp.chamar("Emulation.setDeviceMetricsOverride", json!({ "width": LARGURA, "height": ALTURA, "deviceScaleFactor": 1, "mobile": false }))?;
        // Sem janela, o Chromium se apresenta como "HeadlessChrome", e há loja que responde 401 a
        // isso (a do dono respondeu, em 27/11/2026): ele se apresenta como o navegador que é.
        if let Some(agente) = cdp.chamar("Browser.getVersion", json!({})).ok().and_then(|v| v["userAgent"].as_str().map(|a| a.replace("HeadlessChrome", "Chrome"))) {
            cdp.chamar("Emulation.setUserAgentOverride", json!({ "userAgent": agente }))?;
        }
        Ok(cdp)
    })();
    match aberto {
        Ok(cdp) => Ok(Sessao { filho, escopo, cdp }),
        Err(erro) => {
            escopo.matar();
            Err(erro)
        }
    }
}

// ---------- a thread e o que a janela vê ----------

/// A resposta de uma ferramenta: o texto para o agente, ou o erro.
pub type AoResponder = Box<dyn FnOnce(Result<String, String>) + Send>;

pub enum Pedido {
    Abrir(String),
    Voltar,
    Avancar,
    Recarregar,
    Clique { x: f32, y: f32 },
    Rolar { x: f32, y: f32, dy: f32 },
    Texto(String),
    Tecla(&'static str, i64),
    /// Uma ferramenta `navegador_*` de um chat.
    Ferramenta { nome: String, argumentos: Value, responder: AoResponder },
}

/// A foto da página, pronta para a tela: BGRA de `largura` por `altura`.
#[derive(Clone)]
pub struct Foto {
    pub versao: u64,
    pub largura: u32,
    pub altura: u32,
    pub bgra: Arc<Vec<u8>>,
}

#[derive(Clone, Default)]
pub struct Estado {
    pub url: String,
    pub titulo: String,
    pub foto: Option<Foto>,
    pub erro: Option<String>,
}

pub struct Navegador {
    pedidos: mpsc::Sender<Pedido>,
    estado: Arc<Mutex<Estado>>,
    olhando: Arc<AtomicBool>,
}

impl Navegador {
    /// O navegador do Vitral: `perfil` é a pasta do perfil dele, e `capturas`, onde as fotos que os
    /// agentes pedem ficam gravadas. Nada abre ainda: o Chromium sobe no primeiro pedido.
    pub fn novo(perfil: PathBuf, capturas: PathBuf) -> Navegador {
        let (pedidos, fila) = mpsc::channel::<Pedido>();
        let (estado, olhando) = (Arc::new(Mutex::new(Estado::default())), Arc::new(AtomicBool::new(false)));
        let (do_fio, olhando_no_fio) = (estado.clone(), olhando.clone());
        let _ = std::thread::Builder::new().name("vitral-navegador".into()).spawn(move || {
            let mut sessao: Option<Sessao> = None;
            let (mut versao, mut capturas_feitas) = (0u64, 0u32);
            loop {
                let olhando = olhando_no_fio.load(Ordering::Relaxed);
                let pedido = match fila.recv_timeout(if olhando { ENTRE_FOTOS } else { Duration::from_secs(5) }) {
                    Ok(pedido) => Some(pedido),
                    Err(mpsc::RecvTimeoutError::Timeout) => None,
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                };
                if let Some(pedido) = pedido {
                    // O navegador sobe no primeiro pedido, e de novo se tiver caído.
                    if sessao.as_mut().is_none_or(Sessao::morreu) {
                        sessao = None;
                        match abrir_sessao(&perfil) {
                            Ok(nova) => {
                                sessao = Some(nova);
                                do_fio.lock().unwrap_or_else(|e| e.into_inner()).erro = None;
                            }
                            Err(erro) => {
                                do_fio.lock().unwrap_or_else(|e| e.into_inner()).erro = Some(erro.clone());
                                if let Pedido::Ferramenta { responder, .. } = pedido {
                                    responder(Err(erro));
                                }
                                continue;
                            }
                        }
                    }
                    let Some(aberta) = sessao.as_mut() else { continue };
                    if let Err(erro) = atender(&mut aberta.cdp, pedido, &capturas, &mut capturas_feitas) {
                        // A ligação caiu: a próxima vez abre de novo.
                        do_fio.lock().unwrap_or_else(|e| e.into_inner()).erro = Some(erro);
                        sessao = None;
                        continue;
                    }
                }
                // A foto e o endereço de agora, para a tela (só com alguém olhando).
                if let Some(aberta) = sessao.as_mut().filter(|_| olhando_no_fio.load(Ordering::Relaxed)) {
                    let foto = aberta.cdp.fotografar().ok().and_then(|png| image::load_from_memory_with_format(&png, image::ImageFormat::Png).ok()).map(|imagem| {
                        let mut rgba = imagem.to_rgba8();
                        rgba.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
                        versao += 1;
                        Foto { versao, largura: rgba.width(), altura: rgba.height(), bgra: Arc::new(rgba.into_raw()) }
                    });
                    let onde: Value = aberta.cdp.avaliar("JSON.stringify([location.href, document.title])").ok().and_then(|v| v.as_str().and_then(|t| serde_json::from_str(t).ok())).unwrap_or_default();
                    let mut estado = do_fio.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(foto) = foto {
                        estado.foto = Some(foto);
                    }
                    estado.url = onde[0].as_str().unwrap_or_default().to_string();
                    estado.titulo = onde[1].as_str().unwrap_or_default().to_string();
                }
            }
        });
        Navegador { pedidos, estado, olhando }
    }

    pub fn pedir(&self, pedido: Pedido) {
        if let Err(mpsc::SendError(Pedido::Ferramenta { responder, .. })) = self.pedidos.send(pedido) {
            responder(Err("O navegador do Vitral parou.".into()));
        }
    }

    pub fn estado(&self) -> Estado {
        self.estado.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Há uma tela mostrando a página: as fotos só são tiradas enquanto houver.
    pub fn olhar(&self, sim: bool) {
        self.olhando.store(sim, Ordering::Relaxed);
    }
}

/// Atende um pedido. O erro é da ligação com o navegador (a sessão não serve mais); o erro de uma
/// ferramenta vai para quem a chamou.
fn atender(cdp: &mut Cdp, pedido: Pedido, capturas: &Path, capturas_feitas: &mut u32) -> Result<(), String> {
    match pedido {
        Pedido::Abrir(texto) => {
            if let Some(url) = endereco_completo(&texto) {
                cdp.chamar("Page.navigate", json!({ "url": url }))?;
                cdp.esperar_carregar(Duration::from_secs(8));
            }
        }
        Pedido::Voltar => {
            cdp.avaliar("history.back()")?;
            cdp.esperar_carregar(Duration::from_secs(4));
        }
        Pedido::Avancar => {
            cdp.avaliar("history.forward()")?;
            cdp.esperar_carregar(Duration::from_secs(4));
        }
        Pedido::Recarregar => {
            cdp.chamar("Page.reload", json!({}))?;
            cdp.esperar_carregar(Duration::from_secs(8));
        }
        Pedido::Clique { x, y } => {
            cdp.clicar(f64::from(x), f64::from(y))?;
            std::thread::sleep(Duration::from_millis(150));
        }
        Pedido::Rolar { x, y, dy } => {
            cdp.chamar("Input.dispatchMouseEvent", json!({ "type": "mouseWheel", "x": x, "y": y, "deltaX": 0, "deltaY": dy }))?;
        }
        Pedido::Texto(texto) => {
            cdp.chamar("Input.insertText", json!({ "text": texto }))?;
        }
        Pedido::Tecla(nome, codigo) => cdp.tecla(nome, codigo)?,
        Pedido::Ferramenta { nome, argumentos, responder } => {
            let resultado = ferramenta(cdp, &nome, &argumentos, capturas, capturas_feitas);
            // A ligação continua boa se o próximo comando simples passa; o erro vai ao agente.
            let viva = cdp.avaliar("1").is_ok();
            responder(resultado);
            if !viva {
                return Err("O navegador parou de responder.".into());
            }
        }
    }
    Ok(())
}

/// Uma ferramenta `navegador_*`: o que ela devolve ao agente.
fn ferramenta(cdp: &mut Cdp, nome: &str, a: &Value, capturas: &Path, capturas_feitas: &mut u32) -> Result<String, String> {
    let texto = |chave: &str| a[chave].as_str().unwrap_or_default().trim().to_string();
    match nome {
        "navegador_abrir" => {
            let url = endereco_completo(&texto("url")).ok_or("Só abro páginas da web (http ou https).")?;
            cdp.chamar("Page.navigate", json!({ "url": url }))?;
            cdp.esperar_carregar(ESPERA_DA_PAGINA);
            cdp.ler()
        }
        "navegador_ler" => cdp.ler(),
        "navegador_clicar" => {
            let (x, y) = cdp.achar(&texto("alvo"))?;
            cdp.clicar(x, y)?;
            cdp.esperar_carregar(Duration::from_secs(6));
            cdp.ler()
        }
        "navegador_digitar" => {
            let (x, y) = cdp.achar(&texto("alvo"))?;
            cdp.clicar(x, y)?;
            // O que já estava no campo sai: o texto novo entra no lugar.
            cdp.avaliar("(() => { const e = document.activeElement; if (e && e.select) e.select(); })()")?;
            cdp.chamar("Input.insertText", json!({ "text": a["texto"].as_str().unwrap_or_default() }))?;
            if a["enter"].as_bool().unwrap_or(false) {
                cdp.tecla("Enter", 13)?;
                cdp.esperar_carregar(Duration::from_secs(8));
            }
            cdp.ler()
        }
        "navegador_captura" => {
            let png = cdp.fotografar()?;
            std::fs::create_dir_all(capturas).map_err(|e| format!("{}: {e}", capturas.display()))?;
            // Dez arquivos que se revezam: as capturas não se acumulam no disco.
            *capturas_feitas = *capturas_feitas % 10 + 1;
            let arquivo = capturas.join(format!("pagina-{capturas_feitas}.png"));
            std::fs::write(&arquivo, png).map_err(|e| format!("{}: {e}", arquivo.display()))?;
            Ok(format!("A foto da página está em {}. Abra a imagem com a sua ferramenta de ler arquivos.", arquivo.display()))
        }
        outra => Err(format!("O navegador não tem a ferramenta {outra}.")),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_quadro_do_websocket_vai_e_volta() {
        for tamanho in [0usize, 5, 125, 126, 300, 70_000] {
            let dados: Vec<u8> = (0..tamanho).map(|i| (i % 251) as u8).collect();
            let quadro = montar_quadro(0x1, &dados, [0x12, 0x34, 0x56, 0x78]);
            // A máscara esconde os dados no fio, e a leitura os traz de volta.
            if tamanho > 8 {
                assert!(!quadro.windows(8).any(|j| j == &dados[..8]), "{tamanho}");
            }
            let (fim, codigo, lido) = ler_quadro(&mut quadro.as_slice()).unwrap();
            assert!(fim && codigo == 0x1 && lido == dados, "{tamanho}");
        }
        // O quadro do servidor vem sem máscara.
        let (fim, codigo, lido) = ler_quadro(&mut [0x81u8, 0x02, b'o', b'i'].as_slice()).unwrap();
        assert!(fim && codigo == 1 && lido == b"oi");
        // Um pedaço (sem o fim) e o tamanho absurdo.
        assert!(!ler_quadro(&mut [0x01u8, 0x01, b'a'].as_slice()).unwrap().0);
        assert!(ler_quadro(&mut [0x81u8, 127, 0, 0, 0, 1, 0, 0, 0, 0].as_slice()).is_err());
    }

    #[test]
    fn o_endereco_ganha_o_https_e_o_que_nao_e_endereco_vira_busca() {
        assert_eq!(endereco_completo("eitacasaperfeita.com.br").as_deref(), Some("https://eitacasaperfeita.com.br"));
        assert_eq!(endereco_completo(" https://exemplo.com/a?b=1 ").as_deref(), Some("https://exemplo.com/a?b=1"));
        assert_eq!(endereco_completo("localhost:3000/painel").as_deref(), Some("http://localhost:3000/painel"));
        assert_eq!(endereco_completo("exemplo.com:8080").as_deref(), Some("https://exemplo.com:8080"));
        assert_eq!(endereco_completo("cozinha infantil rosa").as_deref(), Some("https://duckduckgo.com/?q=cozinha%20infantil%20rosa"));
        assert_eq!(endereco_completo("about:blank").as_deref(), Some("about:blank"));
        // Só páginas da web: nada de arquivo do disco nem página interna do navegador.
        for recusado in ["file:///etc/passwd", "chrome://settings", "javascript:alert(1)", "data:text/html,oi", ""] {
            assert_eq!(endereco_completo(recusado), None, "{recusado}");
        }
    }

    #[test]
    fn a_leitura_traz_o_texto_e_os_numeros_do_que_da_para_clicar() {
        let dados = json!({ "titulo": "Loja", "url": "https://loja.exemplo/", "texto": "  Bem-vindo.\nOfertas do dia.  ", "itens": ["[1] a Entrar", "[2] input:text Buscar"] });
        let leitura = leitura_em_texto(&dados);
        assert!(leitura.starts_with("Título: Loja\nEndereço: https://loja.exemplo/\n\nBem-vindo.\nOfertas do dia."), "{leitura}");
        assert!(leitura.contains("navegador_clicar") && leitura.ends_with("[1] a Entrar\n[2] input:text Buscar"));
        // Sem nada para clicar, só o texto; o texto longo é cortado e diz que continua.
        let longa = leitura_em_texto(&json!({ "titulo": "", "url": "", "texto": "a".repeat(TEXTO_DA_PAGINA + 50), "itens": [] }));
        assert!(!longa.contains("navegador_clicar") && longa.contains("(o texto continua"));
    }

    /// Abre o navegador de verdade, uma página de dados e confere a leitura, o clique e a foto:
    /// `cargo test navegador_de_verdade -- --ignored --nocapture` (precisa de um Chromium).
    #[test]
    #[ignore]
    fn navegador_de_verdade() {
        let pasta = std::env::temp_dir().join(format!("vitral-navegador-{}", std::process::id()));
        let mut sessao = abrir_sessao(&pasta.join("perfil")).expect("o navegador");
        let pagina = "data:text/html,<title>Teste</title><h1>Oi</h1><input placeholder='Nome'><button onclick=\"document.title='Clicado '+document.querySelector('input').value\">Mandar</button>";
        sessao.cdp.chamar("Page.navigate", json!({ "url": pagina })).unwrap();
        sessao.cdp.esperar_carregar(Duration::from_secs(5));
        let leitura = sessao.cdp.ler().unwrap();
        println!("{leitura}");
        assert!(leitura.contains("Título: Teste") && leitura.contains("[1] input:text Nome") && leitura.contains("[2] button:submit Mandar"), "{leitura}");
        let mut feitas = 0;
        ferramenta(&mut sessao.cdp, "navegador_digitar", &json!({ "alvo": "1", "texto": "Victor" }), &pasta, &mut feitas).unwrap();
        let depois = ferramenta(&mut sessao.cdp, "navegador_clicar", &json!({ "alvo": "Mandar" }), &pasta, &mut feitas).unwrap();
        assert!(depois.contains("Título: Clicado Victor"), "{depois}");
        let foto = ferramenta(&mut sessao.cdp, "navegador_captura", &json!({}), &pasta, &mut feitas).unwrap();
        println!("{foto}");
        let png = std::fs::read(pasta.join("pagina-1.png")).unwrap();
        let imagem = image::load_from_memory_with_format(&png, image::ImageFormat::Png).unwrap();
        assert_eq!((imagem.width(), imagem.height()), (LARGURA, ALTURA));
        drop(sessao);
        let _ = std::fs::remove_dir_all(&pasta);
    }
}
