//! O menu da conversa, o mesmo no clique direito e no "…". Os grupos vêm sempre nesta ordem: abrir
//! ou ir, criar ou editar, organizar, copiar, fora do app, configurar e, por último, o perigoso.

use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Janela;
use crate::{
    motor::Motor,
    tema::Lucide,
};

/// Item que chama um método da janela.
fn acao(
    rotulo: impl Into<SharedString>,
    icone: impl Into<gpui_kit::component::Icon>,
    janela: &WeakEntity<Janela>,
    f: impl Fn(&mut Janela, &mut Window, &mut Context<Janela>) + 'static,
) -> PopupMenuItem {
    let janela = janela.clone();
    PopupMenuItem::new(rotulo).icon(icone).on_click(move |_, window, cx| {
        let _ = janela.update(cx, |this, cx| f(this, window, cx));
    })
}

/// A parte mínima do menu da conversa (F33): abrir ao lado, renomear, fixar e arquivar. Abrir a pasta no VS Code e no terminal saíram daqui a pedido do dono (12/11/2026).
/// Exportar e continuar no terminal entram com o F33 inteiro. Sem
/// `ao_lado` (o "⋯" do próprio painel, que já tem "Nova conversa ao lado"), começa no renomear.
pub(super) fn menu_conversa(
    menu: PopupMenu,
    janela: WeakEntity<Janela>,
    motor: &Entity<Motor>,
    chat: &str,
    ao_lado: bool,
    _window: &mut Window,
    cx: &mut App,
) -> PopupMenu {
    let Some(c) = motor.read(cx).chat(chat) else {
        return menu;
    };
    let (fixado, arquivado) = (c.fixado, c.arquivado);
    // O título gerado se desfaz por aqui (dono, 27/11/2026: o título pelo modelo escolhido, com
    // desfazer, como no Better Paseo).
    let tem_titulo_antes = c.titulo_antes.is_some();
    // "Marcar como não lido" só onde há o que marcar: lida, com alguma coisa dentro, sem turno
    // rodando (o ponto azul não vale para quem está trabalhando).
    let pode_marcar_nao_lido = !arquivado && !c.itens.is_empty() && !motor.read(cx).nao_lido(c) && motor.read(cx).trabalha_desde(chat).is_none();
    let cabe = janela
        .upgrade()
        .map(|j| {
            let j = j.read(cx);
            j.cabe_outro_painel() && !j.aberta_em_painel(chat)
        })
        .unwrap_or(false);
    let id = chat.to_string();
    // As ideias guardadas para o futuro desta conversa (as que ainda não foram feitas).
    let ideias = motor
        .read(cx)
        .quadro()
        .ideias
        .iter()
        .filter(|i| i.chat.as_deref() == Some(chat) && i.coluna != crate::ideias::Coluna::Feitas)
        .count();
    // Sem nenhuma, o item guarda uma; com alguma, mostra as que há.
    let rotulo_ideias = if ideias == 0 { tr!("Guardar ideia…").to_string() } else { tr!("Ideias ({n})", n = ideias).to_string() };
    let (i1, i2, i3, i4, i5, i6, i7) = (id.clone(), id.clone(), id.clone(), id.clone(), id.clone(), id.clone(), id);
    let (m1, m2, m3) = (motor.clone(), motor.clone(), motor.clone());
    // Sem lugar para mais um painel (ou já aberta), o item sai: cinza, no alto do menu, ele era o
    // primeiro que o olho lia.
    menu.when(ao_lado && cabe, |menu| {
        menu.item(acao(tr!("Abrir ao lado"), Lucide::Columns2, &janela, move |this, window, cx| {
            this.abrir_ao_lado(i1.clone(), None, window, cx)
        }))
        .separator()
    })
    .item(acao(tr!("Renomear…"), Lucide::Pencil, &janela, move |this, window, cx| {
        this.dialogo_renomear(i2.clone(), window, cx)
    }))
    .when(tem_titulo_antes, |menu| {
        let (motor, id) = (motor.clone(), chat.to_string());
        menu.item(
            PopupMenuItem::new(tr!("Voltar ao título de antes"))
                .icon(Lucide::RotateCcw)
                .on_click(move |_, _, cx| motor.update(cx, |m, cx| m.voltar_titulo_de_antes(&id, cx))),
        )
    })
    .item(acao(rotulo_ideias, Lucide::Lightbulb, &janela, move |this, window, cx| {
        this.abrir_quadro_de_ideias_do_chat(i5.clone(), window, cx)
    }))
    .separator()
    .when(pode_marcar_nao_lido, |menu| {
        menu.item(
            PopupMenuItem::new(tr!("Marcar não lida"))
                .icon(Lucide::CircleDot)
                .on_click(move |_, _, cx| m3.update(cx, |m, cx| m.marcar_nao_lido(&i6, cx))),
        )
    })
    .item(
        PopupMenuItem::new(if fixado { tr!("Desafixar") } else { tr!("Fixar") })
            .icon(if fixado { Lucide::PinOff } else { Lucide::Pin })
            .on_click(move |_, _, cx| m1.update(cx, |m, cx| m.alternar_fixado(&i3, cx))),
    )
    .item(acao(
        if arquivado { tr!("Desarquivar") } else { tr!("Arquivar") },
        if arquivado { Lucide::ArchiveRestore } else { Lucide::Archive },
        &janela,
        move |this, window, cx| {
            if arquivado {
                // Desarquivar não avisa.
                m2.update(cx, |m, cx| m.alternar_arquivado(&i4, cx));
                return;
            }
            this.arquivar_do_menu(i4.clone(), window, cx)
        },
    ))
    .separator()
    .item(acao(tr!("Apagar…"), Lucide::Trash, &janela, move |this, window, cx| this.confirmar_apagar_chat(i7.clone(), window, cx)))
}
