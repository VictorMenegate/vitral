//! O que cada celular conectado já tem na tela, para mandar só o que mudou. Aqui não há motor nem
//! rede: entram a lista e a conversa de agora, e saem os quadros (JSON) que faltam ao celular.

use std::{
    collections::{HashMap, VecDeque},
    hash::{DefaultHasher, Hash as _, Hasher as _},
};

use async_channel::{Sender, TrySendError};
use serde_json::{Value, json};
use vitral_ponte::Id;

/// Quantas linhas novas da lista vão num quadro: a primeira lista, de centenas de conversas, chega
/// em partes, e o celular já mostra as de cima.
const LINHAS_POR_QUADRO: usize = 60;

fn marca(texto: &str) -> u64 {
    let mut hash = DefaultHasher::new();
    texto.hash(&mut hash);
    hash.finish()
}

/// A conversa aberta no celular e o que ele tem dela.
pub struct Aberta {
    pub chat: String,
    /// Quantas mensagens suas ele mostra, da última para trás.
    pub turnos: usize,
    /// O item em que a vista dele começa. Só muda ao pedir as anteriores ou se a conversa encolheu.
    pub desde: Option<usize>,
    blocos: Vec<u64>,
    cabeca: u64,
    /// O texto ao vivo que ele já recebeu.
    vivo: String,
    antes: bool,
}

impl Aberta {
    pub fn nova(chat: String, turnos: usize) -> Aberta {
        Aberta { chat, turnos, desde: None, blocos: Vec::new(), cabeca: 0, vivo: String::new(), antes: false }
    }
}

/// A conversa de agora, como a vista a montou.
pub struct Conversa {
    pub cabeca: Value,
    pub blocos: Vec<Value>,
    /// Há mensagens antes da primeira que vai.
    pub antes: bool,
    /// O texto que o agente está escrevendo.
    pub vivo: String,
}

pub struct Sessao {
    pub id: Id,
    envia: Sender<Vec<u8>>,
    /// O que não coube no canal. Enquanto houver, nada novo é montado: um celular em rede lenta
    /// recebe menos passos do meio, e não uma fila deles.
    esperando: VecDeque<Vec<u8>>,
    /// O app está na tela dele (e não só o serviço das notificações).
    pub acesa: bool,
    pub aberta: Option<Aberta>,
    /// Algo que a lista mostra pode ter mudado desde a última que foi. O texto que chega aos pedaços
    /// não conta: montar centenas de linhas várias vezes por segundo pesaria à toa.
    pub lista_velha: bool,
    linhas: HashMap<String, u64>,
    /// Já recebeu a primeira lista.
    com_lista: bool,
}

impl Sessao {
    pub fn nova(id: Id, envia: Sender<Vec<u8>>) -> Sessao {
        Sessao { id, envia, esperando: VecDeque::new(), acesa: true, aberta: None, lista_velha: true, linhas: HashMap::new(), com_lista: false }
    }

    pub fn mandar(&mut self, quadro: &Value) {
        self.esperando.push_back(quadro.to_string().into_bytes());
        self.escoar();
    }

    /// Passa ao canal o que espera. Diz se o celular está em dia (dá para montar o próximo passo).
    pub fn escoar(&mut self) -> bool {
        while let Some(quadro) = self.esperando.pop_front() {
            if let Err(TrySendError::Full(quadro) | TrySendError::Closed(quadro)) = self.envia.try_send(quadro) {
                self.esperando.push_front(quadro);
                return false;
            }
        }
        self.envia.is_empty()
    }

    /// A lista de agora: manda as linhas que mudaram e as que saíram.
    pub fn atualizar_lista(&mut self, lista: Vec<(String, Value)>) {
        self.lista_velha = false;
        let mut novas: HashMap<String, u64> = HashMap::with_capacity(lista.len());
        let mut mudaram = Vec::new();
        for (id, linha) in lista {
            let hash = marca(&linha.to_string());
            if self.linhas.get(&id) != Some(&hash) {
                mudaram.push(linha);
            }
            novas.insert(id, hash);
        }
        let fora: Vec<&String> = self.linhas.keys().filter(|id| !novas.contains_key(*id)).collect();
        if self.com_lista && mudaram.is_empty() && fora.is_empty() {
            return;
        }
        let mut quadros: Vec<Value> = mudaram.chunks(LINHAS_POR_QUADRO).map(|parte| json!({ "t": "lista", "chats": parte })).collect();
        if quadros.is_empty() {
            quadros.push(json!({ "t": "lista", "chats": [] }));
        }
        if !self.com_lista {
            // O celular troca a lista que tinha guardada pela que começa aqui.
            quadros[0]["tudo"] = json!(true);
        }
        if !fora.is_empty() {
            quadros[0]["fora"] = json!(fora);
        }
        if let Some(ultimo) = quadros.last_mut() {
            ultimo["fim"] = json!(true);
        }
        self.com_lista = true;
        self.linhas = novas;
        for quadro in quadros {
            self.mandar(&quadro);
        }
    }

