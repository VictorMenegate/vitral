//! A parte Atalhos das Configurações: a mesma tabela do keymap (`ui::atalhos`), com a tecla de cada
//! comando trocada na própria linha. O clique nela espera a nova; a que já é de outro comando diz de
//! qual, e dá para tirar dele.

use gpui_kit::component::{h_flex, tooltip::{ManagedTooltipExt as _, Tooltip}};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{
    Configuracoes, botao_cfg,
    partes::{Bloco, Tela},
};
use crate::{
    tema::{Cores, dentro_da_borda, esp, linear, r, raio},
    ui::{
        atalhos::{self, Grupo, Linha, Recusa},
        componentes::{GrupoDeOpcoes, LinhaDeOpcao, desenho_teclas},
    },
};

/// A linha que espera uma tecla.
pub(super) struct Captura {
    acao: &'static str,
    /// A última tecla que não serviu, e por quê.
    recusa: Option<(String, Recusa)>,
    /// Enquanto existe, toda tecla vem para cá antes dos atalhos e dos campos.
    _teclas: Subscription,
}

/// A tecla que não se troca, apagada.
fn fixa(teclas: Vec<SharedString>) -> Div {
    div().opacity(0.5).child(desenho_teclas(teclas))
}

/// Por que a tecla não serve, numa frase.
fn motivo(teclas: &str, recusa: Recusa) -> SharedString {
    let teclas = atalhos::na_tela(teclas);
    match recusa {
        Recusa::Escreve => tr!("Só com Ctrl, Alt ou Super: sozinha, a tecla escreve."),
        Recusa::DaCaixa => tr!("{teclas} é da caixa de mensagem.", teclas = teclas),
        Recusa::De { rotulo, .. } => tr!("{teclas} já é de “{comando}”.", teclas = teclas, comando = crate::i18n::traduzir(rotulo)),
    }
}

impl Configuracoes {
    pub(super) fn atalhos(&self, t: &Tela, cx: &Context<Self>) -> Vec<Bloco> {
        let linhas = atalhos::linhas();
        let como = div().pl(dentro_da_borda(12.)).text_size(r(11.5)).text_color(Cores::tenue()).child(tr!("Clique numa tecla para trocar. As apagadas são fixas."));
        let grupos = Grupo::TODOS
            .into_iter()
            .map(|grupo| {
                let do_teclado = linhas.iter().filter(|l| l.grupo == grupo && !l.rotulo.is_empty()).map(|l| self.linha_do_atalho(l, t, cx));
                let fixas = atalhos::fixas_do_grupo(grupo).into_iter().map(|(teclas, rotulo)| {
                    LinhaDeOpcao::new(SharedString::from(format!("cfg-atalho-{rotulo}")), crate::i18n::traduzir(rotulo)).chaves(teclas.join("+")).controle(fixa(teclas))
                });
                Bloco::from(do_teclado.chain(fixas).fold(GrupoDeOpcoes::new(Some(grupo.nome())), GrupoDeOpcoes::linha))
            });
        std::iter::once(como.into_any_element().into()).chain(grupos).collect()
    }

    fn linha_do_atalho(&self, linha: &Linha, t: &Tela, cx: &Context<Self>) -> LinhaDeOpcao {
        let (acao, teclas) = (linha.acao, linha.partes());
        let opcao = LinhaDeOpcao::new(SharedString::from(format!("cfg-atalho-{acao}")), crate::i18n::traduzir(linha.rotulo)).chaves(teclas.join("+"));
        if !linha.trocavel() {
            return opcao.controle(fixa(teclas));
        }
        if let Some(captura) = self.captura.as_ref().filter(|c| c.acao == acao) {
            return self.linha_que_espera(opcao, captura, t, cx);
        }
        let tecla = div()
            .id("tecla")
            .flex()
            .items_center()
            .h(r(26.))
            .px(esp::E6)
            .mr(-esp::E6)
            .rounded(raio::de(26.))
            .cursor_pointer()
            .hover(|s| s.bg(Cores::preto()))
            .dica_no_ponteiro(|window, cx| Tooltip::new(tr!("Trocar")).build(window, cx))
            .map(|d| if teclas.is_empty() { d.text_size(r(11.5)).text_color(Cores::apagado()).child(tr!("Sem atalho")) } else { d.child(desenho_teclas(teclas)) })
            .on_click(cx.listener(move |este, _, _, cx| este.esperar_tecla(acao, None, cx)));
        let opcao = opcao.controle(tecla);
        if !linha.trocada() {
            return opcao;
        }
        let vista = cx.entity().downgrade();
        opcao.voltar(move |_, cx| {
            let _ = vista.update(cx, |este, cx| match atalhos::de_quem_e_a_de_fabrica(acao) {
                // A de fábrica foi para outro comando: a linha diz qual, e o "Usar aqui" a traz de volta.
                Some(recusa) => este.esperar_tecla(acao, Some(recusa), cx),
                None => este.voltar_o_atalho(acao, cx),
            });
        })
    }

