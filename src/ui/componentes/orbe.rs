//! A esfera da voz: o que aparece no meio da conversa enquanto o microfone ouve. É uma esfera de
//! partículas (dono, 27/11/2026: "faz uma esfera de partículas, e sem essa parte em volta, e faz
//! ele se mexer com o som"; e depois, no mesmo dia: "tá meio feio ainda"): pontos de luz
//! espalhados numa bola que gira devagar, em três tons do destaque, somando brilho onde se
//! cruzam. Com o som a bola incha e ondula como um líquido, clareia, e uma parte dos pontos
//! (cada um ligado a uma faixa do espectro) se solta da superfície e voa para fora.
//!
//! A primeira versão tinha pontos chapados numa espiral regular, por cima de uma bola escura: lia
//! como uma grade suja. Agora os pontos saem da espiral, cada um tem o seu tamanho, a luz deles
//! se soma (um halo em volta de cada um) e o escuro de trás é só uma penumbra larga, sem beira.
//!
//! Como o resto que anima aqui (`malha.rs`, os anéis), o desenho é UMA imagem feita na CPU por
//! quadro, e quem a pede é uma vista própria, por cima da conversa: a batida avisa só ela.

use std::f32::consts::PI;
use std::sync::{Arc, OnceLock};

use gpui_kit::*;

use super::malha::tom_do_destaque;
use crate::voz::{BANDAS, Som};

/// Quantos pontos na esfera.
pub const PARTICULAS: usize = 2400;
/// O teto do lado da imagem, em pontos do aparelho: acima disso ela é esticada.
const LADO_MAXIMO: u32 = 440;
/// Quantas imagens por segundo: a esfera é refeita na CPU (uns 4 ms cada no notebook do dono),
/// e a 30 ela já lê como contínua.
const QUADROS_POR_SEGUNDO: f64 = 30.;
/// O raio da esfera em repouso, em fração da metade do lado: o resto é folga para os voos.
const RAIO: f32 = 0.50;
/// O quanto o ponto mais solto voa além da superfície, com a faixa dele no máximo.
const VOO: f32 = 0.45;

/// O que muda de um quadro para o outro.
#[derive(Clone, Copy)]
pub struct QuadroDoOrbe {
    /// O relógio, em segundos.
    pub fase: f64,
    /// O volume, de 0 a 1.
    pub volume: f32,
    /// O nível de cada faixa do espectro, de 0 a 1.
    pub bandas: [f32; BANDAS],
}

/// As cores: os três tons dos pontos e a da penumbra de trás.
#[derive(Clone, Copy)]
pub struct CoresDoOrbe {
    pub ponto: [f32; 3],
    pub fria: [f32; 3],
    pub quente: [f32; 3],
    pub penumbra: [f32; 3],
}

/// Um número de 0 a 1 que é sempre o mesmo para o ponto `i` e o `sal`.
fn acaso(i: usize, sal: u32) -> f32 {
    let mut x = (i as u32).wrapping_mul(0x9E37_79B9) ^ sal.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    (x >> 8) as f32 / (1u32 << 24) as f32
}

/// O ponto `i` de `n` na esfera de raio 1: espalhados por igual (a espiral de Fibonacci) e cada
/// um tirado um pouco do lugar, para a espiral não aparecer como uma grade. O y vai de 1 (o
/// alto) a -1.
pub fn ponto_da_esfera(i: usize, n: usize) -> [f32; 3] {
    const AUREO: f32 = 2.399_963_2; // π(3 − √5)
    let y = 1. - 2. * (i as f32 + 0.5) / n as f32;
    let raio = (1. - y * y).max(0.).sqrt();
    let giro = i as f32 * AUREO;
    // A folga é a distância entre vizinhos.
    let folga = (4. * PI / n as f32).sqrt();
    let p = [raio * giro.cos() + (acaso(i, 1) - 0.5) * folga, y + (acaso(i, 2) - 0.5) * folga, raio * giro.sin() + (acaso(i, 3) - 0.5) * folga];
    let tamanho = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt().max(1e-6);
    p.map(|c| c / tamanho)
}

