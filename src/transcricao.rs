//! A transcrição da mensagem por voz: o que o microfone gravou (`crate::voz`) vira texto, na
//! própria máquina, sem mandar a voz para lugar nenhum.
//!
//! O motor é o sherpa-onnx (Apache-2.0) com o modelo Parakeet TDT 0.6b v3 em int8 (da NVIDIA,
//! CC-BY-4.0, 25 línguas europeias). Escolhido por medição na máquina do dono em 27/11/2026: com
//! ela carregada, transcreveu português cheio de termos em inglês ("commit", "branch", "deploy")
//! quase sem erro, a 3 a 4 vezes o tempo real em quatro threads; o Whisper turbo levou 18 s para
//! 7 s de fala, o que não serve para conversa.
//!
//! O modelo (670 MB) não vai no pacote: é baixado na primeira vez que alguém fala, do espelho do
//! autor do sherpa-onnx no Hugging Face, arquivo por arquivo, com o tamanho e a soma conferidos.

use std::path::PathBuf;
use std::sync::{
    Arc, Condvar, Mutex,
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
};
use std::time::{Duration, Instant};

use sherpa_onnx::{OfflineRecognizer, OfflineRecognizerConfig, OfflineTransducerModelConfig};

use crate::atualizacao::rede::{Baixar, Rede};
use crate::voz::{Gravado, Som};

/// Um arquivo do modelo: o nome, o tamanho e a soma SHA-256.
pub struct Arquivo {
    pub nome: &'static str,
    pub tamanho: u64,
    pub sha256: &'static str,
}

/// Os quatro arquivos do Parakeet TDT 0.6b v3 int8, como estão no espelho.
pub const MODELO: [Arquivo; 4] = [
    Arquivo { nome: "tokens.txt", tamanho: 93_939, sha256: "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d" },
    Arquivo { nome: "joiner.int8.onnx", tamanho: 6_355_277, sha256: "cbd02f3696e9944970111fb439d9c3fd365a80374565f13f2b9c7007d253fc98" },
    Arquivo { nome: "decoder.int8.onnx", tamanho: 11_845_274, sha256: "0222a86147299d4dee90edf95b6d13827edb42ad8b7c9cf0b2582f030937c0b5" },
    Arquivo { nome: "encoder.int8.onnx", tamanho: 652_282_294, sha256: "1afbe69c1ffdabee94755f42e4daf1d93549131a3da11356bda84fcef0f2c479" },
];

const ESPELHO: &str = "https://huggingface.co/csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/resolve/main";
const PASTA: &str = "parakeet-tdt-0.6b-v3-int8";

/// Quanto pesa o modelo inteiro, em bytes.
pub fn tamanho_do_modelo() -> u64 {
    MODELO.iter().map(|a| a.tamanho).sum()
}

/// Onde o modelo mora: nos dados do Vitral (a mesma raiz de `dados.rs`), em `voz/`.
pub fn pasta_do_modelo() -> Option<PathBuf> {
    Some(dirs::data_local_dir()?.join("vitral").join("voz").join(PASTA))
}

/// O modelo está inteiro no disco (pelo tamanho de cada arquivo; a soma foi conferida ao baixar).
pub fn modelo_pronto() -> bool {
    let Some(pasta) = pasta_do_modelo() else { return false };
    MODELO.iter().all(|a| std::fs::metadata(pasta.join(a.nome)).is_ok_and(|m| m.len() == a.tamanho))
}

/// Quantas vezes seguidas o download tenta de novo sem baixar nada antes de desistir.
const TENTATIVAS: u32 = 6;

/// Baixa o que falta do modelo. `progresso` recebe os bytes já no disco, do total de
/// `tamanho_do_modelo()`. A rede que cai no meio não perde o que já veio: espera um pouco e
/// continua de onde parou, e só desiste depois de `TENTATIVAS` seguidas sem um byte novo (aí o
/// próximo clique continua dali). O erro é a frase para a pessoa ler.
pub fn baixar_modelo(progresso: &mut dyn FnMut(u64)) -> Result<(), String> {
    let pasta = pasta_do_modelo().ok_or("Sem a pasta de dados do usuário.")?;
    std::fs::create_dir_all(&pasta).map_err(|e| format!("Não deu para criar a pasta do modelo de voz: {e}"))?;
    let rede = Rede::nova(&format!("Vitral/{}", crate::atualizacao::VERSAO));
    let mut antes = 0u64;
    for arquivo in &MODELO {
        let destino = pasta.join(arquivo.nome);
        if !std::fs::metadata(&destino).is_ok_and(|m| m.len() == arquivo.tamanho) {
            let parcial = pasta.join(format!("{}.parcial", arquivo.nome));
            let endereco = format!("{ESPELHO}/{}", arquivo.nome);
            insistir(
                |p| rede.retomar(&endereco, &parcial, arquivo.tamanho, arquivo.sha256, p),
                &mut |feito| progresso(antes + feito),
                |tentativa| std::thread::sleep(Duration::from_secs(1 << tentativa.min(4))),
            )
            .map_err(|erro| match erro {
                Baixar::Rede(e) => format!("O download do modelo de voz parou ({e}). Clique no microfone de novo para continuar de onde parou."),
                Baixar::Diferente => {
                    let _ = std::fs::remove_file(&parcial);
                    "O modelo de voz veio diferente do esperado. Tente de novo mais tarde.".to_string()
                }
                Baixar::Disco(e) => format!("Não deu para gravar o modelo de voz (ele pede 670 MB livres): {e}"),
            })?;
            std::fs::rename(&parcial, &destino).map_err(|e| format!("Não deu para gravar o modelo de voz: {e}"))?;
        }
        antes += arquivo.tamanho;
        progresso(antes);
    }
    Ok(())
}

/// Repete `baixar` enquanto o erro for de rede, com uma espera entre as tentativas. Cada byte novo
/// zera a conta: uma rede ruim que anda aos poucos chega ao fim.
fn insistir(mut baixar: impl FnMut(&mut dyn FnMut(u64)) -> Result<(), Baixar>, progresso: &mut dyn FnMut(u64), mut esperar: impl FnMut(u32)) -> Result<(), Baixar> {
    let (mut mais_longe, mut paradas) = (0u64, 0u32);
    loop {
        let antes = mais_longe;
        let feito = baixar(&mut |feito| {
            mais_longe = mais_longe.max(feito);
            progresso(feito);
        });
        match feito {
            Err(Baixar::Rede(erro)) => {
                paradas = if mais_longe > antes { 1 } else { paradas + 1 };
                if paradas >= TENTATIVAS {
                    return Err(Baixar::Rede(erro));
                }
                esperar(paradas);
            }
            fim => return fim,
        }
    }
}

