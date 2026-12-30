//! A parte Celular das Configurações: liga a ponte (`crate::celular`), mostra o QR code que conecta
//! um celular e a lista dos que entram.

use gpui_kit::component::{Size, Sizable as _, h_flex, spinner::Spinner, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use qrcodegen::{QrCode, QrCodeEcc};

use super::{Configuracoes, botao_cfg};
use crate::{
    celular::{Aparelho, Celular, Estado},
    tema::{Cores, Lucide, dentro_da_borda, esp, r, raio, tam},
    ui::componentes::{Confirmacao, ControleSegmentado, GrupoDeOpcoes, LinhaDeOpcao, Segmento, TomConfirmacao, confirmar},
};

/// Onde o celular baixa o app: o APK da última versão publicada.
const BAIXAR: &str = "https://github.com/VictorMenegate/vitral/releases/latest/download/vitral-android.apk";

/// O lado do QR code, a 100%: o de conectar tem 45 quadradinhos e as margens, e com 212 cada um sai
/// com 4 pixels numa tela comum, que a câmera lê a um palmo.
const LADO_DO_CODIGO: f32 = 212.;

/// Os quadradinhos em branco em volta do código, que a câmera precisa para achar onde ele começa.
const MARGEM_DO_CODIGO: i32 = 4;

/// O que a parte Celular tem de estado próprio.
#[derive(Default)]
pub(super) struct TelaDoCelular {
    /// O código à vista é o de baixar o app, e não o de conectar.
    baixando: bool,
    /// O texto do código à vista acabou de ser copiado.
    copiado: bool,
}

impl Configuracoes {
    /// Saiu da parte (ou fechou as Configurações): o convite da tela não vale mais.
    pub(super) fn sair_do_celular(&mut self, cx: &mut App) {
        self.tela_do_celular = TelaDoCelular::default();
        self.celular.update(cx, Celular::tirar_convite);
    }

    pub(super) fn grupos_do_celular(&self, estreito: bool, window: &Window, cx: &Context<Self>) -> Vec<AnyElement> {
        let celular = self.celular.read(cx);
        let config = &self.motor.read(cx).config;
        let (ligado, acordado, sem_janela, ao_ligar) = (config.celular, config.celular_acordado, config.celular_sem_janela, config.celular_ao_ligar);
        let mudar = |f: fn(&mut crate::modelo::Config, bool)| {
            let motor = self.motor.clone();
            move |valor: bool, _: &mut Window, cx: &mut App| motor.update(cx, |m, cx| m.mudar_config(|c| f(c, valor), cx))
        };
        let descricao = match &celular.estado {
            _ if !ligado => tr!("Continue as conversas daqui pelo app do Android."),
            Estado::Desligado | Estado::Ligando => tr!("Ligando…"),
            Estado::NoAr if sem_janela => tr!("No ar. Basta deixar o computador ligado."),
            Estado::NoAr => tr!("No ar. Deixe o computador ligado, com o Vitral aberto."),
            Estado::SoNaRede => tr!("Sem internet: só conecta um celular na mesma rede."),
            Estado::Falhou(_) => tr!("Não deu para ligar."),
        };
        let mut linha = LinhaDeOpcao::new("cfg-celular", tr!("Vitral no celular"))
            .info(tr!("O app mostra e continua as conversas deste computador, de onde você estiver. Entre os dois vai tudo cifrado de ponta a ponta. Quando as redes não deixam a conexão direta, ela passa por um relay público, que só vê endereços, horários e volume."))
            .descricao(descricao)
            .interruptor(ligado, mudar(|c, v| c.celular = v));
        if let (true, Estado::Falhou(erro)) = (ligado, &celular.estado) {
            linha = linha.aviso(erro.clone());
        }
        let mut geral = GrupoDeOpcoes::new(None).linha(linha);
        if !ligado {
            return vec![geral.into_any_element()];
        }
        geral = geral.linha(
            LinhaDeOpcao::new("cfg-celular-sem-janela", tr!("Continuar com a janela fechada"))
                .descricao(tr!("As conversas seguem. Abra o Vitral de novo para ver a janela."))
                .interruptor(sem_janela, mudar(|c, v| c.celular_sem_janela = v)),
        );
        if sem_janela {
            let mut linha = LinhaDeOpcao::new("cfg-celular-ao-ligar", tr!("Começar com o computador"))
                .descricao(tr!("Sem janela, à espera do celular."))
                .interruptor(ao_ligar, mudar(|c, v| c.celular_ao_ligar = v));
            if let Some(ambiente) = crate::sem_janela::ambiente_sem_inicio() {
                linha = linha.info(tr!("O {ambiente} pode não abrir sozinho os programas de início. Se for o caso, ponha vitral --fundo na configuração dele.", ambiente = ambiente));
            }
            geral = geral.linha(linha);
        }
        geral = geral.linha(
            LinhaDeOpcao::new("cfg-celular-acordado", tr!("Manter o computador acordado"))
                .descricao(tr!("Só na tomada. Suspenso, o celular não o acha."))
                .interruptor(acordado, mudar(|c, v| c.celular_acordado = v)),
        );
        let conectar = if celular.convite_aberto() {
            GrupoDeOpcoes::new(Some(tr!("Conectar um celular"))).linha(self.painel_do_convite(celular, estreito, window, cx))
        } else {
            let botao = botao_cfg("cfg-celular-conectar", tr!("Mostrar código"), window, cx).on_click(cx.listener(|este, _, _, cx| {
                este.tela_do_celular = TelaDoCelular { baixando: este.celular.read(cx).aparelhos.is_empty(), copiado: false };
                este.celular.update(cx, Celular::convidar);
            }));
            GrupoDeOpcoes::new(None).linha(
                LinhaDeOpcao::new("cfg-celular-novo", tr!("Conectar um celular")).descricao(tr!("Com um QR code que vale uma vez.")).controle(botao),
            )
        };
        let mut grupos = vec![geral.into_any_element(), conectar.into_any_element()];
        if !celular.aparelhos.is_empty() {
            let grupo = celular.aparelhos.iter().fold(GrupoDeOpcoes::new(Some(tr!("Celulares"))), |grupo, a| grupo.linha(self.linha_do_aparelho(a, celular.conectado(a), window, cx)));
            grupos.push(grupo.into_any_element());
        }
        grupos
    }

    fn linha_do_aparelho(&self, aparelho: &Aparelho, conectado: bool, window: &Window, cx: &Context<Self>) -> LinhaDeOpcao {
        let quando = if conectado {
            div().text_color(Cores::verde()).child(tr!("Conectado"))
        } else {
            div().child(match crate::ui::tempo_relativo(aparelho.visto_em) {
                agora if agora == "agora" => tr!("Visto agora"),
                tempo => tr!("Visto há {tempo}", tempo = tempo),
            })
        };
        let (celular, id, nome) = (self.celular.clone(), aparelho.id.clone(), aparelho.nome.clone());
        let remover = botao_cfg(SharedString::from(format!("cfg-celular-remover-{}", aparelho.id)), tr!("Remover"), window, cx).on_click(move |_, window, cx| {
            let (celular, id) = (celular.clone(), id.clone());
            confirmar(
                Confirmacao {
                    tom: TomConfirmacao::Perigo,
                    icone: Lucide::Smartphone.into(),
                    titulo: tr!("Remover {nome}?", nome = nome),
                    texto: tr!("Ele desconecta agora e só volta com um código novo."),
                    detalhes: Vec::new(),
                    ok: tr!("Remover"),
                    cancelar: tr!("Cancelar"),
                    ok_perigo: true,
                },
                move |_, cx| celular.update(cx, |c, cx| c.remover(&id, cx)),
                None,
                window,
                cx,
            );
        });
        let nome: SharedString = if aparelho.nome.is_empty() { tr!("Celular") } else { aparelho.nome.clone().into() };
        LinhaDeOpcao::new(SharedString::from(format!("cfg-celular-{}", aparelho.id)), nome).descricao(quando).controle(remover)
    }

    /// O QR code e o que fazer com ele: o de baixar o app (para a câmera do celular) e o de conectar
    /// (para o app).
    fn painel_do_convite(&self, celular: &Celular, estreito: bool, window: &Window, cx: &Context<Self>) -> AnyElement {
        let baixando = self.tela_do_celular.baixando;
        let texto = if baixando { Some(BAIXAR.to_string()) } else { celular.convite() };
        let eu = cx.entity();
        let qual = ControleSegmentado::new("cfg-celular-qual", [tr!("Baixar o app"), tr!("Conectar")].map(Segmento::new), usize::from(!baixando), move |i, _, cx| {
            eu.update(cx, |este, cx| {
                este.tela_do_celular = TelaDoCelular { baixando: i == 0, copiado: false };
                cx.notify();
            });
        });
        let (passo, nota) = if baixando {
            (tr!("Aponte a câmera do celular e instale o APK."), tr!("Android 8 ou mais novo."))
        } else {
            (tr!("No app, toque em Ler código e aponte para cá."), tr!("Vale uma vez, por 10 minutos."))
        };
        let copiado = self.tela_do_celular.copiado;
        let copiar = texto.clone().map(|texto| {
            let rotulo = match (copiado, baixando) {
                (true, _) => tr!("Copiado"),
                (_, true) => tr!("Copiar link"),
                _ => tr!("Copiar código"),
            };
            botao_cfg("cfg-celular-copiar", rotulo, window, cx).on_click(cx.listener(move |este, _, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(texto.clone()));
                este.tela_do_celular.copiado = true;
                cx.notify();
            }))
        });
        let fechar = botao_cfg("cfg-celular-fechar", tr!("Fechar"), window, cx).on_click(cx.listener(|este, _, _, cx| este.sair_do_celular(cx)));
        let codigo = match &texto {
            Some(texto) => codigo_qr(texto),
            // O endereço do computador ainda não veio: um código agora não acharia nada.
            None => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(Spinner::new().with_size(Size::Size(tam(window, 18.))).color(Cores::preto_puro()))
                .into_any_element(),
        };
        div()
            .flex()
            .when(estreito, |d| d.flex_col().items_center())
            .gap(esp::E16)
            .p(dentro_da_borda(12.))
            .child(div().flex_none().size(r(LADO_DO_CODIGO)).rounded(raio::CARTAO).overflow_hidden().bg(gpui_kit::white()).child(codigo))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .justify_between()
                    .gap(esp::E12)
                    .child(h_flex().child(qual))
                    .child(
                        v_flex()
                            .gap(esp::E4)
                            .child(div().text_size(r(13.)).line_height(r(18.)).text_color(Cores::texto()).child(passo))
                            .child(div().text_size(r(12.)).line_height(r(16.)).text_color(Cores::tenue()).child(nota)),
                    )
                    .child(h_flex().gap(esp::E8).children(copiar).child(fechar)),
            )
            .into_any_element()
    }
}

