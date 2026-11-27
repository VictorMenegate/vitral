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
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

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

/// Baixa o que falta do modelo. `progresso` recebe os bytes já no disco, do total de
/// `tamanho_do_modelo()`. O erro é a frase para a pessoa ler.
pub fn baixar_modelo(progresso: &mut dyn FnMut(u64)) -> Result<(), String> {
    let pasta = pasta_do_modelo().ok_or("Sem a pasta de dados do usuário.")?;
    std::fs::create_dir_all(&pasta).map_err(|e| format!("Não deu para criar a pasta do modelo de voz: {e}"))?;
    let rede = Rede::nova(&format!("Vitral/{}", crate::atualizacao::VERSAO));
    let mut antes = 0u64;
    for arquivo in &MODELO {
        let destino = pasta.join(arquivo.nome);
        if !std::fs::metadata(&destino).is_ok_and(|m| m.len() == arquivo.tamanho) {
            let parcial = pasta.join(format!("{}.parcial", arquivo.nome));
            let baixado = rede.arquivo(&format!("{ESPELHO}/{}", arquivo.nome), &parcial, arquivo.tamanho, arquivo.sha256, &mut |feito| progresso(antes + feito));
            if let Err(erro) = baixado {
                let _ = std::fs::remove_file(&parcial);
                return Err(match erro {
                    Baixar::Rede(e) => format!("O download do modelo de voz parou: {e}"),
                    Baixar::Diferente => "O modelo de voz veio diferente do esperado. Tente de novo mais tarde.".to_string(),
                    Baixar::Disco(e) => format!("Não deu para gravar o modelo de voz: {e}"),
                });
            }
            std::fs::rename(&parcial, &destino).map_err(|e| format!("Não deu para gravar o modelo de voz: {e}"))?;
        }
        antes += arquivo.tamanho;
        progresso(antes);
    }
    Ok(())
}

/// O reconhecedor carregado (leva uns 2 s e uns 700 MB de memória): fica de pé depois da primeira
/// fala, para as seguintes saírem na hora.
static RECONHECEDOR: Mutex<Option<OfflineRecognizer>> = Mutex::new(None);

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
    // Quatro threads, ou menos numa máquina menor: acima disso o ganho some e a janela engasga.
    config.model_config.num_threads = std::thread::available_parallelism().map_or(2, |n| n.get().min(4)) as i32;
    OfflineRecognizer::create(&config).ok_or_else(|| "O modelo de voz não carregou.".to_string())
}

/// O texto do que foi falado. Bloqueia (segundos): chamar fora da thread da janela.
pub fn transcrever(gravado: &Gravado) -> Result<String, String> {
    transcrever_trecho(&gravado.amostras, gravado.taxa)
}