/// O download do modelo em curso, um só no app. Cancelar a voz não para o download, e clicar no
/// microfone de novo volta a este em vez de começar outro: eram dois gravando no mesmo arquivo, e
/// a soma não conferia (17/12/2026).
pub struct Download {
    feito: AtomicU64,
    fim: Mutex<Option<Result<(), String>>>,
    acabou: Condvar,
}

static EM_CURSO: Mutex<Option<Arc<Download>>> = Mutex::new(None);

impl Download {
    /// O em curso ou, sem nenhum, um novo, numa thread só dele.
    pub fn do_modelo() -> Arc<Download> {
        Self::com(|progresso| baixar_modelo(progresso))
    }

    fn com(baixar: impl FnOnce(&mut dyn FnMut(u64)) -> Result<(), String> + Send + 'static) -> Arc<Download> {
        let mut em_curso = EM_CURSO.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(download) = em_curso.as_ref() {
            return download.clone();
        }
        let download = Arc::new(Download { feito: AtomicU64::new(0), fim: Mutex::new(None), acabou: Condvar::new() });
        *em_curso = Some(download.clone());
        let deste = download.clone();
        let abriu = std::thread::Builder::new().name("vitral-voz-modelo".into()).spawn(move || {
            let fim = baixar(&mut |bytes| deste.feito.store(bytes, Ordering::Relaxed));
            deste.encerrar(fim);
        });
        drop(em_curso);
        if let Err(erro) = abriu {
            download.encerrar(Err(format!("Não deu para começar o download: {erro}")));
        }
        download
    }

    fn encerrar(&self, fim: Result<(), String>) {
        // Sai do lugar antes de avisar: quem esperava já pode começar outro.
        *EM_CURSO.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *self.fim.lock().unwrap_or_else(|e| e.into_inner()) = Some(fim);
        self.acabou.notify_all();
    }

    /// Os bytes já no disco.
    pub fn feito(&self) -> u64 {
        self.feito.load(Ordering::Relaxed)
    }

    /// Espera o fim. Bloqueia: chamar fora da thread da janela.
    pub fn esperar(&self) -> Result<(), String> {
        let mut fim = self.fim.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some(fim) = fim.as_ref() {
                return fim.clone();
            }
            fim = self.acabou.wait(fim).unwrap_or_else(|e| e.into_inner());
        }
    }
}

/// O reconhecedor carregado (leva uns 2 s e uns 700 MB de memória): fica de pé depois da primeira
/// fala, para as seguintes saírem na hora.
static RECONHECEDOR: Mutex<Option<OfflineRecognizer>> = Mutex::new(None);

/// Deixa o modelo carregado, se ainda não está.
fn aquecer() -> Result<(), String> {
    let mut guardado = RECONHECEDOR.lock().unwrap_or_else(|e| e.into_inner());
    if guardado.is_none() {
        *guardado = Some(carregar()?);
    }
    Ok(())
}

fn carregar() -> Result<OfflineRecognizer, String> {
    let pasta = pasta_do_modelo().filter(|_| modelo_pronto()).ok_or("O modelo de voz ainda não foi baixado.")?;
    let caminho = |nome: &str| Some(pasta.join(nome).to_string_lossy().into_owned());
    let mut config = OfflineRecognizerConfig::default();
    config.model_config.transducer = OfflineTransducerModelConfig {
        encoder: caminho("encoder.int8.onnx"),
        decoder: caminho("decoder.int8.onnx"),
        joiner: caminho("joiner.int8.onnx"),
    };
    config.model_config.tokens = caminho("tokens.txt");
    config.model_config.model_type = Some("nemo_transducer".into());
    config.model_config.num_threads = std::thread::available_parallelism().map_or(1, |n| threads_do_modelo(n.get())) as i32;
    OfflineRecognizer::create(&config).ok_or_else(|| "O modelo de voz não carregou. Pode ser falta de memória (ele usa uns 700 MB).".to_string())
}

/// Quantas threads o modelo usa, pelos núcleos lógicos. Medido no notebook do dono (4 núcleos, 8
/// lógicos, 27/11/2026): 12,6 s de fala levam 3,3 s com quatro threads e 3,8 s com duas, e com
/// quatro a janela engasgava enquanto o modelo rodava. O computador de 4 a 7 núcleos lógicos ficava
/// com uma só (um quarto deles), e a transcrição não acompanhava a fala: também usa duas.
fn threads_do_modelo(logicos: usize) -> usize {
    match logicos {
        0..=3 => 1,
        _ => (logicos / 4).clamp(2, 4),
    }
}

/// O ritmo da última transcrição: quantos segundos de conta por segundo de áudio (0 antes da
/// primeira).
static RITMO: AtomicU32 = AtomicU32::new(0);

/// O ritmo da última transcrição, para o registro da fala.
pub fn ritmo() -> f32 {
    f32::from_bits(RITMO.load(Ordering::Relaxed))
}

/// Daqui para cima o computador não dá conta de reler a frase a cada volta: cada volta relê até uns
/// 7 s de áudio, e a transcrição ia ficando para trás da fala.
const RITMO_LENTO: f32 = 0.45;

/// O texto do que foi falado, de uma vez (os testes; a janela transcreve pelo `AoVivo`).
#[cfg(test)]
pub fn transcrever(gravado: &Gravado) -> Result<String, String> {
    transcrever_trecho(&gravado.amostras, gravado.taxa)
}

#[cfg(test)]
fn transcrever_trecho(amostras: &[f32], taxa: u32) -> Result<String, String> {
    let [_, texto, _] = repartir(&decodificar(amostras, taxa)?.fichas, [0., f32::MAX]);
    Ok(texto)
}

/// O que o modelo entendeu de um trecho: os pedaços do texto (as fichas), cada um com o instante
/// em que começa, em segundos desde o começo do trecho.
#[derive(Default)]
struct Entendido {
    fichas: Vec<(f32, String)>,
}

fn decodificar(amostras: &[f32], taxa: u32) -> Result<Entendido, String> {
    let gravado = &Gravado { amostras: amostras.to_vec(), taxa };
    if gravado.amostras.is_empty() || gravado.taxa == 0 {
        return Ok(Entendido::default());
    }
    let mut guardado = RECONHECEDOR.lock().unwrap_or_else(|e| e.into_inner());
    if guardado.is_none() {
        *guardado = Some(carregar()?);
    }
    let reconhecedor = guardado.as_ref().expect("acabou de ser carregado");
    let fluxo = reconhecedor.create_stream();
    let amostras = no_volume_de_fala(&sem_ronco(&gravado.amostras, gravado.taxa));
    // Para investigar uma fala que saiu errada: com `VITRAL_VOZ_GUARDAR=<arquivo.wav>` o que foi
    // ao modelo fica gravado ali (só em desenvolvimento; sem a variável, nada vai para o disco).
    if let Ok(destino) = std::env::var("VITRAL_VOZ_GUARDAR") {
        sherpa_onnx::write(&destino, &amostras, gravado.taxa as i32);
    }
    // O sherpa-onnx reamostra para os 16 kHz do modelo.
    let comeco = Instant::now();
    fluxo.accept_waveform(gravado.taxa as i32, &amostras);
    reconhecedor.decode(&fluxo);
    if gravado.segundos() > 1. {
        RITMO.store((comeco.elapsed().as_secs_f32() / gravado.segundos()).to_bits(), Ordering::Relaxed);
    }
    let Some(resultado) = fluxo.get_result() else {
        return Ok(Entendido::default());
    };
    let tempos = resultado.timestamps.unwrap_or_default();
    let fichas = resultado.tokens.into_iter().enumerate().map(|(i, ficha)| (tempos.get(i).copied().unwrap_or(0.), ficha)).collect();
    Ok(Entendido { fichas })
}

