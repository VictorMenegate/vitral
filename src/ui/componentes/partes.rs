//! Uma linha de partes ("Trabalhou 1 min · 2 comandos · editou 3 arquivos") seguida do que vem no
//! fim dela (a seta). Só ficam à vista as partes que cabem inteiras, e o fim vai colado na última.
//! A parte marcada (a da falha) ganha lugar antes das outras: num painel estreito, "2 comandos"
//! ficava e "1 falhou" sumia.
//!
//! Com o `flex_wrap` de antes, a parte que não cabia descia para uma segunda linha escondida, mas o
//! grupo ficava com a largura toda: a seta ora vinha junto do texto, ora ia parar na outra ponta.

use gpui_kit::*;

/// As partes da linha e o fim dela. Ocupa a largura e a altura que a linha der.
pub struct LinhaDePartes {
    /// Cada parte e se ela é das que ficam quando falta lugar.
    partes: Vec<(AnyElement, bool)>,
    fim: Option<AnyElement>,
    vao: Rems,
    vao_do_fim: Rems,
}

impl LinhaDePartes {
    pub fn new(partes: Vec<(AnyElement, bool)>, vao: Rems) -> Self {
        LinhaDePartes { partes, fim: None, vao, vao_do_fim: vao }
    }

    /// O que vem depois da última parte à vista, sempre inteiro.
    pub fn fim(mut self, fim: impl IntoElement, vao: Rems) -> Self {
        self.fim = Some(fim.into_any_element());
        self.vao_do_fim = vao;
        self
    }
}

/// Quais das partes (a largura e se ela é das que ficam) vão à vista em `livre`, com `vao` entre
/// elas. A primeira vai sempre (cortada, se nem ela couber); depois as que ficam; e as outras, da
/// esquerda para a direita, até a primeira que não cabe: uma mais curta não passa na frente dela.
fn quais_cabem(partes: &[(f32, bool)], vao: f32, livre: f32) -> Vec<bool> {
    let mut a_vista: Vec<bool> = (0..partes.len()).map(|i| i == 0).collect();
    let mut usado = partes.first().map_or(0., |(largura, _)| *largura);
    for das_que_ficam in [true, false] {
        for (i, (largura, _)) in partes.iter().enumerate().skip(1).filter(|(_, (_, fica))| *fica == das_que_ficam) {
            // Meio pixel de folga: o que veio de um arredondamento não esconde a parte.
            if usado + vao + largura > livre + 0.5 {
                break;
            }
            usado += vao + largura;
            a_vista[i] = true;
        }
    }
    a_vista
}

impl IntoElement for LinhaDePartes {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for LinhaDePartes {
    type RequestLayoutState = ();
    type PrepaintState = Vec<AnyElement>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        let mut style = Style { flex_grow: 1., flex_shrink: 1., ..Default::default() };
        style.flex_basis = relative(0.).into();
        style.min_size.width = relative(0.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        limites: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<AnyElement> {
        let rem = window.rem_size();
        let (vao, vao_do_fim) = (self.vao.to_pixels(rem), self.vao_do_fim.to_pixels(rem));
        let solto = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
        let no_meio = |altura: Pixels| limites.origin.y + (limites.size.height - altura) / 2.;
        let mut fim = self.fim.take();
        let largura_do_fim = fim.as_mut().map(|f| f.layout_as_root(solto, window, cx));
        let livre = (limites.size.width - largura_do_fim.map_or(px(0.), |t| t.width + vao_do_fim)).max(px(0.));
        let mut partes: Vec<(AnyElement, bool, Size<Pixels>)> = std::mem::take(&mut self.partes)
            .into_iter()
            .map(|(mut parte, fica)| {
                let medida = parte.layout_as_root(solto, window, cx);
                (parte, fica, medida)
            })
            .collect();
        let larguras: Vec<(f32, bool)> = partes.iter().map(|(_, fica, medida)| (medida.width.as_f32(), *fica)).collect();
        let mut cabem = quais_cabem(&larguras, vao.as_f32(), livre.as_f32()).into_iter();
        partes.retain(|_| cabem.next().unwrap_or(false));
        // Nem a primeira cabe: ela fica no lugar que há, com reticências.
        if let Some((primeira, _, medida)) = partes.first_mut()
            && medida.width > livre
        {
            *medida = primeira.layout_as_root(size(AvailableSpace::Definite(livre), AvailableSpace::MaxContent), window, cx);
            medida.width = medida.width.min(livre);
        }
        let mut x = limites.origin.x;
        let mut a_vista = Vec::with_capacity(partes.len() + 1);
        for (i, (mut parte, _, medida)) in partes.into_iter().enumerate() {
            if i > 0 {
                x += vao;
            }
            parte.prepaint_at(point(x, no_meio(medida.height)), window, cx);
            x += medida.width;
            a_vista.push(parte);
        }
        if let (Some(mut fim), Some(medida)) = (fim, largura_do_fim) {
            fim.prepaint_at(point(x + vao_do_fim, no_meio(medida.height)), window, cx);
            a_vista.push(fim);
        }
        a_vista
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        a_vista: &mut Vec<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        for elemento in a_vista {
            elemento.paint(window, cx);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::quais_cabem;

    /// As posições das partes à vista.
    fn a_vista(partes: &[(f32, bool)], livre: f32) -> Vec<usize> {
        quais_cabem(partes, 4., livre).into_iter().enumerate().filter_map(|(i, cabe)| cabe.then_some(i)).collect()
    }

    #[test]
    fn so_o_comeco_que_cabe_inteiro_fica_a_vista() {
        let comuns = |larguras: &[f32]| larguras.iter().map(|l| (*l, false)).collect::<Vec<_>>();
        assert_eq!(a_vista(&comuns(&[100., 50., 40.]), 198.), [0, 1, 2]);
        assert_eq!(a_vista(&comuns(&[100., 50., 40.]), 197.6), [0, 1, 2], "meio pixel de folga");
        assert_eq!(a_vista(&comuns(&[100., 50., 40.]), 190.), [0, 1]);
        // A do meio não coube: a seguinte, mais curta, não passa na frente dela.
        assert_eq!(a_vista(&comuns(&[100., 80., 10.]), 120.), [0]);
        // Nem a primeira cabe: ela fica, cortada.
        assert_eq!(a_vista(&comuns(&[100., 50.]), 60.), [0]);
        assert_eq!(a_vista(&[], 60.), [0; 0]);
    }

    /// "Trabalhou 1 min · 2 comandos · 1 falhou": sem lugar para tudo, some a conta de comandos.
    #[test]
    fn a_falha_ganha_lugar_antes_das_outras() {
        let linha = [(100., false), (80., false), (50., true), (30., false)];
        assert_eq!(a_vista(&linha, 300.), [0, 1, 2, 3]);
        assert_eq!(a_vista(&linha, 250.), [0, 1, 2]);
        assert_eq!(a_vista(&linha, 200.), [0, 2]);
        // Nem ela cabe: sobra o começo, sem furar a ordem das outras.
        assert_eq!(a_vista(&linha, 140.), [0]);
    }
}
