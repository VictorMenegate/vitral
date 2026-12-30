//! As fotos que a IA manda, no motor (`crate::fotos` diz de onde cada uma vem e a traz): a resposta
//! que chega e a interface mostrada pedem a cópia das delas, e a conversa guarda em que arquivo cada
//! endereço ficou (`Chat::fotos`).
//!
//! A do computador vem sempre. A da internet é um pedido a um site com o endereço que a IA escreveu,
//! e um texto que ela leu numa página pode mandá-la pôr nele o que não devia sair daqui: vale a
//! licença por site do navegador (`licenca.rs`). A conversa que roda sem perguntar busca sozinha;
//! nas outras, a imagem espera o seu clique em "Mostrar", ou o site já liberado.

use super::*;
use crate::fotos::{Falha, Foto, Origem, Sites, Vindo, origem, trazer};

/// Quantas imagens de uma resposta (ou de uma interface) ganham cópia: um texto com centenas não
/// segura a conversa nem a rede.
const NO_MAXIMO: usize = 40;

/// Uma foto: o chat, quem a mostra e o endereço como a IA o escreveu.
type ChaveDaFoto = (String, String, String);

fn chave(chat: &str, onde: &str, de: &str) -> ChaveDaFoto {
    (chat.to_string(), onde.to_string(), de.to_string())
}

/// As que não vieram e os sites que você abriu com o "Mostrar" em cada resposta ou interface. Só na
/// memória: ao reabrir o Vitral, a que faltou pode ser pedida de novo.
#[derive(Default)]
pub(super) struct Fotos {
    falhas: HashMap<ChaveDaFoto, Falha>,
    mostrados: HashMap<(String, String), Vec<String>>,
}

/// O que falta a uma foto que ainda não está aqui.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Falta {
    ACaminho(Option<(u32, u32)>),
    Falhou(Falha),
    /// É de um site que a conversa não liberou: vem com o seu clique.
    Espera(String),
}

/// O que se faz com uma foto pedida pela IA.
#[derive(Debug, PartialEq, Eq)]
enum Destino {
    Trazer(Origem),
    /// O site que falta liberar.
    Esperar(String),
    Recusar(Falha),
}

fn destino(de: &str, base: &Path, sites: &Sites) -> Destino {
    match origem(de, Some(base)) {
        None => Destino::Recusar(Falha::ForaDoAlcance),
        Some(Origem::Web { site, .. }) if crate::navegador::so_do_aparelho(&site) => Destino::Recusar(Falha::ForaDoAlcance),
        Some(Origem::Web { site, .. }) if !sites.tem(&site) => Destino::Esperar(site),
        Some(Origem::Arquivo(caminho)) if !caminho.is_file() => Destino::Recusar(Falha::NaoExiste),
        Some(origem) => Destino::Trazer(origem),
    }
}

/// O que a chamada da interface conta das fotos dela.
pub(super) struct Pedidas {
    pub recusadas: Vec<(String, Falha)>,
    /// As de site que espera o seu clique.
    pub esperam: Vec<String>,
    pub trazer: Vec<(String, String, Origem)>,
    /// De onde as da internet podem vir.
    pub sites: Sites,
}

/// Os endereços das fotos que uma resposta ou uma interface (`onde`) mostra.
fn enderecos_de(chat: &Chat, onde: &str) -> Vec<String> {
    let das_respostas = chat.itens.iter().filter_map(|item| match item {
        Item::Assistente { texto, em } if crate::fotos::da_resposta(*em) == onde => Some(crate::fotos::do_texto(texto)),
        _ => None,
    });
    let das_interfaces = chat.interfaces.iter().filter(|s| crate::fotos::da_interface(&s.id) == onde).map(|s| {
        let fotos = crate::a2ui::fotos(&crate::a2ui::Estado::de(&s.mensagens));
        fotos.into_iter().map(|(de, _)| de).collect()
    });
    das_respostas.chain(das_interfaces).flatten().collect()
}

impl Motor {
    /// Os sites de que uma foto desta conversa pode vir sem o seu clique.
    fn sites_da_conversa(&self, chat: &Chat) -> Sites {
        if self.permissao_de(chat) == "bypassPermissions" { Sites::Todos } else { Sites::So(licenca::sites_liberados(chat)) }
    }

    /// Separa as fotos pedidas (quem mostra e o endereço): as que vêm agora, as que esperam você e
    /// as que não têm como vir.
    pub(super) fn separar_fotos(&self, chat: &Chat, pedidas: impl IntoIterator<Item = (String, String)>) -> Pedidas {
        let mut saida = Pedidas { recusadas: Vec::new(), esperam: Vec::new(), trazer: Vec::new(), sites: self.sites_da_conversa(chat) };
        for (onde, de) in pedidas.into_iter().take(NO_MAXIMO) {
            match destino(&de, &chat.cwd, &saida.sites) {
                Destino::Trazer(origem) => saida.trazer.push((onde, de, origem)),
                Destino::Esperar(_) => saida.esperam.push(de),
                Destino::Recusar(falha) => saida.recusadas.push((de, falha)),
            }
        }
        saida
    }

