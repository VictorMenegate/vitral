//! A esfera da voz: o que aparece no meio da conversa enquanto o microfone ouve. É uma bola
//! escura com pontos de luz na superfície, em fileiras regulares (a espiral de Fibonacci), que
//! gira devagar. Com a voz ela cresce um pouco e a superfície ondula em gomos largos e lisos (os
//! graves e os médios); as cristas das ondas clareiam, e os agudos passam como um cintilar que
//! corre pelos pontos.
//!
//! Chegou aqui em três rodadas com o dono, todas em 27/11/2026. "Faz uma esfera de partículas, e
//! sem essa parte em volta, e faz ele se mexer com o som": saíram o miolo com barras e a chapa
//! escura. "Tá meio feio ainda": a segunda versão tirou os pontos da grade, deu halo e três tons
//! a eles e soltou uma parte para fora com o espectro. "Tá meio feia a esfera agora": pontos
//! fora do lugar e voando liam como sujeira, e o texto da conversa aparecia entre eles. O que
//! ficou: a grade certinha, uma cor só (mais clara no alto e nas cristas), a ondulação lisa no
//! lugar dos pontos soltos, e a bola escura por trás, do tamanho da esfera (não uma chapa em
//! volta), com um fio de luz na beira.
//!
//! Como o resto que anima aqui (`malha.rs`, os anéis), o desenho é UMA imagem feita na CPU por
//! quadro, e quem a pede é uma vista própria, por cima da conversa: a batida avisa só ela.

use std::sync::{Arc, Mutex, OnceLock};

use gpui_kit::*;

use super::malha::tom_do_destaque;
use crate::voz::{BANDAS, Som};

/// Quantos pontos na esfera.
pub const PARTICULAS: usize = 2000;
/// O teto do lado da imagem, em pontos do aparelho: acima disso ela é esticada.
const LADO_MAXIMO: u32 = 440;
/// Quantas imagens por segundo: a esfera é refeita na CPU (uns 4 ms cada no notebook do dono),
/// e a 30 ela já lê como contínua.
const QUADROS_POR_SEGUNDO: f64 = 30.;
/// O raio da esfera em repouso, em fração da metade do lado: o resto é folga para as ondas.
const RAIO: f32 = 0.56;
/// Até onde vai a bola escura de trás, em raios: um pouco além da esfera, sumindo aos poucos.
const ALCANCE: f32 = 1.30;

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

/// As cores: a dos pontos embaixo, a dos pontos no alto e a da bola de trás.
#[derive(Clone, Copy)]
pub struct CoresDoOrbe {
    pub ponto: [f32; 3],
    pub claro: [f32; 3],
    pub fundo: [f32; 3],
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

/// Os pontos da esfera, feitos uma vez.
fn pontos() -> &'static [[f32; 3]] {
    static PONTOS: OnceLock<Vec<[f32; 3]>> = OnceLock::new();
    PONTOS.get_or_init(|| (0..PARTICULAS).map(|i| ponto_da_esfera(i, PARTICULAS)).collect())
}

/// O espectro em três: os graves, os médios e os agudos (as faixas se sobrepõem, para a passagem
/// de um a outro ser lisa).
pub fn grupos(bandas: &[f32; BANDAS]) -> [f32; 3] {
    let media = |de: usize, ate: usize| bandas[de..ate].iter().map(|b| b.clamp(0., 1.)).sum::<f32>() / (ate - de) as f32;
    [media(0, BANDAS / 3), media(BANDAS / 6, BANDAS * 2 / 3), media(BANDAS / 2, BANDAS)]
}

/// As ondas da superfície: quantos gomos, para onde correm, a que velocidade e a altura (em
/// fração do raio) com o grupo dela no máximo. Poucas e largas: a bola ondula, não amassa. Com
/// menos de três gomos a onda empurrava a bola inteira para um lado, para fora da bola escura.
const ONDAS: [(f32, [f32; 3], f32, f32); 3] = [(3.4, [0.8, 0.5, 0.3], 0.9, 0.11), (4.6, [-0.4, 0.7, 0.6], -1.15, 0.085), (6.2, [0.3, -0.6, 0.75], 1.45, 0.06)];

/// Quanto o ponto `p` sai da superfície, em fração do raio: um respiro em silêncio e, com a voz,
/// uma onda por grupo do espectro.
pub fn salto(p: [f32; 3], quadro: &QuadroDoOrbe, grupos: &[f32; 3]) -> f32 {
    let t = quadro.fase as f32;
    let volume = quadro.volume.clamp(0., 1.);
    let mut d = 0.012 * (p[0] * 2.1 + p[1] * 1.7 + t * 0.8).sin();
    for ((gomos, para, velocidade, altura), grupo) in ONDAS.iter().zip(grupos) {
        d += altura * grupo * (gomos * (p[0] * para[0] + p[1] * para[1] + p[2] * para[2]) + t * velocidade).sin();
    }
    d * (0.35 + 0.65 * volume) + 0.035 * volume
}