/// O que um ponto tem de seu, igual em todos os quadros.
pub struct Particula {
    /// Onde ele fica na esfera de raio 1.
    pub p: [f32; 3],
    /// A faixa do espectro dele: sorteada, com mais pontos nos graves (onde a voz mora).
    pub banda: usize,
    /// O quanto ele se solta da superfície, de 0 a 1: poucos voam longe, a maioria só levanta.
    solto: f32,
    /// O ritmo e o começo do cintilar dele.
    ritmo: f32,
    comeco: f32,
    /// O tamanho dele perto dos outros.
    porte: f32,
}

/// Os pontos da esfera, feitos uma vez.
pub fn particulas() -> &'static [Particula] {
    static PONTOS: OnceLock<Vec<Particula>> = OnceLock::new();
    PONTOS.get_or_init(|| {
        (0..PARTICULAS)
            .map(|i| Particula {
                p: ponto_da_esfera(i, PARTICULAS),
                banda: ((acaso(i, 4).powi(2) * BANDAS as f32) as usize).min(BANDAS - 1),
                solto: acaso(i, 5).powi(3),
                ritmo: 1.3 + 2.2 * acaso(i, 6),
                comeco: acaso(i, 7) * 2. * PI,
                porte: 0.75 + 0.6 * acaso(i, 8),
            })
            .collect()
    })
}

/// A ondulação da superfície em `p` no instante `t`, de -1 a 1: senos cruzados, que não se
/// repetem à vista e custam quase nada.
fn onda(p: [f32; 3], t: f32) -> f32 {
    let a = (p[0] * 2.1 + p[1] * 1.3 + t * 0.9).sin();
    let b = (p[1] * 2.6 - p[2] * 1.7 - t * 0.7).sin();
    let c = (p[2] * 2.3 + p[0] * 1.9 + t * 1.1).sin();
    let d = ((p[0] - p[1] + p[2]) * 4.3 + t * 1.6).sin();
    (a + b + c) / 3. * 0.8 + d * 0.2
}

/// Quanto o ponto sai da superfície, em fração do raio, e quanto disso é voo: a ondulação (um
/// respiro em silêncio, larga com o volume) e o voo dos pontos soltos, na medida da faixa de
/// cada um.
pub fn salto(ponto: &Particula, quadro: &QuadroDoOrbe) -> (f32, f32) {
    let volume = quadro.volume.clamp(0., 1.);
    let voo = quadro.bandas[ponto.banda].clamp(0., 1.) * (0.3 + 0.7 * volume) * VOO * ponto.solto;
    (onda(ponto.p, quadro.fase as f32) * (0.022 + 0.13 * volume) + 0.05 * volume + voo, voo)
}