    /// A conversa aberta, de agora: um quadro só com o que mudou (o celular o aplica de uma vez, e o
    /// texto ao vivo some no mesmo passo em que a resposta pronta aparece).
    pub fn atualizar_conversa(&mut self, conversa: Conversa) {
        let Some(aberta) = self.aberta.as_mut() else { return };
        let mut quadro = json!({ "t": "conversa", "chat": aberta.chat });
        let mut mudou = false;
        let hashes: Vec<u64> = conversa.blocos.iter().map(|b| marca(&b.to_string())).collect();
        let iguais = hashes.iter().zip(&aberta.blocos).take_while(|(a, b)| a == b).count();
        if iguais < hashes.len() || iguais < aberta.blocos.len() || (aberta.cabeca == 0 && hashes.is_empty()) {
            quadro["de"] = json!(iguais);
            quadro["blocos"] = conversa.blocos.into_iter().skip(iguais).collect();
            mudou = true;
        }
        if conversa.antes != aberta.antes || aberta.cabeca == 0 {
            quadro["antes"] = json!(conversa.antes);
            mudou = true;
        }
        let cabeca = marca(&conversa.cabeca.to_string());
        if cabeca != aberta.cabeca {
            quadro["cabeca"] = conversa.cabeca;
            mudou = true;
        }
        if conversa.vivo != aberta.vivo {
            match conversa.vivo.strip_prefix(aberta.vivo.as_str()) {
                Some(mais) if !aberta.vivo.is_empty() => quadro["mais"] = json!(mais),
                _ => quadro["vivo"] = json!(conversa.vivo),
            }
            mudou = true;
        }
        aberta.blocos = hashes;
        aberta.antes = conversa.antes;
        aberta.cabeca = cabeca;
        aberta.vivo = conversa.vivo;
        if mudou {
            self.mandar(&quadro);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn sessao(capacidade: usize) -> (Sessao, async_channel::Receiver<Vec<u8>>) {
        let (envia, recebe) = async_channel::bounded(capacidade);
        (Sessao::nova([1; 32], envia), recebe)
    }

    fn veio(recebe: &async_channel::Receiver<Vec<u8>>) -> Vec<Value> {
        std::iter::from_fn(|| recebe.try_recv().ok()).map(|q| serde_json::from_slice(&q).unwrap()).collect()
    }

    fn linha(id: &str, titulo: &str) -> (String, Value) {
        (id.into(), json!({ "id": id, "titulo": titulo }))
    }

    fn conversa(blocos: &[&str], vivo: &str) -> Conversa {
        Conversa {
            cabeca: json!({ "titulo": "Arrumar o frete" }),
            blocos: blocos.iter().enumerate().map(|(i, t)| json!({ "k": format!("i{i}"), "texto": t })).collect(),
            antes: false,
            vivo: vivo.into(),
        }
    }

    #[test]
    fn a_lista_manda_so_o_que_mudou() {
        let (mut s, recebe) = sessao(8);
        s.atualizar_lista(vec![linha("a", "Um"), linha("b", "Dois")]);
        let q = veio(&recebe);
        assert_eq!(q.len(), 1);
        assert_eq!((q[0]["tudo"].clone(), q[0]["fim"].clone(), q[0]["chats"].as_array().unwrap().len()), (json!(true), json!(true), 2));
        s.atualizar_lista(vec![linha("a", "Um"), linha("b", "Dois")]);
        assert!(veio(&recebe).is_empty(), "nada mudou, nada vai");
        s.atualizar_lista(vec![linha("a", "Um mudado"), linha("c", "Três")]);
        let q = veio(&recebe);
        assert_eq!((q[0]["fora"].clone(), q[0]["tudo"].clone()), (json!(["b"]), Value::Null));
        assert_eq!(q[0]["chats"], json!([{ "id": "a", "titulo": "Um mudado" }, { "id": "c", "titulo": "Três" }]));
    }

    /// A primeira lista grande vai em partes, e a vazia também avisa o celular (que tira o "abrindo").
    #[test]
    fn a_primeira_lista_vai_em_partes_e_a_vazia_tambem() {
        let (mut s, recebe) = sessao(8);
        s.atualizar_lista((0..150).map(|i| linha(&format!("c{i}"), "x")).collect());
        let q = veio(&recebe);
        assert_eq!(q.iter().map(|q| q["chats"].as_array().unwrap().len()).collect::<Vec<_>>(), [60, 60, 30]);
        assert_eq!(q.iter().map(|q| (q["tudo"] == true, q["fim"] == true)).collect::<Vec<_>>(), [(true, false), (false, false), (false, true)]);
        let (mut s, recebe) = sessao(8);
        s.atualizar_lista(Vec::new());
        assert_eq!(veio(&recebe), [json!({ "t": "lista", "chats": [], "tudo": true, "fim": true })]);
    }

    #[test]
    fn a_conversa_manda_do_primeiro_bloco_que_mudou_em_diante() {
        let (mut s, recebe) = sessao(8);
        s.aberta = Some(Aberta::nova("a".into(), 12));
        s.atualizar_conversa(conversa(&["oi", "olá"], ""));
        let q = veio(&recebe);
        assert_eq!((q[0]["de"].clone(), q[0]["blocos"].as_array().unwrap().len(), q[0]["antes"].clone()), (json!(0), 2, json!(false)));
        assert_eq!(q[0]["cabeca"]["titulo"], "Arrumar o frete");
        // Uma resposta nova: só ela, e a cabeça igual não vai de novo.
        s.atualizar_conversa(conversa(&["oi", "olá", "e isto?"], ""));
        let q = veio(&recebe);
        assert_eq!((q[0]["de"].clone(), q[0]["blocos"].as_array().unwrap().len()), (json!(2), 1));
        assert!(q[0].get("cabeca").is_none() && q[0].get("antes").is_none());
        // A conversa que encolheu (você tirou a última mensagem) corta sem mandar bloco nenhum.
        s.atualizar_conversa(conversa(&["oi"], ""));
        let q = veio(&recebe);
        assert_eq!((q[0]["de"].clone(), q[0]["blocos"].clone()), (json!(1), json!([])));
        s.atualizar_conversa(conversa(&["oi"], ""));
        assert!(veio(&recebe).is_empty());
    }

    /// O texto que chega vai só com o que cresceu; pronto, some no mesmo quadro que traz a resposta.
    #[test]
    fn o_texto_ao_vivo_vai_aos_pedacos_e_some_com_a_resposta() {
        let (mut s, recebe) = sessao(8);
        s.aberta = Some(Aberta::nova("a".into(), 12));
        s.atualizar_conversa(conversa(&["oi"], ""));
        veio(&recebe);
        s.atualizar_conversa(conversa(&["oi"], "Vou"));
        s.atualizar_conversa(conversa(&["oi"], "Vou olhar é já"));
        let q = veio(&recebe);
        assert_eq!((q[0]["vivo"].clone(), q[1]["mais"].clone()), (json!("Vou"), json!(" olhar é já")));
        s.atualizar_conversa(conversa(&["oi", "Vou olhar é já"], ""));
        let q = veio(&recebe);
        assert_eq!((q.len(), q[0]["vivo"].clone(), q[0]["blocos"].as_array().unwrap().len()), (1, json!(""), 1));
        // Outro texto, que não continua o de antes, vai inteiro.
        s.atualizar_conversa(conversa(&["oi", "Vou olhar é já"], "Achei"));
        assert_eq!(veio(&recebe)[0]["vivo"], "Achei");
    }

    /// Uma conversa vazia também precisa de um quadro: é ele que tira o "abrindo" da tela.
    #[test]
    fn a_conversa_vazia_avisa() {
        let (mut s, recebe) = sessao(8);
        s.aberta = Some(Aberta::nova("a".into(), 12));
        s.atualizar_conversa(conversa(&[], ""));
        assert_eq!(veio(&recebe)[0]["blocos"], json!([]));
    }

    #[test]
    fn com_a_rede_lenta_os_quadros_esperam_na_ordem() {
        let (mut s, recebe) = sessao(1);
        for i in 0..3 {
            s.mandar(&json!(i));
        }
        assert!(!s.escoar());
        assert_eq!(veio(&recebe), [json!(0)]);
        assert!(!s.escoar());
        assert_eq!(veio(&recebe), [json!(1)]);
        s.escoar();
        assert_eq!(veio(&recebe), [json!(2)]);
        assert!(s.escoar(), "sem nada na fila, dá para montar o próximo");
    }
}