    /// As fotos que a resposta de agora aponta em `![](…)` ganham a cópia delas.
    pub(super) fn guardar_as_da_resposta(&mut self, chat_id: &str, em: u64, texto: &str, cx: &mut Context<Self>) {
        let enderecos = crate::fotos::do_texto(texto);
        if enderecos.is_empty() {
            return;
        }
        let Some(chat) = self.chat_gravado(chat_id) else { return };
        let onde = crate::fotos::da_resposta(em);
        let pedidas = self.separar_fotos(chat, enderecos.into_iter().map(|de| (onde.clone(), de)));
        self.trazer_fotos(chat_id, pedidas.trazer, pedidas.sites, cx).detach();
    }

    /// Traz as fotos, todas ao mesmo tempo, e guarda na conversa a cópia de cada uma assim que ela
    /// chega: um site lento não segura as outras. Devolve as que não vieram.
    pub(super) fn trazer_fotos(&mut self, chat_id: &str, pedidas: Vec<(String, String, Origem)>, sites: Sites, cx: &mut Context<Self>) -> Task<Vec<(String, Falha)>> {
        let pasta = self.dados.pasta_imagens(chat_id);
        let mut vindo: Vec<Task<Option<(String, Falha)>>> = Vec::new();
        for (onde, de, origem) in pedidas {
            let medidas = match &origem {
                Origem::Arquivo(caminho) => crate::ui::imagens::medidas_do_arquivo(caminho),
                _ => None,
            };
            self.fotos.falhas.remove(&chave(chat_id, &onde, &de));
            if let Some(c) = self.chat_mut(chat_id) {
                c.fotos_vindo.push(Vindo { onde: onde.clone(), de: de.clone(), medidas });
            }
            let (chat, pasta, sites) = (chat_id.to_string(), pasta.clone(), sites.clone());
            vindo.push(cx.spawn(async move |motor, cx| {
                let resultado = smol::unblock({
                    let de = de.clone();
                    move || trazer(&de, &origem, &sites, &pasta)
                })
                .await;
                let _ = motor.update(cx, |m, cx| m.a_foto_chegou(&chat, &onde, &de, &resultado, cx));
                resultado.err().map(|falha| (de, falha))
            }));
        }
        cx.notify();
        cx.spawn(async move |_, _| {
            let mut faltaram = Vec::new();
            for foto in vindo {
                faltaram.extend(foto.await);
            }
            faltaram
        })
    }

    fn a_foto_chegou(&mut self, chat: &str, onde: &str, de: &str, resultado: &Result<PathBuf, Falha>, cx: &mut Context<Self>) {
        if let Some(c) = self.chat_mut(chat) {
            // Uma só: pedida duas vezes, a segunda ainda vem.
            if let Some(i) = c.fotos_vindo.iter().position(|f| f.onde == onde && f.de == de) {
                c.fotos_vindo.remove(i);
            }
            if let Ok(arquivo) = resultado {
                por_foto(&mut c.fotos, Foto { onde: onde.to_string(), de: de.to_string(), arquivo: arquivo.clone() });
                self.salvar();
            }
        }
        if let Err(falha) = resultado {
            self.fotos.falhas.insert(chave(chat, onde, de), falha.clone());
        }
        cx.notify();
    }

    /// O que falta à foto deste endereço, para a tela dizer.
    pub fn falta_da_foto(&self, chat: &Chat, onde: &str, de: &str) -> Falta {
        if let Some(vindo) = chat.fotos_vindo.iter().find(|f| f.onde == onde && f.de == de) {
            return Falta::ACaminho(vindo.medidas);
        }
        match self.fotos.falhas.get(&chave(&chat.id, onde, de)) {
            // O endereço levou a outro site: é a licença dele que falta.
            Some(Falha::OutroSite(site)) => return Falta::Espera(site.clone()),
            Some(falha) => return Falta::Falhou(falha.clone()),
            None => {}
        }
        match destino(de, &chat.cwd, &Sites::So(Vec::new())) {
            Destino::Esperar(site) => Falta::Espera(site),
            Destino::Recusar(falha) => Falta::Falhou(falha),
            // Está no disco e mesmo assim não serviu.
            Destino::Trazer(_) => Falta::Falhou(Falha::NaoEImagem),
        }
    }