/// A luz dos pontos somada em cada ponto da imagem (a cor já vezes o peso) e o peso.
fn acender(lado: usize, quadro: &QuadroDoOrbe, cores: &CoresDoOrbe) -> (Vec<[f32; 3]>, Vec<f32>) {
    let meio = lado as f32 / 2.;
    let t = quadro.fase as f32;
    let volume = quadro.volume.clamp(0., 1.);
    let raio = meio * RAIO * (1. + 0.06 * volume);
    // A bola gira no eixo de pé e balança devagar para a frente e para trás.
    let (seno, cosseno) = (t * 0.28).sin_cos();
    let (seno_tomba, cosseno_tomba) = (0.34 + 0.10 * (t * 0.23).sin()).sin_cos();
    let mut luz = vec![[0f32; 3]; lado * lado];
    let mut peso = vec![0f32; lado * lado];
    let escala = lado as f32 / 320.;
    for ponto in particulas() {
        let p = ponto.p;
        let (pulo, voo) = salto(ponto, quadro);
        let r = (1. + pulo) * raio;
        let (x, z) = (p[0] * cosseno + p[2] * seno, -p[0] * seno + p[2] * cosseno);
        let (y, z) = (p[1] * cosseno_tomba - z * seno_tomba, p[1] * seno_tomba + z * cosseno_tomba);
        let (x, y) = (meio + x * r, meio - y * r);
        // De 0 (atrás) a 1 (na frente): os de trás menores e mais apagados.
        let frente = (z + 1.) / 2.;
        let solto = (voo / VOO * 2.5).min(1.);
        // Cada ponto cintila no seu tempo.
        let cintila = 0.82 + 0.18 * (t * ponto.ritmo + ponto.comeco).sin();
        let brilho = (0.16 + 0.84 * frente * frente.sqrt()) * (0.80 + 0.35 * volume + 0.5 * solto) * cintila;
        let tamanho = escala * (0.50 + 0.70 * frente) * ponto.porte * (1. + 0.5 * solto);
        // O tom anda pela superfície: frio de um lado, quente do outro, mais claro quando voa.
        let tom = onda([p[2], p[0], p[1]], t * 0.6 + 4.);
        let base = if tom < 0. { mistura(cores.ponto, cores.fria, -tom) } else { mistura(cores.ponto, cores.quente, tom) };
        let cor = mistura(base, [1., 1., 1.], (0.12 * frente + 0.55 * solto + 0.15 * volume).min(0.85));
        // O miolo do ponto e o halo em volta dele.
        let halo = tamanho * 2.4 + 1.;
        let (por_halo, borda) = (1. / (halo * halo), (tamanho + 0.5) * (tamanho + 0.5));
        let (x0, x1) = ((x - halo).floor().max(0.) as usize, ((x + halo).ceil().max(0.) as usize).min(lado));
        let (y0, y1) = ((y - halo).floor().max(0.) as usize, ((y + halo).ceil().max(0.) as usize).min(lado));
        for linha in y0..y1 {
            let dy = linha as f32 + 0.5 - y;
            let de = linha * lado;
            for (coluna, (soma, w_total)) in luz[de + x0..de + x1].iter_mut().zip(&mut peso[de + x0..de + x1]).enumerate() {
                let dx = (x0 + coluna) as f32 + 0.5 - x;
                let d2 = dx * dx + dy * dy;
                let q = 1. - d2 * por_halo;
                if q <= 0. {
                    continue;
                }
                let miolo = if d2 < borda { (tamanho - d2.sqrt() + 0.5).min(1.) } else { 0. };
                let w = brilho * (miolo + 0.30 * q * q);
                *w_total += w;
                soma[0] += cor[0] * w;
                soma[1] += cor[1] * w;
                soma[2] += cor[2] * w;
            }
        }
    }
    (luz, peso)
}

