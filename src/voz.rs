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
    atomic::{AtomicU32, Ordering},
    mpsc,
};
use std::time::Duration;

use cpal::traits::{DeviceTrait as _, HostTrait as _, StreamTrait as _};

/// Quantas faixas do espectro o círculo recebe.
pub const BANDAS: usize = 48;
/// O tamanho da janela da transformada (potência de 2). A 48 kHz são 21 ms.
const JANELA: usize = 1024;
/// O teto do que se guarda de uma fala: dez minutos, na taxa do aparelho.
const TETO_DA_FALA: Duration = Duration::from_secs(600);
/// De onde a onde vão as faixas: abaixo é ronco de ventoinha, acima a voz quase não tem nada.
const GRAVE: f32 = 90.;
const AGUDO: f32 = 7000.;
/// O chão e o teto do nível de uma faixa, em dB em relação ao fundo de escala: abaixo de -62 é
/// silêncio de sala, e a fala normal perto do microfone bate em -18.
const DB_DO_SILENCIO: f32 = -62.;
const DB_DO_CHEIO: f32 = -18.;

/// O que o microfone está ouvindo agora, para quem desenha: lido de qualquer thread.
pub struct Som {
    bandas: Mutex<[f32; BANDAS]>,
    volume: AtomicU32,
    amostras: Mutex<Vec<f32>>,
    taxa: AtomicU32,
    erro: Mutex<Option<String>>,
}