/// A transcrição enquanto a pessoa fala (dono, 27/11/2026: "tem como ir aparecendo enquanto tô
/// falando?"). O Parakeet não é um modelo de fluxo: transcreve um trecho inteiro por vez. Então
/// uma thread relê a fala em curso a cada volta: o que veio antes de uma pausa é transcrito uma
/// vez e fica confirmado; o resto, a frase que ainda está sendo dita, é transcrito de novo a cada
/// volta e pode mudar. Sem pausa, o trecho é fechado à força em `TRECHO_MAXIMO`, para a volta
/// não ficar mais longa que a fala.
///
/// O modelo é pesado, e a janela engasgava enquanto ele rodava (dono, no mesmo dia: "tá tudo
/// travando quando tá transcrevendo"). Por isso a thread cede a vez à janela (`ceder_a_vez`),
/// descansa entre as voltas pelo menos o que a última levou, e não roda o modelo quando só
/// chegou silêncio: aí o texto que já existe é o texto certo, inclusive no fim da fala, que
/// deixou de esperar por uma transcrição a mais ("por que fica transcrevendo se ele já detecta
/// quando eu falo?").
///
/// E o modelo escolhe a língua sozinho, pelo que ouve: num pedaço curto, ou só com o ruído da
/// sala, ele inventava inglês ("Yeah.", medido com um WAV em português cortado de 1 em 1 s;
/// dono, ainda em 27/11: "ficou detectando inglês"). Por isso cada volta manda junto os
/// `CONTEXTO` segundos de antes do trecho, já transcritos, e o que é de cada parte sai pelo
/// instante de cada palavra (`repartir`); e um trecho sem a dinâmica de uma voz (`tem_dinamica`)
/// nem vai ao modelo.
pub struct AoVivo {
    texto: Arc<Mutex<String>>,
    parar: Arc<AtomicBool>,
    fio: Option<std::thread::JoinHandle<Andamento>>,
}

/// Até onde a thread chegou.
#[derive(Default)]
struct Andamento {
    /// O texto do que veio antes da última pausa, e até que amostra ele vai.
    confirmado: String,
    ate: usize,
    /// O texto da frase em curso, e até que amostra ele (ou a conferência de silêncio) cobriu.
    provisorio: String,
    coberto: usize,
    /// O quadro mais alto ouvido até agora: o silêncio é medido contra ele.
    teto: f32,
    /// O ruído da sala: o menor nível "de nove em dez quadros" visto numa volta (0 antes da
    /// primeira).
    chao: f32,
    /// O último fecho foi no meio da fala, sem pausa: a palavra do corte pode vir dos dois lados.
    forcado: bool,
}

/// Entre uma volta e a seguinte, no mínimo.
const ENTRE_VOLTAS: Duration = Duration::from_millis(300);
/// Menos fala nova que isto não vale uma volta.
const TRECHO_MINIMO: f32 = 0.6;
const TRECHO_MAXIMO: f32 = 5.;
/// Quanto do que já foi transcrito vai de novo ao modelo, antes do trecho, para ele ter de onde
/// tirar a língua e o fio da frase.
const CONTEXTO: f32 = 2.5;
/// Voz tem altos e baixos: o quadro mais alto passa disto vezes o nível que nove em dez quadros
/// passam. O ruído parado de uma sala não chega a duas.
const DINAMICA_DA_VOZ: f32 = 3.;
/// O "quase silêncio": 28 dB abaixo do mais alto, porque cada microfone tem o seu chão de ruído.
/// Numa sala barulhenta o ruído passa disso, e aí vale o próprio ruído (`corte_do_silencio`).
const CORTE_DA_PAUSA: f32 = 0.039_81;
/// A pausa que fecha uma frase: meio segundo, em quadros de 20 ms.
const PAUSA_MINIMA: usize = 25;
/// Para dizer que "só chegou silêncio", o fim do que já foi transcrito também tem de ser
/// silêncio (um quarto de segundo, em quadros): senão o modelo pode ter ouvido meia palavra.
const MARGEM_DO_SILENCIO: usize = 12;

