//! Fechar a janela ou reiniciar para a versão nova mata os processos do Claude: com conversas
//! trabalhando, o Vitral pergunta antes.

use std::rc::Rc;

use gpui_kit::component::WindowExt as _;
use gpui_kit::*;

use super::{
    Janela,
    componentes::{ChaveAviso as _, Confirmacao, Tom, TomConfirmacao, aviso, confirmar},
};
use crate::{atualizacao, motor::QuemPara, tema::Lucide};

/// O que vai parar as conversas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Parar {
    Fechar,
    Reiniciar,
}

/// "1 conversa está trabalhando", "2 conversas estão trabalhando".
pub(super) fn conversas_trabalhando(n: usize) -> String {
    if n == 1 { tr!("1 conversa está trabalhando").to_string() } else { tr!("{n} conversas estão trabalhando", n = n).to_string() }
}

/// As conversas que param, e quantas são na frase. Com alguma só esperando a hora de seguir, e todas
/// voltando sozinhas, "1 conversa ainda não terminou".
fn conversas_que_param(quem: QuemPara) -> (String, usize) {
    if quem.esperando == 0 || quem.voltam < quem.total() {
        return (conversas_trabalhando(quem.trabalhando), quem.trabalhando);
    }
    let n = quem.total();
    let texto = if n == 1 { tr!("1 conversa ainda não terminou").to_string() } else { tr!("{n} conversas ainda não terminaram", n = n).to_string() };
    (texto, n)
}

/// A pergunta com conversas que param. O "mesmo assim" pede o clique: o Enter fica com o "continuar".
pub(super) fn confirmacao_de_parar(quem: QuemPara, parar: Parar) -> Confirmacao {
    let (titulo, n) = conversas_que_param(quem);
    let param = if n == 1 { tr!("ela para") } else { tr!("elas param") };
    let (acao, ok, cancelar, depois) = match parar {
        Parar::Fechar => (tr!("fechar"), tr!("Fechar mesmo assim"), tr!("Continuar aberto"), tr!("Ao abrir o Vitral de novo")),
        Parar::Reiniciar => (tr!("reiniciar"), tr!("Reiniciar mesmo assim"), tr!("Continuar aberto"), tr!("Quando o Vitral abrir de novo")),
    };
    let texto = if quem.voltam == quem.total() {
        let seguem = if n == 1 { tr!("ela continua sozinha") } else { tr!("elas continuam sozinhas") };
        tr!("Se {acao} agora, {param} no meio. {depois}, {seguem}.", acao = acao, param = param, depois = depois, seguem = seguem)
    } else {
        tr!("Se {acao} agora, {param} no meio. {depois}, o que parou fica em Esperando você, com o botão Retomar.", acao = acao, param = param, depois = depois)
    };
    let mut detalhes = Vec::new();
    if quem.voltam > 0 && quem.voltam < quem.total() {
        let texto = if quem.voltam == 1 { tr!("1 conversa continua sozinha depois.") } else { tr!("{n} conversas continuam sozinhas depois.", n = quem.voltam) };
        detalhes.push((Lucide::ListTodo.into(), texto, false));
    }
    // Quem ligou o "Até terminar" e fechou a janela espera que ela siga: a opção que faz isso é esta.
    if quem.voltam > 0 && parar == Parar::Fechar {
        detalhes.push((Lucide::Settings.into(), tr!("Para seguir com a janela fechada: Configurações > Geral."), false));
    }
    Confirmacao {
        tom: TomConfirmacao::Atencao,
        icone: Lucide::TriangleAlert.into(),
        titulo: titulo.into(),
        texto,
        detalhes,
        ok,
        cancelar,
        ok_perigo: true,
    }
}

/// A pergunta com texto do editor que não foi para o arquivo (`nome`: o arquivo; `motivo`: por
/// que não foi): fechar guarda o texto numa cópia em `pasta`, e as conversas que param, se houver,
/// entram como detalhe. O "mesmo assim" pede o clique, como na outra.
pub(super) fn confirmacao_de_texto_nao_salvo(nome: &str, motivo: &str, pasta: &str, quem: QuemPara, parar: Parar) -> Confirmacao {
    let (acao, ok) = match parar {
        Parar::Fechar => (tr!("Fechando"), tr!("Fechar mesmo assim")),
        Parar::Reiniciar => (tr!("Reiniciando"), tr!("Reiniciar mesmo assim")),
    };
    let mut detalhes = Vec::new();
    if quem.total() > 0 {
        let (conversas, n) = conversas_que_param(quem);
        let param = if n == 1 { tr!("ela para") } else { tr!("elas param") };
        detalhes.push((Lucide::TriangleAlert.into(), tr!("{conversas}: {param} no meio.", conversas = conversas, param = param), true));
    }
    Confirmacao {
        tom: TomConfirmacao::Atencao,
        icone: Lucide::TriangleAlert.into(),
        titulo: tr!("Texto não salvo"),
        texto: tr!("{nome}: {motivo}. {acao} agora, o que você escreveu fica numa cópia em {pasta}.", nome = nome, motivo = motivo, acao = acao, pasta = pasta),
        detalhes,
        ok,
        cancelar: tr!("Continuar aberto"),
        ok_perigo: true,
    }
}