/// A imagem da esfera em BGRA, `lado` por `lado`, com o alfa reto (a cor não vem multiplicada).
pub fn pintar_orbe(lado: usize, quadro: &QuadroDoOrbe, cores: &CoresDoOrbe) -> Vec<u8> {
    let (luz, peso) = acender(lado, quadro, cores);
    let meio = lado as f32 / 2.;
    let volume = quadro.volume.clamp(0., 1.);
    // O que depende só da distância ao centro, numa tabela pelo quadrado dela: o clarão fraco do
    // miolo, que cresce com a voz, e a penumbra de trás, larga e sem beira, só para os pontos
    // não se perderem no texto.
    const DEGRAUS: usize = 1024;
    const ALCANCE: f32 = 1.75;
    let limite = (meio * RAIO * ALCANCE).powi(2);
    let tabela: Vec<(f32, f32)> = (0..=DEGRAUS)
        .map(|i| {
            let longe = (i as f32 / DEGRAUS as f32).sqrt() * ALCANCE;
            ((0.05 + 0.13 * volume) * suave(1. - longe / 1.05).powi(2), 0.46 * suave(1. - longe / ALCANCE))
        })
        .collect();
    let canal = |v: f32| (v.clamp(0., 1.) * 255. + 0.5) as u8;
    let mut bgra = vec![0u8; lado * lado * 4];
    let por_limite = DEGRAUS as f32 / limite;
    let escuro = [canal(cores.penumbra[2]), canal(cores.penumbra[1]), canal(cores.penumbra[0])];
    for linha in 0..lado {
        let dy = linha as f32 + 0.5 - meio;
        let de = linha * lado;
        let saidas = bgra[de * 4..(de + lado) * 4].chunks_exact_mut(4);
        for (coluna, ((soma, w), saida)) in luz[de..de + lado].iter().zip(&peso[de..de + lado]).zip(saidas).enumerate() {
            let dx = coluna as f32 + 0.5 - meio;
            let d2 = dx * dx + dy * dy;
            let (clarao, sombra) = if d2 < limite { tabela[(d2 * por_limite) as usize] } else { (0., 0.) };
            let w = w + clarao;
            if w <= 0. {
                // Sem luz: só a penumbra (ou nada, fora dela).
                if sombra > 0. {
                    saida.copy_from_slice(&[escuro[0], escuro[1], escuro[2], canal(sombra)]);
                }
                continue;
            }
            let por_w = 1. / w;
            // Onde muita luz se soma, ela clareia.
            let clareia = ((w - 1.1) * 0.30).clamp(0., 0.55);
            // 1 − e^(−1,7w), pela fração que anda junto dela e custa uma divisão.
            let x = 1.7 * w;
            let a = 1. - 1. / (1. + x + 0.5 * x * x + x * x * x / 6.);
            let fundo = sombra * (1. - a);
            let por_total = 1. / (a + fundo).max(1e-6);
            let cor = [0, 1, 2].map(|c| {
                let dos_pontos = (soma[c] + cores.ponto[c] * clarao) * por_w;
                ((dos_pontos + (1. - dos_pontos) * clareia) * a + cores.penumbra[c] * fundo) * por_total
            });
            saida.copy_from_slice(&[canal(cor[2]), canal(cor[1]), canal(cor[0]), canal(a + fundo)]);
        }
    }
    bgra
}

/// A curva suave de 0 a 1 (3t² − 2t³), com `t` preso a esse trecho.
fn suave(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// De `a` para `b`, na medida `t` (0 é `a`, 1 é `b`).
fn mistura(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0., 1.);
    [0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * t)
}

/// A esfera enchendo a caixa onde está (quadrada), lendo o microfone a cada desenho. `fase` é o
/// relógio. Não pega clique.
pub fn orbe_da_voz(som: Arc<Som>, fase: f64) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |limites, _, window, cx| {
            let lado = limites.size.width.min(limites.size.height).as_f32();
            if lado < 8. {
                return;
            }
            let pontos = ((lado * window.scale_factor().max(0.5)).round() as u32).clamp(8, LADO_MAXIMO);
            // A fase em degraus: entre um e outro, a imagem guardada.
            let fase = (fase * QUADROS_POR_SEGUNDO).floor() / QUADROS_POR_SEGUNDO;
            let quadro = QuadroDoOrbe { fase, volume: som.volume(), bandas: som.bandas() };
            let de = |cor: Hsla| {
                let c = Rgba::from(cor);
                [c.r, c.g, c.b]
            };
            // Os três tons: o destaque do tema, um vizinho frio (para o ciano) e um quente (para
            // o violeta), os dois mais claros.
            let destaque = crate::tema::Cores::destaque();
            let vizinho = |giro: f32| Hsla { h: (destaque.h + giro).rem_euclid(1.), l: (destaque.l + 0.10).min(0.78), ..destaque };
            let cores = CoresDoOrbe { ponto: de(destaque), fria: de(vizinho(-0.09)), quente: de(vizinho(0.11)), penumbra: de(crate::tema::Cores::preto()) };
            // Uma imagem por quadro: a fase entra no estado, e a de antes sai do atlas.
            super::metal::pintar_imagem_guardada(limites, (pontos, pontos, 0x0b0e), (fase.to_bits(), None, tom_do_destaque().chave()), window, cx, || {
                pintar_orbe(pontos as usize, &quadro, &cores)
            });
        },
    )
    .size_full()
}