/// O QR code de `texto`, em preto sobre o branco de quem o contém. Os quadradinhos caem em pixels
/// inteiros da tela: quebrados, sairiam com riscos claros entre as linhas.
fn codigo_qr(texto: &str) -> AnyElement {
    let Ok(codigo) = QrCode::encode_text(texto, QrCodeEcc::Low) else {
        return div().into_any_element();
    };
    canvas(
        |_, _, _| {},
        move |limites, _, window, _| {
            let escala = window.scale_factor();
            let inteiro = |v: f32| (v * escala).round() / escala;
            let (lado, n) = (f32::from(limites.size.width), codigo.size());
            let modulo = (lado * escala / (n + 2 * MARGEM_DO_CODIGO) as f32).floor() / escala;
            let sobra = (lado - modulo * n as f32) / 2.;
            let (x0, y0) = (inteiro(f32::from(limites.origin.x) + sobra), inteiro(f32::from(limites.origin.y) + sobra));
            for y in 0..n {
                let mut x = 0;
                while x < n {
                    let inicio = x;
                    while codigo.get_module(x, y) {
                        x += 1;
                    }
                    if x > inicio {
                        let origem = point(px(x0 + inicio as f32 * modulo), px(y0 + y as f32 * modulo));
                        window.paint_quad(fill(Bounds { origin: origem, size: size(px((x - inicio) as f32 * modulo), px(modulo)) }, Cores::preto_puro()));
                    }
                    x += 1;
                }
            }
        },
    )
    .size_full()
    .into_any_element()
}