impl Default for Som {
    fn default() -> Self {
        Som { bandas: Mutex::new([0.; BANDAS]), volume: AtomicU32::new(0), amostras: Mutex::default(), taxa: AtomicU32::new(0), erro: Mutex::default() }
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

    /// O erro que o aparelho deu no meio da fala, se deu (o microfone saiu da tomada).
    pub fn erro(&self) -> Option<String> {
        self.erro.lock().unwrap_or_else(|e| e.into_inner()).clone()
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
}

/// O microfone aberto. Soltar (ou `fechar`) fecha a entrada.
pub struct Microfone {
    parar: mpsc::Sender<()>,
    som: Arc<Som>,
    fio: Option<std::thread::JoinHandle<()>>,
}

impl Microfone {
    /// Abre a entrada padrão do sistema. O erro é a frase para a pessoa ler.
    pub fn abrir() -> Result<Self, String> {
        let som = Arc::new(Som::default());
        let (parar, parou) = mpsc::channel::<()>();
        let (pronto, abriu) = mpsc::channel::<Result<(), String>>();
        let do_fio = som.clone();
        let fio = std::thread::Builder::new()
            .name("vitral-voz".into())
            .spawn(move || {
                let fluxo = match abrir_fluxo(do_fio) {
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
        match abriu.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(())) => Ok(Microfone { parar, som, fio: Some(fio) }),
            Ok(Err(erro)) => Err(erro),
            Err(_) => Err("O microfone não respondeu.".into()),
        }
    }

    pub fn som(&self) -> Arc<Som> {
        self.som.clone()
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

fn abrir_fluxo(som: Arc<Som>) -> Result<cpal::Stream, String> {
    let aparelho = cpal::default_host().default_input_device().ok_or("Nenhum microfone encontrado.")?;
    let suportado = aparelho.default_input_config().map_err(|e| format!("O microfone não disse como grava: {e}"))?;
    let (formato, config) = (suportado.sample_format(), suportado.config());
    let (canais, taxa) = (usize::from(config.channels).max(1), config.sample_rate);
    som.taxa.store(taxa, Ordering::Relaxed);
    let do_erro = som.clone();
    let erro = move |e: cpal::Error| {
        *do_erro.erro.lock().unwrap_or_else(|e| e.into_inner()) = Some(format!("O microfone parou: {e}"));
    };
    let mut ouvido = Ouvido::novo(som, taxa);
    let fluxo = match formato {
        cpal::SampleFormat::F32 => aparelho.build_input_stream(config, move |dados: &[f32], _: &_| ouvido.receber(dados.iter().copied(), canais), erro, None),
        cpal::SampleFormat::I16 => {
            aparelho.build_input_stream(config, move |dados: &[i16], _: &_| ouvido.receber(dados.iter().map(|a| f32::from(*a) / 32768.), canais), erro, None)
        }
        cpal::SampleFormat::U16 => aparelho.build_input_stream(
            config,
            move |dados: &[u16], _: &_| ouvido.receber(dados.iter().map(|a| (f32::from(*a) - 32768.) / 32768.), canais),
            erro,
            None,
        ),
        cpal::SampleFormat::I32 => aparelho.build_input_stream(
            config,
            move |dados: &[i32], _: &_| ouvido.receber(dados.iter().map(|a| *a as f32 / 2_147_483_648.), canais),
            erro,
            None,
        ),
        outro => return Err(format!("O microfone grava num formato que o Vitral não lê ({outro:?}).")),
    }
    .map_err(|e| format!("Não deu para abrir o microfone: {e}"))?;
    fluxo.play().map_err(|e| format!("O microfone não começou a gravar: {e}"))?;
    Ok(fluxo)
}

/// O que roda dentro da chamada do aparelho: junta os canais, guarda a fala e mede.
struct Ouvido {
    som: Arc<Som>,
    taxa: u32,
    teto: usize,
    /// As últimas `JANELA` amostras, em anel, e quantas chegaram desde a última medida.
    anel: Vec<f32>,
    cabeca: usize,
    novas: usize,
    /// Os níveis de antes: cada faixa sobe na hora e desce devagar, para a barra não tremer.
    niveis: [f32; BANDAS],
    volume: f32,
}

impl Ouvido {
    fn novo(som: Arc<Som>, taxa: u32) -> Self {
        let teto = (TETO_DA_FALA.as_secs() as usize) * taxa as usize;
        Ouvido { som, taxa, teto, anel: vec![0.; JANELA], cabeca: 0, novas: 0, niveis: [0.; BANDAS], volume: 0. }
    }

    fn receber(&mut self, intercaladas: impl Iterator<Item = f32>, canais: usize) {
        let mut mono: Vec<f32> = Vec::new();
        let (mut soma, mut n) = (0., 0);
        for amostra in intercaladas {
            soma += amostra;
            n += 1;
            if n == canais {
                mono.push(soma / canais as f32);
                (soma, n) = (0., 0);
            }
        }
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
        let agora = niveis_das_bandas(&espectro(&em_ordem), self.taxa);
        // Meia janela é uns 10 ms a 48 kHz: a descida de 12% por medida some em uns 200 ms.
        for (antes, novo) in self.niveis.iter_mut().zip(agora) {
            *antes = if novo > *antes { novo } else { *antes * 0.88 + novo * 0.12 };
        }
        let eficaz = (em_ordem.iter().map(|a| a * a).sum::<f32>() / JANELA as f32).sqrt();
        let volume = nivel_de(20. * eficaz.max(1e-9).log10());
        self.volume = if volume > self.volume { volume } else { self.volume * 0.85 + volume * 0.15 };
        *self.som.bandas.lock().unwrap_or_else(|e| e.into_inner()) = self.niveis;
        self.som.volume.store(self.volume.to_bits(), Ordering::Relaxed);
    }
}

/// O nível (0 a 1) de uma medida em dB em relação ao fundo de escala.
fn nivel_de(db: f32) -> f32 {
    ((db - DB_DO_SILENCIO) / (DB_DO_CHEIO - DB_DO_SILENCIO)).clamp(0., 1.)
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

/// O nível de cada faixa a partir do espectro: a frequência mais forte de cada uma.
fn niveis_das_bandas(espectro: &[f32], taxa: u32) -> [f32; BANDAS] {
    let mut picos = [0f32; BANDAS];
    let por_ponto = taxa as f32 / (espectro.len() * 2) as f32;
    for (k, amplitude) in espectro.iter().enumerate() {
        if let Some(banda) = banda_de(k as f32 * por_ponto) {
            picos[banda] = picos[banda].max(*amplitude);
        }
    }
    // Nos graves cada faixa é mais estreita que um ponto da transformada: a que ficou sem ponto
    // herda a vizinha de baixo, para o círculo não ter barra morta.
    let mut niveis = [0f32; BANDAS];
    let mut anterior = 0f32;
    for (nivel, pico) in niveis.iter_mut().zip(picos) {
        let pico = if pico > 0. { pico } else { anterior };
        anterior = pico;
        *nivel = nivel_de(20. * pico.max(1e-9).log10());
    }
    niveis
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
        let niveis = niveis_das_bandas(&espectro(&seno(1000., 0.5, taxa)), taxa);
        let mais_forte = niveis.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
        assert_eq!(Some(mais_forte), banda_de(1000.));
        assert!(niveis[mais_forte] > 0.9, "o tom de meia amplitude enche a faixa: {}", niveis[mais_forte]);
        // Longe do tom, nada.
        assert!(niveis[banda_de(5000.).unwrap()] < 0.05);
        assert!(niveis_das_bandas(&espectro(&vec![0.; JANELA]), taxa).iter().all(|n| *n == 0.));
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
        let mut ouvido = Ouvido::novo(som.clone(), 48_000);
        // Dois canais iguais: o mono é o próprio tom.
        let tom = seno(1000., 0.5, 48_000);
        ouvido.receber(tom.iter().flat_map(|a| [*a, *a]), 2);
        assert_eq!(som.amostras.lock().unwrap().len(), JANELA);
        assert!(som.volume() > 0.5, "volume {}", som.volume());
        assert!(som.bandas()[banda_de(1000.).unwrap()] > 0.5);
        // O silêncio depois desce o nível aos poucos, sem zerar de uma vez.
        ouvido.receber(std::iter::repeat_n(0., JANELA), 1);
        let depois = som.bandas()[banda_de(1000.).unwrap()];
        assert!(depois > 0. && depois < 0.95, "depois {depois}");
    }

    #[test]
    fn a_fala_guardada_tem_teto() {
        let som = Arc::new(Som::default());
        let mut ouvido = Ouvido::novo(som.clone(), 8);
        ouvido.teto = 10;
        ouvido.receber(std::iter::repeat_n(0.1, 64), 1);
        assert_eq!(som.amostras.lock().unwrap().len(), 10);
    }
}