/// A Janela que está na raiz da janela (o × e os avisos chegam sem ela emprestada).
fn janela_da_raiz(window: &mut Window, cx: &mut App) -> Option<Entity<Janela>> {
    window
        .root::<gpui_kit::base::Root>()
        .flatten()
        .and_then(|raiz| raiz.read(cx).view().clone().downcast::<Janela>().ok())
}

/// O × da janela passa pela mesma pergunta do Alt+F4 (o `remove_window` não passa por ela). Não
/// serve dentro de um `cx.listener` da Janela, que já estaria emprestada.
pub(super) fn fechar_janela(window: &mut Window, cx: &mut App) {
    let janela = janela_da_raiz(window, cx);
    if janela.as_ref().is_none_or(|j| j.update(cx, |this, cx| this.pode_fechar(window, cx))) {
        if let Some(j) = janela {
            j.update(cx, |this, cx| this.gravar_antes_de_fechar(cx));
        }
        window.remove_window();
    }
}

/// O Reiniciar do aviso e das Configurações: a mesma pergunta do fechar, e então a versão nova.
/// Não serve dentro de um `cx.listener` da Janela.
pub(super) fn reiniciar_pela_janela(window: &mut Window, cx: &mut App) {
    match janela_da_raiz(window, cx) {
        Some(janela) => janela.update(cx, |this, cx| this.reiniciar(window, cx)),
        None => atualizacao::reiniciar(cx),
    }
}