#[cfg(test)]
mod testes {
    // Sem `use super::*`: o `gpui_kit::*` de lá traz um `test` que toma o lugar do `#[test]`.
    use super::{BANDAS, CoresDoOrbe, PARTICULAS, QuadroDoOrbe, acender, particulas, pintar_orbe, ponto_da_esfera, salto};

    fn cores() -> CoresDoOrbe {
        CoresDoOrbe { ponto: [0.19, 0.44, 1.0], fria: [0.3, 0.75, 1.0], quente: [0.55, 0.45, 1.0], penumbra: [0.02, 0.02, 0.03] }
    }

    fn quadro(volume: f32, nivel: f32) -> QuadroDoOrbe {
        QuadroDoOrbe { fase: 1.5, volume, bandas: [nivel; BANDAS] }
    }

    /// A distância do centro até o ponto de luz mais longe (os claros, não a penumbra).
    fn alcance(bgra: &[u8], lado: usize) -> f32 {
        let meio = lado as f32 / 2.;
        let mut longe = 0f32;
        for (i, p) in bgra.chunks(4).enumerate() {
            if p[3] > 110 && p[0] > 150 {
                let (dx, dy) = ((i % lado) as f32 - meio, (i / lado) as f32 - meio);
                longe = longe.max((dx * dx + dy * dy).sqrt());
            }
        }
        longe
    }