/// O cintilar dos agudos em `p`, de 0 a 1: uma onda fina que corre pela superfície.
fn cintilar(p: [f32; 3], quadro: &QuadroDoOrbe, agudos: f32) -> f32 {
    agudos * quadro.volume.clamp(0., 1.) * (0.5 + 0.5 * (14. * (p[0] * 0.2 - p[1] * 0.8 - p[2] * 0.55) - quadro.fase as f32 * 3.1).sin())
}

/// A luz dos pontos somada em cada ponto da imagem (a cor já vezes o peso) e o peso.
fn acender(lado: usize, quadro: &QuadroDoOrbe, cores: &CoresDoOrbe) -> (Vec<[f32; 3]>, Vec<f32>) {
    let meio = lado as f32 / 2.;
    let t = quadro.fase as f32;
    let volume = quadro.volume.clamp(0., 1.);
    let raio = meio * RAIO * (1. + 0.05 * volume);
    let do_espectro = grupos(&quadro.bandas);
    // A bola gira no eixo de pé e balança devagar para a frente e para trás.
    let (seno, cosseno) = (t * 0.28).sin_cos();
    let (seno_tomba, cosseno_tomba) = (0.38 + 0.08 * (t * 0.23).sin()).sin_cos();
    let mut luz = vec![[0f32; 3]; lado * lado];
    let mut peso = vec![0f32; lado * lado];
    let escala = lado as f32 / 320.;
    for p in pontos() {
        let p = *p;
        let pulo = salto(p, quadro, &do_espectro);
        let (x, z) = (p[0] * cosseno + p[2] * seno, -p[0] * seno + p[2] * cosseno);
        let (y, z) = (p[1] * cosseno_tomba - z * seno_tomba, p[1] * seno_tomba + z * cosseno_tomba);
        // O que está na frente fica um pouco maior (a perspectiva).
        let perto = 1. / (1. - z * 0.16);
        let r = (1. + pulo) * raio * perto;
        let (x, y_na_tela) = (meio + x * r, meio - y * r);
        // De 0 (atrás) a 1 (na frente): os de trás menores e bem mais apagados.
        let frente = (z + 1.) / 2.;
        let crista = (pulo / 0.16).clamp(0., 1.);
        let cintilo = cintilar(p, quadro, do_espectro[2]);
        let brilho = (0.10 + 0.90 * frente * frente * frente.sqrt().sqrt()) * (0.85 + 0.3 * crista + 0.15 * volume + 0.5 * cintilo);
        let tamanho = escala * (0.42 + 0.80 * frente) * perto * (1. + 0.25 * crista + 0.35 * cintilo);
        // Mais claro no alto, e branco nas cristas e onde cintila.
        let cor = mistura(mistura(cores.ponto, cores.claro, 0.5 + 0.5 * y), [1., 1., 1.], 0.08 * frente + 0.45 * crista + 0.35 * cintilo);
        // O miolo do ponto e um halo curto em volta dele.
        let halo = tamanho * 2.2 + 1.;
        let (por_halo, borda) = (1. / (halo * halo), (tamanho + 0.5) * (tamanho + 0.5));
        let (x0, x1) = ((x - halo).floor().max(0.) as usize, ((x + halo).ceil().max(0.) as usize).min(lado));
        let (y0, y1) = ((y_na_tela - halo).floor().max(0.) as usize, ((y_na_tela + halo).ceil().max(0.) as usize).min(lado));
        if x0 >= x1 {
            continue;
        }
        for linha in y0..y1 {
            let dy = linha as f32 + 0.5 - y_na_tela;
            let de = linha * lado;
            for (coluna, (soma, w_total)) in luz[de + x0..de + x1].iter_mut().zip(&mut peso[de + x0..de + x1]).enumerate() {
                let dx = (x0 + coluna) as f32 + 0.5 - x;
                let d2 = dx * dx + dy * dy;
                let q = 1. - d2 * por_halo;
                if q <= 0. {
                    continue;
                }
                let miolo = if d2 < borda { (tamanho - d2.sqrt() + 0.5).min(1.) } else { 0. };
                let w = brilho * (miolo + 0.22 * q * q);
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
    let raio = meio * RAIO * (1. + 0.05 * volume);
    // O que depende só da distância ao centro, numa tabela pelo quadrado dela: a bola escura de
    // trás (cheia até a beira da esfera, sumindo um pouco além) e o fio de luz na beira, que
    // some com a voz (a beira ondula e o fio, que é um círculo, sobraria fora dela).
    const DEGRAUS: usize = 1024;
    let limite = (raio * ALCANCE).powi(2);
    let tabela: Vec<(f32, f32)> = (0..=DEGRAUS)
        .map(|i| {
            let longe = (i as f32 / DEGRAUS as f32).sqrt() * ALCANCE;
            (0.07 * suave(1. - (longe - 1.).abs() / 0.10) * (1. - volume).powi(2), 0.94 * suave((ALCANCE - longe) / 0.34))
        })
        .collect();
    let canal = |v: f32| (v.clamp(0., 1.) * 255. + 0.5) as u8;
    let mut bgra = vec![0u8; lado * lado * 4];
    let por_limite = DEGRAUS as f32 / limite;
    let escuro = [canal(cores.fundo[2]), canal(cores.fundo[1]), canal(cores.fundo[0])];
    for linha in 0..lado {
        let dy = linha as f32 + 0.5 - meio;
        let de = linha * lado;
        let saidas = bgra[de * 4..(de + lado) * 4].chunks_exact_mut(4);
        for (coluna, ((soma, w), saida)) in luz[de..de + lado].iter().zip(&peso[de..de + lado]).zip(saidas).enumerate() {
            let dx = coluna as f32 + 0.5 - meio;
            let d2 = dx * dx + dy * dy;
            let (aro, sombra) = if d2 < limite { tabela[(d2 * por_limite) as usize] } else { (0., 0.) };
            let w = w + aro;
            if w <= 0. {
                // Sem luz: só a bola escura (ou nada, fora dela).
                if sombra > 0. {
                    saida.copy_from_slice(&[escuro[0], escuro[1], escuro[2], canal(sombra)]);
                }
                continue;
            }
            let por_w = 1. / w;
            // Onde muita luz se soma, ela clareia.
            let clareia = ((w - 1.2) * 0.30).clamp(0., 0.5);
            // 1 − e^(−1,9w), pela fração que anda junto dela e custa uma divisão.
            let x = 1.9 * w;
            let a = 1. - 1. / (1. + x + 0.5 * x * x + x * x * x / 6.);
            let fundo = sombra * (1. - a);
            let por_total = 1. / (a + fundo).max(1e-6);
            let cor = [0, 1, 2].map(|c| {
                let dos_pontos = (soma[c] + cores.ponto[c] * aro) * por_w;
                ((dos_pontos + (1. - dos_pontos) * clareia) * a + cores.fundo[c] * fundo) * por_total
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

/// O som de um quadro para o seguinte sem tranco: o que o microfone mede pula de um instante
/// para o outro, e a esfera tremia junto. Sobe depressa (a sílaba aparece na hora) e desce
/// devagar. `dt` é o tempo desde o quadro de antes, em segundos.
pub fn amaciar(antes: f32, agora: f32, dt: f32) -> f32 {
    let ritmo = if agora > antes { 0.05 } else { 0.22 };
    antes + (agora - antes) * (1. - (-dt.max(0.) / ritmo).exp())
}

/// O som amaciado do último quadro da esfera (uma fala por vez na janela).
static ANTES: Mutex<Option<QuadroDoOrbe>> = Mutex::new(None);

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
            let quadro = {
                let mut antes = ANTES.lock().unwrap_or_else(|e| e.into_inner());
                // Uma fala nova (o relógio voltou) começa do silêncio.
                let de = antes.filter(|a| (0. ..0.5).contains(&(fase - a.fase))).unwrap_or(QuadroDoOrbe { fase, volume: 0., bandas: [0.; BANDAS] });
                let dt = (fase - de.fase) as f32;
                let (agora, mut bandas) = (som.bandas(), de.bandas);
                bandas.iter_mut().zip(agora).for_each(|(b, nova)| *b = amaciar(*b, nova, dt));
                let quadro = QuadroDoOrbe { fase, volume: amaciar(de.volume, som.volume(), dt), bandas };
                *antes = Some(quadro);
                quadro
            };
            let de = |cor: Hsla| {
                let c = Rgba::from(cor);
                [c.r, c.g, c.b]
            };
            // Os pontos no destaque do tema, e no alto um vizinho dele mais claro e mais frio.
            let destaque = crate::tema::Cores::destaque();
            let claro = Hsla { h: (destaque.h - 0.05).rem_euclid(1.), l: (destaque.l + 0.14).min(0.80), ..destaque };
            let cores = CoresDoOrbe { ponto: de(destaque), claro: de(claro), fundo: de(crate::tema::Cores::preto()) };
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
    use super::{BANDAS, CoresDoOrbe, PARTICULAS, QuadroDoOrbe, acender, amaciar, grupos, pintar_orbe, ponto_da_esfera, pontos, salto};

    fn cores() -> CoresDoOrbe {
        CoresDoOrbe { ponto: [0.19, 0.44, 1.0], claro: [0.42, 0.72, 1.0], fundo: [0.02, 0.02, 0.03] }
    }

    fn quadro(volume: f32, nivel: f32) -> QuadroDoOrbe {
        QuadroDoOrbe { fase: 1.5, volume, bandas: [nivel; BANDAS] }
    }

    /// A distância do centro até o ponto de luz mais longe (os claros, não a bola escura).
    fn alcance(bgra: &[u8], lado: usize) -> f32 {
        let meio = lado as f32 / 2.;
        let mut longe = 0f32;
        for (i, p) in bgra.chunks(4).enumerate() {
            if p[3] > 110 && p[0] > 170 {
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
    }

    #[test]
    fn a_esfera_cresce_e_ondula_com_o_som() {
        let lado = 240;
        let (calada, falando) = (pintar_orbe(lado, &quadro(0., 0.), &cores()), pintar_orbe(lado, &quadro(1., 1.), &cores()));
        assert_eq!(calada.len(), lado * lado * 4);
        // Em silêncio os pontos ficam no raio de repouso (67 de 120); com o som, além dele.
        let (parada, alta) = (alcance(&calada, lado), alcance(&falando, lado));
        assert!((62. ..73.).contains(&parada), "parada {parada}");
        assert!(alta > parada + 8., "alta {alta}, parada {parada}");
        // Nada sai da imagem nem com o som no máximo, e o canto fica transparente.
        assert!(alta < 112., "alta {alta}");
        assert_eq!(calada[3], 0);
        assert_eq!(falando[3], 0);
        // A bola escura de trás cobre o meio da esfera (o texto da conversa não vaza).
        let meio = (lado / 2 * lado + lado / 2) * 4;
        assert!(calada[meio + 3] > 230, "{}", calada[meio + 3]);
        // Em silêncio só o respiro; com a voz, gomos altos de um lado e fundos do outro.
        let saltos = |q: &QuadroDoOrbe| pontos().iter().map(|p| salto(*p, q, &grupos(&q.bandas))).collect::<Vec<_>>();
        assert!(saltos(&quadro(0., 0.)).iter().all(|s| s.abs() <= 0.0121));
        let cheio = saltos(&quadro(1., 1.));
        let (mais, menos) = (cheio.iter().cloned().fold(f32::MIN, f32::max), cheio.iter().cloned().fold(f32::MAX, f32::min));
        assert!(mais > 0.16 && menos < -0.08 && mais < 0.32, "{mais} {menos}");
    }

    #[test]
    fn o_espectro_vira_graves_medios_e_agudos() {
        let mut bandas = [0f32; BANDAS];
        bandas[..BANDAS / 6].fill(1.);
        let [graves, medios, agudos] = grupos(&bandas);
        assert!(graves > 0.4 && medios == 0. && agudos == 0.);
        bandas = [0.; BANDAS];
        bandas[BANDAS * 5 / 6..].fill(1.);
        let [graves, medios, agudos] = grupos(&bandas);
        assert!(graves == 0. && medios == 0. && agudos > 0.3);
    }

    #[test]
    fn o_som_sobe_depressa_e_desce_devagar() {
        // Em um trigésimo de segundo: quase metade da subida, e só uma fatia da descida.
        let (sobe, desce) = (amaciar(0., 1., 1. / 30.), amaciar(1., 0., 1. / 30.));
        assert!((0.40..0.60).contains(&sobe), "{sobe}");
        assert!((0.80..0.92).contains(&desce), "{desce}");
        // Sem tempo passado, nada muda; com muito, chega.
        assert_eq!(amaciar(0.3, 1., 0.), 0.3);
        assert!((amaciar(0.3, 1., 5.) - 1.).abs() < 1e-4);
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
        let lado = 360usize;
        let cores = CoresDoOrbe { ponto: [0.192, 0.439, 1.0], claro: [0.42, 0.72, 1.0], fundo: [0.031, 0.035, 0.047] };
        let voz: [f32; BANDAS] = std::array::from_fn(|i| (0.6 + 0.4 * ((i as f32) * 0.55).sin()) * (1. - i as f32 / BANDAS as f32 * 0.7));
        let quadros = [(0., 0.), (0.45, 0.6), (0.85, 0.9), (1., 1.2)].map(|(volume, ganho): (f32, f32)| QuadroDoOrbe { fase: 3.2, volume, bandas: voz.map(|b| (b * ganho).min(1.)) });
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
                let fundo = if y % 22 < 2 && (x % lado) > 20 && (x % lado) < lado - 30 { [0.70, 0.71, 0.75] } else { [0.078, 0.086, 0.114] };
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