impl Janela {
    /// Alt+F4, o × do Panorama e o "Sair" do dash chegam pelo compositor.
    pub(super) fn vigiar_fechamento(window: &mut Window, cx: &mut Context<Self>) {
        let fraca = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            fraca
                .update(cx, |this, cx| {
                    let pode = this.pode_fechar(window, cx);
                    if pode {
                        this.gravar_antes_de_fechar(cx);
                    }
                    pode
                })
                .unwrap_or(true)
        });
    }

    fn pode_fechar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let fraca = cx.weak_entity();
        self.pode_parar_tudo(
            Parar::Fechar,
            move |window, cx| {
                let _ = fraca.update(cx, |this, cx| this.gravar_antes_de_fechar(cx));
                window.remove_window();
            },
            window,
            cx,
        )
    }

    /// O que o `on_app_quit` gravaria, antes de a janela sair pelo × ou pelo Alt+F4 (o
    /// `remove_window` não passa por ele): o lido, os rascunhos e o arranjo (conferência na
    /// bancada, 16/11/2026).
    fn gravar_antes_de_fechar(&mut self, cx: &mut Context<Self>) {
        self.gravar_ao_sair(cx);
        self.gravar_editor_ao_sair(cx);
        self.gravar_arranjo_ao_sair();
        if let Some(motor) = &self.motor {
            // Seguindo sem a janela, o motor continua: não há o que ele largar.
            if crate::sem_janela::segue(motor.read(cx)) {
                motor.update(cx, |m, _| m.janela_fechou());
            } else {
                motor.update(cx, |m, _| m.gravar_antes_de_fechar());
            }
        }
    }

    /// Reinicia na versão nova (ou na atual), perguntando antes se há conversa trabalhando. Os
    /// turnos cortados ficam parados, com Retomar, como numa queda.
    pub(super) fn reiniciar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pode_parar_tudo(Parar::Reiniciar, |_, cx| atualizacao::reiniciar(cx), window, cx) {
            atualizacao::reiniciar(cx);
        }
    }

    /// Com conversas trabalhando ou por terminar, ou com texto do editor que não pôde ir para o arquivo,
    /// abre o alerta e devolve false; o "mesmo assim" faz `seguir` (o texto do editor vai para a cópia
    /// no `gravar_editor_ao_sair`). Esc e o outro botão deixam tudo como está.
    fn pode_parar_tudo(
        &mut self,
        parar: Parar,
        seguir: impl Fn(&mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let quem = self.motor.as_ref().map(|m| m.read(cx)).map_or(QuemPara::default(), |m| {
            // Fechar com o Vitral seguindo sem janela não para conversa nenhuma; e "Perguntar ao
            // fechar" desligado (Configurações › Geral) dispensa a pergunta. O texto do editor que
            // não foi para o arquivo pergunta sempre.
            let calada = crate::sem_janela::segue(m) || !m.config.confirmar_ao_fechar;
            match parar {
                Parar::Fechar if calada => QuemPara::default(),
                Parar::Fechar => m.quem_para(),
                Parar::Reiniciar => m.quem_para().no_meio_da_resposta(),
            }
        });
        let em_risco = self.texto_do_editor_em_risco(cx);
        if quem.total() == 0 && em_risco.is_none() {
            return true;
        }
        // Alt+F4 de novo com o alerta aberto não abre outro.
        if self.confirmando_saida && window.has_active_dialog(cx) {
            return false;
        }
        self.confirmando_saida = true;
        let fraca = cx.weak_entity();
        let liberar: Rc<dyn Fn(&mut App)> = Rc::new(move |cx| {
            let _ = fraca.update(cx, |this, _| this.confirmando_saida = false);
        });
        let confirmacao = match &em_risco {
            Some((nome, motivo)) => {
                let pasta = self.pasta_nao_salvos(cx).map_or_else(|| tr!("a pasta de dados do Vitral").to_string(), |p| super::boas_vindas::com_til(&p));
                confirmacao_de_texto_nao_salvo(nome, motivo, &pasta, quem, parar)
            }
            None => confirmacao_de_parar(quem, parar),
        };
        // Com texto em risco, a cópia vem antes de fechar; se ela não sai, nada fecha.
        let copiar = em_risco.is_some();
        let fraca = cx.weak_entity();
        let seguir = move |window: &mut Window, cx: &mut App| {
            if copiar {
                let copiou = fraca.update(cx, |this, cx| this.copiar_texto_do_editor(cx)).unwrap_or(Ok(()));
                if let Err(erro) = copiou {
                    let frase = tr!("Não deu para guardar a cópia do texto ({erro}). O Vitral continua aberto.", erro = erro);
                    window.push_notification(aviso(Tom::Erro, frase).title(tr!("Texto não salvo")).autohide(false).chave("salvar-arquivo"), cx);
                    return;
                }
            }
            seguir(window, cx);
        };
        confirmar(confirmacao, seguir, Some(liberar), window, cx);
        false
    }
}

#[cfg(test)]
mod testes {
    // Sem `use super::*`: o `gpui_kit::*` traz um `test` próprio que encobriria o da biblioteca.
    use super::{Parar, QuemPara, confirmacao_de_parar, confirmacao_de_texto_nao_salvo, conversas_trabalhando};

    /// No meio de uma resposta, sem "Até terminar".
    fn trabalhando(n: usize) -> QuemPara {
        QuemPara { trabalhando: n, ..QuemPara::default() }
    }

    #[test]
    fn a_pergunta_tem_o_plural_certo_e_o_enter_fica_com_o_continuar() {
        assert_eq!(conversas_trabalhando(1), "1 conversa está trabalhando");
        assert_eq!(conversas_trabalhando(2), "2 conversas estão trabalhando");
        let uma = confirmacao_de_parar(trabalhando(1), Parar::Reiniciar);
        assert_eq!(uma.titulo, "1 conversa está trabalhando");
        assert!(uma.texto.starts_with("Se reiniciar agora, ela para no meio."), "{}", uma.texto);
        let duas = confirmacao_de_parar(trabalhando(2), Parar::Reiniciar);
        assert_eq!(duas.titulo, "2 conversas estão trabalhando");
        assert!(duas.texto.contains("elas param no meio") && duas.texto.contains("Retomar"), "{}", duas.texto);
        assert_eq!((duas.ok.as_ref(), duas.cancelar.as_ref()), ("Reiniciar mesmo assim", "Continuar aberto"));
        for parar in [Parar::Fechar, Parar::Reiniciar] {
            // O OK perigoso é o que deixa o Enter só fechar (`confirmar`).
            let tres = confirmacao_de_parar(trabalhando(3), parar);
            assert!(tres.ok_perigo && tres.detalhes.is_empty(), "{parar:?}");
        }
        let fechar = confirmacao_de_parar(trabalhando(1), Parar::Fechar);
        assert_eq!((fechar.ok.as_ref(), fechar.cancelar.as_ref()), ("Fechar mesmo assim", "Continuar aberto"));
        assert!(fechar.texto.starts_with("Se fechar agora, ela para no meio. Ao abrir o Vitral de novo"), "{}", fechar.texto);
    }

