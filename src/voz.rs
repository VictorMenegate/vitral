//! A voz: o microfone aberto para uma mensagem falada (dono, 27/11/2026: "queria fazer ter como
//! mandar mensagem por voz e que ... aparecesse uma coisa no meio do chat que se mexesse com o
//! som"). Este módulo só ouve e mede: abre a entrada padrão do sistema (cpal: ALSA no Linux, que o
//! PipeWire atende, e WASAPI no Windows), guarda as amostras em mono e, a cada meia janela, tira o
//! volume e o espectro em `BANDAS` faixas, que é o que o círculo da conversa desenha. A
//! transcrição (o passo seguinte) parte das amostras que `Microfone::fechar` devolve.
//!
//! O fluxo de áudio do cpal não pode trocar de thread em toda plataforma: ele nasce e morre numa
//! thread só dele, e quem está de fora conversa com ela por um canal e lê o `Som` compartilhado.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU32, Ordering},
    mpsc,
};
use std::time::Duration;

use cpal::traits::{DeviceTrait as _, HostTrait as _, StreamTrait as _};
use cpal::{ErrorKind, FromSample, SampleFormat, SizedSample};

/// Quantas faixas do espectro o círculo recebe.
pub const BANDAS: usize = 48;
/// O tamanho da janela da transformada (potência de 2). A 48 kHz são 21 ms.
const JANELA: usize = 1024;
/// O teto do que se guarda de uma fala: dez minutos, na taxa do aparelho.
pub const TETO_DA_FALA: Duration = Duration::from_secs(600);
/// De onde a onde vão as faixas: abaixo é ronco de ventoinha e zumbido da rede elétrica (60 e
/// 120 Hz, que enchiam as barras sozinhos no fone Bluetooth do dono em 27/11/2026), acima a voz
/// quase não tem nada.
const GRAVE: f32 = 150.;
const AGUDO: f32 = 7000.;
/// A escala do desenho se ajusta a quem fala: o "cheio" é o mais alto que se ouviu há pouco (a
/// referência, que desce `QUEDA_DA_REFERENCIA` dB por medida quando ninguém a alcança), e o
/// "vazio" fica `ALCANCE` dB abaixo dela. Com uma escala fixa, o microfone do notebook do dono, que
/// chega saturado (pico em 0 dB, medido em 27/11/2026), deixava todas as barras cheias o tempo
/// todo, e um microfone baixo não mexeria nenhuma. A referência não desce de `CHAO_DA_REFERENCIA`:
/// o chiado de uma sala em silêncio não vira fala. Com o chão em -42 e 38 dB de alcance, um
/// zumbido de -60 dB já mexia as barras, e o dono viu "tá mexendo sim" sem voz nenhuma na
/// entrada: agora o vazio fica em -62 dB.
const ALCANCE: f32 = 32.;
const CHAO_DA_REFERENCIA: f32 = -30.;
/// Uma medida a cada meia janela (uns 10 ms a 48 kHz): 0,05 dB por medida são 5 dB por segundo.
const QUEDA_DA_REFERENCIA: f32 = 0.05;

/// O que o microfone está ouvindo agora, para quem desenha: lido de qualquer thread.
pub struct Som {
    bandas: Mutex<[f32; BANDAS]>,
    volume: AtomicU32,
    amostras: Mutex<Vec<f32>>,
    taxa: AtomicU32,
    /// O microfone parou de vez no meio da fala: a frase para a pessoa ler.
    erro: Mutex<Option<String>>,
    /// Quantos avisos o aparelho deu sem parar de gravar (uma falha de buffer, por exemplo).
    avisos: AtomicU32,
    /// O sistema trocou a entrada no meio da fala (um fone conectou), e a gravação seguiu na nova.
    trocou: AtomicBool,
    /// Já chegou algum som (acima do silêncio digital).
    ouviu: AtomicBool,
    /// Como o aparelho grava ("48000 Hz, 2 canais, F32"), para o diagnóstico.
    formato: Mutex<String>,
}

impl Default for Som {
    fn default() -> Self {
        Som {
            bandas: Mutex::new([0.; BANDAS]),
            volume: AtomicU32::new(0),
            amostras: Mutex::default(),
            taxa: AtomicU32::new(0),
            erro: Mutex::default(),
            avisos: AtomicU32::new(0),
            trocou: AtomicBool::new(false),
            ouviu: AtomicBool::new(false),
            formato: Mutex::default(),
        }
    }
}

impl Som {
    /// O volume de agora, de 0 (silêncio) a 1 (fala cheia).
    pub fn volume(&self) -> f32 {
        f32::from_bits(self.volume.load(Ordering::Relaxed))
    }