    #[test]
    fn os_pontos_cobrem_a_esfera_por_igual() {
        let pontos: Vec<[f32; 3]> = (0..PARTICULAS).map(|i| ponto_da_esfera(i, PARTICULAS)).collect();
        assert!(pontos.iter().all(|p| ((p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt() - 1.).abs() < 1e-4));
        // Metade em cima e metade embaixo, metade na frente e metade atrás (a menos de 3%).
        let fracao = |f: &dyn Fn(&[f32; 3]) -> bool| pontos.iter().filter(|p| f(p)).count() as f32 / PARTICULAS as f32;
        assert!((fracao(&|p| p[1] > 0.) - 0.5).abs() < 0.03);
        assert!((fracao(&|p| p[2] > 0.) - 0.5).abs() < 0.03);
        assert!((fracao(&|p| p[0] > 0.) - 0.5).abs() < 0.03);
        // Toda faixa tem pontos, e os graves têm mais que os agudos.
        let mut por_faixa = [0usize; BANDAS];
        particulas().iter().for_each(|p| por_faixa[p.banda] += 1);
        assert!(por_faixa.iter().all(|n| *n > 0), "{por_faixa:?}");
        assert!(por_faixa[..BANDAS / 4].iter().sum::<usize>() > por_faixa[BANDAS * 3 / 4..].iter().sum::<usize>() * 2);
    }

    #[test]
    fn a_esfera_incha_e_os_pontos_voam_com_o_som() {
        let lado = 240;
        let (calada, falando) = (pintar_orbe(lado, &quadro(0., 0.), &cores()), pintar_orbe(lado, &quadro(1., 1.), &cores()));
        assert_eq!(calada.len(), lado * lado * 4);
        // Em silêncio os pontos ficam no raio de repouso (60 de 120); com o som, bem além.
        let (parada, alta) = (alcance(&calada, lado), alcance(&falando, lado));
        assert!((54. ..68.).contains(&parada), "parada {parada}");
        assert!(alta > parada + 18., "alta {alta}, parada {parada}");
        // Nada sai da imagem nem com o som no máximo, e o canto fica transparente.
        assert!(alta < 118., "alta {alta}");
        assert_eq!(calada[3], 0);
        assert_eq!(falando[3], 0);
        // Em silêncio ninguém voa, só o respiro; com a faixa cheia, os pontos mais soltos vão longe.
        let voos = |q: &QuadroDoOrbe| particulas().iter().map(|p| salto(p, q)).collect::<Vec<_>>();
        assert!(voos(&quadro(0., 0.)).iter().all(|(pulo, voo)| pulo.abs() <= 0.023 && *voo == 0.));
        let cheio = voos(&quadro(0.6, 1.));
        assert!(cheio.iter().any(|(_, voo)| *voo > 0.25));
        assert!(cheio.iter().filter(|(_, voo)| *voo < 0.05).count() > PARTICULAS / 2);
    }

    #[test]
    fn o_mesmo_quadro_da_a_mesma_imagem() {
        assert_eq!(pintar_orbe(96, &quadro(0.5, 0.4), &cores()), pintar_orbe(96, &quadro(0.5, 0.4), &cores()));
    }

    /// Grava a esfera num PNG para olhar (não confere nada) e diz quanto custa pintar uma:
    /// `VITRAL_ORBE=/tmp/orbe.png cargo test orbe_em_png -- --ignored --nocapture`. Saem quatro,
    /// da calada à fala cheia, por cima de um cartão escuro com faixas de "texto".
    #[test]
    #[ignore]
    fn orbe_em_png() {
        let Ok(destino) = std::env::var("VITRAL_ORBE") else { return };
        let lado = 400usize;
        let cores = CoresDoOrbe { ponto: [0.192, 0.439, 1.0], fria: [0.30, 0.74, 1.0], quente: [0.56, 0.47, 1.0], penumbra: [0.031, 0.035, 0.047] };
        let voz: [f32; BANDAS] = std::array::from_fn(|i| (0.55 + 0.45 * ((i as f32) * 0.55).sin()) * (1. - i as f32 / BANDAS as f32 * 0.8));
        let quadros = [(0., 0.), (0.3, 0.4), (0.6, 0.8), (1., 1.)].map(|(volume, ganho): (f32, f32)| QuadroDoOrbe { fase: 3.2, volume, bandas: voz.map(|b| b * ganho) });
        let _ = particulas();
        let antes = std::time::Instant::now();
        (0..20).for_each(|_| drop(acender(lado, &quadros[2], &cores)));
        let acesa = antes.elapsed().as_secs_f64() * 50.;
        let antes = std::time::Instant::now();
        (0..20).for_each(|_| drop(pintar_orbe(lado, &quadros[2], &cores)));
        eprintln!("cada esfera de {lado}: {:.2} ms (acender: {acesa:.2} ms)", antes.elapsed().as_secs_f64() * 50.);
        let imagens = quadros.map(|q| pintar_orbe(lado, &q, &cores));
        let largura = lado * imagens.len();
        let mut rgba = vec![0u8; largura * lado * 4];
        for (qual, bgra) in imagens.iter().enumerate() {
            for (i, p) in bgra.chunks(4).enumerate() {
                let (x, y) = (i % lado + qual * lado, i / lado);
                let fundo = if y % 22 < 2 && (x % lado) > 40 && (x % lado) < lado - 60 { [0.55, 0.56, 0.60] } else { [0.078, 0.086, 0.114] };
                let a = f32::from(p[3]) / 255.;
                let j = (y * largura + x) * 4;
                for c in 0..3 {
                    rgba[j + c] = ((f32::from(p[2 - c]) / 255. * a + fundo[c] * (1. - a)) * 255.) as u8;
                }
                rgba[j + 3] = 255;
            }
        }
        image::save_buffer(destino, &rgba, largura as u32, lado as u32, image::ColorType::Rgba8).unwrap();
    }
}