    /// A linha à espera: a pílula acesa no lugar da tecla e, embaixo do nome, como sair ou o motivo
    /// de a última não servir.
    fn linha_que_espera(&self, opcao: LinhaDeOpcao, captura: &Captura, t: &Tela, cx: &Context<Self>) -> LinhaDeOpcao {
        let acao = captura.acao;
        let usar = match &captura.recusa {
            Some((teclas, Recusa::De { acao: outra, solta: true, .. })) => {
                let (teclas, outra) = (teclas.clone(), *outra);
                Some(botao_cfg("cfg-atalho-usar", tr!("Usar aqui"), t.window, cx).on_click(cx.listener(move |este, _, _, cx| {
                    este.motor.update(cx, |m, cx| {
                        m.mudar_config(
                            |c| {
                                c.atalhos.insert(outra.to_string(), String::new());
                            },
                            cx,
                        )
                    });
                    este.trocar_o_atalho(acao, teclas.clone(), cx);
                })))
            }
            _ => None,
        };
        let espera = h_flex()
            .h(r(26.))
            .px(linear::SECAO_LADO)
            .rounded(raio::de(26.))
            .bg(Cores::selecao())
            .text_size(r(11.5))
            .text_color(Cores::texto())
            .child(tr!("Aperte as teclas…"));
        // Um clique fora desiste, como em qualquer campo.
        let controle = h_flex().gap(esp::E6).children(usar).child(espera).on_mouse_down_out(cx.listener(|este, _, _, cx| este.parar_de_esperar(cx)));
        let opcao = opcao.descricao(tr!("Esc desiste. Backspace deixa sem atalho.")).controle(controle);
        match &captura.recusa {
            Some((teclas, recusa)) => opcao.aviso(motivo(teclas, *recusa)),
            None => opcao,
        }
    }

    fn esperar_tecla(&mut self, acao: &'static str, recusa: Option<(String, Recusa)>, cx: &mut Context<Self>) {
        let vista = cx.entity().downgrade();
        let _teclas = cx.intercept_keystrokes(move |evento, _, cx| {
            cx.stop_propagation();
            let _ = vista.update(cx, |este, cx| este.tecla_apertada(&evento.keystroke, cx));
        });
        self.captura = Some(Captura { acao, recusa, _teclas });
        cx.notify();
    }

    pub(super) fn parar_de_esperar(&mut self, cx: &mut Context<Self>) {
        if self.captura.take().is_some() {
            cx.notify();
        }
    }

    fn tecla_apertada(&mut self, tecla: &Keystroke, cx: &mut Context<Self>) {
        let Some(captura) = self.captura.as_mut().filter(|_| !atalhos::so_modificador(tecla)) else { return };
        let acao = captura.acao;
        if !tecla.modifiers.modified() {
            match tecla.key.as_str() {
                "escape" => return self.parar_de_esperar(cx),
                "backspace" | "delete" => return self.trocar_o_atalho(acao, String::new(), cx),
                _ => {}
            }
        }
        let teclas = atalhos::em_texto(tecla);
        match atalhos::recusa(acao, tecla) {
            Some(recusa) => {
                captura.recusa = Some((teclas, recusa));
                cx.notify();
            }
            None => self.trocar_o_atalho(acao, teclas, cx),
        }
    }

    /// A tecla nova de um comando; vazia, ele fica sem. A de fábrica não precisa ir à configuração.
    fn trocar_o_atalho(&mut self, acao: &'static str, teclas: String, cx: &mut Context<Self>) {
        if atalhos::e_de_fabrica(acao, &teclas) {
            return self.voltar_o_atalho(acao, cx);
        }
        self.captura = None;
        self.motor.update(cx, |m, cx| {
            m.mudar_config(
                |c| {
                    c.atalhos.insert(acao.to_string(), teclas);
                },
                cx,
            )
        });
        cx.notify();
    }

    fn voltar_o_atalho(&mut self, acao: &'static str, cx: &mut Context<Self>) {
        self.captura = None;
        self.motor.update(cx, |m, cx| {
            m.mudar_config(
                |c| {
                    c.atalhos.remove(acao);
                },
                cx,
            )
        });
        cx.notify();
    }
}

#[cfg(test)]
mod testes {
    // Sem `super::*`: o `gpui_kit::*` lá de cima traz um `test` que troca o `#[test]`.
    use super::{Recusa, motivo};

    #[test]
    fn a_recusa_diz_de_quem_e_a_tecla() {
        assert_eq!(motivo("ctrl-n", Recusa::De { acao: "NovaConversa", rotulo: "Nova conversa", solta: true }), "Ctrl+N já é de “Nova conversa”.");
        assert_eq!(motivo("ctrl-c", Recusa::DaCaixa), "Ctrl+C é da caixa de mensagem.");
        assert_eq!(motivo("a", Recusa::Escreve), "Só com Ctrl, Alt ou Super: sozinha, a tecla escreve.");
    }
}
