//! A esfera da voz: o que aparece no meio da conversa enquanto o microfone ouve. É uma esfera de
//! partículas (dono, 27/11/2026: "faz uma esfera de partículas, e sem essa parte em volta, e faz
//! ele se mexer com o som"; antes eram um miolo com a malha e barras do espectro em volta, numa
//! chapa escura): pontos espalhados por igual na superfície de uma bola que gira devagar. Com o
//! som, a bola incha, gira mais depressa e cada ponto salta para fora, na medida da faixa do
//! espectro da altura dele (os graves no alto, os agudos embaixo) e de uma ondulação que anda
//! pela superfície. Os pontos da frente são maiores e mais claros que os de trás.
//!
//! Como o resto que anima aqui (`malha.rs`, os anéis), o desenho é UMA imagem feita na CPU por
//! quadro, e quem a pede é uma vista própria, por cima da conversa: a batida avisa só ela.

use std::sync::Arc;

use gpui_kit::*;

use super::malha::tom_do_destaque;
use crate::voz::{BANDAS, Som};

/// Quantos pontos na esfera.
pub const PARTICULAS: usize = 1300;
/// O teto do lado da imagem, em pontos do aparelho: acima disso ela é esticada.
const LADO_MAXIMO: u32 = 440;
/// Quantas imagens por segundo: a esfera é refeita na CPU, e a 30 ela já lê como contínua.
const QUADROS_POR_SEGUNDO: f64 = 30.;
/// O raio da esfera em repouso, em fração da metade do lado: o resto é folga para os saltos.
const RAIO: f32 = 0.60;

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

/// As cores: a dos pontos e a da penumbra que fica atrás da esfera (só dentro dela).
#[derive(Clone, Copy)]
pub struct CoresDoOrbe {
    pub ponto: [f32; 3],
    pub penumbra: [f32; 3],
}

/// O ponto `i` de `n` na esfera de raio 1, espalhados por igual (a espiral de Fibonacci): o y vai
/// de 1 (o alto) a -1.
pub fn ponto_da_esfera(i: usize, n: usize) -> [f32; 3] {
    const AUREO: f32 = 2.399_963_2; // π(3 − √5)
    let y = 1. - 2. * (i as f32 + 0.5) / n as f32;
    let raio = (1. - y * y).max(0.).sqrt();
    let giro = i as f32 * AUREO;
    [raio * giro.cos(), y, raio * giro.sin()]
}

/// A faixa do espectro de um ponto, pela altura dele: os graves no alto, os agudos embaixo.
pub fn banda_do_ponto(y: f32) -> usize {
    (((1. - y.clamp(-1., 1.)) / 2.) * (BANDAS - 1) as f32).round() as usize
}

/// Quanto o ponto `p` salta para fora (em fração do raio): o som da faixa dele e a ondulação que
/// anda pela superfície, as duas na medida do volume; em silêncio, só um respiro.
pub fn salto(p: [f32; 3], quadro: &QuadroDoOrbe) -> f32 {
    let t = quadro.fase as f32;
    let volume = quadro.volume.clamp(0., 1.);
    let banda = quadro.bandas[banda_do_ponto(p[1])].clamp(0., 1.);
    // Três senos cruzados: uma onda que não se repete à vista e custa quase nada.
    let onda = (p[0] * 3.1 + t * 1.7).sin() * (p[1] * 2.7 - t * 1.3).sin() * (p[2] * 3.7 + t * 1.1).sin();
    0.02 * onda + volume * (0.07 + 0.16 * onda.abs()) + banda * volume.max(0.25) * 0.30
}

