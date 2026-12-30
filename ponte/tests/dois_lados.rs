//! Os dois lados de verdade, na mesma máquina e sem relay: o PC no ar numa thread e o celular
//! conectando pelo endereço do convite.

use std::time::{Duration, Instant};

use async_channel::{Receiver, Sender};
use vitral_ponte::{
    Chave, Convite, Destino, OiDoCelular,
    celular::{Conexao, Falha, Ponta},
    OiDoPc, fim, id_da_chave, nova_chave,
    pc::{Evento, Opcoes, Servidor},
    quadros,
};

const PRAZO: Duration = Duration::from_secs(10);

fn ligar(chave: Chave, autorizados: Vec<[u8; 32]>) -> (Servidor, Receiver<Evento>) {
    Servidor::ligar(Opcoes { chave, nome: "Computador".into(), versao: "9.9.9".into(), autorizados, so_local: true }).unwrap()
}

async fn proximo(eventos: &Receiver<Evento>) -> Evento {
    tokio::time::timeout(PRAZO, eventos.recv()).await.expect("o evento não veio").expect("a ponte acabou")
}

/// O primeiro evento que não é o endereço (que pode mudar a qualquer hora).
async fn proximo_de_gente(eventos: &Receiver<Evento>) -> Evento {
    loop {
        match proximo(eventos).await {
            Evento::Endereco { .. } => {}
            outro => return outro,
        }
    }
}

async fn no_ar(eventos: &Receiver<Evento>) -> Destino {
    loop {
        match proximo(eventos).await {
            Evento::Endereco { destino, no_ar: true } if !destino.diretos.is_empty() => return destino,
            Evento::Falhou(erro) => panic!("não abriu: {erro}"),
            _ => {}
        }
    }
}

fn oi(convite: Option<&Convite>) -> OiDoCelular {
    OiDoCelular { v: 1, app: "9.9.9".into(), aparelho: "Celular".into(), segredo: convite.map(Convite::segredo_em_texto) }
}

/// A entrada: a conexão, o canal para o celular e o número.
async fn entrou(eventos: &Receiver<Evento>, com_convite: bool) -> (u64, Sender<Vec<u8>>) {
    if com_convite {
        match proximo_de_gente(eventos).await {
            Evento::Pareou { aparelho, .. } => assert_eq!(aparelho, "Celular"),
            _ => panic!("faltou o pareamento"),
        }
    }
    match proximo_de_gente(eventos).await {
        Evento::Entrou { conexao, oi, envia, .. } => {
            assert_eq!((oi.aparelho.as_str(), oi.segredo), ("Celular", None));
            (conexao, envia)
        }
        _ => panic!("faltou a entrada"),
    }
}

/// Espera a conexão acabar e diz por quê.
async fn acabou(conexao: &Conexao) -> Option<u32> {
    let _ = tokio::time::timeout(PRAZO, async { while conexao.receber().await.is_some() {} }).await;
    conexao.motivo()
}

