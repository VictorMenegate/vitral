//! As interfaces A2UI que a IA mostra na conversa (`mostrar_interface`): o motor confere as
//! mensagens, guarda cada superfície no chat (`Chat::interfaces`), com a chamada que a criou para
//! ela aparecer no lugar certo, e entrega à IA as ações do usuário (o clique num botão) como uma
//! mensagem. O protocolo está em `a2ui.rs`; o desenho, em `ui/interface.rs`.

use std::collections::HashSet;

use gpui_kit::*;
use serde_json::Value;

use super::Motor;
use crate::{
    a2ui::{self, Superficie},
    mcp::{ID_DA_CHAMADA, Resposta},
    modelo::{Chat, Entrada, Item},
};

/// O nome da chamada como ela fica na conversa (o Claude Code e o Codex usam o mesmo).
pub const NOME_DA_CHAMADA: &str = "mcp__vitral__mostrar_interface";

/// As mensagens que a IA mandou: a lista, uma mensagem só, ou a lista escrita como texto JSON.
fn mensagens_de(argumentos: &Value) -> Vec<Value> {
    match &argumentos["mensagens"] {
        Value::Array(lista) => lista.clone(),
        Value::Object(_) => vec![argumentos["mensagens"].clone()],
        Value::String(texto) => match serde_json::from_str::<Value>(texto) {
            Ok(Value::Array(lista)) => lista,
            Ok(objeto @ Value::Object(_)) => vec![objeto],
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// As superfícies vivas do chat (as apagadas não contam).
fn vivas(chat: &Chat) -> HashSet<String> {
    chat.interfaces.iter().filter(|s| !a2ui::Estado::de(&s.mensagens).apagada).map(|s| s.id.clone()).collect()
}

/// A superfície de cada mensagem.
fn superficie_de(mensagem: &Value) -> Option<(&'static str, String)> {
    ["createSurface", "updateComponents", "updateDataModel", "deleteSurface"]
        .into_iter()
        .find_map(|tipo| mensagem[tipo]["surfaceId"].as_str().map(|s| (tipo, s.to_string())))
}

/// Junta as mensagens às superfícies do chat. `ancora`: a chamada que as trouxe (a superfície
/// criada por ela aparece ali). Criar de novo uma apagada começa outra no lugar.
pub(crate) fn juntar(interfaces: &mut Vec<Superficie>, mensagens: &[Value], ancora: &str) {
    for mensagem in mensagens {
        let Some((tipo, id)) = superficie_de(mensagem) else { continue };
        if tipo == "createSurface" {
            interfaces.retain(|s| s.id != id);
            interfaces.push(Superficie { id, ancora: ancora.to_string(), mensagens: vec![mensagem.clone()] });
        } else if let Some(superficie) = interfaces.iter_mut().find(|s| s.id == id) {
            superficie.mensagens.push(mensagem.clone());
        }
    }
}

impl Motor {
    /// `mostrar_interface`: confere as mensagens e, boas, guarda no chat; a tela desenha.
    pub(super) fn mostrar_interface(&mut self, chat: &Chat, argumentos: &Value, cx: &mut Context<Self>) -> Resposta {
        let mensagens = mensagens_de(argumentos);
        let Some(gravado) = self.chat_gravado(&chat.id) else {
            return Resposta::erro("O chat não existe mais.");
        };
        if let Err(erros) = a2ui::conferir(&mensagens, &vivas(gravado)) {
            return Resposta::erro(format!("A interface não foi mostrada. Corrija e mande de novo:\n- {}", erros.join("\n- ")));
        }
        // A chamada que trouxe as mensagens: a que o Claude Code disse, ou a última desta
        // ferramenta ainda sem resultado.
        let ancora = argumentos[ID_DA_CHAMADA].as_str().map(str::to_string).or_else(|| {
            gravado.itens.iter().rev().find_map(|item| match item {
                Item::Ferramenta { id, nome, resultado: None, .. } if nome == NOME_DA_CHAMADA => Some(id.clone()),
                _ => None,
            })
        });
        let criadas: Vec<String> = mensagens.iter().filter_map(superficie_de).filter(|(tipo, _)| *tipo == "createSurface").map(|(_, id)| id).collect();
        self.mudar_chat(&chat.id, |c| juntar(&mut c.interfaces, &mensagens, ancora.as_deref().unwrap_or_default()), cx);
        let feito = if criadas.is_empty() { "Atualizei a interface na conversa.".to_string() } else { format!("Mostrei na conversa: {}.", criadas.join(", ")) };
        Resposta::ok(format!(
            "{feito} O usuário a vê agora. Quando ele clicar num botão com ação, ela chega a você como uma mensagem [de: interface …]. \
             Não repita no texto o que a interface já mostra."
        ))
    }

    /// O usuário clicou num botão com ação para a IA: ela entra no chat como mensagem, com o
    /// resumo para quem lê e o JSON do A2UI para a IA.
    pub fn acao_da_interface(&mut self, chat: &str, mensagem: Value, cx: &mut Context<Self>) {
        let acao = &mensagem["action"];
        let resumo = acao["userMessage"].as_str().filter(|t| !t.trim().is_empty()).map(str::to_string).unwrap_or_else(|| format!("Ação \"{}\" na interface.", acao["name"].as_str().unwrap_or_default()));
        let json = serde_json::to_string_pretty(&mensagem).unwrap_or_default();
        let de = format!("interface {}", acao["surfaceId"].as_str().unwrap_or_default());
        self.entregar_entrada(chat, Entrada { de: Some(de), texto: format!("{resumo}\n\n```json\n{json}\n```"), ..Default::default() }, cx);
        self.salvar();
        cx.notify();
    }
}

#[cfg(test)]
mod testes {
    use std::collections::HashSet;

    use serde_json::json;

    use super::{juntar, mensagens_de, vivas};
    use crate::modelo::Chat;

    #[test]
    fn as_mensagens_juntam_nas_superficies_do_chat() {
        let criar = |id: &str| json!({ "version": "1.0", "createSurface": { "surfaceId": id, "components": [{ "id": "root", "component": "Text", "text": "a" }] } });
        let mut interfaces = Vec::new();
        juntar(&mut interfaces, &[criar("a"), criar("b")], "t1");
        juntar(&mut interfaces, &[json!({ "version": "1.0", "updateDataModel": { "surfaceId": "a", "value": { "x": 1 } } })], "t2");
        assert_eq!(interfaces.len(), 2);
        assert_eq!((interfaces[0].ancora.as_str(), interfaces[0].mensagens.len()), ("t1", 2));
        // A apagada recriada começa outra, no lugar da chamada nova.
        juntar(&mut interfaces, &[json!({ "version": "1.0", "deleteSurface": { "surfaceId": "a" } })], "t3");
        let mut chat = Chat::novo("c".into(), "x", std::path::PathBuf::from("/tmp"));
        chat.interfaces = interfaces.clone();
        assert_eq!(vivas(&chat), HashSet::from(["b".to_string()]));
        juntar(&mut interfaces, &[criar("a")], "t4");
        let a = interfaces.iter().find(|s| s.id == "a").unwrap();
        assert_eq!((a.ancora.as_str(), a.mensagens.len()), ("t4", 1));
        // A lista escrita como texto também vale.
        assert_eq!(mensagens_de(&json!({ "mensagens": "[{\"version\":\"1.0\"}]" })).len(), 1);
    }
}