    /// O nível de cada faixa do espectro, do grave ao agudo, de 0 a 1.
    pub fn bandas(&self) -> [f32; BANDAS] {
        *self.bandas.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A taxa das amostras, em Hz (0 antes de o aparelho dizer).
    pub fn taxa(&self) -> u32 {
        self.taxa.load(Ordering::Relaxed)
    }

    /// Quantas amostras já foram guardadas.
    pub fn quantas(&self) -> usize {
        self.amostras.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    /// Uma cópia das amostras de `desde` em diante (a transcrição ao vivo lê a fala em curso).
    pub fn desde(&self, desde: usize) -> Vec<f32> {
        let guardadas = self.amostras.lock().unwrap_or_else(|e| e.into_inner());
        guardadas.get(desde..).map(<[f32]>::to_vec).unwrap_or_default()
    }

    /// Põe amostras como se o microfone as tivesse entregado (os testes da transcrição ao vivo).
    #[cfg(test)]
    pub fn alimentar(&self, amostras: &[f32], taxa: u32) {
        self.taxa.store(taxa, Ordering::Relaxed);
        self.amostras.lock().unwrap().extend_from_slice(amostras);
    }

    /// O erro que parou a gravação no meio da fala, se houve (o microfone saiu da tomada).
    pub fn erro(&self) -> Option<String> {
        self.erro.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Quantas falhas passageiras o aparelho avisou, sem parar.
    pub fn avisos(&self) -> u32 {
        self.avisos.load(Ordering::Relaxed)
    }

    /// A entrada mudou no meio da fala.
    pub fn trocou(&self) -> bool {
        self.trocou.load(Ordering::Relaxed)
    }

    /// Já chegou algum som do aparelho (o que só manda zeros nunca passa daqui).
    pub fn ouviu(&self) -> bool {
        self.ouviu.load(Ordering::Relaxed)
    }

    /// Como o aparelho grava, para o diagnóstico.
    pub fn formato(&self) -> String {
        self.formato.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// O que o aparelho avisou no meio da gravação. A troca de aparelho, a falha de buffer e a
    /// prioridade negada não param a captura (é o que o cpal diz de cada uma); a primeira versão
    /// mostrava qualquer uma como "O microfone parou", em inglês, e a frase ficava até o fim da
    /// fala com o microfone gravando (17/12/2026, a voz noutro computador do dono).
    fn avisado(&self, erro: &cpal::Error) {
        match erro.kind() {
            ErrorKind::DeviceChanged => self.trocou.store(true, Ordering::Relaxed),
            ErrorKind::Xrun | ErrorKind::RealtimeDenied => {}
            _ => {
                let mut guardado = self.erro.lock().unwrap_or_else(|e| e.into_inner());
                if guardado.is_none() {
                    *guardado = Some(frase_do_erro(erro));
                }
                return;
            }
        }
        self.avisos.fetch_add(1, Ordering::Relaxed);
    }
}

/// O erro do aparelho numa frase que diz o que fazer. O Windows nega o microfone a programas fora
/// da loja por uma chave só dele, e o erro chega como "Acesso negado" (0x80070005).
fn frase_do_erro(erro: &cpal::Error) -> String {
    let texto = erro.to_string();
    let negado = erro.kind() == ErrorKind::PermissionDenied || texto.contains("os error -2147024891") || texto.contains("0x80070005");
    if negado {
        return if cfg!(windows) {
            "O Windows não deixa o Vitral usar o microfone. Abra Configurações, Privacidade e segurança, Microfone, e ligue “Permitir que aplicativos da área de trabalho acessem o microfone”.".into()
        } else {
            "O sistema não deixa o Vitral usar o microfone. Confira a permissão do microfone.".into()
        };
    }
    match erro.kind() {
        ErrorKind::DeviceBusy => "Outro programa está usando o microfone sozinho. Feche-o e tente de novo.".into(),
        ErrorKind::DeviceNotAvailable | ErrorKind::StreamInvalidated => "O microfone foi desligado ou trocado. Confira a entrada de áudio e tente de novo.".into(),
        ErrorKind::HostUnavailable => "O serviço de áudio do sistema não está rodando.".into(),
        ErrorKind::UnsupportedConfig => "Este microfone não aceitou gravar. Escolha outra entrada de áudio.".into(),
        _ => format!("O microfone falhou: {texto}"),
    }
}

/// O que foi falado: as amostras em mono, de -1 a 1, e a taxa delas.
pub struct Gravado {
    pub amostras: Vec<f32>,
    pub taxa: u32,
}

impl Gravado {
    pub fn segundos(&self) -> f32 {
        if self.taxa == 0 { 0. } else { self.amostras.len() as f32 / self.taxa as f32 }
    }

    /// O ponto mais alto da fala, em dB em relação ao fundo de escala.
    pub fn pico_db(&self) -> f32 {
        20. * self.amostras.iter().fold(0f32, |m, a| m.max(a.abs())).max(1e-9).log10()
    }

    /// A entrada não entregou som nenhum: nem o ponto mais alto passa de `DB_DE_ENTRADA_MUDA`. É
    /// o microfone desligado no sistema ou a entrada que só manda zeros.
    pub fn mudo(&self) -> bool {
        self.pico_db() < DB_DE_ENTRADA_MUDA
    }

    /// O nível da faixa da voz (300 a 3.400 Hz, a do telefone), em dB: de cada janela, a
    /// frequência mais forte dessa faixa; do conjunto, o nível que só uma janela em dez passa
    /// (os trechos falados, sem as pausas).
    pub fn nivel_da_voz_db(&self) -> f32 {
        if self.taxa == 0 || self.amostras.len() < JANELA {
            return -180.;
        }
        let por_ponto = self.taxa as f32 / JANELA as f32;
        let (de, ate) = ((300. / por_ponto).ceil() as usize, ((3400. / por_ponto) as usize).min(JANELA / 2 - 1));
        let mut niveis: Vec<f32> = self
            .amostras
            .chunks_exact(JANELA)
            .map(|janela| 20. * espectro(janela)[de..=ate].iter().cloned().fold(0f32, f32::max).max(1e-9).log10())
            .collect();
        niveis.sort_by(f32::total_cmp);
        niveis[(niveis.len() * 9 / 10).min(niveis.len() - 1)]
    }

    /// Há voz na gravação, e não só ruído: a faixa da voz passa de `DB_DE_VOZ`.
    pub fn tem_voz(&self) -> bool {
        self.nivel_da_voz_db() > DB_DE_VOZ
    }
}

/// O mínimo da faixa da voz para haver fala. Medido em 27/11/2026: o fone Bluetooth do dono, com
/// ele falando, mandou só zumbido de 60 e 120 Hz, com a faixa da voz abaixo de -88 dB; a entrada
/// interna, estourada de ganho, mandou -34 dB só de ruído (essa passa, e a transcrição é que diz
/// que não entendeu). Uma fala baixa num microfone fraco fica acima de -55.
pub const DB_DE_VOZ: f32 = -70.;

/// Abaixo disto, no ponto mais alto, não houve som: é o silêncio digital, não uma sala quieta.
/// A primeira régua era a média da fala inteira abaixo de -52 dB, e recusava o fone Bluetooth do
/// dono com ele falando e as barras se mexendo (27/11/2026): esse microfone chega muito baixo
/// (em silêncio, -61 dB de média e -48 de pico) e a média de uma fala com pausas não passava da
/// régua. Microfone baixo não é microfone mudo: a fala sobe para o volume do modelo antes de
/// transcrever (`transcricao::no_volume_de_fala`).
pub const DB_DE_ENTRADA_MUDA: f32 = -70.;

/// Uma entrada de áudio para escolher: o id (que fica nas Configurações) e o nome.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntradaDeAudio {
    pub id: String,
    pub nome: String,
}

/// O microfone se escolhe no Vitral. No Linux não: o cpal vê os nomes do ALSA ("default",
/// "pipewire", "hw:0,0"), que não dizem nada, e quem escolhe é o painel de som do sistema.
pub const ESCOLHE_A_ENTRADA: bool = cfg!(not(target_os = "linux"));

/// As entradas de áudio do sistema. Pergunta aos drivers: pode levar um instante.
pub fn entradas() -> Vec<EntradaDeAudio> {
    if !ESCOLHE_A_ENTRADA {
        return Vec::new();
    }
    let Ok(aparelhos) = cpal::default_host().input_devices() else { return Vec::new() };
    aparelhos.filter_map(|a| Some(EntradaDeAudio { id: a.id().ok()?.to_string(), nome: nome_do_aparelho(&a)? })).collect()
}

fn nome_do_aparelho(aparelho: &cpal::Device) -> Option<String> {
    aparelho.description().ok().map(|d| d.name().to_string()).filter(|n| !n.is_empty())
}

/// A entrada `escolhida` (o id) ou, vazia ou desligada agora, a padrão do sistema.
fn aparelho_de(escolhida: &str) -> Option<cpal::Device> {
    let sistema = cpal::default_host();
    let do_id = (!escolhida.is_empty()).then(|| escolhida.parse().ok().and_then(|id| sistema.device_by_id(&id))).flatten();
    do_id.or_else(|| sistema.default_input_device())
}

/// O nome da entrada que vai ouvir, para a pessoa saber qual microfone é. No Linux o cpal só vê o
/// "default" do ALSA: quem sabe o nome é o PipeWire (`wpctl`).
fn nome_da_entrada(escolhida: &str) -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        if let Some(do_pipewire) = saida_do_wpctl().and_then(|texto| descricao_do_no(&texto)) {
            return Some(do_pipewire);
        }
    }
    nome_do_aparelho(&aparelho_de(escolhida)?)
}

/// O que o `wpctl inspect` diz da entrada padrão, com um segundo de prazo.
#[cfg(target_os = "linux")]
fn saida_do_wpctl() -> Option<String> {
    use std::io::Read as _;
    use std::process::Stdio;
    let mut comando = crate::processos::comando_leve("wpctl", "entrada-de-audio");
    comando.args(["inspect", "@DEFAULT_AUDIO_SOURCE@"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let (mut filho, escopo) = crate::processos::abrir(comando).ok()?;
    let mut saida = filho.stdout.take()?;
    let (envia, recebe) = mpsc::channel();
    std::thread::spawn(move || {
        let mut tudo = String::new();
        let _ = saida.read_to_string(&mut tudo);
        let _ = envia.send(tudo);
    });
    let tudo = recebe.recv_timeout(Duration::from_secs(1)).ok();
    escopo.matar();
    let _ = filho.wait();
    tudo
}

/// O `node.description` da saída do `wpctl inspect`.
fn descricao_do_no(texto: &str) -> Option<String> {
    let linha = texto.lines().find(|l| l.contains("node.description"))?;
    let valor = linha.split_once('=')?.1.trim().trim_matches('"').trim();
    (!valor.is_empty()).then(|| valor.to_string())
}

/// Quantas falas o registro guarda.
const FALAS_NO_REGISTRO: usize = 8;

fn arquivo_do_registro() -> Option<std::path::PathBuf> {
    Some(crate::transcricao::pasta_do_modelo()?.parent()?.join("registro.txt"))
}

/// Anota como foi uma fala (o aparelho, os níveis, o tempo; nunca o texto): é o que diz, noutro
/// computador, por que a voz não pegou. Vai no diagnóstico que a pessoa copia.
pub fn registrar(linha: &str) {
    if cfg!(test) {
        return;
    }
    let Some(arquivo) = arquivo_do_registro() else { return };
    let antes = std::fs::read_to_string(&arquivo).unwrap_or_default();
    if let Some(pasta) = arquivo.parent() {
        let _ = std::fs::create_dir_all(pasta);
    }
    let _ = std::fs::write(&arquivo, com_mais_uma(&antes, linha));
}

fn com_mais_uma(antes: &str, linha: &str) -> String {
    let mut linhas: Vec<&str> = antes.lines().collect();
    linhas.push(linha);
    let sobra = linhas.len().saturating_sub(FALAS_NO_REGISTRO);
    linhas[sobra..].join("\n") + "\n"
}

/// As últimas falas anotadas, se há.
pub fn registro() -> Option<String> {
    std::fs::read_to_string(arquivo_do_registro()?).ok().filter(|t| !t.trim().is_empty())
}

/// O microfone aberto. Soltar (ou `fechar`) fecha a entrada.
pub struct Microfone {
    parar: mpsc::Sender<()>,
    som: Arc<Som>,
    fio: Option<std::thread::JoinHandle<()>>,
    nome: Option<String>,
}

impl Microfone {
    /// Abre a entrada `escolhida` (vazia: a padrão do sistema). O erro é a frase para a pessoa
    /// ler. Espera o aparelho (um fone Bluetooth leva uns segundos para virar microfone): chamar
    /// fora da thread da janela.
    pub fn abrir(escolhida: &str) -> Result<Self, String> {
        let som = Arc::new(Som::default());
        let (parar, parou) = mpsc::channel::<()>();
        let (pronto, abriu) = mpsc::channel::<Result<(), String>>();
        let (do_fio, qual) = (som.clone(), escolhida.to_string());
        let fio = std::thread::Builder::new()
            .name("vitral-voz".into())
            .spawn(move || {
                let fluxo = match abrir_fluxo(do_fio, &qual) {
                    Ok(fluxo) => fluxo,
                    Err(erro) => {
                        let _ = pronto.send(Err(erro));
                        return;
                    }
                };
                let _ = pronto.send(Ok(()));
                // O fluxo vive enquanto ninguém mandar parar (ou soltar o canal).
                let _ = parou.recv();
                drop(fluxo);
            })
            .map_err(|e| format!("Não deu para abrir o microfone: {e}"))?;
        match abriu.recv_timeout(Duration::from_secs(12)) {
            Ok(Ok(())) => Ok(Microfone { parar, som, fio: Some(fio), nome: nome_da_entrada(escolhida) }),
            Ok(Err(erro)) => Err(erro),
            Err(_) => Err("O microfone não respondeu. Se é um fone sem fio, confira se está conectado e tente de novo.".into()),
        }
    }

    pub fn som(&self) -> Arc<Som> {
        self.som.clone()
    }

    /// O nome da entrada que está ouvindo, se o sistema disse.
    pub fn nome(&self) -> Option<&str> {
        self.nome.as_deref()
    }

    /// Fecha a entrada e devolve o que foi falado.
    pub fn fechar(mut self) -> Gravado {
        let _ = self.parar.send(());
        if let Some(fio) = self.fio.take() {
            let _ = fio.join();
        }
        let amostras = std::mem::take(&mut *self.som.amostras.lock().unwrap_or_else(|e| e.into_inner()));
        Gravado { amostras, taxa: self.som.taxa.load(Ordering::Relaxed) }
    }
}

impl Drop for Microfone {
    fn drop(&mut self) {
        let _ = self.parar.send(());
    }
}

fn abrir_fluxo(som: Arc<Som>, escolhida: &str) -> Result<cpal::Stream, String> {
    let aparelho = aparelho_de(escolhida).ok_or("Nenhum microfone encontrado. Conecte um ou ligue o do computador nas configurações de som.")?;
    let suportado = aparelho.default_input_config().map_err(|e| frase_do_erro(&e))?;
    let (formato, config) = (suportado.sample_format(), suportado.config());
    som.taxa.store(config.sample_rate, Ordering::Relaxed);
    *som.formato.lock().unwrap_or_else(|e| e.into_inner()) = format!("{} Hz, {} canais, {formato:?}", config.sample_rate, config.channels);
    // O que cada driver entrega: o Windows quase sempre F32, o ALSA direto na placa I16, I24 ou I32.
    let fluxo = match formato {
        SampleFormat::I8 => gravar_em::<i8>(&aparelho, config, som),
        SampleFormat::I16 => gravar_em::<i16>(&aparelho, config, som),
        SampleFormat::I24 => gravar_em::<cpal::I24>(&aparelho, config, som),
        SampleFormat::I32 => gravar_em::<i32>(&aparelho, config, som),
        SampleFormat::I64 => gravar_em::<i64>(&aparelho, config, som),
        SampleFormat::U8 => gravar_em::<u8>(&aparelho, config, som),
        SampleFormat::U16 => gravar_em::<u16>(&aparelho, config, som),
        SampleFormat::U24 => gravar_em::<cpal::U24>(&aparelho, config, som),
        SampleFormat::U32 => gravar_em::<u32>(&aparelho, config, som),
        SampleFormat::F32 => gravar_em::<f32>(&aparelho, config, som),
        SampleFormat::F64 => gravar_em::<f64>(&aparelho, config, som),
        outro => return Err(format!("O microfone grava num formato que o Vitral não lê ({outro:?}).")),
    }
    .map_err(|e| frase_do_erro(&e))?;
    fluxo.play().map_err(|e| frase_do_erro(&e))?;
    Ok(fluxo)
}

fn gravar_em<T>(aparelho: &cpal::Device, config: cpal::StreamConfig, som: Arc<Som>) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let canais = usize::from(config.channels).max(1);
    let mut ouvido = Ouvido::novo(som.clone(), config.sample_rate, canais);
    aparelho.build_input_stream(
        config,
        move |dados: &[T], _: &_| ouvido.receber(dados.iter().map(|a| f32::from_sample_(*a))),
        move |erro: cpal::Error| som.avisado(&erro),
        None,
    )
}

/// Qual canal do microfone vira a fala: o que tem mais som. Era a média de todos, e num notebook
/// com dois microfones em fases opostas a média cancela a voz; numa placa em que só um canal
/// grava, ela a corta pela metade a cada canal mudo. Começa pelo primeiro e só troca quando outro
/// tem bem mais (o dobro da energia), para não ficar pulando entre dois iguais.
struct Canais {
    energia: Vec<f32>,
    escolhido: usize,
}

impl Canais {
    fn novo(canais: usize) -> Self {
        Canais { energia: vec![0.; canais.max(1)], escolhido: 0 }
    }

    /// Um bloco de amostras intercaladas vira mono, pelo canal escolhido.
    fn mono(&mut self, intercaladas: impl Iterator<Item = f32>) -> Vec<f32> {
        let canais = self.energia.len();
        let todas: Vec<f32> = intercaladas.collect();
        if canais == 1 {
            return todas;
        }
        let quadros = todas.len() / canais;
        // A energia de antes pesa menos a cada bloco (some em uns dois segundos de fala).
        let guarda = 0.5f32.powf(quadros as f32 / 24_000.);
        for (c, energia) in self.energia.iter_mut().enumerate() {
            let do_bloco: f32 = todas.iter().skip(c).step_by(canais).map(|a| a * a).sum();
            *energia = *energia * guarda + do_bloco;
        }
        let (maior, energia) = self.energia.iter().copied().enumerate().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((0, 0.));
        if energia > self.energia[self.escolhido] * 2. {
            self.escolhido = maior;
        }
        todas.chunks_exact(canais).map(|quadro| quadro[self.escolhido]).collect()
    }
}

/// O que roda dentro da chamada do aparelho: junta os canais, guarda a fala e mede.
struct Ouvido {
    som: Arc<Som>,
    taxa: u32,
    canais: Canais,
    teto: usize,
    /// As últimas `JANELA` amostras, em anel, e quantas chegaram desde a última medida.
    anel: Vec<f32>,
    cabeca: usize,
    novas: usize,
    /// Os níveis de antes: cada faixa sobe na hora e desce devagar, para a barra não tremer.
    niveis: [f32; BANDAS],
    volume: f32,
    /// As referências da escala, em dB: a do espectro e a do volume.
    cheio_das_bandas: f32,
    cheio_do_volume: f32,
}

impl Ouvido {
    fn novo(som: Arc<Som>, taxa: u32, canais: usize) -> Self {
        let teto = (TETO_DA_FALA.as_secs() as usize) * taxa as usize;
        // Lugar para um minuto de saída: crescer a lista copia tudo, e isto roda na chamada do
        // aparelho, que não pode demorar.
        som.amostras.lock().unwrap_or_else(|e| e.into_inner()).reserve(taxa as usize * 60);
        Ouvido {
            som,
            taxa,
            canais: Canais::novo(canais),
            teto,
            anel: vec![0.; JANELA],
            cabeca: 0,
            novas: 0,
            niveis: [0.; BANDAS],
            volume: 0.,
            cheio_das_bandas: CHAO_DA_REFERENCIA,
            cheio_do_volume: CHAO_DA_REFERENCIA,
        }
    }

    fn receber(&mut self, intercaladas: impl Iterator<Item = f32>) {
        let mono = self.canais.mono(intercaladas);
        if mono.is_empty() {
            return;
        }
        {
            let mut guardadas = self.som.amostras.lock().unwrap_or_else(|e| e.into_inner());
            let cabe = self.teto.saturating_sub(guardadas.len()).min(mono.len());
            guardadas.extend_from_slice(&mono[..cabe]);
        }
        for amostra in mono {
            self.anel[self.cabeca] = amostra;
            self.cabeca = (self.cabeca + 1) % JANELA;
            self.novas += 1;
            if self.novas >= JANELA / 2 {
                self.novas = 0;
                self.medir();
            }
        }
    }

    fn medir(&mut self) {
        let em_ordem: Vec<f32> = (0..JANELA).map(|i| self.anel[(self.cabeca + i) % JANELA]).collect();
        let picos = picos_das_bandas(&espectro(&em_ordem), self.taxa);
        let mais_alto = picos.iter().cloned().fold(f32::MIN, f32::max);
        self.cheio_das_bandas = referencia(self.cheio_das_bandas, mais_alto);
        // Meia janela é uns 10 ms a 48 kHz: a descida de 12% por medida some em uns 200 ms.
        for (antes, pico) in self.niveis.iter_mut().zip(picos) {
            let novo = nivel_de(pico, self.cheio_das_bandas);
            *antes = if novo > *antes { novo } else { *antes * 0.88 + novo * 0.12 };
        }
        let eficaz = 20. * (em_ordem.iter().map(|a| a * a).sum::<f32>() / JANELA as f32).sqrt().max(1e-9).log10();
        if eficaz > DB_DE_ENTRADA_MUDA {
            self.som.ouviu.store(true, Ordering::Relaxed);
        }
        self.cheio_do_volume = referencia(self.cheio_do_volume, eficaz);
        let volume = nivel_de(eficaz, self.cheio_do_volume);
        self.volume = if volume > self.volume { volume } else { self.volume * 0.85 + volume * 0.15 };
        *self.som.bandas.lock().unwrap_or_else(|e| e.into_inner()) = self.niveis;
        self.som.volume.store(self.volume.to_bits(), Ordering::Relaxed);
    }
}

/// O nível (0 a 1) de uma medida em dB, na escala que termina em `cheio`.
fn nivel_de(db: f32, cheio: f32) -> f32 {
    ((db - (cheio - ALCANCE)) / ALCANCE).clamp(0., 1.)
}

/// A referência da escala depois de mais uma medida: sobe na hora até o que se ouviu, desce
/// devagar e para no chão.
fn referencia(antes: f32, agora: f32) -> f32 {
    (antes - QUEDA_DA_REFERENCIA).max(agora).max(CHAO_DA_REFERENCIA)
}

/// A amplitude de cada frequência de uma janela de `JANELA` amostras (a metade útil do
/// espectro), com a janela de Hann e na escala em que um seno de amplitude 1 dá 1.
fn espectro(amostras: &[f32]) -> Vec<f32> {
    let n = amostras.len();
    debug_assert!(n.is_power_of_two());
    let mut re: Vec<f32> = amostras
        .iter()
        .enumerate()
        .map(|(i, a)| a * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos()))
        .collect();
    let mut im = vec![0f32; n];
    transformar(&mut re, &mut im);
    // A janela de Hann tira metade da amplitude, e a energia se divide entre as duas metades.
    (0..n / 2).map(|k| (re[k] * re[k] + im[k] * im[k]).sqrt() * 4. / n as f32).collect()
}

/// A transformada rápida de Fourier no lugar (Cooley-Tukey, base 2).
fn transformar(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if j > i {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut tamanho = 2;
    while tamanho <= n {
        let angulo = -std::f32::consts::TAU / tamanho as f32;
        let (passo_re, passo_im) = (angulo.cos(), angulo.sin());
        for inicio in (0..n).step_by(tamanho) {
            let (mut w_re, mut w_im) = (1f32, 0f32);
            for k in 0..tamanho / 2 {
                let (a, b) = (inicio + k, inicio + k + tamanho / 2);
                let (t_re, t_im) = (re[b] * w_re - im[b] * w_im, re[b] * w_im + im[b] * w_re);
                (re[b], im[b]) = (re[a] - t_re, im[a] - t_im);
                (re[a], im[a]) = (re[a] + t_re, im[a] + t_im);
                (w_re, w_im) = (w_re * passo_re - w_im * passo_im, w_re * passo_im + w_im * passo_re);
            }
        }
        tamanho *= 2;
    }
}

/// Em que faixa (de 0 a `BANDAS`) cai a frequência `hz`: as faixas dividem o trecho da voz em
/// partes iguais na escala logarítmica, que é como o ouvido separa os tons.
fn banda_de(hz: f32) -> Option<usize> {
    if !(GRAVE..AGUDO).contains(&hz) {
        return None;
    }
    let posicao = (hz / GRAVE).ln() / (AGUDO / GRAVE).ln();
    Some(((posicao * BANDAS as f32) as usize).min(BANDAS - 1))
}

/// O pico de cada faixa, em dB em relação ao fundo de escala: a frequência mais forte de cada uma.
fn picos_das_bandas(espectro: &[f32], taxa: u32) -> [f32; BANDAS] {
    let mut picos = [0f32; BANDAS];
    let por_ponto = taxa as f32 / (espectro.len() * 2) as f32;
    for (k, amplitude) in espectro.iter().enumerate() {
        if let Some(banda) = banda_de(k as f32 * por_ponto) {
            picos[banda] = picos[banda].max(*amplitude);
        }
    }
    // Nos graves cada faixa é mais estreita que um ponto da transformada: a que ficou sem ponto
    // herda a vizinha de baixo, para o círculo não ter barra morta.
    let mut em_db = [0f32; BANDAS];
    let mut anterior = 0f32;
    for (db, pico) in em_db.iter_mut().zip(picos) {
        let pico = if pico > 0. { pico } else { anterior };
        anterior = pico;
        *db = 20. * pico.max(1e-9).log10();
    }
    em_db
}

#[cfg(test)]
mod testes {
    use super::*;

    fn seno(hz: f32, amplitude: f32, taxa: u32) -> Vec<f32> {
        (0..JANELA).map(|i| amplitude * (std::f32::consts::TAU * hz * i as f32 / taxa as f32).sin()).collect()
    }

    #[test]
    fn um_tom_acende_a_faixa_dele_e_o_silencio_nenhuma() {
        let taxa = 48_000;
        let picos = picos_das_bandas(&espectro(&seno(1000., 0.5, taxa)), taxa);
        let mais_forte = picos.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
        assert_eq!(Some(mais_forte), banda_de(1000.));
        // Meia amplitude são -6 dB (o tom entre dois pontos da transformada perde até 1,4 dB).
        assert!((picos[mais_forte] + 6.).abs() < 1.5, "pico {}", picos[mais_forte]);
        // Na escala que termina no próprio tom, a faixa dele está cheia e as de longe, vazias.
        assert_eq!(nivel_de(picos[mais_forte], picos[mais_forte]), 1.);
        assert_eq!(nivel_de(picos[banda_de(5000.).unwrap()], picos[mais_forte]), 0.);
        // O silêncio não acende nada nem na escala mais baixa.
        let mudo = picos_das_bandas(&espectro(&vec![0.; JANELA]), taxa);
        assert!(mudo.iter().all(|db| nivel_de(*db, CHAO_DA_REFERENCIA) == 0.));
    }

    #[test]
    fn a_escala_se_ajusta_a_quem_fala() {
        // Sobe na hora até o mais alto, desce devagar e para no chão.
        assert_eq!(referencia(CHAO_DA_REFERENCIA, -3.), -3.);
        assert_eq!(referencia(-3., -30.), -3. - QUEDA_DA_REFERENCIA);
        assert_eq!(referencia(CHAO_DA_REFERENCIA, -90.), CHAO_DA_REFERENCIA);
        // Um microfone saturado e um baixo dão o mesmo desenho para a mesma fala: o tom forte
        // enche, e o que está 19 dB abaixo dele fica na metade.
        for cheio in [0., -30.] {
            assert_eq!(nivel_de(cheio, cheio), 1.);
            assert!((nivel_de(cheio - ALCANCE / 2., cheio) - 0.5).abs() < 1e-5);
            assert_eq!(nivel_de(cheio - ALCANCE, cheio), 0.);
        }
    }

    #[test]
    fn a_transformada_acha_a_amplitude_do_tom() {
        // Um tom que cai num ponto exato da transformada (o 64º de 1024 a 48 kHz: 3 kHz).
        let espectro = espectro(&seno(3000., 0.25, 48_000));
        let pico = espectro.iter().cloned().fold(0f32, f32::max);
        assert!((pico - 0.25).abs() < 0.01, "pico {pico}");
        assert!((espectro[64] - pico).abs() < 1e-4);
    }

    #[test]
    fn as_faixas_vao_do_grave_ao_agudo_em_escala_de_ouvido() {
        assert_eq!(banda_de(GRAVE), Some(0));
        assert_eq!(banda_de(AGUDO - 1.), Some(BANDAS - 1));
        assert_eq!(banda_de(50.), None);
        assert_eq!(banda_de(9000.), None);
        // A oitava de 200 a 400 Hz ocupa tantas faixas quanto a de 2 a 4 kHz (a menos de uma, do
        // arredondamento das beiradas).
        let largura = |de: f32, ate: f32| (banda_de(ate).unwrap() - banda_de(de).unwrap()) as i32;
        assert!((largura(200., 400.) - largura(2000., 4000.)).abs() <= 1);
        assert!(largura(200., 400.) >= 7);
    }

    #[test]
    fn o_ouvido_junta_os_canais_guarda_a_fala_e_mede() {
        let som = Arc::new(Som::default());
        let mut ouvido = Ouvido::novo(som.clone(), 48_000, 2);
        // Dois canais iguais: o mono é o próprio tom.
        let tom = seno(1000., 0.5, 48_000);
        assert!(!som.ouviu());
        ouvido.receber(tom.iter().flat_map(|a| [*a, *a]));
        assert!(som.ouviu());
        assert_eq!(som.amostras.lock().unwrap().len(), JANELA);
        assert!(som.volume() > 0.5, "volume {}", som.volume());
        assert!(som.bandas()[banda_de(1000.).unwrap()] > 0.5);
        // O silêncio depois desce o nível aos poucos, sem zerar de uma vez.
        ouvido.receber(std::iter::repeat_n(0., JANELA * 2));
        let depois = som.bandas()[banda_de(1000.).unwrap()];
        assert!(depois > 0. && depois < 0.95, "depois {depois}");
    }

    /// Abre o microfone de verdade por um segundo e diz o que ouviu (não confere nada; serve
    /// para ver se a máquina entrega áudio): `cargo test microfone_de_verdade -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn microfone_de_verdade() {
        match Microfone::abrir("") {
            Err(erro) => println!("não abriu: {erro}"),
            Ok(microfone) => {
                let som = microfone.som();
                std::thread::sleep(Duration::from_millis(1000));
                let (volume, acesas) = (som.volume(), som.bandas().iter().filter(|b| **b > 0.).count());
                let gravado = microfone.fechar();
                let eficaz = (gravado.amostras.iter().map(|a| a * a).sum::<f32>() / gravado.amostras.len().max(1) as f32).sqrt();
                let pico = gravado.amostras.iter().fold(0f32, |m, a| m.max(a.abs()));
                println!(
                    "abriu: {:.2} s a {} Hz, volume {volume:.2}, {acesas} faixas acesas, eficaz {:.1} dB, pico {:.1} dB, erro {:?}",
                    gravado.segundos(),
                    gravado.taxa,
                    20. * eficaz.max(1e-9).log10(),
                    20. * pico.max(1e-9).log10(),
                    som.erro()
                );
            }
        }
    }

    #[test]
    fn a_entrada_muda_e_o_nome_dela() {
        let gravado = |amplitude: f32| Gravado { amostras: seno(440., amplitude, 16_000), taxa: 16_000 };
        // O fone Bluetooth do dono chega baixo (pico de -48 dB em silêncio): não é mudo. Mudo é
        // o silêncio digital.
        assert!(!gravado(0.004).mudo(), "{}", gravado(0.004).pico_db());
        assert!(gravado(0.0001).mudo(), "{}", gravado(0.0001).pico_db());
        assert!(Gravado { amostras: Vec::new(), taxa: 0 }.mudo());
        assert!((gravado(0.5).pico_db() + 6.).abs() < 0.1);
        // Zumbido da rede (120 Hz) não é voz, mesmo dez vezes mais alto que um tom de 1 kHz
        // baixo, que é. (Estourado, o zumbido vaza para a faixa da voz e passa: aí é a
        // transcrição que diz que não entendeu.)
        let tom = |hz: f32, amplitude: f32| Gravado { amostras: (0..JANELA * 8).map(|i| amplitude * (std::f32::consts::TAU * hz * i as f32 / 48_000.).sin()).collect(), taxa: 48_000 };
        assert!(!tom(120., 0.02).tem_voz(), "{}", tom(120., 0.02).nivel_da_voz_db());
        assert!(tom(1000., 0.002).tem_voz(), "{}", tom(1000., 0.002).nivel_da_voz_db());
        assert!(!Gravado { amostras: vec![0.; 10], taxa: 48_000 }.tem_voz());
        let do_wpctl = "id 80, type PipeWire:Interface:Node\n  * node.description = \"MCHOSE V9 Pro 2\"\n  * node.name = \"bluez_input.11\"\n";
        assert_eq!(descricao_do_no(do_wpctl).as_deref(), Some("MCHOSE V9 Pro 2"));
        assert_eq!(descricao_do_no("sem nada"), None);
    }

    #[test]
    fn a_fala_guardada_tem_teto() {
        let som = Arc::new(Som::default());
        let mut ouvido = Ouvido::novo(som.clone(), 8, 1);
        ouvido.teto = 10;
        ouvido.receber(std::iter::repeat_n(0.1, 64));
        assert_eq!(som.amostras.lock().unwrap().len(), 10);
    }

    #[test]
    fn a_fala_vem_do_canal_que_tem_som() {
        let tom = seno(1000., 0.5, 48_000);
        let pico = |a: &[f32]| a.iter().fold(0f32, |m, x| m.max(x.abs()));
        // Dois microfones em fases opostas: a média daria silêncio.
        let mono = Canais::novo(2).mono(tom.iter().flat_map(|a| [*a, -*a]));
        assert!((pico(&mono) - 0.5).abs() < 0.01, "{}", pico(&mono));
        // Só o terceiro de quatro canais grava: a fala vem dele, sem perder volume.
        let mut canais = Canais::novo(4);
        let mono = canais.mono(tom.iter().flat_map(|a| [0., 0., *a, 0.]));
        assert!((pico(&mono) - 0.5).abs() < 0.01 && canais.escolhido == 2);
        // Dois quase iguais: fica no primeiro, sem pular de um para o outro.
        let mut canais = Canais::novo(2);
        for _ in 0..5 {
            canais.mono(tom.iter().flat_map(|a| [*a, *a * 1.1]));
            canais.mono(tom.iter().flat_map(|a| [*a * 1.1, *a]));
            assert_eq!(canais.escolhido, 0);
        }
    }

    #[test]
    fn o_registro_guarda_as_ultimas_falas() {
        let cheio = (0..20).fold(String::new(), |antes, i| com_mais_uma(&antes, &format!("fala {i}")));
        assert_eq!(cheio.lines().count(), FALAS_NO_REGISTRO);
        assert!(cheio.starts_with("fala 12\n") && cheio.ends_with("fala 19\n"));
    }

    #[test]
    fn aviso_passageiro_do_aparelho_nao_e_erro() {
        let som = Som::default();
        for passageiro in [ErrorKind::Xrun, ErrorKind::DeviceChanged, ErrorKind::RealtimeDenied] {
            som.avisado(&cpal::Error::new(passageiro));
        }
        assert_eq!((som.erro(), som.avisos(), som.trocou()), (None, 3, true));
        // O que para a gravação vira uma frase em português, e vale a primeira.
        som.avisado(&cpal::Error::new(ErrorKind::DeviceNotAvailable));
        som.avisado(&cpal::Error::with_message(ErrorKind::BackendError, "outra coisa"));
        assert!(som.erro().unwrap().starts_with("O microfone foi desligado ou trocado."), "{:?}", som.erro());
        // O Windows nega o microfone pela chave de privacidade dele.
        let negado = frase_do_erro(&cpal::Error::with_message(ErrorKind::BackendError, "Acesso negado. (os error -2147024891)"));
        assert!(negado.contains("não deixa o Vitral usar o microfone"), "{negado}");
    }
}