impl AoVivo {
    /// Começa a acompanhar o microfone. Sem o modelo no disco, não mostra nada (e o `terminar`
    /// devolve o erro de sempre).
    pub fn comecar(som: Arc<Som>) -> Self {
        let (texto, parar) = (Arc::new(Mutex::new(String::new())), Arc::new(AtomicBool::new(false)));
        let (do_fio, parar_o_fio) = (texto.clone(), parar.clone());
        let fio = std::thread::Builder::new()
            .name("vitral-voz-ao-vivo".into())
            .spawn(move || {
                // O modelo sobe daqui, depois de ceder a vez: as threads dele herdam a prioridade.
                ceder_a_vez();
                let _ = aquecer();
                let mut a = Andamento::default();
                let mut espera = ENTRE_VOLTAS;
                loop {
                    // Em fatias, para o parar não esperar a volta inteira.
                    let dormir_ate = Instant::now() + espera;
                    while Instant::now() < dormir_ate && !parar_o_fio.load(Ordering::Relaxed) {
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    if parar_o_fio.load(Ordering::Relaxed) {
                        break;
                    }
                    let comeco = Instant::now();
                    let taxa = som.taxa();
                    if taxa > 0 && som.quantas() >= a.coberto + (0.2 * taxa as f32) as usize {
                        let de = a.comeco_da_janela(taxa);
                        a.volta(&som.desde(de), de, taxa, &parar_o_fio);
                        *do_fio.lock().unwrap_or_else(|e| e.into_inner()) = a.com(&a.provisorio);
                    }
                    // O modelo descansa pelo menos metade do que a volta levou: o resto é da janela.
                    espera = ENTRE_VOLTAS.max(comeco.elapsed() / 2);
                }
                a
            })
            .ok();
        AoVivo { texto, parar, fio }
    }

    /// O texto até agora: o confirmado e a frase em curso.
    pub fn texto(&self) -> Arc<Mutex<String>> {
        self.texto.clone()
    }

    /// A fala acabou: devolve o texto inteiro. Se depois da última volta só chegou silêncio, é o
    /// texto que já estava pronto; senão, o fim da fala é transcrito agora. Pode bloquear
    /// (segundos): chamar fora da thread da janela.
    pub fn terminar(mut self, gravado: &Gravado) -> Result<String, String> {
        self.parar.store(true, Ordering::Relaxed);
        let a = self.fio.take().and_then(|fio| fio.join().ok()).unwrap_or_default();
        let resto = gravado.amostras.get(a.ate..).unwrap_or_default();
        let (niveis, quadro) = niveis_de(resto, gravado.taxa);
        let corte = corte_do_silencio(a.teto.max(niveis.iter().cloned().fold(0f32, f32::max)), a.chao);
        if a.coberto > a.ate && a.teto > 0. && !tem_fala_desde(&niveis, (a.coberto - a.ate) / quadro, corte) {
            return Ok(a.com(&a.provisorio));
        }
        // Só silêncio, ou só o ruído da sala: não há o que transcrever (e o modelo inventaria).
        if (a.teto > 0. && !niveis.iter().any(|n| *n >= corte)) || (a.provisorio.is_empty() && !tem_dinamica(&niveis, DINAMICA_DA_VOZ * 2. / 3.)) {
            return Ok(a.confirmado);
        }
        let de = a.comeco_da_janela(gravado.taxa).min(gravado.amostras.len());
        let entendido = decodificar(&gravado.amostras[de..], gravado.taxa)?;
        let [_, fim, _] = repartir(&entendido.fichas, [a.ate.saturating_sub(de) as f32 / gravado.taxa.max(1) as f32, f32::MAX]);
        Ok(a.com(&fim))
    }
}

impl Andamento {
    /// O confirmado com `depois` no fim. Depois de um fecho sem pausa, a palavra do corte não
    /// entra duas vezes ("e abre" + "e abre um" não vira "e e abre um").
    fn com(&self, depois: &str) -> String {
        let igual = |a: &str, b: &str| a.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase() == b.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        match (self.confirmado.split_whitespace().last(), depois.split_once(' ')) {
            (Some(ultima), Some((primeira, resto))) if self.forcado && igual(ultima, primeira) => juntar_frases(&self.confirmado, resto),
            _ => juntar_frases(&self.confirmado, depois),
        }
    }

    /// Onde começa o que vai ao modelo: o `CONTEXTO` antes do trecho em curso.
    fn comeco_da_janela(&self, taxa: u32) -> usize {
        self.ate.saturating_sub((CONTEXTO * taxa as f32) as usize)
    }