/// A imagem da esfera em BGRA, `lado` por `lado`, com o alfa reto (a cor não vem multiplicada).
pub fn pintar_orbe(lado: usize, quadro: &QuadroDoOrbe, cores: &CoresDoOrbe) -> Vec<u8> {
    let meio = lado as f32 / 2.;
    let volume = quadro.volume.clamp(0., 1.);
    let raio = meio * RAIO * (1. + 0.05 * volume);
    // A bola gira no eixo de pé (mais depressa com o som) e fica um pouco deitada para a frente.
    let giro = quadro.fase as f32 * 0.35 + volume * 0.25;
    let (seno, cosseno) = giro.sin_cos();
    let (seno_tomba, cosseno_tomba) = 0.32f32.sin_cos();
    // Os pontos na tela: (x, y, profundidade de -1 atrás a 1 na frente, energia).
    let mut pontos: Vec<[f32; 4]> = (0..PARTICULAS)
        .map(|i| {
            let p = ponto_da_esfera(i, PARTICULAS);
            let pulo = salto(p, quadro);
            let r = 1. + pulo;
            let (x, z) = (p[0] * cosseno + p[2] * seno, -p[0] * seno + p[2] * cosseno);
            let (y, z) = (p[1] * cosseno_tomba - z * seno_tomba, p[1] * seno_tomba + z * cosseno_tomba);
            [meio + x * r * raio, meio - y * r * raio, z, (pulo / 0.45).clamp(0., 1.)]
        })
        .collect();
    // De trás para a frente: os da frente cobrem os de trás.
    pontos.sort_by(|a, b| a[2].total_cmp(&b[2]));

    let mut cor = vec![[0f32; 3]; lado * lado];
    let mut alfa = vec![0f32; lado * lado];
    // A penumbra: só dentro da esfera, para os pontos não se perderem no texto atrás.
    let alcance = (raio * 1.12).ceil() as usize;
    let (de, ate) = ((meio as usize).saturating_sub(alcance), ((meio as usize) + alcance).min(lado));
    for linha in de..ate {
        for coluna in de..ate {
            let (dx, dy) = (coluna as f32 + 0.5 - meio, linha as f32 + 0.5 - meio);
            let a = 0.62 * suave(1. - ((dx * dx + dy * dy).sqrt() - raio * 0.55) / (raio * 0.55));
            if a > 0. {
                cor[linha * lado + coluna] = cores.penumbra;
                alfa[linha * lado + coluna] = a;
            }
        }
    }
    let escala = lado as f32 / 320.;
    for [x, y, z, energia] in pontos {
        let frente = (z + 1.) / 2.;
        let tamanho = (0.75 + 1.25 * frente) * escala * (1. + 0.6 * energia);
        let opacidade = (0.22 + 0.78 * frente * frente) * (0.75 + 0.25 * energia);
        // Mais claro com a energia e com a frente.
        let clareia = 0.10 + 0.55 * energia + 0.15 * frente;
        let do_ponto = cores.ponto.map(|c| c + (1. - c) * clareia.min(1.));
        let alcance = tamanho + 1.;
        let (x0, x1) = ((x - alcance).floor().max(0.) as usize, ((x + alcance).ceil() as usize).min(lado));
        let (y0, y1) = ((y - alcance).floor().max(0.) as usize, ((y + alcance).ceil() as usize).min(lado));
        for linha in y0..y1 {
            for coluna in x0..x1 {
                let (dx, dy) = (coluna as f32 + 0.5 - x, linha as f32 + 0.5 - y);
                let cobertura = (tamanho - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0., 1.);
                if cobertura > 0. {
                    let i = linha * lado + coluna;
                    sobre(&mut cor[i], &mut alfa[i], do_ponto, cobertura * opacidade);
                }
            }
        }
    }
    let canal = |v: f32| (v.clamp(0., 1.) * 255. + 0.5) as u8;
    let mut bgra = Vec::with_capacity(lado * lado * 4);
    for (c, a) in cor.iter().zip(&alfa) {
        bgra.extend_from_slice(&[canal(c[2]), canal(c[1]), canal(c[0]), canal(*a)]);
    }
    bgra
}

