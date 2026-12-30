//! As interfaces A2UI que a IA mostra na conversa (`mostrar_interface`): o motor confere as
//! mensagens, guarda cada superfície no chat (`Chat::interfaces`), com a chamada que a criou para
//! ela aparecer no lugar certo, e entrega à IA as ações do usuário (o clique num botão) como uma
//! mensagem. O protocolo está em `a2ui.rs`; o desenho, em `ui/interface.rs`; as fotos, em
//! `fotos.rs`.

use std::collections::HashSet;

use gpui_kit::*;
use serde_json::Value;
use smol::channel::Sender;

use super::Motor;
use crate::{
    a2ui::{self, Superficie},
    fotos::{Falha, Origem, da_embutida, da_interface, origem, sem_embutidas},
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

/// As fotos que estas mensagens põem na tela: quem mostra (`fotos::da_interface`) e o endereço. Das
/// superfícies que elas não tocam, nada.
fn fotos_de(interfaces: &[Superficie], mensagens: &[Value]) -> Vec<(String, String)> {
    let mut tocadas: Vec<String> = Vec::new();
    for (_, id) in mensagens.iter().filter_map(superficie_de) {
        if !tocadas.contains(&id) {
            tocadas.push(id);
        }
    }
    let mut depois: Vec<Superficie> = interfaces.iter().filter(|s| tocadas.contains(&s.id)).cloned().collect();
    juntar(&mut depois, mensagens, "");
    depois
        .iter()
        .map(|s| (da_interface(&s.id), a2ui::Estado::de(&s.mensagens)))
        .filter(|(_, estado)| !estado.apagada)
        .flat_map(|(onde, estado)| a2ui::fotos(&estado).into_iter().map(move |(de, _)| (onde.clone(), de)))
        .collect()
}

/// A mensagem traz alguma imagem escrita inteira (`data:image/…`).
fn tem_embutida(valor: &Value) -> bool {
    match valor {
        Value::String(texto) => origem(texto, None) == Some(Origem::Embutida),
        Value::Array(lista) => lista.iter().any(tem_embutida),
        Value::Object(campos) => campos.values().any(tem_embutida),
        _ => false,
    }
}

/// Uma linha por foto que não veio, com o motivo.
fn em_linhas(faltam: &[(String, Falha)]) -> String {
    faltam.iter().map(|(de, falha)| format!("\n- {}: {}", crate::git::inicio_do_texto(de, 200), falha.para_a_ia())).collect()
}

fn imagem_que_nao_abre(faltam: &[(String, Falha)]) -> String {
    format!("A interface não foi mostrada: há imagem que não abre. Corrija e mande de novo:{}", em_linhas(faltam))
}

impl Motor {
    /// `mostrar_interface`: confere as mensagens e, boas, guarda no chat; a tela desenha. A resposta
    /// à IA sai depois das fotos: só então se sabe se ela mostrou mesmo.
    pub(super) fn mostrar_interface(&mut self, chat: &Chat, argumentos: Value, resposta: Sender<Resposta>, cx: &mut Context<Self>) {
        let mut mensagens = mensagens_de(&argumentos);
        if !mensagens.iter().any(tem_embutida) {
            self.por_na_conversa(chat, &argumentos, mensagens, resposta, cx);
            return;
        }
        // A imagem escrita inteira vira arquivo antes de a mensagem entrar na conversa; a que não abre
        // não entra.
        let (chat, pasta) = (chat.clone(), self.dados.pasta_imagens(&chat.id));
        cx.spawn(async move |motor, cx| {
            let (mensagens, quebradas) = smol::unblock(move || {
                let mut quebradas = Vec::new();
                for mensagem in &mut mensagens {
                    sem_embutidas(mensagem, &mut |de| da_embutida(de, &pasta).map_err(|falha| quebradas.push((de.to_string(), falha))).ok());
                }
                (mensagens, quebradas)
            })
            .await;
            if !quebradas.is_empty() {
                let _ = resposta.try_send(Resposta::erro(imagem_que_nao_abre(&quebradas)));
                return;
            }
            let _ = motor.update(cx, |m, cx| m.por_na_conversa(&chat, &argumentos, mensagens, resposta, cx));
        })
        .detach();
    }

    fn por_na_conversa(&mut self, chat: &Chat, argumentos: &Value, mensagens: Vec<Value>, resposta: Sender<Resposta>, cx: &mut Context<Self>) {
        let recusar = |motivo: String| {
            let _ = resposta.try_send(Resposta::erro(motivo));
        };
        let Some(gravado) = self.chat_gravado(&chat.id) else {
            return recusar("O chat não existe mais.".into());
        };
        if let Err(erros) = a2ui::conferir(&mensagens, &vivas(gravado)) {
            return recusar(format!("A interface não foi mostrada. Corrija e mande de novo:\n- {}", erros.join("\n- ")));
        }
        // A foto que já se sabe que não abre (o caminho errado é o caso comum) volta à IA antes de
        // a interface aparecer. A que a conversa já tem guardada pode ter saído do disco.
        let pedidas = fotos_de(&gravado.interfaces, &mensagens);
        let pedidas: Vec<(String, String)> = pedidas
            .into_iter()
            .filter(|(onde, de)| {
                let guardada = gravado.fotos.iter().any(|f| f.onde == *onde && f.de == *de);
                !guardada || matches!(origem(de, Some(&gravado.cwd)), Some(Origem::Arquivo(caminho)) if caminho.is_file())
            })
            .collect();
        let fotos = self.separar_fotos(gravado, pedidas);
        if !fotos.recusadas.is_empty() {
            return recusar(imagem_que_nao_abre(&fotos.recusadas));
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
        let mut texto = format!(
            "{feito} O usuário a vê agora. Quando ele clicar num botão com ação, ela chega a você como uma mensagem [de: interface …]. \
             Não repita no texto o que a interface já mostra."
        );
        if !fotos.esperam.is_empty() {
            texto.push_str(&format!(
                "\n\nEstas imagens são de sites que o usuário não liberou nesta conversa, e só aparecem se ele clicar em \"Mostrar\":\n- {}",
                fotos.esperam.join("\n- ")
            ));
        }
        let vindo = self.trazer_fotos(&chat.id, fotos.trazer, fotos.sites, cx);
        cx.spawn(async move |_, _| {
            let faltaram = vindo.await;
            if !faltaram.is_empty() {
                texto.push_str(&format!("\n\nEstas imagens NÃO apareceram; troque-as com updateComponents ou updateDataModel:{}", em_linhas(&faltaram)));
            }
            let _ = resposta.try_send(Resposta::ok(texto));
        })
        .detach();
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

    use super::{fotos_de, juntar, mensagens_de, tem_embutida, vivas};
    use crate::modelo::Chat;

    #[test]
    fn as_fotos_sao_so_as_das_superficies_que_a_mensagem_toca() {
        let criar = |id: &str, foto: &str| json!({ "version": "1.0", "createSurface": { "surfaceId": id, "components": [{ "id": "root", "component": "Image", "url": foto }] } });
        let mut interfaces = Vec::new();
        let duas = [criar("a", "/a.png"), criar("b", "/b.png")];
        let par = |onde: &str, de: &str| (format!("interface:{onde}"), de.to_string());
        assert_eq!(fotos_de(&interfaces, &duas), [par("a", "/a.png"), par("b", "/b.png")]);
        juntar(&mut interfaces, &duas, "t1");
        // Só a "b" muda, e o que conta é como ela fica.
        let troca = json!({ "version": "1.0", "updateComponents": { "surfaceId": "b", "components": [{ "id": "root", "component": "Image", "url": { "@path": "/foto" } }] } });
        let dados = json!({ "version": "1.0", "updateDataModel": { "surfaceId": "b", "path": "/foto", "value": "/nova.png" } });
        assert_eq!(fotos_de(&interfaces, &[troca, dados]), [par("b", "/nova.png")]);
        assert!(fotos_de(&interfaces, &[json!({ "version": "1.0", "deleteSurface": { "surfaceId": "a" } })]).is_empty());
        assert!(tem_embutida(&criar("c", "data:image/png;base64,AAAA")) && !tem_embutida(&duas[0]));
    }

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