    /// A lista do "Até terminar" não espera você ao abrir de novo, e a pergunta não manda procurar o
    /// Retomar. Ao fechar, ela diz qual opção a deixa seguir.
    #[test]
    fn a_pergunta_diz_quem_continua_sozinha() {
        let detalhes = |quem, parar| confirmacao_de_parar(quem, parar).detalhes.into_iter().map(|d| d.1.to_string()).collect::<Vec<_>>();
        let opcao = "Para seguir com a janela fechada: Configurações > Geral.".to_string();

        let espera = QuemPara { esperando: 1, voltam: 1, ..QuemPara::default() };
        let uma = confirmacao_de_parar(espera, Parar::Fechar);
        assert_eq!(uma.titulo, "1 conversa ainda não terminou");
        assert_eq!(uma.texto, "Se fechar agora, ela para no meio. Ao abrir o Vitral de novo, ela continua sozinha.");
        assert_eq!(detalhes(espera, Parar::Fechar), [opcao.clone()]);

        let duas = confirmacao_de_parar(QuemPara { trabalhando: 1, esperando: 1, voltam: 2 }, Parar::Fechar);
        assert_eq!(duas.titulo, "2 conversas ainda não terminaram");
        assert!(duas.texto.ends_with("elas param no meio. Ao abrir o Vitral de novo, elas continuam sozinhas."), "{}", duas.texto);

        // Uma comum no meio de uma resposta: o Retomar é dela, e as da lista vão à parte.
        let misturadas = QuemPara { trabalhando: 2, esperando: 1, voltam: 2 };
        let elas = confirmacao_de_parar(misturadas, Parar::Fechar);
        assert_eq!(elas.titulo, "2 conversas estão trabalhando");
        assert!(elas.texto.contains("Retomar"), "{}", elas.texto);
        assert_eq!(detalhes(misturadas, Parar::Fechar), ["2 conversas continuam sozinhas depois.".to_string(), opcao]);

        // Ao reiniciar, o Vitral abre de novo em seguida: a janela fechada não vem ao caso.
        let no_meio = misturadas.no_meio_da_resposta();
        assert_eq!(detalhes(no_meio, Parar::Reiniciar), ["1 conversa continua sozinha depois."]);
    }

    /// Com texto do editor que não foi para o arquivo, a pergunta diz qual arquivo, por quê e
    /// onde o texto vai ficar; as conversas trabalhando entram como detalhe.
    #[test]
    fn a_pergunta_do_texto_nao_salvo_diz_onde_ele_fica() {
        let so_texto = confirmacao_de_texto_nao_salvo("carrinho.py", "o arquivo mudou no disco", "~/.local/share/vitral/nao_salvos", QuemPara::default(), Parar::Fechar);
        assert_eq!(so_texto.titulo, "Texto não salvo");
        assert!(
            so_texto.texto.starts_with("carrinho.py: o arquivo mudou no disco. Fechando agora, o que você escreveu fica numa cópia em ~/.local/share/vitral/nao_salvos."),
            "{}",
            so_texto.texto
        );
        assert!(so_texto.detalhes.is_empty() && so_texto.ok_perigo);
        assert_eq!((so_texto.ok.as_ref(), so_texto.cancelar.as_ref()), ("Fechar mesmo assim", "Continuar aberto"));
        let com_conversas = confirmacao_de_texto_nao_salvo("a.rs", "a gravação falhou", "/d", trabalhando(2), Parar::Reiniciar);
        assert!(com_conversas.texto.contains("Reiniciando agora"), "{}", com_conversas.texto);
        assert_eq!(com_conversas.detalhes.len(), 1);
        assert_eq!(com_conversas.detalhes[0].1.as_ref(), "2 conversas estão trabalhando: elas param no meio.");
        assert_eq!(com_conversas.ok.as_ref(), "Reiniciar mesmo assim");
        let espera = QuemPara { esperando: 1, voltam: 1, ..QuemPara::default() };
        let com_lista = confirmacao_de_texto_nao_salvo("a.rs", "a gravação falhou", "/d", espera, Parar::Fechar);
        assert_eq!(com_lista.detalhes[0].1.as_ref(), "1 conversa ainda não terminou: ela para no meio.");
    }
}