/// A curva suave de 0 a 1 (3t² − 2t³), com `t` preso a esse trecho.
fn suave(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Põe `de_cima` (com a cobertura `a`) por cima de `cor`/`alfa`, em alfa reto.
fn sobre(cor: &mut [f32; 3], alfa: &mut f32, de_cima: [f32; 3], a: f32) {
    if a <= 0. {
        return;
    }
    let total = a + *alfa * (1. - a);
    for (c, nova) in cor.iter_mut().zip(de_cima) {
        *c = (nova * a + *c * *alfa * (1. - a)) / total.max(1e-6);
    }
    *alfa = total;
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
            // A fase em degraus de um trigésimo de segundo: entre um e outro, a imagem guardada.
            let fase = (fase * QUADROS_POR_SEGUNDO).floor() / QUADROS_POR_SEGUNDO;
            let quadro = QuadroDoOrbe { fase, volume: som.volume(), bandas: som.bandas() };
            let de = |cor: Hsla| {
                let c = Rgba::from(cor);
                [c.r, c.g, c.b]
            };
            let cores = CoresDoOrbe { ponto: de(crate::tema::Cores::destaque()), penumbra: de(crate::tema::Cores::preto()) };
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
    use super::{BANDAS, CoresDoOrbe, PARTICULAS, QuadroDoOrbe, banda_do_ponto, pintar_orbe, ponto_da_esfera, salto};

    fn cores() -> CoresDoOrbe {
        CoresDoOrbe { ponto: [0.2, 0.5, 1.0], penumbra: [0.02, 0.02, 0.03] }
    }

    fn quadro(volume: f32, nivel: f32) -> QuadroDoOrbe {
        QuadroDoOrbe { fase: 1.5, volume, bandas: [nivel; BANDAS] }
    }

    /// A distância do centro até o ponto pintado mais longe (pelos pontos claros, não a penumbra).
    fn alcance(bgra: &[u8], lado: usize) -> f32 {
        let meio = lado as f32 / 2.;
        let mut longe = 0f32;
        for (i, p) in bgra.chunks(4).enumerate() {
            if p[3] > 60 && p[0] > 120 {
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
        // Os graves no alto, os agudos embaixo.
        assert_eq!(banda_do_ponto(1.), 0);
        assert_eq!(banda_do_ponto(-1.), BANDAS - 1);
    }

    #[test]
    fn a_esfera_incha_e_os_pontos_saltam_com_o_som() {
        let lado = 240;
        let (calada, falando) = (pintar_orbe(lado, &quadro(0., 0.), &cores()), pintar_orbe(lado, &quadro(1., 1.), &cores()));
        assert_eq!(calada.len(), lado * lado * 4);
        // Em silêncio os pontos ficam no raio de repouso (72 de 120); com o som, bem além.
        let (parada, alta) = (alcance(&calada, lado), alcance(&falando, lado));
        assert!((68. ..80.).contains(&parada), "parada {parada}");
        assert!(alta > parada + 18., "alta {alta}, parada {parada}");
        // Nada sai da imagem nem com o som no máximo, e o canto fica transparente.
        assert!(alta < 119., "alta {alta}");
        assert_eq!(calada[3], 0);
        assert_eq!(falando[3], 0);
        // O salto de um ponto cresce com a faixa dele.
        let p = ponto_da_esfera(10, PARTICULAS);
        assert!(salto(p, &quadro(0.6, 1.)) > salto(p, &quadro(0.6, 0.)) + 0.15);
        assert!(salto(p, &quadro(0., 0.)).abs() <= 0.02);
    }

    #[test]
    fn o_mesmo_quadro_da_a_mesma_imagem() {
        assert_eq!(pintar_orbe(96, &quadro(0.5, 0.4), &cores()), pintar_orbe(96, &quadro(0.5, 0.4), &cores()));
    }

    /// Grava a esfera num PNG para olhar (não confere nada): `VITRAL_ORBE=/tmp/orbe.png cargo test
    /// orbe_em_png -- --ignored`. Sai a calada à esquerda e a falando à direita.
    #[test]
    #[ignore]
    fn orbe_em_png() {
        let Ok(destino) = std::env::var("VITRAL_ORBE") else { return };
        let lado = 320usize;
        let cores = CoresDoOrbe { ponto: [0.192, 0.439, 1.0], penumbra: [0.031, 0.035, 0.047] };
        let bandas: [f32; BANDAS] = std::array::from_fn(|i| (0.55 + 0.45 * ((i as f32) * 0.55).sin()) * (1. - i as f32 / BANDAS as f32 * 0.5));
        let imagens = [pintar_orbe(lado, &QuadroDoOrbe { fase: 3.2, volume: 0., bandas: [0.; BANDAS] }, &cores), pintar_orbe(lado, &QuadroDoOrbe { fase: 3.2, volume: 0.8, bandas }, &cores)];
        // Por cima de um cartão escuro com faixas claras, como texto atrás.
        let mut rgba = vec![0u8; lado * 2 * lado * 4];
        for (qual, bgra) in imagens.iter().enumerate() {
            for (i, p) in bgra.chunks(4).enumerate() {
                let (x, y) = (i % lado + qual * lado, i / lado);
                let fundo = if y % 22 < 9 { [0.75, 0.76, 0.78] } else { [0.078, 0.086, 0.114] };
                let a = f32::from(p[3]) / 255.;
                let j = (y * lado * 2 + x) * 4;
                for c in 0..3 {
                    rgba[j + c] = ((f32::from(p[2 - c]) / 255. * a + fundo[c] * (1. - a)) * 255.) as u8;
                }
                rgba[j + 3] = 255;
            }
        }
        image::save_buffer(destino, &rgba, (lado * 2) as u32, lado as u32, image::ColorType::Rgba8).unwrap();
    }
}