    /// Uma volta: `janela` é a fala da amostra `comeco` em diante (o contexto e, de `ate` em
    /// diante, o trecho em curso).
    fn volta(&mut self, janela: &[f32], comeco: usize, taxa: u32, parar: &AtomicBool) {
        let de = self.ate.saturating_sub(comeco).min(janela.len());
        let trecho = &janela[de..];
        let total = comeco + janela.len();
        let minimo = (TRECHO_MINIMO * taxa as f32) as usize;
        if trecho.len() < minimo {
            return;
        }
        let (niveis, quadro) = niveis_de(trecho, taxa);
        self.teto = self.teto.max(niveis.iter().cloned().fold(0f32, f32::max));
        let baixo = nivel_baixo(&niveis);
        self.chao = if self.chao > 0. { self.chao.min(baixo) } else { baixo };
        let corte = corte_do_silencio(self.teto, self.chao);
        let pausa = pausa_nos(&niveis, corte).map(|q| (q * quadro).min(trecho.len()));
        // Um trecho sem fala nenhuma (o silêncio depois de uma frase fechada) sai da fila, menos
        // o fim dele, onde a próxima palavra pode estar começando.
        if !niveis.iter().any(|n| *n >= corte) {
            self.confirmado = self.com(&self.provisorio);
            self.forcado = false;
            self.provisorio.clear();
            self.ate = total.saturating_sub(minimo / 2).max(self.ate);
            self.coberto = total;
            return;
        }
        // Só silêncio desde a última volta: o provisório já é a frase inteira, sem rodar o modelo.
        if self.coberto > self.ate && !tem_fala_desde(&niveis, (self.coberto - self.ate) / quadro, corte) {
            if let Some(fim) = pausa {
                self.confirmado = self.com(&self.provisorio);
                self.forcado = false;
                self.provisorio.clear();
                self.ate += fim;
            }
            self.coberto = total;
            return;
        }
        // Só o ruído parado da sala (antes da primeira palavra, por exemplo): não vai ao modelo,
        // e o que passar de um segundo e pouco sai da fila.
        if self.provisorio.is_empty() && !tem_dinamica(&niveis, DINAMICA_DA_VOZ) {
            self.ate = total.saturating_sub(minimo * 2).max(self.ate);
            self.coberto = total;
            return;
        }
        if parar.load(Ordering::Relaxed) {
            return;
        }
        // Fecha o que veio antes da última pausa; sem pausa e com o trecho longo, no ponto mais
        // calmo da segunda metade dele. No computador lento o trecho é maior: cada ida ao modelo
        // leva junto o contexto, que também custa.
        let lento = ritmo() > RITMO_LENTO;
        let longo = trecho.len() as f32 > TRECHO_MAXIMO * if lento { 1.6 } else { 1. } * taxa as f32;
        let fecha_em = pausa.or_else(|| longo.then(|| (ponto_calmo(&niveis) * quadro).min(trecho.len())));
        // E o texto vem frase a frase, sem a prévia da frase em curso: relê-la a cada volta é o que
        // fazia a transcrição ficar para trás.
        if lento && fecha_em.is_none() {
            return;
        }
        // Uma ida ao modelo só, com o contexto na frente: cada palavra vai para a parte dela.
        let Ok(entendido) = decodificar(janela, taxa) else {
            self.coberto = total;
            return;
        };
        let segundos = |amostras: usize| amostras as f32 / taxa as f32;
        match fecha_em {
            Some(fim) => {
                let [_, frase, resto] = repartir(&entendido.fichas, [segundos(de), segundos(de + fim)]);
                self.confirmado = self.com(&frase);
                self.forcado = pausa.is_none();
                self.ate += fim;
                // Depois da pausa só entra texto se houver fala lá.
                let com_fala = niveis.get(fim / quadro..).is_some_and(|n| n.iter().any(|n| *n >= corte));
                self.provisorio = if com_fala { resto } else { String::new() };
            }
            None => {
                let [_, resto, _] = repartir(&entendido.fichas, [segundos(de), f32::MAX]);
                self.provisorio = resto;
            }
        }
        self.coberto = total;
    }
}

/// O texto das fichas em três partes, pelos dois cortes (em segundos): o que começa antes do
/// primeiro, entre os dois, e depois do segundo. Uma palavra vai inteira para a parte onde ela
/// começa (a ficha que abre uma palavra vem com um espaço na frente), e a pontuação vai com a
/// palavra de antes.
fn repartir(fichas: &[(f32, String)], cortes: [f32; 2]) -> [String; 3] {
    // A folga de meia ficha (elas vêm de 80 em 80 ms).
    const FOLGA: f32 = 0.04;
    let mut partes = [String::new(), String::new(), String::new()];
    let mut parte = 0;
    for (i, (instante, ficha)) in fichas.iter().enumerate() {
        if i == 0 || ficha.starts_with([' ', '▁']) {
            parte = cortes.iter().filter(|corte| instante + FOLGA >= **corte).count();
        }
        partes[parte].push_str(&ficha.replace('▁', " "));
    }
    partes.map(|p| arrumar(&p))
}

/// O nível que nove em dez quadros passam: numa fala com pausas, o ruído da sala.
fn nivel_baixo(niveis: &[f32]) -> f32 {
    let mut em_ordem = niveis.to_vec();
    em_ordem.sort_by(f32::total_cmp);
    em_ordem.get(em_ordem.len() / 10).copied().unwrap_or(0.)
}

/// Abaixo de que nível um quadro é silêncio: 28 dB abaixo do mais alto ou, se o ruído da sala
/// passa disso, duas vezes e meia o ruído (sem passar de um quarto do mais alto: enquanto não
/// houve pausa, o "ruído" medido é a própria fala).
fn corte_do_silencio(teto: f32, chao: f32) -> f32 {
    (teto * CORTE_DA_PAUSA).max((chao * 2.5).min(teto * 0.25))
}

/// Há altos e baixos de voz nos quadros, e não só um ruído parado: o mais alto passa de `vezes`
/// o nível que nove em dez quadros passam. Com menos de um quinto de segundo não dá para dizer.
fn tem_dinamica(niveis: &[f32], vezes: f32) -> bool {
    if niveis.len() < 10 {
        return true;
    }
    niveis.iter().cloned().fold(0f32, f32::max) >= vezes * nivel_baixo(niveis).max(1e-7)
}

/// O quadro mais calmo da segunda metade (pela média de cinco quadros): onde cortar um trecho
/// longo que não teve pausa.
fn ponto_calmo(niveis: &[f32]) -> usize {
    let metade = niveis.len() / 2;
    let media = |i: usize| niveis[i.saturating_sub(2)..(i + 3).min(niveis.len())].iter().sum::<f32>();
    (metade..niveis.len().saturating_sub(2)).min_by(|a, b| media(*a).total_cmp(&media(*b))).unwrap_or(niveis.len())
}

impl Drop for AoVivo {
    fn drop(&mut self) {
        self.parar.store(true, Ordering::Relaxed);
    }
}

/// Baixa a prioridade da thread que chama (e das que ela criar): o modelo de voz usa vários
/// núcleos, e a janela tem de passar na frente dele. Só no Linux, onde o `nice` vale por thread;
/// nos outros sistemas o que protege a janela é o número de threads do modelo e o descanso
/// entre as voltas.
fn ceder_a_vez() {
    #[cfg(windows)]
    // SAFETY: muda só a prioridade da thread que chama; se falhar, ela segue na normal.
    unsafe {
        use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
    #[cfg(target_os = "linux")]
    // SAFETY: chamada de sistema sem ponteiros; no Linux, `PRIO_PROCESS` com 0 é a thread que
    // chama. Se falhar, a thread segue na prioridade normal.
    unsafe {
        libc::setpriority(libc::PRIO_PROCESS, 0, 10);
    }
}

/// Duas partes da fala numa só, com um espaço entre elas.
fn juntar_frases(antes: &str, depois: &str) -> String {
    match (antes.is_empty(), depois.is_empty()) {
        (true, _) => depois.to_string(),
        (_, true) => antes.to_string(),
        _ => format!("{antes} {depois}"),
    }
}

/// O volume (eficaz) de cada quadro de 20 ms das amostras, e quantas amostras tem um quadro.
fn niveis_de(amostras: &[f32], taxa: u32) -> (Vec<f32>, usize) {
    let quadro = (taxa as usize / 50).max(1);
    (amostras.chunks(quadro).map(|q| (q.iter().map(|a| a * a).sum::<f32>() / q.len() as f32).sqrt()).collect(), quadro)
}

/// Há fala do quadro `de` em diante (contando a `MARGEM_DO_SILENCIO` antes dele)?
fn tem_fala_desde(niveis: &[f32], de: usize, corte: f32) -> bool {
    niveis.get(de.saturating_sub(MARGEM_DO_SILENCIO).min(niveis.len())..).is_some_and(|n| n.iter().any(|n| *n >= corte))
}

/// Onde fechar o trecho: o meio da ÚLTIMA pausa dele (meio segundo ou mais de quase silêncio,
/// com fala antes), em amostras. `None` sem pausa: a frase ainda está sendo dita. Aqui o "quase
/// silêncio" é relativo ao mais alto do próprio trecho.
#[cfg(test)]
fn pausa_em(amostras: &[f32], taxa: u32) -> Option<usize> {
    let (niveis, quadro) = niveis_de(amostras, taxa);
    let mais_alto = niveis.iter().cloned().fold(0f32, f32::max);
    pausa_nos(&niveis, mais_alto * CORTE_DA_PAUSA).map(|q| q * quadro)
}

/// O mesmo, em quadros, com o corte dado: o meio da última sequência de `PAUSA_MINIMA` quadros
/// ou mais abaixo do corte, com fala antes.
fn pausa_nos(niveis: &[f32], corte: f32) -> Option<usize> {
    if corte <= 0. {
        return None;
    }
    let mut fim = niveis.len();
    // De trás para a frente: a primeira sequência longa de quadros baixos.
    while fim > 0 {
        if niveis[fim - 1] >= corte {
            fim -= 1;
            continue;
        }
        let mut comeco = fim - 1;
        while comeco > 0 && niveis[comeco - 1] < corte {
            comeco -= 1;
        }
        if fim - comeco >= PAUSA_MINIMA && niveis[..comeco].iter().any(|n| *n >= corte) {
            return Some((comeco + fim) / 2);
        }
        fim = comeco;
    }
    None
}

/// As amostras sem o que fica abaixo da voz (um passa-altas de 110 Hz, duas vezes): o zumbido
/// da rede e o ronco do microfone, que num microfone fraco são mais altos que a fala e roubavam o
/// ganho do `no_volume_de_fala`.
fn sem_ronco(amostras: &[f32], taxa: u32) -> Vec<f32> {
    let dt = 1. / taxa.max(1) as f32;
    let rc = 1. / (std::f32::consts::TAU * 110.);
    let a = rc / (rc + dt);
    let mut saida = amostras.to_vec();
    for _ in 0..2 {
        let (mut x_antes, mut y_antes) = (0f32, 0f32);
        for amostra in saida.iter_mut() {
            let y = a * (y_antes + *amostra - x_antes);
            (x_antes, y_antes) = (*amostra, y);
            *amostra = y;
        }
    }
    saida
}

/// As amostras com o pico levado a 0,7: o microfone baixo (o do fone Bluetooth do dono chega
/// dezenas de dB abaixo do interno) vai ao modelo no volume em que ele foi treinado. O que já é
/// alto fica como está, e o silêncio digital (abaixo de -70 dB, o mesmo corte de
/// `voz::DB_DE_ENTRADA_MUDA`) não é esticado.
fn no_volume_de_fala(amostras: &[f32]) -> Vec<f32> {
    let pico = amostras.iter().fold(0f32, |m, a| m.max(a.abs()));
    if !(0.000_32..0.7).contains(&pico) {
        return amostras.to_vec();
    }
    let ganho = 0.7 / pico;
    amostras.iter().map(|a| a * ganho).collect()
}

/// O texto como vai para a caixa: sem espaço nas pontas nem espaços dobrados.
fn arrumar(texto: &str) -> String {
    texto.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_modelo_tem_quatro_arquivos_e_mora_nos_dados() {
        assert_eq!(tamanho_do_modelo(), 670_576_784);
        assert!(MODELO.iter().all(|a| a.sha256.len() == 64 && a.sha256.bytes().all(|b| b.is_ascii_hexdigit())));
        let pasta = pasta_do_modelo().unwrap();
        assert!(pasta.ends_with("vitral/voz/parakeet-tdt-0.6b-v3-int8"), "{pasta:?}");
    }

    #[test]
    fn o_download_insiste_enquanto_anda_e_desiste_parado() {
        let rede = || Err(Baixar::Rede("caiu".into()));
        // Cada tentativa anda um pouco e cai: chega ao fim, mesmo com mais quedas que o limite.
        let (mut ja, mut esperas) = (0u64, Vec::new());
        let fim = insistir(
            |progresso| {
                ja += 10;
                progresso(ja);
                if ja < 200 { rede() } else { Ok(()) }
            },
            &mut |_| {},
            |n| esperas.push(n),
        );
        assert!(fim.is_ok() && esperas.len() == 19 && esperas.iter().all(|n| *n == 1), "{esperas:?}");
        // Sem um byte novo, desiste; e o arquivo diferente não é tentado de novo.
        let mut vezes = 0;
        let fim = insistir(|_| { vezes += 1; rede() }, &mut |_| {}, |_| {});
        assert!(matches!(fim, Err(Baixar::Rede(_))) && vezes == TENTATIVAS);
        let mut vezes = 0;
        assert!(matches!(insistir(|_| { vezes += 1; Err(Baixar::Diferente) }, &mut |_| {}, |_| {}), Err(Baixar::Diferente)) && vezes == 1);
    }

    #[test]
    fn clicar_de_novo_volta_ao_mesmo_download() {
        let (soltar, espera) = std::sync::mpsc::channel::<()>();
        let primeiro = Download::com(move |progresso| {
            progresso(7);
            let _ = espera.recv();
            Err("a rede caiu".into())
        });
        let segundo = Download::com(|_| unreachable!("não começa outro"));
        assert!(Arc::ptr_eq(&primeiro, &segundo));
        soltar.send(()).unwrap();
        assert_eq!(segundo.esperar(), Err("a rede caiu".to_string()));
        assert_eq!(primeiro.feito(), 7);
        // Acabou: o próximo clique começa outro.
        let terceiro = Download::com(|_| Ok(()));
        assert!(!Arc::ptr_eq(&primeiro, &terceiro));
        assert_eq!(terceiro.esperar(), Ok(()));
    }

    #[test]
    fn o_computador_pequeno_tambem_usa_duas_threads() {
        assert_eq!([2, 4, 6, 8, 12, 16, 32].map(threads_do_modelo), [1, 2, 2, 2, 3, 4, 4]);
    }

    #[test]
    fn o_trecho_fecha_na_ultima_pausa() {
        let taxa = 16_000u32;
        let fala = |segundos: f32| -> Vec<f32> { (0..(segundos * taxa as f32) as usize).map(|i| 0.4 * (i as f32 * 0.3).sin()).collect() };
        let silencio = |segundos: f32| vec![0.001f32; (segundos * taxa as f32) as usize];
        // Fala, pausa de 0,8 s, fala: fecha no meio da pausa.
        let trecho = [fala(1.0), silencio(0.8), fala(0.5)].concat();
        let em = pausa_em(&trecho, taxa).expect("a pausa");
        assert!((em as f32 / taxa as f32 - 1.4).abs() < 0.05, "{}", em as f32 / taxa as f32);
        // Pausa curta (respiração) não fecha; silêncio antes de qualquer fala também não.
        assert_eq!(pausa_em(&[fala(1.0), silencio(0.2), fala(0.5)].concat(), taxa), None);
        assert_eq!(pausa_em(&[silencio(1.0), fala(0.5)].concat(), taxa), None);
        assert_eq!(pausa_em(&silencio(2.0).iter().map(|_| 0.).collect::<Vec<f32>>(), taxa), None);
        // Duas pausas: vale a última.
        let duas = [fala(0.5), silencio(0.7), fala(0.5), silencio(0.7), fala(0.3)].concat();
        assert!(pausa_em(&duas, taxa).unwrap() as f32 / taxa as f32 > 1.9);
        assert_eq!(juntar_frases("Roda os testes.", "Depois faz o commit."), "Roda os testes. Depois faz o commit.");
        assert_eq!(juntar_frases("", "Oi."), "Oi.");
        assert_eq!(juntar_frases("Oi.", ""), "Oi.");
    }

    #[test]
    fn no_silencio_o_texto_que_ja_existe_vale_e_o_modelo_nao_roda() {
        let taxa = 16_000u32;
        let fala = |segundos: f32| -> Vec<f32> { (0..(segundos * taxa as f32) as usize).map(|i| 0.4 * (i as f32 * 0.3).sin()).collect() };
        let silencio = |segundos: f32| vec![0.001f32; (segundos * taxa as f32) as usize];
        let parar = AtomicBool::new(false);
        // A frase já transcrita (até 1,3 s, com o fim em silêncio) e depois só silêncio: a volta
        // não chama o modelo (sem ele no disco, chamaria e apagaria o provisório).
        let mut a = Andamento { provisorio: "Roda os testes.".into(), coberto: (1.3 * taxa as f32) as usize, teto: 0.28, ..Andamento::default() };
        a.volta(&[fala(1.0), silencio(0.45)].concat(), 0, taxa, &parar);
        assert_eq!((a.provisorio.as_str(), a.confirmado.as_str(), a.ate), ("Roda os testes.", "", 0));
        // A pausa passou de meio segundo: a frase fica confirmada e o trecho anda até o meio dela.
        a.volta(&[fala(1.0), silencio(0.9)].concat(), 0, taxa, &parar);
        assert_eq!((a.provisorio.as_str(), a.confirmado.as_str()), ("", "Roda os testes."));
        assert!((a.ate as f32 / taxa as f32 - 1.45).abs() < 0.05, "{}", a.ate);
        // O que sobrou é só silêncio: sai da fila sem transcrever.
        let ate = a.ate;
        a.volta(&silencio(1.2), ate, taxa, &parar);
        assert!(a.ate > ate && a.provisorio.is_empty() && a.confirmado == "Roda os testes.");
        // O ruído parado da sala, antes de qualquer palavra, também não vai ao modelo.
        let ruido: Vec<f32> = (0..3 * taxa as usize).map(|i| 0.01 * ((i * 7919 % 1013) as f32 / 506.5 - 1.)).collect();
        let mut a = Andamento::default();
        a.volta(&ruido, 0, taxa, &parar);
        assert!(a.provisorio.is_empty() && a.confirmado.is_empty() && a.coberto == ruido.len() && a.ate > 0);
        assert!(!tem_dinamica(&niveis_de(&ruido, taxa).0, DINAMICA_DA_VOZ));
        assert!(tem_dinamica(&niveis_de(&[fala(0.5), silencio(0.3), fala(0.4)].concat(), taxa).0, DINAMICA_DA_VOZ));
        // Com meia palavra no fim do que já foi coberto, não é "só silêncio".
        let niveis = niveis_de(&[fala(1.0), silencio(0.5)].concat(), taxa).0;
        assert!(tem_fala_desde(&niveis, 55, 0.01));
        assert!(!tem_fala_desde(&niveis, 65, 0.01));
    }

    #[test]
    fn cada_palavra_vai_para_a_parte_onde_comeca() {
        let fichas: Vec<(f32, String)> = [(0.32, " R"), (0.56, "oda"), (0.88, " os"), (1.04, " test"), (1.28, "es"), (1.44, "."), (2.48, " F"), (2.64, "az"), (2.8, " o"), (2.96, " com"), (3.12, "ite"), (3.3, ".")]
            .map(|(t, f)| (t, f.to_string()))
            .to_vec();
        // O contexto até 1,0 s, a frase até 2,0 s e o resto: a palavra cortada vai inteira para
        // onde começa, e o ponto vai com ela.
        assert_eq!(repartir(&fichas, [1.0, 2.0]), ["Roda os".to_string(), "testes.".to_string(), "Faz o comite.".to_string()]);
        assert_eq!(repartir(&fichas, [0., f32::MAX]), [String::new(), "Roda os testes. Faz o comite.".to_string(), String::new()]);
        assert_eq!(repartir(&[], [1., 2.]), [String::new(), String::new(), String::new()]);
        // O trecho longo sem pausa é cortado no ponto mais calmo da segunda metade.
        let niveis: Vec<f32> = (0..100).map(|i| if (70..74).contains(&i) { 0.05 } else { 0.3 }).collect();
        assert!((70..74).contains(&ponto_calmo(&niveis)), "{}", ponto_calmo(&niveis));
        // O silêncio: 28 dB abaixo do mais alto; numa sala barulhenta, o ruído e um pouco mais;
        // e sem pausa ainda (o "ruído" é a fala), nunca acima de um quarto do mais alto.
        assert!((corte_do_silencio(0.5, 0.) - 0.0199).abs() < 1e-4);
        assert!((corte_do_silencio(0.5, 0.02) - 0.05).abs() < 1e-6);
        assert!((corte_do_silencio(0.5, 0.2) - 0.125).abs() < 1e-6);
        // Depois de um corte sem pausa, a palavra que veio dos dois lados entra uma vez só.
        let mut a = Andamento { confirmado: "Faz o commit e".into(), forcado: true, ..Andamento::default() };
        assert_eq!(a.com("e abre um pull request"), "Faz o commit e abre um pull request");
        assert_eq!(a.com("abre um pull request"), "Faz o commit e abre um pull request");
        a.forcado = false;
        assert_eq!(a.com("e abre"), "Faz o commit e e abre");
    }

    #[test]
    fn o_ronco_sai_e_a_voz_fica() {
        let tom = |hz: f32| -> Vec<f32> { (0..48_000).map(|i| (std::f32::consts::TAU * hz * i as f32 / 48_000.).sin()).collect() };
        let eficaz = |a: &[f32]| (a[24_000..].iter().map(|x| x * x).sum::<f32>() / 24_000.).sqrt();
        // 60 Hz cai a menos de um terço; 1 kHz passa quase inteiro.
        assert!(eficaz(&sem_ronco(&tom(60.), 48_000)) < 0.25);
        assert!(eficaz(&sem_ronco(&tom(1000.), 48_000)) > 0.68);
    }

    #[test]
    fn a_fala_baixa_sobe_e_o_silencio_nao() {
        let pico = |a: &[f32]| a.iter().fold(0f32, |m, x| m.max(x.abs()));
        assert!((pico(&no_volume_de_fala(&[0.01, -0.02, 0.005])) - 0.7).abs() < 1e-6);
        // Já alta, ou silêncio: como veio.
        assert_eq!(no_volume_de_fala(&[0.9, -0.5]), vec![0.9, -0.5]);
        assert_eq!(no_volume_de_fala(&[0.0002, -0.0001]), vec![0.0002, -0.0001]);
        // O fone baixo (pico de -48 dB) sobe.
        assert!((pico(&no_volume_de_fala(&[0.004, -0.002])) - 0.7).abs() < 1e-6);
    }

    #[test]
    fn o_texto_sai_sem_espacos_sobrando_e_o_silencio_da_vazio() {
        assert_eq!(arrumar("  Roda os  testes \n da Central. "), "Roda os testes da Central.");
        assert_eq!(transcrever(&Gravado { amostras: Vec::new(), taxa: 48_000 }).unwrap(), "");
    }

    /// Grava o microfone de verdade por `VITRAL_VOZ_SEGUNDOS` (padrão 4), guarda o WAV em
    /// `VITRAL_VOZ_SAIDA`, diz as medidas do sinal e o que o modelo entendeu:
    /// `cargo test grava_e_transcreve -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn grava_e_transcreve() {
        let segundos: u64 = std::env::var("VITRAL_VOZ_SEGUNDOS").ok().and_then(|s| s.parse().ok()).unwrap_or(4);
        let microfone = crate::voz::Microfone::abrir("").expect("o microfone");
        std::thread::sleep(std::time::Duration::from_secs(segundos));
        let gravado = microfone.fechar();
        let n = gravado.amostras.len().max(1) as f32;
        let media = gravado.amostras.iter().sum::<f32>() / n;
        let eficaz = (gravado.amostras.iter().map(|a| a * a).sum::<f32>() / n).sqrt();
        let pico = gravado.amostras.iter().fold(0f32, |m, a| m.max(a.abs()));
        let no_teto = gravado.amostras.iter().filter(|a| a.abs() > 0.98).count() as f32 / n;
        let cruzamentos = gravado.amostras.windows(2).filter(|p| (p[0] >= 0.) != (p[1] >= 0.)).count() as f32 / n;
        println!(
            "{:.1} s a {} Hz; média {media:.4}; eficaz {:.1} dB; pico {:.1} dB; no teto {:.1}%; cruzamentos por amostra {cruzamentos:.3}",
            gravado.segundos(),
            gravado.taxa,
            20. * eficaz.max(1e-9).log10(),
            20. * pico.max(1e-9).log10(),
            no_teto * 100.
        );
        if let Ok(saida) = std::env::var("VITRAL_VOZ_SAIDA") {
            sherpa_onnx::write(&saida, &gravado.amostras, gravado.taxa as i32);
        }
        println!("entendeu: {:?}", transcrever(&gravado));
    }

    /// Toca um WAV no tempo real dele para a transcrição ao vivo e mostra a legenda mudando:
    /// `VITRAL_VOZ_WAV=/caminho/fala.wav cargo test legenda_ao_vivo -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn legenda_ao_vivo() {
        let Ok(caminho) = std::env::var("VITRAL_VOZ_WAV") else { return };
        let onda = sherpa_onnx::Wave::read(&caminho).expect("o WAV");
        let (amostras, taxa) = (onda.samples().to_vec(), onda.sample_rate() as u32);
        let som = Arc::new(Som::default());
        let ao_vivo = AoVivo::comecar(som.clone());
        let (texto, comeco) = (ao_vivo.texto(), std::time::Instant::now());
        let mut antes = String::new();
        for pedaco in amostras.chunks(taxa as usize / 10) {
            som.alimentar(pedaco, taxa);
            std::thread::sleep(Duration::from_millis(100));
            let agora = texto.lock().unwrap().clone();
            if agora != antes {
                println!("{:5.1} s: {agora}", comeco.elapsed().as_secs_f32());
                antes = agora;
            }
        }
        let parou = std::time::Instant::now();
        let fim = ao_vivo.terminar(&Gravado { amostras, taxa });
        println!("parou aos {:.1} s; final em {:.2} s: {fim:?}", comeco.elapsed().as_secs_f32(), parou.elapsed().as_secs_f32());
    }