#[tokio::test]
async fn pareia_conversa_e_volta_sem_convite() {
    let (servidor, eventos) = ligar(nova_chave(), Vec::new());
    let destino = no_ar(&eventos).await;
    let convite = servidor.convidar(Duration::from_secs(60));
    assert_eq!(convite.destino, destino);

    let chave = nova_chave();
    let ponta = Ponta::abrir(&chave, true).await.unwrap();
    let (conexao, pc) = ponta.conectar(&convite.destino, &oi(Some(&convite)), PRAZO).await.unwrap();
    assert_eq!((pc.nome.as_str(), pc.app.as_str(), pc.v), ("Computador", "9.9.9", 1));
    assert_eq!(pc.destino, Some(destino.clone()));
    let (numero, envia) = entrou(&eventos, true).await;

    // Os dois sentidos do canal principal.
    assert!(conexao.mandar(br#"{"t":"abrir"}"#).await);
    match proximo_de_gente(&eventos).await {
        Evento::Recebido { conexao, json } => assert_eq!((conexao, json.as_slice()), (numero, br#"{"t":"abrir"}"#.as_slice())),
        _ => panic!("faltou o que o celular mandou"),
    }
    let grande = "conversa ".repeat(40_000).into_bytes();
    envia.send(grande.clone()).await.unwrap();
    assert_eq!(conexao.receber().await.unwrap(), grande);

    // O pedido avulso, com arquivo, enquanto o canal principal segue aberto; e o eco, que o app do
    // PC nem vê.
    assert!(conexao.viva(PRAZO).await);
    let foto = vec![7u8; 300_000];
    let pergunta = conexao.pedir(b"foto", &foto);
    let resposta = async {
        match proximo_de_gente(&eventos).await {
            Evento::Pedido { cabecalho, corpo, resposta, .. } => {
                assert_eq!((cabecalho.as_slice(), corpo.len()), (b"foto".as_slice(), foto.len()));
                resposta.send(Ok(b"guardada".to_vec())).await.unwrap();
            }
            _ => panic!("faltou o pedido"),
        }
    };
    let (veio, ()) = tokio::join!(pergunta, resposta);
    assert_eq!(veio.unwrap(), b"guardada");
    let pergunta = conexao.pedir(b"outra", b"");
    let resposta = async {
        if let Evento::Pedido { resposta, .. } = proximo_de_gente(&eventos).await {
            resposta.send(Err("não achei".into())).await.unwrap();
        }
    };
    let (veio, ()) = tokio::join!(pergunta, resposta);
    assert_eq!(veio.unwrap_err(), "não achei");
    assert!(conexao.caminho().is_some_and(|(direto, _)| direto));

    // Sai e volta: a chave dele basta, e o convite gasto não faz falta.
    conexao.fechar();
    assert!(matches!(proximo_de_gente(&eventos).await, Evento::Saiu { conexao } if conexao == numero));
    let (conexao, _) = ponta.conectar(&destino, &oi(None), PRAZO).await.unwrap();
    let (outro, _envia) = entrou(&eventos, false).await;
    assert_ne!(outro, numero);
    assert!(conexao.viva(PRAZO).await);
    ponta.fechar().await;
}

#[tokio::test]
async fn so_entra_quem_pareou() {
    let (servidor, eventos) = ligar(nova_chave(), Vec::new());
    let destino = no_ar(&eventos).await;
    let estranho = Ponta::abrir(&nova_chave(), true).await.unwrap();

    // Sem convite na tela, o desconhecido nem se apresenta.
    let recusado = |f: Result<_, Falha>| f.err().unwrap();
    assert_eq!(recusado(estranho.conectar(&destino, &oi(None), PRAZO).await.map(|_| ())), Falha::Recusou(fim::NAO_AUTORIZADO));

    // Com um convite aberto, o segredo errado não entra e não gasta o certo.
    let convite = servidor.convidar(Duration::from_secs(60));
    let errado = Convite { segredo: [9; 16], ..convite.clone() };
    assert_eq!(recusado(estranho.conectar(&destino, &oi(Some(&errado)), PRAZO).await.map(|_| ())), Falha::Recusou(fim::CONVITE_INVALIDO));
    assert_eq!(recusado(estranho.conectar(&destino, &oi(None), PRAZO).await.map(|_| ())), Falha::Recusou(fim::NAO_AUTORIZADO));
    let dono = Ponta::abrir(&nova_chave(), true).await.unwrap();
    let (conexao, _) = dono.conectar(&destino, &oi(Some(&convite)), PRAZO).await.unwrap();
    let _canal = entrou(&eventos, true).await;
    assert!(conexao.viva(PRAZO).await);

    // Gasto, ele não abre para mais ninguém.
    assert_eq!(recusado(estranho.conectar(&destino, &oi(Some(&convite)), PRAZO).await.map(|_| ())), Falha::Recusou(fim::NAO_AUTORIZADO));
    // Vencido também não, mesmo sem ter sido usado; nem o que saiu da tela.
    let vencido = servidor.convidar(Duration::ZERO);
    assert_eq!(recusado(estranho.conectar(&destino, &oi(Some(&vencido)), PRAZO).await.map(|_| ())), Falha::Recusou(fim::NAO_AUTORIZADO));
    let tirado = servidor.convidar(Duration::from_secs(60));
    servidor.tirar_convite();
    assert_eq!(recusado(estranho.conectar(&destino, &oi(Some(&tirado)), PRAZO).await.map(|_| ())), Falha::Recusou(fim::NAO_AUTORIZADO));
}

#[tokio::test]
async fn remover_derruba_na_hora_e_nao_deixa_voltar() {
    let chave = nova_chave();
    let id = id_da_chave(&chave);
    // Quem já estava na lista entra direto quando o Vitral abre de novo.
    let (servidor, eventos) = ligar(nova_chave(), vec![id]);
    let destino = no_ar(&eventos).await;
    let ponta = Ponta::abrir(&chave, true).await.unwrap();
    let (conexao, _) = ponta.conectar(&destino, &oi(None), PRAZO).await.unwrap();
    let _canal = entrou(&eventos, false).await;
    servidor.remover(&id);
    assert_eq!(acabou(&conexao).await, Some(fim::REMOVIDO));
    assert!(matches!(ponta.conectar(&destino, &oi(None), PRAZO).await.map(|_| ()), Err(Falha::Recusou(fim::NAO_AUTORIZADO))));
}

#[tokio::test]
async fn a_conexao_nova_substitui_a_antiga_e_desligar_se_despede() {
    let chave = nova_chave();
    let (servidor, eventos) = ligar(nova_chave(), vec![id_da_chave(&chave)]);
    let destino = no_ar(&eventos).await;
    let ponta = Ponta::abrir(&chave, true).await.unwrap();
    let (velha, _) = ponta.conectar(&destino, &oi(None), PRAZO).await.unwrap();
    let _da_velha = entrou(&eventos, false).await;
    let (nova, _) = ponta.conectar(&destino, &oi(None), PRAZO).await.unwrap();
    assert_eq!(acabou(&velha).await, Some(fim::SUBSTITUIDA));
    let _da_nova = loop {
        match proximo_de_gente(&eventos).await {
            Evento::Entrou { envia, .. } => break envia,
            Evento::Saiu { .. } => {}
            _ => panic!("faltou a entrada da nova"),
        }
    };
    assert!(nova.viva(PRAZO).await);

    let agora = Instant::now();
    let despedida = tokio::task::spawn_blocking(move || servidor.desligar(Duration::from_secs(5)));
    assert_eq!(acabou(&nova).await, Some(fim::DESLIGADO));
    despedida.await.unwrap();
    assert!(agora.elapsed() < Duration::from_secs(5), "a despedida não pode levar o prazo inteiro");
}

/// Quem já está na lista e vem com um segredo errado entra pela chave que tem: não pareia de novo, e o
/// convite na tela continua de pé. Tirado da lista, o app sabe na hora que ele não vale mais.
#[tokio::test]
async fn so_o_convite_certo_pareia() {
    let chave = nova_chave();
    let id = id_da_chave(&chave);
    let (servidor, eventos) = ligar(nova_chave(), vec![id]);
    let destino = no_ar(&eventos).await;
    let convite = servidor.convidar(Duration::from_secs(60));
    let errado = Convite { segredo: [9; 16], ..convite.clone() };
    let ponta = Ponta::abrir(&chave, true).await.unwrap();
    let (_conexao, _) = ponta.conectar(&destino, &oi(Some(&errado)), PRAZO).await.unwrap();
    let _canal = entrou(&eventos, false).await;
    assert!(servidor.autoriza(&id));
    servidor.remover(&id);
    assert!(!servidor.autoriza(&id));

    let outro = Ponta::abrir(&nova_chave(), true).await.unwrap();
    let (_conexao, _) = outro.conectar(&destino, &oi(Some(&convite)), PRAZO).await.unwrap();
    assert!(matches!(proximo_de_gente(&eventos).await, Evento::Saiu { .. }));
    let _canal = entrou(&eventos, true).await;
}

/// Uma ponta que fala o protocolo sem ser o app: o que alguém de má-fé usaria.
async fn crua() -> iroh::Endpoint {
    iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
        .relay_mode(iroh::RelayMode::Disabled)
        .alpns(vec![vitral_ponte::ALPN.to_vec()])
        .bind()
        .await
        .unwrap()
}

/// Quem conecta e não diz quem é ocupa um lugar por pouco tempo e são poucos lugares: o resto é
/// recusado, e quem se apresenta volta a caber assim que um deles sai.
#[tokio::test]
async fn os_que_nao_se_apresentam_tem_teto() {
    let (servidor, eventos) = ligar(nova_chave(), Vec::new());
    let destino = no_ar(&eventos).await;
    // Sem convite na tela, o desconhecido nem fica: é com um aberto que ele poderia segurar lugar.
    let convite = servidor.convidar(Duration::from_secs(60));
    let estranho = crua().await;
    let chave = iroh::PublicKey::from_bytes(&destino.chave().unwrap()).unwrap();
    let endereco = iroh::EndpointAddr::from_parts(chave, destino.diretos.iter().copied().map(iroh::TransportAddr::Ip));
    let mut calados = Vec::new();
    let recusado = loop {
        match tokio::time::timeout(PRAZO, estranho.connect(endereco.clone(), vitral_ponte::ALPN)).await.unwrap() {
            // A recusa pode chegar logo depois do aperto de mão, e não durante.
            Ok(conexao) if tokio::time::timeout(Duration::from_millis(40), conexao.closed()).await.is_err() => calados.push(conexao),
            _ => break true,
        }
        if calados.len() > 100 {
            break false;
        }
    };
    assert!(recusado, "entraram {} sem dizer quem são", calados.len());
    assert!(calados.len() <= 32, "entraram {}", calados.len());
    calados.pop().unwrap().close(0u32.into(), b"");
    let ponta = Ponta::abrir(&nova_chave(), true).await.unwrap();
    let ate = Instant::now() + PRAZO;
    let (conexao, _) = loop {
        match ponta.conectar(&destino, &oi(Some(&convite)), PRAZO).await {
            Ok(entrou) => break entrou,
            Err(falha) => assert!(Instant::now() < ate, "não coube: {falha:?}"),
        }
    };
    let _canal = entrou(&eventos, true).await;
    assert!(conexao.viva(PRAZO).await);
}

/// O computador não manda o celular guardar o endereço de outro como se fosse o dele.
#[tokio::test]
async fn o_endereco_de_outro_nao_fica() {
    let pc = crua().await;
    let porta = pc.bound_sockets().iter().find(|s| s.is_ipv4()).unwrap().port();
    let eu = Destino { id: vitral_ponte::id_em_texto(pc.id().as_bytes()), relay: None, diretos: vec![(std::net::Ipv4Addr::LOCALHOST, porta).into()] };
    let de_outro = Destino { id: vitral_ponte::id_em_texto(&id_da_chave(&nova_chave())), ..eu.clone() };
    let ditos = vec![de_outro, eu.clone()];
    let do_pc = tokio::spawn(async move {
        let mut abertas = Vec::new();
        for destino in ditos {
            let conexao = pc.accept().await.unwrap().accept().unwrap().await.unwrap();
            let (mut envia, mut recebe) = conexao.accept_bi().await.unwrap();
            quadros::ler(&mut recebe, 4096).await.unwrap().unwrap();
            let oi = OiDoPc { v: 1, app: "9.9.9".into(), nome: "Computador".into(), destino: Some(destino) };
            quadros::escrever(&mut envia, &serde_json::to_vec(&oi).unwrap()).await.unwrap();
            abertas.push((conexao, envia, recebe));
        }
        std::future::pending::<()>().await;
    });
    let ponta = Ponta::abrir(&nova_chave(), true).await.unwrap();
    let (_a, disse) = ponta.conectar(&eu, &oi(None), PRAZO).await.unwrap();
    assert_eq!((disse.nome.as_str(), disse.destino), ("Computador", None));
    let (_b, disse) = ponta.conectar(&eu, &oi(None), PRAZO).await.unwrap();
    assert_eq!(disse.destino, Some(eu));
    do_pc.abort();
}

/// Soltar o canal de um celular é o jeito de o app encerrar a conversa com ele.
#[tokio::test]
async fn soltar_o_canal_fecha_a_conexao() {
    let chave = nova_chave();
    let (_servidor, eventos) = ligar(nova_chave(), vec![id_da_chave(&chave)]);
    let destino = no_ar(&eventos).await;
    let ponta = Ponta::abrir(&chave, true).await.unwrap();
    let (conexao, _) = ponta.conectar(&destino, &oi(None), PRAZO).await.unwrap();
    let (numero, envia) = entrou(&eventos, false).await;
    drop(envia);
    assert_eq!(acabou(&conexao).await, Some(fim::TCHAU));
    assert!(matches!(proximo_de_gente(&eventos).await, Evento::Saiu { conexao } if conexao == numero));
}

/// O PC fora do ar: a falha é "não achei", dentro do prazo.
#[tokio::test]
async fn pc_desligado_e_nao_achei() {
    let (servidor, eventos) = ligar(nova_chave(), Vec::new());
    let destino = no_ar(&eventos).await;
    tokio::task::spawn_blocking(move || servidor.desligar(Duration::from_secs(5))).await.unwrap();
    let ponta = Ponta::abrir(&nova_chave(), true).await.unwrap();
    let agora = Instant::now();
    assert_eq!(ponta.conectar(&destino, &oi(None), Duration::from_secs(2)).await.map(|_| ()).err().unwrap(), Falha::NaoAchei);
    assert!(agora.elapsed() < Duration::from_secs(4));
}