    /// Você pediu para ver esta foto (o "Mostrar" e o "Tentar de novo"): ela vem, mesmo de um site
    /// que a conversa não liberou, e com ela as outras que a mesma resposta (ou interface) mostra desse
    /// site. O clique vale só para elas: a que a IA puser ali depois pede outro.
    pub fn mostrar_foto(&mut self, chat_id: &str, onde: &str, de: &str, cx: &mut Context<Self>) {
        let Some(chat) = self.chat_gravado(chat_id) else { return };
        let falta = self.falta_da_foto(chat, onde, de);
        let mut pedidas = vec![de.to_string()];
        let mut sites = Vec::new();
        if let Some(Origem::Web { site, .. }) = origem(de, None) {
            sites.push(site);
        }
        if let Falta::Espera(site) = &falta {
            sites.push(site.clone());
            pedidas.extend(enderecos_de(chat, onde).into_iter().filter(|outro| {
                let esta_aqui = chat.fotos.iter().any(|f| f.onde == onde && f.de == *outro);
                outro != de && !esta_aqui && self.falta_da_foto(chat, onde, outro) == falta
            }));
        }
        let (cwd, da_conversa) = (chat.cwd.clone(), self.sites_da_conversa(chat));
        let mostrados = self.fotos.mostrados.entry((chat_id.to_string(), onde.to_string())).or_default();
        mostrados.extend(sites);
        let sites = match da_conversa {
            Sites::Todos => Sites::Todos,
            Sites::So(liberados) => Sites::So(liberados.into_iter().chain(mostrados.iter().cloned()).collect()),
        };
        let trazer: Vec<(String, String, Origem)> = pedidas
            .into_iter()
            .take(NO_MAXIMO)
            .filter_map(|de| match destino(&de, &cwd, &sites) {
                Destino::Trazer(origem) => Some((onde.to_string(), de, origem)),
                _ => None,
            })
            .collect();
        self.trazer_fotos(chat_id, trazer, sites, cx).detach();
    }
}

/// A cópia nova de um endereço entra no lugar da de antes de quem a mostra.
fn por_foto(fotos: &mut Vec<Foto>, nova: Foto) {
    fotos.retain(|f| f.onde != nova.onde || f.de != nova.de);
    fotos.push(nova);
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_da_internet_segue_a_licenca_e_a_do_computador_vem_sempre() {
        let pasta = std::env::temp_dir().join(format!("vitral-destino-{}", novo_id()));
        std::fs::create_dir_all(&pasta).unwrap();
        std::fs::write(pasta.join("a.png"), b"x").unwrap();
        let loja = Sites::So(vec!["loja.com".into()]);
        assert_eq!(destino("a.png", &pasta, &loja), Destino::Trazer(Origem::Arquivo(pasta.join("a.png"))));
        assert_eq!(destino("sumiu.png", &pasta, &loja), Destino::Recusar(Falha::NaoExiste));
        assert!(matches!(destino("https://www.loja.com/a.png", &pasta, &loja), Destino::Trazer(Origem::Web { .. })));
        assert_eq!(destino("https://outra.com/a.png?segredo=1", &pasta, &loja), Destino::Esperar("outra.com".into()));
        // O serviço de credenciais das nuvens não abre nem com tudo liberado.
        assert_eq!(destino("http://169.254.169.254/x.png", &pasta, &Sites::Todos), Destino::Recusar(Falha::ForaDoAlcance));
        assert_eq!(destino("ftp://a/b.png", &pasta, &Sites::Todos), Destino::Recusar(Falha::ForaDoAlcance));
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn os_enderecos_de_quem_mostra() {
        let mut chat = Chat::novo("c".into(), "x", PathBuf::from("/tmp"));
        chat.itens = vec![
            Item::Assistente { texto: "![](https://a.com/1.png)\n![](https://a.com/2.png)".into(), em: 5 },
            Item::Assistente { texto: "![](https://a.com/3.png)".into(), em: 6 },
        ];
        let superficie = json!({ "version": "1.0", "createSurface": { "surfaceId": "s", "components": [{ "id": "root", "component": "Image", "url": "https://a.com/4.png" }] } });
        chat.interfaces = vec![crate::a2ui::Superficie { id: "s".into(), ancora: "t".into(), mensagens: vec![superficie] }];
        assert_eq!(enderecos_de(&chat, &crate::fotos::da_resposta(5)), ["https://a.com/1.png", "https://a.com/2.png"]);
        assert_eq!(enderecos_de(&chat, &crate::fotos::da_interface("s")), ["https://a.com/4.png"]);
        assert!(enderecos_de(&chat, &crate::fotos::da_resposta(9)).is_empty());
    }

    #[test]
    fn a_copia_nova_entra_no_lugar_da_de_antes() {
        let foto = |onde: &str, de: &str, arquivo: &str| Foto { onde: onde.into(), de: de.into(), arquivo: arquivo.into() };
        let mut fotos = vec![foto("a", "x.png", "1"), foto("b", "x.png", "2")];
        por_foto(&mut fotos, foto("a", "x.png", "3"));
        assert_eq!(fotos, [foto("b", "x.png", "2"), foto("a", "x.png", "3")]);
    }
}