    /// Mostra as fichas e os tempos de um WAV, e o que o modelo entende de pedaços curtos dele
    /// (para ver a partir de que tamanho ele acerta a língua):
    /// `VITRAL_VOZ_WAV=/caminho/fala.wav cargo test fichas_e_pedacos -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn fichas_e_pedacos() {
        let Ok(caminho) = std::env::var("VITRAL_VOZ_WAV") else { return };
        let onda = sherpa_onnx::Wave::read(&caminho).expect("o WAV");
        let (amostras, taxa) = (onda.samples().to_vec(), onda.sample_rate() as u32);
        let inteiro = decodificar(&amostras, taxa).unwrap();
        println!("inteiro: {:?}", repartir(&inteiro.fichas, [0., f32::MAX])[1]);
        println!("fichas: {:?}", inteiro.fichas);
        for segundos in [1.0f32, 1.5, 2.0, 3.0] {
            let passo = (segundos * taxa as f32) as usize;
            let pedacos: Vec<String> = amostras.chunks(passo).map(|p| transcrever_trecho(p, taxa).unwrap()).collect();
            println!("de {segundos} em {segundos} s: {pedacos:?}");
        }
    }

    /// Baixa o modelo de verdade, do espelho, numa pasta vazia (o que acontece na primeira vez que
    /// alguém clica no microfone): o progresso só sobe e termina no tamanho do modelo, a soma de
    /// cada arquivo confere, nada `.parcial` sobra, o reconhecedor carrega e, com
    /// `VITRAL_VOZ_WAV`, transcreve a fala. Uma segunda chamada não baixa nada de novo.
    /// `XDG_DATA_HOME=<pasta vazia> cargo test baixa_o_modelo_de_verdade -- --ignored --nocapture`
    /// (são uns 670 MB).
    #[test]
    #[ignore]
    fn baixa_o_modelo_de_verdade() {
        let pasta = super::pasta_do_modelo().unwrap();
        assert!(!super::modelo_pronto(), "a pasta {} já tem o modelo: use uma XDG_DATA_HOME vazia", pasta.display());
        let (comeco, mut ultimo, mut voltou) = (std::time::Instant::now(), 0u64, false);
        let mut ultima_linha = std::time::Instant::now();
        super::baixar_modelo(&mut |feito| {
            voltou |= feito < ultimo;
            ultimo = feito;
            if ultima_linha.elapsed().as_secs() >= 10 {
                ultima_linha = std::time::Instant::now();
                println!("{} de {} MB em {:?}", feito / 1_000_000, super::tamanho_do_modelo() / 1_000_000, comeco.elapsed());
            }
        })
        .unwrap();
        println!("baixado em {:?}", comeco.elapsed());
        assert!(!voltou, "o progresso andou para trás");
        assert_eq!(ultimo, super::tamanho_do_modelo());
        assert!(super::modelo_pronto());
        let sobras: Vec<_> = std::fs::read_dir(&pasta).unwrap().filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.ends_with(".parcial")).collect();
        assert!(sobras.is_empty(), "{sobras:?}");
        // De novo: está tudo lá, nada a baixar (volta na hora, com o progresso cheio).
        let (de_novo, mut no_fim) = (std::time::Instant::now(), 0u64);
        super::baixar_modelo(&mut |feito| no_fim = feito).unwrap();
        assert!(de_novo.elapsed().as_secs() < 5 && no_fim == super::tamanho_do_modelo());
        super::aquecer().expect("o reconhecedor carrega o modelo baixado");
        if let Ok(wav) = std::env::var("VITRAL_VOZ_WAV") {
            let onda = sherpa_onnx::Wave::read(&wav).expect("o WAV");
            let gravado = super::Gravado { amostras: onda.samples().to_vec(), taxa: onda.sample_rate() as u32 };
            let texto = super::transcrever(&gravado).unwrap();
            println!("transcrito: {texto}");
            assert!(!texto.trim().is_empty());
        }
    }

    /// Transcreve um WAV de verdade com o modelo já baixado (não confere nada; serve para medir):
    /// `VITRAL_VOZ_WAV=/caminho/fala.wav cargo test transcreve_um_wav -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn transcreve_um_wav() {
        let Ok(caminho) = std::env::var("VITRAL_VOZ_WAV") else { return };
        let onda = sherpa_onnx::Wave::read(&caminho).expect("o WAV");
        let gravado = Gravado { amostras: onda.samples().to_vec(), taxa: onda.sample_rate() as u32 };
        for volta in 1..=2 {
            let comeco = std::time::Instant::now();
            let texto = transcrever(&gravado);
            println!("volta {volta}: {:.1} s de fala em {:.2} s -> {texto:?}", gravado.segundos(), comeco.elapsed().as_secs_f32());
        }
    }
}