fn transcrever_trecho(amostras: &[f32], taxa: u32) -> Result<String, String> {
    let gravado = &Gravado { amostras: amostras.to_vec(), taxa };
    if gravado.amostras.is_empty() || gravado.taxa == 0 {
        return Ok(String::new());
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
    fluxo.accept_waveform(gravado.taxa as i32, &amostras);
    reconhecedor.decode(&fluxo);
    Ok(arrumar(&fluxo.get_result().map(|r| r.text).unwrap_or_default()))
}

/// A transcrição enquanto a pessoa fala (dono, 27/11/2026: "tem como ir aparecendo enquanto tô
/// falando?"). O Parakeet não é um modelo de fluxo: transcreve um trecho inteiro por vez. Então
/// uma thread relê a fala em curso a cada volta: o que veio antes de uma pausa (`pausa_em`) é
/// transcrito uma vez e fica confirmado; o resto, a frase que ainda está sendo dita, é transcrito
/// de novo a cada volta e pode mudar. Sem pausa, o trecho é fechado à força em `TRECHO_MAXIMO`,
/// para a volta não ficar mais longa que a fala.
pub struct AoVivo {
    texto: Arc<Mutex<String>>,
    parar: Arc<AtomicBool>,
    fio: Option<std::thread::JoinHandle<(String, usize)>>,
}

/// Entre uma volta e a seguinte: o custo de cada volta já espaça o resto.
const ENTRE_VOLTAS: Duration = Duration::from_millis(350);
/// Menos fala nova que isto não vale uma volta.
const TRECHO_MINIMO: f32 = 0.6;
const TRECHO_MAXIMO: f32 = 14.;

impl AoVivo {
    /// Começa a acompanhar o microfone. Sem o modelo no disco, não mostra nada (e o `terminar`
    /// devolve o erro de sempre).
    pub fn comecar(som: Arc<Som>) -> Self {
        let (texto, parar) = (Arc::new(Mutex::new(String::new())), Arc::new(AtomicBool::new(false)));
        let (do_fio, parar_o_fio) = (texto.clone(), parar.clone());
        let fio = std::thread::Builder::new()
            .name("vitral-voz-ao-vivo".into())
            .spawn(move || {
                // O confirmado e até que amostra ele vai.
                let (mut confirmado, mut ate) = (String::new(), 0usize);
                while !parar_o_fio.load(Ordering::Relaxed) {
                    std::thread::sleep(ENTRE_VOLTAS);
                    let taxa = som.taxa();
                    let trecho = som.desde(ate);
                    if taxa == 0 || (trecho.len() as f32) < TRECHO_MINIMO * taxa as f32 {
                        continue;
                    }
                    // Fecha o que veio antes da última pausa (ou o trecho todo, se ficou longo).
                    let longo = trecho.len() as f32 > TRECHO_MAXIMO * taxa as f32;
                    let fecha_em = pausa_em(&trecho, taxa).or(longo.then_some(trecho.len()));
                    if let Some(fim) = fecha_em {
                        if let Ok(frase) = transcrever_trecho(&trecho[..fim], taxa) {
                            confirmado = juntar_frases(&confirmado, &frase);
                        }
                        ate += fim;
                    }
                    // A frase em curso, provisória.
                    let resto = &trecho[fecha_em.unwrap_or(0)..];
                    let provisorio = if (resto.len() as f32) >= TRECHO_MINIMO * taxa as f32 && !parar_o_fio.load(Ordering::Relaxed) {
                        transcrever_trecho(resto, taxa).unwrap_or_default()
                    } else {
                        String::new()
                    };
                    *do_fio.lock().unwrap_or_else(|e| e.into_inner()) = juntar_frases(&confirmado, &provisorio);
                }
                (confirmado, ate)
            })
            .ok();
        AoVivo { texto, parar, fio }
    }

    /// O texto até agora: o confirmado e a frase em curso.
    pub fn texto(&self) -> Arc<Mutex<String>> {
        self.texto.clone()
    }

    /// A fala acabou: transcreve só o que ainda não estava confirmado e devolve o texto inteiro.
    /// Bloqueia (segundos): chamar fora da thread da janela.
    pub fn terminar(mut self, gravado: &Gravado) -> Result<String, String> {
        self.parar.store(true, Ordering::Relaxed);
        let (confirmado, ate) = self.fio.take().and_then(|fio| fio.join().ok()).unwrap_or_default();
        let resto = gravado.amostras.get(ate..).unwrap_or_default();
        Ok(juntar_frases(&confirmado, &transcrever_trecho(resto, gravado.taxa)?))
    }
}

impl Drop for AoVivo {
    fn drop(&mut self) {
        self.parar.store(true, Ordering::Relaxed);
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

/// Onde fechar o trecho: o meio da ÚLTIMA pausa dele (meio segundo ou mais de quase silêncio,
/// com fala antes), em amostras. `None` sem pausa: a frase ainda está sendo dita. O "quase
/// silêncio" é relativo ao mais alto do trecho (28 dB abaixo), porque cada microfone tem o seu
/// chão de ruído.
fn pausa_em(amostras: &[f32], taxa: u32) -> Option<usize> {
    let quadro = (taxa as usize / 50).max(1);
    let niveis: Vec<f32> = amostras.chunks(quadro).map(|q| (q.iter().map(|a| a * a).sum::<f32>() / q.len() as f32).sqrt()).collect();
    let mais_alto = niveis.iter().cloned().fold(0f32, f32::max);
    if mais_alto <= 0. {
        return None;
    }
    let corte = mais_alto * 10f32.powf(-28. / 20.);
    let pausa_minima = 25; // meio segundo, em quadros de 20 ms
    let (mut fim, mut achada) = (niveis.len(), None);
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
        if fim - comeco >= pausa_minima && niveis[..comeco].iter().any(|n| *n >= corte) {
            achada = Some((comeco + fim) / 2 * quadro);
            break;
        }
        fim = comeco;
    }
    achada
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
        let microfone = crate::voz::Microfone::abrir().expect("o microfone");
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
